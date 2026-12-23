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
    planes: usize,
    dpi: usize,
    lpi: usize,
    size: ImageSize,
    /// Pixels do sensor que formam um pixel da imagem.
    bin: usize,
    /// Onde está, na linha crua, cada pixel do sensor que a imagem usa.
    source: Vec<usize>,
    sums: Vec<usize>,
    /// Quanto da linha atual já foi coberto, de 0 a `lpi`.
    covered: usize,
    rows: usize,
    tones: [u8; 256],
}

impl Assembler {
    /// `left` é a borda esquerda, em pixels de 300 dpi.
    pub fn new(mode: ColorMode, dpi: usize, lpi: usize, left: usize, size: ImageSize) -> Self {
        let bin = NATIVE_DPI / dpi;
        Self {
            planes: mode.bytes_per_pixel(),
            dpi,
            lpi,
            size,
            bin,
            source: (0..size.width * bin)
                .map(|x| raw_position((MARGIN + left + x).min(RAW_WIDTH - 1)))
                .collect(),
            sums: vec![0; size.bytes_per_line],
            covered: 0,
            rows: 0,
            tones: tone_curve(),
        }
    }

    /// Soma uma linha crua, com os planos de cor em sequência, e acrescenta a
    /// `output` as linhas que ficaram prontas.
    pub fn push(&mut self, raw: &[u8], output: &mut Vec<u8>) {
        // Uma linha crua vale `dpi` partes; uma linha da imagem precisa de `lpi`.
        let mut available = self.dpi;
        while available > 0 && self.rows < self.size.height {
            let used = available.min(self.lpi - self.covered);
            for (plane, line) in raw.chunks_exact(RAW_WIDTH).take(self.planes).enumerate() {
                for (x, pixels) in self.source.chunks_exact(self.bin).enumerate() {
                    let sum: usize = pixels.iter().map(|&i| usize::from(line[i])).sum();
                    self.sums[x * self.planes + plane] += sum * used;
                }
            }
            available -= used;
            self.covered += used;
            if self.covered == self.lpi {
                self.emit(output);
            }
        }
    }

    /// Completa a altura anunciada quando a área acaba no fim do vidro.
    pub fn finish(&mut self, output: &mut Vec<u8>) {
        if self.covered > 0 && self.rows < self.size.height {
            self.emit(output);
        }
        while self.rows < self.size.height {
            output.extend(vec![255; self.size.bytes_per_line]);
            self.rows += 1;
        }
    }

    fn emit(&mut self, output: &mut Vec<u8>) {
        let weight = self.covered * self.bin;
        output.extend(
            self.sums
                .iter()
                .map(|sum| self.tones[(sum + weight / 2) / weight]),
        );
        self.sums.fill(0);
        self.covered = 0;
        self.rows += 1;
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
