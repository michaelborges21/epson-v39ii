use std::env;
use std::path::{Path, PathBuf};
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

use crate::crop::{self, Grab};
use crate::job::{Failure, Finished, Job};
use crate::output::{self, TempImage};
use crate::theme;

/// Resolução da prévia. O scanner lê a 300 dpi, e o driver reduz.
const PREVIEW_DPI: u16 = 75;
/// Intervalo entre as buscas pelo scanner. A busca não conversa com ele.
const DETECT_EVERY: Duration = Duration::from_secs(2);
/// Intervalo entre os quadros durante a digitalização.
const FRAME: Duration = Duration::from_millis(150);
/// Quanto cada clique no zoom aumenta ou diminui.
const ZOOM_STEP: f32 = 1.25;
const MAX_ZOOM: f32 = 8.0;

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
    /// Recorte escolhido. Sem ele, vale o vidro inteiro.
    crop: Option<Area>,
    /// O que o mouse arrasta no vidro agora.
    grab: Option<Grab>,
    /// 1 mostra a imagem inteira.
    zoom: f32,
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
        theme::apply(context);
        output::remove_leftovers();
        let connected = Arc::new(AtomicBool::new(simulation_enabled()));
        if !simulation_enabled() {
            watch_scanner(Arc::clone(&connected), context.clone());
        }
        Self {
            mode: ColorMode::Color,
            dpi: 300,
            crop: None,
            grab: None,
            zoom: 1.0,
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
            area: self.crop.unwrap_or(ScanSettings::default().area),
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
        self.zoom = 1.0;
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

    fn header(&self, ui: &mut Ui) {
        ui.add_space(10.0);
        ui.heading("Epson Perfection V39 II");
        ui.horizontal(|ui| {
            if simulation_enabled() {
                theme::status_dot(ui, theme::BLUE, "Scanner simulado");
            } else if self.is_connected() {
                theme::status_dot(ui, theme::GREEN, "Conectado");
            } else {
                theme::status_dot(ui, theme::RED, "Não encontrado. Confira o cabo.");
            }
        });
        ui.add_space(4.0);
        ui.separator();
    }

    fn scan_options(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        ui.strong("Ajustes de digitalização");
        ui.label("Modo de cor");
        theme::segmented(
            ui,
            &mut self.mode,
            &[
                (ColorMode::Color, "Colorido"),
                (ColorMode::Gray, "Tons de cinza"),
            ],
        );
        ui.add_space(4.0);

        ui.label("Resolução (dpi)");
        let labels = RESOLUTIONS.map(|dpi| dpi.to_string());
        let options: Vec<_> = RESOLUTIONS
            .into_iter()
            .zip(labels.iter().map(String::as_str))
            .collect();
        theme::segmented(ui, &mut self.dpi, &options);
        ui.small(match self.dpi {
            ..=75 => "Rascunho",
            150 => "Tela e web",
            300 => "Padrão para documentos",
            600 => "Fotos. Arquivo grande.",
            1200 => "⚠ Demora e gera um arquivo muito grande.",
            _ => {
                "⚠ O vidro inteiro leva uns 7 minutos e passa de 600 MB em cor. \
                  O carro parece parado, mas anda."
            }
        });
        ui.add_space(4.0);

        ui.label("Tamanho");
        let current = self
            .crop
            .map_or("Vidro inteiro", |area| crop::name(area).unwrap_or("Livre"));
        egui::ComboBox::from_id_salt("tamanho")
            .width(ui.available_width())
            .selected_text(current)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(self.crop.is_none(), "Vidro inteiro")
                    .clicked()
                {
                    self.crop = None;
                }
                for (name, width, height) in crop::SIZES {
                    let label = format!("{name} ({width:.0} × {height:.0} mm)");
                    if ui.selectable_label(current == name, label).clicked() {
                        self.crop = Some(crop::sized(width, height));
                        self.view = View::Glass;
                    }
                }
            });
        ui.small("Ou desenhe o recorte com o mouse sobre o vidro.");
    }

    /// Botões que ficam sempre visíveis no pé do painel.
    fn actions(&mut self, ui: &mut Ui) {
        self.message(ui);
        let ready = !self.is_busy() && self.is_connected();
        ui.columns(2, |columns| {
            let [preview, scan] = columns else { return };
            preview.add_enabled_ui(ready, |ui| {
                if ui
                    .add(theme::wide_button(ui, "Prévia", None))
                    .on_hover_text("Lê o vidro inteiro (Ctrl+P)")
                    .clicked()
                {
                    self.start(true, ui.ctx());
                }
            });
            scan.add_enabled_ui(ready, |ui| {
                if ui
                    .add(theme::wide_button(ui, "⚡ Digitalizar", Some(theme::BLUE)))
                    .on_hover_text("Ctrl+Enter")
                    .clicked()
                {
                    self.request_scan(ui.ctx());
                }
            });
        });
        if self.job.is_some() {
            self.progress(ui);
        } else {
            ui.add_enabled_ui(self.can_save(), |ui| {
                let text = if self.saving.is_some() {
                    "Salvando…"
                } else {
                    "Salvar imagem…"
                };
                if ui
                    .add(theme::wide_button(ui, text, Some(theme::GREEN)))
                    .on_hover_text("Ctrl+S")
                    .clicked()
                {
                    self.open_dialog(ui.ctx());
                }
            });
        }
        ui.add_space(6.0);
    }

    /// Toma o lugar do botão de salvar enquanto o scanner trabalha.
    fn progress(&self, ui: &mut Ui) {
        let Some(job) = &self.job else { return };
        let cancelled = job.is_cancelled();
        let (fraction, text) = match job.progress() {
            None => (0.0, "Preparando o scanner…".to_owned()),
            // A imagem chega antes de o carro voltar à origem.
            Some(progress) if progress.fraction >= 1.0 => {
                (1.0, "O carro está voltando…".to_owned())
            }
            Some(progress) => {
                let percent = (progress.fraction * 100.0).floor();
                let left = progress.left.map_or(String::new(), |left| {
                    format!(", faltam {}", human_time(left))
                });
                (progress.fraction, format!("{percent}%{left}"))
            }
        };
        let color = if cancelled {
            Color32::from_gray(90)
        } else {
            theme::GREEN
        };
        ui.add(
            egui::ProgressBar::new(fraction)
                .desired_height(30.0)
                .corner_radius(6)
                .fill(color)
                .text(RichText::new(text).color(Color32::WHITE)),
        );
        if cancelled {
            ui.small(if self.closing {
                "Cancelado. A janela fecha quando o carro voltar."
            } else {
                "Cancelado. O scanner termina a página para o carro voltar."
            });
        } else {
            ui.horizontal(|ui| {
                if ui.button("Cancelar").clicked() {
                    job.cancel();
                }
                ui.small("Não tire o cabo.");
            });
        }
    }

    fn message(&self, ui: &mut Ui) {
        match &self.message {
            Some(Ok(text)) => {
                ui.label(text);
            }
            Some(Err(failure)) => {
                ui.colored_label(theme::RED, format!("Erro: {}", failure.message));
                if let Some(hint) = failure.hint {
                    ui.label(format!("Dica: {hint}."));
                }
            }
            None => {}
        }
    }

    fn toolbar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.view, View::Glass, "Vidro");
            let has_result = self.result.is_some() || (self.job.is_some() && !self.job_is_preview);
            ui.add_enabled_ui(has_result, |ui| {
                ui.selectable_value(&mut self.view, View::Result, "Resultado");
            });
            ui.separator();
            if ui.button("−").on_hover_text("Afastar").clicked() {
                self.zoom_by(1.0 / ZOOM_STEP);
            }
            ui.label(format!("{:.0}%", self.zoom * 100.0));
            if ui
                .button("+")
                .on_hover_text("Aproximar (Ctrl+roda do mouse)")
                .clicked()
            {
                self.zoom_by(ZOOM_STEP);
            }
            if ui.button("Ajustar à tela").clicked() {
                self.zoom = 1.0;
            }
            ui.separator();
            let can_clear = self.crop.is_some() && !self.is_busy();
            if ui
                .add_enabled(can_clear, egui::Button::new("✖ Limpar recorte"))
                .clicked()
            {
                self.crop = None;
            }
        });
    }

    fn zoom_by(&mut self, factor: f32) {
        self.zoom = (self.zoom * factor).clamp(1.0, MAX_ZOOM);
    }

    fn status_bar(&self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let (color, state) = if self.job.is_some() {
                (theme::BLUE, "Digitalizando")
            } else if self.is_connected() {
                (theme::GREEN, "Pronto")
            } else {
                (theme::RED, "Sem scanner")
            };
            theme::status_dot(ui, color, state);
            ui.separator();
            let settings = self.settings();
            let size = settings.image_size();
            ui.label(format!(
                "{} × {} px, cerca de {}",
                size.width,
                size.height,
                human_size(size.bytes_per_line * size.height / 2)
            ))
            .on_hover_text("O tamanho do PNG varia com o conteúdo da página");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(format!("Pasta: {}", short_path(&self.folder)));
            });
        });
    }

    fn canvas(&mut self, ui: &mut Ui) {
        if ui.rect_contains_pointer(ui.max_rect()) {
            let zoom = ui.input(egui::InputState::zoom_delta);
            if (zoom - 1.0).abs() > f32::EPSILON {
                self.zoom_by(zoom);
            }
        }
        let space = ui.available_size();
        // No vidro, arrastar desenha o recorte; no resultado, move a imagem.
        let source = egui::scroll_area::ScrollSource {
            drag: match self.view {
                View::Glass => egui::scroll_area::DragScroll::Never,
                View::Result => egui::scroll_area::DragScroll::Always,
            },
            ..Default::default()
        };
        egui::ScrollArea::both()
            .id_salt("imagem")
            .scroll_source(source)
            .auto_shrink(false)
            .show(ui, |ui| {
                let (space, _) = ui.allocate_exact_size(space * self.zoom, Sense::hover());
                match self.view {
                    View::Glass => self.glass_view(ui, space.shrink(16.0)),
                    View::Result => self.result_view(ui, space.shrink(16.0)),
                }
            });
    }

    fn result_view(&self, ui: &Ui, space: Rect) {
        let texture = self
            .result
            .as_ref()
            .map(|result| &result.texture)
            .or(self.job_texture.as_ref());
        match texture {
            Some(texture) => {
                let rect = fit(space, texture.size_vec2());
                draw(ui, texture, rect);
                self.draw_scan_line(ui, rect);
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

    /// Marca até onde a imagem já chegou.
    fn draw_scan_line(&self, ui: &Ui, rect: Rect) {
        let Some(progress) = self.job.as_ref().and_then(Job::progress) else {
            return;
        };
        if progress.fraction >= 1.0 {
            return;
        }
        let y = rect.min.y + rect.height() * progress.fraction;
        for (width, alpha) in [(18.0, 0.12), (9.0, 0.25), (2.0, 1.0)] {
            ui.painter().hline(
                rect.x_range(),
                y,
                Stroke::new(width, theme::SCAN_LINE.gamma_multiply(alpha)),
            );
        }
    }

    #[allow(clippy::cast_possible_truncation)]
    fn glass_view(&mut self, ui: &mut Ui, space: Rect) {
        let glass = fit(space, vec2(MAX_WIDTH_MM as f32, MAX_HEIGHT_MM as f32));
        let previewing = self.job.is_some() && self.job_is_preview;
        let texture = if previewing {
            self.job_texture.as_ref().or(self.glass.as_ref())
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
        if previewing {
            self.draw_scan_line(ui, glass);
        }

        if self.is_busy() {
            self.grab = None;
        } else {
            self.edit_crop(ui, glass);
        }
        if let Some(area) = self.crop {
            draw_crop(ui, glass, area);
        }
    }

    fn edit_crop(&mut self, ui: &mut Ui, glass: Rect) {
        // A folga deixa pegar os cantos que ficam na borda do vidro.
        let response = ui.interact(
            glass.expand(8.0),
            ui.id().with("vidro"),
            Sense::click_and_drag(),
        );
        if response.drag_started() {
            self.grab = ui
                .input(|input| input.pointer.press_origin())
                .map(|at| crop::grab(glass, self.crop, at));
        }
        if let (Some(grab), Some(to)) = (self.grab, response.interact_pointer_pos()) {
            self.crop = Some(crop::drag(glass, self.crop, grab, to));
        }
        if response.drag_stopped() {
            self.grab = None;
            if self.crop.is_some_and(crop::is_too_small) {
                self.crop = None;
            }
        }
        if let Some(at) = response.hover_pos() {
            let moving = match self.grab {
                Some(grab) => matches!(grab, Grab::Move(_)),
                None => matches!(crop::grab(glass, self.crop, at), Grab::Move(_)),
            };
            ui.ctx().set_cursor_icon(if moving {
                egui::CursorIcon::Move
            } else {
                egui::CursorIcon::Crosshair
            });
        }
    }

    fn shortcuts(&mut self, context: &egui::Context) {
        if self.confirm.is_some() || self.is_busy() {
            return;
        }
        let pressed =
            |key| context.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, key));
        if pressed(egui::Key::S) {
            if self.can_save() {
                self.open_dialog(context);
            }
        } else if self.is_connected() {
            if pressed(egui::Key::P) {
                self.start(true, context);
            } else if pressed(egui::Key::Enter) {
                self.request_scan(context);
            }
        }
    }

    fn request_scan(&mut self, context: &egui::Context) {
        if self.has_unsaved() {
            self.confirm = Some(Request::Scan);
        } else {
            self.start(false, context);
        }
    }

    fn can_save(&self) -> bool {
        !self.is_busy() && self.has_unsaved()
    }

    fn is_connected(&self) -> bool {
        self.connected.load(Ordering::Relaxed)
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
        self.shortcuts(ui.ctx());
        egui::Panel::bottom("estado").show(ui, |ui| self.status_bar(ui));
        egui::Panel::left("controles")
            .resizable(false)
            .exact_size(310.0)
            .show(ui, |ui| {
                self.header(ui);
                egui::Panel::bottom("ações").show(ui, |ui| self.actions(ui));
                egui::ScrollArea::vertical().show(ui, |ui| {
                    let idle = !self.is_busy();
                    ui.add_enabled_ui(idle, |ui| self.scan_options(ui));
                });
            });
        egui::Panel::top("ferramentas").show(ui, |ui| self.toolbar(ui));
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::CANVAS))
            .show(ui, |ui| self.canvas(ui));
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

/// Escurece o que fica de fora, contorna o recorte e mostra as medidas.
fn draw_crop(ui: &Ui, glass: Rect, area: Area) {
    let chosen = crop::rect(glass, area);
    let painter = ui.painter();
    let shade = Color32::from_black_alpha(120);
    let (left, right) = (glass.min.x, glass.max.x);
    for (from, to) in [
        (glass.min, pos2(right, chosen.min.y)),
        (pos2(left, chosen.max.y), glass.max),
        (pos2(left, chosen.min.y), pos2(chosen.min.x, chosen.max.y)),
        (pos2(chosen.max.x, chosen.min.y), pos2(right, chosen.max.y)),
    ] {
        painter.rect_filled(Rect::from_min_max(from, to), 0.0, shade);
    }
    let outline = [
        chosen.left_top(),
        chosen.right_top(),
        chosen.right_bottom(),
        chosen.left_bottom(),
        chosen.left_top(),
    ];
    let stroke = Stroke::new(2.0, theme::CROP);
    painter.extend(egui::Shape::dashed_line(&outline, stroke, 7.0, 4.0));
    for corner in &outline[..4] {
        let handle = Rect::from_center_size(*corner, vec2(11.0, 11.0));
        painter.rect(
            handle,
            1.0,
            theme::CROP,
            Stroke::new(1.5, Color32::WHITE),
            egui::StrokeKind::Inside,
        );
    }

    let name = crop::name(area).map_or(String::new(), |name| format!(" ({name})"));
    let label = format!(
        "{:.0} × {:.0} mm{name}",
        area.right - area.left,
        area.bottom - area.top
    );
    let text = painter.layout_no_wrap(label, FontId::proportional(13.0), Color32::WHITE);
    let tag = Rect::from_min_size(chosen.min + vec2(8.0, 8.0), text.size() + vec2(12.0, 6.0));
    painter.rect_filled(tag, 3.0, theme::CROP);
    painter.galley(tag.min + vec2(6.0, 3.0), text, Color32::WHITE);
}

/// Troca a pasta pessoal por `~`.
fn short_path(path: &Path) -> String {
    match env::home_dir().and_then(|home| path.strip_prefix(home).ok().map(Path::to_owned)) {
        Some(rest) => Path::new("~").join(rest).display().to_string(),
        None => path.display().to_string(),
    }
}

fn human_size(bytes: usize) -> String {
    match bytes / 1_000_000 {
        0 => "1 MB".to_owned(),
        megabytes => format!("{megabytes} MB"),
    }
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
    fn time_is_easy_to_read() {
        assert_eq!(human_time(Duration::from_secs(42)), "42 s");
        assert_eq!(human_time(Duration::from_secs(403)), "6 min 43 s");
    }
}
