//! Сборка команд ffmpeg: композиция сцены, звук, запись и RTMP-стрим.

use std::path::{Path, PathBuf};

use crate::media::ffmpeg::Probe;
use crate::model::{even, CanvasRect, Fit, Settings, Source, SourceKind};

#[derive(Clone, Debug)]
pub enum Destination {
    File(PathBuf),
    Stream(String),
    Both { file: PathBuf, url: String },
}

impl Destination {
    pub fn output(&self) -> Option<PathBuf> {
        match self {
            Destination::File(path) => Some(path.clone()),
            Destination::Stream(_) => None,
            Destination::Both { file, .. } => Some(file.clone()),
        }
    }
}

#[derive(Clone, Debug)]
pub struct CapturePlan {
    pub ffmpeg: PathBuf,
    pub args: Vec<String>,
    pub output: Option<PathBuf>,
    pub label: String,
    pub warnings: Vec<String>,
}

impl CapturePlan {
    pub fn command_line(&self) -> String {
        let mut parts = vec![format!("\"{}\"", self.ffmpeg.display())];
        for arg in &self.args {
            if arg.contains(' ') || arg.is_empty() {
                parts.push(format!("\"{arg}\""));
            } else {
                parts.push(arg.clone());
            }
        }
        parts.join(" ")
    }
}

#[derive(Clone, Debug)]
pub struct PreviewPlan {
    pub ffmpeg: PathBuf,
    pub args: Vec<String>,
    pub source_name: String,
    pub source_id: crate::model::Id,
}

pub struct PlanInput<'a> {
    pub ffmpeg: &'a Path,
    pub settings: &'a Settings,
    pub scene: &'a crate::model::Scene,
    pub probe: &'a Probe,
    pub destination: &'a Destination,
}

pub fn next_record_path(dir: &Path, ext: &str) -> PathBuf {
    for index in 1..=999_999u32 {
        let candidate = dir.join(format!("zrecorder_{index}.{ext}"));
        let mp4 = dir.join(format!("zrecorder_{index}.mp4"));
        let mkv = dir.join(format!("zrecorder_{index}.mkv"));
        if !candidate.exists() && !mp4.exists() && !mkv.exists() {
            return candidate;
        }
    }
    dir.join(format!(
        "zrecorder_{}.{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|value| value.as_secs())
            .unwrap_or(0),
        ext
    ))
}

fn source_input(
    source: &Source,
    settings: &Settings,
    probe: &Probe,
    fps: u32,
) -> Result<(Vec<String>, String), String> {
    match source.kind {
        SourceKind::Display => {
            let monitor: u32 = source.target.trim().parse().unwrap_or(0).min(7);
            if probe.has_ddagrab {
                Ok((
                    vec![
                        "-f".into(),
                        "lavfi".into(),
                        "-i".into(),
                        format!(
                            "ddagrab=framerate={fps}:output_idx={monitor}:draw_mouse={}",
                            if settings.draw_cursor { 1 } else { 0 }
                        ),
                    ],
                    "hwdownload,format=bgra".into(),
                ))
            } else {
                Ok((
                    vec![
                        "-f".into(),
                        "gdigrab".into(),
                        "-framerate".into(),
                        fps.to_string(),
                        "-draw_mouse".into(),
                        if settings.draw_cursor { "1" } else { "0" }.into(),
                        "-i".into(),
                        "desktop".into(),
                    ],
                    String::new(),
                ))
            }
        }
        SourceKind::Window => {
            let title = source.target.trim();
            if title.is_empty() {
                return Err(format!(
                    "У источника «{}» не задан заголовок окна.",
                    source.name
                ));
            }
            Ok((
                vec![
                    "-f".into(),
                    "gdigrab".into(),
                    "-framerate".into(),
                    fps.to_string(),
                    "-i".into(),
                    format!("title={title}"),
                ],
                String::new(),
            ))
        }
        SourceKind::Browser => {
            if source.target.trim().is_empty() {
                return Err(format!(
                    "У источника «{}» не задан адрес страницы.",
                    source.name
                ));
            }
            let rect = source.screen;
            let width = even(rect.w.max(64)).to_string();
            let height = even(rect.h.max(64)).to_string();
            Ok((
                vec![
                    "-f".into(),
                    "gdigrab".into(),
                    "-framerate".into(),
                    fps.to_string(),
                    "-draw_mouse".into(),
                    "0".into(),
                    "-offset_x".into(),
                    rect.x.max(0).to_string(),
                    "-offset_y".into(),
                    rect.y.max(0).to_string(),
                    "-video_size".into(),
                    format!("{width}x{height}"),
                    "-i".into(),
                    "desktop".into(),
                ],
                String::new(),
            ))
        }
        SourceKind::Image => {
            let path = source.target.trim();
            if path.is_empty() {
                return Err(format!("У источника «{}» не задан файл.", source.name));
            }
            if !Path::new(path).is_file() {
                return Err(format!("Файл «{path}» не найден."));
            }
            Ok((
                vec![
                    "-re".into(),
                    "-loop".into(),
                    "1".into(),
                    "-framerate".into(),
                    fps.to_string(),
                    "-i".into(),
                    path.to_string(),
                ],
                String::new(),
            ))
        }
    }
}

