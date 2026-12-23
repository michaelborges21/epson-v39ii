use std::collections::VecDeque;

use crate::plan::RAW_WIDTH;
use crate::{ColorMode, ImageSize};

/// Cada linha vem em duas metades intercaladas.
const HALF: usize = RAW_WIDTH / 2;
/// A metade direita chega girada.
const ROTATION: usize = 216;
/// Pixels antes da borda esquerda do vidro.
const MARGIN: usize = 16;
const NATIVE_DPI: usize = 300;
/// Curva de tons aproximada, ajustada em uma linha crua da gravação contra o PNG
/// do Epson Scan 2: erro médio de 3 níveis em 255.
const GAMMA: f64 = 1.25;

/// Transforma linhas cruas do sensor nas linhas da imagem pedida.
///
/// O scanner manda mais linhas do que o necessário; cada linha da imagem é a
/// média das linhas cruas que ela cobre, com peso para as divididas entre duas.
pub struct Assembler {
    size: ImageSize,
    planes: Vec<Plane>,
    /// Pixels do sensor que formam um pixel da imagem.
    bin: usize,
    /// Onde está, na linha crua, cada pixel do sensor que a imagem usa.
    source: Vec<usize>,
    /// Partes de uma linha crua. Uma linha da imagem precisa de `row_parts`.
    line_parts: usize,
    row_parts: usize,
    rows: usize,
    tones: [u8; 256],
}

/// Uma cor em montagem. Cada uma anda no próprio ritmo, porque as cores são
/// lidas uma depois da outra, com o carro em movimento.
struct Plane {
    /// Partes a descartar antes da primeira linha.
    skip: usize,
    sums: Vec<usize>,
    /// Onde a linha atual está, de 0 a `row_parts`.
    position: usize,
    /// Partes somadas em `sums`.
    weight: usize,
    /// Linhas prontas, à espera das outras cores.
    ready: VecDeque<Vec<u8>>,
}

impl Assembler {
    /// `left` é a borda esquerda, em pixels de 300 dpi.
    pub fn new(mode: ColorMode, dpi: usize, lpi: usize, left: usize, size: ImageSize) -> Self {
        let bin = NATIVE_DPI / dpi;
        // O vermelho é lido 1/3 de linha antes do verde, e o azul, 1/3 depois.
        // Contar em terços mantém a conta exata.
        let delays: &[(usize, usize)] = match mode {
            ColorMode::Gray => &[(0, 0)],
            ColorMode::Color => &[(dpi, 0), (0, 0), (0, dpi)],
        };
        Self {
            size,
            planes: delays
                .iter()
                .map(|&(skip, position)| Plane {
                    skip,
                    sums: vec![0; size.width],
                    position,
                    weight: 0,
                    ready: VecDeque::new(),
                })
                .collect(),
            bin,
            source: (0..size.width * bin)
                .map(|x| raw_position((MARGIN + left + x).min(RAW_WIDTH - 1)))
                .collect(),
            line_parts: dpi * 3,
            row_parts: lpi * 3,
            rows: 0,
            tones: tone_curve(),
        }
    }

    /// Soma uma linha crua, com os planos de cor em sequência, e acrescenta a
    /// `output` as linhas que ficaram prontas.
    pub fn push(&mut self, raw: &[u8], output: &mut Vec<u8>) {
        for (plane, line) in self.planes.iter_mut().zip(raw.chunks_exact(RAW_WIDTH)) {
            let skipped = plane.skip.min(self.line_parts);
            plane.skip -= skipped;
            let mut available = self.line_parts - skipped;
            while available > 0 {
                let used = available.min(self.row_parts - plane.position);
                for (sum, pixels) in plane
                    .sums
                    .iter_mut()
                    .zip(self.source.chunks_exact(self.bin))
                {
                    let value: usize = pixels.iter().map(|&i| usize::from(line[i])).sum();
                    *sum += value * used;
                }
                available -= used;
                plane.position += used;
                plane.weight += used;
                if plane.position == self.row_parts {
                    plane.complete(self.bin, &self.tones);
                }
            }
        }
        self.emit(output);
    }

