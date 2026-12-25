//! Arquivos finais: PDF, PNG, JPEG e JPEG XL.

use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use jpeg_encoder::{ColorType, Encoder, PixelDensity};
use miniz_oxide::deflate::compress_to_vec_zlib;
use pdf_writer::types::TextRenderingMode;
use pdf_writer::{Content, Filter, Finish, Name, Pdf, Rect, Ref, Str};
use zune_core::bit_depth::BitDepth;
use zune_core::colorspace::ColorSpace;
use zune_core::options::EncoderOptions;
use zune_jpegxl::JxlSimpleEncoder;

use crate::ocr::{self, Word};
use crate::output::{self, TempImage};
use crate::raster::{Look, Raster};
use crate::settings::Format;

/// Uma página a gravar.
pub struct Sheet {
    pub file: Arc<TempImage>,
    /// Resolução do arquivo do scanner.
    pub scanned_dpi: u16,
    /// Resolução pedida.
    pub dpi: u16,
    pub look: Look,
}

pub struct Export {
    pub sheets: Vec<Sheet>,
    pub format: Format,
    pub quality: u8,
    /// Todas as páginas em um só PDF.
    pub single_pdf: bool,
    pub ocr: bool,
    pub destination: Destination,
}

pub enum Destination {
    /// Nome livre nesta pasta.
    Folder(PathBuf),
    File(PathBuf),
}

/// Página pronta, já com os ajustes.
struct Finished {
    image: Raster,
    dpi: u16,
    black_white: bool,
    words: Vec<Word>,
}

impl Export {
    /// Grava tudo e devolve os arquivos. `page` acompanha a página em curso.
    pub fn run(self, page: &AtomicUsize) -> io::Result<Vec<PathBuf>> {
        let first = match &self.destination {
            Destination::File(path) => path.clone(),
            Destination::Folder(folder) => {
                fs::create_dir_all(folder)?;
                output::free_path(folder, self.format.extension())
            }
        };
        if self.format == Format::Pdf && self.single_pdf {
            let mut document = Document::new(self.quality);
            for (index, sheet) in self.sheets.iter().enumerate() {
                page.store(index + 1, Ordering::Relaxed);
                document.add(&self.prepare(sheet)?)?;
            }
            document.save(&first)?;
            return Ok(vec![first]);
        }
        let mut saved = Vec::new();
        for (index, sheet) in self.sheets.iter().enumerate() {
            page.store(index + 1, Ordering::Relaxed);
            let path = match &self.destination {
                Destination::Folder(folder) => output::free_path(folder, self.format.extension()),
                Destination::File(path) => output::numbered(path, index + 1),
            };
            // O diálogo só confirmou a troca do primeiro arquivo.
            if index > 0 && path.exists() {
                return Err(io::Error::other(format!("{} já existe", path.display())));
            }
            // Sem nada a mudar, o arquivo do scanner já serve. Isso dispensa abrir
            // a imagem inteira, que em 2400 dpi passa de 1 GB.
            if self.format == Format::Png
                && sheet.dpi == sheet.scanned_dpi
                && sheet.look.is_neutral()
            {
                output::write_whole(&path, |path| fs::copy(sheet.file.path(), path).map(|_| ()))?;
                saved.push(path);
                continue;
            }
            let finished = self.prepare(sheet)?;
            match self.format {
                Format::Pdf => {
                    let mut document = Document::new(self.quality);
                    document.add(&finished)?;
                    document.save(&path)?;
                }
                Format::Png => output::write_whole(&path, |path| write_png(path, &finished))?,
                Format::Jpeg => {
                    let bytes = jpeg_at(&finished.image, finished.dpi, self.quality)?;
                    output::write_whole(&path, |path| fs::write(path, bytes))?;
                }
                Format::Jxl => output::write_whole(&path, |path| write_jxl(path, &finished.image))?,
            }
            saved.push(path);
        }
        Ok(saved)
    }

