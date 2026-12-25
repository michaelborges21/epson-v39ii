//! Estado da janela e o que cada mensagem muda nele.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;

use iced::futures::channel::oneshot;
use iced::keyboard::{self, Key, key::Named};
use iced::widget::image::{self, Allocation};
use iced::{Event, Size, Subscription, Task, event, mouse, window};
use v39ii_core::{Area, Button, ScanSettings, find_scanners, simulation_enabled};

use crate::email;
use crate::export::{Destination, Export};
use crate::job::{Delivery, Finished, Job, Running, Scanned};
use crate::ocr;
use crate::output::{self, TempImage};
use crate::pages::{Page, Preview, Wanted};
use crate::print::{self, Problem};
use crate::scanner;
use crate::settings::{self, Format, Paper, Profile, Saved, Settings, Tone, Work};
use crate::stage::{Gesture, Viewpoint};
use crate::thumbnail::Pixels;

/// Tamanho da janela, na proporção do desenho.
pub const WINDOW: Size = Size::new(1420.0, 768.0);
/// Resolução da prévia. O scanner lê a 300 dpi, e o driver reduz.
const PREVIEW_DPI: u16 = 75;
/// Intervalo entre as buscas pelo scanner. A busca não conversa com ele.
const DETECT_EVERY: Duration = Duration::from_secs(2);
/// Intervalo entre os quadros enquanto algo anda.
const FRAME: Duration = Duration::from_millis(80);
/// A imagem parcial muda a cada tantos quadros.
const FRAMES_PER_IMAGE: usize = 2;
const MIN_SCALE: f32 = 0.9;
const MAX_SCALE: f32 = 2.0;
const SCALE_STEP: f32 = 0.1;

/// O que a área central mostra.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Glass,
    /// A página escolhida ou a que está chegando.
    Page,
}

/// O que a pessoa pediu e que apagaria páginas ainda não salvas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    Scan,
    Clear,
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Menu {
    Main,
    Profile,
    Save,
}

#[derive(Clone, Copy, Debug)]
pub enum WindowAction {
    Drag,
    Resize(window::Direction),
    Minimize,
    ToggleMaximize,
}

/// Uma mudança em um campo do painel.
#[derive(Clone, Copy, Debug)]
pub enum Change {
    Work(Work),
    MultiPage(bool),
    Tone(Tone),
    Dpi(u16),
    Paper(Paper),
    Format(Format),
    Quality(u8),
    Ocr(bool),
    Brightness(i32),
    Contrast(i32),
    Gamma(u16),
    Deskew(bool),
    Clean(bool),
}

#[derive(Clone, Debug)]
pub enum Message {
    Profile(Profile),
    SaveProfile,
    RestoreProfile,
    Change(Change),
    DpiTyped(String),
    DpiEntered,
    /// Só existe uma origem.
    Source,

    Gesture(Gesture),
    Look(Viewpoint),
    ToggleCrop,
    Turn(u8),
    Clear,

    ShowRunning,
    Grab(usize),
    HoverCard(usize),
    Drop,
    TurnPage(usize),
    Remove(usize),
    Undo,

    Preview,
    Scan,
    Save,
    SaveAs,
    ChooseFolder,
    Cancel,
    OpenFolder,

    /// Um botão da frente do scanner.
    Button(Button),
    /// Resposta da busca pela impressora, antes de copiar.
    PrinterFound(Result<String, Problem>),

    /// Respostas da pergunta em aberto.
    SaveFirst,
    Discard,
    CancelAndClose,
    Back,

    Menu(Option<Menu>),
    Scale(f32),
    CloseToast,

    Window(WindowAction),
    CloseRequested,
    Resized,
    Maximized(bool),
    Monitor(Option<Size>),
    Fit(Size),
    Key(keyboard::Event),

    /// Hora de olhar o andamento.
    Tick,
    /// A imagem parcial está pronta para aparecer.
    Uploaded(Result<Allocation, image::Error>),
    /// Uma imagem com os ajustes atuais está pronta.
    Rendered(Option<Ready>),
    Detect,
    Detected(bool),
    OcrFound(bool),
    /// `None` se a pessoa desistiu.
    FileChosen(Option<PathBuf>),
    FolderChosen(Option<PathBuf>),
    Exported(Result<Vec<PathBuf>, String>),
    Delivered(Result<Sent, String>),
}

/// O que aconteceu com a página de um botão do scanner.
#[derive(Clone, Debug)]
pub enum Sent {
    Saved(PathBuf),
    /// Salva, e como foi abrir a mensagem.
    Mailed(PathBuf, Result<(), String>),
    /// Na fila desta impressora.
    Printed(String),
}

#[derive(Clone, Debug)]
pub struct Ready {
    /// Vazio na prévia do vidro.
    page: Option<u64>,
    wanted: Wanted,
    bytes: usize,
    large: Option<Allocation>,
    mini: Option<Allocation>,
}

/// Páginas de um tipo de trabalho.
#[derive(Default)]
pub struct Shelf {
    pub pages: Vec<Page>,
    pub selected: Option<usize>,
    pub unsaved: bool,
}

pub struct Toast {
    pub text: String,
    pub hint: Option<String>,
    pub is_error: bool,
    pub action: Option<(&'static str, Message)>,
}

/// Gravação em andamento.
pub struct Saving {
    /// Página em curso, contada a partir de 1.
    pub page: Arc<AtomicUsize>,
    pub total: usize,
    work: Work,
}

pub struct App {
    pub saved: Saved,
    pub profile: Profile,
    pub settings: Settings,
    /// O que está escrito no campo de resolução.
    pub dpi_text: String,
    /// Recorte escolhido. Sem ele, vale o vidro inteiro.
    pub crop: Option<Area>,

    pub viewpoint: Viewpoint,
    pub view: View,
    /// Última prévia.
    pub glass: Option<Preview>,
    pub document: Shelf,
    pub single: Shelf,
    /// Última página excluída, para desfazer.
    removed: Option<(Work, usize, Page)>,
    /// Página que o mouse está arrastando.
    pub dragged: Option<usize>,
    next_id: u64,
    /// Uma imagem com os ajustes atuais está sendo feita.
    rendering: bool,