    /// Completa a altura anunciada: fecha a última linha, que pode estar parcial,
    /// e deixa em branco o que passar do fim do vidro.
    pub fn finish(&mut self, output: &mut Vec<u8>) {
        for plane in &mut self.planes {
            if plane.weight > 0 {
                plane.complete(self.bin, &self.tones);
            }
        }
        self.emit(output);
        while self.rows < self.size.height {
            output.extend(vec![255; self.size.bytes_per_line]);
            self.rows += 1;
        }
    }

    /// Junta as cores das linhas que já estão completas em todas elas.
    fn emit(&mut self, output: &mut Vec<u8>) {
        while self.planes.iter().all(|plane| !plane.ready.is_empty()) {
            let colors: Vec<_> = self
                .planes
                .iter_mut()
                .filter_map(|plane| plane.ready.pop_front())
                .collect();
            if self.rows < self.size.height {
                output.extend((0..self.size.width).flat_map(|x| colors.iter().map(move |c| c[x])));
                self.rows += 1;
            }
        }
    }
}

impl Plane {
    fn complete(&mut self, bin: usize, tones: &[u8; 256]) {
        let weight = self.weight * bin;
        self.ready.push_back(
            self.sums
                .iter()
                .map(|sum| tones[(sum + weight / 2) / weight])
                .collect(),
        );
        self.sums.fill(0);
        self.position = 0;
        self.weight = 0;
    }
}

/// Posição crua do pixel `x`: os bytes pares são a metade esquerda e os ímpares,
/// a direita girada. Em Python: `e + d[216:] + d[:216]`.
fn raw_position(x: usize) -> usize {
    if x < HALF {
        2 * x
    } else {
        2 * ((x - HALF + ROTATION) % HALF) + 1
    }
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn tone_curve() -> [u8; 256] {
    std::array::from_fn(|value| {
        let level = f64::from(value as u8) / 255.0;
        (255.0 * level.powf(1.0 / GAMMA)).round() as u8
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Uma borda horizontal vista por três cores, cada uma 1/3 de linha depois da
    /// anterior, tem de sair na mesma altura.
    #[test]
    fn aligns_the_three_colors() {
        const EDGE: usize = 30; // em terços de linha crua, a partir do verde
        let size = ImageSize {
            width: 1,
            height: 15,
            bytes_per_line: 3,
        };
        let mut assembler = Assembler::new(ColorMode::Color, 300, 400, 0, size);
        let mut image = Vec::new();
        for line in 0..20_usize {
            let raw: Vec<u8> = (0..3)
                .flat_map(|plane| {
                    // Terços desta linha que ficam depois da borda.
                    let start = 3 * line + plane;
                    let white = (start + 3).saturating_sub((EDGE + 1).max(start)).min(3);
                    vec![[0, 85, 170, 255][white]; RAW_WIDTH]
                })
                .collect();
            assembler.push(&raw, &mut image);
        }
        assembler.finish(&mut image);

        assert_eq!(image.len(), 45);
        // Longe da borda as cores são iguais; na linha dela, quase, porque a
        // média de 8 bits espalha a transição por até uma linha.
        for (row, rgb) in image.chunks_exact(3).enumerate() {
            let expected = if row < 6 { 0 } else { 255 };
            if !(6..=8).contains(&row) {
                assert_eq!(rgb, [expected; 3], "linha {row}");
            }
        }
        let centers: Vec<usize> = (0..3)
            .map(|plane| {
                image
                    .iter()
                    .skip(plane)
                    .step_by(3)
                    .map(|&v| usize::from(v))
                    .sum()
            })
            .collect();
        assert!(
            centers.iter().max().unwrap_or(&0) - centers.iter().min().unwrap_or(&0) < 60,
            "{centers:?}"
        );
    }
}
