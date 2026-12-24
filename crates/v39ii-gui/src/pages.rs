//! Páginas digitalizadas e como elas aparecem com os ajustes atuais.

use std::sync::Arc;

use iced::widget::image::Allocation;
use miniz_oxide::deflate::compress_to_vec_zlib;

use crate::export::{self, Sheet};
use crate::job::{Running, Scanned};
use crate::output::TempImage;
use crate::raster::{Analysis, Look, Raster};
use crate::settings::{Adjustments, Format, Settings, Tone};
use crate::thumbnail::Pixels;

/// Maior lado da miniatura, no dobro do tamanho em que ela aparece.
const MINI_SIDE: f64 = 240.0;

pub struct Page {
    /// Não muda quando a página troca de lugar.
    pub id: u64,
    file: Arc<TempImage>,
    pub tone: Tone,
    pub dpi: u16,
    scanned_dpi: u16,
    /// Largura e altura do arquivo final, antes de girar.
    size: (usize, usize),
    pub turns: u8,
    pub image: Preview,
    /// Tamanho estimado no arquivo final.
    pub bytes: usize,
}

/// Imagem reduzida com os ajustes, pronta para a tela.
pub struct Preview {
    thumbnail: Arc<Raster>,
    analysis: Analysis,
    pub large: Option<Allocation>,
    pub mini: Option<Allocation>,
    /// Ajustes com que as imagens acima foram feitas.
    shown: Option<Wanted>,
    has_large: bool,
}

/// Tudo o que muda a aparência ou o tamanho de uma página.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wanted {
    adjustments: Adjustments,
    tone: Tone,
    turns: u8,
    format: Format,
    quality: u8,
}

/// O que falta fazer para mostrar uma imagem. Roda fora da janela.
pub struct Work {
    pub wanted: Wanted,
    thumbnail: Arc<Raster>,
    analysis: Analysis,
    size: (usize, usize),
    file: Option<Arc<TempImage>>,
    /// Quanto o arquivo do scanner encolhe na resolução pedida.
    shrink: f64,
}

pub struct Rendered {
    pub large: Pixels,
    pub mini: Pixels,
    pub bytes: usize,
}

impl Preview {
    pub fn new(thumbnail: Raster, analysis: Analysis, first: Option<Allocation>) -> Self {
        Self {
            thumbnail: Arc::new(thumbnail),
            analysis,
            large: first,
            mini: None,
            shown: None,
            has_large: false,
        }
    }

    /// Libera a imagem grande de uma página que saiu da tela.
    pub fn drop_large(&mut self) {
        self.large = None;
        self.has_large = false;
    }

    fn is_stale(&self, wanted: Wanted, needs_large: bool) -> bool {
        self.shown != Some(wanted) || (needs_large && !self.has_large)
    }

    pub fn show(&mut self, wanted: Wanted, large: Option<Allocation>, mini: Option<Allocation>) {
        self.shown = Some(wanted);
        self.has_large = true;
        self.large = large;
        self.mini = mini;
    }

    /// Prévia do vidro: só cores, porque girar tiraria o recorte do lugar.
    pub fn glass_work(&self, settings: &Settings) -> Option<Work> {
        let wanted = Wanted {
            adjustments: Adjustments {
                deskew: false,
                ..settings.adjustments
            },
            tone: settings.tone,
            turns: 0,
            format: Format::Png,
            quality: 0,
        };
        self.is_stale(wanted, true).then(|| Work {
            wanted,
            thumbnail: Arc::clone(&self.thumbnail),
            analysis: self.analysis,
            size: (0, 0),
            file: None,
            shrink: 1.0,
        })
    }
}

impl Page {
    pub fn new(id: u64, running: Running, scanned: Scanned) -> Option<Self> {
        let scan = running.job.settings;
        let bytes = 0;
        Some(Self {
            id,
            file: Arc::new(scanned.file?),
            tone: running.tone,
            dpi: running.dpi,
            scanned_dpi: scan.dpi,
            size: crate::settings::pixels(scan.area, running.dpi),
            turns: 0,
            image: Preview::new(scanned.thumbnail, scanned.analysis, running.picture),
            bytes,
        })
    }

    pub fn work(&self, settings: &Settings, is_selected: bool) -> Option<Work> {
        let wanted = Wanted {
            adjustments: settings.adjustments,
            tone: self.tone,
            turns: self.turns,
            format: settings.format,
            quality: settings.quality,
        };
        self.image.is_stale(wanted, is_selected).then(|| Work {
            wanted,
            thumbnail: Arc::clone(&self.image.thumbnail),
            analysis: self.image.analysis,
            size: self.size,
            file: Some(Arc::clone(&self.file)),
            shrink: (f64::from(self.dpi) / f64::from(self.scanned_dpi)).min(1.0),
        })
    }

    /// Largura e altura como ela aparece.
    pub fn turned_size(&self) -> (usize, usize) {
        let (width, height) = self.size;
        if self.turns.is_multiple_of(2) {
            (width, height)
        } else {
            (height, width)
        }
    }

    pub fn turn(&mut self, quarters: u8) {
        self.turns = (self.turns + quarters) % 4;
    }

    pub fn sheet(&self, adjustments: Adjustments) -> Sheet {
        Sheet {
            file: Arc::clone(&self.file),
            scanned_dpi: self.scanned_dpi,
            dpi: self.dpi,
            look: Look::new(
                &self.image.thumbnail,
                self.image.analysis,
                adjustments,
                self.tone,
                self.turns,
            ),
        }
    }
}

impl Work {
    pub fn run(&self) -> Rendered {
        let wanted = &self.wanted;
        let look = Look::new(
            &self.thumbnail,
            self.analysis,
            wanted.adjustments,
            wanted.tone,
            wanted.turns,
        );
        let image = look.apply((*self.thumbnail).clone());
        #[allow(clippy::cast_precision_loss)]
        let mini = image.reduced((MINI_SIDE / image.width.max(image.height) as f64).min(1.0));
        Rendered {
            bytes: self.estimate(&image),
            large: to_pixels(&image),
            mini: to_pixels(&mini),
        }
    }

    /// Mede a imagem reduzida e leva a conta para o tamanho real. Os detalhes
    /// não crescem na mesma proporção da área, daí o expoente.
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    fn estimate(&self, image: &Raster) -> usize {
        let Some(file) = &self.file else {
            return 0;
        };
        let area = (self.size.0 * self.size.1) as f64;
        let growth = (area / (image.width * image.height) as f64).max(1.0);
        let sample = match (self.wanted.format, self.wanted.tone) {
            (_, Tone::BlackWhite) => compress_to_vec_zlib(&export::packed(image), 6).len(),
            (Format::Pdf | Format::Jpeg, _) => {
                export::jpeg(image, self.wanted.quality).map_or(0, |bytes| bytes.len())
            }
            (Format::Png | Format::Jxl, _) => {
                let scanned = std::fs::metadata(file.path()).map_or(0, |data| data.len());
                return (scanned as f64 * self.shrink * self.shrink) as usize;
            }
        };
        (sample as f64 * growth.powf(0.75)) as usize
    }
}

fn to_pixels(image: &Raster) -> Pixels {
    Pixels {
        width: image.width,
        height: image.height,
        rgba: image.to_rgba(),
    }
}