    pub running: Option<Running>,
    pub saving: Option<Saving>,
    /// Página de um botão, guardada até o PDF dela estar pronto.
    delivering: Option<Page>,
    pub choosing: bool,
    pub folder: PathBuf,

    /// Pedido à espera de resposta.
    pub question: Option<Request>,
    /// Pedido a cumprir assim que as páginas forem salvas.
    after_save: Option<Request>,
    /// Fecha quando o carro voltar.
    pub closing: bool,

    pub menu: Option<Menu>,
    pub toast: Option<Toast>,
    pub connected: bool,
    /// Vazio até a busca terminar.
    pub ocr_found: Option<bool>,
    /// Quadro das animações.
    pub frame: usize,
    pub scale: f32,
    pub maximized: bool,
}

impl App {
    pub fn new() -> (Self, Task<Message>) {
        let app = Self::with(Saved::load());
        let monitor = window::latest()
            .and_then(window::monitor_size)
            .map(Message::Monitor);
        let ocr =
            in_background(ocr::is_available).map(|found| Message::OcrFound(found == Some(true)));
        (
            app,
            Task::batch([monitor, ocr, Task::done(Message::Detect)]),
        )
    }

    fn with(saved: Saved) -> Self {
        let profile = Profile::A4;
        let settings = saved.profile(profile);
        Self {
            settings,
            dpi_text: dpi_label(settings.dpi),
            crop: settings.paper.area(),
            profile,
            viewpoint: Viewpoint::default(),
            view: View::Glass,
            glass: None,
            document: Shelf::default(),
            single: Shelf::default(),
            removed: None,
            dragged: None,
            next_id: 0,
            rendering: false,
            running: None,
            saving: None,
            delivering: None,
            choosing: false,
            folder: saved.folder.clone().unwrap_or_else(output::default_folder),
            question: None,
            after_save: None,
            closing: false,
            menu: None,
            toast: None,
            connected: simulation_enabled(),
            ocr_found: None,
            frame: 0,
            scale: saved.scale.unwrap_or(1.0).clamp(MIN_SCALE, MAX_SCALE),
            maximized: false,
            saved,
        }
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let mut all = vec![
            keyboard::listen().map(Message::Key),
            Subscription::run(scanner::buttons).map(Message::Button),
            window::close_requests().map(|_| Message::CloseRequested),
            window::resize_events().map(|_| Message::Resized),
        ];
        if !simulation_enabled() {
            all.push(iced::time::every(DETECT_EVERY).map(|_| Message::Detect));
        }
        if self.running.is_some() || self.saving.is_some() {
            all.push(iced::time::every(FRAME).map(|_| Message::Tick));
        }
        if self.dragged.is_some() {
            // Vale também se o botão subir fora dos cartões.
            all.push(event::listen_with(|event, _, _| {
                matches!(
                    event,
                    Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
                )
                .then_some(Message::Drop)
            }));
        }
        Subscription::batch(all)
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        let task = self.handle(message);
        Task::batch([task, self.render()])
    }