    fn prepare(&self, sheet: &Sheet) -> io::Result<Finished> {
        self.check_memory(sheet)?;
        let path = sheet.file.path();
        let image = if sheet.dpi < sheet.scanned_dpi {
            let scale = f64::from(sheet.dpi) / f64::from(sheet.scanned_dpi);
            sheet.look.apply(&Raster::load(path)?.reduced(scale))
        } else {
            sheet.look.open(path)?
        };
        let mut finished = Finished {
            image,
            dpi: sheet.dpi,
            black_white: sheet.look.is_black_white(),
            words: Vec::new(),
        };
        if self.ocr && self.format == Format::Pdf {
            finished.words = read_words(&finished)?;
        }
        Ok(finished)
    }

    /// Melhor recusar do que travar o computador.
    fn check_memory(&self, sheet: &Sheet) -> io::Result<()> {
        let decoder = png::Decoder::new(io::BufReader::new(File::open(sheet.file.path())?));
        let reader = decoder.read_info()?;
        let info = reader.info();
        let pixels = info.width as usize * info.height as usize;
        let opened = pixels * info.color_type.samples();
        let done = if sheet.look.is_gray() { pixels } else { opened };
        // Medido com páginas A4 de 2400 dpi. O codificador de JPEG XL usa mais
        // duas vezes a imagem.
        let needed = match self.format {
            Format::Jxl => done * 3,
            _ => done + done / 4,
        };
        let needed = if sheet.dpi < sheet.scanned_dpi {
            needed.max(opened * 2)
        } else {
            needed
        };
        let available = fs::read_to_string("/proc/meminfo")?
            .lines()
            .find_map(|line| line.strip_prefix("MemAvailable:"))
            .and_then(|line| line.split_whitespace().next()?.parse::<usize>().ok())
            .unwrap_or(usize::MAX);
        if needed / 1024 > available {
            return Err(io::Error::other(
                "falta memória para esta página; use uma resolução ou uma área menor",
            ));
        }
        Ok(())
    }
}

/// O Tesseract foi feito para uns 300 dpi e recusa imagens de mais de 2 GB.
/// Acima disso, ele lê uma cópia reduzida.
fn read_words(page: &Finished) -> io::Result<Vec<Word>> {
    let copy = TempImage::new()?;
    if page.dpi <= OCR_DPI {
        write_png(copy.path(), page)?;
        return ocr::read(copy.path(), page.dpi);
    }
    let small = Finished {
        image: page.image.reduced(f64::from(OCR_DPI) / f64::from(page.dpi)),
        dpi: OCR_DPI,
        // A média de preto e branco dá tons de cinza.
        black_white: false,
        words: Vec::new(),
    };
    write_png(copy.path(), &small)?;
    let scale = f32::from(page.dpi) / f32::from(OCR_DPI);
    let words = ocr::read(copy.path(), OCR_DPI)?;
    Ok(words.into_iter().map(|word| word.scaled(scale)).collect())
}

/// Para estimar o tamanho, sem se importar com a resolução.
pub fn jpeg(image: &Raster, quality: u8) -> io::Result<Vec<u8>> {
    jpeg_at(image, 72, quality)
}

fn jpeg_at(image: &Raster, dpi: u16, quality: u8) -> io::Result<Vec<u8>> {
    let side = |side| {
        u16::try_from(side).map_err(|_| io::Error::other("a imagem é grande demais para JPEG"))
    };
    let mut bytes = Vec::new();
    let mut encoder = Encoder::new(&mut bytes, quality.clamp(1, 100));
    encoder.set_density(PixelDensity::dpi(dpi));
    let color = if image.channels == 3 {
        ColorType::Rgb
    } else {
        ColorType::Luma
    };
    encoder
        .encode(&image.data, side(image.width)?, side(image.height)?, color)
        .map_err(io::Error::other)?;
    Ok(bytes)
}

/// Um bit por pixel, com cada linha completada até o byte. Branco é 1.
pub fn packed(image: &Raster) -> Vec<u8> {
    image
        .data
        .chunks_exact(image.width)
        .flat_map(|line| {
            line.chunks(8).map(|pixels| {
                pixels
                    .iter()
                    .enumerate()
                    .fold(0, |byte, (bit, pixel)| byte | ((pixel >> 7) << (7 - bit)))
            })
        })
        .collect()
}

