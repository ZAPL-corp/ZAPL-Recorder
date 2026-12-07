//! Всё, что связано с ffmpeg: захват, кодирование, стрим и предпросмотр.

pub mod ffmpeg;
pub mod graph;
pub mod preview;
pub mod session;

pub use graph::{
    build_preview, build_record, next_record_path, CapturePlan, Destination, PlanInput,
};
pub use preview::{Preview, PreviewFrame};
pub use session::{Session, SessionKind, SessionStats};

use std::path::Path;
use std::process::Command;

fn detached(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
}

pub fn open_folder(path: &Path) -> Result<(), String> {
    if !path.exists() {
        std::fs::create_dir_all(path)
            .map_err(|e| format!("Не удалось создать {}: {e}", path.display()))?;
    }
    #[cfg(windows)]
    {
        let mut command = Command::new("cmd");
        command.args(["/C", "start", "", &path.to_string_lossy()]);
        detached(&mut command);
        command
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Не удалось открыть папку: {e}"))
    }
    #[cfg(not(windows))]
    {
        Command::new("xdg-open")
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Не удалось открыть папку: {e}"))
    }
}

pub fn open_url(url: &str) -> Result<(), String> {
    let url = url.trim();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err("Адрес должен начинаться с http:// или https://".to_string());
    }
    #[cfg(windows)]
    {
        let mut command = Command::new("cmd");
        command.args(["/C", "start", "", url]);
        detached(&mut command);
        command
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Не удалось открыть браузер: {e}"))
    }
    #[cfg(not(windows))]
    {
        Command::new("xdg-open")
            .arg(url)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Не удалось открыть браузер: {e}"))
    }
}
