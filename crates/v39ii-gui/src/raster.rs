//! Imagem na memória e os ajustes que não mexem no arquivo original.

use std::fs::File;
use std::io::{self, BufReader};
use std::path::Path;
use std::thread;

use crate::settings::{Adjustments, Tone};
use crate::thumbnail::Pixels;

/// Maior inclinação que o alinhamento corrige, em graus.
const MAX_SKEW: f32 = 5.0;
/// Quanto o fundo do papel precisa ser claro para valer como fundo.
const MIN_BACKGROUND: usize = 128;

#[derive(Clone, Debug, PartialEq)]
pub struct Raster {
    pub width: usize,
    pub height: usize,
    /// 1 em cinza, 3 em cor.
    pub channels: usize,
    pub data: Vec<u8>,
}

/// O que a imagem reduzida diz sobre a página.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Analysis {
    /// Cor do papel. Zero quando não há um fundo claro.
    background: [u8; 3],
    /// Inclinação das linhas de texto, em graus.
    skew: f32,
}

/// Receita pronta para aplicar na imagem reduzida ou na inteira.
#[derive(Clone)]
pub struct Look {
    tables: [[u8; 256]; 3],
    gray: bool,
    skew: f32,
    /// Quartos de volta no sentido horário.
    turns: u8,
    /// Abaixo disto é preto; o resto é branco.
    threshold: Option<u8>,
}

impl Raster {
    pub fn load(path: &Path) -> io::Result<Self> {
        let mut decoder = png::Decoder::new(BufReader::new(File::open(path)?));
        decoder.set_limits(png::Limits { bytes: usize::MAX });
        let mut reader = decoder.read_info()?;
        let size = reader
            .output_buffer_size()
            .ok_or_else(|| io::Error::other("imagem grande demais"))?;
        let mut data = vec![0; size];
        let info = reader.next_frame(&mut data)?;
        Ok(Self {
            width: info.width as usize,
            height: info.height as usize,
            channels: info.color_type.samples(),
            data,
        })
    }

    pub fn from_pixels(pixels: &Pixels) -> Self {
        Self {
            width: pixels.width,
            height: pixels.height,
            channels: 3,
            data: pixels
                .rgba
                .chunks_exact(4)
                .flat_map(|pixel| [pixel[0], pixel[1], pixel[2]])
                .collect(),
        }
    }

    pub fn to_rgba(&self) -> Vec<u8> {
        let last = self.channels - 1;
        self.data
            .chunks_exact(self.channels)
            .flat_map(|pixel| [pixel[0], pixel[1.min(last)], pixel[last], 255])
            .collect()
    }

    fn row_bytes(&self) -> usize {
        self.width * self.channels
    }

    fn pixel(&self, x: usize, y: usize) -> &[u8] {
        &self.data[(y * self.width + x) * self.channels..][..self.channels]
    }

    fn into_gray(self) -> Self {
        if self.channels == 1 {
            return self;
        }
        Self {
            channels: 1,
            data: self.data.chunks_exact(3).map(luma).collect(),
            ..self
        }
    }

    /// Reduz pela média da área que cada pixel novo cobre.
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    pub fn reduced(&self, scale: f64) -> Self {
        let width = ((self.width as f64 * scale).round() as usize).clamp(1, self.width);
        let height = ((self.height as f64 * scale).round() as usize).clamp(1, self.height);
        let columns = coverage(self.width, width);
        let rows = coverage(self.height, height);
        let mut out = Self {
            width,
            height,
            channels: self.channels,
            data: vec![0; width * height * self.channels],
        };
        let row_bytes = out.row_bytes();
        for_each_row(&mut out.data, row_bytes, |y, line| {
            let mut sums = vec![0.0_f32; line.len()];
            for &(source, weight_y) in &rows[y] {
                let from = &self.data[source * self.row_bytes()..][..self.row_bytes()];
                for (sum, column) in sums.chunks_exact_mut(self.channels).zip(&columns) {
                    for &(x, weight_x) in column {
                        for (channel, total) in sum.iter_mut().enumerate() {
                            *total +=
                                f32::from(from[x * self.channels + channel]) * weight_x * weight_y;
                        }
                    }
                }
            }
            for (byte, sum) in line.iter_mut().zip(sums) {
                *byte = sum.round() as u8;
            }
        });
        out
    }

