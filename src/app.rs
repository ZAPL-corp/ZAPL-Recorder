//! Состояние приложения и связка интерфейса с ffmpeg.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

use eframe::egui::{self, TextureHandle, TextureOptions};

use crate::config;
use crate::media::{
    self, ffmpeg, CapturePlan, Destination, PlanInput, Preview, PreviewFrame, Session, SessionKind,
};
use crate::model::{Config, Id, Scene, Source, SourceKind};
use crate::sys::{self, CpuMonitor};
use crate::ui;

pub const APP_NAME: &str = "ZAPL Recorder";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const FFMPEG_HINT: &str = "ffmpeg не найден. Положите ffmpeg.exe рядом с zapl-recorder.exe \
или в папку bin, затем нажмите «Проверить ffmpeg».";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RunMode {
    Record,
    Stream,
    Both,
}

impl RunMode {
    pub fn kind(self) -> SessionKind {
        match self {
            RunMode::Record => SessionKind::Recording,
            RunMode::Stream => SessionKind::Streaming,
            RunMode::Both => SessionKind::Both,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Confirm {
    Scene(Id),
    Source(Id),
}

#[derive(Clone, Debug)]
pub struct Toast {
    pub text: String,
    pub error: bool,
    pub at: Instant,
}

pub struct RecorderApp {
    pub cfg: Config,
    pub ffmpeg: Option<PathBuf>,
    pub probe: Option<ffmpeg::Probe>,
    pub probe_rx: Option<Receiver<Result<ffmpeg::Probe, String>>>,
    pub probe_error: Option<String>,
    pub session: Option<Session>,
    pub preview: Option<Preview>,
    pub preview_texture: Option<TextureHandle>,
    pub preview_error: Option<String>,
    pub preview_due: Option<Instant>,
    pub selected_source: Option<Id>,
    pub show_log: bool,
    pub show_about: bool,
    pub confirm: Option<Confirm>,
    pub toast: Option<Toast>,
    pub log: VecDeque<String>,
    pub dirty: bool,
    pub last_edit: Option<Instant>,
    pub cpu: CpuMonitor,
    pub windows: Vec<String>,
    pub image_textures: HashMap<String, Option<TextureHandle>>,
    pub show_key: bool,
}

impl RecorderApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        ui::theme::apply(&cc.egui_ctx);
        let cfg = config::load();
        let selected_source = cfg
            .active_scene()
            .and_then(|scene| scene.sources.first().map(|source| source.id));

        let mut app = Self {
            cfg,
            ffmpeg: None,
            probe: None,
            probe_rx: None,
            probe_error: None,
            session: None,
            preview: None,
            preview_texture: None,
            preview_error: None,
            preview_due: None,
            selected_source,
            show_log: false,
            show_about: false,
            confirm: None,
            toast: None,
            log: VecDeque::new(),
            dirty: false,
            last_edit: None,
            cpu: CpuMonitor::new(),
            windows: sys::list_windows(),
            image_textures: HashMap::new(),
            show_key: false,
        };
        app.refresh_ffmpeg();
        if app.cfg.settings.preview_enabled {
            app.request_preview_restart(900);
        }
        app
    }

    // ------------------------------------------------------------------
    // ffmpeg и предпросмотр
    // ------------------------------------------------------------------

    pub fn refresh_ffmpeg(&mut self) {
        self.stop_preview();
        self.probe = None;
        self.probe_error = None;
        self.ffmpeg = ffmpeg::locate(&self.cfg.settings.ffmpeg_path);
        let Some(path) = self.ffmpeg.clone() else {
            self.probe_rx = None;
            self.probe_error = Some(FFMPEG_HINT.to_string());
            self.push_log(FFMPEG_HINT.to_string());
            return;
        };

        self.push_log(format!("ffmpeg: {}", path.display()));
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let probe = ffmpeg::probe(&path);
            let _ = tx.send(Ok(probe));
        });
        self.probe_rx = Some(rx);
    }

    pub fn has_ffmpeg(&self) -> bool {
        self.probe.is_some()
    }

    pub fn audio_devices(&self) -> &[String] {
        self.probe
            .as_ref()
            .map(|probe| probe.audio_devices.as_slice())
            .unwrap_or(&[])
    }

    pub fn request_preview_restart(&mut self, delay_ms: u64) {
        if self.cfg.settings.preview_enabled && self.session.is_none() {
            self.preview_due = Some(Instant::now() + Duration::from_millis(delay_ms));
        }
    }

    fn spawn_preview(&mut self) {
        self.preview_due = None;
        self.stop_preview();
        let Some(ffmpeg) = self.ffmpeg.clone() else {
            self.preview_error = Some(FFMPEG_HINT.to_string());
            return;
        };
        let Some(probe) = self.probe.clone() else {
            self.preview_error = Some("Проверяю ffmpeg…".to_string());
            self.preview_due = Some(Instant::now() + Duration::from_millis(500));
            return;
        };
        let settings = self.cfg.settings.clone();
        let Some(scene) = self.cfg.active_scene().cloned() else {
            return;
        };
        match media::build_preview(&ffmpeg, &settings, &scene, &probe) {
            Ok(plan) => match Preview::start(&plan) {
                Ok(preview) => {
                    self.preview_error = None;
                    self.preview = Some(preview);
                }
                Err(err) => self.preview_error = Some(err),
            },
            Err(err) => self.preview_error = Some(err),
        }
    }

    pub fn stop_preview(&mut self) {
        self.preview_due = None;
        if let Some(mut preview) = self.preview.take() {
            preview.stop();
        }
    }

    fn upload_frame(&mut self, ctx: &egui::Context, frame: PreviewFrame) {
        if frame.width == 0 || frame.height == 0 {
            return;
        }
        let expected = frame.width as usize * frame.height as usize * 4;
        if frame.rgba.len() < expected {
            return;
        }
        let image = egui::ColorImage::from_rgba_unmultiplied(
            [frame.width as usize, frame.height as usize],
            &frame.rgba,
        );
        if self.preview_texture.is_some() {
            if let Some(texture) = self.preview_texture.as_mut() {
                texture.set(image, TextureOptions::LINEAR);
            }
        } else {
            self.preview_texture =
                Some(ctx.load_texture("zapl-preview", image, TextureOptions::LINEAR));
        }
    }

    pub fn image_texture(&mut self, ctx: &egui::Context, path: &str) -> Option<TextureHandle> {
        if let Some(cached) = self.image_textures.get(path) {
            return cached.clone();
        }
        let texture = image::open(path).ok().map(|image| {
            let image = image.to_rgba8();
            let size = [image.width() as usize, image.height() as usize];
            let color = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
            ctx.load_texture(format!("image-{path}"), color, TextureOptions::LINEAR)
        });
        self.image_textures
            .insert(path.to_string(), texture.clone());
        texture
    }

    // ------------------------------------------------------------------
    // Запись, стрим, запись + стрим
    // ------------------------------------------------------------------

    fn make_plan(&self, destination: Destination) -> Result<CapturePlan, String> {
        let ffmpeg = self
            .ffmpeg
            .as_ref()
            .ok_or_else(|| FFMPEG_HINT.to_string())?;
        let probe = self
            .probe
            .as_ref()
            .ok_or_else(|| "ffmpeg ещё проверяется. Подождите пару секунд.".to_string())?;
        let scene = self
            .cfg
            .active_scene()
            .cloned()
            .ok_or_else(|| "Нет активной сцены.".to_string())?;
        let settings = self.cfg.settings.clone();
        let input = PlanInput {
            ffmpeg,
            settings: &settings,
            scene: &scene,
            probe,
            destination: &destination,
        };
        media::build_record(&input)
    }

    pub fn start(&mut self, mode: RunMode) {
        if self.session.is_some() {
            return;
        }
        if self.probe.is_none() {
            self.toast(
                if self.ffmpeg.is_some() {
                    "ffmpeg ещё проверяется, подождите пару секунд."
                } else {
                    FFMPEG_HINT
                },
                true,
            );
            return;
        }

        if matches!(mode, RunMode::Stream | RunMode::Both) {
            let stream = &self.cfg.settings.stream;
            if stream.url.trim().is_empty() {
                self.toast("Укажите RTMP-адрес сервера.", true);
                return;
            }
            if stream.key.trim().is_empty() {
                self.toast("Укажите ключ стрима.", true);
                return;
            }
        }

        let output_dir = PathBuf::from(&self.cfg.settings.output_dir);
        if let Err(err) = std::fs::create_dir_all(&output_dir) {
            self.toast(format!("Не удалось создать папку записей: {err}"), true);
            return;
        }

        let ext = if mode == RunMode::Both {
            "mkv"
        } else {
            self.cfg.settings.container.ext()
        };
        let path = media::next_record_path(&output_dir, ext);
        let destination = match mode {
            RunMode::Record => Destination::File(path.clone()),
            RunMode::Stream => Destination::Stream(self.cfg.settings.stream.ingest()),
            RunMode::Both => Destination::Both {
                file: path.clone(),
                url: self.cfg.settings.stream.ingest(),
            },
        };

        match self.make_plan(destination) {
            Ok(plan) => {
                for warning in &plan.warnings {
                    self.push_log(format!("Внимание: {warning}"));
                }
                self.push_log(format!("Старт: {}", plan.label));
                self.push_log(format!("$ {}", plan.command_line()));
                self.stop_preview();
                let title = plan
                    .output
                    .as_ref()
                    .and_then(|path| path.file_name())
                    .map(|name| name.to_string_lossy().to_string())
                    .unwrap_or_else(|| "RTMP".to_string());
                match Session::start(&plan, mode.kind(), title.clone()) {
                    Ok(session) => {
                        self.session = Some(session);
                        self.save_now(false);
                        self.toast(format!("{} запущен: {title}", mode.kind().label()), false);
                    }
                    Err(err) => self.toast(err, true),
                }
            }
            Err(err) => self.toast(err, true),
        }
    }

    pub fn stop(&mut self) {
        let Some(mut session) = self.session.take() else {
            return;
        };
        session.stop();
        let duration = session.elapsed();
        let exit = session.exit.clone().unwrap_or_default();
        let output = session.output.clone();
        let kind = session.kind;

        if let Some(path) = &output {
            self.push_log(format!("Файл: {}", path.display()));
        }
        self.push_log(format!(
            "{} остановлен · {} · {}",
            kind.label(),
            ui::format_duration(duration),
            exit
        ));

        let failed = exit.contains("код") || exit.contains("аварийно");
        if failed {
            let tail = session.last_log(8);
            if !tail.is_empty() {
                self.push_log(tail);
            }
            self.toast(
                format!("{}: ошибка ffmpeg. Подробности в журнале.", kind.label()),
                true,
            );
        } else if let Some(path) = output {
            self.toast(
                format!(
                    "Сохранено: {} · {}",
                    path.file_name()
                        .map(|name| name.to_string_lossy().to_string())
                        .unwrap_or_else(|| path.display().to_string()),
                    ui::format_duration(duration)
                ),
                false,
            );
        } else {
            self.toast(
                format!(
                    "{} остановлен · {}",
                    kind.label(),
                    ui::format_duration(duration)
                ),
                false,
            );
        }

        self.request_preview_restart(700);
    }

    pub fn open_output_dir(&mut self) {
        let dir = PathBuf::from(&self.cfg.settings.output_dir);
        if let Err(err) = media::open_folder(&dir) {
            self.toast(err, true);
        }
    }

    pub fn open_browser_for(&mut self, source: &Source) {
        match media::open_url(&source.target) {
            Ok(()) => self.toast(
                "Браузер открыт. Поставьте окно в область источника и не перекрывайте.",
                false,
            ),
            Err(err) => self.toast(err, true),
        }
    }

    pub fn refresh_windows(&mut self) {
        self.windows = sys::list_windows();
        self.toast(format!("Найдено окон: {}", self.windows.len()), false);
    }

    // ------------------------------------------------------------------
    // Конфигурация, сцены и источники
    // ------------------------------------------------------------------

    pub fn save_now(&mut self, notify: bool) {
        match config::save(&self.cfg) {
            Ok(_) => {
                self.dirty = false;
                if notify {
                    self.toast("Настройки сохранены", false);
                }
            }
            Err(err) => self.toast(err, true),
        }
    }

    pub fn mark_dirty(&mut self, preview: bool) {
        self.dirty = true;
        self.last_edit = Some(Instant::now());
        if preview {
            self.request_preview_restart(900);
        }
    }

    pub fn toast(&mut self, text: impl Into<String>, error: bool) {
        self.toast = Some(Toast {
            text: text.into(),
            error,
            at: Instant::now(),
        });
    }

    pub fn push_log(&mut self, line: impl Into<String>) {
        let elapsed = self.log.len();
        self.log
            .push_back(format!("[{elapsed:04}] {}", line.into()));
        while self.log.len() > 400 {
            self.log.pop_front();
        }
    }

    pub fn select_scene(&mut self, id: Id) {
        if self.cfg.active_scene == id {
            return;
        }
        self.cfg.active_scene = id;
        self.selected_source = self
            .cfg
            .active_scene()
            .and_then(|scene| scene.sources.first().map(|source| source.id));
        self.mark_dirty(true);
    }

    pub fn add_scene(&mut self) {
        let id = self.cfg.next_id();
        let name = format!("Сцена {}", self.cfg.scenes.len() + 1);
        self.cfg.scenes.push(Scene {
            id,
            name,
            sources: Vec::new(),
        });
        self.cfg.active_scene = id;
        self.selected_source = None;
        self.mark_dirty(true);
    }

    pub fn duplicate_scene(&mut self) {
        let Some(scene) = self.cfg.active_scene().cloned() else {
            return;
        };
        let id = self.cfg.next_id();
        let mut copy = scene.clone();
        copy.id = id;
        copy.name = format!("{} (копия)", scene.name);
        for source in &mut copy.sources {
            source.id = self.cfg.next_id();
        }
        self.cfg.scenes.push(copy);
        self.cfg.active_scene = id;
        self.selected_source = self
            .cfg
            .active_scene()
            .and_then(|scene| scene.sources.first().map(|source| source.id));
        self.mark_dirty(true);
    }

    pub fn remove_scene(&mut self, id: Id) {
        if self.cfg.scenes.len() <= 1 {
            self.toast("Нельзя удалить последнюю сцену.", true);
            return;
        }
        self.cfg.scenes.retain(|scene| scene.id != id);
        if self.cfg.active_scene == id {
            self.cfg.active_scene = self.cfg.scenes[0].id;
        }
        self.selected_source = None;
        self.mark_dirty(true);
    }

    pub fn move_scene(&mut self, id: Id, delta: i32) {
        let Some(index) = self.cfg.scenes.iter().position(|scene| scene.id == id) else {
            return;
        };
        let target = index as i32 + delta;
        if target < 0 || target as usize >= self.cfg.scenes.len() {
            return;
        }
        self.cfg.scenes.swap(index, target as usize);
        self.mark_dirty(false);
    }

    pub fn add_source(&mut self, kind: SourceKind) {
        let id = self.cfg.next_id();
        let (canvas_w, canvas_h) = (self.cfg.settings.canvas_w, self.cfg.settings.canvas_h);
        let source = Source::of_kind(id, kind, canvas_w, canvas_h);
        if let Some(scene) = self.cfg.active_scene_mut() {
            scene.sources.insert(0, source);
        }
        self.selected_source = Some(id);
        self.mark_dirty(true);
    }

    pub fn remove_source(&mut self, id: Id) {
        if let Some(scene) = self.cfg.active_scene_mut() {
            scene.sources.retain(|source| source.id != id);
        }
        if self.selected_source == Some(id) {
            self.selected_source = self
                .cfg
                .active_scene()
                .and_then(|scene| scene.sources.first().map(|source| source.id));
        }
        self.mark_dirty(true);
    }

    pub fn move_source(&mut self, id: Id, delta: i32) {
        let Some(scene) = self.cfg.active_scene_mut() else {
            return;
        };
        let Some(index) = scene.sources.iter().position(|source| source.id == id) else {
            return;
        };
        let target = index as i32 + delta;
        if target < 0 || target as usize >= scene.sources.len() {
            return;
        }
        scene.sources.swap(index, target as usize);
        self.mark_dirty(true);
    }

    pub fn set_source_visible(&mut self, id: Id, visible: bool) {
        if let Some(scene) = self.cfg.active_scene_mut() {
            if let Some(source) = scene.sources.iter_mut().find(|source| source.id == id) {
                source.visible = visible;
            }
        }
        self.mark_dirty(true);
    }

    pub fn apply_source(&mut self, id: Id, draft: Source) {
        if let Some(scene) = self.cfg.active_scene_mut() {
            if let Some(source) = scene.sources.iter_mut().find(|source| source.id == id) {
                *source = draft;
            }
        }
        self.image_textures.clear();
        self.mark_dirty(true);
    }

    pub fn apply_resolution(&mut self, width: u32, height: u32) {
        self.cfg.settings.canvas_w = width;
        self.cfg.settings.canvas_h = height;
        if let Some(scene) = self.cfg.active_scene_mut() {
            for source in &mut scene.sources {
                if source.kind == SourceKind::Display {
                    source.canvas.w = width;
                    source.canvas.h = height;
                    source.canvas.x = 0;
                    source.canvas.y = 0;
                }
            }
        }
        self.mark_dirty(true);
    }

    // ------------------------------------------------------------------
    // Цикл приложения
    // ------------------------------------------------------------------

    fn tick(&mut self, ctx: &egui::Context) {
        let probe_result = self.probe_rx.as_ref().and_then(|rx| rx.try_recv().ok());
        if let Some(result) = probe_result {
            self.probe_rx = None;
            match result {
                Ok(probe) => {
                    let summary = probe.summary();
                    let version = probe.version.clone().unwrap_or_default();
                    self.push_log(format!("ffmpeg готов: {version} · {summary}"));
                    if probe.system_device.is_none() {
                        self.push_log(
                            "Системный звук: «Стерео микшер» не найден — включите его в Windows."
                                .to_string(),
                        );
                    }
                    self.probe = Some(probe);
                    self.probe_error = None;
                    self.request_preview_restart(300);
                }
                Err(err) => {
                    self.probe_error = Some(err.clone());
                    self.push_log(err);
                }
            }
        }

        if let Some(session) = self.session.as_mut() {
            session.poll();
        }
        if self
            .session
            .as_ref()
            .map(|session| session.is_finished())
            .unwrap_or(false)
        {
            self.stop();
        }

        let mut latest_frame = None;
        if let Some(preview) = &self.preview {
            while let Some(frame) = preview.next_frame() {
                latest_frame = Some(frame);
            }
        }
        if let Some(frame) = latest_frame {
            self.upload_frame(ctx, frame);
        }

        if self.session.is_some() {
            if self.preview.is_some() {
                self.stop_preview();
            }
        } else if let Some(due) = self.preview_due {
            if Instant::now() >= due {
                if self.cfg.settings.preview_enabled {
                    self.spawn_preview();
                } else {
                    self.preview_due = None;
                }
            }
        }

        if self.dirty
            && self
                .last_edit
                .map(|at| at.elapsed() >= Duration::from_millis(900))
                .unwrap_or(false)
        {
            self.save_now(false);
        }
        let toast_expired = self
            .toast
            .as_ref()
            .map(|toast| toast.at.elapsed() > Duration::from_secs(6))
            .unwrap_or(false);
        if toast_expired {
            self.toast = None;
        }

        if self.session.is_some() || self.preview.is_some() || self.toast.is_some() || self.dirty {
            ctx.request_repaint_after(Duration::from_millis(150));
        } else {
            ctx.request_repaint_after(Duration::from_millis(1000));
        }
    }
}

