//! Markdown の解析と、右サイドバー用の表示 (プレビュー)。
use crate::editor::FONT;
use crate::theme_glue::*;
use gpui_kit::prelude::*;
use gpui_kit::*;
use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use std::path::{Path, PathBuf};

/// 同じ書式の文字のまとまり
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Span {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
    pub link: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Heading(u8, Vec<Span>),
    Para(Vec<Span>),
    Code(String),
    Quote(Vec<Block>),
    List(Option<u64>, Vec<Vec<Block>>),
    Rule,
    Table(Vec<Vec<Span>>, Vec<Vec<Vec<Span>>>),
    Image(String, String),
}

struct Flags {
    bold: bool,
    italic: bool,
    strike: bool,
    link: bool,
}

pub fn parse(md: &str) -> Vec<Block> {
    let opts = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let mut stack: Vec<Vec<Block>> = vec![vec![]];
    let mut lists: Vec<(Option<u64>, Vec<Vec<Block>>)> = vec![];
    let mut inline: Vec<Span> = vec![];
    let mut fl = Flags { bold: false, italic: false, strike: false, link: false };
    let mut heading: Option<u8> = None;
    let mut code: Option<String> = None;
    // 表: (見出し, 行, 作業中の行)
    let mut table: Option<(Vec<Vec<Span>>, Vec<Vec<Vec<Span>>>, Vec<Vec<Span>>, bool)> = None;
    let mut image: Option<(String, String)> = None;

    macro_rules! push_text {
        ($t:expr, $code:expr) => {{
            let t: String = $t;
            if !t.is_empty() {
                inline.push(Span { text: t, bold: fl.bold, italic: fl.italic, strike: fl.strike, code: $code, link: fl.link });
            }
        }};
    }
    let flush_para = |inline: &mut Vec<Span>, stack: &mut Vec<Vec<Block>>| {
        if !inline.is_empty() {
            stack.last_mut().unwrap().push(Block::Para(std::mem::take(inline)));
        }
    };

    for ev in Parser::new_ext(md, opts) {
        match ev {
            Event::Start(Tag::Heading { level, .. }) => {
                heading = Some(match level {
                    HeadingLevel::H1 => 1,
                    HeadingLevel::H2 => 2,
                    HeadingLevel::H3 => 3,
                    HeadingLevel::H4 => 4,
                    HeadingLevel::H5 => 5,
                    HeadingLevel::H6 => 6,
                });
            }
            Event::End(TagEnd::Heading(_)) => {
                let h = heading.take().unwrap_or(1);
                stack.last_mut().unwrap().push(Block::Heading(h, std::mem::take(&mut inline)));
            }
            Event::Start(Tag::Paragraph) => {}
            Event::End(TagEnd::Paragraph) => flush_para(&mut inline, &mut stack),
            Event::Start(Tag::BlockQuote(_)) => stack.push(vec![]),
            Event::End(TagEnd::BlockQuote(_)) => {
                flush_para(&mut inline, &mut stack);
                let b = stack.pop().unwrap_or_default();
                stack.last_mut().unwrap().push(Block::Quote(b));
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                let _ = matches!(kind, CodeBlockKind::Fenced(_));
                code = Some(String::new());
            }
            Event::End(TagEnd::CodeBlock) => {
                if let Some(c) = code.take() {
                    stack.last_mut().unwrap().push(Block::Code(c.trim_end_matches('\n').to_string()));
                }
            }
            Event::Start(Tag::List(start)) => lists.push((start, vec![])),
            Event::End(TagEnd::List(_)) => {
                if let Some((start, items)) = lists.pop() {
                    stack.last_mut().unwrap().push(Block::List(start, items));
                }
            }
            Event::Start(Tag::Item) => stack.push(vec![]),
            Event::End(TagEnd::Item) => {
                flush_para(&mut inline, &mut stack);
                let b = stack.pop().unwrap_or_default();
                if let Some(l) = lists.last_mut() {
                    l.1.push(b);
                }
            }
            Event::Start(Tag::Emphasis) => fl.italic = true,
            Event::End(TagEnd::Emphasis) => fl.italic = false,
            Event::Start(Tag::Strong) => fl.bold = true,
            Event::End(TagEnd::Strong) => fl.bold = false,
            Event::Start(Tag::Strikethrough) => fl.strike = true,
            Event::End(TagEnd::Strikethrough) => fl.strike = false,
            Event::Start(Tag::Link { .. }) => fl.link = true,
            Event::End(TagEnd::Link) => fl.link = false,
            Event::Start(Tag::Image { dest_url, .. }) => image = Some((String::new(), dest_url.to_string())),
            Event::End(TagEnd::Image) => {
                if let Some((alt, url)) = image.take() {
                    flush_para(&mut inline, &mut stack);
                    stack.last_mut().unwrap().push(Block::Image(alt, url));
                }
            }
            Event::Start(Tag::Table(_)) => table = Some((vec![], vec![], vec![], false)),
            Event::Start(Tag::TableHead) => {
                if let Some(t) = &mut table {
                    t.3 = true;
                    t.2.clear();
                }
            }
            Event::End(TagEnd::TableHead) => {
                if let Some(t) = &mut table {
                    t.0 = std::mem::take(&mut t.2);
                    t.3 = false;
                }
            }
            Event::Start(Tag::TableRow) => {
                if let Some(t) = &mut table {
                    t.2.clear();
                }
            }
            Event::End(TagEnd::TableRow) => {
                if let Some(t) = &mut table {
                    let row = std::mem::take(&mut t.2);
                    t.1.push(row);
                }
            }
            Event::End(TagEnd::TableCell) => {
                if let Some(t) = &mut table {
                    t.2.push(std::mem::take(&mut inline));
                }
            }
            Event::End(TagEnd::Table) => {
                if let Some((h, rows, _, _)) = table.take() {
                    stack.last_mut().unwrap().push(Block::Table(h, rows));
                }
            }
            Event::Text(t) => {
                if let Some(c) = &mut code {
                    c.push_str(&t);
                } else if let Some((alt, _)) = &mut image {
                    alt.push_str(&t);
                } else {
                    push_text!(t.to_string(), false);
                }
            }
            Event::Code(t) => push_text!(t.to_string(), true),
            Event::SoftBreak => push_text!(" ".to_string(), false),
            Event::HardBreak => push_text!("\n".to_string(), false),
            Event::Rule => stack.last_mut().unwrap().push(Block::Rule),
            Event::TaskListMarker(done) => push_text!(if done { "☑ ".to_string() } else { "☐ ".to_string() }, false),
            Event::Html(h) | Event::InlineHtml(h) => {
                // HTML は、そのまま文字として見せる (タグ付きの生の文字列)
                push_text!(h.to_string(), true);
            }
            _ => {}
        }
    }
    flush_para(&mut inline, &mut stack);
    stack.into_iter().next().unwrap_or_default()
}

