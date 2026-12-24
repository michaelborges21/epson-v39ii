use eframe::egui::{self, Color32, CornerRadius, FontId, RichText, Stroke, TextStyle, Ui, vec2};

pub const BLUE: Color32 = Color32::from_rgb(0x35, 0x84, 0xe4);
pub const GREEN: Color32 = Color32::from_rgb(0x1f, 0x8a, 0x4c);
pub const RED: Color32 = Color32::from_rgb(0xf0, 0x6a, 0x5d);
pub const CROP: Color32 = Color32::from_rgb(0x2a, 0xa1, 0xd3);
pub const SCAN_LINE: Color32 = Color32::from_rgb(0x40, 0xe0, 0xd8);
pub const PANEL: Color32 = Color32::from_rgb(0x2a, 0x2a, 0x2a);
pub const CANVAS: Color32 = Color32::from_rgb(0x18, 0x18, 0x18);
const FIELD: Color32 = Color32::from_rgb(0x3a, 0x3a, 0x3a);
const LINE: Color32 = Color32::from_rgb(0x42, 0x42, 0x42);

/// Tema escuro próprio, igual em qualquer ambiente gráfico.
pub fn apply(context: &egui::Context) {
    context.set_theme(egui::Theme::Dark);
    context.all_styles_mut(|style| {
        for (text, size) in [
            (TextStyle::Heading, 17.0),
            (TextStyle::Body, 14.0),
            (TextStyle::Button, 14.0),
            (TextStyle::Small, 12.0),
        ] {
            style.text_styles.insert(text, FontId::proportional(size));
        }
        style.spacing.item_spacing = vec2(8.0, 7.0);
        style.spacing.button_padding = vec2(10.0, 5.0);
        style.spacing.interact_size.y = 28.0;

        let visuals = &mut style.visuals;
        visuals.panel_fill = PANEL;
        visuals.window_fill = PANEL;
        visuals.selection.bg_fill = BLUE;
        visuals.selection.stroke = Stroke::new(1.0, Color32::WHITE);
        let widgets = &mut visuals.widgets;
        widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
        widgets.noninteractive.fg_stroke.color = Color32::from_gray(205);
        widgets.inactive.weak_bg_fill = FIELD;
        widgets.inactive.bg_fill = FIELD;
        widgets.inactive.fg_stroke.color = Color32::from_gray(230);
        for state in [
            &mut widgets.noninteractive,
            &mut widgets.inactive,
            &mut widgets.hovered,
            &mut widgets.active,
            &mut widgets.open,
        ] {
            state.corner_radius = CornerRadius::same(6);
        }
    });
}

/// Botões lado a lado, em que só um fica marcado.
pub fn segmented<T: Copy + PartialEq>(ui: &mut Ui, value: &mut T, options: &[(T, &str)]) {
    ui.spacing_mut().item_spacing.x = 2.0;
    ui.spacing_mut().button_padding.x = 2.0;
    ui.columns(options.len(), |columns| {
        for (ui, (option, label)) in columns.iter_mut().zip(options) {
            let selected = value == option;
            if ui
                .add(wide_button(ui, label, None).selected(selected))
                .clicked()
            {
                *value = *option;
            }
        }
    });
    ui.reset_style();
}

/// Botão da largura disponível, com o texto no centro.
pub fn wide_button<'a>(ui: &Ui, text: &str, fill: Option<Color32>) -> egui::Button<'a> {
    let mut label = RichText::new(text);
    if fill.is_some() && ui.is_enabled() {
        label = label.color(Color32::WHITE).strong();
    }
    let button = egui::Button::new((egui::Atom::grow(), label, egui::Atom::grow()))
        .min_size(vec2(ui.available_width(), 30.0));
    match fill {
        Some(fill) if ui.is_enabled() => button.fill(fill),
        _ => button,
    }
}

/// Bolinha de estado seguida do texto.
pub fn status_dot(ui: &mut Ui, color: Color32, text: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(9.0, 9.0), egui::Sense::hover());
    ui.painter().circle_filled(rect.center(), 4.0, color);
    ui.label(text);
}