fn write_png(path: &Path, page: &Finished) -> io::Result<()> {
    let image = &page.image;
    let side = |side| u32::try_from(side).map_err(io::Error::other);
    let file = BufWriter::new(File::create(path)?);
    let mut encoder = png::Encoder::new(file, side(image.width)?, side(image.height)?);
    encoder.set_color(if image.channels == 3 {
        png::ColorType::Rgb
    } else {
        png::ColorType::Grayscale
    });
    let per_meter = (u32::from(page.dpi) * 10_000 + 127) / 254;
    encoder.set_pixel_dims(Some(png::PixelDimensions {
        xppu: per_meter,
        yppu: per_meter,
        unit: png::Unit::Meter,
    }));
    if page.black_white {
        encoder.set_depth(png::BitDepth::One);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(&packed(image))?;
        writer.finish()?;
    } else {
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(&image.data)?;
        writer.finish()?;
    }
    Ok(())
}

/// Sem perdas. O codificador em Rust com licença livre não faz o modo com
/// perdas.
fn write_jxl(path: &Path, image: &Raster) -> io::Result<()> {
    let color = if image.channels == 3 {
        ColorSpace::RGB
    } else {
        ColorSpace::Luma
    };
    let options = EncoderOptions::new(image.width, image.height, color, BitDepth::Eight);
    let mut bytes = Vec::new();
    JxlSimpleEncoder::new(&image.data, options)
        .encode(&mut bytes)
        .map_err(|error| io::Error::other(format!("JPEG XL: {error:?}")))?;
    let mut file = File::create(path)?;
    file.write_all(&bytes)
}

/// PDF montado página a página.
struct Document {
    pdf: Pdf,
    quality: u8,
    pages: Vec<Ref>,
    next: i32,
}

/// Resolução em que o OCR lê a página.
const OCR_DPI: u16 = 300;
const CATALOG: Ref = Ref::new(1);
const PAGES: Ref = Ref::new(2);
const FONT: Ref = Ref::new(3);
const POINTS_PER_INCH: f32 = 72.0;

impl Document {
    fn new(quality: u8) -> Self {
        Self {
            pdf: Pdf::new(),
            quality,
            pages: Vec::new(),
            next: 4,
        }
    }

    fn reference(&mut self) -> Ref {
        self.next += 1;
        Ref::new(self.next - 1)
    }

    #[allow(clippy::cast_precision_loss)]
    fn add(&mut self, page: &Finished) -> io::Result<()> {
        let image = &page.image;
        let scale = POINTS_PER_INCH / f32::from(page.dpi);
        let (width, height) = (image.width as f32 * scale, image.height as f32 * scale);
        let (page_ref, image_ref, content_ref) =
            (self.reference(), self.reference(), self.reference());
        self.pages.push(page_ref);

        let mut writer = self.pdf.page(page_ref);
        writer
            .parent(PAGES)
            .media_box(Rect::new(0.0, 0.0, width, height))
            .contents(content_ref);
        let mut resources = writer.resources();
        resources.x_objects().pair(Name(b"Pagina"), image_ref);
        resources.fonts().pair(Name(b"Texto"), FONT);
        resources.finish();
        writer.finish();

        let (bytes, filter, bits) = if page.black_white {
            (
                compress_to_vec_zlib(&packed(image), 9),
                Filter::FlateDecode,
                1,
            )
        } else {
            (
                jpeg_at(image, page.dpi, self.quality)?,
                Filter::DctDecode,
                8,
            )
        };
        let side = |side| i32::try_from(side).map_err(io::Error::other);
        let mut writer = self.pdf.image_xobject(image_ref, &bytes);
        writer.filter(filter);
        writer
            .width(side(image.width)?)
            .height(side(image.height)?)
            .bits_per_component(bits);
        if image.channels == 3 {
            writer.color_space().device_rgb();
        } else {
            writer.color_space().device_gray();
        }
        writer.finish();

        let mut content = Content::new();
        content.save_state();
        content.transform([width, 0.0, 0.0, height, 0.0, 0.0]);
        content.x_object(Name(b"Pagina"));
        content.restore_state();
        write_words(&mut content, &page.words, scale, height);
        let content = compress_to_vec_zlib(&content.finish(), 6);
        self.pdf
            .stream(content_ref, &content)
            .filter(Filter::FlateDecode);
        Ok(())
    }

