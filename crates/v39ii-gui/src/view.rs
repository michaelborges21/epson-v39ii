//! O que a janela mostra. As medidas vêm do desenho do dono do projeto.

use std::time::Duration;

use iced::widget::{
    Row, button, center, checkbox, column, container, mouse_area, opaque, pick_list, row, rule,
    scrollable, slider, space, stack, text, text_input, toggler, tooltip,
};
use iced::{
    Bottom, Center, Color, ContentFit, Element, Fill, Length, Right, Top, border, mouse, window,
};
use iced::{Padding, widget};
use v39ii_core::simulation_enabled;

use crate::app::{App, Change, Menu, Message, Request, Toast, View, WindowAction};
use crate::pages::Page;
use crate::settings::{self, DPI_CHOICES, Format, NEUTRAL_GAMMA, Paper, Profile, Tone, Work};
use crate::stage::{MAX_ZOOM, Stage, Viewpoint};
use crate::{drawings, ocr, output, theme};

const BODY: f32 = 11.1;
const SMALL: f32 = 10.2;
const HEADING: f32 = 10.8;
const SIDEBAR: f32 = 348.0;
const PADDING: f32 = 14.0;
/// Altura de campos, botões e opções.
const FIELD: f32 = 26.0;
const CARD: f32 = 126.0;
const CARD_HEIGHT: f32 = 130.0;
/// Faixa na borda da janela que muda o tamanho dela.
const EDGE: f32 = 5.0;
/// Quanto cada clique no zoom aumenta.
const ZOOM_STEP: f32 = 1.25;
/// Quanto a gama muda por vez, em centésimos.
const GAMMA_STEP: i32 = 5;

// Desenhos da fonte de ícones.
const FILE: char = '\u{e0cc}';
const IMAGE: char = '\u{e0f6}';
const SCISSORS: char = '\u{e14e}';
const TRASH: char = '\u{e18e}';
const TURN_LEFT: char = '\u{e148}';
const TURN_RIGHT: char = '\u{e149}';
const ZOOM_IN: char = '\u{e1b6}';
const EYE: char = '\u{e0ba}';
const ZAP: char = '\u{e1b4}';
const SAVE: char = '\u{e14d}';
const SLIDERS: char = '\u{e29a}';
const MENU: char = '\u{e115}';
const MINIMIZE: char = '\u{e11c}';
const MAXIMIZE: char = '\u{e167}';
const CLOSE: char = '\u{e1b2}';
const PLUS: char = '\u{e13d}';
const CHECK: char = '\u{e06c}';
const DOWN: char = '\u{e076}';

/// Opção da lista de aproximação.
#[derive(Clone, Copy, PartialEq)]
struct Zoom(f32);

impl std::fmt::Display for Zoom {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let percent = self.0 * 100.0;
        if percent < 100.5 {
            f.write_str("Ajustar à Tela (100%)")
        } else {
            write!(f, "Zoom ({percent:.0}%)")
        }
    }
}

/// A única origem deste scanner.
#[derive(Clone, Copy, PartialEq)]
struct Flatbed;

impl std::fmt::Display for Flatbed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Vidro Plano (Flatbed)")
    }
}

