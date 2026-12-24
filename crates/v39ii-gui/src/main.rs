//! Janela para digitalizar com o Epson Perfection V39 II.

mod app;
mod crop;
mod job;
mod output;
mod stage;
mod theme;
mod thumbnail;
mod view;

use std::io;
use std::process::ExitCode;

use app::App;
use iced::{Size, window};
use tracing_subscriber::EnvFilter;

/// Igual ao nome do arquivo `.desktop`, para o sistema ligar a janela ao ícone.
const APP_ID: &str = "v39ii-gui";

fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("off")),
        )
        .with_writer(io::stderr)
        .init();
    output::remove_leftovers();

    let result = iced::application(App::new, App::update, App::view)
        .title("Digitalizar · Epson V39 II")
        .theme(|_: &App| theme::dark())
        .subscription(App::subscription)
        .antialiasing(true)
        .window(window::Settings {
            size: Size::new(1180.0, 800.0),
            min_size: Some(Size::new(820.0, 560.0)),
            // Fechar passa pelo `App`, que não deixa o carro no meio do vidro.
            exit_on_close_request: false,
            platform_specific: window::settings::PlatformSpecific {
                application_id: APP_ID.to_owned(),
                ..Default::default()
            },
            ..Default::default()
        })
        .run();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("erro: não foi possível abrir a janela: {error}");
            ExitCode::FAILURE
        }
    }
}
