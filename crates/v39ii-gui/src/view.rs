//! O que a janela mostra: painel de ajustes, ferramentas, vidro e estado.

use std::env;
use std::fmt;
use std::path::Path;
use std::time::Duration;

use iced::widget::{
    Row, button, center, column, container, mouse_area, opaque, pick_list, progress_bar, row, rule,
    scrollable, space, stack, text, tooltip,
};
use iced::{Center, Color, Element, Fill, Font, font};
use v39ii_core::{Area, ColorMode, RESOLUTIONS, simulation_enabled};

use crate::app::{App, Message, Request, View};
use crate::crop;
use crate::stage::{Stage, Viewpoint};
use crate::theme;

const BOLD: Font = Font {
    weight: font::Weight::Bold,
    ..Font::DEFAULT
};
const BODY: f32 = 14.0;
const SMALL: f32 = 12.0;
const SIDEBAR: f32 = 310.0;
const PADDING: f32 = 12.0;
/// Quanto cada clique no zoom aumenta ou diminui.
const ZOOM_STEP: f32 = 1.25;

/// Opção da lista de tamanhos.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Paper {
    WholeGlass,
    Ready(&'static str, f64, f64),
    Free,
}

impl fmt::Display for Paper {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WholeGlass => f.write_str("Vidro inteiro"),
            Self::Ready(name, width, height) => {
                write!(f, "{name} ({width:.0} × {height:.0} mm)")
            }
            Self::Free => f.write_str("Livre"),
        }
    }
}

impl Paper {
    fn of(crop: Option<Area>) -> Self {
        let Some(area) = crop else {
            return Self::WholeGlass;
        };
        let name = crop::name(area);
        crop::SIZES
            .into_iter()
            .find(|(size, ..)| Some(*size) == name)
            .map_or(Self::Free, |(name, w, h)| Self::Ready(name, w, h))
    }

    fn choose(self) -> Message {
        Message::Crop(match self {
            Self::Ready(_, width, height) => Some(crop::sized(width, height)),
            Self::WholeGlass | Self::Free => None,
        })
    }
}