    #[allow(clippy::too_many_lines)]
    fn handle(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Profile(profile) => {
                self.profile = profile;
                self.use_settings(self.saved.profile(profile));
            }
            Message::SaveProfile => {
                self.saved.set_profile(self.profile, Some(self.settings));
                self.store(format!("Ajustes guardados em “{}”.", self.profile));
            }
            Message::RestoreProfile => {
                self.saved.set_profile(self.profile, None);
                self.use_settings(self.profile.original());
                self.store(format!("“{}” voltou ao original.", self.profile));
            }
            Message::Change(change) => self.change(change),
            Message::DpiTyped(text) => {
                if let Some(dpi) = settings::parse_dpi(&text) {
                    self.settings.dpi = dpi;
                }
                self.dpi_text = text;
            }
            Message::DpiEntered => self.dpi_text = dpi_label(self.settings.dpi),
            Message::Source => {}

            Message::Gesture(Gesture::Crop(crop)) => {
                self.crop = crop;
                self.settings.paper = crop.map_or(Paper::WholeGlass, Paper::of);
            }
            Message::Gesture(Gesture::Look(viewpoint)) | Message::Look(viewpoint) => {
                self.viewpoint = viewpoint;
            }
            Message::ToggleCrop => {
                if self.view == View::Glass && self.crop.is_some() {
                    self.change(Change::Paper(Paper::WholeGlass));
                } else if self.crop.is_none() {
                    self.change(Change::Paper(Paper::A4));
                }
                self.show(View::Glass);
            }
            Message::Turn(quarters) => {
                if let Some(index) = self.shelf().selected {
                    self.turn(index, quarters);
                    self.show(View::Page);
                }
            }
            Message::Clear => {
                if self.shelf().unsaved {
                    self.question = Some(Request::Clear);
                } else {
                    self.clear();
                }
            }

            Message::ShowRunning => {
                self.shelf_mut().selected = None;
                self.show(View::Page);
            }
            Message::Grab(index) => {
                self.select(index);
                self.dragged = Some(index);
            }
            Message::HoverCard(to) => self.drag_page_to(to),
            Message::Drop => self.dragged = None,
            Message::TurnPage(index) => self.turn(index, 3),
            Message::Remove(index) => self.remove(index),
            Message::Undo => self.undo(),

            Message::Preview if self.is_ready() => self.start(true, None),
            Message::Scan if self.is_ready() => {
                if self.settings.work == Work::Image && self.single.unsaved {
                    self.question = Some(Request::Scan);
                } else {
                    self.start(false, None);
                }
            }
            Message::Button(button) => return self.press(button),
            Message::PrinterFound(Ok(_)) if self.is_ready() => {
                self.start(false, Some(Delivery::Print));
            }
            Message::PrinterFound(Ok(_)) => {}
            Message::PrinterFound(Err(problem)) => self.fail(problem.to_string(), problem.hint()),
            Message::Save if self.can_save() => {
                return self.export(Destination::Folder(self.folder.clone()));
            }
            Message::SaveAs if self.can_save() => return self.choose_file(),
            Message::Preview | Message::Scan | Message::Save | Message::SaveAs => {}
            Message::ChooseFolder if !self.choosing => return self.choose_folder(),
            Message::ChooseFolder => {}
            Message::Cancel => {
                if let Some(running) = &self.running {
                    running.job.cancel();
                }
            }
            Message::OpenFolder => {
                self.menu = None;
                open_folder(&self.folder);
            }

            Message::SaveFirst => {
                self.after_save = self.question.take();
                // O pedido pode ser sobre as páginas do outro tipo de trabalho.
                if !self.shelf().unsaved {
                    self.switch_work();
                }
                if self.can_save() {
                    return self.export(Destination::Folder(self.folder.clone()));
                }
                self.after_save = None;
            }
            Message::Discard => {
                if let Some(request) = self.question.take() {
                    return self.fulfil(request);
                }
            }
            Message::CancelAndClose => {
                self.question = None;
                return self.cancel_and_close();
            }
            Message::Back => self.question = None,

            Message::Menu(menu) => self.menu = menu,
            Message::Scale(change) => {
                self.scale = (self.scale + change).clamp(MIN_SCALE, MAX_SCALE);
                self.saved.scale = Some(self.scale);
                if let Err(error) = self.saved.store() {
                    self.fail(format!("não foi possível guardar: {error}"), None);
                }
            }
            Message::CloseToast => self.toast = None,

            Message::Window(action) => return window_action(action),
            Message::CloseRequested => return self.close_requested(),
            Message::Resized => {
                return window::latest()
                    .and_then(window::is_maximized)
                    .map(Message::Maximized);
            }
            Message::Maximized(maximized) => self.maximized = maximized,
            Message::Monitor(size) => return self.fit_monitor(size),
            Message::Fit(size) => {
                return window::latest().and_then(move |id| window::resize(id, size));
            }
            Message::Key(event) => return self.shortcut(&event),

            Message::Tick => return self.tick(),
            Message::Uploaded(picture) => self.uploaded(picture.ok()),
            Message::Rendered(ready) => self.rendered(ready),
            Message::Detect if !simulation_enabled() => {
                return in_background(|| {
                    find_scanners().is_ok_and(|scanners| !scanners.is_empty())
                })
                .map(|found| Message::Detected(found.unwrap_or(false)));
            }
            Message::Detect => {}
            Message::Detected(connected) => self.connected = connected,
            Message::OcrFound(found) => self.ocr_found = Some(found),
            Message::FileChosen(path) => return self.file_chosen(path),
            Message::FolderChosen(path) => {
                self.choosing = false;
                if let Some(path) = path {
                    self.folder.clone_from(&path);
                    self.saved.folder = Some(path);
                    self.store("Pasta de destino alterada.".to_owned());
                }
            }
            Message::Exported(saved) => return self.exported(saved),
            Message::Delivered(sent) => return self.delivered(sent),
        }
        // O carro já voltou e a última parte da imagem já apareceu.
        if self
            .running
            .as_ref()
            .is_some_and(|running| running.finished.is_some() && !running.uploading)
        {
            return self.finish();
        }
        Task::none()
    }

    pub fn shelf(&self) -> &Shelf {
        match self.settings.work {
            Work::Document => &self.document,
            Work::Image => &self.single,
        }
    }

    fn shelf_mut(&mut self) -> &mut Shelf {
        self.shelf_of(self.settings.work)
    }

    fn shelf_of(&mut self, work: Work) -> &mut Shelf {
        match work {
            Work::Document => &mut self.document,
            Work::Image => &mut self.single,
        }
    }

    pub fn selected_page(&self) -> Option<&Page> {
        let shelf = self.shelf();
        shelf.pages.get(shelf.selected?)
    }

    fn has_unsaved(&self) -> bool {
        self.document.unsaved || self.single.unsaved
    }

    pub fn is_busy(&self) -> bool {
        self.running.is_some() || self.choosing || self.saving.is_some()
    }

    /// Pode começar uma digitalização.
    pub fn is_ready(&self) -> bool {
        self.connected && !self.is_busy() && self.question.is_none()
    }

    pub fn can_save(&self) -> bool {
        !self.is_busy() && !self.shelf().pages.is_empty()
    }

    /// Página que está chegando para este tipo de trabalho.
    pub fn arriving(&self) -> Option<&Running> {
        self.running
            .as_ref()
            .filter(|running| !running.is_preview && running.work == self.settings.work)
    }

    /// Área que será digitalizada.
    pub fn area(&self) -> Area {
        self.crop.unwrap_or(ScanSettings::default().area)
    }

    pub fn uses_ocr(&self) -> bool {
        self.settings.ocr && self.settings.format == Format::Pdf && self.ocr_found == Some(true)
    }

    fn use_settings(&mut self, new: Settings) {
        self.settings = new;
        self.dpi_text = dpi_label(new.dpi);
        if new.paper != Paper::Free {
            self.crop = new.paper.area();
        }
        self.menu = None;
        self.check_view();
    }

    fn change(&mut self, change: Change) {
        let settings = &mut self.settings;
        match change {
            Change::Work(work) => {
                // Cada tipo de trabalho começa no formato mais comum dele.
                match work {
                    Work::Document => settings.format = Format::Pdf,
                    Work::Image if settings.format == Format::Pdf => settings.format = Format::Png,
                    Work::Image => {}
                }
                settings.work = work;
                self.check_view();
            }
            Change::MultiPage(multi_page) => settings.multi_page = multi_page,
            Change::Tone(tone) => settings.tone = tone,
            Change::Dpi(dpi) => {
                settings.dpi = dpi;
                self.dpi_text = dpi_label(dpi);
            }
            Change::Paper(paper) => {
                settings.paper = paper;
                match paper {
                    // Parte do recorte atual, para ajustar com o mouse.
                    Paper::Free => self.crop = self.crop.or_else(|| Paper::A5.area()),
                    _ => self.crop = paper.area(),
                }
                self.show(View::Glass);
            }
            Change::Format(format) => settings.format = format,
            Change::Quality(quality) => settings.quality = quality,
            Change::Ocr(ocr) => settings.ocr = ocr,
            Change::Brightness(brightness) => settings.adjustments.brightness = brightness,
            Change::Contrast(contrast) => settings.adjustments.contrast = contrast,
            Change::Gamma(gamma) => settings.adjustments.gamma = gamma,
            Change::Deskew(deskew) => settings.adjustments.deskew = deskew,
            Change::Clean(clean) => settings.adjustments.clean = clean,
        }
    }

