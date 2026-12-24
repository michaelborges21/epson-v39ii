use std::fs::File;
use std::io::{self, BufWriter};
use std::path::Path;

use crate::{ColorMode, ScanSettings};

/// PNG que recebe as linhas da imagem aos poucos. Termine com `finish`.
pub type PngFile = png::StreamWriter<'static, BufWriter<File>>;

/// Cria um PNG com o tamanho, as cores e a resolução de `settings`.
///
/// # Errors
///
/// Falha se o arquivo não puder ser criado ou escrito.
pub fn create_png(path: &Path, settings: &ScanSettings) -> io::Result<PngFile> {
    let size = settings.image_size();
    let to_u32 = |value| u32::try_from(value).map_err(io::Error::other);
    let mut encoder = png::Encoder::new(
        BufWriter::new(File::create(path)?),
        to_u32(size.width)?,
        to_u32(size.height)?,
    );
    encoder.set_color(match settings.mode {
        ColorMode::Color => png::ColorType::Rgb,
        ColorMode::Gray => png::ColorType::Grayscale,
    });
    encoder.set_depth(png::BitDepth::Eight);
    // O PNG guarda pontos por metro.
    let per_meter = (u32::from(settings.dpi) * 10_000 + 127) / 254;
    encoder.set_pixel_dims(Some(png::PixelDimensions {
        xppu: per_meter,
        yppu: per_meter,
        unit: png::Unit::Meter,
    }));
    Ok(encoder.write_header()?.into_stream_writer()?)
}
