//! Área de recorte sobre o vidro, em milímetros.

use iced::{Point, Rectangle, Size};
use v39ii_core::{Area, MAX_HEIGHT_MM, MAX_WIDTH_MM};

/// Menor recorte, em milímetros.
const MIN_MM: f64 = 5.0;
/// Distância do canto, em pontos da tela, que ainda o pega.
const CORNER_REACH: f32 = 12.0;

/// Um recorte que cobre mais do que isto do vidro mal teria para onde ir. Nele,
/// arrastar por dentro desenha outro em vez de mover.
const ALMOST_WHOLE: f64 = 0.85;

/// Ponto do vidro: distância da esquerda e do topo.
type Place = (f64, f64);

/// O que o mouse está arrastando.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Grab {
    /// Um canto. Guarda o oposto, que fica parado. Vale também para um recorte
    /// novo, que começa como um canto.
    Corner(Place),
    /// O recorte inteiro. Guarda a distância do mouse ao canto de cima.
    Move(Place),
}

/// Decide o que pegar quando o botão do mouse desce em `at`.
pub fn grab(glass: Rectangle, crop: Option<Area>, at: Point) -> Grab {
    let point = to_mm(glass, at);
    let Some(area) = crop else {
        return Grab::Corner(point);
    };
    let corners = [
        ((area.left, area.top), (area.right, area.bottom)),
        ((area.right, area.top), (area.left, area.bottom)),
        ((area.left, area.bottom), (area.right, area.top)),
        ((area.right, area.bottom), (area.left, area.top)),
    ];
    let near = corners
        .iter()
        .find(|(corner, _)| to_screen(glass, *corner).distance(at) <= CORNER_REACH);
    if let Some((_, opposite)) = near {
        Grab::Corner(*opposite)
    } else if rect(glass, area).contains(at) && !is_almost_whole(area) {
        Grab::Move((point.0 - area.left, point.1 - area.top))
    } else {
        Grab::Corner(point)
    }
}

/// Recorte depois de arrastar até `to`, sempre dentro do vidro.
pub fn drag(glass: Rectangle, crop: Option<Area>, grab: Grab, to: Point) -> Area {
    let (x, y) = to_mm(glass, to);
    match (grab, crop) {
        (Grab::Move((dx, dy)), Some(area)) => {
            let (width, height) = (area.right - area.left, area.bottom - area.top);
            let left = (x - dx).clamp(0.0, (MAX_WIDTH_MM - width).max(0.0));
            let top = (y - dy).clamp(0.0, (MAX_HEIGHT_MM - height).max(0.0));
            Area {
                left,
                top,
                right: left + width,
                bottom: top + height,
            }
        }
        (Grab::Corner((ox, oy)) | Grab::Move((ox, oy)), _) => Area {
            left: x.min(ox),
            top: y.min(oy),
            right: x.max(ox),
            bottom: y.max(oy),
        },
    }
}

/// Um recorte tão pequeno foi um clique, não uma escolha.
pub fn is_too_small(area: Area) -> bool {
    area.right - area.left < MIN_MM || area.bottom - area.top < MIN_MM
}

fn is_almost_whole(area: Area) -> bool {
    let covered = (area.right - area.left) * (area.bottom - area.top);
    covered > ALMOST_WHOLE * MAX_WIDTH_MM * MAX_HEIGHT_MM
}

/// Onde o recorte aparece na tela.
pub fn rect(glass: Rectangle, area: Area) -> Rectangle {
    let from = to_screen(glass, (area.left, area.top));
    let to = to_screen(glass, (area.right, area.bottom));
    Rectangle::new(from, Size::new(to.x - from.x, to.y - from.y))
}

fn to_mm(glass: Rectangle, at: Point) -> Place {
    let across = f64::from((at.x - glass.x) / glass.width).clamp(0.0, 1.0);
    let down = f64::from((at.y - glass.y) / glass.height).clamp(0.0, 1.0);
    (across * MAX_WIDTH_MM, down * MAX_HEIGHT_MM)
}

#[allow(clippy::cast_possible_truncation)]
fn to_screen(glass: Rectangle, (x, y): Place) -> Point {
    Point::new(
        glass.x + (x / MAX_WIDTH_MM) as f32 * glass.width,
        glass.y + (y / MAX_HEIGHT_MM) as f32 * glass.height,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Um ponto da tela por milímetro.
    fn glass() -> Rectangle {
        Rectangle::new(
            Point::new(100.0, 50.0),
            Size::new(MAX_WIDTH_MM as f32, MAX_HEIGHT_MM as f32),
        )
    }

    fn sized(width: f64, height: f64) -> Area {
        Area {
            left: 0.0,
            top: 0.0,
            right: width,
            bottom: height,
        }
    }

    fn close(a: Area, b: [f64; 4]) {
        let a = [a.left, a.top, a.right, a.bottom];
        for (a, b) in a.iter().zip(b) {
            assert!((a - b).abs() < 0.01, "{a} e {b}");
        }
    }

    #[test]
    fn drawing_backwards_and_outside_gives_a_valid_area() {
        let grab = grab(glass(), None, Point::new(150.0, 100.0));
        let area = drag(glass(), None, grab, Point::new(0.0, 0.0));
        close(area, [0.0, 0.0, 50.0, 50.0]);
    }

    #[test]
    fn moving_keeps_the_size_and_stops_at_the_edge() {
        let crop = Some(sized(85.6, 54.0));
        let grab = grab(glass(), crop, Point::new(140.0, 80.0));
        assert!(matches!(grab, Grab::Move(_)));
        let area = drag(glass(), crop, grab, Point::new(9999.0, 85.0));
        close(area, [130.3, 5.0, 215.9, 59.0]);
    }

    #[test]
    fn dragging_inside_a_whole_page_draws_a_new_crop() {
        let crop = Some(sized(210.0, 297.0));
        let grab = grab(glass(), crop, Point::new(150.0, 100.0));
        assert!(matches!(grab, Grab::Corner(_)));
    }

    #[test]
    fn dragging_a_corner_keeps_the_opposite_one() {
        let crop = Some(sized(100.0, 100.0));
        let grab = grab(glass(), crop, Point::new(203.0, 148.0));
        assert_eq!(grab, Grab::Corner((0.0, 0.0)));
        close(
            drag(glass(), crop, grab, Point::new(180.0, 170.0)),
            [0.0, 0.0, 80.0, 120.0],
        );
    }
}
