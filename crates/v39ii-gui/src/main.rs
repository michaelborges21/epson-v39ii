//! Janela para digitalizar com o Epson Perfection V39 II.

mod app;
mod crop;
mod drawings;
mod email;
mod export;
mod job;
mod ocr;
mod output;
mod pages;
mod print;
mod raster;
mod scanner;
mod settings;
mod stage;
mod theme;
mod thumbnail;
mod view;

use std::io;
use std::process::ExitCode;

use app::App;
use iced::theme::Style;
use iced::{Color, Size, window};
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
        .title("Digitalizador (Scanner) • Epson Perfection V39 II")
        .theme(|_: &App| theme::dark())
        // Transparente por causa dos cantos arredondados da janela.
        .style(|_, _| Style {
            background_color: Color::TRANSPARENT,
            text_color: theme::TEXT,
        })
        .scale_factor(|app| app.scale)
        .font(include_bytes!("../fonts/NotoSans-Regular.ttf"))
        .font(include_bytes!("../fonts/NotoSans-Bold.ttf"))
        .font(include_bytes!("../fonts/icones.ttf"))
        .default_font(theme::FONT)
        .subscription(App::subscription)
        .antialiasing(true)
        .window(window::Settings {
            size: app::WINDOW,
            min_size: Some(Size::new(900.0, 560.0)),
            // A barra de título é nossa.
            decorations: false,
            transparent: true,
            // Fechar passa pelo `App`, que não deixa o carro no meio do vidro.
            exit_on_close_request: false,
            platform_specific: window::settings::PlatformSpecific {
                application_id: APP_ID.to_owned(),
                ..Default::default()
            },
            ..Default::default()
        })
        .run();
    // Sair no meio de uma pergunta sobre os botões deixaria o scanner travado.
    let _reserved = scanner::reserve();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("erro: não foi possível abrir a janela: {error}");
            ExitCode::FAILURE
        }
    }
}
