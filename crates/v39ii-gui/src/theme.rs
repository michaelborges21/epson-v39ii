//! Tema escuro próprio, igual em qualquer ambiente gráfico.

use iced::theme::Palette;
use iced::widget::{button, container, pick_list, progress_bar};
use iced::{Background, Border, Color, Theme, border};

pub const BLUE: Color = Color::from_rgb8(0x35, 0x84, 0xe4);
pub const GREEN: Color = Color::from_rgb8(0x1f, 0x8a, 0x4c);
pub const RED: Color = Color::from_rgb8(0xf0, 0x6a, 0x5d);
pub const CROP: Color = Color::from_rgb8(0x2a, 0xa1, 0xd3);
pub const SCAN_LINE: Color = Color::from_rgb8(0x40, 0xe0, 0xd8);
pub const GLASS: Color = Color::from_rgb8(0xe1, 0xe1, 0xe1);
pub const FAINT: Color = Color::from_rgb8(0xa8, 0xa8, 0xa8);
const TEXT: Color = Color::from_rgb8(0xe0, 0xe0, 0xe0);
const PANEL: Color = Color::from_rgb8(0x2a, 0x2a, 0x2a);
const CANVAS: Color = Color::from_rgb8(0x18, 0x18, 0x18);
const FIELD: Color = Color::from_rgb8(0x3a, 0x3a, 0x3a);
pub const LINE: Color = Color::from_rgb8(0x42, 0x42, 0x42);

const RADIUS: f32 = 6.0;

pub fn dark() -> Theme {
    Theme::custom(
        "V39 II",
        Palette {
            background: PANEL,
            text: TEXT,
            primary: BLUE,
            success: GREEN,
            warning: Color::from_rgb8(0xe5, 0xa5, 0x0a),
            danger: RED,
        },
    )
}

/// Botão de fundo `fill`; sem ele, cinza.
pub fn filled(fill: Option<Color>) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let base = fill.unwrap_or(FIELD);
        let (background, text) = match status {
            button::Status::Active => (base, TEXT),
            button::Status::Hovered => (lighter(base, 0.08), Color::WHITE),
            button::Status::Pressed => (lighter(base, -0.05), Color::WHITE),
            // Marcado, mas travado durante a digitalização.
            button::Status::Disabled if fill == Some(BLUE) => (BLUE.scale_alpha(0.45), FAINT),
            button::Status::Disabled => (FIELD.scale_alpha(0.5), FAINT.scale_alpha(0.6)),
        };
        button::Style {
            background: Some(background.into()),
            text_color: if fill.is_some() && status == button::Status::Active {
                Color::WHITE
            } else {
                text
            },
            border: border::rounded(RADIUS),
            ..button::Style::default()
        }
    }
}

pub fn panel(_: &Theme) -> container::Style {
    container::Style {
        border: Border {
            color: LINE,
            width: 1.0,
            ..Border::default()
        },
        ..container::background(PANEL)
    }
}

pub fn canvas(_: &Theme) -> container::Style {
    container::background(CANVAS)
}

/// Fundo que escurece a janela atrás de uma pergunta.
pub fn backdrop(_: &Theme) -> container::Style {
    container::background(Color::BLACK.scale_alpha(0.6))
}

/// Caixa de uma pergunta ou de uma dica.
pub fn card(_: &Theme) -> container::Style {
    container::Style {
        border: Border {
            color: LINE,
            width: 1.0,
            radius: RADIUS.into(),
        },
        ..container::background(PANEL)
    }
}

/// Campo que não aceita cliques agora.
pub fn field(_: &Theme) -> container::Style {
    container::Style {
        text_color: Some(FAINT),
        border: border::rounded(RADIUS),
        ..container::background(FIELD.scale_alpha(0.5))
    }
}

/// Lista de opções, com a borda na cor `outline`.
///
/// Sem placa de vídeo, o Iced só redesenha direito o texto da lista quando a
/// borda também muda. Por isso cada tipo de opção tem a sua.
pub fn choice(outline: Color) -> impl Fn(&Theme, pick_list::Status) -> pick_list::Style {
    move |_, status| pick_list::Style {
        text_color: TEXT,
        placeholder_color: TEXT,
        handle_color: TEXT,
        background: FIELD.into(),
        border: Border {
            color: match status {
                pick_list::Status::Active => outline,
                _ => FAINT,
            },
            width: 1.0,
            radius: RADIUS.into(),
        },
    }
}

pub fn progress(cancelled: bool) -> impl Fn(&Theme) -> progress_bar::Style {
    move |_| progress_bar::Style {
        background: Background::Color(CANVAS),
        bar: Background::Color(if cancelled { LINE } else { GREEN }),
        border: border::rounded(RADIUS),
    }
}

fn lighter(color: Color, amount: f32) -> Color {
    let add = |channel: f32| (channel + amount).clamp(0.0, 1.0);
    Color::from_rgb(add(color.r), add(color.g), add(color.b))
}
