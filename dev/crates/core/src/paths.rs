//! 保存場所。
use std::path::PathBuf;

/// 旧名 (kawaiieditor) のフォルダーがあって、新名 (kawaiicodeeditor) が無ければ、引き継ぐ
fn app_dir(env: &str, key: &str) -> Option<PathBuf> {
    if let Some(p) = std::env::var_os(key) {
        return Some(PathBuf::from(p));
    }
    let base = PathBuf::from(std::env::var_os(env)?);
    let (new, old) = (base.join("kawaiicodeeditor"), base.join("kawaiieditor"));
    if !new.exists() && old.is_dir() {
        let _ = std::fs::rename(&old, &new);
    }
    Some(new)
}

/// 設定 (%APPDATA%\kawaiicodeeditor)
pub fn config_dir() -> PathBuf {
    app_dir("APPDATA", "KE_CONFIG_DIR").unwrap_or_else(|| PathBuf::from("."))
}

/// セッション・バックアップ・ログ (%LOCALAPPDATA%\kawaiicodeeditor)
pub fn data_dir() -> PathBuf {
    app_dir("LOCALAPPDATA", "KE_DATA_DIR").unwrap_or_else(|| PathBuf::from("."))
}

pub fn config_file() -> PathBuf {
    config_dir().join("config.toml")
}

pub fn themes_dir() -> PathBuf {
    config_dir().join("themes")
}

pub fn keybindings_file() -> PathBuf {
    config_dir().join("keybindings.json")
}

pub fn session_file() -> PathBuf {
    data_dir().join("session.json")
}

pub fn backup_dir() -> PathBuf {
    data_dir().join("backup")
}