    fn save(mut self, path: &Path) -> io::Result<()> {
        self.pdf.catalog(CATALOG).pages(PAGES);
        let count = i32::try_from(self.pages.len()).map_err(io::Error::other)?;
        self.pdf.pages(PAGES).kids(self.pages).count(count);
        self.pdf
            .type1_font(FONT)
            .base_font(Name(b"Helvetica"))
            .encoding_predefined(Name(b"WinAnsiEncoding"));
        let bytes = self.pdf.finish();
        output::write_whole(path, |path| fs::write(path, bytes))
    }
}

/// Texto invisível por cima da imagem: é o que a busca e a cópia encontram.
#[allow(clippy::cast_precision_loss)]
fn write_words(content: &mut Content, words: &[Word], scale: f32, page_height: f32) {
    if words.is_empty() {
        return;
    }
    content.begin_text();
    content.set_text_rendering_mode(TextRenderingMode::Invisible);
    for word in words {
        let mut text = windows_1252(&word.text);
        let size = (word.height * scale).max(1.0);
        let units: u32 = word.text.chars().map(helvetica_width).sum();
        let natural = units as f32 * size / 1000.0;
        // Sem o espaço, os leitores juntam palavras próximas.
        text.push(b' ');
        content.set_font(Name(b"Texto"), size);
        content.set_horizontal_scaling(word.width * scale / natural * 100.0);
        let bottom = page_height - (word.top + word.height) * scale;
        content.set_text_matrix([1.0, 0.0, 0.0, 1.0, word.left * scale, bottom]);
        content.show(Str(&text));
    }
    content.end_text();
}

/// Largura de uma letra da Helvetica, em milésimos da altura.
fn helvetica_width(letter: char) -> u32 {
    /// Do espaço ao til, pela tabela de medidas da Adobe.
    const WIDTHS: [u16; 95] = [
        278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556,
        556, 556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722,
        722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722,
        667, 944, 667, 667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556,
        556, 222, 222, 500, 222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500,
        500, 334, 260, 334, 584,
    ];
    // O acento não muda a largura da letra.
    let base = match letter {
        'À'..='Å' => 'A',
        'Ç' => 'C',
        'È'..='Ë' => 'E',
        'Ì'..='Ï' => 'I',
        'Ò'..='Ö' => 'O',
        'Ù'..='Ü' => 'U',
        'ç' => 'c',
        'ì'..='ï' => 'i',
        other => other,
    };
    (base as usize)
        .checked_sub(32)
        .and_then(|index| WIDTHS.get(index))
        .map_or(556, |width| u32::from(*width))
}