fn scale_chain(prelude: &str, fit: Fit, width: u32, height: u32, fps: u32, alpha: bool) -> String {
    let mut chain = String::new();
    if !prelude.is_empty() {
        chain.push_str(prelude);
        chain.push(',');
    }
    chain.push_str(&format!("fps={fps},"));
    if alpha {
        chain.push_str("format=rgba,");
    }
    let pad_color = if alpha { "black@0" } else { "black" };
    match fit {
        Fit::Contain => chain.push_str(&format!(
            "scale={width}:{height}:force_original_aspect_ratio=decrease:flags=fast_bilinear,\
             pad={width}:{height}:(ow-iw)/2:(oh-ih)/2:color={pad_color}"
        )),
        Fit::Cover => chain.push_str(&format!(
            "scale={width}:{height}:force_original_aspect_ratio=increase:flags=fast_bilinear,\
             crop={width}:{height}"
        )),
        Fit::Stretch => chain.push_str(&format!("scale={width}:{height}:flags=fast_bilinear")),
    }
    chain.push_str(",setsar=1");
    chain
}

fn encoder_args(
    settings: &Settings,
    encoder: crate::model::EncoderChoice,
    gop: u32,
) -> Vec<String> {
    let bitrate = format!("{}k", settings.bitrate_kbps.max(500));
    let maxrate = bitrate.clone();
    let bufsize = format!("{}k", settings.bitrate_kbps.max(500) * 2);
    let gop = gop.max(1).to_string();
    let mut args: Vec<String> = Vec::new();
    match encoder {
        crate::model::EncoderChoice::Amf => args.extend([
            "-c:v".into(),
            "h264_amf".into(),
            "-quality".into(),
            "balanced".into(),
            "-rc".into(),
            "cbr".into(),
            "-b:v".into(),
            bitrate,
            "-maxrate".into(),
            maxrate,
            "-bufsize".into(),
            bufsize,
            "-g".into(),
            gop,
            "-pix_fmt".into(),
            "yuv420p".into(),
        ]),
        crate::model::EncoderChoice::Nvenc => args.extend([
            "-c:v".into(),
            "h264_nvenc".into(),
            "-preset".into(),
            "p1".into(),
            "-tune".into(),
            "ll".into(),
            "-rc".into(),
            "cbr".into(),
            "-b:v".into(),
            bitrate,
            "-maxrate".into(),
            maxrate,
            "-bufsize".into(),
            bufsize,
            "-g".into(),
            gop,
            "-pix_fmt".into(),
            "yuv420p".into(),
        ]),
        crate::model::EncoderChoice::Qsv => args.extend([
            "-c:v".into(),
            "h264_qsv".into(),
            "-preset".into(),
            "veryfast".into(),
            "-b:v".into(),
            bitrate,
            "-maxrate".into(),
            maxrate,
            "-bufsize".into(),
            bufsize,
            "-g".into(),
            gop,
            "-pix_fmt".into(),
            "nv12".into(),
        ]),
        crate::model::EncoderChoice::X264 | crate::model::EncoderChoice::Auto => args.extend([
            "-c:v".into(),
            "libx264".into(),
            "-preset".into(),
            "ultrafast".into(),
            "-tune".into(),
            "zerolatency".into(),
            "-b:v".into(),
            bitrate,
            "-maxrate".into(),
            maxrate,
            "-bufsize".into(),
            bufsize,
            "-g".into(),
            gop,
            "-sc_threshold".into(),
            "0".into(),
            "-pix_fmt".into(),
            "yuv420p".into(),
        ]),
    }
    args
}

fn covers_canvas(rect: CanvasRect, width: u32, height: u32) -> bool {
    rect.x <= 0 && rect.y <= 0 && rect.w >= width && rect.h >= height
}

