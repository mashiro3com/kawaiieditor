//! キーバインド。既定の割り当てを持ち、keybindings.json で上書きできる。
//! 上書きは「利用者のキー → コマンドの既定のキー」に置き換えて、既存の処理に流す方式。
use serde::Deserialize;
use std::collections::{HashMap, HashSet};

/// (コマンド名, 既定のキー)
pub const DEFAULTS: &[(&str, &str)] = &[
    ("editor.undo", "ctrl+z"),
    ("editor.redo", "ctrl+y"),
    ("editor.selectAll", "ctrl+a"),
    ("editor.find", "ctrl+f"),
    ("editor.replace", "ctrl+h"),
    ("editor.deleteLine", "ctrl+shift+k"),
    ("editor.moveLinesUp", "alt+up"),
    ("editor.moveLinesDown", "alt+down"),
    ("editor.copyLinesUp", "alt+shift+up"),
    ("editor.copyLinesDown", "alt+shift+down"),
    ("editor.toggleComment", "ctrl+/"),
    ("editor.indent", "ctrl+]"),
    ("editor.outdent", "ctrl+["),
    ("editor.addNextOccurrence", "ctrl+d"),
    ("editor.selectAllOccurrences", "ctrl+shift+l"),
    ("editor.addCursorAbove", "ctrl+alt+up"),
    ("editor.addCursorBelow", "ctrl+alt+down"),
    ("editor.save", "ctrl+s"),
    ("editor.gotoDefinition", "f12"),
    ("editor.findReferences", "shift+f12"),
    ("editor.rename", "f2"),
    ("editor.hover", "ctrl+q"),
    ("editor.triggerSuggest", "ctrl+i"),
    ("editor.format", "alt+shift+f"),
    ("workbench.quickOpen", "ctrl+p"),
    ("workbench.toggleSidebar", "ctrl+b"),
    ("workbench.closeTab", "ctrl+w"),
    ("workbench.nextTab", "ctrl+tab"),
    ("workbench.prevTab", "ctrl+shift+tab"),
    ("workbench.openFile", "ctrl+o"),
    ("workbench.openFolder", "ctrl+alt+o"),
    ("workbench.findInFiles", "ctrl+shift+f"),
    ("workbench.togglePanel", "ctrl+j"),
    ("workbench.toggleTerminal", "ctrl+`"),
    ("workbench.openSettings", "ctrl+,"),
    ("view.zoomIn", "ctrl+="),
    ("view.zoomOut", "ctrl+-"),
    ("view.zoomReset", "ctrl+0"),
];

/// "Ctrl+Shift+K" → "ctrl+shift+k" (修飾キーは ctrl, alt, shift の順)
pub fn normalize(key: &str) -> String {
    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    let mut main = String::new();
    for part in key.split('+') {
        let p = part.trim().to_lowercase();
        match p.as_str() {
            "ctrl" | "control" => ctrl = true,
            "alt" | "option" => alt = true,
            "shift" => shift = true,
            "" => {
                // "ctrl++" のように + 自体がキーのとき
                main = "+".into();
            }
            other => main = other.to_string(),
        }
    }
    let mut out = String::new();
    if ctrl {
        out.push_str("ctrl+");
    }
    if alt {
        out.push_str("alt+");
    }
    if shift {
        out.push_str("shift+");
    }
    out.push_str(&main);
    out
}

pub fn default_key(command: &str) -> Option<&'static str> {
    DEFAULTS.iter().find(|(c, _)| *c == command).map(|(_, k)| *k)
}

#[derive(Deserialize)]
struct JBinding {
    key: String,
    command: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Translate {
    /// そのまま処理する
    Pass,
    /// このキーを押したことにして処理する
    To(String),
    /// 無効にされたキー。何もしない
    Block,
}

#[derive(Default, Debug)]
pub struct Keymap {
    remap: HashMap<String, String>,
    blocked: HashSet<String>,
}

impl Keymap {
    /// keybindings.json を読む。`[{ "key": "ctrl+shift+k", "command": "editor.deleteLine" }]`。
    /// コマンド名の先頭に `-` を付けると、そのコマンドの既定のキーを無効にする
    pub fn parse(json: &str) -> Result<Keymap, String> {
        let list: Vec<JBinding> = serde_json::from_str(json).map_err(|e| e.to_string())?;
        let mut km = Keymap::default();
        let mut rebound: HashSet<&str> = HashSet::new();
        for b in &list {
            if let Some(cmd) = b.command.strip_prefix('-') {
                if let Some(k) = default_key(cmd) {
                    km.blocked.insert(normalize(k));
                }
                continue;
            }
            let Some(def) = default_key(&b.command) else { return Err(format!("不明なコマンド: {}", b.command)) };
            km.remap.insert(normalize(&b.key), normalize(def));
            rebound.insert(b.command.as_str());
        }
        // 別のキーに割り当て直したコマンドの、元のキーは無効にする
        for c in rebound {
            if let Some(k) = default_key(c) {
                km.blocked.insert(normalize(k));
            }
        }
        // 利用者が (別のコマンドに) 使っているキーは、ブロックの対象から外す
        for k in km.remap.keys().cloned().collect::<Vec<_>>() {
            km.blocked.remove(&k);
        }
        Ok(km)
    }

    pub fn load() -> (Keymap, Option<String>) {
        match std::fs::read_to_string(crate::paths::keybindings_file()) {
            Ok(t) => match Keymap::parse(&t) {
                Ok(k) => (k, None),
                Err(e) => (Keymap::default(), Some(e)),
            },
            Err(_) => (Keymap::default(), None),
        }
    }

    pub fn translate(&self, key: &str) -> Translate {
        let k = normalize(key);
        if let Some(to) = self.remap.get(&k) {
            return if *to == k { Translate::Pass } else { Translate::To(to.clone()) };
        }
        if self.blocked.contains(&k) {
            return Translate::Block;
        }
        Translate::Pass
    }

    pub fn is_empty(&self) -> bool {
        self.remap.is_empty() && self.blocked.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes() {
        assert_eq!(normalize("Ctrl+Shift+K"), "ctrl+shift+k");
        assert_eq!(normalize("shift+alt+down"), "alt+shift+down");
        assert_eq!(normalize("ctrl++"), "ctrl++");
    }

    #[test]
    fn remap_and_block() {
        let km = Keymap::parse(r#"[{"key":"ctrl+shift+d","command":"editor.copyLinesDown"},{"key":"ctrl+9","command":"-view.zoomReset"}]"#).unwrap();
        assert_eq!(km.translate("ctrl+shift+d"), Translate::To("alt+shift+down".into()));
        // 割り当て直したコマンドの元のキーは無効
        assert_eq!(km.translate("alt+shift+down"), Translate::Block);
        // "-" は既定のキーを無効にする
        assert_eq!(km.translate("ctrl+0"), Translate::Block);
        assert_eq!(km.translate("ctrl+s"), Translate::Pass);
    }

    #[test]
    fn unknown_command_is_error() {
        assert!(Keymap::parse(r#"[{"key":"ctrl+1","command":"nope.nothing"}]"#).is_err());
        assert!(Keymap::parse("{ broken").is_err());
    }

    #[test]
    fn swapping_keys_works() {
        let km = Keymap::parse(r#"[{"key":"ctrl+b","command":"workbench.quickOpen"},{"key":"ctrl+p","command":"workbench.toggleSidebar"}]"#).unwrap();
        assert_eq!(km.translate("ctrl+b"), Translate::To("ctrl+p".into()));
        assert_eq!(km.translate("ctrl+p"), Translate::To("ctrl+b".into()));
    }
}
