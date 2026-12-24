use v39ii_core::{ColorMode, ScanSettings};

/// Maior lado da imagem mostrada na janela.
const MAX_SIDE: usize = 1600;
/// Cor da parte que ainda não chegou.
const EMPTY: u8 = 225;
/// Vermelho, verde, azul e opacidade.
const RGBA: usize = 4;

/// Pixels prontos para a tela, em RGBA.
#[derive(Clone)]
pub struct Pixels {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

/// Versão reduzida da imagem, montada enquanto as linhas chegam. Assim, a
/// página de 1,7 GB em 2400 dpi nunca fica inteira na memória.
pub struct Thumbnail {
    mode: ColorMode,
    bytes_per_line: usize,
    /// Lado do quadrado de pixels que vira um só.
    factor: usize,
    image: Pixels,
    /// Soma de cada cor nas linhas que ainda não completaram um quadrado.
    sums: Vec<[u32; 3]>,
    summed_lines: usize,
    missing_lines: usize,
    next_row: usize,
}

impl Thumbnail {
    pub fn new(settings: &ScanSettings) -> Self {
        let size = settings.image_size();
        let factor = size.width.max(size.height).div_ceil(MAX_SIDE);
        let width = size.width.div_ceil(factor);
        let height = size.height.div_ceil(factor);
        Self {
            mode: settings.mode,
            bytes_per_line: size.bytes_per_line,
            factor,
            image: Pixels {
                width,
                height,
                rgba: [EMPTY, EMPTY, EMPTY, 255].repeat(width * height),
            },
            sums: vec![[0; 3]; width],
            summed_lines: 0,
            missing_lines: size.height,
            next_row: 0,
        }
    }

    /// Recebe linhas inteiras.
    pub fn push(&mut self, rows: &[u8]) {
        for line in rows.chunks_exact(self.bytes_per_line) {
            if self.missing_lines == 0 {
                return;
            }
            let bytes_per_pixel = self.mode.bytes_per_pixel();
            for (sum, pixels) in self
                .sums
                .iter_mut()
                .zip(line.chunks(self.factor * bytes_per_pixel))
            {
                for pixel in pixels.chunks_exact(bytes_per_pixel) {
                    // Em cinza, o mesmo byte vale para as três cores.
                    for (channel, total) in sum.iter_mut().enumerate() {
                        *total += u32::from(pixel[channel % bytes_per_pixel]);
                    }
                }
            }
            self.summed_lines += 1;
            self.missing_lines -= 1;
            if self.summed_lines == self.factor || self.missing_lines == 0 {
                self.finish_row();
            }
        }
    }

    pub fn image(&self) -> &Pixels {
        &self.image
    }

    #[allow(clippy::cast_possible_truncation)]
    fn finish_row(&mut self) {
        let width = self.sums.len();
        let line_pixels = self.bytes_per_line / self.mode.bytes_per_pixel();
        let row = &mut self.image.rgba[self.next_row * width * RGBA..][..width * RGBA];
        for (column, (pixel, sum)) in row.chunks_exact_mut(RGBA).zip(&mut self.sums).enumerate() {
            // O último quadrado da linha pode ser mais estreito.
            let columns = self.factor.min(line_pixels - column * self.factor);
            let count = (columns * self.summed_lines) as u32;
            let [r, g, b] = sum.map(|total| (total / count) as u8);
            pixel.copy_from_slice(&[r, g, b, 255]);
            *sum = [0; 3];
        }
        self.summed_lines = 0;
        self.next_row += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use v39ii_core::Area;

    fn settings(mode: ColorMode, dpi: u16, inches: (f64, f64)) -> ScanSettings {
        ScanSettings {
            mode,
            dpi,
            area: Area {
                left: 0.0,
                top: 0.0,
                right: inches.0 * 25.4,
                bottom: inches.1 * 25.4,
            },
        }
    }

    fn pixel(image: &Pixels, index: usize) -> &[u8] {
        &image.rgba[index * RGBA..][..RGBA]
    }

    #[test]
    fn small_image_keeps_every_pixel() {
        let settings = settings(ColorMode::Color, 75, (1.0, 1.0));
        let mut thumbnail = Thumbnail::new(&settings);
        let line: Vec<u8> = [10, 20, 30].repeat(75);
        thumbnail.push(&line);
        let image = thumbnail.image();
        assert_eq!((image.width, image.height), (75, 75));
        assert_eq!(pixel(image, 74), [10, 20, 30, 255]);
        assert_eq!(pixel(image, 75), [EMPTY, EMPTY, EMPTY, 255]);
    }

    #[test]
    fn averages_blocks_and_handles_the_narrow_edges() {
        // 1801 x 301 pixels: o fator é 2, e a última coluna e a última linha
        // ficam com metade do quadrado.
        let settings = settings(ColorMode::Gray, 300, (1801.0 / 300.0, 301.0 / 300.0));
        let mut thumbnail = Thumbnail::new(&settings);
        for line in 0..301 {
            let value = if line % 2 == 0 { 100 } else { 200 };
            thumbnail.push(&[value; 1801]);
        }
        let image = thumbnail.image();
        assert_eq!((image.width, image.height), (901, 151));
        assert_eq!(pixel(image, 0), [150, 150, 150, 255]);
        assert_eq!(pixel(image, 900), [150, 150, 150, 255]);
        assert_eq!(pixel(image, 901 * 151 - 1), [100, 100, 100, 255]);
    }
}
