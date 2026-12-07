//! Чтение и запись config.json в профиль пользователя.

use std::fs;
use std::path::PathBuf;

use crate::model::Config;

pub fn config_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("ZAPL Recorder")
}

pub fn config_path() -> PathBuf {
    config_dir().join("config.json")
}

pub fn load() -> Config {
    let path = config_path();
    let mut cfg = match fs::read_to_string(&path) {
        Ok(text) => match serde_json::from_str::<Config>(&text) {
            Ok(cfg) => cfg,
            Err(err) => {
                eprintln!("Конфиг повреждён ({err}); беру настройки по умолчанию");
                let backup = path.with_extension("json.bad");
                let _ = fs::rename(&path, backup);
                Config::default()
            }
        },
        Err(_) => Config::default(),
    };
    cfg.normalize();
    cfg
}

pub fn save(cfg: &Config) -> Result<PathBuf, String> {
    let dir = config_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("Не удалось создать {}: {e}", dir.display()))?;
    let path = config_path();
    let text = serde_json::to_string_pretty(cfg).map_err(|e| format!("JSON: {e}"))?;
    fs::write(&path, text).map_err(|e| format!("Не удалось записать {}: {e}", path.display()))?;
    Ok(path)
}
