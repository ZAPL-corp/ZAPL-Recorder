//! Запуск ffmpeg, статистика, журнал и аккуратная остановка.

use std::collections::VecDeque;
use std::io::{BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Stdio};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

use crate::media::ffmpeg;
use crate::media::graph::CapturePlan;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SessionKind {
    Recording,
    Streaming,
    Both,
}

impl SessionKind {
    pub fn label(self) -> &'static str {
        match self {
            SessionKind::Recording => "Запись",
            SessionKind::Streaming => "Стрим",
            SessionKind::Both => "Запись + стрим",
        }
    }

    pub fn is_live(self) -> bool {
        matches!(self, SessionKind::Streaming | SessionKind::Both)
    }
}

#[derive(Clone, Debug, Default)]
pub struct SessionStats {
    pub fps: Option<f32>,
    pub bitrate_kbps: Option<f32>,
    pub dropped: u32,
    pub frame: u64,
    pub size_kb: Option<u64>,
    pub speed: Option<f32>,
}

impl SessionStats {
    pub fn fps_text(&self) -> String {
        match self.fps {
            Some(value) => format!("{value:.1} fps"),
            None => "— fps".to_string(),
        }
    }

    pub fn bitrate_text(&self) -> String {
        match self.bitrate_kbps {
            Some(value) => format!("{value:.0} кбит/с"),
            None => "— кбит/с".to_string(),
        }
    }

    pub fn size_text(&self) -> String {
        match self.size_kb {
            Some(value) => format!("{:.1} МБ", value as f32 / 1024.0),
            None => "—".to_string(),
        }
    }
}

pub enum SessionEvent {
    Stats(SessionStats),
    Log(String),
}

pub struct Session {
    pub kind: SessionKind,
    pub title: String,
    pub output: Option<PathBuf>,
    pub started: Instant,
    pub stats: SessionStats,
    pub log: VecDeque<String>,
    pub exit: Option<String>,
    child: Child,
    stdin: Option<ChildStdin>,
    rx: Receiver<SessionEvent>,
}

impl Session {
    pub fn start(plan: &CapturePlan, kind: SessionKind, title: String) -> Result<Self, String> {
        let mut cmd = ffmpeg::command(&plan.ffmpeg);
        cmd.args(&plan.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());

        let mut child = cmd.spawn().map_err(|e| {
            format!(
                "Не удалось запустить ffmpeg: {e}\nПроверьте, что {} существует.",
                plan.ffmpeg.display()
            )
        })?;

        let stdin = child.stdin.take();
        let stderr = child.stderr.take();
        let (tx, rx) = channel();

        if let Some(stderr) = stderr {
            let tx = tx.clone();
            std::thread::spawn(move || {
                let mut reader = BufReader::new(stderr);
                let mut chunk = [0u8; 8192];
                let mut line: Vec<u8> = Vec::with_capacity(256);
                loop {
                    let read = match reader.read(&mut chunk) {
                        Ok(0) => break,
                        Ok(read) => read,
                        Err(_) => break,
                    };
                    for &byte in &chunk[..read] {
                        if byte == b'\r' || byte == b'\n' {
                            emit(&line, &tx);
                            line.clear();
                        } else if line.len() < 8192 {
                            line.push(byte);
                        } else {
                            line.clear();
                        }
                    }
                }
                emit(&line, &tx);
            });
        }

        Ok(Self {
            kind,
            title,
            output: plan.output.clone(),
            started: Instant::now(),
            stats: SessionStats::default(),
            log: VecDeque::new(),
            exit: None,
            child,
            stdin,
            rx,
        })
    }