/// 文字のまとまり → StyledText
fn styled(spans: &[Span], size: f32, base_bold: bool) -> StyledText {
    let mut text = String::new();
    let mut runs: Vec<TextRun> = vec![];
    for s in spans {
        if s.text.is_empty() {
            continue;
        }
        text.push_str(&s.text);
        let mut f = font(if s.code { FONT } else { "LINE Seed JP_OTF" });
        if s.bold || base_bold {
            f.weight = FontWeight::BOLD;
        }
        if s.italic {
            f.style = FontStyle::Italic;
        }
        let color = if s.link { c_accent() } else { c_text() };
        runs.push(TextRun {
            len: s.text.len(),
            font: f,
            color: rgb(color).into(),
            background_color: s.code.then(|| rgba((c_border() << 8) | 0xAA).into()),
            underline: s.link.then(|| UnderlineStyle { thickness: px(1.0), color: Some(rgb(c_accent()).into()), wavy: false }),
            strikethrough: s.strike.then(|| StrikethroughStyle { thickness: px(1.0), color: Some(rgb(c_muted()).into()) }),
        });
    }
    let _ = size;
    StyledText::new(text).with_runs(runs)
}

/// ブロックの一覧 → 要素。`base` は、Markdown ファイルのあるフォルダー (画像の相対パス用)
pub fn render(blocks: &[Block], base: &Path, nested: bool) -> Div {
    let mut col = div().flex().flex_col().gap(px(if nested { 4.0 } else { 10.0 }));
    for b in blocks {
        col = col.child(match b {
            Block::Heading(l, spans) => {
                let size = match l {
                    1 => 26.0,
                    2 => 21.0,
                    3 => 18.0,
                    4 => 16.0,
                    _ => 14.0,
                };
                let mut d = div().mt(px(if *l <= 2 { 6.0 } else { 2.0 })).text_size(px(size)).child(styled(spans, size, true));
                if *l <= 2 {
                    d = d.pb_1().border_b_1().border_color(rgb(c_border()));
                }
                d
            }
            Block::Para(spans) => div().text_size(px(14.0)).line_height(relative(1.55)).child(styled(spans, 14.0, false)),
            Block::Code(code) => div().p_3().rounded_md().bg(rgb(c_bg())).border_1().border_color(rgb(c_border())).font_family(FONT).text_size(px(12.5)).overflow_hidden().child(code.clone()),
            Block::Quote(inner) => div().pl_3().border_l_2().border_color(rgb(c_accent())).text_color(rgb(c_muted())).child(render(inner, base, true)),
            Block::List(start, items) => {
                let mut l = div().flex().flex_col().gap_1();
                for (i, item) in items.iter().enumerate() {
                    let marker = match start {
                        Some(n) => format!("{}.", n + i as u64),
                        None => "•".to_string(),
                    };
                    l = l.child(div().flex().gap_2().child(div().w(px(22.0)).flex_none().text_color(rgb(c_muted())).child(marker)).child(div().flex_1().min_w_0().child(render(item, base, true))));
                }
                l.pl_2()
            }
            Block::Rule => div().h(px(1.0)).w_full().bg(rgb(c_border())),
            Block::Table(head, rows) => {
                let cols = head.len().max(rows.iter().map(|r| r.len()).max().unwrap_or(0)).max(1);
                let cell = |spans: &Vec<Span>, header: bool| div().flex_1().min_w_0().px_2().py_1().border_1().border_color(rgb(c_border())).text_size(px(13.0)).child(styled(spans, 13.0, header));
                let mut t = div().flex().flex_col().child(div().flex().bg(rgb(c_surface())).children(head.iter().map(|c| cell(c, true))));
                for r in rows {
                    let mut row = div().flex();
                    for i in 0..cols {
                        row = row.child(cell(&r.get(i).cloned().unwrap_or_default(), false));
                    }
                    t = t.child(row);
                }
                t
            }
            Block::Image(alt, url) => {
                let local: Option<PathBuf> = (!url.contains("://")).then(|| base.join(url)).filter(|p| p.is_file());
                match local {
                    Some(p) => div().max_w_full().child(img(p).max_w_full().object_fit(ObjectFit::Contain)),
                    None => div().text_size(px(12.0)).text_color(rgb(c_muted())).child(format!("[画像: {alt}]")),
                }
            }
        });
    }
    col
}

