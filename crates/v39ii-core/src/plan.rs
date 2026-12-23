use crate::image::Assembler;
use crate::recipe::Slot;
use crate::{Area, ColorMode, Error, MAX_HEIGHT_MM, MAX_WIDTH_MM, ScanSettings};

/// Bytes sem significado conhecido no fim de cada bloco do sensor.
pub const TRAILER: usize = 8;
/// O Epson Scan 2 enche cada bloco com até 256 KiB de linhas.
const MAX_BLOCK: usize = 262_144;
/// O motor conta em 1/1200 de polegada.
const STEPS_PER_INCH: usize = 1200;
/// Distância da origem do carro até o topo do vidro.
const STEPS_TO_GLASS: usize = 63;
const FIRST_PIXEL: usize = 193;

/// Um modo de leitura gravado: o roteiro e os números que só valem para ele.
#[derive(Debug)]
pub struct Source {
    pub recipe: &'static str,
    /// O que o sensor lê. Pode ser cor mesmo quando a imagem pedida é cinza.
    pub mode: ColorMode,
    pub dpi: usize,
    /// Linhas por polegada que o scanner manda.
    pub lpi: usize,
    /// Pixels crus por linha e por cor.
    pub width: usize,
    /// Modo do motor durante a imagem.
    motor: u8,
    /// Dois campos de significado desconhecido em `1E 57`.
    register: [usize; 2],
    /// Bytes 8 a 17 de `1E 41`.
    window: [u8; 10],
}

pub static GRAY_300: Source = Source {
    recipe: include_str!("../recipes/cinza300.txt"),
    mode: ColorMode::Gray,
    dpi: 300,
    lpi: 1200,
    width: 2592,
    motor: 0x0B,
    register: [2048, 1128],
    window: [1, 1, 1, 0x80, 0x80, 1, 0, 0x64, 0, 0xA0],
};
pub static COLOR_300: Source = Source {
    recipe: include_str!("../recipes/cor300.txt"),
    mode: ColorMode::Color,
    dpi: 300,
    lpi: 400,
    width: 2592,
    motor: 0x0B,
    register: [2067, 1058],
    window: [1, 1, 3, 0x80, 0x80, 0, 0, 0x64, 0, 0xA0],
};
pub static COLOR_600: Source = Source {
    recipe: include_str!("../recipes/cor600.txt"),
    mode: ColorMode::Color,
    dpi: 600,
    lpi: 600,
    width: 5184,
    motor: 0x08,
    register: [2067, 1040],
    window: [1, 1, 2, 0x80, 0x80, 0, 0, 0x64, 0, 0xA0],
};

impl Source {
    /// O modo gravado que atende ao pedido.
    fn choose(mode: ColorMode, dpi: usize) -> Option<&'static Self> {
        match (dpi, mode) {
            (75 | 150 | 300, ColorMode::Gray) => Some(&GRAY_300),
            (75 | 150 | 300, ColorMode::Color) => Some(&COLOR_300),
            // TODO(protocol-capture): cinza a 600 dpi não foi gravado. O driver
            // lê em cor e converte no computador.
            (600, _) => Some(&COLOR_600),
            _ => None,
        }
    }
}

/// Área pedida, traduzida para linhas e passos do scanner.
///
/// As contas reproduzem as cinco gravações, com topo em 0 e 100 mm e altura de
/// 10 a 115 mm. Alturas maiores são extrapolação, limitada ao vidro.
#[derive(Debug, Clone, Copy)]
pub struct ScanPlan {
    pub source: &'static Source,
    /// Linhas entre o topo do vidro e o da área.
    pub top_line: usize,
    /// Linhas cruas da imagem.
    pub lines: usize,
}

impl ScanPlan {
    /// O plano e quem monta a imagem no tamanho anunciado ao programa.
    pub fn new(settings: &ScanSettings) -> Result<(Self, Assembler), Error> {
        let dpi = usize::from(settings.dpi);
        let source = Source::choose(settings.mode, dpi)
            .ok_or(Error::UnsupportedResolution { dpi: settings.dpi })?;
        let Area {
            left,
            top,
            right,
            bottom,
        } = settings.area;
        let size = settings.image_size();
        let lpi = source.lpi;
        let glass = floor_units(MAX_HEIGHT_MM, lpi);
        let top_line = floor_units(top.min(bottom).clamp(0.0, MAX_HEIGHT_MM), lpi).min(glass - 1);
        let plan = Self {
            source,
            top_line,
            lines: (size.height * lpi).div_ceil(dpi).min(glass - top_line),
        };
        let left = floor_units(left.min(right).clamp(0.0, MAX_WIDTH_MM), source.dpi);
        Ok((plan, Assembler::new(source, settings.mode, dpi, left, size)))
    }

    /// Cores lidas pelo sensor.
    pub fn planes(&self) -> usize {
        self.source.mode.bytes_per_pixel()
    }

    pub fn bytes_per_line(&self) -> usize {
        self.source.width * self.planes()
    }

