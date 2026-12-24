//! Cores, letras e formas do desenho da janela. São iguais em qualquer
//! ambiente gráfico.

use iced::theme::Palette;
use iced::widget::{
    button, checkbox, container, overlay::menu, pick_list, scrollable, slider, text_input, toggler,
};
use iced::{Border, Color, Font, Shadow, Theme, Vector, border, font};

pub const FONT: Font = Font::with_name("Noto Sans");
pub const BOLD: Font = Font {
    weight: font::Weight::Bold,
    ..FONT
};
pub const ICONS: Font = Font::with_name("V39II Icons");

pub const BLUE: Color = Color::from_rgb8(0x33, 0x78, 0xd8);
pub const SWITCH: Color = Color::from_rgb8(0x35, 0x7d, 0xe2);
pub const GREEN: Color = Color::from_rgb8(0x1d, 0x7f, 0x4e);
pub const DOT: Color = Color::from_rgb8(0x2f, 0xae, 0x60);
pub const RED: Color = Color::from_rgb8(0xf0, 0x6a, 0x5d);
pub const AMBER: Color = Color::from_rgb8(0xe8, 0xb0, 0x4a);
pub const CROP: Color = Color::from_rgb8(0x25, 0x93, 0xc2);
pub const SCAN_LINE: Color = Color::from_rgb8(0x40, 0xe0, 0xe8);
pub const GLASS: Color = Color::from_rgb8(0xe1, 0xe1, 0xe1);
pub const TEXT: Color = Color::from_rgb8(0xe8, 0xe8, 0xe8);
pub const FAINT: Color = Color::from_rgb8(0x9c, 0x9c, 0x9c);
pub const LINE: Color = Color::from_rgb8(0x3f, 0x40, 0x3f);
const TITLE: Color = Color::from_rgb8(0x2f, 0x2f, 0x2f);
const PANEL: Color = Color::from_rgb8(0x25, 0x25, 0x25);
const CANVAS: Color = Color::from_rgb8(0x18, 0x18, 0x18);
const FIELD: Color = Color::from_rgb8(0x38, 0x38, 0x38);
const ROUND: Color = Color::from_rgb8(0x42, 0x42, 0x41);
const SELECTED: Color = Color::from_rgb8(0x2d, 0x3c, 0x4f);
const SELECTED_CARD: Color = Color::from_rgb8(0x27, 0x36, 0x4a);
const HANDLE: Color = Color::from_rgb8(0xb8, 0xb8, 0xb8);

pub const RADIUS: f32 = 5.0;
/// Cantos da janela.
pub const WINDOW_RADIUS: f32 = 9.0;

pub fn dark() -> Theme {
    Theme::custom(
        "V39 II",
        Palette {
            background: PANEL,
            text: TEXT,
            primary: BLUE,
            success: GREEN,
            warning: AMBER,
            danger: RED,
        },
    )
}

fn outlined(background: Color, line: Color, radius: impl Into<border::Radius>) -> container::Style {
    container::Style {
        border: Border {
            color: line,
            width: 1.0,
            radius: radius.into(),
        },
        ..container::background(background)
    }
}

/// Contorno da janela, por cima de tudo.
pub fn window_outline(radius: f32) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        outlined(
            Color::TRANSPARENT,
            Color::from_rgb8(0x4a, 0x4a, 0x4a),
            radius,
        )
    }
}

pub fn title(radius: f32) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        border: border::rounded(border::top(radius)),
        ..container::background(TITLE)
    }
}

pub fn status(radius: f32) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        border: border::rounded(border::bottom(radius)),
        ..container::background(PANEL)
    }
}

pub fn panel(_: &Theme) -> container::Style {
    container::background(PANEL)
}

pub fn canvas(_: &Theme) -> container::Style {
    container::background(CANVAS)
}

/// Fundo que escurece a janela atrás de uma pergunta.
pub fn backdrop(_: &Theme) -> container::Style {
    container::background(Color::BLACK.scale_alpha(0.6))
}

/// Caixa de um menu, de uma pergunta ou de um aviso.
pub fn popup(line: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        shadow: Shadow {
            color: Color::BLACK.scale_alpha(0.45),
            offset: Vector::new(0.0, 4.0),
            blur_radius: 14.0,
        },
        ..outlined(Color::from_rgb8(0x2e, 0x2e, 0x2e), line, RADIUS)
    }
}

