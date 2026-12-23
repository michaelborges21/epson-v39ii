//! Diagnóstico do Epson Perfection V39 II pela linha de comando.

use std::fs::{self, File};
use std::io::{self, BufWriter};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use tracing_subscriber::EnvFilter;
use v39ii_core::{Direction, Error, Firmware, GrayImage, Scanner, ScannerInfo, find_scanners};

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
    /// Digitaliza os 15 mm do topo do vidro, em cinza, a 300 dpi
    Scan {
        /// Imagem a criar
        #[arg(short, long, default_value = "primeira-imagem.png")]
        output: PathBuf,
        /// Pasta onde guardar as leituras cruas do sensor
        #[arg(long, default_value = "v39ii-leituras")]
        readings: PathBuf,
        /// Arquivo esfw0282.bin (sem isto, procura em ~/v39ii-firmware e no Epson Scan 2)
        #[arg(long)]
        firmware: Option<PathBuf>,
    },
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
        Command::Firmware { firmware } => {
            let firmware = load_firmware(firmware.as_deref())?;
            if first.open()?.start_firmware(&firmware)? {
                println!("OK: firmware enviado, scanner pronto");
            } else {
                println!("OK: o firmware já estava carregado, scanner pronto");
            }
        }
        Command::Scan {
            output,
            readings,
            firmware,
        } => {
            let firmware = load_firmware(firmware.as_deref())?;
            scan(&first.open()?, &firmware, output, readings)?;
        }
    }
    Ok(())
}

fn load_firmware(path: Option<&Path>) -> Result<Firmware> {
    let path = path.map_or_else(Firmware::find, |path| Ok(path.to_owned()))?;
    Ok(Firmware::load(&path)?)
}

fn scan(scanner: &Scanner, firmware: &Firmware, output: &Path, readings: &Path) -> Result<()> {
    fs::create_dir_all(readings).with_context(|| format!("ao criar {}", readings.display()))?;
    println!("Digitalizando. Não tire o cabo nem aperte Ctrl+C.");

    // Um erro de disco não interrompe o scanner no meio: ele é avisado no fim.
    let mut saved = Ok(());
    let image = scanner.scan_gray_strip(firmware, |reading| {
        let [a, b] = reading.opcode;
        if let Some(recorded) = reading.recorded
            && recorded != reading.data
        {
            println!(
                "aviso: {a:02x} {b:02x}, linha {}: {:02x?}, na gravação {recorded:02x?}",
                reading.line, reading.data
            );
        }
        let name = format!("{:03}-{a:02x}{b:02x}-{}.bin", reading.line, reading.block);
        if saved.is_ok() {
            saved = fs::write(readings.join(name), reading.data);
        }
    })?;

    write_png(output, &image).with_context(|| format!("ao gravar {}", output.display()))?;
    println!(
        "OK: {} com {} x {} pixels",
        output.display(),
        image.width,
        image.height
    );
    saved.with_context(|| format!("ao gravar as leituras em {}", readings.display()))?;
    println!("OK: leituras do sensor em {}", readings.display());
    Ok(())
}

fn write_png(path: &Path, image: &GrayImage) -> Result<()> {
    let file = BufWriter::new(File::create(path)?);
    let mut encoder = png::Encoder::new(
        file,
        u32::try_from(image.width)?,
        u32::try_from(image.height)?,
    );
    encoder.set_color(png::ColorType::Grayscale);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&image.pixels)?;
    writer.finish()?;
    Ok(())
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
