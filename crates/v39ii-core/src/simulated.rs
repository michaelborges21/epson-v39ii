use std::env;
use std::io::{self, Read};
use std::thread;
use std::time::{Duration, Instant};

use crate::image::luma;
use crate::{ColorMode, ImageSize, MAX_HEIGHT_MM, MAX_WIDTH_MM, ScanSettings};

/// Tempo que o vidro inteiro leva, para dar tempo de testar o cancelamento.
const FULL_BED: Duration = Duration::from_secs(5);
/// Lado do quadrado preto que marca a origem do vidro.
const ORIGIN_MARK_MM: f64 = 20.0;

const BARS: [[u8; 3]; 8] = [
    [255, 255, 255],
    [255, 255, 0],
    [0, 255, 255],
    [0, 255, 0],
    [255, 0, 255],
    [255, 0, 0],
    [0, 0, 255],
    [0, 0, 0],
];

/// Diz se a variável `V39II_SIMULATE` pede o scanner simulado.
#[must_use]
pub fn simulation_enabled() -> bool {
    env::var_os("V39II_SIMULATE").is_some_and(|value| !value.is_empty() && value != "0")
}

/// Imagem de teste gerada no computador, linha a linha, sem tocar no USB.
///
/// A metade de cima tem barras coloridas e a de baixo, um degradê. O quadrado
/// preto fica no canto superior esquerdo do vidro.
pub struct SimulatedScan {
    settings: ScanSettings,
    size: ImageSize,
    line: Vec<u8>,
    /// Bytes de `line` já entregues.
    consumed: usize,
    next_line: usize,
    started: Instant,
    pace: Duration,
}

impl SimulatedScan {
    /// Começa uma varredura simulada, no ritmo aproximado de um scanner.
    #[must_use]
    pub fn new(settings: ScanSettings) -> Self {
        let height_mm = (settings.area.bottom - settings.area.top).abs();
        Self::with_duration(settings, FULL_BED.mul_f64(height_mm / MAX_HEIGHT_MM))
    }

    fn with_duration(settings: ScanSettings, pace: Duration) -> Self {
        Self {
            settings,
            size: settings.image_size(),
            line: Vec::new(),
            consumed: 0,
            next_line: 0,
            started: Instant::now(),
            pace,
        }
    }

    #[allow(clippy::cast_precision_loss)]
    fn render_next_line(&mut self) {
        let mm_per_pixel = 25.4 / f64::from(self.settings.dpi);
        let area = self.settings.area;
        let y = area.top.min(area.bottom) + self.next_line as f64 * mm_per_pixel;
        let left = area.left.min(area.right);

        self.line.clear();
        for column in 0..self.size.width {
            let rgb = color_at(left + column as f64 * mm_per_pixel, y);
            match self.settings.mode {
                ColorMode::Color => self.line.extend(rgb),
                ColorMode::Gray => self.line.push(luma(rgb)),
            }
        }
        self.consumed = 0;
        self.next_line += 1;
    }

    #[allow(clippy::cast_precision_loss)]
    fn wait_for_next_line(&self) {
        let progress = self.next_line as f64 / self.size.height as f64;
        let due = self.started + self.pace.mul_f64(progress);
        thread::sleep(due.saturating_duration_since(Instant::now()));
    }
}

impl Read for SimulatedScan {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if buffer.is_empty() {
            return Ok(0);
        }
        if self.consumed == self.line.len() {
            if self.next_line == self.size.height {
                return Ok(0);
            }
            self.wait_for_next_line();
            self.render_next_line();
        }
        let count = (&self.line[self.consumed..]).read(buffer)?;
        self.consumed += count;
        Ok(count)
    }
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn color_at(x: f64, y: f64) -> [u8; 3] {
    if x < ORIGIN_MARK_MM && y < ORIGIN_MARK_MM {
        return [0; 3];
    }
    let across = (x / MAX_WIDTH_MM).clamp(0.0, 1.0);
    if y < MAX_HEIGHT_MM / 2.0 {
        let bar = (across * BARS.len() as f64) as usize;
        BARS[bar.min(BARS.len() - 1)]
    } else {
        [(across * 255.0) as u8; 3]
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::Area;

    fn scan(mode: ColorMode, area: Area) -> (ImageSize, Vec<u8>) {
        let settings = ScanSettings {
            mode,
            dpi: 75,
            area,
        };
        let mut image = Vec::new();
        SimulatedScan::with_duration(settings, Duration::ZERO)
            .read_to_end(&mut image)
            .unwrap();
        (settings.image_size(), image)
    }

    #[test]
    fn delivers_exactly_the_announced_size() {
        for mode in [ColorMode::Color, ColorMode::Gray] {
            let (size, image) = scan(mode, ScanSettings::default().area);
            assert_eq!(image.len(), size.bytes_per_line * size.height);
        }
    }

    #[test]
    fn area_selects_the_matching_part_of_the_glass() {
        let (_, origin) = scan(ColorMode::Color, ScanSettings::default().area);
        assert_eq!(origin[..3], [0, 0, 0]);

        let (_, second_bar) = scan(
            ColorMode::Color,
            Area {
                left: 40.0,
                top: 30.0,
                right: 45.0,
                bottom: 35.0,
            },
        );
        assert_eq!(second_bar[..3], [255, 255, 0]);
    }
}
