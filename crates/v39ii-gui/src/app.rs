//! Estado da janela e o que cada mensagem muda nele.

use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use iced::futures::channel::oneshot;
use iced::keyboard::{self, Key, key::Named};
use iced::widget::image::{self, Allocation};
use iced::{Subscription, Task, window};
use v39ii_core::{Area, ColorMode, ScanSettings, find_scanners, simulation_enabled};

use crate::job::{Failure, Finished, Job};
use crate::output::{self, TempImage};
use crate::stage::{Gesture, Viewpoint};

/// Resolução da prévia. O scanner lê a 300 dpi, e o driver reduz.
const PREVIEW_DPI: u16 = 75;
/// Intervalo entre as buscas pelo scanner. A busca não conversa com ele.
const DETECT_EVERY: Duration = Duration::from_secs(2);
/// Intervalo entre os quadros durante a digitalização.
const FRAME: Duration = Duration::from_millis(150);

/// O que a janela mostra.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Glass,
    Result,
}

/// O que a pessoa pediu e que apagaria uma imagem ainda não salva.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    Scan,
    Close,
}

#[derive(Clone, Debug)]
pub enum Message {
    Mode(ColorMode),
    Dpi(u16),
    Crop(Option<Area>),
    Gesture(Gesture),
    Show(View),
    Look(Viewpoint),

    Preview,
    Scan,
    Save,
    Cancel,
    /// Respostas da pergunta em aberto.
    SaveFirst,
    Discard,
    CancelAndClose,
    Back,

    Key(keyboard::Event),
    CloseRequested,
    /// Hora de olhar o andamento da digitalização.
    Tick,
    /// A imagem parcial está pronta para aparecer.
    Uploaded(Result<Allocation, image::Error>),
    Detect,
    Detected(bool),
    /// `None` se a pessoa desistiu.
    FileChosen(Option<PathBuf>),
    Saved(Result<PathBuf, String>),
}

pub struct Scanned {
    pub picture: Option<Allocation>,
    /// Vazio depois de salvar.
    pub unsaved: Option<Arc<TempImage>>,
}

pub struct Running {
    pub job: Job,
    pub is_preview: bool,
    /// Imagem parcial.
    pub picture: Option<Allocation>,
    /// Uma imagem está a caminho da placa de vídeo.
    uploading: bool,
    /// Já acabou, mas falta mostrar a última parte da imagem.
    finished: Option<Result<Finished, Failure>>,
}

pub struct App {
    pub mode: ColorMode,
    pub dpi: u16,
    /// Recorte escolhido. Sem ele, vale o vidro inteiro.
    pub crop: Option<Area>,
    pub viewpoint: Viewpoint,
    pub view: View,
    /// Última prévia.
    pub glass: Option<Allocation>,
    pub result: Option<Scanned>,
    pub running: Option<Running>,

    pub folder: PathBuf,
    pub choosing_file: bool,
    pub saving: bool,

    /// Pedido à espera de resposta.
    pub question: Option<Request>,
    /// Pedido a cumprir assim que a imagem for salva.
    after_save: Option<Request>,
    /// Fecha quando o carro voltar.
    pub closing: bool,

    pub notice: Option<Result<String, Failure>>,
    pub connected: bool,
}