impl App {
    pub fn view(&self) -> Element<'_, Message> {
        let radius = if self.maximized {
            0.0
        } else {
            theme::WINDOW_RADIUS
        };
        let sidebar = container(column![
            self.profile(),
            scrollable(self.fields())
                .height(Fill)
                .direction(scrollable::Direction::Vertical(
                    scrollable::Scrollbar::new().width(4).scroller_width(4)
                ))
                .style(theme::scroll),
            rule::horizontal(1).style(line),
            self.actions(),
        ])
        .width(SIDEBAR)
        .height(Fill)
        .style(theme::panel);
        let main = column![
            container(self.toolbar()).width(Fill).style(theme::panel),
            rule::horizontal(1).style(line),
            stack![
                container(self.stage())
                    .width(Fill)
                    .height(Fill)
                    .clip(true)
                    .style(theme::canvas),
                self.badges(),
                self.toast(),
            ]
            .width(Fill)
            .height(Fill),
            rule::horizontal(1).style(line),
            container(self.queue()).width(Fill).style(theme::panel),
        ];
        let window = column![
            container(self.title_bar())
                .width(Fill)
                .style(theme::title(radius)),
            rule::horizontal(1).style(line),
            row![sidebar, rule::vertical(1).style(line), main].height(Fill),
            rule::horizontal(1).style(line),
            container(self.status_bar())
                .width(Fill)
                .style(theme::status(radius)),
        ];
        stack![
            window,
            container(space())
                .width(Fill)
                .height(Fill)
                .style(theme::window_outline(radius)),
            self.menu.map(|menu| self.menu(menu)),
            self.question.map(|request| self.question(request)),
            (!self.maximized).then(edges),
        ]
        .into()
    }

    fn title_bar(&self) -> Element<'_, Message> {
        let state = if simulation_enabled() {
            dot(theme::BLUE, "Simulado, sem USB")
        } else if self.connected {
            dot(theme::DOT, "Conectado")
        } else {
            dot(theme::RED, "Não encontrado. Confira o cabo.")
        };
        let round = |code, message| {
            button(center(icon(code, 9.0)))
                .width(19)
                .height(19)
                .padding(0)
                .style(theme::round)
                .on_press(message)
        };
        let bar = row![
            drawings::scanner(),
            column![
                text("Digitalizador (Scanner) • Epson Perfection V39 II")
                    .size(HEADING)
                    .font(theme::BOLD),
                state,
            ]
            .spacing(2),
            space().width(Fill),
            button(center(icon(MENU, 12.0)))
                .width(22)
                .height(20)
                .padding(0)
                .style(theme::flat(theme::TEXT))
                .on_press(Message::Menu(Some(Menu::Main))),
            space().width(0),
            round(MINIMIZE, Message::Window(WindowAction::Minimize)),
            round(MAXIMIZE, Message::Window(WindowAction::ToggleMaximize)),
            round(CLOSE, Message::CloseRequested),
        ]
        .spacing(10)
        .height(41)
        .padding(Padding::from([0, 9]).left(12))
        .align_y(Center);
        mouse_area(bar)
            .on_press(Message::Window(WindowAction::Drag))
            .on_double_click(Message::Window(WindowAction::ToggleMaximize))
            .into()
    }

    fn profile(&self) -> Element<'_, Message> {
        row![
            text("Perfil:").size(BODY),
            space().width(8),
            list(Profile::ALL.to_vec(), self.profile, Message::Profile).width(Fill),
            space().width(8),
            hint(
                button(center(icon(SLIDERS, 13.0)))
                    .width(24)
                    .height(24)
                    .padding(0)
                    .style(theme::flat(theme::TEXT))
                    .on_press(Message::Menu(Some(Menu::Profile)))
                    .into(),
                "Guardar ou restaurar o perfil",
                tooltip::Position::Bottom,
            ),
        ]
        .padding(Padding::from([0.0, PADDING]).top(13))
        .align_y(Center)
        .into()
    }

    /// Todos os campos, na ordem do desenho.
    fn fields(&self) -> Element<'_, Message> {
        column![
            separator(),
            self.work_fields(),
            separator(),
            self.scan_fields(),
            separator(),
            self.format_fields(),
            separator(),
            self.image_fields(),
        ]
        .padding([0.0, PADDING])
        .into()
    }

    fn work_fields(&self) -> Element<'_, Message> {
        let settings = &self.settings;
        let is_document = settings.work == Work::Document;
        let can_join = is_document && settings.format == Format::Pdf;
        let works = [
            (Work::Document, FILE, "Documento (PDF)"),
            (Work::Image, IMAGE, "Imagem Única"),
        ]
        .map(|(work, code, label)| Segment {
            icon: Some(code),
            label,
            width: 1,
            is_selected: settings.work == work,
            on_press: Message::Change(Change::Work(work)),
        });
        column![
            heading("Tipo de Trabalho"),
            space().height(9),
            segments(works),
            space().height(8),
            checked_switch(
                "Digitalizar múltiplas páginas em um único PDF",
                settings.multi_page,
                can_join,
                Change::MultiPage,
            ),
        ]
        .into()
    }

    fn scan_fields(&self) -> Element<'_, Message> {
        let settings = &self.settings;
        let tones = [Tone::Color, Tone::Gray, Tone::BlackWhite].map(|tone| Segment {
            icon: None,
            label: tone.name(),
            width: 1,
            is_selected: settings.tone == tone,
            on_press: Message::Change(Change::Tone(tone)),
        });
        column![
            heading("Ajustes de Escaneamento"),
            space().height(7),
            faint("Modo de Cor"),
            space().height(5),
            segments(tones),
            space().height(7),
            faint("Resolução (DPI)"),
            space().height(5),
            self.dpi_field(),
            space().height(8),
            option(
                "Origem",
                list(vec![Flatbed], Flatbed, |_| Message::Source).width(143)
            ),
            space().height(8),
            option(
                "Tamanho",
                list(Paper::ALL.to_vec(), settings.paper, |paper| {
                    Message::Change(Change::Paper(paper))
                })
                .width(133)
            ),
        ]
        .into()
    }

    /// Aceita um valor digitado ou um dos prontos, à direita.
    fn dpi_field(&self) -> Element<'_, Message> {
        let is_valid = settings::parse_dpi(&self.dpi_text).is_some();
        let input = text_input("300 DPI", &self.dpi_text)
            .on_input(Message::DpiTyped)
            .on_submit(Message::DpiEntered)
            .size(BODY)
            .padding(0)
            .width(Fill)
            .style(theme::input);
        let mut choices = Row::new().align_y(Center);
        for (index, dpi) in DPI_CHOICES.into_iter().enumerate() {
            if index > 0 {
                choices = choices.push(faint(" | "));
            }
            let label = if index + 1 == DPI_CHOICES.len() {
                format!("{dpi} DPI")
            } else {
                dpi.to_string()
            };
            choices = choices.push(
                button(text(label).size(SMALL))
                    .padding([3, 0])
                    .style(theme::flat(theme::FAINT))
                    .on_press(Message::Change(Change::Dpi(dpi))),
            );
        }
        let field = container(row![input, choices].align_y(Center))
            .height(FIELD)
            .padding([0, 9])
            .align_y(Center)
            .style(theme::field_with_text(is_valid));
        hint(
            field.into(),
            "Clique em um valor ou digite outro, de 50 a 2400",
            tooltip::Position::Bottom,
        )
    }

    fn format_fields(&self) -> Element<'_, Message> {
        let settings = &self.settings;
        let formats = [
            (Format::Pdf, 96),
            (Format::Png, 96),
            (Format::Jpeg, 96),
            (Format::Jxl, 137),
        ]
        .map(|(format, width)| Segment {
            icon: None,
            label: format.name(),
            width,
            is_selected: settings.format == format,
            on_press: Message::Change(Change::Format(format)),
        });
        let has_quality = settings.format.has_quality();
        let quality = row![
            text(if has_quality {
                format!("Qualidade: {}%", settings.quality)
            } else {
                "Sem perdas".to_owned()
            })
            .size(BODY)
            .width(94),
            slider(10..=100, settings.quality, |quality| {
                Message::Change(Change::Quality(quality))
            })
            .height(15)
            .style(theme::slide(has_quality)),
        ]
        .align_y(Center);
        // Sem o Tesseract, o campo diz como instalar em vez de fingir.
        let missing_ocr = (settings.ocr && self.ocr_found == Some(false)).then(|| {
            text(format!("Falta instalar: {}", ocr::INSTALL))
                .size(SMALL)
                .color(theme::AMBER)
        });
        column![
            heading("Formato & Arquivo"),
            space().height(7),
            faint("Formato de Saída"),
            space().height(4),
            segments(formats),
            space().height(8),
            quality,
            space().height(10),
            check(
                "Reconhecimento de Texto (OCR em Português)",
                settings.ocr,
                settings.format == Format::Pdf,
                Change::Ocr
            ),
            missing_ocr,
            space().height(1),
        ]
        .into()
    }

    fn image_fields(&self) -> Element<'_, Message> {
        let adjustments = self.settings.adjustments;
        let percent = |value: i32| {
            if value == 0 {
                "0%".to_owned()
            } else {
                format!("{value:+}%")
            }
        };
        // Em vinte avos, para o cursor andar de 0,05 em 0,05.
        let gamma = i32::from(adjustments.gamma) / GAMMA_STEP;
        column![
            heading("Ajustes de Imagem"),
            space().height(8),
            level(
                "Brilho",
                -100..=100,
                adjustments.brightness,
                0,
                percent(adjustments.brightness),
                Change::Brightness,
            ),
            space().height(9.5),
            level(
                "Contraste",
                -100..=100,
                adjustments.contrast,
                0,
                percent(adjustments.contrast),
                Change::Contrast,
            ),
            space().height(9.5),
            level(
                "Gama",
                8..=32,
                gamma,
                20,
                format!("{:.2}", f32::from(adjustments.gamma) / 100.0).replace('.', ","),
                |step| Change::Gamma(u16::try_from(step * GAMMA_STEP).unwrap_or(NEUTRAL_GAMMA)),
            ),
            space().height(9),
            checked_switch(
                "Alinhamento Automático (Deskew)",
                adjustments.deskew,
                true,
                Change::Deskew
            ),
            space().height(6),
            checked_switch(
                "Remover fundo amarelado / ruído",
                adjustments.clean,
                true,
                Change::Clean
            ),
            space().height(12),
        ]
        .into()
    }

    /// Botões que ficam sempre visíveis no pé do painel.
    fn actions(&self) -> Element<'_, Message> {
        let ready = self.is_ready();
        let start = row![
            hint(
                action(
                    EYE,
                    "Prévia",
                    theme::gray,
                    ready.then_some(Message::Preview)
                ),
                "Lê o vidro inteiro (Ctrl+P)",
                tooltip::Position::Top,
            ),
            hint(
                action(
                    ZAP,
                    "Digitalizar",
                    theme::filled(theme::BLUE, theme::RADIUS),
                    ready.then_some(Message::Scan)
                ),
                "Ctrl+Enter",
                tooltip::Position::Top,
            ),
        ]
        .spacing(10);
        column![start, self.save_button()]
            .spacing(8)
            .padding(Padding::from([13.0, PADDING]).top(12))
            .into()
    }

    /// Vira a barra de progresso enquanto algo anda.
    fn save_button(&self) -> Element<'_, Message> {
        if let Some((fraction, label)) = self.progress() {
            let bar = container(
                widget::progress_bar(0.0..=1.0, fraction)
                    .girth(FIELD)
                    .style(|_| widget::progress_bar::Style {
                        background: Color::from_rgb8(0x17, 0x3d, 0x2a).into(),
                        bar: theme::GREEN.into(),
                        border: border::rounded(theme::RADIUS),
                    }),
            );
            let label = text(label)
                .size(HEADING)
                .font(theme::BOLD)
                .color(Color::WHITE);
            return stack![bar, center(label).height(FIELD)].into();
        }
        let can_save = self.can_save();
        let label = match self.settings.work {
            Work::Document => "Salvar Documento",
            Work::Image => "Salvar Imagem",
        };
        row![
            hint(
                action(
                    SAVE,
                    label,
                    theme::filled(theme::GREEN, border::left(theme::RADIUS)),
                    can_save.then_some(Message::Save),
                ),
                "Salva direto na pasta de destino (Ctrl+S)",
                tooltip::Position::Top,
            ),
            button(center(icon(DOWN, 15.0)))
                .width(27)
                .height(FIELD)
                .padding(0)
                .style(theme::filled(theme::GREEN, border::right(theme::RADIUS)))
                .on_press(Message::Menu(Some(Menu::Save))),
        ]
        .spacing(1)
        .into()
    }

    /// Fração e texto do que está andando.
    fn progress(&self) -> Option<(f32, String)> {
        if let Some(saving) = &self.saving {
            #[allow(clippy::cast_precision_loss)]
            let done = saving.page.load(std::sync::atomic::Ordering::Relaxed) as f32;
            #[allow(clippy::cast_precision_loss)]
            let fraction = (done - 0.5) / saving.total.max(1) as f32;
            return Some((fraction, saving.label()));
        }
        let running = self.running.as_ref()?;
        let doing = if running.is_preview {
            "Lendo a prévia…".to_owned()
        } else if running.delivery.is_some() || running.work == Work::Image {
            "Digitalizando a imagem…".to_owned()
        } else {
            format!("Digitalizando página {}…", self.document.pages.len() + 1)
        };
        Some(if self.closing {
            (0.0, "Fecha quando o carro voltar…".to_owned())
        } else if running.job.is_cancelled() {
            (0.0, "Cancelado. O carro está voltando…".to_owned())
        } else {
            match running.job.progress() {
                None => (0.0, "Preparando o scanner…".to_owned()),
                // A imagem chega antes de o carro voltar à origem.
                Some(progress) if progress.fraction >= 1.0 => {
                    (1.0, "O carro está voltando…".to_owned())
                }
                Some(progress) => (progress.fraction, doing),
            }
        })
    }

    fn toolbar(&self) -> Element<'_, Message> {
        let has_page = self.selected_page().is_some();
        let zoom = self.viewpoint.zoom;
        let closer = if zoom < MAX_ZOOM {
            self.viewpoint.zoomed(ZOOM_STEP)
        } else {
            Viewpoint::default()
        };
        let viewpoint = self.viewpoint;
        let is_clear = self.shelf().pages.is_empty() && self.glass.is_none();
        row![
            pick_list(
                [1.0, 1.5, 2.0, 4.0, MAX_ZOOM].map(Zoom),
                Some(Zoom(zoom)),
                move |zoom| Message::Look(if zoom.0 <= 1.0 {
                    Viewpoint::default()
                } else {
                    viewpoint.at_zoom(zoom.0)
                })
            )
            .text_size(BODY)
            .padding([6.0, 9.0])
            .text_line_height(text::LineHeight::Absolute(14.0.into()))
            .width(145)
            .handle(arrow())
            .menu_style(theme::choice_menu)
            // Um número por aproximação, até 800%.
            .style(theme::choice(if zoom > 1.0 {
                1 + (zoom * 2.0).round().clamp(0.0, 16.0) as usize
            } else {
                0
            })),
            tool(
                ZOOM_IN,
                "Zoom",
                Some(Message::Look(closer)),
                "Ctrl + roda do mouse"
            ),
            tool(
                TURN_LEFT,
                "Rotacionar 90°",
                has_page.then_some(Message::Turn(3)),
                "Gira a página escolhida para a esquerda"
            ),
            tool(
                TURN_RIGHT,
                "",
                has_page.then_some(Message::Turn(1)),
                "Gira a página escolhida para a direita"
            ),
            tool(
                SCISSORS,
                "Área de Recorte",
                Some(Message::ToggleCrop),
                "Mostra o vidro e liga ou desliga o recorte"
            ),
            tool(
                TRASH,
                "Limpar",
                (!is_clear && !self.is_busy()).then_some(Message::Clear),
                "Tira todas as páginas e a prévia"
            ),
        ]
        .spacing(10)
        .height(46)
        .padding([0, 13])
        .align_y(Center)
        .into()
    }

    fn stage(&self) -> Element<'_, Message> {
        let is_glass = self.view == View::Glass;
        let page = self.selected_page().filter(|_| !is_glass);
        // O que está chegando só aparece na tela a que pertence.
        let current = if is_glass {
            self.running.as_ref().filter(|running| running.is_preview)
        } else {
            self.arriving().filter(|_| page.is_none())
        };
        let last = if is_glass {
            self.glass.as_ref().and_then(|glass| glass.large.as_ref())
        } else {
            page.and_then(|page| page.image.large.as_ref().or(page.image.mini.as_ref()))
        };
        Stage {
            picture: current
                .and_then(|running| running.picture.as_ref())
                .or(last),
            hint: if is_glass {
                "Clique em Prévia\npara ver o que está no vidro"
            } else {
                "A imagem aparece aqui conforme chega"
            },
            is_glass,
            crop: self.crop,
            editable: self.running.is_none(),
            scanned: current
                .and_then(|running| running.job.progress())
                .map(|progress| progress.fraction),
            viewpoint: self.viewpoint,
        }
        .view()
        .map(Message::Gesture)
    }

    /// Medidas da imagem, no canto de cima.
    fn badges(&self) -> Element<'_, Message> {
        let page = self.selected_page().filter(|_| self.view == View::Page);
        let label = if let Some(page) = page {
            let name = match self.settings.work {
                Work::Document => {
                    format!("Página {}", self.shelf().selected.unwrap_or(0) + 1)
                }
                Work::Image => "Imagem".to_owned(),
            };
            describe(&name, page.turned_size(), page.dpi, page.tone)
        } else {
            let (dpi, tone) = self
                .arriving()
                .filter(|_| self.view == View::Page)
                .map_or((self.settings.dpi, self.settings.tone), |running| {
                    (running.dpi, running.tone)
                });
            let size = settings::pixels(self.area(), dpi);
            let name = if self.view == View::Page {
                "Digitalizando"
            } else {
                "Visualização prévia"
            };
            describe(name, size, dpi, tone)
        };
        let warning = match self.settings.dpi {
            0..600 => None,
            600..1200 => Some("600 DPI ou mais: arquivo grande"),
            1200..2400 => Some("1200 DPI ou mais: demora e gera um arquivo muito grande"),
            _ => Some("2400 DPI: uns 7 minutos no vidro inteiro. O carro parece parado, mas anda."),
        }
        .map(|warning| {
            container(text(warning).size(SMALL).color(theme::AMBER))
                .padding([4, 7])
                .style(theme::badge)
        });
        container(
            column![
                container(
                    text(label)
                        .size(SMALL)
                        .color(Color::from_rgb8(0xb8, 0xb8, 0xb8))
                )
                .padding([3, 6])
                .style(theme::badge),
                warning,
            ]
            .spacing(6)
            .align_x(Right),
        )
        .width(Fill)
        .align_x(Right)
        .align_y(Top)
        .padding(Padding::new(12.0).top(14))
        .into()
    }

    fn toast(&self) -> Option<Element<'_, Message>> {
        let Toast {
            text: message,
            hint,
            is_error,
            action,
        } = self.toast.as_ref()?;
        let words = column![
            text(message).size(BODY),
            hint.as_ref()
                .map(|hint| text(hint).size(SMALL).color(theme::FAINT)),
        ]
        .spacing(3)
        .max_width(480);
        let card = container(
            row![
                words,
                action.as_ref().map(|(label, message)| {
                    button(text(*label).size(BODY))
                        .padding([4, 10])
                        .style(theme::gray)
                        .on_press(message.clone())
                }),
                button(icon(CLOSE, 11.0))
                    .padding(4)
                    .style(theme::flat(theme::FAINT))
                    .on_press(Message::CloseToast),
            ]
            .spacing(12)
            .align_y(Center),
        )
        .padding([8, 12])
        .style(theme::popup(if *is_error {
            theme::RED
        } else {
            theme::LINE
        }));
        Some(
            container(opaque(card))
                .width(Fill)
                .height(Fill)
                .align_x(Center)
                .align_y(Bottom)
                .padding(16)
                .into(),
        )
    }

    fn queue(&self) -> Element<'_, Message> {
        let shelf = self.shelf();
        let is_document = self.settings.work == Work::Document;
        let bytes: usize = shelf.pages.iter().map(|page| page.bytes).sum();
        let count = shelf.pages.len();
        let summary = match (is_document, count) {
            (true, 0) => "(nenhuma página digitalizada)".to_owned(),
            (true, 1) => format!("(1 página digitalizada • ~{})", human_size(bytes)),
            (true, _) => format!("({count} páginas digitalizadas • ~{})", human_size(bytes)),
            (false, 0) => "(nenhuma imagem digitalizada)".to_owned(),
            (false, _) => format!("(~{})", human_size(bytes)),
        };
        let header = row![
            text(if is_document {
                "Páginas no Documento"
            } else {
                "Imagem Única"
            })
            .size(HEADING)
            .font(theme::BOLD),
            faint_owned(summary),
            space().width(Fill),
            (is_document && count > 1).then(|| faint("Arraste as páginas para reordenar")),
        ]
        .spacing(6)
        .align_y(Center);

        let mut cards = Row::new().spacing(13);
        for (index, page) in shelf.pages.iter().enumerate() {
            cards = cards.push(self.card(index, page, shelf.selected == Some(index)));
        }
        cards = cards.push(if self.arriving().is_some() {
            self.arriving_card(count + 1)
        } else {
            self.new_card()
        });
        column![
            header,
            scrollable(cards)
                .direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::new().width(4).scroller_width(4)
                ))
                .style(theme::scroll),
        ]
        .spacing(11)
        .height(180)
        .padding(Padding::from([0.0, 12.0]).top(13))
        .into()
    }

    fn card<'a>(&self, index: usize, page: &'a Page, is_selected: bool) -> Element<'a, Message> {
        let picture: Element<'_, Message> = match &page.image.mini {
            Some(mini) => widget::image(mini.handle().clone())
                .content_fit(ContentFit::Contain)
                .width(106)
                .height(109)
                .into(),
            None => drawings::spinner(self.frame),
        };
        let small = |code, message| {
            button(center(icon(code, 11.0)))
                .width(21)
                .height(21)
                .padding(0)
                .style(theme::over_card)
                .on_press(message)
        };
        let label = if self.settings.work == Work::Document {
            format!("Página {}", index + 1)
        } else {
            "Imagem".to_owned()
        };
        let card = container(stack![
            center(picture),
            container(
                row![
                    small(TURN_LEFT, Message::TurnPage(index)),
                    small(TRASH, Message::Remove(index)),
                ]
                .spacing(3)
            )
            .width(Fill)
            .align_x(Right)
            .padding(6),
            container(
                container(text(label).size(SMALL))
                    .padding([2, 6])
                    .style(theme::pill(is_selected))
            )
            .width(Fill)
            .height(Fill)
            .align_x(Center)
            .align_y(Bottom)
            .padding(6),
        ])
        .width(CARD)
        .height(CARD_HEIGHT)
        .style(theme::card(is_selected));
        mouse_area(card)
            .on_press(Message::Grab(index))
            .on_enter(Message::HoverCard(index))
            .interaction(if self.dragged.is_some() {
                mouse::Interaction::Grabbing
            } else {
                mouse::Interaction::Pointer
            })
            .into()
    }

    /// Lugar da página que está chegando.
    fn arriving_card(&self, number: usize) -> Element<'_, Message> {
        let is_selected = self.shelf().selected.is_none();
        let label = if self.settings.work == Work::Document {
            format!("Página {number}")
        } else {
            "Imagem".to_owned()
        };
        let card = container(stack![
            center(drawings::spinner(self.frame)),
            container(
                container(text(label).size(SMALL))
                    .padding([2, 6])
                    .style(theme::pill(is_selected))
            )
            .width(Fill)
            .height(Fill)
            .align_x(Center)
            .align_y(Bottom)
            .padding(6),
        ])
        .width(CARD)
        .height(CARD_HEIGHT)
        .style(theme::card(is_selected));
        mouse_area(card).on_press(Message::ShowRunning).into()
    }

    fn new_card(&self) -> Element<'_, Message> {
        let ready = self.is_ready();
        let color = if ready { theme::TEXT } else { theme::FAINT };
        let label = if self.settings.work == Work::Document {
            "Digitalizar\nNova Página"
        } else {
            "Digitalizar\nNova Imagem"
        };
        button(stack![
            drawings::dashed_card(),
            center(
                column![
                    icon(PLUS, 19.0).color(color),
                    text(label)
                        .size(BODY)
                        .color(if ready {
                            Color::from_rgb8(0xb4, 0xb4, 0xb4)
                        } else {
                            theme::FAINT
                        })
                        .align_x(Center),
                ]
                .spacing(4)
                .align_x(Center)
            ),
        ])
        .width(114)
        .height(CARD_HEIGHT)
        .padding(0)
        .style(theme::flat(theme::TEXT))
        .on_press_maybe(ready.then_some(Message::Scan))
        .into()
    }

    fn status_bar(&self) -> Element<'_, Message> {
        let count = self.shelf().pages.len();
        let link = if simulation_enabled() {
            "simulado"
        } else {
            "USB"
        };
        let (color, state) = if let Some((_, doing)) = self.progress() {
            let left = self
                .running
                .as_ref()
                .filter(|running| !running.job.is_cancelled())
                .and_then(|running| running.job.progress()?.left)
                .filter(|left| left.as_secs() > 0)
                .map_or(String::new(), |left| {
                    format!(" Faltam {}.", human_time(left))
                });
            (theme::BLUE, format!("{doing}{left}"))
        } else if self.connected {
            let pages = match (self.settings.work, count) {
                (_, 0) => String::new(),
                (Work::Image, _) => " • imagem pronta".to_owned(),
                (Work::Document, 1) => " • 1 página pronta".to_owned(),
                (Work::Document, _) => format!(" • {count} páginas prontas"),
            };
            (
                theme::DOT,
                format!("Scanner pronto • Epson Perfection V39 II ({link}){pages}"),
            )
        } else {
            (
                theme::RED,
                "Scanner não encontrado. Confira o cabo USB.".to_owned(),
            )
        };
        let settings = &self.settings;
        let kind = match settings.format {
            Format::Pdf if settings.multi_page && settings.work == Work::Document => "PDF Único",
            Format::Pdf => "Um PDF por página",
            other => other.name(),
        };
        let cancel = self
            .running
            .as_ref()
            .filter(|running| !running.job.is_cancelled())
            .map(|_| {
                button(text("Cancelar").size(SMALL))
                    .padding([1, 8])
                    .style(theme::gray)
                    .on_press(Message::Cancel)
            });
        row![
            circle(color, 7.0),
            faint_owned(state),
            cancel,
            space().width(Fill),
            faint_owned(format!(
                "Destino: {}/ • {kind}",
                output::short_path(&self.folder)
            )),
        ]
        .spacing(7)
        .height(23)
        .padding([0, 12])
        .align_y(Center)
        .into()
    }

    /// Menu perto do botão que o abriu.
    fn menu(&self, menu: Menu) -> Element<'_, Message> {
        let entry = |label: &'static str, note: &'static str, message: Option<Message>| {
            button(
                row![
                    text(label).size(BODY).width(Fill),
                    text(note).size(SMALL).color(theme::FAINT)
                ]
                .spacing(16)
                .align_y(Center),
            )
            .width(Fill)
            .padding([5, 10])
            .style(theme::flat(theme::TEXT))
            .on_press_maybe(message)
        };
        let can_save = self.can_save();
        let (entries, width, place) = match menu {
            Menu::Main => (
                column![
                    entry(
                        "Prévia",
                        "Ctrl+P",
                        self.is_ready().then_some(Message::Preview)
                    ),
                    entry(
                        "Digitalizar",
                        "Ctrl+Enter",
                        self.is_ready().then_some(Message::Scan)
                    ),
                    entry("Salvar", "Ctrl+S", can_save.then_some(Message::Save)),
                    entry("Abrir pasta de destino", "", Some(Message::OpenFolder)),
                    rule::horizontal(1).style(line),
                    entry("Aumentar a interface", "Ctrl +", Some(Message::Scale(0.1))),
                    entry("Diminuir a interface", "Ctrl −", Some(Message::Scale(-0.1))),
                    rule::horizontal(1).style(line),
                    entry("Versão", env!("CARGO_PKG_VERSION"), None),
                ],
                230,
                (Right, Top, Padding::new(8.0).top(40)),
            ),
            Menu::Profile => (
                column![
                    entry(
                        "Guardar os ajustes neste perfil",
                        "",
                        Some(Message::SaveProfile)
                    ),
                    entry(
                        "Restaurar o perfil original",
                        "",
                        Some(Message::RestoreProfile)
                    ),
                ],
                220,
                (iced::Left, Top, Padding::new(8.0).top(84).left(130)),
            ),
            Menu::Save => (
                column![
                    entry(
                        "Salvar como…",
                        "Ctrl+Shift+S",
                        can_save.then_some(Message::SaveAs)
                    ),
                    entry(
                        "Mudar a pasta de destino…",
                        "",
                        (!self.choosing).then_some(Message::ChooseFolder)
                    ),
                    entry("Abrir pasta de destino", "", Some(Message::OpenFolder)),
                ],
                230,
                (iced::Left, Bottom, Padding::new(8.0).bottom(67).left(103)),
            ),
        };
        let (across, down, padding) = place;
        let card = container(entries.spacing(2))
            .width(width)
            .padding(5)
            .style(theme::popup(Color::from_rgb8(0x50, 0x50, 0x50)));
        opaque(
            mouse_area(
                container(opaque(card))
                    .width(Fill)
                    .height(Fill)
                    .align_x(across)
                    .align_y(down)
                    .padding(padding),
            )
            .on_press(Message::Menu(None)),
        )
    }

    fn question(&self, request: Request) -> Element<'_, Message> {
        let answer = |label, message: Option<Message>| {
            button(text(label).size(BODY))
                .padding([5, 12])
                .style(theme::gray)
                .on_press_maybe(message)
        };
        let is_running = request == Request::Close && self.running.is_some();
        let (title, body, answers) = if is_running {
            (
                "Ainda estou digitalizando",
                "Se fechar, o que não foi salvo se perde. A janela espera o scanner \
                 terminar a página para o carro voltar.",
                row![answer("Cancelar e fechar", Some(Message::CancelAndClose))],
            )
        } else {
            (
                "Há páginas que não foram salvas",
                "Se continuar sem salvar, elas se perdem.",
                row![
                    button(text("Salvar").size(BODY))
                        .padding([5, 12])
                        .style(theme::filled(theme::GREEN, theme::RADIUS))
                        .on_press_maybe((!self.is_busy()).then_some(Message::SaveFirst)),
                    answer("Descartar", Some(Message::Discard)),
                ],
            )
        };
        let card = container(
            column![
                text(title).size(14).font(theme::BOLD),
                text(body).size(BODY),
                answers
                    .push(answer("Voltar", Some(Message::Back)))
                    .spacing(8),
            ]
            .spacing(12),
        )
        .width(340)
        .padding(18)
        .style(theme::popup(theme::LINE));
        opaque(mouse_area(center(opaque(card)).style(theme::backdrop)).on_press(Message::Back))
    }
}