/// Codificação das fontes padrão do PDF, que cobre o português.
fn windows_1252(text: &str) -> Vec<u8> {
    text.chars()
        .map(|letter| match letter {
            '€' => 0x80,
            '…' => 0x85,
            '‘' => 0x91,
            '’' => 0x92,
            '“' => 0x93,
            '”' => 0x94,
            '•' => 0x95,
            '–' => 0x96,
            '—' => 0x97,
            ' '..='~' | '\u{a0}'..='ÿ' => u8::try_from(u32::from(letter)).unwrap_or(b'?'),
            _ => b'?',
        })
        .collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::raster::Analysis;
    use crate::settings::{Adjustments, NEUTRAL_GAMMA, Tone};

    fn sheet(tone: Tone) -> Sheet {
        let image = Raster {
            width: 90,
            height: 60,
            channels: 3,
            data: (0..90 * 60)
                .flat_map(|i| [(i % 251) as u8, 200, 90])
                .collect(),
        };
        let file = TempImage::new().unwrap();
        let page = Finished {
            image: image.clone(),
            dpi: 300,
            black_white: false,
            words: Vec::new(),
        };
        write_png(file.path(), &page).unwrap();
        let adjustments = Adjustments {
            brightness: 0,
            contrast: 0,
            gamma: NEUTRAL_GAMMA,
            deskew: false,
            clean: false,
        };
        Sheet {
            file: Arc::new(file),
            scanned_dpi: 300,
            dpi: 200,
            look: Look::new(&image, Analysis::default(), adjustments, tone, 1),
        }
    }

    fn export(format: Format, single_pdf: bool, tone: Tone, name: &str) -> Vec<PathBuf> {
        let folder = std::env::temp_dir().join(format!("v39ii-gui-{name}-{}", std::process::id()));
        Export {
            sheets: vec![sheet(tone), sheet(tone)],
            format,
            quality: 85,
            single_pdf,
            ocr: false,
            destination: Destination::Folder(folder),
        }
        .run(&AtomicUsize::new(0))
        .unwrap()
    }

    #[test]
    fn png_has_the_asked_resolution_and_rotation() {
        for (tone, name) in [(Tone::Color, "png-cor"), (Tone::BlackWhite, "png-pb")] {
            let saved = export(Format::Png, true, tone, name);
            assert_eq!(saved.len(), 2);
            let file = io::BufReader::new(File::open(&saved[0]).unwrap());
            let reader = png::Decoder::new(file).read_info().unwrap();
            assert_eq!((reader.info().width, reader.info().height), (40, 60));
            let depth = reader.info().bit_depth;
            assert_eq!(depth == png::BitDepth::One, tone == Tone::BlackWhite);
            fs::remove_dir_all(saved[0].parent().unwrap()).unwrap();
        }
    }

    #[test]
    fn untouched_png_is_the_file_from_the_scanner() {
        let mut sheet = sheet(Tone::Color);
        sheet.dpi = 300;
        sheet.look = sheet.look.without_turns();
        let original = fs::read(sheet.file.path()).unwrap();
        let path = std::env::temp_dir().join(format!("v39ii-gui-igual-{}.png", std::process::id()));
        let export = Export {
            sheets: vec![sheet],
            format: Format::Png,
            quality: 85,
            single_pdf: true,
            ocr: false,
            destination: Destination::File(path.clone()),
        };
        export.run(&AtomicUsize::new(0)).unwrap();
        assert_eq!(fs::read(&path).unwrap(), original);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn pages_go_to_one_pdf_or_to_several() {
        let one = export(Format::Pdf, true, Tone::Color, "pdf-um");
        assert_eq!(one.len(), 1);
        let bytes = fs::read(&one[0]).unwrap();
        assert!(bytes.starts_with(b"%PDF-"));
        let count = bytes.windows(8).filter(|w| w == b"/Count 2").count();
        assert_eq!(count, 1);
        fs::remove_dir_all(one[0].parent().unwrap()).unwrap();

        let several = export(Format::Pdf, false, Tone::Gray, "pdf-varios");
        assert_eq!(several.len(), 2);
        fs::remove_dir_all(several[0].parent().unwrap()).unwrap();
    }

    #[test]
    fn writes_jpeg_and_jpeg_xl() {
        let jpeg = export(Format::Jpeg, true, Tone::Color, "jpeg");
        assert!(fs::read(&jpeg[0]).unwrap().starts_with(&[0xff, 0xd8]));
        fs::remove_dir_all(jpeg[0].parent().unwrap()).unwrap();
        let jxl = export(Format::Jxl, true, Tone::Gray, "jxl");
        assert!(fs::read(&jxl[0]).unwrap().starts_with(&[0xff, 0x0a]));
        fs::remove_dir_all(jxl[0].parent().unwrap()).unwrap();
    }

    #[test]
    fn portuguese_fits_the_pdf_encoding() {
        assert_eq!(windows_1252("Ação"), [b'A', 0xe7, 0xe3, b'o']);
        assert_eq!(windows_1252("–日"), [0x96, b'?']);
        assert_eq!(
            [' ', 'A', 'Á', 'i', 'ã', '~'].map(helvetica_width),
            [278, 667, 667, 222, 556, 584]
        );
    }
}