    fn switch_work(&mut self) {
        self.settings.work = match self.settings.work {
            Work::Document => Work::Image,
            Work::Image => Work::Document,
        };
        self.check_view();
    }

    /// Não deixa a área central mostrar uma página que não existe.
    fn check_view(&mut self) {
        if self.view == View::Page && self.selected_page().is_none() && self.arriving().is_none() {
            self.show(View::Glass);
        }
    }

    fn show(&mut self, view: View) {
        if self.view != view {
            self.view = view;
            self.viewpoint = Viewpoint::default();
        }
    }

    fn select(&mut self, index: usize) {
        self.show(View::Page);
        let shelf = self.shelf_mut();
        if shelf.selected == Some(index) || index >= shelf.pages.len() {
            return;
        }
        shelf.selected = Some(index);
        for (other, page) in shelf.pages.iter_mut().enumerate() {
            if other != index {
                page.image.drop_large();
            }
        }
        self.viewpoint = Viewpoint::default();
    }

    fn turn(&mut self, index: usize, quarters: u8) {
        let shelf = self.shelf_mut();
        if let Some(page) = shelf.pages.get_mut(index) {
            page.turn(quarters);
            shelf.unsaved = true;
        }
    }

    fn drag_page_to(&mut self, to: usize) {
        let Some(from) = self.dragged else {
            return;
        };
        let shelf = self.shelf_mut();
        if from != to && from < shelf.pages.len() && to < shelf.pages.len() {
            let page = shelf.pages.remove(from);
            shelf.pages.insert(to, page);
            shelf.selected = Some(to);
            shelf.unsaved = true;
            self.dragged = Some(to);
        }
    }

    fn remove(&mut self, index: usize) {
        let work = self.settings.work;
        let shelf = self.shelf_mut();
        if index >= shelf.pages.len() {
            return;
        }
        let page = shelf.pages.remove(index);
        let last = shelf.pages.len().checked_sub(1);
        shelf.selected = match shelf.selected {
            Some(selected) if selected > index => Some(selected - 1),
            Some(selected) => last.map(|last| selected.min(last)),
            None => None,
        };
        shelf.unsaved = !shelf.pages.is_empty();
        self.removed = Some((work, index, page));
        self.dragged = None;
        self.toast = Some(Toast {
            text: format!("Página {} excluída.", index + 1),
            hint: None,
            is_error: false,
            action: Some(("Desfazer", Message::Undo)),
        });
        self.check_view();
    }

    fn undo(&mut self) {
        self.toast = None;
        let Some((work, index, page)) = self.removed.take() else {
            return;
        };
        let shelf = self.shelf_of(work);
        // Uma imagem nova pode ter ocupado o lugar da excluída.
        if work == Work::Image {
            shelf.pages.clear();
        }
        let index = index.min(shelf.pages.len());
        shelf.pages.insert(index, page);
        shelf.selected = Some(index);
        shelf.unsaved = true;
    }

    fn clear(&mut self) {
        *self.shelf_mut() = Shelf::default();
        self.removed = None;
        self.glass = None;
        self.toast = None;
        self.show(View::Glass);
        self.viewpoint = Viewpoint::default();
    }

    /// O scanner já ignora toques durante uma digitalização. Aqui caem os que vêm
    /// com uma pergunta aberta ou enquanto a janela salva.
    fn press(&mut self, button: Button) -> Task<Message> {
        if !self.is_ready() {
            return Task::none();
        }
        let mut task = Task::none();
        match button {
            Button::Start => {
                let _ = self.handle(Message::Scan);
            }
            Button::Pdf => self.start(false, Some(Delivery::Pdf)),
            Button::Email => self.start(false, Some(Delivery::Email)),
            Button::Copy => {
                // Antes de digitalizar: sem impressora, a leitura seria à toa.
                let failed = || Err(Problem::Failed("a busca pela impressora parou".to_owned()));
                task = in_background(print::printer)
                    .map(move |found| Message::PrinterFound(found.unwrap_or_else(failed)));
            }
        }
        let show = window::latest()
            .and_then(|id| Task::batch([window::minimize(id, false), window::gain_focus(id)]));
        Task::batch([task, show])
    }

    fn start(&mut self, is_preview: bool, delivery: Option<Delivery>) {
        let scan = if is_preview {
            ScanSettings {
                dpi: PREVIEW_DPI,
                ..ScanSettings::default()
            }
        } else {
            ScanSettings {
                mode: self.settings.tone.scan_mode(),
                dpi: settings::scanner_dpi(self.settings.dpi),
                area: self.area(),
            }
        };
        self.dpi_text = dpi_label(self.settings.dpi);
        self.toast = None;
        self.menu = None;
        if !is_preview {
            self.shelf_mut().selected = None;
        }
        self.view = if is_preview { View::Glass } else { View::Page };
        self.viewpoint = Viewpoint::default();
        self.running = Some(Running {
            job: Job::start(scan, !is_preview),
            is_preview,
            delivery,
            work: self.settings.work,
            tone: self.settings.tone,
            dpi: self.settings.dpi,
            picture: None,
            uploading: false,
            finished: None,
        });
    }

    fn fulfil(&mut self, request: Request) -> Task<Message> {
        match request {
            Request::Scan if self.is_ready() => self.start(false, None),
            Request::Scan => {}
            Request::Clear => self.clear(),
            Request::Close => return self.cancel_and_close(),
        }
        Task::none()
    }

