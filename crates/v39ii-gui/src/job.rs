use std::io::{self, Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use iced::widget::image::Allocation;
use v39ii_core::{
    Error, Event, Firmware, PngFile, ScanSettings, SimulatedScan, create_png, find_scanners,
    simulation_enabled,
};

use crate::output::TempImage;
use crate::raster::{Analysis, Raster};
use crate::scanner;
use crate::settings::{Tone, Work};
use crate::thumbnail::{Pixels, Thumbnail};

/// Blocos da imagem à espera do disco. Cada um tem até 256 KB.
const QUEUED_BLOCKS: usize = 256;

/// Digitalização em outra thread, para a janela não congelar.
pub struct Job {
    pub settings: ScanSettings,
    shared: Arc<Shared>,
    result: Receiver<Result<Finished, Failure>>,
    shown_bytes: usize,
}

/// Digitalização em andamento, com o que a pessoa pediu.
pub struct Running {
    pub job: Job,
    pub is_preview: bool,
    pub delivery: Option<Delivery>,
    pub work: Work,
    pub tone: Tone,
    pub dpi: u16,
    /// Imagem parcial.
    pub picture: Option<Allocation>,
    /// Uma imagem está a caminho da placa de vídeo.
    pub uploading: bool,
    /// Já acabou, mas falta mostrar a última parte da imagem.
    pub finished: Option<Result<Finished, Failure>>,
}

/// O que fazer com a página pedida por um botão do scanner. Ela vira um PDF só
/// dela e não entra na fila.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delivery {
    Pdf,
    Email,
    Print,
}

/// Como terminou uma digitalização sem erro.
pub enum Finished {
    Complete(Scanned),
    Cancelled,
}

pub struct Scanned {
    /// Vazio quando era só a prévia.
    pub file: Option<TempImage>,
    /// Imagem reduzida, para os ajustes na janela.
    pub thumbnail: Raster,
    pub analysis: Analysis,
}

/// Erro pronto para mostrar.
#[derive(Debug)]
pub struct Failure {
    pub message: String,
    pub hint: Option<&'static str>,
}

struct Shared {
    cancelled: AtomicBool,
    state: Mutex<State>,
}

struct State {
    thumbnail: Thumbnail,
    received: usize,
    /// Vazio durante a calibração.
    image_started: Option<Instant>,
}

/// Andamento para a barra de progresso.
#[derive(Debug, PartialEq)]
pub struct Progress {
    pub fraction: f32,
    /// Só depois de 2%: antes disso, a conta ainda erra muito.
    pub left: Option<Duration>,
}

impl Job {
    /// Começa a digitalizar. Com `save`, guarda também o PNG.
    pub fn start(settings: ScanSettings, save: bool) -> Self {
        let shared = Arc::new(Shared::new(&settings));
        let (sender, result) = channel();
        let worker = Arc::clone(&shared);
        thread::spawn(move || {
            let finished = run(&settings, save, &worker);
            let _ = sender.send(finished);
        });
        Self {
            settings,
            shared,
            result,
            shown_bytes: 0,
        }
    }

    /// Digitalização que nunca anda, para os testes.
    #[cfg(test)]
    pub fn idle(settings: ScanSettings) -> Self {
        let (_, result) = channel();
        Self {
            settings,
            shared: Arc::new(Shared::new(&settings)),
            result,
            shown_bytes: 0,
        }
    }

    /// Descarta a imagem. O scanner ainda termina a página: nenhuma gravação
    /// mostra um comando que pare o carro no meio.
    pub fn cancel(&self) {
        self.shared.cancelled.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.shared.cancelled.load(Ordering::Relaxed)
    }

    /// Devolve o resultado uma vez, quando a digitalização acaba.
    pub fn poll(&self) -> Option<Result<Finished, Failure>> {
        match self.result.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(Failure {
                message: "a digitalização parou por um erro interno".to_owned(),
                hint: Error::Interrupted.hint(),
            })),
        }
    }

    /// `None` enquanto a imagem não começa.
    pub fn progress(&self) -> Option<Progress> {
        let state = self.shared.state();
        let size = self.settings.image_size();
        Some(progress(
            state.received,
            size.bytes_per_line * size.height,
            state.image_started?.elapsed(),
        ))
    }

    /// Imagem até agora, se chegou algo novo desde a última chamada.
    pub fn new_image(&mut self) -> Option<Pixels> {
        let state = self.shared.state();
        if state.received == self.shown_bytes {
            return None;
        }
        self.shown_bytes = state.received;
        Some(state.thumbnail.image().clone())
    }
}

#[allow(clippy::cast_precision_loss)]
fn progress(received: usize, total: usize, elapsed: Duration) -> Progress {
    let fraction = received as f32 / total.max(1) as f32;
    Progress {
        fraction,
        left: (fraction >= 0.02).then(|| elapsed.mul_f32((1.0 / fraction - 1.0).max(0.0))),
    }
}

