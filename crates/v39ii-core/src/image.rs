/// Imagem em tons de cinza, um byte por pixel (0 é preto).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrayImage {
    /// Pixels por linha.
    pub width: usize,
    /// Número de linhas.
    pub height: usize,
    /// Linhas em sequência, de cima para baixo.
    pub pixels: Vec<u8>,
}

/// Bytes sem significado conhecido no fim de cada bloco.
const TRAILER: usize = 8;

// Geometria de 300 dpi, conferida em cinza: uma linha crua da gravação contra a
// mesma linha no PNG do Epson Scan 2.
const RAW_WIDTH: usize = 2592;
const ROTATION: usize = 216;
const MARGIN: usize = 16;
const WIDTH: usize = 2480;
/// O scanner manda 1200 linhas por polegada; quatro viram uma de 300.
const LINES_PER_ROW: usize = 4;

/// Monta a imagem de 300 dpi em cinza a partir dos blocos crus.
pub fn decode_gray_300(blocks: &[Vec<u8>]) -> GrayImage {
    let lines: Vec<Vec<u8>> = blocks
        .iter()
        .flat_map(|block| block[..block.len().saturating_sub(TRAILER)].chunks_exact(RAW_WIDTH))
        .map(unscramble)
        .collect();

    let mut pixels = Vec::with_capacity(lines.len() / LINES_PER_ROW * WIDTH);
    for group in lines.chunks_exact(LINES_PER_ROW) {
        pixels.extend((MARGIN..MARGIN + WIDTH).map(|x| {
            let sum: usize = group.iter().map(|line| usize::from(line[x])).sum();
            #[allow(clippy::cast_possible_truncation)] // média de bytes cabe em um byte
            let mean = ((sum + LINES_PER_ROW / 2) / LINES_PER_ROW) as u8;
            mean
        }));
    }
    GrayImage {
        width: WIDTH,
        height: pixels.len() / WIDTH,
        pixels,
    }
}

/// Bytes pares são a metade esquerda; ímpares, a direita, girada em 216 pixels.
/// Em Python: `e + d[216:] + d[:216]`, com `e = linha[0::2]` e `d = linha[1::2]`.
fn unscramble(raw: &[u8]) -> Vec<u8> {
    let mut line: Vec<u8> = raw.iter().step_by(2).copied().collect();
    let mut right: Vec<u8> = raw.iter().skip(1).step_by(2).copied().collect();
    right.rotate_left(ROTATION);
    line.extend(right);
    line
}
