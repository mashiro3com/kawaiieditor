//! 構文ハイライト (tree-sitter)。UI 非依存。
use std::collections::HashMap;
use std::path::Path;
use tree_sitter_highlight::{HighlightConfiguration, HighlightEvent, Highlighter as TsHighlighter};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Lang {
    Rust,
    Json,
    Toml,
    Python,
    JavaScript,
    TypeScript,
    Tsx,
    Css,
    Html,
    Bash,
    Yaml,
    C,
    Cpp,
    Go,
    Markdown,
}

impl Lang {
    pub fn name(self) -> &'static str {
        match self {
            Lang::Rust => "Rust",
            Lang::Json => "JSON",
            Lang::Toml => "TOML",
            Lang::Python => "Python",
            Lang::JavaScript => "JavaScript",
            Lang::TypeScript => "TypeScript",
            Lang::Tsx => "TypeScript React",
            Lang::Css => "CSS",
            Lang::Html => "HTML",
            Lang::Bash => "Shell",
            Lang::Yaml => "YAML",
            Lang::C => "C",
            Lang::Cpp => "C++",
            Lang::Go => "Go",
            Lang::Markdown => "Markdown",
        }
    }
}

/// 拡張子・ファイル名から言語を判定する
pub fn detect(path: &Path) -> Option<Lang> {
    let name = path.file_name()?.to_str()?.to_ascii_lowercase();
    if matches!(name.as_str(), "cargo.lock" | "pipfile") {
        return Some(Lang::Toml);
    }
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "rs" => Lang::Rust,
        "json" | "jsonc" => Lang::Json,
        "toml" => Lang::Toml,
        "py" | "pyw" => Lang::Python,
        "js" | "mjs" | "cjs" | "jsx" => Lang::JavaScript,
        "ts" | "mts" | "cts" => Lang::TypeScript,
        "tsx" => Lang::Tsx,
        "css" => Lang::Css,
        "html" | "htm" | "svg" | "xml" => Lang::Html,
        "sh" | "bash" | "zsh" => Lang::Bash,
        "yaml" | "yml" => Lang::Yaml,
        "c" | "h" => Lang::C,
        "cpp" | "cc" | "cxx" | "hpp" | "hh" | "hxx" => Lang::Cpp,
        "go" => Lang::Go,
        "md" | "markdown" => Lang::Markdown,
        _ => return None,
    })
}

/// ハイライトの種類 (テーマの `syntax` と対応)。この順番が `Span::scope` の番号
pub const SCOPES: &[&str] = &[
    "attribute",
    "boolean",
    "comment",
    "constant",
    "constant.builtin",
    "constructor",
    "escape",
    "function",
    "function.builtin",
    "keyword",
    "label",
    "number",
    "operator",
    "property",
    "punctuation",
    "punctuation.bracket",
    "punctuation.delimiter",
    "string",
    "string.special",
    "tag",
    "text.emphasis",
    "text.literal",
    "text.reference",
    "text.strong",
    "text.title",
    "text.uri",
    "type",
    "type.builtin",
    "variable",
    "variable.builtin",
    "variable.parameter",
];

/// 色を付ける範囲 (バイト位置、半開区間)
#[derive(Clone, Copy, Debug)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub scope: u8,
}

pub struct Highlighter {
    ts: TsHighlighter,
    configs: HashMap<Lang, HighlightConfiguration>,
    md_inline: Option<HighlightConfiguration>,
}

fn make(lang: tree_sitter::Language, name: &str, highlights: &str, injections: &str) -> Option<HighlightConfiguration> {
    let mut c = HighlightConfiguration::new(lang, name, highlights, injections, "").ok()?;
    c.configure(SCOPES);
    Some(c)
}

impl Highlighter {
    pub fn new() -> Self {
        Highlighter { ts: TsHighlighter::new(), configs: HashMap::new(), md_inline: None }
    }

