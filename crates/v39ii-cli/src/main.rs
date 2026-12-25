//! Diagnóstico do Epson Perfection V39 II pela linha de comando.

mod buttons;

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::sync_channel;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use clap::{Parser, Subcommand, ValueEnum};
use tracing_subscriber::EnvFilter;
use v39ii_core::{
    Area, ColorMode, Direction, Error, Event, Firmware, MAX_HEIGHT_MM, Reading, ScanSettings,
    Scanner, ScannerInfo, create_png, find_scanners,
};

/// Diagnóstico do Epson Perfection V39 II
#[derive(Parser)]
#[command(version)]
struct Cli {
    /// Mostra o passo a passo no stderr (RUST_LOG tem prioridade)
    #[arg(short, long, global = true)]
    verbose: bool,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Lista os scanners V39 II conectados
    List,
    /// Abre o scanner, reserva a interface 0 e mostra os descritores
    Descriptors,
    /// Envia o firmware da Epson e espera o scanner ficar pronto
    Firmware {
        /// Arquivo esfw0282.bin (sem isto, procura em ~/v39ii-firmware e no Epson Scan 2)
        #[arg(long)]
        firmware: Option<PathBuf>,
    },
    /// Tira o firmware do pacote baixado da Epson, sem instalar o pacote
    InstallFirmware {
        /// Pacote .deb.tar.gz, .deb ou o esfw0282.bin (sem isto, procura o Epson Scan 2
        /// instalado e depois o pacote em ~/Downloads)
        source: Option<PathBuf>,
    },
    /// Mostra por 30 segundos os botões apertados no scanner (não move o carro)
    Buttons {
        /// Arquivo esfw0282.bin (sem isto, procura em ~/v39ii-firmware e no Epson Scan 2)
        #[arg(long)]
        firmware: Option<PathBuf>,
    },
    /// Digitaliza e salva um PNG
    Scan(ScanArgs),
}

#[derive(clap::Args)]
struct ScanArgs {
    /// Imagem a criar
    #[arg(short, long, default_value = "digitalizacao.png")]
    output: PathBuf,
    /// Cor ou tons de cinza
    #[arg(long, value_enum, default_value_t = Mode::Color)]
    mode: Mode,
    /// 75, 150, 300, 600, 1200 ou 2400
    #[arg(long, default_value_t = 300)]
    dpi: u16,
    /// Altura em milímetros, a partir do topo do vidro
    #[arg(long, default_value_t = MAX_HEIGHT_MM)]
    height: f64,
    /// Pasta onde guardar as leituras cruas da calibração
    #[arg(long)]
    readings: Option<PathBuf>,
    /// Arquivo esfw0282.bin (sem isto, procura em ~/v39ii-firmware e no Epson Scan 2)
    #[arg(long)]
    firmware: Option<PathBuf>,
}

#[derive(Clone, Copy, ValueEnum)]
enum Mode {
    Color,
    Gray,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let default_level = if cli.verbose { "debug" } else { "off" };
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(default_level)),
        )
        .with_writer(io::stderr)
        .init();

    match run(&cli.command) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("erro: {error:#}");
            if let Some(hint) = error.downcast_ref::<Error>().and_then(Error::hint) {
                eprintln!("dica: {hint}");
            }
            ExitCode::FAILURE
        }
    }
}

fn run(command: &Command) -> Result<()> {
    // Não usa o scanner, então vem antes de procurar por ele.
    if let Command::InstallFirmware { source } = command {
        let path = Firmware::install(source.as_deref())?;
        println!("OK: firmware conferido e guardado em {}", path.display());
        return Ok(());
    }
    let scanners = find_scanners()?;
    let first = scanners.first().ok_or(Error::NotFound)?;
    match command {
        Command::List => scanners.iter().for_each(print_info),
        Command::Descriptors => {
            if scanners.len() > 1 {
                eprintln!(
                    "aviso: {} scanners encontrados, usando o primeiro",
                    scanners.len()
                );
            }
            print_info(first);
            print_descriptors(&first.open()?)?;
        }
        Command::InstallFirmware { .. } => {}
        Command::Firmware { firmware } => {
            let firmware = load_firmware(firmware.as_deref())?;
            if first.open()?.start_firmware(&firmware)? {
                println!("OK: firmware enviado, scanner pronto");
            } else {
                println!("OK: o firmware já estava carregado, scanner pronto");
            }
        }
        Command::Buttons { firmware } => {
            let firmware = load_firmware(firmware.as_deref())?;
            buttons::run(&first.open()?, &firmware)?;
        }
        Command::Scan(args) => {
            let firmware = load_firmware(args.firmware.as_deref())?;
            scan(&first.open()?, &firmware, args)?;
        }
    }
    Ok(())
}