pub fn badge(_: &Theme) -> container::Style {
    outlined(Color::from_rgb8(0x26, 0x26, 0x26), LINE, RADIUS)
}

/// Fundo das opções lado a lado.
pub fn field(_: &Theme) -> container::Style {
    container::Style {
        border: border::rounded(RADIUS),
        ..container::background(FIELD)
    }
}

/// Campo de texto; vermelho quando o valor não serve.
pub fn field_with_text(is_valid: bool) -> impl Fn(&Theme) -> container::Style {
    move |_| outlined(FIELD, if is_valid { FIELD } else { RED }, RADIUS)
}

pub fn input(_: &Theme, _: text_input::Status) -> text_input::Style {
    text_input::Style {
        background: Color::TRANSPARENT.into(),
        border: Border::default(),
        icon: FAINT,
        placeholder: FAINT,
        value: TEXT,
        selection: BLUE.scale_alpha(0.6),
    }
}

pub fn card(is_selected: bool) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let (background, line, width) = if is_selected {
            (SELECTED_CARD, SWITCH, 1.5)
        } else {
            (Color::from_rgb8(0x2a, 0x2a, 0x2a), LINE, 1.0)
        };
        container::Style {
            border: Border {
                color: line,
                width,
                radius: 7.0.into(),
            },
            ..container::background(background)
        }
    }
}

/// Etiqueta com o número da página.
pub fn pill(is_selected: bool) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        text_color: Some(Color::WHITE),
        border: border::rounded(4),
        ..container::background(if is_selected {
            Color::from_rgb8(0x41, 0x79, 0xc3)
        } else {
            Color::from_rgb8(0x4a, 0x4a, 0x4a)
        })
    }
}

