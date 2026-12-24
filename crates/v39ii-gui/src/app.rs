use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread;
use std::time::Duration;

use eframe::egui::{
    self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, TextureHandle,
    TextureOptions, Ui, ViewportCommand, pos2, vec2,
};
use v39ii_core::{
    Area, ColorMode, MAX_HEIGHT_MM, MAX_WIDTH_MM, RESOLUTIONS, ScanSettings, find_scanners,
    simulation_enabled,
};

use crate::job::{Failure, Finished, Job};
use crate::output::{self, TempImage};

/// Resolução da prévia. O scanner lê a 300 dpi, e o driver reduz.
const PREVIEW_DPI: u16 = 75;
/// Intervalo entre as buscas pelo scanner. A busca não conversa com ele.
const DETECT_EVERY: Duration = Duration::from_secs(2);
/// Intervalo entre os quadros durante a digitalização.
const FRAME: Duration = Duration::from_millis(150);
/// Seleção menor que isto, em milímetros, vale como um clique.
const MIN_SELECTION_MM: f64 = 5.0;

const SELECTION: Color32 = Color32::from_rgb(0x1a, 0x73, 0xe8);
const ERROR: Color32 = Color32::from_rgb(0xd9, 0x3a, 0x2b);

/// O que a janela mostra.
#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Glass,
    Result,
}

/// O que a pessoa pediu e que apagaria uma imagem ainda não salva.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Request {
    Scan,
    Close,
}

struct ScannedImage {
    texture: TextureHandle,
    /// Vazio depois de salvar.
    unsaved: Option<TempImage>,
}

type SaveResult = Result<PathBuf, (TempImage, String)>;

pub struct App {
    mode: ColorMode,
    dpi: u16,
    /// Área escolhida na prévia. Sem ela, vale o vidro inteiro.
    selection: Option<Area>,
    view: View,
    glass: Option<TextureHandle>,
    result: Option<ScannedImage>,

    job: Option<Job>,
    job_is_preview: bool,
    /// Imagem parcial do trabalho em andamento.
    job_texture: Option<TextureHandle>,

    folder: PathBuf,
    dialog: Option<Receiver<Option<PathBuf>>>,
    saving: Option<Receiver<SaveResult>>,

    /// Pedido à espera de confirmação.
    confirm: Option<Request>,
    /// Pedido a cumprir assim que a imagem for salva.
    after_save: Option<Request>,
    /// Fecha quando o carro voltar.
    closing: bool,
    may_close: bool,

    message: Option<Result<String, Failure>>,
    connected: Arc<AtomicBool>,
}

impl App {
    pub fn new(context: &egui::Context) -> Self {
        output::remove_leftovers();
        let connected = Arc::new(AtomicBool::new(simulation_enabled()));
        if !simulation_enabled() {
            watch_scanner(Arc::clone(&connected), context.clone());
        }
        Self {
            mode: ColorMode::Color,
            dpi: 300,
            selection: None,
            view: View::Glass,
            glass: None,
            result: None,
            job: None,
            job_is_preview: false,
            job_texture: None,
            folder: output::default_folder(),
            dialog: None,
            saving: None,
            confirm: None,
            after_save: None,
            closing: false,
            may_close: false,
            message: None,
            connected,
        }
    }

    fn has_unsaved(&self) -> bool {
        self.saving.is_some()
            || self
                .result
                .as_ref()
                .is_some_and(|result| result.unsaved.is_some())
    }

    fn is_busy(&self) -> bool {
        self.job.is_some() || self.dialog.is_some() || self.saving.is_some()
    }

    fn settings(&self) -> ScanSettings {
        ScanSettings {
            mode: self.mode,
            dpi: self.dpi,
            area: self.selection.unwrap_or(ScanSettings::default().area),
        }
    }

