//! Área central: a imagem, o recorte e a linha de varredura.

use iced::alignment::Vertical;
use iced::keyboard::{self, Modifiers};
use iced::widget::canvas::{self, Action, Event, Frame, Geometry, Path, Stroke, Text};
use iced::widget::{Stack, image, space, text};
use iced::{Element, Fill, Point, Rectangle, Renderer, Size, Theme, Vector, mouse};
use v39ii_core::{Area, MAX_HEIGHT_MM, MAX_WIDTH_MM};

use crate::crop::{self, Grab};
use crate::settings::Paper;
use crate::theme;

pub const MAX_ZOOM: f32 = 8.0;
/// Espaço em volta da imagem.
const MARGIN: f32 = 16.0;
/// Quanto uma volta da roda do mouse anda ou aproxima.
const LINE_HEIGHT: f32 = 50.0;
const WHEEL_ZOOM: f32 = 1.15;

/// Que parte da imagem aparece.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewpoint {
    /// 1 mostra a imagem inteira.
    pub zoom: f32,
    /// Distância entre o centro da imagem e o da área.
    offset: Vector,
}

impl Default for Viewpoint {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            offset: Vector::ZERO,
        }
    }
}

impl Viewpoint {
    /// Aproxima em torno do centro da área.
    pub fn zoomed(self, factor: f32) -> Self {
        let zoom = (self.zoom * factor).clamp(1.0, MAX_ZOOM);
        Self {
            zoom,
            offset: self.offset * (zoom / self.zoom),
        }
    }

    /// Aproximação exata, em torno do centro.
    pub fn at_zoom(self, zoom: f32) -> Self {
        self.zoomed(zoom / self.zoom)
    }

    /// Aproxima sem tirar do lugar o ponto a `from_center` do centro.
    fn zoomed_at(self, factor: f32, from_center: Vector) -> Self {
        let next = self.zoomed(factor);
        let scale = next.zoom / self.zoom;
        Self {
            offset: next.offset + from_center * (1.0 - scale),
            ..next
        }
    }

    fn moved(self, by: Vector) -> Self {
        Self {
            offset: self.offset + by,
            ..self
        }
    }

    /// Não deixa a imagem sair da área.
    fn limited(self, area: Size, image: Size) -> Self {
        let full = fitted(area, image) * self.zoom;
        let limit = |full: f32, area: f32| ((full + 2.0 * MARGIN - area) / 2.0).max(0.0);
        let (x, y) = (
            limit(full.width, area.width),
            limit(full.height, area.height),
        );
        Self {
            offset: Vector::new(self.offset.x.clamp(-x, x), self.offset.y.clamp(-y, y)),
            ..self
        }
    }

    /// Onde a imagem fica na área.
    fn place(self, area: Size, image: Size) -> Rectangle {
        let view = self.limited(area, image);
        let size = fitted(area, image) * view.zoom;
        Rectangle::new(
            Point::new(
                (area.width - size.width) / 2.0 + view.offset.x,
                (area.height - size.height) / 2.0 + view.offset.y,
            ),
            size,
        )
    }
}

/// Maior tamanho com a proporção de `image` que cabe em `area`.
fn fitted(area: Size, image: Size) -> Size {
    let scale = ((area.width - 2.0 * MARGIN) / image.width)
        .min((area.height - 2.0 * MARGIN) / image.height);
    image * scale.max(0.01)
}

/// O que mostrar.
#[derive(Clone, Copy)]
pub struct Stage<'a> {
    pub picture: Option<&'a image::Allocation>,
    /// Aparece no lugar da imagem que falta.
    pub hint: &'static str,
    /// `true` no vidro, que tem recorte; `false` no resultado.
    pub is_glass: bool,
    pub crop: Option<Area>,
    /// O recorte pode mudar agora.
    pub editable: bool,
    /// Fração da imagem que já chegou.
    pub scanned: Option<f32>,
    pub viewpoint: Viewpoint,
}

/// O que a pessoa fez com o mouse.
#[derive(Clone, Copy, Debug)]
pub enum Gesture {
    Crop(Option<Area>),
    Look(Viewpoint),
}

impl<'a> Stage<'a> {
    pub fn view(self) -> Element<'a, Gesture> {
        // O Iced desenha as imagens de uma camada por cima das formas dela, por
        // isso o recorte fica em outra. A primeira, vazia, está aqui porque só
        // as seguintes cortam a imagem na borda da área sem placa de vídeo.
        Stack::new()
            .push(space().width(Fill).height(Fill))
            .push(canvas::Canvas::new(Picture(self)).width(Fill).height(Fill))
            .push(canvas::Canvas::new(Overlay(self)).width(Fill).height(Fill))
            .into()
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
    fn image_size(&self) -> Size {
        match self.picture {
            Some(picture) if !self.is_glass => {
                let size = picture.size();
                Size::new(size.width as f32, size.height as f32)
            }
            _ => Size::new(MAX_WIDTH_MM as f32, MAX_HEIGHT_MM as f32),
        }
    }

