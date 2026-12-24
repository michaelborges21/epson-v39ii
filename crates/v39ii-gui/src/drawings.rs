//! Desenhos pequenos: o ícone do scanner, o cartão tracejado e a roda de
//! espera.

use iced::widget::canvas::{self, Canvas, Frame, Geometry, LineCap, LineDash, Path, Stroke, path};
use iced::{Color, Element, Fill, Point, Radians, Rectangle, Renderer, Size, Theme, mouse};

use crate::theme;

/// Quanto a roda anda por quadro, em radianos.
const STEP: f32 = 0.5;

#[derive(Clone, Copy)]
enum Drawing {
    Scanner,
    DashedCard,
    Spinner(usize),
}

pub fn scanner<'a, Message: 'a>() -> Element<'a, Message> {
    Canvas::new(Drawing::Scanner).width(21).height(22).into()
}

pub fn dashed_card<'a, Message: 'a>() -> Element<'a, Message> {
    Canvas::new(Drawing::DashedCard)
        .width(Fill)
        .height(Fill)
        .into()
}

pub fn spinner<'a, Message: 'a>(frame: usize) -> Element<'a, Message> {
    Canvas::new(Drawing::Spinner(frame))
        .width(34)
        .height(34)
        .into()
}

impl<Message> canvas::Program<Message> for Drawing {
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
        match self {
            Self::Scanner => draw_scanner(&mut frame),
            Self::DashedCard => {
                let size = bounds.size() - Size::new(2.0, 2.0);
                frame.stroke(
                    &Path::rounded_rectangle(Point::new(1.0, 1.0), size, 7.0.into()),
                    Stroke {
                        line_dash: LineDash {
                            segments: &[5.0, 3.0],
                            offset: 0,
                        },
                        ..Stroke::default()
                            .with_color(Color::from_rgb8(0x5a, 0x5a, 0x5a))
                            .with_width(1.5)
                    },
                );
            }
            Self::Spinner(step) => draw_spinner(&mut frame, *step),
        }
        vec![frame.into_geometry()]
    }
}

/// Tampa aberta em cima e o vidro azul embaixo.
fn draw_scanner(frame: &mut Frame) {
    let body = Color::from_rgb8(0xc9, 0xc5, 0xbe);
    let mut block = |x: f32, y: f32, width: f32, height: f32, radius: f32, color: Color| {
        frame.fill(
            &Path::rounded_rectangle(Point::new(x, y), Size::new(width, height), radius.into()),
            color,
        );
    };
    block(1.5, 0.5, 18.0, 6.5, 2.0, body);
    block(3.0, 3.5, 15.0, 8.0, 0.5, Color::from_rgb8(0x4a, 0x48, 0x47));
    block(0.5, 13.5, 20.0, 8.0, 2.0, body);
    block(
        2.8,
        10.5,
        15.4,
        7.8,
        0.5,
        Color::from_rgb8(0x1c, 0x2a, 0x38),
    );
    block(
        3.6,
        10.8,
        13.8,
        6.6,
        0.5,
        Color::from_rgb8(0x6f, 0xc4, 0xf5),
    );
}

#[allow(clippy::cast_precision_loss)]
fn draw_spinner(frame: &mut Frame, step: usize) {
    let center = frame.center();
    let radius = frame.width() / 2.0 - 3.0;
    frame.stroke(
        &Path::circle(center, radius),
        Stroke::default().with_color(theme::LINE).with_width(3.0),
    );
    let start = (step % 1000) as f32 * STEP;
    let arc = Path::new(|builder| {
        builder.arc(path::Arc {
            center,
            radius,
            start_angle: Radians(start),
            end_angle: Radians(start + 1.8),
        });
    });
    frame.stroke(
        &arc,
        Stroke {
            line_cap: LineCap::Round,
            ..Stroke::default().with_color(theme::SWITCH).with_width(3.0)
        },
    );
}