fn load_firmware(path: Option<&Path>) -> Result<Firmware> {
    let path = path.map_or_else(Firmware::find, |path| Ok(path.to_owned()))?;
    Ok(Firmware::load(&path)?)
}

fn scan(scanner: &Scanner, firmware: &Firmware, args: &ScanArgs) -> Result<()> {
    let settings = ScanSettings {
        mode: match args.mode {
            Mode::Color => ColorMode::Color,
            Mode::Gray => ColorMode::Gray,
        },
        dpi: args.dpi,
        area: Area {
            bottom: args.height,
            ..ScanSettings::default().area
        },
    };
    let output = args.output.display();
    // Cria os arquivos antes de mover o scanner: erro de disco aparece já.
    let mut image =
        create_png(&args.output, &settings).with_context(|| format!("ao criar {output}"))?;
    if let Some(folder) = &args.readings {
        fs::create_dir_all(folder).with_context(|| format!("ao criar {}", folder.display()))?;
    }

    ctrlc::set_handler(on_ctrl_c).context("ao preparar o Ctrl+C")?;
    println!("Digitalizando. Não tire o cabo. A 2400 dpi, o carro parece parado, mas anda.");
    let size = settings.image_size();
    let mut progress = Progress::new(size.bytes_per_line * size.height);
    // Comprimir o PNG leva tempo. Em outra thread, isso não atrasa a leitura do
    // USB, a menos que a fila encha.
    let (sender, receiver) = sync_channel::<Vec<u8>>(QUEUED_BLOCKS);
    thread::scope(|scope| -> Result<()> {
        let writer = scope.spawn(move || -> Result<()> {
            // Um erro de disco não interrompe o scanner no meio: a fila continua
            // andando, e o erro é avisado no fim.
            let mut saved = Ok(());
            for rows in receiver {
                if saved.is_ok() && !CANCELLED.load(Ordering::Relaxed) {
                    saved = image.write_all(&rows);
                }
            }
            saved?;
            if CANCELLED.load(Ordering::Relaxed) {
                return Ok(());
            }
            Ok(image.finish()?)
        });
        let mut saved = Ok(());
        let scanned = scanner.scan(firmware, &settings, |event| match event {
            Event::Reading(reading) => {
                let result = save_reading(&reading, args.readings.as_deref());
                if saved.is_ok() {
                    saved = result;
                }
            }
            Event::ImageStarted => progress.start(),
            Event::Rows(rows) => {
                progress.add(rows.len());
                // Só falha se a outra thread morreu, o que o `join` mostra.
                let _ = sender.send(rows.to_vec());
            }
        });
        drop(sender);
        progress.finish();
        let written = writer
            .join()
            .unwrap_or_else(|_| Err(anyhow::anyhow!("a gravação do PNG falhou")));
        scanned?;
        saved.context("ao gravar as leituras")?;
        written.with_context(|| format!("ao gravar {output}"))
    })?;
    if CANCELLED.load(Ordering::Relaxed) {
        anyhow::bail!("cancelado; {output} ficou incompleto");
    }

    println!("OK: {output} com {} x {} pixels", size.width, size.height);
    Ok(())
}

/// Marcado pelo Ctrl+C.
static CANCELLED: AtomicBool = AtomicBool::new(false);

/// O primeiro Ctrl+C descarta a imagem, mas deixa o scanner terminar: nenhuma
/// gravação mostra um comando que pare o carro no meio. O segundo sai na hora.
fn on_ctrl_c() {
    if CANCELLED.swap(true, Ordering::Relaxed) {
        eprintln!("\nSaindo com o carro no meio. Reconecte o cabo antes de digitalizar de novo.");
        std::process::exit(130);
    }
    eprintln!(
        "\nCancelado. O scanner precisa terminar a página para o carro voltar.\n\
         Espere ou aperte Ctrl+C de novo para sair já; aí será preciso reconectar o cabo."
    );
}