    fn lines_per_block(&self) -> usize {
        (MAX_BLOCK / self.bytes_per_line()).min(self.lines)
    }

    /// Tamanho de cada bloco da imagem, com os bytes finais.
    pub fn blocks(&self) -> impl Iterator<Item = usize> + use<> {
        let (total, block, line) = (self.lines, self.lines_per_block(), self.bytes_per_line());
        (0..total)
            .step_by(block)
            .map(move |start| block.min(total - start) * line + TRAILER)
    }

    /// Bytes de um valor que depende só da área. `None` para os da calibração.
    pub fn fill(&self, slot: Slot) -> Option<Vec<u8>> {
        let source = self.source;
        let steps = STEPS_PER_INCH / source.lpi;
        let mut bytes = Vec::new();
        match slot {
            Slot::Register => {
                let fields = [
                    source.dpi,
                    source.lpi,
                    0,
                    self.top_line,
                    source.width,
                    self.lines,
                ];
                for field in fields.into_iter().chain(source.register).chain([0, 0]) {
                    bytes.extend(le32(field));
                }
                bytes.extend([0, 0]);
            }
            Slot::MoveToTop => {
                bytes.extend([0x00, 0x10]);
                bytes.extend(le32(STEPS_TO_GLASS + self.top_line * steps));
            }
            Slot::Advance => {
                bytes.extend([source.motor, 0x00]);
                bytes.extend(le32(self.lines * steps));
            }
            Slot::Window => {
                bytes.extend(&le32(FIRST_PIXEL)[..2]);
                bytes.extend(&le32(FIRST_PIXEL + source.width)[..2]);
                bytes.extend(le32(self.lines));
                bytes.extend(source.window);
                bytes.extend(le32(self.lines_per_block()));
            }
            Slot::Levels | Slot::Table => return None,
        }
        Some(bytes)
    }
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
fn floor_units(mm: f64, per_inch: usize) -> usize {
    (mm / 25.4 * per_inch as f64) as usize
}

/// Todos os valores daqui cabem em 32 bits: são no máximo os passos do vidro.
#[allow(clippy::cast_possible_truncation)]
fn le32(value: usize) -> [u8; 4] {
    (value as u32).to_le_bytes()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn settings(mode: ColorMode, dpi: u16, top: f64, bottom: f64) -> ScanSettings {
        ScanSettings {
            mode,
            dpi,
            area: Area {
                left: 0.0,
                top,
                right: 210.0,
                bottom,
            },
        }
    }

    fn hex(plan: &ScanPlan, slot: Slot) -> String {
        let bytes = plan.fill(slot).unwrap();
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    /// Valores de `1-cor300`. Os outros dois roteiros são testados por inteiro.
    #[test]
    fn matches_the_recording_of_a_strip_in_color() {
        let (plan, _) = ScanPlan::new(&settings(ColorMode::Color, 300, 0.0, 15.0)).unwrap();
        assert_eq!((plan.top_line, plan.lines), (0, 236));
        assert_eq!(
            hex(&plan, Slot::Register),
            "2c010000900100000000000000000000200a0000ec000000\
             130800002204000000000000000000000000"
        );
        assert_eq!(hex(&plan, Slot::MoveToTop), "00103f000000");
        assert_eq!(hex(&plan, Slot::Advance), "0b00c4020000");
        assert_eq!(
            hex(&plan, Slot::Window),
            "c100e10aec000000010103808000006400a021000000"
        );
        let blocks: Vec<_> = plan.blocks().collect();
        assert_eq!(blocks, [&[256_616; 7][..], &[38_888]].concat());
    }

    #[test]
    fn top_at_100_mm_matches_the_recording() {
        let (plan, _) = ScanPlan::new(&settings(ColorMode::Color, 300, 100.0, 215.0)).unwrap();
        assert_eq!(plan.top_line, 1574);
        assert_eq!(hex(&plan, Slot::MoveToTop), "0010b1120000");
    }

    #[test]
    fn never_leaves_the_glass() {
        for (mode, dpi) in [
            (ColorMode::Color, 75),
            (ColorMode::Gray, 75),
            (ColorMode::Color, 600),
        ] {
            for (top, bottom) in [(0.0, 297.2), (297.2, 0.0), (290.0, 900.0), (297.2, 297.2)] {
                let (plan, _) = ScanPlan::new(&settings(mode, dpi, top, bottom)).unwrap();
                let steps = STEPS_PER_INCH / plan.source.lpi;
                assert!(plan.lines > 0);
                // 297,2 mm são 14.040 passos.
                assert!((plan.top_line + plan.lines) * steps <= 14_040);
            }
        }
    }

    #[test]
    fn refuses_a_resolution_without_a_recording() {
        let result = ScanPlan::new(&settings(ColorMode::Gray, 1200, 0.0, 15.0));
        assert!(matches!(
            result,
            Err(Error::UnsupportedResolution { dpi: 1200 })
        ));
    }
}
