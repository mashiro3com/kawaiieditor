//! テーマ (配色)。ダーク / ライト × ピンク / 青 / 緑、またはカスタム JSON。
use crate::settings::ThemeSettings;
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Clone, Debug)]
pub struct Palette {
    pub dark: bool,
    pub accent: u32,
    pub accent_fg: u32,
    pub background: u32,
    pub surface: u32,
    pub text: u32,
    pub text_muted: u32,
    pub border: u32,
    pub editor_bg: u32,
    /// 選択範囲の色 (RRGGBBAA)
    pub selection: u32,
    pub line_highlight: u32,
    pub cursor: u32,
    /// 行番号などの控えめな文字
    pub gutter: u32,
    /// 構文ハイライトの色 (分類名 → RRGGBB)
    pub syntax: HashMap<String, u32>,
}

const CATEGORIES: [&str; 12] = ["keyword", "string", "comment", "function", "type", "number", "constant", "property", "operator", "punctuation", "escape", "builtin"];

/// ハイライトの種類 (tree-sitter の名前) → 色の分類
pub fn category(scope: &str) -> &'static str {
    match scope {
        "comment" => "comment",
        "keyword" | "tag" | "label" => "keyword",
        "string" | "text.literal" => "string",
        "string.special" | "escape" | "text.uri" => "escape",
        "number" | "boolean" => "number",
        "constant" | "constant.builtin" => "constant",
        "function" | "function.builtin" | "text.title" | "text.reference" => "function",
        "type" | "type.builtin" | "constructor" | "attribute" => "type",
        "property" | "variable.parameter" => "property",
        "operator" => "operator",
        "variable.builtin" => "builtin",
        "punctuation" | "punctuation.bracket" | "punctuation.delimiter" => "punctuation",
        _ => "",
    }
}

impl Palette {
    /// 構文ハイライトの色。分類が無ければ本文の色
    pub fn syntax_color(&self, scope: &str) -> u32 {
        self.syntax.get(category(scope)).copied().unwrap_or(self.text)
    }

    pub fn builtin(dark: bool, accent: &str) -> Palette {
        let acc = match (accent, dark) {
            ("blue", true) => 0x6CB0FF,
            ("blue", false) => 0x1C6FD6,
            ("green", true) => 0x69DB7C,
            ("green", false) => 0x237A35,
            (_, true) => 0xF783AC,
            (_, false) => 0xD6336C,
        };
        let syntax: [(&str, u32, u32); 12] = [
            // (分類, ダーク, ライト)
            ("keyword", acc, 0xC2255C),
            ("string", 0x8CE99A, 0x2B8A3E),
            ("comment", 0x7F7479, 0x868E96),
            ("function", 0x74C0FC, 0x1C6FD6),
            ("type", 0xFFC078, 0xE8590C),
            ("number", 0xD0BFFF, 0x7048E8),
            ("constant", 0xD0BFFF, 0x7048E8),
            ("property", 0x99E9F2, 0x0B7285),
            ("operator", 0xFFA8C5, 0xD6336C),
            ("punctuation", 0xA89DA2, 0x868E96),
            ("escape", 0xFFD43B, 0xE67700),
            ("builtin", 0xFF8787, 0xE03131),
        ];
        let syntax = syntax.iter().map(|(k, d, l)| (k.to_string(), if dark { *d } else { *l })).collect();
        if dark {
            Palette {
                dark,
                accent: acc,
                accent_fg: 0x1A1014,
                background: 0x0A0809,
                surface: 0x110D0F,
                text: 0xF1ECEE,
                text_muted: 0xA89DA2,
                border: 0x2B2126,
                editor_bg: 0x0D0A0B,
                selection: (acc << 8) | 0x55,
                line_highlight: 0x15101200,
                cursor: acc,
                gutter: 0x7A6F75,
                syntax,
            }
        } else {
            Palette {
                dark,
                accent: acc,
                accent_fg: 0xFFFFFF,
                background: 0xFFFAFC,
                surface: 0xFFF0F6,
                text: 0x212529,
                text_muted: 0x6C757D,
                border: 0xF1D5E0,
                editor_bg: 0xFFFFFF,
                selection: (acc << 8) | 0x44,
                line_highlight: 0xFFF5F900,
                cursor: acc,
                gutter: 0xADB5BD,
                syntax,
            }
        }
    }
}