/// Blocos da imagem à espera do disco. Cada um tem até 256 KB.
const QUEUED_BLOCKS: usize = 256;

/// Andamento da imagem no stderr. Se o scanner parar de mandar dados, a última
/// linha mostra em que ponto foi.
struct Progress {
    total: usize,
    received: usize,
    started: Instant,
    shown: Option<Instant>,
}

impl Progress {
    fn new(total: usize) -> Self {
        Self {
            total,
            received: 0,
            started: Instant::now(),
            shown: None,
        }
    }

    fn start(&mut self) {
        self.started = Instant::now();
        self.show();
    }

    fn add(&mut self, bytes: usize) {
        self.received += bytes;
        if self
            .shown
            .is_none_or(|shown| shown.elapsed() >= Duration::from_secs(1))
        {
            self.show();
        }
    }

    fn show(&mut self) {
        let elapsed = self.started.elapsed().as_secs();
        let percent = self.received * 100 / self.total.max(1);
        // Antes de 2%, a conta ainda erra muito.
        let left = if percent < 2 {
            String::new()
        } else {
            let total = u64::try_from(percent).map_or(0, |percent| elapsed * 100 / percent);
            format!(", faltam uns {} s", total.saturating_sub(elapsed))
        };
        eprint!("\r  {percent}% em {elapsed} s{left}      ");
        self.shown = Some(Instant::now());
    }

    fn finish(&mut self) {
        if self.shown.is_some() {
            self.show();
            eprintln!();
        }
    }
}

/// Avisa se uma medida difere da gravação e guarda a leitura, se pedido.
fn save_reading(reading: &Reading<'_>, folder: Option<&Path>) -> io::Result<()> {
    let [a, b] = reading.opcode;
    if let Some(recorded) = reading.recorded
        && recorded != reading.data
    {
        tracing::debug!(
            "{a:02x} {b:02x}, linha {}: {:02x?}, na gravação {recorded:02x?}",
            reading.line,
            reading.data
        );
    }
    let Some(folder) = folder else { return Ok(()) };
    let name = format!("{:03}-{a:02x}{b:02x}-{}.bin", reading.line, reading.block);
    fs::write(folder.join(name), reading.data)
}

fn print_info(scanner: &ScannerInfo) {
    println!(
        "{}  04b8:013f  {}",
        scanner.node().display(),
        scanner.product().unwrap_or("(sem nome)")
    );
}

fn print_descriptors(scanner: &Scanner) -> Result<()> {
    let device = scanner.summary();
    println!(
        "Dispositivo: USB {}, versão {}, classe {}, EP0 de {} bytes",
        bcd(device.usb_version),
        bcd(device.device_version),
        class(device.class),
        device.max_packet_size_0
    );

    let layout = scanner.layout();
    println!(
        "Configuração {}: até {} mA",
        layout.configuration, layout.max_power_ma
    );
    for interface in &layout.interfaces {
        println!(
            "  Interface {} (alt {}), classe {}",
            interface.number,
            interface.alternate,
            class(interface.class)
        );
        for endpoint in &interface.endpoints {
            let direction = match endpoint.direction {
                Direction::In => "IN",
                Direction::Out => "OUT",
            };
            println!(
                "    0x{:02x}  {:?} {direction}, {} bytes",
                endpoint.address, endpoint.transfer_type, endpoint.max_packet_size
            );
        }
    }

    let (input, output) = layout.bulk_pair()?;
    println!(
        "OK: interface 0 reservada, bulk IN 0x{:02x} e bulk OUT 0x{:02x}",
        input.address, output.address
    );
    Ok(())
}

fn bcd(value: u16) -> String {
    format!("{:x}.{:02x}", value >> 8, value & 0xff)
}

fn class((class, subclass, protocol): (u8, u8, u8)) -> String {
    format!("{class:02x}/{subclass:02x}/{protocol:02x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_descriptor_fields_like_lsusb() {
        assert_eq!(bcd(0x0200), "2.00");
        assert_eq!(bcd(0x0110), "1.10");
        assert_eq!(class((0xff, 0xff, 0x01)), "ff/ff/01");
    }
}