    /// Gira em quartos de volta no sentido horário.
    pub fn turned(self, turns: u8) -> Self {
        let turns = turns % 4;
        if turns == 0 {
            return self;
        }
        let (width, height) = if turns == 2 {
            (self.width, self.height)
        } else {
            (self.height, self.width)
        };
        let mut out = Self {
            width,
            height,
            channels: self.channels,
            data: vec![0; self.data.len()],
        };
        let row_bytes = out.row_bytes();
        for_each_row(&mut out.data, row_bytes, |y, line| {
            for (x, pixel) in line.chunks_exact_mut(self.channels).enumerate() {
                let (from_x, from_y) = match turns {
                    1 => (y, self.height - 1 - x),
                    2 => (self.width - 1 - x, self.height - 1 - y),
                    _ => (self.width - 1 - y, x),
                };
                pixel.copy_from_slice(self.pixel(from_x, from_y));
            }
        });
        out
    }

    /// Desfaz uma inclinação de `degrees`. O que vem de fora fica branco.
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    fn straightened(self, degrees: f32) -> Self {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let (center_x, center_y) = (self.width as f32 / 2.0, self.height as f32 / 2.0);
        let sample = |x: isize, y: isize, channel: usize| {
            let inside = x >= 0 && y >= 0 && x < self.width as isize && y < self.height as isize;
            if inside {
                f32::from(self.pixel(x as usize, y as usize)[channel])
            } else {
                255.0
            }
        };
        let mut out = Self {
            data: vec![255; self.data.len()],
            ..self
        };
        let row_bytes = out.row_bytes();
        for_each_row(&mut out.data, row_bytes, |row, line| {
            let v = row as f32 - center_y;
            for (column, pixel) in line.chunks_exact_mut(self.channels).enumerate() {
                let u = column as f32 - center_x;
                let x = u * cos - v * sin + center_x;
                let y = u * sin + v * cos + center_y;
                let (left, top) = (x.floor(), y.floor());
                let (part_x, part_y) = (x - left, y - top);
                let (left, top) = (left as isize, top as isize);
                for (channel, byte) in pixel.iter_mut().enumerate() {
                    let mix = |a: f32, b: f32, part: f32| a + (b - a) * part;
                    let above = mix(
                        sample(left, top, channel),
                        sample(left + 1, top, channel),
                        part_x,
                    );
                    let below = mix(
                        sample(left, top + 1, channel),
                        sample(left + 1, top + 1, channel),
                        part_x,
                    );
                    *byte = mix(above, below, part_y).round() as u8;
                }
            }
        });
        out
    }
}

impl Analysis {
    /// Mede a cor do papel e a inclinação do texto.
    pub fn of(image: &Raster) -> Self {
        let mut histograms = [[0_usize; 256]; 3];
        for pixel in image.data.chunks_exact(image.channels) {
            for (channel, histogram) in histograms.iter_mut().enumerate() {
                histogram[usize::from(pixel[channel.min(image.channels - 1)])] += 1;
            }
        }
        let pixels = image.width * image.height;
        let background = histograms.map(|histogram| {
            let most_common = (MIN_BACKGROUND..256)
                .max_by_key(|value| histogram[*value])
                .unwrap_or(255);
            // Uma foto não tem um tom claro que domine.
            let around = most_common.saturating_sub(12)..(most_common + 13).min(256);
            let share: usize = histogram[around].iter().sum();
            u8::try_from(most_common)
                .ok()
                .filter(|_| share * 4 > pixels)
                .unwrap_or(0)
        });
        let background = if background.contains(&0) {
            [0; 3]
        } else {
            background
        };
        Self {
            background,
            skew: if background[0] == 0 {
                0.0
            } else {
                skew(image, luma(background))
            },
        }
    }
}

impl Look {
    pub fn new(
        thumbnail: &Raster,
        analysis: Analysis,
        adjustments: Adjustments,
        tone: Tone,
        turns: u8,
    ) -> Self {
        let mut look = Self {
            tables: analysis.background.map(|paper| table(paper, adjustments)),
            gray: tone != Tone::Color,
            skew: if adjustments.deskew {
                analysis.skew
            } else {
                0.0
            },
            turns: turns % 4,
            threshold: None,
        };
        if tone == Tone::BlackWhite {
            let toned = look.toned(thumbnail.clone());
            look.threshold = Some(otsu(&toned.data));
        }
        look
    }

    #[cfg(test)]
    pub fn without_turns(self) -> Self {
        Self { turns: 0, ..self }
    }

    /// Não muda nada em um arquivo que o scanner já entregou nesse modo.
    pub fn is_neutral(&self) -> bool {
        let same = |table: &[u8; 256]| table.iter().zip(0_u8..=255).all(|(new, old)| *new == old);
        self.tables.iter().all(same)
            && self.skew == 0.0
            && self.turns == 0
            && self.threshold.is_none()
    }

    pub fn is_black_white(&self) -> bool {
        self.threshold.is_some()
    }