    fn tick(&mut self) -> Task<Message> {
        self.frame = self.frame.wrapping_add(1);
        let Some(running) = &mut self.running else {
            return Task::none();
        };
        if running.uploading || !self.frame.is_multiple_of(FRAMES_PER_IMAGE) {
            return Task::none();
        }
        // O resultado antes da imagem: assim, a última parte não se perde.
        running.finished = running.job.poll();
        if let Some(pixels) = running.job.new_image() {
            running.uploading = true;
            // Só troca a imagem quando a nova está pronta. Sem isso, a tela
            // piscaria a cada quadro.
            return image::allocate(handle(pixels)).map(Message::Uploaded);
        }
        if running.finished.is_some() {
            return self.finish();
        }
        Task::none()
    }

    fn uploaded(&mut self, picture: Option<Allocation>) {
        if let Some(running) = &mut self.running {
            running.uploading = false;
            if picture.is_some() {
                running.picture = picture;
            }
        }
    }

    fn finish(&mut self) -> Task<Message> {
        let Some(mut running) = self.running.take() else {
            return Task::none();
        };
        match running.finished.take() {
            Some(Ok(Finished::Complete(scanned))) if running.is_preview => {
                self.glass = Some(Preview::new(
                    scanned.thumbnail,
                    scanned.analysis,
                    running.picture,
                ));
            }
            // Fechando, a página foi cancelada tarde demais e não interessa mais.
            Some(Ok(Finished::Complete(_))) if running.delivery.is_some() && self.closing => {}
            Some(Ok(Finished::Complete(scanned))) => match running.delivery {
                Some(delivery) => return self.deliver(delivery, running, scanned),
                None => self.add_page(running, scanned),
            },
            Some(Ok(Finished::Cancelled)) => {
                self.select_last(running.work);
                self.tell("Cancelado. O scanner está livre.".to_owned());
            }
            Some(Err(failure)) => {
                self.select_last(running.work);
                self.fail(failure.message, failure.hint);
            }
            None => {}
        }
        if self.closing {
            return iced::exit();
        }
        // A pergunta era sobre uma digitalização que acabou sem deixar página.
        if self.question == Some(Request::Close) && !self.has_unsaved() {
            return iced::exit();
        }
        Task::none()
    }

    /// Entrega em PDF só a página que acabou de chegar.
    fn deliver(&mut self, delivery: Delivery, running: Running, scanned: Scanned) -> Task<Message> {
        let work = running.work;
        self.next_id += 1;
        let page = Page::new(self.next_id, running, scanned);
        self.select_last(work);
        let Some(page) = page else {
            return Task::none();
        };
        // Quem pediu para fechar durante a leitura ainda quer o arquivo.
        if self.question == Some(Request::Close) {
            self.question = None;
            self.after_save = Some(Request::Close);
        }
        let export = Export {
            sheets: vec![page.sheet(self.settings.adjustments)],
            format: Format::Pdf,
            quality: self.settings.quality,
            single_pdf: true,
            ocr: delivery != Delivery::Print && self.settings.ocr && self.ocr_found == Some(true),
            destination: Destination::Folder(self.folder.clone()),
        };
        self.delivering = Some(page);
        let current = Arc::new(AtomicUsize::new(1));
        self.saving = Some(Saving {
            page: Arc::clone(&current),
            total: 1,
            work,
        });
        in_background(move || send(delivery, export, &current))
            .map(|sent| Message::Delivered(sent.unwrap_or(Err("a gravação parou".to_owned()))))
    }

    fn delivered(&mut self, sent: Result<Sent, String>) -> Task<Message> {
        self.saving = None;
        let page = self.delivering.take();
        let next = self.after_save.take();
        let sent = match sent {
            Ok(sent) => sent,
            Err(message) => {
                // A folha pode já ter saído do vidro: a página vai para a fila.
                if let Some(page) = page {
                    self.settings.work = Work::Document;
                    self.document.pages.push(page);
                    self.document.unsaved = true;
                    self.select(self.document.pages.len() - 1);
                }
                self.fail(
                    message,
                    Some("a página ficou na fila; dá para salvar por lá"),
                );
                return Task::none();
            }
        };
        let short = output::short_path;
        let (text, hint) = match &sent {
            Sent::Printed(printer) => (format!("Enviado para a impressora {printer}"), None),
            Sent::Saved(file) => (format!("Salvo em {}", short(file)), None),
            Sent::Mailed(file, Ok(())) => (
                format!("Mensagem aberta com {}", short(file)),
                Some("Se o anexo não aparecer, arraste o arquivo da pasta.".to_owned()),
            ),
            Sent::Mailed(file, Err(error)) => (
                format!(
                    "Salvo em {}, mas o programa de e-mail não abriu: {error}",
                    short(file)
                ),
                Some("Anexe o arquivo da pasta à sua mensagem.".to_owned()),
            ),
        };
        self.toast = Some(Toast {
            text,
            hint,
            is_error: matches!(sent, Sent::Mailed(_, Err(_))),
            action: (!matches!(sent, Sent::Printed(_)))
                .then_some(("Abrir pasta", Message::OpenFolder)),
        });
        match next {
            Some(Request::Close) => self.close_requested(),
            Some(request) => self.fulfil(request),
            None => Task::none(),
        }
    }

    fn add_page(&mut self, running: Running, scanned: Scanned) {
        let work = running.work;
        self.next_id += 1;
        let Some(page) = Page::new(self.next_id, running, scanned) else {
            return;
        };
        let shelf = self.shelf_of(work);
        if work == Work::Image {
            shelf.pages.clear();
        }
        // Quem escolheu outra página enquanto esperava continua nela.
        let follows = shelf.selected.is_none();
        shelf.pages.push(page);
        shelf.unsaved = true;
        if follows {
            shelf.selected = Some(shelf.pages.len() - 1);
        }
    }

    fn select_last(&mut self, work: Work) {
        let shelf = self.shelf_of(work);
        if shelf.selected.is_none() {
            shelf.selected = shelf.pages.len().checked_sub(1);
        }
        self.check_view();
    }