/// Botão de fundo `fill`, com os cantos em `radius`.
pub fn filled(
    fill: Color,
    radius: impl Into<border::Radius>,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    let radius = radius.into();
    move |_, status| button::Style {
        background: Some(
            match status {
                button::Status::Active => fill,
                button::Status::Hovered => lighter(fill, 0.06),
                button::Status::Pressed => lighter(fill, -0.05),
                button::Status::Disabled => fill.scale_alpha(0.45),
            }
            .into(),
        ),
        text_color: if status == button::Status::Disabled {
            FAINT
        } else {
            Color::WHITE
        },
        border: Border {
            radius,
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// Botão cinza.
pub fn gray(theme: &Theme, status: button::Status) -> button::Style {
    filled(FIELD, RADIUS)(theme, status)
}

/// Botões redondos da barra de título.
pub fn round(theme: &Theme, status: button::Status) -> button::Style {
    filled(ROUND, 20.0)(theme, status)
}

/// Botões sobre a miniatura.
pub fn over_card(theme: &Theme, status: button::Status) -> button::Style {
    button::Style {
        border: Border {
            color: Color::from_rgb8(0x5a, 0x5a, 0x5a),
            width: 1.0,
            radius: RADIUS.into(),
        },
        ..filled(ROUND, RADIUS)(theme, status)
    }
}

/// Botão sem fundo até o mouse passar.
pub fn flat(text: Color) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| button::Style {
        background: match status {
            button::Status::Hovered | button::Status::Pressed => Some(FIELD.into()),
            _ => None,
        },
        text_color: match status {
            button::Status::Active => text,
            button::Status::Disabled => FAINT.scale_alpha(0.6),
            _ => Color::WHITE,
        },
        border: border::rounded(RADIUS),
        ..button::Style::default()
    }
}

/// Uma das opções lado a lado.
pub fn segment(is_selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| button::Style {
        background: match status {
            _ if is_selected => Some(SELECTED.into()),
            button::Status::Hovered | button::Status::Pressed => Some(lighter(FIELD, 0.05).into()),
            _ => None,
        },
        text_color: if status == button::Status::Disabled {
            FAINT
        } else {
            TEXT
        },
        border: Border {
            color: if is_selected {
                Color::from_rgb8(0x3b, 0x72, 0xb8)
            } else {
                Color::TRANSPARENT
            },
            width: 1.0,
            radius: RADIUS.into(),
        },
        ..button::Style::default()
    }
}

/// Lista de opções. `variant` muda com a opção escolhida.
///
/// Sem placa de vídeo, o Iced só redesenha direito o texto da lista quando a
/// borda também muda. Por isso cada opção tem um tom quase igual, mas próprio.
pub fn choice(variant: usize) -> impl Fn(&Theme, pick_list::Status) -> pick_list::Style {
    move |_, status| {
        #[allow(clippy::cast_precision_loss)]
        let tint = variant as f32 * 0.004;
        pick_list::Style {
            text_color: TEXT,
            placeholder_color: TEXT,
            handle_color: TEXT,
            background: match status {
                pick_list::Status::Active => FIELD,
                _ => lighter(FIELD, 0.04),
            }
            .into(),
            border: Border {
                color: lighter(FIELD, tint),
                width: 1.0,
                radius: RADIUS.into(),
            },
        }
    }
}

pub fn choice_menu(_: &Theme) -> menu::Style {
    menu::Style {
        background: Color::from_rgb8(0x2e, 0x2e, 0x2e).into(),
        border: Border {
            color: Color::from_rgb8(0x50, 0x50, 0x50),
            width: 1.0,
            radius: RADIUS.into(),
        },
        text_color: TEXT,
        selected_text_color: Color::WHITE,
        selected_background: BLUE.into(),
        shadow: Shadow::default(),
    }
}

pub fn check(_: &Theme, status: checkbox::Status) -> checkbox::Style {
    let (is_checked, is_enabled) = match status {
        checkbox::Status::Active { is_checked } | checkbox::Status::Hovered { is_checked } => {
            (is_checked, true)
        }
        checkbox::Status::Disabled { is_checked } => (is_checked, false),
    };
    let fill = if is_checked { SWITCH } else { FIELD };
    checkbox::Style {
        background: fill.scale_alpha(if is_enabled { 1.0 } else { 0.4 }).into(),
        icon_color: Color::WHITE,
        border: Border {
            color: if is_checked { fill } else { FAINT },
            width: if is_checked { 0.0 } else { 1.0 },
            radius: 3.0.into(),
        },
        text_color: Some(if is_enabled { TEXT } else { FAINT }),
    }
}

pub fn switch(_: &Theme, status: toggler::Status) -> toggler::Style {
    let (is_on, is_enabled) = match status {
        toggler::Status::Active { is_toggled } | toggler::Status::Hovered { is_toggled } => {
            (is_toggled, true)
        }
        toggler::Status::Disabled { is_toggled } => (is_toggled, false),
    };
    let alpha = if is_enabled { 1.0 } else { 0.4 };
    toggler::Style {
        background: if is_on { SWITCH } else { ROUND }.scale_alpha(alpha).into(),
        background_border_width: 0.0,
        background_border_color: Color::TRANSPARENT,
        foreground: Color::from_rgb8(0xf2, 0xf2, 0xf2).scale_alpha(alpha).into(),
        foreground_border_width: 0.0,
        foreground_border_color: Color::TRANSPARENT,
        text_color: None,
        border_radius: None,
        padding_ratio: 0.08,
    }
}

pub fn slide(is_enabled: bool) -> impl Fn(&Theme, slider::Status) -> slider::Style {
    move |_, _| slider::Style {
        rail: slider::Rail {
            backgrounds: (
                if is_enabled { SWITCH } else { ROUND }.into(),
                Color::from_rgb8(0x4a, 0x4a, 0x4a).into(),
            ),
            width: 3.0,
            border: border::rounded(2),
        },
        handle: slider::Handle {
            shape: slider::HandleShape::Circle { radius: 7.0 },
            background: if is_enabled { HANDLE } else { ROUND }.into(),
            border_width: 0.0,
            border_color: Color::TRANSPARENT,
        },
    }
}

/// Barra de rolagem que só aparece com o mouse por perto.
pub fn scroll(theme: &Theme, status: scrollable::Status) -> scrollable::Style {
    let mut style = scrollable::default(theme, status);
    let is_active = matches!(status, scrollable::Status::Active { .. });
    for rail in [&mut style.vertical_rail, &mut style.horizontal_rail] {
        rail.background = None;
        rail.scroller.background = if is_active {
            Color::TRANSPARENT
        } else {
            Color::from_rgb8(0x5a, 0x5a, 0x5a)
        }
        .into();
    }
    style
}

fn lighter(color: Color, amount: f32) -> Color {
    let add = |channel: f32| (channel + amount).clamp(0.0, 1.0);
    Color::from_rgb(add(color.r), add(color.g), add(color.b))
}
