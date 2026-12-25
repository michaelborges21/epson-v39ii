//! Mostra os botões do scanner conforme são apertados.

use std::thread;
use std::time::{Duration, Instant};

use anyhow::Result;
use v39ii_core::{Button, Firmware, Scanner};

const DURATION: Duration = Duration::from_secs(30);
const POLL: Duration = Duration::from_millis(100);

pub fn run(scanner: &Scanner, firmware: &Firmware) -> Result<()> {
    println!("Preparando o scanner. O carro não se move neste teste.");
    scanner.start_firmware(firmware)?;
    // O scanner guarda o último toque: descarta um que tenha vindo antes.
    scanner.pressed_button()?;

    println!(
        "Aperte os 4 botões, um de cada vez, da esquerda para a direita. \
         O teste dura {} segundos.",
        DURATION.as_secs()
    );
    let start = Instant::now();
    let mut last = None;
    let mut presses = 0;
    while start.elapsed() < DURATION {
        let pressed = scanner.pressed_button()?;
        if let Some(button) = pressed
            && pressed != last
        {
            presses += 1;
            println!("  {presses}: {}", name(button));
        }
        last = pressed;
        thread::sleep(POLL);
    }
    println!("Fim: {presses} toques vistos.");
    Ok(())
}

fn name(button: Button) -> &'static str {
    match button {
        Button::Start => "Iniciar (código 1)",
        Button::Copy => "Copiar (código 2)",
        Button::Email => "E-mail (código 3)",
        Button::Pdf => "PDF (código 4)",
    }
}