/// Uma das opções lado a lado.
struct Segment {
    icon: Option<char>,
    label: &'static str,
    /// Largura em relação às outras.
    width: u16,
    is_selected: bool,
    on_press: Message,
}

fn segments<'a, const N: usize>(all: [Segment; N]) -> Element<'a, Message> {
    let mut bar = Row::new().height(FIELD);
    let mut was_selected = true;
    for segment in all {
        // A escolhida já tem contorno, então dispensa a divisória.
        if !was_selected && !segment.is_selected {
            bar = bar.push(rule::vertical(1).style(line));
        }
        was_selected = segment.is_selected;
        let label = row![
            segment.icon.map(|code| icon(code, 13.0)),
            text(segment.label).size(BODY)
        ]
        .spacing(6)
        .align_y(Center);
        bar = bar.push(
            button(center(label))
                .width(Length::FillPortion(segment.width))
                .height(Fill)
                .padding(0)
                .style(theme::segment(segment.is_selected))
                .on_press(segment.on_press),
        );
    }
    container(bar).style(theme::field).into()
}

fn heading(label: &str) -> Element<'_, Message> {
    text(label).size(HEADING).font(theme::BOLD).into()
}

fn faint(label: &str) -> Element<'_, Message> {
    text(label).size(SMALL).color(theme::FAINT).into()
}