    pub fn apply(&self, image: Raster) -> Raster {
        let mut image = self.toned(image);
        if self.skew != 0.0 {
            image = image.straightened(self.skew);
        }
        image = image.turned(self.turns);
        if let Some(threshold) = self.threshold {
            for byte in &mut image.data {
                *byte = if *byte < threshold { 0 } else { 255 };
            }
        }
        image
    }

    fn toned(&self, mut image: Raster) -> Raster {
        let channels = image.channels;
        let row_bytes = image.row_bytes();
        for_each_row(&mut image.data, row_bytes, |_, line| {
            for pixel in line.chunks_exact_mut(channels) {
                for (byte, table) in pixel.iter_mut().zip(&self.tables) {
                    *byte = table[usize::from(*byte)];
                }
            }
        });
        if self.gray { image.into_gray() } else { image }
    }
}

fn luma(pixel: impl AsRef<[u8]>) -> u8 {
    let [r, g, b] = [0, 1, 2].map(|channel| u32::from(pixel.as_ref()[channel]));
    u8::try_from((r * 299 + g * 587 + b * 114) / 1000).unwrap_or(255)
}

/// Valor novo de cada tom de uma cor.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn table(paper: u8, adjustments: Adjustments) -> [u8; 256] {
    // Leva o papel ao branco com uma folga de 4%, que apaga as manchas leves.
    let gain = if adjustments.clean && paper > 0 {
        255.0 / (f32::from(paper) * 0.96)
    } else {
        1.0
    };
    let contrast = 1.0 + adjustments.contrast as f32 / 100.0;
    let brightness = adjustments.brightness as f32 * 1.27;
    std::array::from_fn(|value| {
        let value = (value as f32 * gain).min(255.0);
        ((value - 127.5) * contrast + 127.5 + brightness)
            .round()
            .clamp(0.0, 255.0) as u8
    })
}

/// Limite que melhor separa a tinta do papel (método de Otsu).
#[allow(clippy::cast_precision_loss)]
fn otsu(gray: &[u8]) -> u8 {
    let mut histogram = [0_usize; 256];
    for value in gray {
        histogram[usize::from(*value)] += 1;
    }
    let total: f64 = gray.len() as f64;
    let sum: f64 = histogram
        .iter()
        .enumerate()
        .map(|(value, count)| (value * count) as f64)
        .sum();
    let (mut dark, mut dark_sum) = (0.0, 0.0);
    let mut best = (0.0, 128);
    for (value, count) in (0_u8..=255).zip(histogram) {
        dark += count as f64;
        dark_sum += f64::from(value) * count as f64;
        let light = total - dark;
        if dark == 0.0 || light == 0.0 {
            continue;
        }
        let distance = dark_sum / dark - (sum - dark_sum) / light;
        let score = dark * light * distance * distance;
        if score > best.0 {
            best = (score, value.saturating_add(1));
        }
    }
    best.1
}

/// Procura o ângulo em que as linhas de texto ficam mais marcadas.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn skew(image: &Raster, paper: u8) -> f32 {
    let ink = u32::from(paper) * 7 / 10;
    let mut points = Vec::new();
    for y in 0..image.height {
        for x in (0..image.width).step_by(2) {
            let pixel = image.pixel(x, y);
            let value = if image.channels == 3 {
                luma(pixel)
            } else {
                pixel[0]
            };
            if u32::from(value) < ink {
                points.push((x as f32, y as f32));
            }
        }
    }
    let sampled = image.width.div_ceil(2) * image.height;
    if points.len() < 200 || points.len() * 5 > sampled * 2 {
        return 0.0;
    }
    let margin = image.width as f32 * MAX_SKEW.to_radians().tan() + 1.0;
    let mut bins = vec![0_i64; image.height + 2 * margin as usize + 2];
    let mut score = |degrees: f32| {
        bins.fill(0);
        let slope = degrees.to_radians().tan();
        for (x, y) in &points {
            bins[(y - x * slope + margin) as usize] += 1;
        }
        bins.windows(2)
            .map(|pair| (pair[1] - pair[0]).pow(2))
            .sum::<i64>()
    };
    let mut search = |center: f32, reach: i16, step: f32| {
        (-reach..=reach)
            .map(|index| center + f32::from(index) * step)
            .filter(|degrees| degrees.abs() <= MAX_SKEW)
            .map(|degrees| (score(degrees), degrees))
            .max_by_key(|(score, _)| *score)
            .unwrap_or((0, 0.0))
    };
    let straight = search(0.0, 0, 0.0).0;
    let (_, coarse) = search(0.0, 25, 0.2);
    let (best, degrees) = search(coarse, 5, 0.04);
    // Só gira quando o ganho é claro.
    if best * 100 > straight * 105 && degrees.abs() >= 0.08 {
        degrees
    } else {
        0.0
    }
}