    fn place(&self, area: Size) -> Rectangle {
        self.viewpoint.place(area, self.image_size())
    }
}

struct Picture<'a>(Stage<'a>);

impl canvas::Program<Gesture> for Picture<'_> {
    type State = ();

    fn draw(
        &self,
        (): &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let place = self.0.place(bounds.size());
        if let Some(picture) = self.0.picture {
            frame.draw_image(place, canvas::Image::new(picture.handle().clone()));
        } else if self.0.is_glass {
            frame.fill_rectangle(place.position(), place.size(), theme::GLASS);
        }
        vec![frame.into_geometry()]
    }
}

struct Overlay<'a>(Stage<'a>);

#[derive(Default)]
pub struct Pointer {
    drag: Option<Drag>,
    modifiers: Modifiers,
}

#[derive(Clone, Copy)]
enum Drag {
    /// Guarda também o recorte de antes, para desfazer um clique sem querer.
    Crop(Grab, Option<Area>),
    /// Guarda a última posição do mouse.
    Pan(Point),
}

impl canvas::Program<Gesture> for Overlay<'_> {
    type State = Pointer;

    fn update(
        &self,
        pointer: &mut Pointer,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Gesture>> {
        let stage = &self.0;
        let glass = stage.place(bounds.size());
        let look = |viewpoint: Viewpoint| {
            let viewpoint = viewpoint.limited(bounds.size(), stage.image_size());
            Some(Action::publish(Gesture::Look(viewpoint)).and_capture())
        };
        if !stage.editable && matches!(pointer.drag, Some(Drag::Crop(..))) {
            pointer.drag = None;
        }
        match event {
            Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) => {
                pointer.modifiers = *modifiers;
                None
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let at = cursor.position_in(bounds)?;
                if !stage.is_glass {
                    pointer.drag = Some(Drag::Pan(at));
                } else if stage.editable {
                    pointer.drag = Some(Drag::Crop(crop::grab(glass, stage.crop, at), stage.crop));
                }
                Some(Action::capture())
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                // Continua valendo com o mouse fora da área.
                let at = cursor.position_from(bounds.position())?;
                match pointer.drag? {
                    Drag::Crop(grab, _) => {
                        let area = crop::drag(glass, stage.crop, grab, at);
                        Some(Action::publish(Gesture::Crop(Some(area))).and_capture())
                    }
                    Drag::Pan(last) => {
                        pointer.drag = Some(Drag::Pan(at));
                        look(stage.viewpoint.moved(at - last))
                    }
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                match pointer.drag.take()? {
                    Drag::Crop(Grab::Corner(_), before)
                        if stage.crop.is_none_or(crop::is_too_small) =>
                    {
                        Some(Action::publish(Gesture::Crop(before)).and_capture())
                    }
                    _ => Some(Action::capture()),
                }
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                let at = cursor.position_in(bounds)?;
                let by = match *delta {
                    mouse::ScrollDelta::Lines { x, y } => Vector::new(x, y) * LINE_HEIGHT,
                    mouse::ScrollDelta::Pixels { x, y } => Vector::new(x, y),
                };
                if pointer.modifiers.command() {
                    let center = Point::new(bounds.width / 2.0, bounds.height / 2.0);
                    let factor = WHEEL_ZOOM.powf(by.y / LINE_HEIGHT);
                    look(stage.viewpoint.zoomed_at(factor, at - center))
                } else {
                    look(stage.viewpoint.moved(by))
                }
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        _pointer: &Pointer,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let place = self.0.place(bounds.size());
        if self.0.picture.is_none() {
            frame.fill_text(Text {
                content: self.0.hint.to_owned(),
                position: frame.center(),
                color: if self.0.is_glass {
                    iced::Color::from_rgb8(0x50, 0x50, 0x50)
                } else {
                    theme::FAINT
                },
                size: 12.0.into(),
                font: theme::FONT,
                align_x: text::Alignment::Center,
                align_y: Vertical::Center,
                ..Text::default()
            });
        }
        if let Some(scanned) = self.0.scanned {
            draw_scan_line(&mut frame, place, scanned);
        }
        if self.0.is_glass
            && let Some(area) = self.0.crop
        {
            draw_crop(&mut frame, place, area);
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        pointer: &Pointer,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        let stage = &self.0;
        let hovered = cursor.position_in(bounds);
        match (pointer.drag, hovered) {
            (Some(Drag::Pan(_)), _) => mouse::Interaction::Grabbing,
            (Some(Drag::Crop(Grab::Move(_), _)), _) => mouse::Interaction::Move,
            (Some(Drag::Crop(Grab::Corner(_), _)), _) => mouse::Interaction::Crosshair,
            (None, Some(_)) if !stage.is_glass => mouse::Interaction::Grab,
            (None, Some(at)) if stage.editable => {
                match crop::grab(stage.place(bounds.size()), stage.crop, at) {
                    Grab::Move(_) => mouse::Interaction::Move,
                    Grab::Corner(_) => mouse::Interaction::Crosshair,
                }
            }
            _ => mouse::Interaction::default(),
        }
    }
}

/// Marca até onde a imagem já chegou.
fn draw_scan_line(frame: &mut Frame, place: Rectangle, scanned: f32) {
    if scanned >= 1.0 {
        return;
    }
    let y = place.y + place.height * scanned;
    for (height, alpha) in [(18.0, 0.12), (9.0, 0.25), (2.0, 1.0)] {
        frame.fill_rectangle(
            Point::new(place.x, y - height / 2.0),
            Size::new(place.width, height),
            theme::SCAN_LINE.scale_alpha(alpha),
        );
    }
}

/// Escurece o que fica de fora, contorna o recorte e mostra as medidas.
fn draw_crop(frame: &mut Frame, glass: Rectangle, area: Area) {
    let chosen = crop::rect(glass, area);
    let (right, bottom) = (chosen.x + chosen.width, chosen.y + chosen.height);
    let glass_right = glass.x + glass.width;
    let shade = iced::Color::BLACK.scale_alpha(0.47);
    for (x, y, width, height) in [
        (glass.x, glass.y, glass.width, chosen.y - glass.y),
        (
            glass.x,
            bottom,
            glass.width,
            glass.y + glass.height - bottom,
        ),
        (glass.x, chosen.y, chosen.x - glass.x, chosen.height),
        (right, chosen.y, glass_right - right, chosen.height),
    ] {
        if width > 0.0 && height > 0.0 {
            frame.fill_rectangle(Point::new(x, y), Size::new(width, height), shade);
        }
    }
    frame.stroke(
        &Path::rectangle(chosen.position(), chosen.size()),
        Stroke {
            line_dash: canvas::LineDash {
                segments: &[5.0, 2.5],
                offset: 0,
            },
            ..Stroke::default().with_color(theme::CROP).with_width(2.0)
        },
    );
    for corner in [
        chosen.position(),
        Point::new(right, chosen.y),
        Point::new(right, bottom),
        Point::new(chosen.x, bottom),
    ] {
        for (side, color) in [(11.0, iced::Color::WHITE), (8.5, theme::CROP)] {
            frame.fill_rectangle(
                corner - Vector::new(side / 2.0, side / 2.0),
                Size::new(side, side),
                color,
            );
        }
    }

    let name = match Paper::of(area) {
        Paper::Free => String::new(),
        paper => format!(" ({})", paper.name()),
    };
    let label = format!(
        "Recorte livre: {:.0} × {:.0} mm{name}",
        area.right - area.left,
        area.bottom - area.top
    );
    // O Iced não mede o texto do desenho; esta média por letra basta.
    #[allow(clippy::cast_precision_loss)]
    let width = label.chars().count() as f32 * 4.9 + 11.0;
    let tag = Rectangle::new(
        chosen.position() + Vector::new(6.0, 6.0),
        Size::new(width, 20.0),
    );
    frame.fill(
        &Path::rounded_rectangle(tag.position(), tag.size(), 3.0.into()),
        theme::CROP,
    );
    frame.fill_text(Text {
        content: label,
        position: tag.center(),
        color: iced::Color::WHITE,
        size: 10.3.into(),
        font: theme::FONT,
        align_x: text::Alignment::Center,
        align_y: Vertical::Center,
        ..Text::default()
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Size = Size::new(832.0, 632.0);
    const IMAGE: Size = Size::new(200.0, 300.0);

    #[test]
    fn whole_image_is_centered_and_does_not_move() {
        let place = Viewpoint::default()
            .moved(Vector::new(500.0, 500.0))
            .place(AREA, IMAGE);
        assert_eq!(place.size(), Size::new(400.0, 600.0));
        assert_eq!(place.center(), Point::new(416.0, 316.0));
    }

    #[test]
    fn zoom_keeps_the_point_under_the_mouse() {
        let mouse = Vector::new(100.0, 100.0);
        let at = Point::new(416.0, 316.0) + mouse;
        let before = Viewpoint::default().zoomed(3.0);
        let after = before.zoomed_at(2.0, mouse);
        let relative = |view: Viewpoint| {
            let place = view.place(AREA, IMAGE);
            (at.x - place.x) / place.width
        };
        assert!((relative(before) - relative(after)).abs() < 0.001);
    }

    #[test]
    fn zoom_has_limits() {
        assert!((Viewpoint::default().zoomed(0.1).zoom - 1.0).abs() < f32::EPSILON);
        assert!((Viewpoint::default().zoomed(99.0).zoom - MAX_ZOOM).abs() < f32::EPSILON);
    }
}