fn faint_owned<'a>(label: String) -> Element<'a, Message> {
    text(label).size(SMALL).color(theme::FAINT).into()
}

fn icon<'a>(code: char, size: f32) -> widget::Text<'a> {
    text(code.to_string())
        .font(theme::ICONS)
        .size(size)
        .line_height(1.0)
}

fn line(_: &iced::Theme) -> rule::Style {
    rule::Style {
        color: theme::LINE,
        radius: 0.0.into(),
        fill_mode: rule::FillMode::Full,
        snap: true,
    }
}

fn separator<'a>() -> Element<'a, Message> {
    container(rule::horizontal(1).style(line))
        .padding(Padding::ZERO.top(12).bottom(12.5))
        .into()
}

/// Rótulo à esquerda e campo à direita.
fn option<'a>(label: &'a str, field: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    row![text(label).size(BODY).width(Fill), field.into()]
        .align_y(Center)
        .into()
}

fn arrow() -> pick_list::Handle<iced::Font> {
    pick_list::Handle::Static(pick_list::Icon {
        font: theme::ICONS,
        code_point: DOWN,
        size: Some(15.0.into()),
        line_height: text::LineHeight::default(),
        shaping: text::Shaping::Basic,
    })
}

fn list<'a, T: Clone + PartialEq + ToString + 'a>(
    options: Vec<T>,
    selected: T,
    on_select: impl Fn(T) -> Message + 'a,
) -> pick_list::PickList<'a, T, Vec<T>, T, Message> {
    let variant = options.iter().position(|option| *option == selected);
    pick_list(options, Some(selected), on_select)
        .text_size(BODY)
        .text_line_height(text::LineHeight::Absolute(14.0.into()))
        .padding([6.0, 9.0])
        .handle(arrow())
        .menu_style(theme::choice_menu)
        .style(theme::choice(variant.unwrap_or(0)))
}