pub fn build_record(input: &PlanInput<'_>) -> Result<CapturePlan, String> {
    let settings = input.settings;
    let fps = settings.fps.clamp(10, 120);
    let canvas_w = even(settings.canvas_w.max(320));
    let canvas_h = even(settings.canvas_h.max(240));
    let mut warnings = Vec::new();

    let visible: Vec<&Source> = input
        .scene
        .sources
        .iter()
        .filter(|source| source.visible)
        .collect();
    if visible.is_empty() {
        return Err(
            "В сцене нет видимых источников. Добавьте «Захват экрана», игру, браузер или картинку."
                .to_string(),
        );
    }

    let encoder = input.probe.best_encoder(settings.encoder);
    if settings.encoder == crate::model::EncoderChoice::Auto
        && encoder == crate::model::EncoderChoice::X264
        && settings.canvas_h >= 720
    {
        warnings.push(
            "Аппаратный кодировщик не найден: x264 сильнее нагружает CPU. Для слабого ПК \
             поставьте 720p30 или ниже."
                .to_string(),
        );
    }

    let mut args: Vec<String> = vec![
        "-hide_banner".into(),
        "-y".into(),
        "-loglevel".into(),
        "level+info".into(),
        "-stats_period".into(),
        "0.5".into(),
    ];

    let direct = visible.len() == 1 && covers_canvas(visible[0].canvas, canvas_w, canvas_h);
    let mut filters: Vec<String> = Vec::new();
    let video_inputs;

    if direct {
        let source = visible[0];
        let (input_args, prelude) = source_input(source, settings, input.probe, fps)?;
        args.extend(input_args);
        let mut chain = scale_chain(&prelude, source.fit, canvas_w, canvas_h, fps, false);
        chain.push_str(",format=yuv420p");
        filters.push(format!("[0:v]{chain}[vout]"));
        video_inputs = 1;
    } else {
        args.extend([
            "-re".into(),
            "-f".into(),
            "lavfi".into(),
            "-i".into(),
            format!("color=c=black:s={canvas_w}x{canvas_h}:r={fps}"),
        ]);
        let mut previous = "0:v".to_string();
        let mut index = 1usize;
        for (position, source) in visible.iter().rev().enumerate() {
            let (input_args, prelude) = source_input(source, settings, input.probe, fps)?;
            args.extend(input_args);
            let width = even(source.canvas.w.max(16));
            let height = even(source.canvas.h.max(16));
            let chain = scale_chain(&prelude, source.fit, width, height, fps, true);
            filters.push(format!("[{index}:v]{chain}[src{position}]"));
            filters.push(format!(
                "[{previous}][src{position}]overlay={}:{}:eof_action=pass[out{position}]",
                source.canvas.x, source.canvas.y
            ));
            previous = format!("out{position}");
            index += 1;
        }
        filters.push(format!("[{previous}]format=yuv420p[vout]"));
        video_inputs = index;
    }

    let system_device = if !settings.audio.system_device.trim().is_empty() {
        Some(settings.audio.system_device.clone())
    } else {
        input.probe.system_device.clone()
    };
    let mut audio_devices: Vec<(String, f32, &'static str)> = Vec::new();
    if settings.audio.system_enabled {
        match system_device {
            Some(device) => audio_devices.push((device, settings.audio.system_volume, "system")),
            None => warnings.push(
                "Системный звук не найден. Включите «Стерео микшер» в Windows или выберите \
                 устройство вручную."
                    .to_string(),
            ),
        }
    }
    if settings.audio.mic_enabled {
        let device = settings.audio.mic_device.trim();
        if device.is_empty() {
            warnings.push("Микрофон включён, но устройство не выбрано.".to_string());
        } else if audio_devices.iter().any(|(d, _, _)| d.as_str() == device) {
            warnings.push(
                "Микрофон совпадает с системным устройством — второй поток пропущен.".to_string(),
            );
        } else {
            audio_devices.push((device.to_string(), settings.audio.mic_volume, "mic"));
        }
    }

    let audio_start = video_inputs;
    for (position, (device, _, _)) in audio_devices.iter().enumerate() {
        args.extend([
            "-thread_queue_size".into(),
            "512".into(),
            "-f".into(),
            "dshow".into(),
            "-i".into(),
            device.clone(),
        ]);
        filters.push(format!(
            "[{}:a]aresample=48000,aformat=sample_fmts=fltp:channel_layouts=stereo,\
             volume={:.2}[a{position}]",
            audio_start + position,
            audio_devices[position].1
        ));
    }

    if !audio_devices.is_empty() {
        if audio_devices.len() == 1 {
            filters.push("[a0]anull[aout]".to_string());
        } else {
            let labels: String = (0..audio_devices.len())
                .map(|index| format!("[a{index}]"))
                .collect::<Vec<_>>()
                .join("");
            filters.push(format!(
                "{labels}amix=inputs={}:normalize=0:dropout_transition=0[aout]",
                audio_devices.len()
            ));
        }
    }

    args.extend(["-filter_complex".into(), filters.join(";")]);
    args.extend(["-map".into(), "[vout]".into()]);
    if !audio_devices.is_empty() {
        args.extend(["-map".into(), "[aout]".into()]);
    }

    let gop = fps * settings.keyframe_sec.max(1);
    args.extend(encoder_args(settings, encoder, gop));

    if audio_devices.is_empty() {
        args.push("-an".into());
    } else {
        args.extend([
            "-c:a".into(),
            "aac".into(),
            "-b:a".into(),
            "160k".into(),
            "-ar".into(),
            "48000".into(),
            "-ac".into(),
            "2".into(),
        ]);
    }
    args.extend(["-max_muxing_queue_size".into(), "2048".into()]);

    let (output, label) = match input.destination {
        Destination::File(path) => {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("Не удалось создать {}: {e}", parent.display()))?;
            }
            args.extend(["-f".into(), settings.container.muxer().into()]);
            args.push(path.to_string_lossy().to_string());
            (
                Some(path.clone()),
                format!(
                    "Файл · {}",
                    path.file_name()
                        .map(|name| name.to_string_lossy().to_string())
                        .unwrap_or_else(|| path.display().to_string())
                ),
            )
        }
        Destination::Stream(url) => {
            args.extend(["-f".into(), "flv".into(), url.clone()]);
            (None, "RTMP-стрим".to_string())
        }
        Destination::Both { file, url } => {
            if let Some(parent) = file.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("Не удалось создать {}: {e}", parent.display()))?;
            }
            args.extend(["-f".into(), "tee".into()]);
            args.push(format!(
                "[f=flv:onfail=ignore]{url}|[f=matroska]{}",
                file.to_string_lossy()
            ));
            (
                Some(file.clone()),
                format!(
                    "Запись + стрим · {}",
                    file.file_name()
                        .map(|name| name.to_string_lossy().to_string())
                        .unwrap_or_else(|| file.display().to_string())
                ),
            )
        }
    };

    Ok(CapturePlan {
        ffmpeg: input.ffmpeg.to_path_buf(),
        args,
        output,
        label,
        warnings,
    })
}

