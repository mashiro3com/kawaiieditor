//! セッション (開いていたフォルダー・タブ・カーソル位置) と、未保存の内容の退避 (ホットエグジット)。
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct TabState {
    pub path: String,
    pub line: usize,
    pub col: usize,
    /// 画面の先頭に出ている行
    pub top_line: usize,
    /// 未保存の内容の退避ファイル名 (backup フォルダー内)
    pub backup: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Session {
    pub folder: Option<String>,
    pub tabs: Vec<TabState>,
    pub active: usize,
    pub sidebar: bool,
    pub window_size: Option<(f32, f32)>,
}

impl Session {
    pub fn load() -> Option<Session> {
        let t = std::fs::read_to_string(crate::paths::session_file()).ok()?;
        serde_json::from_str(&t).ok()
    }

    pub fn save(&self) -> std::io::Result<()> {
        let p = crate::paths::session_file();
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d)?;
        }
        let tmp = p.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(self).unwrap_or_default())?;
        std::fs::rename(tmp, p)
    }
}

/// パスから退避ファイル名を作る (同じパスには同じ名前)
pub fn backup_name(path: &Path) -> String {
    // FNV-1a
    let mut h: u64 = 0xcbf29ce484222325;
    for b in path.to_string_lossy().to_lowercase().bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}.bak")
}

pub fn write_backup(path: &Path, text: &str) -> std::io::Result<String> {
    let dir = crate::paths::backup_dir();
    std::fs::create_dir_all(&dir)?;
    let name = backup_name(path);
    std::fs::write(dir.join(&name), text)?;
    Ok(name)
}

pub fn read_backup(name: &str) -> Option<String> {
    std::fs::read_to_string(crate::paths::backup_dir().join(name)).ok()
}

pub fn remove_backup(name: &str) {
    let _ = std::fs::remove_file(crate::paths::backup_dir().join(name));
}

/// 使われていない退避ファイルを消す
pub fn prune_backups(keep: &[String]) {
    if let Ok(rd) = std::fs::read_dir(crate::paths::backup_dir()) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if !keep.contains(&n) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
}

pub fn path_of(t: &TabState) -> PathBuf {
    PathBuf::from(&t.path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_name_is_stable() {
        assert_eq!(backup_name(Path::new(r"C:\A\b.txt")), backup_name(Path::new(r"c:\a\B.TXT")));
        assert_ne!(backup_name(Path::new("a")), backup_name(Path::new("b")));
    }

    #[test]
    fn session_roundtrip_with_missing_fields() {
        let s: Session = serde_json::from_str(r#"{"folder":"C:\\x","tabs":[{"path":"a.rs","line":3}]}"#).unwrap();
        assert_eq!(s.tabs[0].line, 3);
        assert_eq!(s.tabs[0].col, 0);
        assert!(s.tabs[0].backup.is_none());
    }
}