fn check<'a>(
    label: &'a str,
    is_checked: bool,
    is_enabled: bool,
    change: fn(bool) -> Change,
) -> Element<'a, Message> {
    checkbox(is_checked)
        .label(label)
        .size(13)
        .spacing(6)
        .text_size(BODY)
        .icon(checkbox::Icon {
            font: theme::ICONS,
            code_point: CHECK,
            size: Some(12.0.into()),
            line_height: text::LineHeight::Absolute(13.0.into()),
            shaping: text::Shaping::Basic,
        })
        .style(theme::check)
        .on_toggle_maybe(is_enabled.then_some(move |is_on| Message::Change(change(is_on))))
        .into()
}

/// Caixa e chave do mesmo ajuste, como no desenho.
fn checked_switch<'a>(
    label: &'a str,
    is_on: bool,
    is_enabled: bool,
    change: fn(bool) -> Change,
) -> Element<'a, Message> {
    row![
        check(label, is_on, is_enabled, change),
        space().width(Fill),
        toggler(is_on)
            .size(16)
            .style(theme::switch)
            .on_toggle_maybe(is_enabled.then_some(move |is_on| Message::Change(change(is_on)))),
    ]
    .align_y(Center)
    .into()
}

/// Ajuste com o valor escrito à direita. Ctrl + clique volta a `neutral`.
fn level<'a>(
    label: &'a str,
    range: std::ops::RangeInclusive<i32>,
    value: i32,
    neutral: i32,
    shown: String,
    change: fn(i32) -> Change,
) -> Element<'a, Message> {
    row![
        text(label).size(BODY).width(61),
        slider(range, value, move |value| Message::Change(change(value)))
            .default(neutral)
            .height(15)
            .style(theme::slide(true)),
        text(shown).size(BODY).width(35).align_x(Right),
    ]
    .align_y(Center)
    .into()
}