/// Pixels de origem de cada pixel novo, com o peso de cada um.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn coverage(from: usize, to: usize) -> Vec<Vec<(usize, f32)>> {
    let step = from as f64 / to as f64;
    (0..to)
        .map(|index| {
            let (start, end) = (index as f64 * step, (index + 1) as f64 * step);
            (start as usize..(end.ceil() as usize).min(from))
                .map(|source| {
                    let covered = end.min((source + 1) as f64) - start.max(source as f64);
                    (source, (covered / step) as f32)
                })
                .collect()
        })
        .collect()
}

/// Divide as linhas entre os núcleos do processador.
fn for_each_row(data: &mut [u8], row_bytes: usize, work: impl Fn(usize, &mut [u8]) + Sync) {
    let rows = data.len() / row_bytes.max(1);
    let threads = thread::available_parallelism().map_or(1, usize::from);
    let share = rows.div_ceil(threads).max(1);
    thread::scope(|scope| {
        for (part, chunk) in data.chunks_mut(share * row_bytes).enumerate() {
            let work = &work;
            scope.spawn(move || {
                for (index, line) in chunk.chunks_mut(row_bytes).enumerate() {
                    work(part * share + index, line);
                }
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const NEUTRAL: Adjustments = Adjustments {
        brightness: 0,
        contrast: 0,
        deskew: false,
        clean: false,
    };

    /// Papel amarelado com linhas de texto inclinadas.
    fn page(slope: f32) -> Raster {
        let (width, height) = (600, 800);
        let mut data = Vec::new();
        for y in 0..height {
            for x in 0..width {
                let line = (y as f32 - x as f32 * slope).rem_euclid(24.0);
                let inside = (60..540).contains(&x) && (80..700).contains(&y);
                let ink = inside && line < 8.0 && x % 7 < 5;
                data.extend(if ink { [40, 35, 30] } else { [240, 230, 200] });
            }
        }
        Raster {
            width,
            height,
            channels: 3,
            data,
        }
    }

    #[test]
    fn finds_and_corrects_the_skew() {
        let tilted = page(2.0_f32.to_radians().tan());
        let analysis = Analysis::of(&tilted);
        assert!((analysis.skew - 2.0).abs() < 0.15, "{}", analysis.skew);
        let look = Look::new(
            &tilted,
            analysis,
            Adjustments {
                deskew: true,
                clean: true,
                ..NEUTRAL
            },
            Tone::Color,
            0,
        );
        let straight = look.apply(tilted);
        assert!(Analysis::of(&straight).skew.abs() < 0.1);
        assert!(Analysis::of(&page(0.0)).skew.abs() < f32::EPSILON);
    }

    #[test]
    fn yellow_paper_becomes_white_only_when_asked() {
        let page = page(0.0);
        let analysis = Analysis::of(&page);
        let corner = |adjustments| {
            let look = Look::new(&page, analysis, adjustments, Tone::Color, 0);
            look.apply(page.clone()).data[..3].to_vec()
        };
        assert_eq!(corner(NEUTRAL), [240, 230, 200]);
        let clean = Adjustments {
            clean: true,
            ..NEUTRAL
        };
        assert_eq!(corner(clean), [255, 255, 255]);
    }

    #[test]
    fn black_and_white_has_only_two_values() {
        let page = page(0.0);
        let look = Look::new(&page, Analysis::of(&page), NEUTRAL, Tone::BlackWhite, 0);
        let result = look.apply(page);
        assert_eq!(result.channels, 1);
        assert!(result.data.iter().all(|value| [0, 255].contains(value)));
        assert!(result.data.contains(&0) && result.data.contains(&255));
    }

    #[test]
    fn four_turns_give_the_same_image() {
        let image = Raster {
            width: 3,
            height: 2,
            channels: 1,
            data: vec![1, 2, 3, 4, 5, 6],
        };
        let once = image.clone().turned(1);
        assert_eq!((once.width, once.height), (2, 3));
        assert_eq!(once.data, [4, 1, 5, 2, 6, 3]);
        assert_eq!(once.turned(3), image);
    }

    #[test]
    fn reducing_keeps_the_average() {
        let image = Raster {
            width: 3,
            height: 3,
            channels: 1,
            data: vec![90; 9],
        };
        let small = image.reduced(2.0 / 3.0);
        assert_eq!((small.width, small.height), (2, 2));
        assert_eq!(small.data, [90; 4]);
    }
}