impl App {
    pub fn view(&self) -> Element<'_, Message> {
        let sidebar = container(column![
            self.header(),
            rule::horizontal(1),
            scrollable(self.scan_options()).height(Fill),
            rule::horizontal(1),
            self.actions(),
        ])
        .width(SIDEBAR)
        .height(Fill)
        .style(theme::panel);
        let main = column![
            container(self.toolbar()).width(Fill).style(theme::panel),
            container(self.stage())
                .width(Fill)
                .height(Fill)
                .clip(true)
                .style(theme::canvas),
        ];
        let window = column![
            row![sidebar, main].height(Fill),
            container(self.status_bar()).width(Fill).style(theme::panel),
        ];
        match self.question {
            Some(request) => stack![window, self.question(request)].into(),
            None => window.into(),
        }
    }

    fn header(&self) -> Element<'_, Message> {
        let state = if simulation_enabled() {
            dot(theme::BLUE, "Scanner simulado")
        } else if self.connected {
            dot(theme::GREEN, "Conectado")
        } else {
            dot(theme::RED, "Não encontrado. Confira o cabo.")
        };
        column![text("Epson Perfection V39 II").size(17).font(BOLD), state]
            .spacing(6)
            .padding(PADDING)
            .into()
    }

    fn scan_options(&self) -> Element<'_, Message> {
        let enabled = !self.is_busy();
        let modes = [
            (ColorMode::Color, "Colorido"),
            (ColorMode::Gray, "Tons de cinza"),
        ]
        .map(|(mode, label)| {
            segment(
                label.to_owned(),
                self.mode == mode,
                enabled.then_some(Message::Mode(mode)),
            )
        });
        let resolutions = RESOLUTIONS.map(|dpi| {
            segment(
                dpi.to_string(),
                self.dpi == dpi,
                enabled.then_some(Message::Dpi(dpi)),
            )
        });
        let about_dpi = match self.dpi {
            ..=75 => "Rascunho",
            150 => "Tela e web",
            300 => "Padrão para documentos",
            600 => "Fotos. Arquivo grande.",
            1200 => "Atenção: demora e gera um arquivo muito grande.",
            _ => {
                "Atenção: o vidro inteiro leva uns 7 minutos e passa de 600 MB em cor. \
                 O carro parece parado, mas anda."
            }
        };
        let paper = Paper::of(self.crop);
        let papers: Element<'_, Message> = if enabled {
            let ready = crop::SIZES.map(|(name, w, h)| Paper::Ready(name, w, h));
            let options: Vec<_> = [Paper::WholeGlass].into_iter().chain(ready).collect();
            pick_list(options, Some(paper), Paper::choose)
                .text_size(BODY)
                .padding([7, 10])
                .width(Fill)
                .style(theme::choice(match paper {
                    Paper::WholeGlass => theme::LINE,
                    Paper::Ready(..) => theme::BLUE,
                    Paper::Free => theme::CROP,
                }))
                .into()
        } else {
            container(text(paper.to_string()).size(BODY))
                .padding([7, 10])
                .width(Fill)
                .style(theme::field)
                .into()
        };
        column![
            text("Ajustes de digitalização").size(BODY).font(BOLD),
            text("Modo de cor").size(BODY),
            Row::with_children(modes).spacing(2),
            space().height(2),
            text("Resolução (dpi)").size(BODY),
            Row::with_children(resolutions).spacing(2),
            faint(about_dpi),
            space().height(2),
            text("Tamanho").size(BODY),
            papers,
            faint("Ou desenhe o recorte com o mouse sobre o vidro."),
        ]
        .spacing(7)
        .padding(PADDING)
        .into()
    }

    /// Botões que ficam sempre visíveis no pé do painel.
    fn actions(&self) -> Element<'_, Message> {
        let ready = self.is_ready();
        let start = row![
            hint(
                wide("Prévia", None, ready.then_some(Message::Preview)),
                "Lê o vidro inteiro (Ctrl+P)"
            ),
            hint(
                wide(
                    "Digitalizar",
                    ready.then_some(theme::BLUE),
                    ready.then_some(Message::Scan)
                ),
                "Ctrl+Enter"
            ),
        ]
        .spacing(8);
        let bottom = if self.running.is_some() {
            self.progress()
        } else {
            let can_save = self.can_save();
            hint(
                wide(
                    if self.saving {
                        "Salvando…"
                    } else {
                        "Salvar imagem…"
                    },
                    can_save.then_some(theme::GREEN),
                    can_save.then_some(Message::Save),
                ),
                "Ctrl+S",
            )
        };
        column![self.notice(), start, bottom]
            .spacing(8)
            .padding(PADDING)
            .into()
    }

    fn notice(&self) -> Option<Element<'_, Message>> {
        match self.notice.as_ref()? {
            Ok(message) => Some(text(message).size(BODY).into()),
            Err(failure) => {
                let error = text(format!("Erro: {}", failure.message))
                    .size(BODY)
                    .color(theme::RED);
                let hint = failure
                    .hint
                    .map(|hint| text(format!("Dica: {hint}.")).size(BODY));
                Some(column![error, hint].spacing(4).into())
            }
        }
    }

    /// Toma o lugar do botão de salvar enquanto o scanner trabalha.
    fn progress(&self) -> Element<'_, Message> {
        let Some(running) = &self.running else {
            return space().into();
        };
        let cancelled = running.job.is_cancelled();
        let (fraction, label) = match running.job.progress() {
            None => (0.0, "Preparando o scanner…".to_owned()),
            // A imagem chega antes de o carro voltar à origem.
            Some(progress) if progress.fraction >= 1.0 => {
                (1.0, "O carro está voltando…".to_owned())
            }
            Some(progress) => {
                let percent = (progress.fraction * 100.0).floor();
                let left = progress.left.map_or(String::new(), |left| {
                    format!(", faltam {}", human_time(left))
                });
                (progress.fraction, format!("{percent}%{left}"))
            }
        };
        let bar = stack![
            progress_bar(0.0..=1.0, fraction)
                .girth(32)
                .style(theme::progress(cancelled)),
            center(text(label).size(BODY).color(Color::WHITE)).height(32),
        ];
        let below: Element<'_, Message> = if self.closing {
            faint("Cancelado. A janela fecha quando o carro voltar.")
        } else if cancelled {
            faint("Cancelado. O scanner termina a página para o carro voltar.")
        } else {
            row![
                small_button("Cancelar", Some(Message::Cancel)),
                faint("Não tire o cabo.")
            ]
            .spacing(8)
            .align_y(Center)
            .into()
        };
        column![bar, below].spacing(8).into()
    }

    fn toolbar(&self) -> Element<'_, Message> {
        let has_result =
            self.result.is_some() || self.running.as_ref().is_some_and(|r| !r.is_preview);
        let tab = |label, view, enabled: bool| {
            let fill = (self.view == view).then_some(theme::BLUE);
            button(text(label).size(BODY))
                .padding([5, 12])
                .style(theme::filled(fill))
                .on_press_maybe(enabled.then_some(Message::Show(view)))
        };
        let zoom = |factor| Some(Message::Look(self.viewpoint.zoomed(factor)));
        let can_clear = self.crop.is_some() && !self.is_busy();
        row![
            tab("Vidro", View::Glass, true),
            tab("Resultado", View::Result, has_result),
            space().width(10),
            small_button("−", zoom(1.0 / ZOOM_STEP)),
            text(format!("{:.0}%", self.viewpoint.zoom * 100.0)).size(BODY),
            hint(small_button("+", zoom(ZOOM_STEP)), "Ctrl + roda do mouse"),
            small_button("Ajustar à tela", Some(Message::Look(Viewpoint::default()))),
            space().width(10),
            small_button("Limpar recorte", can_clear.then_some(Message::Crop(None))),
        ]
        .spacing(6)
        .padding(8)
        .align_y(Center)
        .into()
    }

    fn stage(&self) -> Element<'_, Message> {
        let running = self.running.as_ref();
        let is_glass = self.view == View::Glass;
        // O trabalho em andamento só aparece na tela a que pertence.
        let current = running.filter(|running| running.is_preview == is_glass);
        let last = if is_glass {
            self.glass.as_ref()
        } else {
            self.result
                .as_ref()
                .and_then(|result| result.picture.as_ref())
        };
        Stage {
            picture: current
                .and_then(|running| running.picture.as_ref())
                .or(last),
            hint: if is_glass {
                "Clique em Prévia para ver o que está no vidro.\n\
                 Depois, arraste aqui para escolher só uma parte."
            } else {
                "A imagem aparece aqui conforme chega"
            },
            is_glass,
            crop: self.crop,
            editable: !self.is_busy(),
            scanned: current
                .and_then(|running| running.job.progress())
                .map(|progress| progress.fraction),
            viewpoint: self.viewpoint,
        }
        .view()
        .map(Message::Gesture)
    }

    fn status_bar(&self) -> Element<'_, Message> {
        let (color, state) = if self.running.is_some() {
            (theme::BLUE, "Digitalizando")
        } else if self.connected {
            (theme::GREEN, "Pronto")
        } else {
            (theme::RED, "Sem scanner")
        };
        let size = self.settings().image_size();
        // O PNG costuma ficar com metade dos bytes da imagem crua.
        let bytes = size.bytes_per_line * size.height / 2;
        row![
            dot(color, state),
            text(format!(
                "{} × {} px, cerca de {}",
                size.width,
                size.height,
                human_size(bytes)
            ))
            .size(BODY),
            space().width(Fill),
            text(format!("Pasta: {}", short_path(&self.folder))).size(BODY),
        ]
        .spacing(18)
        .padding([6.0, PADDING])
        .align_y(Center)
        .into()
    }

    fn question(&self, request: Request) -> Element<'_, Message> {
        let (title, body, answers) = if request == Request::Close && self.running.is_some() {
            (
                "Ainda estou digitalizando",
                "Se fechar, a imagem se perde. A janela espera o scanner terminar \
                 a página para o carro voltar.",
                row![small_button(
                    "Cancelar e fechar",
                    Some(Message::CancelAndClose)
                )],
            )
        } else {
            (
                "A digitalização não foi salva",
                "Se continuar sem salvar, a imagem se perde.",
                row![
                    small_button("Salvar…", self.can_save().then_some(Message::SaveFirst)),
                    small_button("Descartar", Some(Message::Discard)),
                ],
            )
        };
        let card = container(
            column![
                text(title).size(17).font(BOLD),
                text(body).size(BODY),
                answers
                    .push(small_button("Voltar", Some(Message::Back)))
                    .spacing(8),
            ]
            .spacing(14),
        )
        .width(400)
        .padding(20)
        .style(theme::card);
        opaque(mouse_area(center(opaque(card)).style(theme::backdrop)).on_press(Message::Back))
    }
}

