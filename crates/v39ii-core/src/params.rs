/// Largura máxima do vidro, em milímetros.
pub const MAX_WIDTH_MM: f64 = 215.9;
/// Altura máxima do vidro, em milímetros.
pub const MAX_HEIGHT_MM: f64 = 297.2;
/// Resoluções oferecidas, em pontos por polegada.
pub const RESOLUTIONS: [u16; 6] = [75, 150, 300, 600, 1200, 2400];

const MM_PER_INCH: f64 = 25.4;

/// Cor ou tons de cinza, sempre com 8 bits por canal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorMode {
    /// Vermelho, verde e azul intercalados.
    Color,
    /// Um canal de cinza.
    Gray,
}

impl ColorMode {
    /// Bytes que cada pixel ocupa.
    #[must_use]
    pub fn bytes_per_pixel(self) -> usize {
        match self {
            Self::Color => 3,
            Self::Gray => 1,
        }
    }
}

/// Retângulo do vidro em milímetros, com a origem no canto superior esquerdo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    /// Borda esquerda.
    pub left: f64,
    /// Borda de cima.
    pub top: f64,
    /// Borda direita.
    pub right: f64,
    /// Borda de baixo.
    pub bottom: f64,
}

/// O que a pessoa pediu para digitalizar.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScanSettings {
    /// Cor ou cinza.
    pub mode: ColorMode,
    /// Um dos valores de [`RESOLUTIONS`].
    pub dpi: u16,
    /// Parte do vidro.
    pub area: Area,
}

/// Dimensões da imagem que resulta de um [`ScanSettings`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageSize {
    /// Pixels por linha.
    pub width: usize,
    /// Número de linhas.
    pub height: usize,
    /// Bytes por linha.
    pub bytes_per_line: usize,
}

impl Default for ScanSettings {
    fn default() -> Self {
        Self {
            mode: ColorMode::Color,
            dpi: 300,
            area: Area {
                left: 0.0,
                top: 0.0,
                right: MAX_WIDTH_MM,
                bottom: MAX_HEIGHT_MM,
            },
        }
    }
}

impl ScanSettings {
    /// Calcula o tamanho da imagem.
    ///
    /// Os programas mudam uma borda por vez, então as bordas podem estar
    /// trocadas por um instante. Aqui a ordem delas não importa, e o resultado
    /// tem sempre pelo menos um pixel.
    #[must_use]
    pub fn image_size(&self) -> ImageSize {
        let width = self.pixels(self.area.left, self.area.right);
        ImageSize {
            width,
            height: self.pixels(self.area.top, self.area.bottom),
            bytes_per_line: width * self.mode.bytes_per_pixel(),
        }
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn pixels(&self, from: f64, to: f64) -> usize {
        let inches = (to - from).abs() / MM_PER_INCH;
        ((inches * f64::from(self.dpi)).round() as usize).max(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_bed_at_300_dpi_in_color() {
        assert_eq!(
            ScanSettings::default().image_size(),
            ImageSize {
                width: 2550,
                height: 3510,
                bytes_per_line: 7650
            }
        );
    }

    #[test]
    fn swapped_or_empty_area_still_has_pixels() {
        let mut settings = ScanSettings {
            mode: ColorMode::Gray,
            ..ScanSettings::default()
        };
        settings.area.left = 50.8;
        settings.area.right = 25.4;
        settings.area.bottom = settings.area.top;
        assert_eq!(
            settings.image_size(),
            ImageSize {
                width: 300,
                height: 1,
                bytes_per_line: 300
            }
        );
    }
}