    fn config(&mut self, lang: Lang) -> Option<&HighlightConfiguration> {
        if !self.configs.contains_key(&lang) {
            let c = match lang {
                Lang::Rust => make(tree_sitter_rust::LANGUAGE.into(), "rust", tree_sitter_rust::HIGHLIGHTS_QUERY, tree_sitter_rust::INJECTIONS_QUERY),
                Lang::Json => make(tree_sitter_json::LANGUAGE.into(), "json", tree_sitter_json::HIGHLIGHTS_QUERY, ""),
                Lang::Toml => make(tree_sitter_toml_ng::LANGUAGE.into(), "toml", tree_sitter_toml_ng::HIGHLIGHTS_QUERY, ""),
                Lang::Python => make(tree_sitter_python::LANGUAGE.into(), "python", tree_sitter_python::HIGHLIGHTS_QUERY, ""),
                Lang::JavaScript => make(tree_sitter_javascript::LANGUAGE.into(), "javascript", tree_sitter_javascript::HIGHLIGHT_QUERY, ""),
                Lang::TypeScript => make(tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(), "typescript", &format!("{}\n{}", tree_sitter_javascript::HIGHLIGHT_QUERY, tree_sitter_typescript::HIGHLIGHTS_QUERY), ""),
                Lang::Tsx => make(tree_sitter_typescript::LANGUAGE_TSX.into(), "tsx", &format!("{}\n{}\n{}", tree_sitter_javascript::HIGHLIGHT_QUERY, tree_sitter_javascript::JSX_HIGHLIGHT_QUERY, tree_sitter_typescript::HIGHLIGHTS_QUERY), ""),
                Lang::Css => make(tree_sitter_css::LANGUAGE.into(), "css", tree_sitter_css::HIGHLIGHTS_QUERY, ""),
                Lang::Html => make(tree_sitter_html::LANGUAGE.into(), "html", tree_sitter_html::HIGHLIGHTS_QUERY, ""),
                Lang::Bash => make(tree_sitter_bash::LANGUAGE.into(), "bash", tree_sitter_bash::HIGHLIGHT_QUERY, ""),
                Lang::Yaml => make(tree_sitter_yaml::LANGUAGE.into(), "yaml", tree_sitter_yaml::HIGHLIGHTS_QUERY, ""),
                Lang::C => make(tree_sitter_c::LANGUAGE.into(), "c", tree_sitter_c::HIGHLIGHT_QUERY, ""),
                Lang::Cpp => make(tree_sitter_cpp::LANGUAGE.into(), "cpp", &format!("{}\n{}", tree_sitter_c::HIGHLIGHT_QUERY, tree_sitter_cpp::HIGHLIGHT_QUERY), ""),
                Lang::Go => make(tree_sitter_go::LANGUAGE.into(), "go", tree_sitter_go::HIGHLIGHTS_QUERY, ""),
                Lang::Markdown => make(tree_sitter_md::LANGUAGE.into(), "markdown", tree_sitter_md::HIGHLIGHT_QUERY_BLOCK, tree_sitter_md::INJECTION_QUERY_BLOCK),
            }?;
            self.configs.insert(lang, c);
        }
        if lang == Lang::Markdown && self.md_inline.is_none() {
            self.md_inline = make(tree_sitter_md::INLINE_LANGUAGE.into(), "markdown_inline", tree_sitter_md::HIGHLIGHT_QUERY_INLINE, tree_sitter_md::INJECTION_QUERY_INLINE);
        }
        self.configs.get(&lang)
    }

    /// 全文をハイライトし、位置順の `Span` を返す (入れ子は内側を優先)
    pub fn highlight(&mut self, lang: Lang, source: &str) -> Vec<Span> {
        // 設定の用意 (self を借用し続けないよう、先に作る)
        if self.config(lang).is_none() {
            return vec![];
        }
        let Highlighter { ts, configs, md_inline } = self;
        let cfg = &configs[&lang];
        let inline = md_inline.as_ref();
        let events = match ts.highlight(cfg, source.as_bytes(), None, None, |name| if name == "markdown_inline" { inline } else { None }) {
            Ok(e) => e,
            Err(_) => return vec![],
        };
        let mut out: Vec<Span> = vec![];
        let mut stack: Vec<u8> = vec![];
        for ev in events {
            match ev {
                Ok(HighlightEvent::HighlightStart(h)) => stack.push(h.0 as u8),
                Ok(HighlightEvent::HighlightEnd) => {
                    stack.pop();
                }
                Ok(HighlightEvent::Source { start, end }) => {
                    if let Some(&scope) = stack.last() {
                        if let Some(last) = out.last_mut() {
                            if last.scope == scope && last.end == start {
                                last.end = end;
                                continue;
                            }
                        }
                        out.push(Span { start, end, scope });
                    }
                }
                Err(_) => break,
            }
        }
        out
    }
}

impl Default for Highlighter {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scopes_for(lang: Lang, src: &str) -> Vec<(String, &'static str)> {
        let mut h = Highlighter::new();
        h.highlight(lang, src).into_iter().map(|s| (src[s.start..s.end].to_string(), SCOPES[s.scope as usize])).collect()
    }

    #[test]
    fn detects_languages() {
        assert_eq!(detect(Path::new("a/main.rs")), Some(Lang::Rust));
        assert_eq!(detect(Path::new("Cargo.lock")), Some(Lang::Toml));
        assert_eq!(detect(Path::new("x.unknown")), None);
    }

    #[test]
    fn highlights_every_language() {
        let samples: &[(Lang, &str)] = &[
            (Lang::Rust, "fn main() { let x = 1; // c\n}"),
            (Lang::Json, "{\"a\": [1, true, null]}"),
            (Lang::Toml, "[pkg]\nname = \"x\"\nn = 3"),
            (Lang::Python, "def f(x):\n    return x + 1  # c"),
            (Lang::JavaScript, "const a = (x) => x + 1; // c"),
            (Lang::TypeScript, "const a: number = 1; interface A { b: string }"),
            (Lang::Tsx, "const a = <div className=\"x\">hi</div>;"),
            (Lang::Css, "a { color: red; }"),
            (Lang::Html, "<div class=\"a\">hi</div>"),
            (Lang::Bash, "echo \"hi\" | grep h # c"),
            (Lang::Yaml, "a: 1\nb:\n  - x"),
            (Lang::C, "int main(void) { return 0; }"),
            (Lang::Cpp, "class A { public: int f(); };"),
            (Lang::Go, "package main\nfunc main() { x := 1 }"),
            (Lang::Markdown, "# Title\n\nsome *text* and `code`\n"),
        ];
        let mut h = Highlighter::new();
        for (lang, src) in samples {
            let spans = h.highlight(*lang, src);
            assert!(!spans.is_empty(), "{lang:?} にハイライトが付かない");
            for s in &spans {
                assert!(s.start < s.end && s.end <= src.len());
            }
        }
    }

    #[test]
    fn rust_keywords_and_comments() {
        let v = scopes_for(Lang::Rust, "fn main() { let x = 1; // hi\n}");
        assert!(v.iter().any(|(t, s)| t == "fn" && *s == "keyword"));
        assert!(v.iter().any(|(t, s)| t.starts_with("// hi") && *s == "comment"));
    }
}