/// Botão da largura disponível, com ícone.
fn action<'a>(
    code: char,
    label: &'a str,
    style: impl Fn(&iced::Theme, button::Status) -> button::Style + 'a,
    on_press: Option<Message>,
) -> Element<'a, Message> {
    let label = row![
        icon(code, 13.0),
        text(label).size(HEADING).font(theme::BOLD)
    ]
    .spacing(6)
    .align_y(Center);
    button(center(label))
        .width(Fill)
        .height(FIELD)
        .padding(0)
        .style(style)
        .on_press_maybe(on_press)
        .into()
}

fn tool<'a>(
    code: char,
    label: &'a str,
    on_press: Option<Message>,
    about: &'a str,
) -> Element<'a, Message> {
    let label = row![
        icon(code, 13.0),
        (!label.is_empty()).then(|| text(label).size(BODY))
    ]
    .spacing(6)
    .align_y(Center);
    hint(
        button(label)
            .padding([5, 7])
            .style(theme::flat(theme::TEXT))
            .on_press_maybe(on_press)
            .into(),
        about,
        tooltip::Position::Bottom,
    )
}

fn hint<'a>(
    content: Element<'a, Message>,
    about: &'a str,
    position: tooltip::Position,
) -> Element<'a, Message> {
    let about = container(text(about).size(SMALL))
        .padding([4, 8])
        .style(theme::popup(theme::LINE));
    tooltip(content, about, position)
        .delay(Duration::from_millis(500))
        .into()
}