    fn start(&mut self, preview: bool, context: &egui::Context) {
        let settings = if preview {
            ScanSettings {
                dpi: PREVIEW_DPI,
                ..ScanSettings::default()
            }
        } else {
            self.result = None;
            self.settings()
        };
        self.message = None;
        self.job_texture = None;
        self.job_is_preview = preview;
        self.view = if preview { View::Glass } else { View::Result };
        self.job = Some(Job::start(settings, !preview, context.clone()));
    }

    fn fulfil(&mut self, request: Request, context: &egui::Context) {
        match request {
            Request::Scan => self.start(false, context),
            Request::Close => {
                self.may_close = true;
                context.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }

    fn poll_job(&mut self, context: &egui::Context) {
        let Some(job) = &mut self.job else { return };
        // O resultado antes da imagem: assim, a última leva não se perde.
        let finished = job.poll();
        if let Some(image) = job.new_image() {
            match &mut self.job_texture {
                Some(texture) => texture.set(image, TextureOptions::LINEAR),
                None => {
                    self.job_texture =
                        Some(context.load_texture("digitalização", image, TextureOptions::LINEAR));
                }
            }
        }
        let Some(finished) = finished else {
            context.request_repaint_after(FRAME);
            return;
        };
        self.job = None;
        let texture = self.job_texture.take();
        match finished {
            Ok(Finished::Complete(file)) => {
                if self.job_is_preview {
                    self.glass = texture;
                } else {
                    self.result = texture.map(|texture| ScannedImage {
                        texture,
                        unsaved: file,
                    });
                    self.message = Some(Ok("Pronto. Falta salvar.".to_owned()));
                }
            }
            Ok(Finished::Cancelled) => {
                self.view = View::Glass;
                self.message = Some(Ok("Cancelado. O scanner está livre.".to_owned()));
            }
            Err(failure) => {
                self.view = View::Glass;
                self.message = Some(Err(failure));
            }
        }
        if self.closing {
            self.closing = false;
            self.fulfil(Request::Close, context);
        }
    }

    fn open_dialog(&mut self, context: &egui::Context) {
        let (sender, receiver) = channel();
        let folder = self.folder.clone();
        let context = context.clone();
        thread::spawn(move || {
            let chosen = rfd::FileDialog::new()
                .set_title("Salvar a digitalização")
                .add_filter("Imagem PNG", &["png"])
                .set_file_name(output::suggested_name(&folder))
                .set_directory(&folder)
                .save_file();
            let _ = sender.send(chosen);
            context.request_repaint();
        });
        self.message = None;
        self.dialog = Some(receiver);
    }

    fn poll_dialog(&mut self, context: &egui::Context) {
        let Some(dialog) = &self.dialog else { return };
        let chosen = match dialog.try_recv() {
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => None,
            Ok(chosen) => chosen,
        };
        self.dialog = None;
        match chosen.map(output::with_extension) {
            None => self.after_save = None,
            Some(Err(message)) => {
                self.after_save = None;
                self.message = Some(Err(Failure {
                    message,
                    hint: None,
                }));
            }
            Some(Ok(path)) => self.save(path, context),
        }
    }

    /// Salva em outra thread: copiar 600 MB para um pendrive demora.
    fn save(&mut self, destination: PathBuf, context: &egui::Context) {
        let Some(image) = self
            .result
            .as_mut()
            .and_then(|result| result.unsaved.take())
        else {
            return;
        };
        if let Some(folder) = destination.parent() {
            self.folder = folder.to_owned();
        }
        let (sender, receiver) = channel();
        let context = context.clone();
        thread::spawn(move || {
            let saved = match image.save(&destination) {
                Ok(()) => Ok(destination),
                Err(error) => Err((image, error.to_string())),
            };
            let _ = sender.send(saved);
            context.request_repaint();
        });
        self.saving = Some(receiver);
    }

    fn poll_saving(&mut self, context: &egui::Context) {
        let Some(saving) = &self.saving else { return };
        let saved = match saving.try_recv() {
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                self.saving = None;
                self.after_save = None;
                return;
            }
            Ok(saved) => saved,
        };
        self.saving = None;
        let next = self.after_save.take();
        match saved {
            Ok(path) => {
                self.message = Some(Ok(format!("Salvo em {}", path.display())));
                if let Some(request) = next {
                    self.fulfil(request, context);
                }
            }
            Err((image, message)) => {
                if let Some(result) = &mut self.result {
                    result.unsaved = Some(image);
                }
                self.message = Some(Err(Failure {
                    message: format!("não foi possível salvar: {message}"),
                    hint: Some("a imagem continua aqui; tente outra pasta"),
                }));
            }
        }
    }

    /// Sair com o carro no meio do vidro deixaria o scanner travado.
    fn handle_close(&mut self, context: &egui::Context) {
        if self.may_close || !context.input(|input| input.viewport().close_requested()) {
            return;
        }
        if self.job.is_some() && self.job_is_preview {
            context.send_viewport_cmd(ViewportCommand::CancelClose);
            self.cancel_and_close();
        } else if self.job.is_some() || self.has_unsaved() {
            context.send_viewport_cmd(ViewportCommand::CancelClose);
            if !self.closing {
                self.confirm = Some(Request::Close);
            }
        }
    }

    fn cancel_and_close(&mut self) {
        if let Some(job) = &self.job {
            job.cancel();
            self.closing = true;
        }
    }

    fn confirmation(&mut self, context: &egui::Context) {
        let Some(request) = self.confirm else { return };
        if self.saving.is_some() {
            // Já está salvando: basta cumprir o pedido depois.
            self.after_save = self.confirm.take();
            return;
        }
        let scanning = self.job.is_some();
        if !scanning && !self.has_unsaved() {
            self.confirm = None;
            self.fulfil(request, context);
            return;
        }
        let modal = egui::Modal::new(egui::Id::new("confirmar")).show(context, |ui| {
            ui.set_width(360.0);
            if scanning {
                ui.heading("Ainda estou digitalizando");
                ui.add_space(6.0);
                ui.label(
                    "Se fechar, a imagem se perde. A janela espera o scanner \
                     terminar a página para o carro voltar.",
                );
            } else {
                ui.heading("A digitalização não foi salva");
                ui.add_space(6.0);
                ui.label("Se continuar sem salvar, a imagem se perde.");
            }
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if scanning {
                    if ui.button("Cancelar e fechar").clicked() {
                        self.confirm = None;
                        self.cancel_and_close();
                    }
                } else {
                    let can_save = self.dialog.is_none();
                    if ui
                        .add_enabled(can_save, egui::Button::new("Salvar…"))
                        .clicked()
                    {
                        self.confirm = None;
                        self.after_save = Some(request);
                        self.open_dialog(context);
                    }
                    if ui.button("Descartar").clicked() {
                        self.confirm = None;
                        self.result = None;
                        self.fulfil(request, context);
                    }
                }
                if ui.button("Voltar").clicked() {
                    self.confirm = None;
                }
            });
        });
        if modal.should_close() {
            self.confirm = None;
        }
    }

    fn controls(&mut self, ui: &mut Ui) {
        let connected = self.connected.load(Ordering::Relaxed);
        ui.add_space(8.0);
        ui.heading("Epson V39 II");
        if simulation_enabled() {
            ui.label("Scanner simulado");
        } else if connected {
            ui.label("Conectado");
        } else {
            ui.colored_label(ERROR, "Não encontrado. Confira o cabo USB.");
        }
        ui.add_space(14.0);

        let idle = !self.is_busy();
        ui.add_enabled_ui(idle, |ui| {
            ui.strong("Cor");
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.mode, ColorMode::Color, "Colorido");
                ui.selectable_value(&mut self.mode, ColorMode::Gray, "Cinza");
            });
            ui.add_space(8.0);

            ui.strong("Resolução");
            egui::ComboBox::from_id_salt("resolução")
                .width(ui.available_width())
                .selected_text(format!("{} dpi", self.dpi))
                .show_ui(ui, |ui| {
                    for dpi in RESOLUTIONS {
                        ui.selectable_value(&mut self.dpi, dpi, format!("{dpi} dpi"));
                    }
                });
            ui.add_space(8.0);

            ui.strong("Área");
            match self.selection {
                Some(area) => {
                    ui.label(format!(
                        "{:.0} × {:.0} mm",
                        area.right - area.left,
                        area.bottom - area.top
                    ));
                    if ui.button("Usar o vidro inteiro").clicked() {
                        self.selection = None;
                    }
                }
                None => {
                    ui.label("Vidro inteiro");
                }
            }
            let size = self.settings().image_size();
            ui.weak(format!("{} × {} pixels", size.width, size.height));
            if self.dpi == 2400 {
                ui.add_space(4.0);
                ui.label(
                    "O vidro inteiro leva cerca de 7 minutos e passa de 600 MB em cor. \
                     O carro parece parado, mas anda.",
                );
            }
        });
        ui.add_space(16.0);

        self.actions(ui, idle, connected);
        ui.add_space(12.0);
        self.status(ui);
    }

    fn actions(&mut self, ui: &mut Ui, idle: bool, connected: bool) {
        let width = ui.available_width();
        let button = |text: &str| {
            // O espaço elástico dos dois lados centraliza o texto.
            let text = RichText::new(text).size(15.0);
            egui::Button::new((egui::Atom::grow(), text, egui::Atom::grow()))
                .min_size(vec2(width, 34.0))
        };
        if ui
            .add_enabled(idle && connected, button("Prévia"))
            .on_hover_text("Lê o vidro inteiro, para você escolher a área")
            .clicked()
        {
            self.start(true, ui.ctx());
        }
        let scan = button("Digitalizar").fill(if idle && connected {
            SELECTION
        } else {
            ui.visuals().widgets.inactive.weak_bg_fill
        });
        let scan = ui
            .scope(|ui| {
                if idle && connected {
                    ui.visuals_mut().override_text_color = Some(Color32::WHITE);
                }
                ui.add_enabled(idle && connected, scan)
            })
            .inner;
        if scan.clicked() {
            if self.has_unsaved() {
                self.confirm = Some(Request::Scan);
            } else {
                self.start(false, ui.ctx());
            }
        }
        if ui
            .add_enabled(idle && self.has_unsaved(), button("Salvar…"))
            .clicked()
        {
            self.open_dialog(ui.ctx());
        }
    }

    fn status(&mut self, ui: &mut Ui) {
        if let Some(job) = &self.job {
            let cancelled = job.is_cancelled();
            ui.strong(if cancelled {
                "Cancelado. Esperando o carro voltar…"
            } else if self.job_is_preview {
                "Fazendo a prévia…"
            } else {
                "Digitalizando…"
            });
            match job.progress() {
                None => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Preparando o scanner");
                    });
                }
                // A imagem chega antes de o carro voltar à origem.
                Some(progress) if progress.fraction >= 1.0 => {
                    ui.add(egui::ProgressBar::new(1.0).show_percentage());
                    ui.label("Terminando: o carro está voltando");
                }
                Some(progress) => {
                    ui.add(egui::ProgressBar::new(progress.fraction).show_percentage());
                    ui.label(match progress.left {
                        Some(left) => format!("Faltam uns {}", human_time(left)),
                        None => "Calculando o tempo…".to_owned(),
                    });
                }
            }
            ui.label("Não tire o cabo.");
            if !cancelled {
                ui.add_space(4.0);
                if ui.button("Cancelar").clicked() {
                    job.cancel();
                }
            } else if self.closing {
                ui.label("A janela fecha sozinha em seguida.");
            }
        } else if self.saving.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Salvando…");
            });
        }
        match &self.message {
            Some(Ok(text)) => {
                ui.label(text);
            }
            Some(Err(failure)) => {
                ui.colored_label(ERROR, format!("Erro: {}", failure.message));
                if let Some(hint) = failure.hint {
                    ui.label(format!("Dica: {hint}."));
                }
            }
            None => {}
        }
    }

    fn canvas(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.view, View::Glass, "Vidro");
            let has_result = self.result.is_some() || (self.job.is_some() && !self.job_is_preview);
            ui.add_enabled_ui(has_result, |ui| {
                ui.selectable_value(&mut self.view, View::Result, "Resultado");
            });
        });
        ui.add_space(4.0);
        match self.view {
            View::Glass => self.glass_view(ui),
            View::Result => self.result_view(ui),
        }
    }

    fn result_view(&self, ui: &mut Ui) {
        let texture = self
            .result
            .as_ref()
            .map(|result| &result.texture)
            .or(self.job_texture.as_ref());
        let space = ui.available_rect_before_wrap();
        match texture {
            Some(texture) => {
                let rect = fit(space, texture.size_vec2());
                draw(ui, texture, rect);
            }
            None => {
                ui.painter().text(
                    space.center(),
                    Align2::CENTER_CENTER,
                    "A imagem aparece aqui conforme chega",
                    FontId::proportional(15.0),
                    ui.visuals().weak_text_color(),
                );
            }
        }
    }

    #[allow(clippy::cast_possible_truncation)]
    fn glass_view(&mut self, ui: &mut Ui) {
        let glass = fit(
            ui.available_rect_before_wrap(),
            vec2(MAX_WIDTH_MM as f32, MAX_HEIGHT_MM as f32),
        );
        let texture = if self.job_is_preview && self.job_texture.is_some() {
            self.job_texture.as_ref()
        } else {
            self.glass.as_ref()
        };
        if let Some(texture) = texture {
            draw(ui, texture, glass);
        } else {
            ui.painter()
                .rect_filled(glass, 0.0, Color32::from_gray(225));
            ui.painter().text(
                glass.center(),
                Align2::CENTER_CENTER,
                "Clique em Prévia para ver o que está no vidro.\n\
                 Depois, arraste aqui para escolher só uma parte.",
                FontId::proportional(15.0),
                Color32::from_gray(80),
            );
        }

        let sense = if self.is_busy() {
            Sense::hover()
        } else {
            Sense::click_and_drag()
        };
        let response = ui.allocate_rect(glass, sense);
        if response.clicked() {
            self.selection = None;
        }
        if response.dragged()
            && let Some(from) = ui.input(|input| input.pointer.press_origin())
            && let Some(to) = response.interact_pointer_pos()
        {
            self.selection = Some(area_between(glass, from, to));
        }
        if response.drag_stopped() && self.selection.is_some_and(is_too_small) {
            self.selection = None;
        }
        if sense.senses_drag() && response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        }
        if let Some(area) = self.selection {
            draw_selection(ui, glass, rect_of(glass, area));
        }
    }
}

