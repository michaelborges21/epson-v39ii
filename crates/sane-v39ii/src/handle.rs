use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};

use tracing::{debug, warn};
use v39ii_core::{ColorMode, ScanSettings};

use crate::devices::Device;
use crate::status_from;
use crate::sys::*;

/// Um scanner aberto por um programa.
pub struct Handle {
    device: Device,
    /// Fora do mutex porque `sane_cancel` pode rodar em um tratador de sinal,
    /// onde esperar por um mutex travaria o programa.
    cancelled: AtomicBool,
    state: Mutex<State>,
}

struct State {
    settings: ScanSettings,
    scan: Option<Scan>,
}

struct Scan {
    stream: Box<dyn Read + Send>,
    settings: ScanSettings,
    finished: bool,
}

impl Handle {
    pub fn new(device: Device) -> Self {
        Self {
            device,
            cancelled: AtomicBool::new(false),
            state: Mutex::new(State {
                settings: ScanSettings::default(),
                scan: None,
            }),
        }
    }

    /// Só falha se um `panic` anterior deixou o estado pela metade.
    fn state(&self) -> Result<MutexGuard<'_, State>, SANE_Status> {
        self.state.lock().map_err(|_| SANE_STATUS_IO_ERROR)
    }

    fn is_scanning(&self, state: &State) -> bool {
        !self.cancelled.load(Ordering::Relaxed)
            && state.scan.as_ref().is_some_and(|scan| !scan.finished)
    }

    pub fn settings(&self) -> Result<ScanSettings, SANE_Status> {
        Ok(self.state()?.settings)
    }

    /// Aplica `change`, que devolve `None` para recusar o valor.
    pub fn change_settings(
        &self,
        change: impl FnOnce(&mut ScanSettings) -> Option<SANE_Int>,
    ) -> Result<SANE_Int, SANE_Status> {
        let mut state = self.state()?;
        if self.is_scanning(&state) {
            return Err(SANE_STATUS_DEVICE_BUSY);
        }
        change(&mut state.settings).ok_or(SANE_STATUS_INVAL)
    }

    /// Formato da varredura em curso ou, sem nenhuma, o da próxima.
    pub fn parameters(&self) -> Result<SANE_Parameters, SANE_Status> {
        let state = self.state()?;
        let settings = match &state.scan {
            Some(scan) if self.is_scanning(&state) => scan.settings,
            _ => state.settings,
        };
        let size = settings.image_size();
        let to_int = |value| SANE_Int::try_from(value).map_err(|_| SANE_STATUS_INVAL);
        Ok(SANE_Parameters {
            format: match settings.mode {
                ColorMode::Color => SANE_FRAME_RGB,
                ColorMode::Gray => SANE_FRAME_GRAY,
            },
            last_frame: SANE_TRUE,
            bytes_per_line: to_int(size.bytes_per_line)?,
            pixels_per_line: to_int(size.width)?,
            lines: to_int(size.height)?,
            depth: 8,
        })
    }

    pub fn start(&self) -> Result<(), SANE_Status> {
        let mut state = self.state()?;
        if self.is_scanning(&state) {
            return Err(SANE_STATUS_DEVICE_BUSY);
        }
        state.scan = None;
        self.cancelled.store(false, Ordering::Relaxed);

        let settings = state.settings;
        let stream = self
            .device
            .start_scan(&settings)
            .map_err(|error| status_from(&error))?;
        debug!(?settings, "varredura iniciada");
        state.scan = Some(Scan {
            stream,
            settings,
            finished: false,
        });
        Ok(())
    }

    /// Espera até ter dados. Zero bytes só com `buffer` vazio, porque o
    /// simple-scan repetiria a chamada sem parar.
    pub fn read(&self, buffer: &mut [u8]) -> Result<usize, SANE_Status> {
        let mut state = self.state()?;
        if self.cancelled.load(Ordering::Relaxed) {
            state.scan = None;
            return Err(SANE_STATUS_CANCELLED);
        }
        let scan = state.scan.as_mut().ok_or(SANE_STATUS_INVAL)?;
        if buffer.is_empty() {
            return Ok(0);
        }
        match scan.stream.read(buffer) {
            Ok(0) => {
                scan.finished = true;
                Err(SANE_STATUS_EOF)
            }
            Ok(count) => Ok(count),
            Err(error) => {
                warn!("falha ao ler a imagem: {error}");
                state.scan = None;
                Err(SANE_STATUS_IO_ERROR)
            }
        }
    }

    /// Só marca o pedido. Quem limpa é a próxima leitura, o próximo início ou o
    /// fechamento.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// Um handle simulado com uma área pequena, para o teste ser rápido.
    fn small_scan() -> Handle {
        let handle = Handle::new(Device::Simulated);
        handle
            .change_settings(|settings| {
                settings.dpi = 75;
                settings.area.bottom = 5.0;
                Some(0)
            })
            .unwrap();
        handle
    }

    #[test]
    fn delivers_the_announced_bytes_and_then_eof() {
        let handle = small_scan();
        handle.start().unwrap();
        let parameters = handle.parameters().unwrap();

        let mut buffer = [0; 1000];
        let mut total = 0;
        let end = loop {
            match handle.read(&mut buffer) {
                Ok(count) => total += count,
                Err(status) => break status,
            }
        };
        assert_eq!(end, SANE_STATUS_EOF);
        assert_eq!(
            total,
            usize::try_from(parameters.bytes_per_line * parameters.lines).unwrap()
        );
        handle.start().unwrap();
    }

    #[test]
    fn cancel_stops_the_reading_and_allows_another_scan() {
        let handle = small_scan();
        handle.start().unwrap();
        assert_eq!(handle.start(), Err(SANE_STATUS_DEVICE_BUSY));
        assert_eq!(
            handle.change_settings(|_| Some(0)),
            Err(SANE_STATUS_DEVICE_BUSY)
        );

        handle.cancel();
        assert_eq!(handle.read(&mut [0; 16]), Err(SANE_STATUS_CANCELLED));
        assert_eq!(handle.change_settings(|_| Some(0)), Ok(0));
        handle.start().unwrap();
        assert!(handle.read(&mut [0; 16]).is_ok());
    }

    #[test]
    fn reading_without_a_scan_is_invalid() {
        assert_eq!(small_scan().read(&mut [0; 16]), Err(SANE_STATUS_INVAL));
    }
}