/// Botão da largura disponível, com o texto no centro.
fn wide<'a>(
    label: &'a str,
    fill: Option<Color>,
    on_press: Option<Message>,
) -> Element<'a, Message> {
    button(text(label).size(BODY).width(Fill).align_x(Center))
        .width(Fill)
        .padding(7)
        .style(theme::filled(fill))
        .on_press_maybe(on_press)
        .into()
}

/// Um dos botões lado a lado em que só um fica marcado.
fn segment<'a>(label: String, selected: bool, on_press: Option<Message>) -> Element<'a, Message> {
    button(text(label).size(BODY).width(Fill).align_x(Center))
        .width(Fill)
        .padding([6, 0])
        .style(theme::filled(selected.then_some(theme::BLUE)))
        .on_press_maybe(on_press)
        .into()
}

fn small_button(label: &str, on_press: Option<Message>) -> Element<'_, Message> {
    button(text(label).size(BODY))
        .padding([5, 10])
        .style(theme::filled(None))
        .on_press_maybe(on_press)
        .into()
}

fn hint<'a>(content: Element<'a, Message>, about: &'a str) -> Element<'a, Message> {
    let about = container(text(about).size(SMALL))
        .padding([4, 8])
        .style(theme::card);
    tooltip(content, about, tooltip::Position::Top).into()
}