impl eframe::App for App {
    fn logic(&mut self, context: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_job(context);
        self.poll_dialog(context);
        self.poll_saving(context);
        self.handle_close(context);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        egui::Panel::left("controles")
            .resizable(false)
            .exact_size(230.0)
            .show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| self.controls(ui));
            });
        egui::CentralPanel::default().show(ui, |ui| self.canvas(ui));
        self.confirmation(ui.ctx());
    }
}

/// Avisa quando o cabo entra ou sai.
fn watch_scanner(connected: Arc<AtomicBool>, context: egui::Context) {
    thread::spawn(move || {
        loop {
            let found = find_scanners().is_ok_and(|scanners| !scanners.is_empty());
            if connected.swap(found, Ordering::Relaxed) != found {
                context.request_repaint();
            }
            thread::sleep(DETECT_EVERY);
        }
    });
}

/// Maior retângulo com a proporção de `size` que cabe em `space`.
fn fit(space: Rect, size: egui::Vec2) -> Rect {
    let scale = (space.width() / size.x).min(space.height() / size.y);
    Rect::from_center_size(space.center(), size * scale.max(0.0))
}

fn draw(ui: &Ui, texture: &TextureHandle, rect: Rect) {
    let whole = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
    ui.painter()
        .image(texture.id(), rect, whole, Color32::WHITE);
}