impl App {
    pub fn new() -> (Self, Task<Message>) {
        let app = Self {
            mode: ColorMode::Color,
            dpi: 300,
            crop: None,
            viewpoint: Viewpoint::default(),
            view: View::Glass,
            glass: None,
            result: None,
            running: None,
            folder: output::default_folder(),
            choosing_file: false,
            saving: false,
            question: None,
            after_save: None,
            closing: false,
            notice: None,
            connected: simulation_enabled(),
        };
        (app, Task::done(Message::Detect))
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let mut all = vec![
            keyboard::listen().map(Message::Key),
            window::close_requests().map(|_| Message::CloseRequested),
        ];
        if !simulation_enabled() {
            all.push(iced::time::every(DETECT_EVERY).map(|_| Message::Detect));
        }
        if self.running.is_some() {
            all.push(iced::time::every(FRAME).map(|_| Message::Tick));
        }
        Subscription::batch(all)
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Mode(mode) => self.mode = mode,
            Message::Dpi(dpi) => self.dpi = dpi,
            Message::Crop(crop) => {
                self.crop = crop;
                self.show(View::Glass);
            }
            Message::Gesture(Gesture::Crop(crop)) => self.crop = crop,
            Message::Gesture(Gesture::Look(viewpoint)) | Message::Look(viewpoint) => {
                self.viewpoint = viewpoint;
            }
            Message::Show(view) => self.show(view),

            Message::Preview if self.is_ready() => self.start(true),
            Message::Scan if self.is_ready() => {
                if self.has_unsaved() {
                    self.question = Some(Request::Scan);
                } else {
                    self.start(false);
                }
            }
            Message::Save if self.can_save() => return self.choose_file(),
            Message::Preview | Message::Scan | Message::Save => {}
            Message::Cancel => {
                if let Some(running) = &self.running {
                    running.job.cancel();
                }
            }

            Message::SaveFirst => {
                self.after_save = self.question.take();
                if self.can_save() {
                    return self.choose_file();
                }
            }
            Message::Discard => {
                self.result = None;
                if let Some(request) = self.question.take() {
                    return self.fulfil(request);
                }
            }
            Message::CancelAndClose => {
                self.question = None;
                return self.cancel_and_close();
            }
            Message::Back => self.question = None,

            Message::Key(event) => return self.shortcut(&event),
            Message::CloseRequested => return self.close_requested(),
            Message::Tick => return self.tick(),
            Message::Uploaded(picture) => return self.uploaded(picture.ok()),
            Message::Detect if !simulation_enabled() => {
                return in_background(|| {
                    find_scanners().is_ok_and(|scanners| !scanners.is_empty())
                })
                .map(|found| Message::Detected(found.unwrap_or(false)));
            }
            Message::Detect => {}
            Message::Detected(connected) => self.connected = connected,
            Message::FileChosen(path) => return self.file_chosen(path),
            Message::Saved(saved) => return self.saved(saved),
        }
        Task::none()
    }

    pub fn has_unsaved(&self) -> bool {
        self.result
            .as_ref()
            .is_some_and(|result| result.unsaved.is_some())
    }

    pub fn is_busy(&self) -> bool {
        self.running.is_some() || self.choosing_file || self.saving
    }

    /// Pode começar uma digitalização.
    pub fn is_ready(&self) -> bool {
        self.connected && !self.is_busy() && self.question.is_none()
    }

    pub fn can_save(&self) -> bool {
        !self.is_busy() && self.has_unsaved()
    }

    pub fn settings(&self) -> ScanSettings {
        ScanSettings {
            mode: self.mode,
            dpi: self.dpi,
            area: self.crop.unwrap_or(ScanSettings::default().area),
        }
    }

    fn show(&mut self, view: View) {
        if self.view != view {
            self.view = view;
            self.viewpoint = Viewpoint::default();
        }
    }

    fn start(&mut self, preview: bool) {
        let settings = if preview {
            ScanSettings {
                dpi: PREVIEW_DPI,
                ..ScanSettings::default()
            }
        } else {
            self.result = None;
            self.settings()
        };
        self.notice = None;
        self.view = if preview { View::Glass } else { View::Result };
        self.viewpoint = Viewpoint::default();
        self.running = Some(Running {
            job: Job::start(settings, !preview),
            is_preview: preview,
            picture: None,
            uploading: false,
            finished: None,
        });
    }

    fn fulfil(&mut self, request: Request) -> Task<Message> {
        match request {
            Request::Scan => {
                if self.is_ready() {
                    self.start(false);
                }
                Task::none()
            }
            Request::Close => iced::exit(),
        }
    }

    fn tick(&mut self) -> Task<Message> {
        let Some(running) = &mut self.running else {
            return Task::none();
        };
        if running.uploading {
            return Task::none();
        }
        // O resultado antes da imagem: assim, a última parte não se perde.
        running.finished = running.job.poll();
        if let Some(pixels) = running.job.new_image() {
            running.uploading = true;
            let to_u32 = |side| u32::try_from(side).unwrap_or(u32::MAX);
            let handle =
                image::Handle::from_rgba(to_u32(pixels.width), to_u32(pixels.height), pixels.rgba);
            // Só troca a imagem quando a nova está pronta. Sem isso, a tela
            // piscaria a cada quadro.
            return image::allocate(handle).map(Message::Uploaded);
        }
        if running.finished.is_some() {
            return self.finish();
        }
        Task::none()
    }

    fn uploaded(&mut self, picture: Option<Allocation>) -> Task<Message> {
        let Some(running) = &mut self.running else {
            return Task::none();
        };
        running.uploading = false;
        if picture.is_some() {
            running.picture = picture;
        }
        if running.finished.is_some() {
            return self.finish();
        }
        Task::none()
    }

    fn finish(&mut self) -> Task<Message> {
        let Some(running) = self.running.take() else {
            return Task::none();
        };
        match running.finished {
            Some(Ok(Finished::Complete(_))) if running.is_preview => self.glass = running.picture,
            Some(Ok(Finished::Complete(file))) => {
                self.result = Some(Scanned {
                    picture: running.picture,
                    unsaved: file.map(Arc::new),
                });
                self.notice = Some(Ok("Pronto. Falta salvar.".to_owned()));
            }
            Some(Ok(Finished::Cancelled)) => {
                self.show(View::Glass);
                self.notice = Some(Ok("Cancelado. O scanner está livre.".to_owned()));
            }
            Some(Err(failure)) => {
                self.show(View::Glass);
                self.notice = Some(Err(failure));
            }
            None => {}
        }
        if self.closing {
            return iced::exit();
        }
        // A pergunta era sobre uma digitalização que acabou sem deixar imagem.
        if !self.has_unsaved()
            && let Some(request) = self.question.take()
        {
            return self.fulfil(request);
        }
        Task::none()
    }

    fn choose_file(&mut self) -> Task<Message> {
        self.notice = None;
        self.choosing_file = true;
        let folder = self.folder.clone();
        in_background(move || {
            rfd::FileDialog::new()
                .set_title("Salvar a digitalização")
                .add_filter("Imagem PNG", &["png"])
                .set_file_name(output::suggested_name(&folder))
                .set_directory(&folder)
                .save_file()
        })
        .map(|chosen| Message::FileChosen(chosen.flatten()))
    }

    fn file_chosen(&mut self, chosen: Option<PathBuf>) -> Task<Message> {
        self.choosing_file = false;
        let image = self
            .result
            .as_ref()
            .and_then(|result| result.unsaved.clone());
        let (Some(chosen), Some(image)) = (chosen, image) else {
            self.after_save = None;
            return Task::none();
        };
        let destination = match output::with_extension(chosen) {
            Ok(path) => path,
            Err(message) => {
                self.after_save = None;
                self.notice = Some(Err(Failure {
                    message,
                    hint: None,
                }));
                return Task::none();
            }
        };
        if let Some(folder) = destination.parent() {
            self.folder = folder.to_owned();
        }
        self.saving = true;
        // Copiar 600 MB para um pendrive demora.
        in_background(move || {
            image
                .save(&destination)
                .map(|()| destination)
                .map_err(|error| error.to_string())
        })
        .map(|saved| Message::Saved(saved.unwrap_or_else(|| Err("a gravação parou".to_owned()))))
    }

    fn saved(&mut self, saved: Result<PathBuf, String>) -> Task<Message> {
        self.saving = false;
        let next = self.after_save.take();
        match saved {
            Ok(path) => {
                if let Some(result) = &mut self.result {
                    result.unsaved = None;
                }
                self.notice = Some(Ok(format!("Salvo em {}", path.display())));
                next.map_or_else(Task::none, |request| self.fulfil(request))
            }
            Err(message) => {
                self.notice = Some(Err(Failure {
                    message: format!("não foi possível salvar: {message}"),
                    hint: Some("a imagem continua aqui; tente outra pasta"),
                }));
                Task::none()
            }
        }
    }

    /// Sair com o carro no meio do vidro deixaria o scanner travado.
    fn close_requested(&mut self) -> Task<Message> {
        if self.closing {
            return Task::none();
        }
        if self.saving {
            // Fecha sozinha quando terminar de salvar.
            self.after_save = Some(Request::Close);
            return Task::none();
        }
        match &self.running {
            Some(running) if running.is_preview || running.job.is_cancelled() => {
                self.cancel_and_close()
            }
            None if !self.has_unsaved() => iced::exit(),
            _ => {
                self.question = Some(Request::Close);
                Task::none()
            }
        }
    }

    fn cancel_and_close(&mut self) -> Task<Message> {
        match &self.running {
            Some(running) => {
                running.job.cancel();
                self.closing = true;
                Task::none()
            }
            // Acabou enquanto a pergunta estava aberta.
            None => self.close_requested(),
        }
    }

    fn shortcut(&mut self, event: &keyboard::Event) -> Task<Message> {
        let keyboard::Event::KeyPressed {
            key,
            modifiers,
            repeat: false,
            ..
        } = event
        else {
            return Task::none();
        };
        if self.question.is_some() {
            if *key == Key::Named(Named::Escape) {
                self.question = None;
            }
            return Task::none();
        }
        if !modifiers.command() {
            return Task::none();
        }
        match key.as_ref() {
            Key::Character("p" | "P") => self.update(Message::Preview),
            Key::Character("s" | "S") => self.update(Message::Save),
            Key::Named(Named::Enter) => self.update(Message::Scan),
            _ => Task::none(),
        }
    }
}