    /// Refaz, uma de cada vez, as imagens que não têm os ajustes atuais.
    fn render(&mut self) -> Task<Message> {
        if self.rendering {
            return Task::none();
        }
        let shelf = self.shelf();
        let glass = self
            .glass
            .as_ref()
            .filter(|_| self.view == View::Glass)
            .and_then(|glass| glass.glass_work(&self.settings))
            .map(|work| (None, work));
        let page = |index: usize| {
            let page = shelf.pages.get(index)?;
            let work = page.work(&self.settings, shelf.selected == Some(index))?;
            Some((Some(page.id), work))
        };
        let next = glass
            .or_else(|| page(shelf.selected?))
            .or_else(|| (0..shelf.pages.len()).find_map(page));
        let Some((id, work)) = next else {
            return Task::none();
        };
        self.rendering = true;
        let wanted = work.wanted;
        in_background(move || work.run()).then(move |rendered| {
            let Some(rendered) = rendered else {
                return Task::done(Message::Rendered(None));
            };
            let mini = handle(rendered.mini);
            let bytes = rendered.bytes;
            image::allocate(handle(rendered.large)).then(move |large| {
                image::allocate(mini.clone()).map(move |mini| {
                    Message::Rendered(Some(Ready {
                        page: id,
                        wanted,
                        bytes,
                        large: large.clone().ok(),
                        mini: mini.ok(),
                    }))
                })
            })
        })
    }

    fn rendered(&mut self, ready: Option<Ready>) {
        self.rendering = false;
        let Some(ready) = ready else {
            return;
        };
        let Some(id) = ready.page else {
            if let Some(glass) = &mut self.glass {
                glass.show(ready.wanted, ready.large, ready.mini);
            }
            return;
        };
        for shelf in [&mut self.document, &mut self.single] {
            let selected = shelf.selected;
            for (index, page) in shelf.pages.iter_mut().enumerate() {
                if page.id == id {
                    page.bytes = ready.bytes;
                    page.image
                        .show(ready.wanted, ready.large.clone(), ready.mini.clone());
                    if selected != Some(index) {
                        page.image.drop_large();
                    }
                }
            }
        }
    }

    fn choose_file(&mut self) -> Task<Message> {
        self.menu = None;
        self.choosing = true;
        let folder = self.folder.clone();
        let format = self.settings.format;
        in_background(move || {
            let suggested = output::free_path(&folder, format.extension());
            rfd::FileDialog::new()
                .set_title("Salvar como")
                .add_filter(format.name(), &[format.extension()])
                .set_file_name(suggested.file_name().unwrap_or_default().to_string_lossy())
                .set_directory(existing(&folder))
                .save_file()
        })
        .map(|chosen| Message::FileChosen(chosen.flatten()))
    }

    fn file_chosen(&mut self, chosen: Option<PathBuf>) -> Task<Message> {
        self.choosing = false;
        let Some(chosen) = chosen else {
            return Task::none();
        };
        match output::with_extension(chosen, self.settings.format.extension()) {
            Ok(path) => self.export(Destination::File(path)),
            Err(message) => {
                self.fail(message, None);
                Task::none()
            }
        }
    }

    fn choose_folder(&mut self) -> Task<Message> {
        self.menu = None;
        self.choosing = true;
        let folder = self.folder.clone();
        in_background(move || {
            rfd::FileDialog::new()
                .set_title("Pasta de destino")
                .set_directory(existing(&folder))
                .pick_folder()
        })
        .map(|chosen| Message::FolderChosen(chosen.flatten()))
    }

    fn export(&mut self, destination: Destination) -> Task<Message> {
        self.menu = None;
        self.toast = None;
        let settings = &self.settings;
        let work = Export {
            sheets: self
                .shelf()
                .pages
                .iter()
                .map(|page| page.sheet(settings.adjustments))
                .collect(),
            format: settings.format,
            quality: settings.quality,
            single_pdf: settings.multi_page,
            ocr: self.uses_ocr(),
            destination,
        };
        let page = Arc::new(AtomicUsize::new(1));
        self.saving = Some(Saving {
            page: Arc::clone(&page),
            total: work.sheets.len(),
            work: settings.work,
        });
        in_background(move || work.run(&page).map_err(|error| error.to_string()))
            .map(|saved| Message::Exported(saved.unwrap_or(Err("a gravação parou".to_owned()))))
    }

    fn exported(&mut self, saved: Result<Vec<PathBuf>, String>) -> Task<Message> {
        let Some(saving) = self.saving.take() else {
            return Task::none();
        };
        let next = self.after_save.take();
        let paths = match saved {
            Ok(paths) => paths,
            Err(message) => {
                self.fail(
                    format!("não foi possível salvar: {message}"),
                    Some("as páginas continuam aqui; tente de novo"),
                );
                return Task::none();
            }
        };
        self.shelf_of(saving.work).unsaved = false;
        let text = match paths.as_slice() {
            [one] => format!("Salvo em {}", output::short_path(one)),
            [first, ..] => format!(
                "{} arquivos salvos, a partir de {}",
                paths.len(),
                output::short_path(first)
            ),
            [] => return Task::none(),
        };
        let missed_ocr = self.settings.ocr
            && self.settings.format == Format::Pdf
            && self.ocr_found == Some(false);
        self.toast = Some(Toast {
            text,
            hint: missed_ocr
                .then(|| format!("Saiu sem o texto pesquisável. Para ter: {}", ocr::INSTALL)),
            is_error: false,
            action: (paths[0].parent() == Some(self.folder.as_path()))
                .then_some(("Abrir pasta", Message::OpenFolder)),
        });
        match next {
            // As páginas do outro tipo de trabalho também contam.
            Some(Request::Close) if self.has_unsaved() => {
                self.question = Some(Request::Close);
                Task::none()
            }
            Some(request) => self.fulfil(request),
            None => Task::none(),
        }
    }

    fn tell(&mut self, text: String) {
        self.toast = Some(Toast {
            text,
            hint: None,
            is_error: false,
            action: None,
        });
    }