/// "#RRGGBB" または "#RRGGBBAA" → (RGB, アルファ)
pub fn parse_color(s: &str) -> Option<(u32, Option<u8>)> {
    let h = s.trim().strip_prefix('#')?;
    match h.len() {
        6 => Some((u32::from_str_radix(h, 16).ok()?, None)),
        8 => {
            let v = u32::from_str_radix(h, 16).ok()?;
            Some((v >> 8, Some((v & 0xFF) as u8)))
        }
        _ => None,
    }
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct JEditor {
    background: Option<String>,
    selection: Option<String>,
    line_highlight: Option<String>,
    cursor: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct JPalette {
    accent: Option<String>,
    accent_foreground: Option<String>,
    background: Option<String>,
    surface: Option<String>,
    text: Option<String>,
    text_muted: Option<String>,
    border: Option<String>,
    editor: JEditor,
    syntax: HashMap<String, String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct JTheme {
    name: String,
    light: JPalette,
    dark: JPalette,
}

/// カスタム JSON を読む。省略した色は既定のテーマの値。不正な JSON はエラー
pub fn parse_custom(json: &str, dark: bool) -> Result<(String, Palette), String> {
    let t: JTheme = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let j = if dark { t.dark } else { t.light };
    let mut p = Palette::builtin(dark, "pink");
    let mut set = |dst: &mut u32, v: &Option<String>| {
        if let Some((c, _)) = v.as_deref().and_then(parse_color) {
            *dst = c;
        }
    };
    set(&mut p.accent, &j.accent);
    set(&mut p.accent_fg, &j.accent_foreground);
    set(&mut p.background, &j.background);
    set(&mut p.surface, &j.surface);
    set(&mut p.text, &j.text);
    set(&mut p.text_muted, &j.text_muted);
    set(&mut p.border, &j.border);
    set(&mut p.editor_bg, &j.editor.background);
    set(&mut p.cursor, &j.editor.cursor);
    // アクセントを変えたら、選択・カーソル・キーワードも追従 (個別指定があればそちらを優先)
    p.cursor = if j.editor.cursor.is_some() { p.cursor } else { p.accent };
    p.selection = match j.editor.selection.as_deref().and_then(parse_color) {
        Some((c, a)) => (c << 8) | a.unwrap_or(0x55) as u32,
        None => (p.accent << 8) | if dark { 0x55 } else { 0x44 },
    };
    if let Some((c, _)) = j.editor.line_highlight.as_deref().and_then(parse_color) {
        p.line_highlight = c << 8;
    }
    if j.accent.is_some() {
        p.syntax.insert("keyword".into(), p.accent);
    }
    for k in CATEGORIES {
        if let Some((c, _)) = j.syntax.get(k).map(|s| s.as_str()).and_then(parse_color) {
            p.syntax.insert(k.to_string(), c);
        }
    }
    Ok((if t.name.is_empty() { "custom".into() } else { t.name }, p))
}

/// themes フォルダーにあるカスタムテーマの名前 (ファイル名から拡張子を除いたもの)
pub fn list_custom() -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(crate::paths::themes_dir())
        .map(|rd| rd.flatten().filter_map(|e| e.path().extension().is_some_and(|x| x == "json").then(|| e.path().file_stem().map(|s| s.to_string_lossy().to_string())).flatten()).collect())
        .unwrap_or_default();
    v.sort();
    v
}

/// Windows のアプリのテーマがダークか (取れなければ true)
pub fn system_is_dark() -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let out = std::process::Command::new("reg")
            .args(["query", r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "/v", "AppsUseLightTheme"])
            .creation_flags(0x0800_0000)
            .output();
        if let Ok(o) = out {
            let s = String::from_utf8_lossy(&o.stdout);
            if let Some(line) = s.lines().find(|l| l.contains("AppsUseLightTheme")) {
                return line.trim_end().ends_with("0x0");
            }
        }
    }
    true
}

/// 設定からパレットを決める。カスタムが読めないときは、組み込みのテーマとエラー内容を返す
pub fn resolve(t: &ThemeSettings, system_dark: bool) -> (Palette, Option<String>) {
    let dark = match t.mode.as_str() {
        "light" => false,
        "system" => system_dark,
        _ => true,
    };
    if t.accent == "custom" && !t.custom.is_empty() {
        let path = crate::paths::themes_dir().join(format!("{}.json", t.custom));
        return match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|s| parse_custom(&s, dark)) {
            Ok((_, p)) => (p, None),
            Err(e) => (Palette::builtin(dark, "pink"), Some(format!("テーマ「{}」を読めません: {e}", t.custom))),
        };
    }
    (Palette::builtin(dark, &t.accent), None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors() {
        assert_eq!(parse_color("#D6336C"), Some((0xD6336C, None)));
        assert_eq!(parse_color("#D6336C80"), Some((0xD6336C, Some(0x80))));
        assert_eq!(parse_color("D6336C"), None);
        assert_eq!(parse_color("#12"), None);
    }

    #[test]
    fn builtin_accents_differ() {
        assert_ne!(Palette::builtin(true, "pink").accent, Palette::builtin(true, "blue").accent);
        assert_ne!(Palette::builtin(true, "pink").background, Palette::builtin(false, "pink").background);
    }

    #[test]
    fn custom_overrides_and_defaults() {
        let json = r##"{"name":"Sakura","version":1,"dark":{"accent":"#112233","background":"#000000","syntax":{"string":"#AABBCC"},"editor":{"selection":"#FF000080"}}}"##;
        let (name, p) = parse_custom(json, true).unwrap();
        assert_eq!(name, "Sakura");
        assert_eq!(p.accent, 0x112233);
        assert_eq!(p.background, 0);
        assert_eq!(p.syntax["string"], 0xAABBCC);
        assert_eq!(p.selection, 0xFF000080);
        assert_eq!(p.text, Palette::builtin(true, "pink").text); // 省略 → 既定
        assert_eq!(p.syntax["keyword"], 0x112233); // アクセントに追従
        assert!(parse_custom("{ not json", true).is_err());
    }

    #[test]
    fn scope_categories() {
        let p = Palette::builtin(true, "pink");
        assert_eq!(p.syntax_color("comment"), p.syntax["comment"]);
        assert_eq!(p.syntax_color("function.builtin"), p.syntax["function"]);
        assert_eq!(p.syntax_color("variable"), p.text);
    }
}