/// Roda `work` em outra thread, para a janela não congelar. O resultado é
/// `None` se ela parar no meio.
fn in_background<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Task<Option<T>> {
    let (sender, receiver) = oneshot::channel();
    thread::spawn(move || {
        let _ = sender.send(work());
    });
    Task::perform(receiver, Result::ok)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn with_unsaved_image() -> App {
        let (mut app, _) = App::new();
        app.connected = true;
        app.result = Some(Scanned {
            picture: None,
            unsaved: Some(Arc::new(TempImage::new().unwrap())),
        });
        app
    }

    #[test]
    fn unsaved_image_is_never_lost_without_asking() {
        let mut app = with_unsaved_image();
        let _ = app.update(Message::CloseRequested);
        assert_eq!(app.question, Some(Request::Close));
        let _ = app.update(Message::Back);
        assert!(app.question.is_none());

        let _ = app.update(Message::Scan);
        assert_eq!(app.question, Some(Request::Scan));
        assert!(app.running.is_none());
        assert!(app.has_unsaved());
    }

    #[test]
    fn failed_or_abandoned_save_keeps_the_image() {
        let mut app = with_unsaved_image();
        app.after_save = Some(Request::Close);
        app.choosing_file = true;
        let _ = app.update(Message::FileChosen(None));
        assert!(app.can_save());
        assert!(app.after_save.is_none());

        app.saving = true;
        let _ = app.update(Message::Saved(Err("disco cheio".to_owned())));
        assert!(app.can_save());
        assert!(matches!(app.notice, Some(Err(_))));

        let _ = app.update(Message::Saved(Ok("a.png".into())));
        assert!(!app.has_unsaved());
    }
}