    fn fail(&mut self, message: String, hint: Option<&str>) {
        self.toast = Some(Toast {
            text: format!("Erro: {message}"),
            hint: hint.map(|hint| format!("Dica: {hint}.")),
            is_error: true,
            action: None,
        });
    }

    /// Guarda os perfis e a pasta, e conta o que mudou.
    fn store(&mut self, done: String) {
        self.menu = None;
        match self.saved.store() {
            Ok(()) => self.tell(done),
            Err(error) => self.fail(format!("não foi possível guardar: {error}"), None),
        }
    }

    /// Na primeira vez, usa a proporção entre a janela e a tela do desenho.
    ///
    /// O Iced mede a tela em pontos já aumentados pela interface.
    fn fit_monitor(&mut self, monitor: Option<Size>) -> Task<Message> {
        let monitor = monitor.map_or(Size::new(1920.0, 1080.0), |size| size * self.scale);
        if self.saved.scale.is_none() {
            let fit =
                (monitor.width * 0.9 / WINDOW.width).min((monitor.height - 100.0) / WINDOW.height);
            self.scale = fit.clamp(MIN_SCALE, 1.5);
        }
        let limit = Size::new(monitor.width * 0.98, monitor.height * 0.92) * (1.0 / self.scale);
        let size = Size::new(
            WINDOW.width.min(limit.width),
            WINDOW.height.min(limit.height),
        );
        // Em outra mensagem, porque o tamanho novo da interface só vale depois
        // desta.
        Task::done(Message::Fit(size))
    }

    /// Sair com o carro no meio do vidro deixaria o scanner travado.
    fn close_requested(&mut self) -> Task<Message> {
        if self.closing {
            return Task::none();
        }
        if self.saving.is_some() {
            // Fecha sozinha quando terminar de salvar.
            self.after_save = Some(Request::Close);
            return Task::none();
        }
        if self.has_unsaved() {
            self.question = Some(Request::Close);
            return Task::none();
        }
        match &self.running {
            Some(running) if running.is_preview || running.job.is_cancelled() => {
                self.cancel_and_close()
            }
            Some(_) => {
                self.question = Some(Request::Close);
                Task::none()
            }
            None => iced::exit(),
        }
    }

    fn cancel_and_close(&mut self) -> Task<Message> {
        let Some(running) = &self.running else {
            return iced::exit();
        };
        running.job.cancel();
        self.closing = true;
        Task::none()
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
        if *key == Key::Named(Named::Escape) {
            self.question = None;
            self.menu = None;
            return Task::none();
        }
        // Sem scanner, estas teclas fazem o papel dos botões, da esquerda para a
        // direita.
        if simulation_enabled() {
            let button = match key {
                Key::Named(Named::F1) => Some(Button::Pdf),
                Key::Named(Named::F2) => Some(Button::Email),
                Key::Named(Named::F3) => Some(Button::Copy),
                Key::Named(Named::F4) => Some(Button::Start),
                _ => None,
            };
            if let Some(button) = button {
                return self.press(button);
            }
        }
        if self.question.is_some() || !modifiers.command() {
            return Task::none();
        }
        let message = match key.as_ref() {
            Key::Character("p" | "P") => Message::Preview,
            Key::Character("S") => Message::SaveAs,
            Key::Character("s") if modifiers.shift() => Message::SaveAs,
            Key::Character("s") => Message::Save,
            Key::Named(Named::Enter) => Message::Scan,
            Key::Character("+" | "=") => Message::Scale(SCALE_STEP),
            Key::Character("-") => Message::Scale(-SCALE_STEP),
            _ => return Task::none(),
        };
        self.handle(message)
    }
}

/// Grava a página e a leva ao destino do botão. O erro já vem pronto para mostrar.
fn send(delivery: Delivery, mut export: Export, page: &AtomicUsize) -> Result<Sent, String> {
    let unsaved = |error: std::io::Error| format!("não foi possível salvar: {error}");
    // A cópia não deixa arquivo na pasta.
    let copy = (delivery == Delivery::Print)
        .then(|| TempImage::with_extension("pdf"))
        .transpose()
        .map_err(unsaved)?;
    if let Some(copy) = &copy {
        export.destination = Destination::File(copy.path().to_owned());
    }
    let file = export
        .run(page)
        .map_err(unsaved)?
        .pop()
        .ok_or("nenhum arquivo foi gravado")?;
    match delivery {
        Delivery::Pdf => Ok(Sent::Saved(file)),
        Delivery::Email => {
            let opened = email::compose(&file).map_err(|error| error.to_string());
            Ok(Sent::Mailed(file, opened))
        }
        Delivery::Print => print::send(&file)
            .map(Sent::Printed)
            .map_err(|problem| problem.to_string()),
    }
}

impl Saving {
    pub fn label(&self) -> String {
        format!(
            "Salvando página {} de {}…",
            self.page.load(Ordering::Relaxed),
            self.total
        )
    }
}

fn dpi_label(dpi: u16) -> String {
    format!("{dpi} DPI")
}

fn handle(pixels: Pixels) -> image::Handle {
    let to_u32 = |side| u32::try_from(side).unwrap_or(u32::MAX);
    image::Handle::from_rgba(to_u32(pixels.width), to_u32(pixels.height), pixels.rgba)
}

/// A pasta, ou a primeira acima dela que já existe.
fn existing(folder: &Path) -> &Path {
    folder
        .ancestors()
        .find(|path| path.is_dir())
        .unwrap_or(folder)
}

fn open_folder(folder: &Path) {
    let folder = existing(folder).to_owned();
    thread::spawn(move || {
        let _ = Command::new("xdg-open").arg(folder).status();
    });
}

