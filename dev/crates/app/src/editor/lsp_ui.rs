//! LSP の機能 (補完、ホバー、定義へ移動、整形) のエディタ側。サーバーとのやり取りはシェルが行う。
use super::*;
use ke_lsp::lsp_types as lt;

/// エディタからシェルへの依頼
pub enum EditorEvent {
    Definition,
    Hover,
    Completion,
    Format,
    References,
    Rename,
    /// 名前の無いファイルの保存 (名前を付けて保存を開く)
    SaveAs,
}

impl EventEmitter<EditorEvent> for EditorView {}

#[derive(Clone)]
pub struct CItem {
    pub label: String,
    pub detail: String,
    /// 確定したときに入れる文字列
    pub insert: String,
    /// サーバーが指定した置き換え範囲 (文字番号)
    pub range: Option<Range<usize>>,
    pub sort: String,
}

pub struct Completion {
    pub all: Vec<CItem>,
    pub shown: Vec<usize>,
    pub selected: usize,
    /// 入力済みの単語の先頭 (文字番号)
    pub start: usize,
    pub version: u64,
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// スニペットの記法 ($1, ${1:name}) を、ふつうの文字列にする
fn plain_snippet(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        if c[i] == '$' && i + 1 < c.len() {
            if c[i + 1] == '{' {
                // ${n:text} または ${n}
                if let Some(end) = c[i..].iter().position(|x| *x == '}') {
                    let inner: String = c[i + 2..i + end].iter().collect();
                    if let Some((_, text)) = inner.split_once(':') {
                        out.push_str(text);
                    }
                    i += end + 1;
                    continue;
                }
            } else if c[i + 1].is_ascii_digit() {
                i += 2;
                continue;
            }
        }
        out.push(c[i]);
        i += 1;
    }
    out
}

impl EditorView {
    /// カーソル位置 (行, UTF-16 の列)
    pub fn lsp_position(&self) -> (u32, u32) {
        let (l, c) = self.buf.line_col(self.head());
        let text = self.buf.line(l);
        (l as u32, text.chars().take(c).map(|ch| ch.len_utf16() as u32).sum())
    }

    /// LSP の位置 → 文字番号
    pub fn char_at_lsp(&self, p: lt::Position) -> usize {
        let l = (p.line as usize).min(self.buf.line_count() - 1);
        self.buf.pos(l, diag::utf16_to_col(&self.buf.line(l), p.character as usize))
    }

    fn word_start(&self) -> usize {
        let mut s = self.head();
        while s > 0 && self.buf.slice(s - 1..s).chars().next().map(is_word).unwrap_or(false) {
            s -= 1;
        }
        s
    }

    pub fn goto_lsp(&mut self, p: lt::Position, cx: &mut Context<Self>) {
        let c = self.char_at_lsp(p);
        self.set_sel(c, c, false, cx);
    }

    pub fn set_hover(&mut self, text: Option<String>, cx: &mut Context<Self>) {
        self.hover = text;
        cx.notify();
    }

    pub fn open_completion(&mut self, items: Vec<lt::CompletionItem>, cx: &mut Context<Self>) {
        let mut all: Vec<CItem> = items
            .into_iter()
            .map(|it| {
                let (insert, range) = match &it.text_edit {
                    Some(lt::CompletionTextEdit::Edit(e)) => (e.new_text.clone(), Some(self.char_at_lsp(e.range.start)..self.char_at_lsp(e.range.end))),
                    Some(lt::CompletionTextEdit::InsertAndReplace(e)) => (e.new_text.clone(), Some(self.char_at_lsp(e.insert.start)..self.char_at_lsp(e.insert.end))),
                    None => (it.insert_text.clone().unwrap_or_else(|| it.label.clone()), None),
                };
                let insert = if it.insert_text_format == Some(lt::InsertTextFormat::SNIPPET) { plain_snippet(&insert) } else { insert };
                CItem { sort: it.sort_text.clone().unwrap_or_else(|| it.label.clone()), label: it.label, detail: it.detail.unwrap_or_default(), insert, range }
            })
            .collect();
        all.sort_by(|a, b| a.sort.cmp(&b.sort));
        if all.is_empty() {
            self.completion = None;
        } else {
            self.completion = Some(Completion { all, shown: vec![], selected: 0, start: self.word_start(), version: u64::MAX });
            self.refilter_completion();
        }
        cx.notify();
    }

    /// 入力済みの文字で候補を絞る。候補が無くなったら閉じる
    pub fn refilter_completion(&mut self) {
        let Some(c) = &mut self.completion else { return };
        let h = self.sel.1;
        if h < c.start {
            self.completion = None;
            return;
        }
        let prefix = self.buf.slice(c.start..h).to_lowercase();
        c.shown = c.all.iter().enumerate().filter(|(_, it)| it.label.to_lowercase().contains(&prefix)).map(|(i, _)| i).take(200).collect();
        // 前方一致を先に
        c.shown.sort_by_key(|i| !c.all[*i].label.to_lowercase().starts_with(&prefix));
        c.selected = 0;
        c.version = self.buf.version();
        if c.shown.is_empty() {
            self.completion = None;
        }
    }