fn circle<'a>(color: Color, size: f32) -> Element<'a, Message> {
    container(space().width(size).height(size))
        .style(move |_| container::Style {
            border: border::rounded(size / 2.0),
            ..container::background(color)
        })
        .into()
}

/// Bolinha de estado seguida do texto.
fn dot(color: Color, label: &str) -> Element<'_, Message> {
    row![circle(color, 7.0), faint(label)]
        .spacing(4)
        .align_y(Center)
        .into()
}

/// Bordas que mudam o tamanho da janela.
fn edges<'a>() -> Element<'a, Message> {
    use window::Direction;
    let edge = |direction, width: Length, height: Length, interaction| {
        mouse_area(space().width(width).height(height))
            .interaction(interaction)
            .on_press(Message::Window(WindowAction::Resize(direction)))
    };
    let thin = Length::Fixed(EDGE);
    let (up, side) = (
        mouse::Interaction::ResizingVertically,
        mouse::Interaction::ResizingHorizontally,
    );
    let (falling, rising) = (
        mouse::Interaction::ResizingDiagonallyDown,
        mouse::Interaction::ResizingDiagonallyUp,
    );
    column![
        row![
            edge(Direction::NorthWest, thin, thin, falling),
            edge(Direction::North, Fill, thin, up),
            edge(Direction::NorthEast, thin, thin, rising),
        ],
        row![
            edge(Direction::West, thin, Fill, side),
            space().width(Fill).height(Fill),
            edge(Direction::East, thin, Fill, side),
        ],
        row![
            edge(Direction::SouthWest, thin, thin, rising),
            edge(Direction::South, Fill, thin, up),
            edge(Direction::SouthEast, thin, thin, falling),
        ],
    ]
    .into()
}