/// Escurece o que fica de fora e contorna a área.
fn draw_selection(ui: &Ui, glass: Rect, chosen: Rect) {
    let shade = Color32::from_black_alpha(110);
    for outside in [
        Rect::from_min_max(glass.min, pos2(glass.max.x, chosen.min.y)),
        Rect::from_min_max(pos2(glass.min.x, chosen.max.y), glass.max),
        Rect::from_min_max(
            pos2(glass.min.x, chosen.min.y),
            pos2(chosen.min.x, chosen.max.y),
        ),
        Rect::from_min_max(
            pos2(chosen.max.x, chosen.min.y),
            pos2(glass.max.x, chosen.max.y),
        ),
    ] {
        ui.painter().rect_filled(outside, 0.0, shade);
    }
    ui.painter().rect_stroke(
        chosen,
        0.0,
        Stroke::new(2.0, SELECTION),
        egui::StrokeKind::Middle,
    );
}

/// Converte dois pontos da tela em uma área do vidro, em qualquer direção.
fn area_between(glass: Rect, from: Pos2, to: Pos2) -> Area {
    let chosen = Rect::from_two_pos(glass.clamp(from), glass.clamp(to));
    let x = |value: f32| f64::from((value - glass.min.x) / glass.width()) * MAX_WIDTH_MM;
    let y = |value: f32| f64::from((value - glass.min.y) / glass.height()) * MAX_HEIGHT_MM;
    Area {
        left: x(chosen.min.x),
        top: y(chosen.min.y),
        right: x(chosen.max.x),
        bottom: y(chosen.max.y),
    }
}

