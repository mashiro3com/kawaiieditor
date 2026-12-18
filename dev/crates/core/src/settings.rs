//! 設定 (config.toml)。省略した項目は既定値になる。
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct EditorSettings {
    pub font_size: f32,
    pub tab_size: usize,
    pub insert_spaces: bool,
    /// 右側のミニマップ (コードの縮小表示)
    pub minimap: bool,
    /// 拡大率 (Ctrl+= / Ctrl+-)
    pub zoom: f32,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct FilesSettings {
    /// "off" | "delay" (編集が止まって一定時間後に保存)
    pub auto_save: String,
    pub auto_save_delay_ms: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct WindowSettings {
    /// 右下のキャラクターを表示する
    pub character: bool,
    /// ファイルを開いているときのキャラクターの濃さ (0.0〜1.0)
    pub character_opacity: f32,
    /// ファイルを開いていないスタート画面でのキャラクターの濃さ (0.0〜1.0)
    pub character_opacity_start: f32,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct ThemeSettings {
    /// "dark" | "light" | "system"
    pub mode: String,
    /// "pink" | "blue" | "green" | "custom"
    pub accent: String,
    /// accent = "custom" のとき、themes フォルダーのファイル名 (拡張子なし)
    pub custom: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct PackagesSettings {
    /// 言語パッケージ (JavaScript 系) を入れる道具: "auto" (bun があれば bun、なければ npm) | "bun" | "npm"
    pub js_tool: String,
}

impl Default for PackagesSettings {
    fn default() -> Self {
        PackagesSettings { js_tool: "auto".into() }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct TerminalSettings {
    /// 起動するシェル: "auto" または、シェルの id ("pwsh" | "powershell" | "cmd" | "git-bash" | "wsl" | ...)
    pub shell: String,
}

impl Default for TerminalSettings {
    fn default() -> Self {
        TerminalSettings { shell: "auto".into() }
    }
}


#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct ChatSettings {
    /// チャットのエージェントに許す操作: "edit" (ファイルの編集まで確認なし) | "full" (コマンド実行も含め、すべて確認なし)
    pub permission: String,
}

impl Default for ChatSettings {
    fn default() -> Self {
        ChatSettings { permission: "edit".into() }
    }
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct DiscordSettings {
    /// Discord のアクティビティ (今開いているファイルの表示) を出す
    pub enabled: bool,
    /// Discord Developer Portal のアプリケーション ID (空なら、組み込みの ID)
    pub client_id: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// 表示言語: "auto" (Windows の表示言語に合わせる) または言語コード (en ja zh zh-tw ko de fr it es)
    pub language: String,
    pub editor: EditorSettings,
    pub files: FilesSettings,
    pub window: WindowSettings,
    pub theme: ThemeSettings,
    pub packages: PackagesSettings,
    pub terminal: TerminalSettings,
    pub discord: DiscordSettings,
    pub chat: ChatSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            language: "auto".into(),
            editor: EditorSettings::default(),
            files: FilesSettings::default(),
            window: WindowSettings::default(),
            theme: ThemeSettings::default(),
            packages: PackagesSettings::default(),
            terminal: TerminalSettings::default(),
            discord: DiscordSettings::default(),
            chat: ChatSettings::default(),
        }
    }
}

impl Default for EditorSettings {
    fn default() -> Self {
        EditorSettings { font_size: 14.0, tab_size: 4, insert_spaces: true, minimap: true, zoom: 1.0 }
    }
}
impl Default for FilesSettings {
    fn default() -> Self {
        FilesSettings { auto_save: "off".into(), auto_save_delay_ms: 1000 }
    }
}
impl Default for WindowSettings {
    fn default() -> Self {
        WindowSettings { character: true, character_opacity: 0.11, character_opacity_start: 0.55 }
    }
}
impl Default for ThemeSettings {
    fn default() -> Self {
        ThemeSettings { mode: "dark".into(), accent: "pink".into(), custom: String::new() }
    }
}

impl Settings {
    /// 文字列から読む。壊れていたら既定値とエラー内容を返す
    pub fn parse(text: &str) -> (Settings, Option<String>) {
        match toml::from_str::<Settings>(text) {
            Ok(mut s) => {
                s.sanitize();
                (s, None)
            }
            Err(e) => (Settings::default(), Some(e.to_string())),
        }
    }

    /// 範囲外の値を直す
    pub fn sanitize(&mut self) {
        self.editor.font_size = self.editor.font_size.clamp(8.0, 48.0);
        self.editor.tab_size = self.editor.tab_size.clamp(1, 16);
        self.editor.zoom = self.editor.zoom.clamp(0.5, 3.0);
        self.window.character_opacity = self.window.character_opacity.clamp(0.0, 1.0);
        self.window.character_opacity_start = self.window.character_opacity_start.clamp(0.0, 1.0);
        if !matches!(self.files.auto_save.as_str(), "off" | "delay") {
            self.files.auto_save = "off".into();
        }
        if !matches!(self.theme.mode.as_str(), "dark" | "light" | "system") {
            self.theme.mode = "dark".into();
        }
        if !matches!(self.packages.js_tool.as_str(), "auto" | "bun" | "npm") {
            self.packages.js_tool = "auto".into();
        }
        if !matches!(self.theme.accent.as_str(), "pink" | "blue" | "green" | "custom") {
            self.theme.accent = "pink".into();
        }
        self.files.auto_save_delay_ms = self.files.auto_save_delay_ms.clamp(200, 60_000);
if self.language != "auto" && crate::i18n::Lang::from_code(&self.language).is_none() {            self.language = "auto".into();        }
        if !matches!(self.chat.permission.as_str(), "edit" | "full") {
            self.chat.permission = "edit".into();
        }
    }

    pub fn to_toml(&self) -> String {
        toml::to_string_pretty(self).unwrap_or_default()
    }

    /// 設定ファイルを読む (無ければ既定値)
    pub fn load() -> (Settings, Option<String>) {
        match std::fs::read_to_string(crate::paths::config_file()) {
            Ok(t) => Settings::parse(&t),
            Err(_) => (Settings::default(), None),
        }
    }

    pub fn save(&self) -> std::io::Result<()> {
        let p = crate::paths::config_file();
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d)?;
        }
        let tmp = p.with_extension("toml.tmp");
        std::fs::write(&tmp, self.to_toml())?;
        std::fs::rename(tmp, p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn omitted_keys_use_defaults() {
        let (s, err) = Settings::parse("[editor]\nfont_size = 16.0\n");
        assert!(err.is_none());
        assert_eq!(s.editor.font_size, 16.0);
        assert_eq!(s.editor.tab_size, 4);
        assert_eq!(s.theme.accent, "pink");
    }

    #[test]
    fn broken_toml_falls_back() {
        let (s, err) = Settings::parse("[editor\nfont_size = ");
        assert!(err.is_some());
        assert_eq!(s, Settings::default());
    }

    #[test]
    fn out_of_range_is_fixed() {
        let (s, _) = Settings::parse("[editor]\nfont_size = 500.0\ntab_size = 0\n[theme]\nmode = \"purple\"\n");
        assert_eq!((s.editor.font_size, s.editor.tab_size, s.theme.mode.as_str()), (48.0, 1, "dark"));
    }

    #[test]
    fn roundtrip() {
        let mut s = Settings::default();
        s.theme.mode = "light".into();
        s.editor.tab_size = 2;
        let (back, _) = Settings::parse(&s.to_toml());
        assert_eq!(back, s);
    }
}
