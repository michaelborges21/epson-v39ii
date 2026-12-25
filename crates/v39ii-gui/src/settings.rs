//! Campos do painel e perfis.

use std::path::PathBuf;
use std::{fmt, fs, io};

use serde::{Deserialize, Serialize};
use v39ii_core::{Area, ColorMode, MAX_HEIGHT_MM, MAX_WIDTH_MM, RESOLUTIONS};

use crate::output;

/// Resoluções do desenho da janela. O campo aceita outras, digitadas.
pub const DPI_CHOICES: [u16; 5] = [150, 200, 300, 600, 1200];
pub const MIN_DPI: u16 = 50;
pub const MAX_DPI: u16 = 2400;
/// Gama que não muda nada.
pub const NEUTRAL_GAMMA: u16 = 100;
const FILE_NAME: &str = "ajustes.json";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Work {
    Document,
    Image,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tone {
    Color,
    Gray,
    /// Um bit por pixel, convertido do cinza no computador.
    BlackWhite,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Format {
    Pdf,
    Png,
    Jpeg,
    Jxl,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Paper {
    A4,
    Letter,
    A5,
    Id,
    Card,
    WholeGlass,
    /// Desenhado com o mouse.
    Free,
}

/// Para os perfis guardados antes de existir o ajuste de gama.
fn neutral_gamma() -> u16 {
    NEUTRAL_GAMMA
}

/// Brilho e contraste vão de -100 a 100.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Adjustments {
    pub brightness: i32,
    pub contrast: i32,
    /// Em centésimos. Acima de 100, clareia os tons médios.
    #[serde(default = "neutral_gamma")]
    pub gamma: u16,
    pub deskew: bool,
    pub clean: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub work: Work,
    pub multi_page: bool,
    pub tone: Tone,
    pub dpi: u16,
    pub paper: Paper,
    pub format: Format,
    pub quality: u8,
    pub ocr: bool,
    pub adjustments: Adjustments,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Profile {
    A4,
    Quick,
    Photo,
    Id,
}

impl Tone {
    pub fn name(self) -> &'static str {
        match self {
            Self::Color => "Colorido",
            Self::Gray => "Tons de Cinza",
            Self::BlackWhite => "P&B / Texto",
        }
    }

    /// O que pedir ao scanner.
    pub fn scan_mode(self) -> ColorMode {
        match self {
            Self::Color => ColorMode::Color,
            Self::Gray | Self::BlackWhite => ColorMode::Gray,
        }
    }
}

impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Pdf => "pdf",
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Jxl => "jxl",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Pdf => "PDF",
            Self::Png => "PNG",
            Self::Jpeg => "JPEG",
            Self::Jxl => "JPEG XL (.jxl)",
        }
    }

    /// PNG e JPEG XL são gravados sem perdas.
    pub fn has_quality(self) -> bool {
        matches!(self, Self::Pdf | Self::Jpeg)
    }
}

impl Paper {
    pub const ALL: [Self; 7] = [
        Self::A4,
        Self::Letter,
        Self::A5,
        Self::Id,
        Self::Card,
        Self::WholeGlass,
        Self::Free,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::A4 => "A4",
            Self::Letter => "Carta",
            Self::A5 => "A5",
            Self::Id => "RG",
            Self::Card => "Cartão",
            Self::WholeGlass => "Vidro inteiro",
            Self::Free => "Livre",
        }
    }

    /// Largura e altura em milímetros.
    fn size(self) -> Option<(f64, f64)> {
        match self {
            Self::A4 => Some((210.0, 297.0)),
            Self::Letter => Some((215.9, 279.4)),
            Self::A5 => Some((148.0, 210.0)),
            Self::Id => Some((105.0, 74.0)),
            Self::Card => Some((85.6, 54.0)),
            Self::WholeGlass => Some((MAX_WIDTH_MM, MAX_HEIGHT_MM)),
            Self::Free => None,
        }
    }

    /// Recorte no canto de origem do vidro. O vidro inteiro não tem recorte.
    pub fn area(self) -> Option<Area> {
        if self == Self::WholeGlass {
            return None;
        }
        self.size().map(|(right, bottom)| Area {
            left: 0.0,
            top: 0.0,
            right,
            bottom,
        })
    }

    /// O papel que tem as medidas de `area`.
    pub fn of(area: Area) -> Self {
        let (width, height) = (area.right - area.left, area.bottom - area.top);
        Self::ALL
            .into_iter()
            .find(|paper| {
                paper
                    .size()
                    .is_some_and(|(w, h)| (w - width).abs() < 0.1 && (h - height).abs() < 0.1)
            })
            .unwrap_or(Self::Free)
    }
}

impl fmt::Display for Paper {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.size() {
            Some((width, height)) if *self != Self::WholeGlass => {
                write!(f, "{} ({width:.0} × {height:.0} mm)", self.name())
            }
            _ => f.write_str(self.name()),
        }
    }
}

impl Profile {
    pub const ALL: [Self; 4] = [Self::A4, Self::Quick, Self::Photo, Self::Id];