pub fn build_preview(
    ffmpeg: &Path,
    settings: &Settings,
    scene: &crate::model::Scene,
    probe: &Probe,
) -> Result<PreviewPlan, String> {
    let source = scene
        .sources
        .iter()
        .find(|source| {
            source.visible
                && matches!(
                    source.kind,
                    SourceKind::Display | SourceKind::Window | SourceKind::Browser
                )
        })
        .or_else(|| scene.sources.iter().find(|source| source.visible))
        .ok_or_else(|| "В сцене нет видимых источников.".to_string())?;

    if source.kind == SourceKind::Image {
        return Err("Для сцены только из картинок превью не требуется.".to_string());
    }

    let (input_args, prelude) = source_input(source, settings, probe, 1)?;
    let mut args: Vec<String> = vec![
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
        "-nostdin".into(),
        "-an".into(),
    ];
    args.extend(input_args);
    let mut filter = String::new();
    if !prelude.is_empty() {
        filter.push_str(&prelude);
        filter.push(',');
    }
    filter.push_str("scale=480:-2:flags=fast_bilinear");
    args.extend([
        "-vf".into(),
        filter,
        "-c:v".into(),
        "mjpeg".into(),
        "-q:v".into(),
        "6".into(),
        "-f".into(),
        "image2pipe".into(),
        "pipe:1".into(),
    ]);

    Ok(PreviewPlan {
        ffmpeg: ffmpeg.to_path_buf(),
        args,
        source_name: source.name.clone(),
        source_id: source.id,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::ffmpeg::Probe;
    use crate::model::{Config, EncoderChoice};

    fn input<'a>(
        settings: &'a Settings,
        scene: &'a crate::model::Scene,
        probe: &'a Probe,
        destination: &'a Destination,
    ) -> PlanInput<'a> {
        PlanInput {
            ffmpeg: Path::new("ffmpeg"),
            settings,
            scene,
            probe,
            destination,
        }
    }

    #[test]
    fn record_plan_has_video_and_audio_maps() {
        let cfg = Config::default();
        let mut probe = Probe::default();
        probe.working = vec![EncoderChoice::X264];
        probe.system_device = Some("audio=Стерео микшер".to_string());
        let destination = Destination::File(PathBuf::from("zrecorder_1.mp4"));
        let plan = build_record(&input(
            &cfg.settings,
            cfg.scenes.first().unwrap(),
            &probe,
            &destination,
        ))
        .expect("план строится");
        assert!(plan.args.iter().any(|arg| arg == "[vout]"));
        assert!(plan.args.iter().any(|arg| arg == "[aout]"));
        assert_eq!(plan.output.as_deref(), Some(Path::new("zrecorder_1.mp4")));
    }

    #[test]
    fn next_name_skips_existing() {
        let dir = std::env::temp_dir().join("zapl-name-test");
        let _ = std::fs::create_dir_all(&dir);
        let first = next_record_path(&dir, "mp4");
        assert!(first
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("zrecorder_"));
    }
}