#[cfg(test)]
mod tests {
    use super::{parse, Block};

    #[test]
    fn parses_basic_blocks() {
        let b = parse("# Title\n\nhello **bold** and `code`\n\n- a\n- b\n\n1. x\n\n> quote\n\n```\nlet x = 1;\n```\n\n---\n");
        assert!(matches!(&b[0], Block::Heading(1, s) if s[0].text == "Title"));
        match &b[1] {
            Block::Para(s) => {
                assert!(s.iter().any(|x| x.bold && x.text == "bold"));
                assert!(s.iter().any(|x| x.code && x.text == "code"));
            }
            other => panic!("{other:?}"),
        }
        assert!(matches!(&b[2], Block::List(None, items) if items.len() == 2));
        assert!(matches!(&b[3], Block::List(Some(1), _)));
        assert!(matches!(&b[4], Block::Quote(_)));
        assert!(matches!(&b[5], Block::Code(c) if c == "let x = 1;"));
        assert!(matches!(&b[6], Block::Rule));
    }

    #[test]
    fn parses_tables_and_tasks() {
        let b = parse("| a | b |\n|---|---|\n| 1 | 2 |\n\n- [x] done\n- [ ] todo\n");
        assert!(matches!(&b[0], Block::Table(h, rows) if h.len() == 2 && rows.len() == 1));
        let Block::List(None, items) = &b[1] else { panic!("list expected") };
        let Block::Para(first) = &items[0][0] else { panic!("para expected") };
        assert_eq!(first[0].text, "☑ ");
    }
}