fn faint(content: &str) -> Element<'_, Message> {
    text(content).size(SMALL).color(theme::FAINT).into()
}

/// Bolinha de estado seguida do texto.
fn dot(color: Color, label: &str) -> Element<'_, Message> {
    let circle = container(space().width(8).height(8)).style(move |_| container::Style {
        border: iced::border::rounded(4),
        ..container::background(color)
    });
    row![circle, text(label).size(BODY)]
        .spacing(7)
        .align_y(Center)
        .into()
}

/// Troca a pasta pessoal por `~`.
fn short_path(path: &Path) -> String {
    match env::home_dir().and_then(|home| path.strip_prefix(home).ok().map(Path::to_owned)) {
        Some(rest) => Path::new("~").join(rest).display().to_string(),
        None => path.display().to_string(),
    }
}

fn human_size(bytes: usize) -> String {
    match bytes / 1_000_000 {
        0 => "1 MB".to_owned(),
        megabytes => format!("{megabytes} MB"),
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
    fn time_is_easy_to_read() {
        assert_eq!(human_time(Duration::from_secs(42)), "42 s");
        assert_eq!(human_time(Duration::from_secs(403)), "6 min 43 s");
    }

    #[test]
    fn list_shows_the_size_of_the_crop() {
        assert_eq!(Paper::of(None), Paper::WholeGlass);
        let a4 = Paper::of(Some(crop::sized(210.0, 297.0)));
        assert_eq!(a4.to_string(), "A4 (210 × 297 mm)");
        assert_eq!(Paper::of(Some(crop::sized(50.0, 50.0))), Paper::Free);
    }
}
