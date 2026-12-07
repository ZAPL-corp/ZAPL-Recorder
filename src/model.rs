//! Данные приложения: сцены, источники, звук, стрим и настройки записи.

use serde::{Deserialize, Serialize};

pub type Id = u64;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    Display,
    Window,
    Browser,
    Image,
}

impl SourceKind {
    pub const ALL: [SourceKind; 4] = [
        SourceKind::Display,
        SourceKind::Window,
        SourceKind::Browser,
        SourceKind::Image,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SourceKind::Display => "Захват экрана",
            SourceKind::Window => "Игра / окно",
            SourceKind::Browser => "Браузер (область)",
            SourceKind::Image => "Картинка",
        }
    }

    pub fn short(self) -> &'static str {
        match self {
            SourceKind::Display => "ЭКРАН",
            SourceKind::Window => "ОКНО",
            SourceKind::Browser => "WEB",
            SourceKind::Image => "IMG",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            SourceKind::Display => "Весь монитор через DXGI: минимум нагрузки на CPU.",
            SourceKind::Window => {
                "Захват игры или окна по заголовку. Для CS 1.6 включите оконный режим."
            }
            SourceKind::Browser => {
                "Открывает страницу в браузере и снимает выбранную область экрана."
            }
            SourceKind::Image => "PNG/JPG с прозрачностью: логотип, рамка, оверлей.",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum Fit {
    #[default]
    Contain,
    Cover,
    Stretch,
}

impl Fit {
    pub const ALL: [Fit; 3] = [Fit::Contain, Fit::Cover, Fit::Stretch];

    pub fn label(self) -> &'static str {
        match self {
            Fit::Contain => "Вписать",
            Fit::Cover => "Заполнить",
            Fit::Stretch => "Растянуть",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug)]
#[serde(default)]
pub struct ScreenRect {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

impl Default for ScreenRect {
    fn default() -> Self {
        Self {
            x: 0,
            y: 0,
            w: 800,
            h: 600,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug)]
#[serde(default)]
pub struct CanvasRect {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

impl Default for CanvasRect {
    fn default() -> Self {
        Self {
            x: 0,
            y: 0,
            w: 1280,
            h: 720,
        }
    }
}

impl CanvasRect {
    pub fn full(width: u32, height: u32) -> Self {
        Self {
            x: 0,
            y: 0,
            w: width,
            h: height,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Source {
    pub id: Id,
    pub name: String,
    pub kind: SourceKind,
    pub visible: bool,
    /// Монитор, заголовок окна, URL или путь к картинке.
    pub target: String,
    /// Положение и размер источника на холсте.
    pub canvas: CanvasRect,
    /// Область рабочего стола для браузера.
    pub screen: ScreenRect,
    pub fit: Fit,
}

impl Default for Source {
    fn default() -> Self {
        Self {
            id: 0,
            name: String::new(),
            kind: SourceKind::Display,
            visible: true,
            target: "0".to_string(),
            canvas: CanvasRect::default(),
            screen: ScreenRect::default(),
            fit: Fit::Contain,
        }
    }
}

impl Source {
    pub fn display(id: Id, canvas_w: u32, canvas_h: u32) -> Self {
        Self {
            id,
            name: "Захват экрана".to_string(),
            kind: SourceKind::Display,
            visible: true,
            target: "0".to_string(),
            canvas: CanvasRect::full(canvas_w, canvas_h),
            ..Default::default()
        }
    }

    pub fn of_kind(id: Id, kind: SourceKind, canvas_w: u32, canvas_h: u32) -> Self {
        let (name, target) = match kind {
            SourceKind::Display => ("Захват экрана".to_string(), "0".to_string()),
            SourceKind::Window => ("Игра / окно".to_string(), String::new()),
            SourceKind::Browser => ("Браузер".to_string(), "https://example.com".to_string()),
            SourceKind::Image => ("Картинка".to_string(), String::new()),
        };
        let canvas = if kind == SourceKind::Display {
            CanvasRect::full(canvas_w, canvas_h)
        } else {
            let w = (canvas_w / 2).max(320);
            let h = (canvas_h / 2).max(180);
            CanvasRect {
                x: ((canvas_w.saturating_sub(w)) / 2) as i32,
                y: ((canvas_h.saturating_sub(h)) / 2) as i32,
                w,
                h,
            }
        };
        Self {
            id,
            name,
            kind,
            visible: true,
            target,
            canvas,
            screen: ScreenRect {
                x: 40,
                y: 40,
                w: 800,
                h: 600,
            },
            fit: Fit::Contain,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Scene {
    pub id: Id,
    pub name: String,
    pub sources: Vec<Source>,
}

impl Default for Scene {
    fn default() -> Self {
        Self {
            id: 0,
            name: "Сцена".to_string(),
            sources: Vec::new(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct AudioConfig {
    pub system_enabled: bool,
    pub system_device: String,
    pub system_volume: f32,
    pub mic_enabled: bool,
    pub mic_device: String,
    pub mic_volume: f32,
}

impl Default for AudioConfig {
    fn default() -> Self {
        Self {
            system_enabled: true,
            system_device: String::new(),
            system_volume: 0.9,
            mic_enabled: false,
            mic_device: String::new(),
            mic_volume: 1.0,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    #[default]
    Twitch,
    YouTube,
    Custom,
}

impl Platform {
    pub const ALL: [Platform; 3] = [Platform::Twitch, Platform::YouTube, Platform::Custom];

    pub fn label(self) -> &'static str {
        match self {
            Platform::Twitch => "Twitch",
            Platform::YouTube => "YouTube",
            Platform::Custom => "Свой RTMP",
        }
    }

    pub fn default_url(self) -> &'static str {
        match self {
            Platform::Twitch => "rtmp://live.twitch.tv/app",
            Platform::YouTube => "rtmp://a.rtmp.youtube.com/live2",
            Platform::Custom => "",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct StreamConfig {
    pub platform: Platform,
    pub url: String,
    pub key: String,
}

impl Default for StreamConfig {
    fn default() -> Self {
        Self {
            platform: Platform::Twitch,
            url: Platform::Twitch.default_url().to_string(),
            key: String::new(),
        }
    }
}

impl StreamConfig {
    pub fn ingest(&self) -> String {
        let url = self.url.trim().trim_end_matches('/');
        let key = self.key.trim().trim_start_matches('/');
        if url.is_empty() {
            key.to_string()
        } else if key.is_empty() {
            url.to_string()
        } else {
            format!("{url}/{key}")
        }
    }

    pub fn masked_key(&self) -> String {
        let key = self.key.trim();
        if key.is_empty() {
            "ключ не задан".to_string()
        } else if key.chars().count() <= 8 {
            "•".repeat(key.chars().count())
        } else {
            let start: String = key.chars().take(3).collect();
            let end: String = key
                .chars()
                .rev()
                .take(3)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            format!("{start}•••{end}")
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum EncoderChoice {
    #[default]
    Auto,
    Amf,
    Nvenc,
    Qsv,
    X264,
}

impl EncoderChoice {
    pub const ALL: [EncoderChoice; 5] = [
        EncoderChoice::Auto,
        EncoderChoice::Amf,
        EncoderChoice::Nvenc,
        EncoderChoice::Qsv,
        EncoderChoice::X264,
    ];

    pub fn label(self) -> &'static str {
        match self {
            EncoderChoice::Auto => "Авто (аппаратный)",
            EncoderChoice::Amf => "AMD AMF",
            EncoderChoice::Nvenc => "NVIDIA NVENC",
            EncoderChoice::Qsv => "Intel Quick Sync",
            EncoderChoice::X264 => "x264 (CPU)",
        }
    }

    pub fn codec(self) -> &'static str {
        match self {
            EncoderChoice::Amf => "h264_amf",
            EncoderChoice::Nvenc => "h264_nvenc",
            EncoderChoice::Qsv => "h264_qsv",
            EncoderChoice::X264 | EncoderChoice::Auto => "libx264",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum Container {
    Mkv,
    #[default]
    Mp4,
}

impl Container {
    pub const ALL: [Container; 2] = [Container::Mp4, Container::Mkv];

    pub fn label(self) -> &'static str {
        match self {
            Container::Mp4 => "MP4",
            Container::Mkv => "MKV (устойчив к обрыву)",
        }
    }

    pub fn ext(self) -> &'static str {
        match self {
            Container::Mp4 => "mp4",
            Container::Mkv => "mkv",
        }
    }

    pub fn muxer(self) -> &'static str {
        match self {
            Container::Mp4 => "mp4",
            Container::Mkv => "matroska",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Settings {
    pub canvas_w: u32,
    pub canvas_h: u32,
    pub fps: u32,
    pub bitrate_kbps: u32,
    pub keyframe_sec: u32,
    pub encoder: EncoderChoice,
    pub container: Container,
    pub output_dir: String,
    pub preview_enabled: bool,
    pub draw_cursor: bool,
    pub ffmpeg_path: String,
    pub audio: AudioConfig,
    pub stream: StreamConfig,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            canvas_w: 1280,
            canvas_h: 720,
            fps: 30,
            bitrate_kbps: 4500,
            keyframe_sec: 2,
            encoder: EncoderChoice::Auto,
            container: Container::Mp4,
            output_dir: default_output_dir(),
            preview_enabled: false,
            draw_cursor: true,
            ffmpeg_path: String::new(),
            audio: AudioConfig::default(),
            stream: StreamConfig::default(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Config {
    pub version: u32,
    pub settings: Settings,
    pub scenes: Vec<Scene>,
    pub active_scene: Id,
    pub next_id: Id,
}

impl Default for Config {
    fn default() -> Self {
        let settings = Settings::default();
        let scene_id = 1;
        let source_id = 2;
        let scene = Scene {
            id: scene_id,
            name: "Рабочий стол".to_string(),
            sources: vec![Source::display(
                source_id,
                settings.canvas_w,
                settings.canvas_h,
            )],
        };
        Self {
            version: 1,
            settings,
            scenes: vec![scene],
            active_scene: scene_id,
            next_id: 3,
        }
    }
}

impl Config {
    pub fn next_id(&mut self) -> Id {
        let id = self.next_id.max(1);
        self.next_id = id + 1;
        id
    }

    pub fn active_scene(&self) -> Option<&Scene> {
        self.scenes
            .iter()
            .find(|scene| scene.id == self.active_scene)
            .or_else(|| self.scenes.first())
    }

    pub fn active_scene_mut(&mut self) -> Option<&mut Scene> {
        if self
            .scenes
            .iter()
            .any(|scene| scene.id == self.active_scene)
        {
            let id = self.active_scene;
            self.scenes.iter_mut().find(|scene| scene.id == id)
        } else {
            let first = self.scenes.first().map(|scene| scene.id)?;
            self.active_scene = first;
            self.scenes.iter_mut().find(|scene| scene.id == first)
        }
    }

    pub fn normalize(&mut self) {
        if self.scenes.is_empty() {
            *self = Config::default();
            return;
        }
        if !self
            .scenes
            .iter()
            .any(|scene| scene.id == self.active_scene)
        {
            self.active_scene = self.scenes[0].id;
        }

        let mut max_id = 0;
        for scene in &self.scenes {
            max_id = max_id.max(scene.id);
            for source in &scene.sources {
                max_id = max_id.max(source.id);
            }
        }
        self.next_id = self.next_id.max(max_id + 1);

        let s = &mut self.settings;
        s.canvas_w = even(s.canvas_w.clamp(320, 3840));
        s.canvas_h = even(s.canvas_h.clamp(240, 2160));
        s.fps = s.fps.clamp(10, 120);
        s.bitrate_kbps = s.bitrate_kbps.clamp(500, 50_000);
        s.keyframe_sec = s.keyframe_sec.clamp(1, 10);
        s.audio.system_volume = s.audio.system_volume.clamp(0.0, 2.0);
        s.audio.mic_volume = s.audio.mic_volume.clamp(0.0, 2.0);
        if s.output_dir.trim().is_empty() {
            s.output_dir = default_output_dir();
        }
        if s.stream.url.trim().is_empty() && s.stream.platform != Platform::Custom {
            s.stream.url = s.stream.platform.default_url().to_string();
        }
    }
}

pub fn even(value: u32) -> u32 {
    let value = value.max(2);
    value & !1
}

pub fn default_output_dir() -> String {
    dirs::video_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| std::path::PathBuf::from("."))
        .to_string_lossy()
        .to_string()
}