    pub fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }

    pub fn poll(&mut self) {
        while let Ok(event) = self.rx.try_recv() {
            match event {
                SessionEvent::Stats(stats) => {
                    let dropped = stats.dropped;
                    let frame = stats.frame;
                    let mut merged = stats;
                    merged.dropped = dropped.max(self.stats.dropped);
                    merged.frame = frame.max(self.stats.frame);
                    self.stats = merged;
                }
                SessionEvent::Log(line) => {
                    self.log.push_back(line);
                    while self.log.len() > 400 {
                        self.log.pop_front();
                    }
                }
            }
        }
        if self.exit.is_none() {
            if let Ok(Some(status)) = self.child.try_wait() {
                self.exit = Some(describe_exit(&status));
            }
        }
    }

    pub fn is_finished(&self) -> bool {
        self.exit.is_some()
    }

    pub fn stop(&mut self) {
        if self.exit.is_some() {
            return;
        }
        if let Some(mut stdin) = self.stdin.take() {
            let _ = stdin.write_all(b"q");
            let _ = stdin.flush();
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            match self.child.try_wait() {
                Ok(Some(status)) => {
                    self.exit = Some(describe_exit(&status));
                    break;
                }
                Ok(None) => {
                    if Instant::now() >= deadline {
                        let _ = self.child.kill();
                        let _ = self.child.wait();
                        self.exit = Some("Остановлено принудительно".to_string());
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(80));
                }
                Err(err) => {
                    self.exit = Some(format!("Ошибка ожидания ffmpeg: {err}"));
                    break;
                }
            }
        }
    }

    pub fn last_log(&self, limit: usize) -> String {
        let skip = self.log.len().saturating_sub(limit);
        self.log
            .iter()
            .skip(skip)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if self.exit.is_none() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

fn emit(line: &[u8], tx: &Sender<SessionEvent>) {
    let text = String::from_utf8_lossy(line).trim().to_string();
    if text.is_empty() {
        return;
    }
    match parse_stats(&text) {
        Some(stats) => {
            let _ = tx.send(SessionEvent::Stats(stats));
        }
        None => {
            let _ = tx.send(SessionEvent::Log(text));
        }
    }
}

fn describe_exit(status: &std::process::ExitStatus) -> String {
    if status.success() {
        "ffmpeg завершил работу".to_string()
    } else {
        match status.code() {
            Some(code) => format!("ffmpeg завершился с кодом {code}"),
            None => "ffmpeg аварийно завершился".to_string(),
        }
    }
}

fn field<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let start = line.find(key)? + key.len();
    let rest = line[start..].trim_start();
    let end = rest.find(|c: char| c.is_whitespace()).unwrap_or(rest.len());
    Some(rest[..end].trim())
}

fn number(value: &str) -> Option<f32> {
    let cleaned: String = value
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
        .collect();
    if cleaned.is_empty() || cleaned == "-" || cleaned == "." {
        None
    } else {
        cleaned.parse().ok()
    }
}

pub fn parse_stats(line: &str) -> Option<SessionStats> {
    if !line.contains("time=") && !line.contains("bitrate=") {
        return None;
    }
    let mut stats = SessionStats::default();
    if let Some(value) = field(line, "fps=") {
        stats.fps = number(value);
    }
    if let Some(value) = field(line, "bitrate=") {
        stats.bitrate_kbps = number(value);
    }
    if let Some(value) = field(line, "drop=") {
        stats.dropped = number(value).unwrap_or(0.0) as u32;
    }
    if let Some(value) = field(line, "frame=") {
        stats.frame = number(value).unwrap_or(0.0) as u64;
    }
    if let Some(value) = field(line, "speed=") {
        stats.speed = number(value);
    }
    if let Some(value) = field(line, "size=") {
        stats.size_kb = number(value).map(|value| value as u64);
    }
    Some(stats)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ffmpeg_progress() {
        let line = "frame=  120 fps= 29.9 q=28.0 size=  5120kB time=00:00:04.01 \
                    bitrate=10485.8kbits/s speed=1.01x";
        let stats = parse_stats(line).expect("прогресс распознан");
        assert_eq!(stats.frame, 120);
        assert!((stats.fps.unwrap() - 29.9).abs() < 0.01);
        assert_eq!(stats.size_kb, Some(5120));
    }

    #[test]
    fn ignores_normal_logs() {
        assert!(parse_stats("Press [q] to stop, [?] for help").is_none());
        assert!(parse_stats("Output #0, mp4, to 'zrecorder_1.mp4':").is_none());
    }
}