fn describe(name: &str, (width, height): (usize, usize), dpi: u16, tone: Tone) -> String {
    format!(
        "{name} • {width} × {height} px ({dpi} DPI) • {}",
        tone.name()
    )
}

#[allow(clippy::cast_precision_loss)]
fn human_size(bytes: usize) -> String {
    let megabytes = bytes as f64 / 1_000_000.0;
    if megabytes < 0.1 {
        format!("{} KB", bytes.div_ceil(1000))
    } else if megabytes < 100.0 {
        format!("{megabytes:.1} MB")
    } else {
        format!("{megabytes:.0} MB")
    }
}

fn human_time(time: Duration) -> String {
    match time.as_secs() {
        seconds @ 0..60 => format!("{seconds} s"),
        seconds => format!("{} min {:02} s", seconds / 60, seconds % 60),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_easy_to_read() {
        assert_eq!(human_time(Duration::from_secs(42)), "42 s");
        assert_eq!(human_time(Duration::from_secs(403)), "6 min 43 s");
        assert_eq!(human_size(3_800_000), "3.8 MB");
        assert_eq!(human_size(40_100), "41 KB");
        assert_eq!(
            describe("Página 1", (2480, 3508), 300, Tone::Color),
            "Página 1 • 2480 × 3508 px (300 DPI) • Colorido"
        );
    }
}
