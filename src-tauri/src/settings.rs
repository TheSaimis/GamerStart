use serde::{Deserialize, Serialize};
use std::fs;
use tauri::{AppHandle, Manager};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    /// e.g. `ctrl+alt+g` (global-hotkey string format)
    pub toggle_hotkey: String,
    /// Panel opacity 0.25–1.0 (UI applies via CSS)
    pub panel_opacity: f64,
    pub click_through: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            toggle_hotkey: "ctrl+alt+g".to_string(),
            panel_opacity: 0.92,
            click_through: false,
        }
    }
}

pub fn path(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    let dir = app.path().app_config_dir().map_err(|e| e.to_string())?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir.join("gamerstart-settings.json"))
}

pub fn load(app: &AppHandle) -> AppSettings {
    let Ok(p) = path(app) else {
        return AppSettings::default();
    };
    fs::read_to_string(&p)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save(app: &AppHandle, s: &AppSettings) -> Result<(), String> {
    let p = path(app)?;
    let json = serde_json::to_string_pretty(s).map_err(|e| e.to_string())?;
    fs::write(&p, json).map_err(|e| e.to_string())
}