    /// Os ajustes de fábrica do perfil.
    pub fn original(self) -> Settings {
        let a4 = Settings {
            work: Work::Document,
            multi_page: true,
            tone: Tone::Color,
            dpi: 300,
            paper: Paper::A4,
            format: Format::Pdf,
            quality: 85,
            ocr: true,
            adjustments: Adjustments {
                brightness: 0,
                contrast: 5,
                gamma: NEUTRAL_GAMMA,
                deskew: true,
                clean: true,
            },
        };
        match self {
            Self::A4 => a4,
            Self::Quick => Settings {
                tone: Tone::Gray,
                dpi: 200,
                ..a4
            },
            Self::Photo => Settings {
                work: Work::Image,
                dpi: 600,
                paper: Paper::WholeGlass,
                format: Format::Jxl,
                ocr: false,
                adjustments: Adjustments {
                    brightness: 0,
                    contrast: 0,
                    gamma: NEUTRAL_GAMMA,
                    deskew: false,
                    clean: false,
                },
                ..a4
            },
            Self::Id => Settings {
                paper: Paper::Id,
                ocr: false,
                ..a4
            },
        }
    }
}

impl fmt::Display for Profile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::A4 => "Documento A4 (Padrão)",
            Self::Quick => "Documento Rápido",
            Self::Photo => "Foto Arquivo",
            Self::Id => "RG/CPF",
        })
    }
}

/// O que fica guardado de uma vez para outra.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    /// Pasta de destino, se a pessoa escolheu outra.
    pub folder: Option<PathBuf>,
    /// Tamanho da interface, se a pessoa mudou.
    pub scale: Option<f32>,
    /// Perfis que a pessoa alterou.
    profiles: Vec<(Profile, Settings)>,
}

impl Saved {
    /// Um arquivo ausente ou estragado vale como nada guardado.
    pub fn load() -> Self {
        output::config_folder()
            .and_then(|folder| fs::read_to_string(folder.join(FILE_NAME)))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn store(&self) -> io::Result<()> {
        let folder = output::config_folder()?;
        fs::create_dir_all(&folder)?;
        let text = serde_json::to_string_pretty(self)?;
        output::write_whole(&folder.join(FILE_NAME), |path| fs::write(path, text))
    }

    pub fn profile(&self, profile: Profile) -> Settings {
        self.profiles
            .iter()
            .find(|(saved, _)| *saved == profile)
            .map_or_else(|| profile.original(), |(_, settings)| *settings)
    }

    /// Troca os ajustes do perfil. Sem eles, voltam os de fábrica.
    pub fn set_profile(&mut self, profile: Profile, settings: Option<Settings>) {
        self.profiles.retain(|(saved, _)| *saved != profile);
        self.profiles
            .extend(settings.map(|settings| (profile, settings)));
    }
}

/// Largura e altura de `area` em pixels.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn pixels(area: Area, dpi: u16) -> (usize, usize) {
    let side = |mm: f64| (mm / 25.4 * f64::from(dpi)).round() as usize;
    (side(area.right - area.left), side(area.bottom - area.top))
}

/// Menor resolução do scanner que atende a `dpi`. O resto é redução.
pub fn scanner_dpi(dpi: u16) -> u16 {
    RESOLUTIONS
        .into_iter()
        .find(|native| *native >= dpi)
        .unwrap_or(MAX_DPI)
}

/// Lê o que foi digitado no campo, como `300` ou `300 DPI`.
pub fn parse_dpi(text: &str) -> Option<u16> {
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    digits
        .parse()
        .ok()
        .filter(|dpi| (MIN_DPI..=MAX_DPI).contains(dpi))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn typed_resolution_uses_the_next_one_of_the_scanner() {
        assert_eq!(parse_dpi("200 DPI"), Some(200));
        assert_eq!(parse_dpi("9999"), None);
        assert_eq!(parse_dpi(""), None);
        assert_eq!(pixels(Paper::A4.area().unwrap(), 300), (2480, 3508));
        assert_eq!(scanner_dpi(200), 300);
        assert_eq!(scanner_dpi(300), 300);
        assert_eq!(scanner_dpi(2400), 2400);
    }

    #[test]
    fn paper_is_recognized_by_its_size() {
        let mut area = Paper::A4.area().unwrap();
        assert_eq!(Paper::of(area), Paper::A4);
        assert_eq!(Paper::A4.to_string(), "A4 (210 × 297 mm)");
        area.right -= 30.0;
        assert_eq!(Paper::of(area), Paper::Free);
    }

    #[test]
    fn profiles_survive_the_file_format() {
        let changed = Settings {
            dpi: 450,
            ..Profile::Photo.original()
        };
        let mut saved = Saved::default();
        saved.set_profile(Profile::Photo, Some(changed));
        let text = serde_json::to_string(&saved).unwrap();
        let without_gamma = text.replace("\"gamma\":100,", "");
        assert_ne!(without_gamma, text);
        let back: Saved = serde_json::from_str(&without_gamma).unwrap();
        assert_eq!(back.profile(Profile::Photo), changed);
        assert_eq!(back.profile(Profile::A4), Profile::A4.original());
    }
}