#[allow(clippy::cast_possible_truncation)]
fn rect_of(glass: Rect, area: Area) -> Rect {
    let point = |x: f64, y: f64| {
        glass.min
            + vec2(
                (x / MAX_WIDTH_MM) as f32 * glass.width(),
                (y / MAX_HEIGHT_MM) as f32 * glass.height(),
            )
    };
    Rect::from_min_max(point(area.left, area.top), point(area.right, area.bottom))
}

fn is_too_small(area: Area) -> bool {
    area.right - area.left < MIN_SELECTION_MM || area.bottom - area.top < MIN_SELECTION_MM
}

fn human_time(time: Duration) -> String {
    match time.as_secs() {
        seconds @ 0..60 => format!("{seconds} s"),
        seconds => format!("{} min {:02} s", seconds / 60, seconds % 60),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dragging_backwards_and_outside_gives_a_valid_area() {
        let glass = Rect::from_min_max(pos2(100.0, 50.0), pos2(300.0, 350.0));
        let area = area_between(glass, pos2(200.0, 200.0), pos2(0.0, 0.0));
        assert_eq!((area.left, area.top), (0.0, 0.0));
        assert!((area.right - MAX_WIDTH_MM / 2.0).abs() < 0.01);
        assert!((area.bottom - MAX_HEIGHT_MM / 2.0).abs() < 0.01);

        let back = rect_of(glass, area);
        assert!((back.max - pos2(200.0, 200.0)).length() < 0.01);
    }

    #[test]
    fn time_is_easy_to_read() {
        assert_eq!(human_time(Duration::from_secs(42)), "42 s");
        assert_eq!(human_time(Duration::from_secs(403)), "6 min 43 s");
    }
}