fn window_action(action: WindowAction) -> Task<Message> {
    window::latest().and_then(move |id| match action {
        WindowAction::Drag => window::drag(id),
        WindowAction::Resize(direction) => window::drag_resize(id, direction),
        WindowAction::Minimize => window::minimize(id, true),
        WindowAction::ToggleMaximize => window::toggle_maximize(id),
    })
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
    use crate::raster::{Analysis, Raster};

    fn app(pages: usize) -> App {
        let mut app = App::with(Saved::default());
        app.connected = true;
        for _ in 0..pages {
            add_page(&mut app, Work::Document);
        }
        app
    }

    fn add_page(app: &mut App, work: Work) {
        let mut scan = ScanSettings::default();
        scan.area.bottom = 5.0;
        let running = Running {
            job: Job::idle(scan),
            is_preview: false,
            delivery: None,
            work,
            tone: Tone::Color,
            dpi: 300,
            picture: None,
            uploading: false,
            finished: None,
        };
        let scanned = Scanned {
            file: Some(TempImage::new().unwrap()),
            thumbnail: Raster {
                width: 1,
                height: 1,
                channels: 3,
                data: vec![255; 3],
            },
            analysis: Analysis::default(),
        };
        app.add_page(running, scanned);
    }

    fn ids(app: &App) -> Vec<u64> {
        app.document.pages.iter().map(|page| page.id).collect()
    }

    #[test]
    fn unsaved_pages_are_never_lost_without_asking() {
        let mut app = app(1);
        for (message, request) in [
            (Message::CloseRequested, Request::Close),
            (Message::Clear, Request::Clear),
        ] {
            let _ = app.update(message);
            assert_eq!(app.question, Some(request));
            let _ = app.update(Message::Back);
            assert_eq!(app.document.pages.len(), 1);
        }

        // Uma imagem única nova apagaria a anterior.
        add_page(&mut app, Work::Image);
        let _ = app.update(Message::Change(Change::Work(Work::Image)));
        let _ = app.update(Message::Scan);
        assert_eq!(app.question, Some(Request::Scan));
        assert!(app.running.is_none());
    }

    #[test]
    fn failed_save_keeps_the_pages_and_the_warning() {
        let mut app = app(2);
        app.after_save = Some(Request::Close);
        app.saving = Some(Saving {
            page: Arc::default(),
            total: 2,
            work: Work::Document,
        });
        let _ = app.update(Message::Exported(Err("disco cheio".to_owned())));
        assert!(app.document.unsaved && app.after_save.is_none());
        assert!(app.toast.as_ref().is_some_and(|toast| toast.is_error));
    }

    #[test]
    fn pages_can_be_reordered_removed_and_restored() {
        let mut app = app(3);
        assert_eq!(ids(&app), [1, 2, 3]);
        let _ = app.update(Message::Grab(0));
        let _ = app.update(Message::HoverCard(1));
        let _ = app.update(Message::HoverCard(2));
        let _ = app.update(Message::Drop);
        let _ = app.update(Message::HoverCard(0));
        assert_eq!(ids(&app), [2, 3, 1]);
        assert_eq!(app.document.selected, Some(2));

        let _ = app.update(Message::Remove(1));
        assert_eq!(ids(&app), [2, 1]);
        assert_eq!(app.document.selected, Some(1));
        let _ = app.update(Message::Undo);
        assert_eq!(ids(&app), [2, 3, 1]);
    }

    #[test]
    fn typing_a_resolution_keeps_the_last_valid_one() {
        let mut app = app(0);
        let _ = app.update(Message::DpiTyped("45".to_owned()));
        assert_eq!(app.settings.dpi, 300);
        let _ = app.update(Message::DpiTyped("450".to_owned()));
        let _ = app.update(Message::DpiEntered);
        assert_eq!((app.settings.dpi, app.dpi_text.as_str()), (450, "450 DPI"));
    }

    #[test]
    fn crop_and_paper_size_follow_each_other() {
        let mut app = app(0);
        assert_eq!(app.crop, Paper::A4.area());
        let _ = app.update(Message::Gesture(Gesture::Crop(Paper::Card.area())));
        assert_eq!(app.settings.paper, Paper::Card);
        let _ = app.update(Message::ToggleCrop);
        assert_eq!((app.crop, app.settings.paper), (None, Paper::WholeGlass));
    }

    fn deliver(app: &mut App, delivery: Delivery) {
        let mut scan = ScanSettings::default();
        scan.area.bottom = 5.0;
        let running = Running {
            job: Job::idle(scan),
            is_preview: false,
            delivery: Some(delivery),
            work: app.settings.work,
            tone: Tone::Color,
            dpi: 300,
            picture: None,
            uploading: false,
            finished: Some(Ok(Finished::Complete(Scanned {
                file: Some(TempImage::new().unwrap()),
                thumbnail: Raster {
                    width: 1,
                    height: 1,
                    channels: 3,
                    data: vec![255; 3],
                },
                analysis: Analysis::default(),
            }))),
        };
        app.running = Some(running);
        // Não grava na pasta de verdade.
        app.folder = std::env::temp_dir().join(format!("v39ii-gui-botao-{}", std::process::id()));
        drop(app.finish());
    }

    #[test]
    fn button_page_stays_out_of_the_queue_unless_saving_fails() {
        let mut app = app(1);
        app.document.unsaved = false;
        deliver(&mut app, Delivery::Pdf);
        assert!(app.saving.is_some() && !app.is_ready());
        let _ = app.update(Message::Delivered(Ok(Sent::Saved(PathBuf::from(
            "/tmp/a.pdf",
        )))));
        assert_eq!(ids(&app), [1]);
        assert!(!app.document.unsaved && app.is_ready());

        deliver(&mut app, Delivery::Email);
        let _ = app.update(Message::Delivered(Err("disco cheio".to_owned())));
        assert_eq!(ids(&app), [1, 3]);
        assert!(app.document.unsaved);
    }

    #[test]
    fn copy_needs_a_printer_and_a_question_blocks_the_buttons() {
        let mut app = app(1);
        let _ = app.update(Message::PrinterFound(Err(Problem::NoPrinter)));
        assert!(app.running.is_none());
        assert!(app.toast.as_ref().is_some_and(|toast| toast.is_error));
        let _ = app.update(Message::CloseRequested);
        let _ = app.update(Message::Button(Button::Pdf));
        let _ = app.update(Message::PrinterFound(Ok("HP".to_owned())));
        assert!(app.running.is_none());
    }
}