impl Drop for RecorderApp {
    fn drop(&mut self) {
        if let Some(mut session) = self.session.take() {
            session.stop();
        }
        self.stop_preview();
        let _ = config::save(&self.cfg);
    }
}

impl eframe::App for RecorderApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.tick(&ctx);

        let panel = egui::Frame::NONE
            .fill(ui::theme::BG_PANEL)
            .inner_margin(egui::Margin::same(8));
        egui::Panel::top("menu")
            .frame(panel)
            .show(ui, |ui| ui::top_bar(self, ui));
        egui::Panel::top("toolbar")
            .frame(
                egui::Frame::NONE
                    .fill(ui::theme::BG)
                    .inner_margin(egui::Margin::same(8)),
            )
            .show(ui, |ui| ui::toolbar(self, ui));
        egui::Panel::bottom("status")
            .frame(panel)
            .show(ui, |ui| ui::status_bar(self, ui));

        egui::Panel::left("scenes")
            .resizable(true)
            .default_size(300.0)
            .size_range(250.0..=430.0)
            .frame(
                egui::Frame::NONE
                    .fill(ui::theme::BG)
                    .inner_margin(egui::Margin::same(8)),
            )
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("left_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui::scenes::panel(self, ui);
                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(4.0);
                        ui::sources::panel(self, ui);
                    });
            });

        egui::Panel::right("stream")
            .resizable(true)
            .default_size(310.0)
            .size_range(270.0..=420.0)
            .frame(
                egui::Frame::NONE
                    .fill(ui::theme::BG)
                    .inner_margin(egui::Margin::same(8)),
            )
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("right_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| ui::sidebar::panel(self, ui));
            });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(ui::theme::BG)
                    .inner_margin(egui::Margin::same(8)),
            )
            .show(ui, |ui| {
                ui::preview::panel(self, ui);
                ui.add_space(8.0);
                ui::controls::bar(self, ui);
            });

        ui::dialogs::windows(self, &ctx);
    }
}