    pub fn accept_completion(&mut self, cx: &mut Context<Self>) {
        let Some(c) = self.completion.take() else { return };
        let Some(&i) = c.shown.get(c.selected) else { return };
        let it = &c.all[i];
        let range = it.range.clone().unwrap_or(c.start..self.head());
        let range = range.start.min(range.end)..range.end.max(range.start);
        let text = it.insert.clone();
        self.edit(range, &text, cx);
    }

    /// 整形などの TextEdit を、1 回の undo にまとめて適用する
    pub fn apply_text_edits(&mut self, edits: Vec<lt::TextEdit>, cx: &mut Context<Self>) {
        if edits.is_empty() {
            return;
        }
        let mut items: Vec<(Range<usize>, String)> = edits.into_iter().map(|e| (self.char_at_lsp(e.range.start)..self.char_at_lsp(e.range.end), e.new_text)).collect();
        items.sort_by_key(|(r, _)| r.start);
        let before = self.sel;
        let at = self.head();
        self.buf.begin_group();
        for (r, t) in items.iter().rev() {
            self.buf.replace(r.clone(), t, before, before);
        }
        self.buf.end_group();
        self.marked = None;
        let c = at.min(self.buf.len_chars());
        self.set_sel(c, c, false, cx);
    }

    /// カーソルの画面上の位置 (エディタ領域の左上からの px)。ポップアップの位置決めに使う
    fn caret_xy(&self) -> (f32, f32) {
        let (l, c) = self.buf.line_col(self.head());
        let off = self.scroll.0.borrow().base_handle.offset();
        (gutter() + cells_before(&self.buf.line(l), c) as f32 * cell_w(), (l as f32 + 1.0) * line_h() + off.y.as_f32())
    }

    /// 補完の一覧とホバーの表示
    pub fn lsp_overlays(&self) -> Vec<AnyElement> {
        let mut out = vec![];
        let (x, y) = self.caret_xy();
        if let Some(c) = &self.completion {
            let mut list = div()
                .absolute()
                .left(px(x))
                .top(px(y + 2.0))
                .w(px(420.0 * zoom().max(0.8)))
                .block_mouse_except_scroll()
                .flex()
                .flex_col()
                .rounded_md()
                .bg(popup_bg_strong())
                .border_1()
                .border_color(rgb(c_border()))
                .shadow_lg()
                .text_size(px(13.0))
                .font_family("LINE Seed JP_OTF")
                .overflow_hidden();
            let top = c.selected.saturating_sub(7);
            for (k, i) in c.shown.iter().enumerate().skip(top).take(10) {
                let it = &c.all[*i];
                list = list.child(
                    div()
                        .h(px(24.0))
                        .px_2()
                        .flex()
                        .items_center()
                        .gap_2()
                        .bg(rgb(if k == c.selected { 0x4a2a3a } else { c_surface() }))
                        .text_color(rgb(c_text()))
                        .child(it.label.clone())
                        .child(div().ml_auto().max_w(px(240.0)).whitespace_nowrap().text_size(px(11.0)).text_color(rgb(c_muted())).overflow_hidden().child(it.detail.clone())),
                );
            }
            out.push(list.into_any_element());
        }
        if let Some(h) = &self.hover {
            out.push(
                div()
                    .absolute()
                    .left(px(x))
                    .top(px((y - line_h() - 8.0).max(0.0)))
                    .max_w(px(560.0))
                    .block_mouse_except_scroll()
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .bg(popup_bg())
                    .border_1()
                    .border_color(rgb(c_border()))
                    .shadow_lg()
                    .text_size(px(12.0))
                    .text_color(rgb(c_text()))
                    .child(h.clone())
                    .into_any_element(),
            );
        }
        out
    }
}

/// ホバーの内容を文字列にする (Markdown のコードの囲みは外す)
pub fn hover_text(h: &lt::Hover) -> String {
    let raw = match &h.contents {
        lt::HoverContents::Scalar(s) => match s {
            lt::MarkedString::String(s) => s.clone(),
            lt::MarkedString::LanguageString(l) => l.value.clone(),
        },
        lt::HoverContents::Array(a) => a
            .iter()
            .map(|s| match s {
                lt::MarkedString::String(s) => s.clone(),
                lt::MarkedString::LanguageString(l) => l.value.clone(),
            })
            .collect::<Vec<_>>()
            .join("\n"),
        lt::HoverContents::Markup(m) => m.value.clone(),
    };
    raw.lines().filter(|l| { let t = l.trim(); !t.is_empty() && t != "---" && !t.starts_with("```") }).take(14).collect::<Vec<_>>().join("\n")
}

impl EditorView {
    /// カーソルの下 (または直前) の単語。リネームの初期値に使う
    pub fn word_at_cursor(&self) -> String {
        let s = self.word_start();
        let mut e = self.head();
        let n = self.buf.len_chars();
        while e < n && self.buf.slice(e..e + 1).chars().next().map(is_word).unwrap_or(false) {
            e += 1;
        }
        self.buf.slice(s..e)
    }
}
