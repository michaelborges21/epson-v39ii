use std::fmt;
use std::io::Read;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::thread::JoinHandle;

use nusb::{DeviceInfo, MaybeFuture};
use tracing::debug;

use crate::plan::ScanPlan;
use crate::protocol::{Button, Event, Protocol, Timing};
use crate::stream;
use crate::transport::UsbTransport;
use crate::{
    DeviceSummary, Error, Firmware, INTERFACE, Layout, PRODUCT_ID, ScanSettings, VENDOR_ID,
};

/// Um V39 II visto no barramento, ainda não aberto.
#[derive(Clone)]
pub struct ScannerInfo {
    info: DeviceInfo,
}

/// Escrito à mão porque o `Debug` do nusb inclui o número de série.
impl fmt::Debug for ScannerInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ScannerInfo")
            .field("node", &self.node())
            .field("product", &self.product())
            .finish_non_exhaustive()
    }
}

/// Lista os V39 II conectados. Não exige permissão sobre o dispositivo.
///
/// # Errors
///
/// [`Error::Usb`] se o sistema não permitir enumerar o barramento.
pub fn find_scanners() -> Result<Vec<ScannerInfo>, Error> {
    let devices = nusb::list_devices().wait().map_err(|source| Error::Usb {
        action: "listar os dispositivos",
        source,
    })?;
    let scanners: Vec<_> = devices
        .filter(|d| d.vendor_id() == VENDOR_ID && d.product_id() == PRODUCT_ID)
        .map(|info| ScannerInfo { info })
        .collect();
    debug!(count = scanners.len(), "busca concluída");
    Ok(scanners)
}

impl ScannerInfo {
    /// Número do barramento.
    #[must_use]
    pub fn bus(&self) -> u8 {
        self.info.busnum()
    }

    /// Endereço no barramento. Muda a cada reconexão.
    #[must_use]
    pub fn address(&self) -> u8 {
        self.info.device_address()
    }

    /// Nome informado pelo aparelho.
    #[must_use]
    pub fn product(&self) -> Option<&str> {
        self.info.product_string()
    }

    /// Nó em `/dev/bus/usb`, útil para conferir permissões.
    #[must_use]
    pub fn node(&self) -> PathBuf {
        PathBuf::from(format!(
            "/dev/bus/usb/{:03}/{:03}",
            self.bus(),
            self.address()
        ))
    }

    /// Abre o aparelho, confere os descritores e reserva a interface 0.
    ///
    /// # Errors
    ///
    /// Veja [`Error`]. Falta de permissão, uso por outro programa e descritores
    /// inesperados têm variantes próprias.
    pub fn open(&self) -> Result<Scanner, Error> {
        let fail = |action| move |source| Error::from_usb(source, action, self.node());

        let device = self.info.open().wait().map_err(fail("abrir o scanner"))?;
        let descriptor = device.device_descriptor();
        let summary = DeviceSummary {
            usb_version: descriptor.usb_version(),
            device_version: descriptor.device_version(),
            class: (
                descriptor.class(),
                descriptor.subclass(),
                descriptor.protocol(),
            ),
            max_packet_size_0: descriptor.max_packet_size_0(),
        };
        let layout = Layout::from_descriptor(
            &device
                .active_configuration()
                .map_err(|_| Error::UnexpectedLayout("nenhuma configuração ativa"))?,
        );
        layout.bulk_pair()?;

        let interface = device
            .claim_interface(INTERFACE)
            .wait()
            .map_err(fail("reservar a interface 0"))?;
        debug!(node = %self.node().display(), "interface 0 reservada");

        Ok(Scanner {
            summary,
            layout,
            interface,
            serial: self.info.serial_number().map(str::to_owned),
            worker: Mutex::new(None),
        })
    }
}

/// Scanner aberto, com a interface 0 reservada até ser descartado.
pub struct Scanner {
    summary: DeviceSummary,
    layout: Layout,
    interface: nusb::Interface,
    /// Usado só para apagar o número das leituras. Nunca mostre.
    serial: Option<String>,
    /// Varredura de [`Scanner::start_scan`] que ainda conversa com o scanner.
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl Scanner {
    /// Dados do descritor de dispositivo.
    #[must_use]
    pub fn summary(&self) -> &DeviceSummary {
        &self.summary
    }

    /// Configuração ativa, interfaces e endpoints.
    #[must_use]
    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    /// Envia o firmware, se faltar, e espera o scanner ficar pronto.
    ///
    /// Devolve `true` se precisou enviar.
    ///
    /// # Errors
    ///
    /// Veja [`Error`]. Em qualquer falha, nada mais é enviado.
    pub fn start_firmware(&self, firmware: &Firmware) -> Result<bool, Error> {
        self.protocol()?.start(firmware)
    }

    /// Botão da frente apertado desde a última consulta. Um toque curto dura menos
    /// de meio segundo, então consulte várias vezes por segundo.
    /// O firmware já precisa estar carregado.
    ///
    /// # Errors
    ///
    /// Veja [`Error`]. Em qualquer falha, nada mais é enviado.
    pub fn pressed_button(&self) -> Result<Option<Button>, Error> {
        self.wait_worker();
        self.protocol()?.pressed_button()
    }

    /// Digitaliza e espera o carro voltar. `on_event` recebe a imagem aos poucos.
    ///
    /// # Errors
    ///
    /// Veja [`Error`]. Em qualquer falha, nada mais é enviado.
    pub fn scan(
        &self,
        firmware: &Firmware,
        settings: &ScanSettings,
        on_event: impl FnMut(Event<'_>),
    ) -> Result<(), Error> {
        let (plan, mut assembler) = ScanPlan::new(settings)?;
        self.wait_worker();
        let mut protocol = self.protocol()?;
        protocol.start(firmware)?;
        protocol.scan(&plan, &mut assembler, on_event)
    }

    /// Começa uma varredura em segundo plano e devolve os bytes da imagem.
    ///
    /// Retorna quando a calibração termina. Descartar a leitura no meio não
    /// interrompe o scanner: o resto da imagem é lido e jogado fora, e o carro
    /// volta à origem. O Epson Scan 2 fez o mesmo na gravação de um cancelamento.
    /// A próxima varredura e o descarte do [`Scanner`] esperam por isso.
    ///
    /// # Errors
    ///
    /// Veja [`Error`].
    pub fn start_scan(&self, settings: &ScanSettings) -> Result<Box<dyn Read + Send>, Error> {
        let (plan, assembler) = ScanPlan::new(settings)?;
        let firmware = Firmware::load(&Firmware::find()?)?;
        self.wait_worker();
        let size = settings.image_size();
        let (stream, worker) = stream::start(
            self.protocol()?,
            firmware,
            plan,
            assembler,
            size.bytes_per_line * size.height,
            stream::MAX_PENDING,
        );
        *self.worker.lock().unwrap_or_else(PoisonError::into_inner) = Some(worker);
        Ok(Box::new(stream.wait_image()?))
    }

    fn wait_worker(&self) {
        let worker = self
            .worker
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(worker) = worker {
            debug!("esperando a varredura anterior terminar");
            // Um `panic` da outra thread já apareceu como erro na leitura.
            let _ = worker.join();
        }
    }

    fn protocol(&self) -> Result<Protocol<UsbTransport>, Error> {
        Ok(Protocol {
            transport: UsbTransport::new(&self.interface, &self.layout, self.serial.as_deref())?,
            timing: Timing::default(),
        })
    }
}

impl Drop for Scanner {
    /// Sair com o carro no meio do vidro deixaria o scanner travado.
    fn drop(&mut self) {
        self.wait_worker();
    }
}
