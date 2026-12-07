//! Поиск ffmpeg, проверка кодировщиков и устройств захвата звука.

use std::env;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use crate::model::EncoderChoice;

pub fn binary_name() -> &'static str {
    if cfg!(windows) {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    }
}

pub fn locate(custom: &str) -> Option<PathBuf> {
    let custom = custom.trim();
    if !custom.is_empty() {
        let path = PathBuf::from(custom);
        if path.is_file() {
            return Some(path);
        }
    }

    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join(binary_name()));
            candidates.push(dir.join("bin").join(binary_name()));
            candidates.push(
                dir.join("tools")
                    .join("ffmpeg")
                    .join("bin")
                    .join(binary_name()),
            );
        }
    }
    candidates.push(PathBuf::from("bin").join(binary_name()));
    candidates.push(PathBuf::from(binary_name()));

    for candidate in candidates {
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    if let Some(path) = env::var_os("PATH") {
        for dir in env::split_paths(&path) {
            let candidate = dir.join(binary_name());
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

pub fn command(ffmpeg: &Path) -> Command {
    let mut cmd = Command::new(ffmpeg);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

fn run(ffmpeg: &Path, args: &[&str]) -> Option<Output> {
    command(ffmpeg).args(args).output().ok()
}

fn combined(output: &Output) -> String {
    let mut text = String::from_utf8_lossy(&output.stdout).to_string();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    text
}

#[derive(Clone, Debug, Default)]
pub struct Probe {
    pub version: Option<String>,
    pub encoders: String,
    pub filters: String,
    pub audio_devices: Vec<String>,
    pub working: Vec<EncoderChoice>,
    pub has_ddagrab: bool,
    pub system_device: Option<String>,
}

impl Probe {
    pub fn best_encoder(&self, requested: EncoderChoice) -> EncoderChoice {
        if requested != EncoderChoice::Auto {
            if self.working.contains(&requested) {
                return requested;
            }
        }
        self.working
            .first()
            .copied()
            .or_else(|| {
                if self.has_encoder("libx264") {
                    Some(EncoderChoice::X264)
                } else {
                    None
                }
            })
            .unwrap_or(EncoderChoice::X264)
    }

    pub fn has_encoder(&self, codec: &str) -> bool {
        self.encoders.contains(codec)
    }

    pub fn summary(&self) -> String {
        let encoder = self
            .working
            .first()
            .map(|choice| choice.label())
            .unwrap_or("x264");
        let mut parts = vec![encoder.to_string()];
        if self.has_ddagrab {
            parts.push("DXGI".to_string());
        }
        if self.system_device.is_some() {
            parts.push("Stereo Mix".to_string());
        }
        parts.join(" · ")
    }

    pub fn audio_label(device: &str) -> String {
        device.strip_prefix("audio=").unwrap_or(device).to_string()
    }
}

fn encoder_works(ffmpeg: &Path, codec: &str) -> bool {
    command(ffmpeg)
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=c=black:s=256x144:r=30:d=0.15",
            "-c:v",
            codec,
            "-f",
            "null",
            "-",
        ])
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

fn audio_devices(ffmpeg: &Path) -> Vec<String> {
    #[cfg(windows)]
    {
        let Some(output) = run(
            ffmpeg,
            &[
                "-hide_banner",
                "-list_devices",
                "true",
                "-f",
                "dshow",
                "-i",
                "dummy",
            ],
        ) else {
            return Vec::new();
        };
        let text = String::from_utf8_lossy(&output.stderr).to_string();
        let mut devices = Vec::new();
        for line in text.lines() {
            if !line.contains("(audio)") {
                continue;
            }
            let Some(start) = line.find('"') else {
                continue;
            };
            let rest = &line[start + 1..];
            let Some(end) = rest.find('"') else {
                continue;
            };
            let name = rest[..end].trim();
            if name.is_empty() {
                continue;
            }
            let device = format!("audio={name}");
            if !devices.iter().any(|item| item == &device) {
                devices.push(device);
            }
        }
        devices
    }
    #[cfg(not(windows))]
    {
        let _ = ffmpeg;
        Vec::new()
    }
}

fn find_system_device(devices: &[String]) -> Option<String> {
    for device in devices {
        let lower = device.to_lowercase();
        if lower.contains("стерео микшер")
            || lower.contains("stereo mix")
            || lower.contains("what u hear")
            || lower.contains("what you hear")
            || lower.contains("loopback")
        {
            return Some(device.clone());
        }
    }
    None
}

pub fn probe(ffmpeg: &Path) -> Probe {
    let version = run(ffmpeg, &["-hide_banner", "-version"]).and_then(|output| {
        combined(&output)
            .lines()
            .next()
            .map(|line| line.trim().to_string())
            .filter(|line| !line.is_empty())
    });

    let encoders = run(ffmpeg, &["-hide_banner", "-encoders"])
        .map(|output| combined(&output))
        .unwrap_or_default();
    let filters = run(ffmpeg, &["-hide_banner", "-filters"])
        .map(|output| combined(&output))
        .unwrap_or_default();
    let devices = audio_devices(ffmpeg);

    let mut working = Vec::new();
    for (codec, choice) in [
        ("h264_amf", EncoderChoice::Amf),
        ("h264_nvenc", EncoderChoice::Nvenc),
        ("h264_qsv", EncoderChoice::Qsv),
    ] {
        if encoders.contains(codec) && encoder_works(ffmpeg, codec) {
            working.push(choice);
        }
    }
    if encoders.contains("libx264") {
        working.push(EncoderChoice::X264);
    }

    Probe {
        version,
        has_ddagrab: cfg!(windows) && filters.contains("ddagrab"),
        system_device: find_system_device(&devices),
        audio_devices: devices,
        encoders,
        filters,
        working,
    }
}
