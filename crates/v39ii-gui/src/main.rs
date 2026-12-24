//! Janela para digitalizar com o Epson Perfection V39 II.

mod app;
mod job;
mod output;
mod thumbnail;

use std::io;
use std::process::ExitCode;

use eframe::egui;
use tracing_subscriber::EnvFilter;

/// Igual ao nome do arquivo `.desktop`, para o GNOME ligar a janela ao ícone.
const APP_ID: &str = "v39ii-gui";

fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("off")),
        )
        .with_writer(io::stderr)
        .init();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_app_id(APP_ID)
            .with_inner_size([900.0, 860.0])
            .with_min_inner_size([640.0, 560.0]),
        ..Default::default()
    };
    let result = eframe::run_native(
        "Digitalizar · Epson V39 II",
        options,
        Box::new(|context| Ok(Box::new(app::App::new(&context.egui_ctx)))),
    );
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("erro: não foi possível abrir a janela: {error}");
            ExitCode::FAILURE
        }
    }
}
