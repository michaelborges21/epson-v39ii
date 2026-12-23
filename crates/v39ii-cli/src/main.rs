//! Diagnóstico do Epson Perfection V39 II pela linha de comando.

use std::io;
use std::process::ExitCode;

use anyhow::Result;
use clap::{Parser, Subcommand};
use tracing_subscriber::EnvFilter;
use v39ii_core::{Direction, Error, Scanner, ScannerInfo, find_scanners};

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
    }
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