impl Shared {
    fn new(settings: &ScanSettings) -> Self {
        Self {
            cancelled: AtomicBool::new(false),
            state: Mutex::new(State {
                thumbnail: Thumbnail::new(settings),
                received: 0,
                image_started: None,
            }),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        Self {
            hint: error.hint(),
            message: error.to_string(),
        }
    }
}

impl Failure {
    fn disk(error: &io::Error) -> Self {
        Self {
            message: format!("não foi possível gravar a imagem: {error}"),
            hint: Some("confira o espaço livre na sua pasta pessoal"),
        }
    }
}

fn run(settings: &ScanSettings, save: bool, shared: &Shared) -> Result<Finished, Failure> {
    // Cria o arquivo antes de mover o scanner: erro de disco aparece já.
    let (file, png) = if save {
        let file = TempImage::new().map_err(|error| Failure::disk(&error))?;
        let png = create_png(file.path(), settings).map_err(|error| Failure::disk(&error))?;
        (Some(file), Some(png))
    } else {
        (None, None)
    };

    // Comprimir o PNG leva tempo. Em outra thread, isso não atrasa a leitura do
    // USB, a menos que a fila encha.
    let (sender, receiver) = sync_channel::<Vec<u8>>(QUEUED_BLOCKS);
    let (scanned, written) = thread::scope(|scope| {
        let writer = scope.spawn(|| write_image(receiver, png, shared));
        let scanned = scan(settings, |event| match event {
            Event::Reading(_) => {}
            Event::ImageStarted => shared.state().image_started = Some(Instant::now()),
            // Só falha se a outra thread morreu, o que o `join` mostra.
            Event::Rows(rows) => {
                let _ = sender.send(rows.to_vec());
            }
        });
        drop(sender);
        let written = writer
            .join()
            .unwrap_or_else(|_| Err(io::Error::other("a gravação parou")));
        (scanned, written)
    });
    scanned?;
    if shared.cancelled.load(Ordering::Relaxed) {
        return Ok(Finished::Cancelled);
    }
    written.map_err(|error| Failure::disk(&error))?;
    let thumbnail = Raster::from_pixels(shared.state().thumbnail.image());
    Ok(Finished::Complete(Scanned {
        file,
        analysis: Analysis::of(&thumbnail),
        thumbnail,
    }))
}

/// Um erro de disco não interrompe o scanner no meio: a fila continua andando,
/// e o erro é avisado no fim.
fn write_image(
    receiver: Receiver<Vec<u8>>,
    mut png: Option<PngFile>,
    shared: &Shared,
) -> io::Result<()> {
    let mut saved = Ok(());
    for rows in receiver {
        let cancelled = shared.cancelled.load(Ordering::Relaxed);
        if let Some(png) = &mut png
            && saved.is_ok()
            && !cancelled
        {
            saved = png.write_all(&rows);
        }
        let mut state = shared.state();
        state.received += rows.len();
        if !cancelled {
            state.thumbnail.push(&rows);
        }
    }
    saved?;
    match png {
        Some(png) if !shared.cancelled.load(Ordering::Relaxed) => Ok(png.finish()?),
        _ => Ok(()),
    }
}

/// Só retorna quando o carro volta à origem.
fn scan(settings: &ScanSettings, mut on_event: impl FnMut(Event<'_>)) -> Result<(), Error> {
    if simulation_enabled() {
        simulate(settings, on_event);
        return Ok(());
    }
    let _reserved = scanner::reserve();
    let firmware = Firmware::load(&Firmware::find()?)?;
    let scanners = find_scanners()?;
    let scanner = scanners.first().ok_or(Error::NotFound)?.open()?;
    scanner.scan(&firmware, settings, &mut on_event)
}

fn simulate(settings: &ScanSettings, mut on_event: impl FnMut(Event<'_>)) {
    on_event(Event::ImageStarted);
    let mut image = SimulatedScan::new(*settings);
    let mut line = vec![0; settings.image_size().bytes_per_line];
    while image.read_exact(&mut line).is_ok() {
        on_event(Event::Rows(&line));
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn estimates_the_time_left_only_after_two_percent() {
        let ten = Duration::from_secs(10);
        assert_eq!(progress(1, 100, ten).left, None);
        assert_eq!(progress(50, 100, ten).left, Some(ten));
        assert_eq!(progress(100, 100, ten).left, Some(Duration::ZERO));
    }

    #[test]
    fn writes_every_row_to_the_png() {
        let mut settings = ScanSettings {
            dpi: 75,
            ..ScanSettings::default()
        };
        settings.area.bottom = 5.0;
        let shared = Shared::new(&settings);
        let path = std::env::temp_dir().join(format!("v39ii-gui-{}.png", std::process::id()));
        let png = create_png(&path, &settings).unwrap();
        let (sender, receiver) = channel();
        let mut expected = Vec::new();
        simulate(&settings, |event| {
            if let Event::Rows(rows) = event {
                expected.extend_from_slice(rows);
                sender.send(rows.to_vec()).unwrap();
            }
        });
        drop(sender);
        write_image(receiver, Some(png), &shared).unwrap();

        let file = io::BufReader::new(std::fs::File::open(&path).unwrap());
        let mut reader = png::Decoder::new(file).read_info().unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut pixels).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(pixels, expected);
        assert_eq!(shared.state().received, expected.len());
    }
}
