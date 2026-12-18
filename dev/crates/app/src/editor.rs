//! M0/M1: セル固定描画のエディタ。キー入力、カーソル、選択、undo、IME (組成中テキスト)。
use crate::theme_glue::*;
use gpui_kit::prelude::*;
use gpui_kit::*;
use ke_text::{cell_width, Buffer};
use std::cell::Cell;
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;

pub mod diag;
pub mod lsp_ui;
mod media;
pub use media::{media_kind, MediaKind};
mod minimap;
mod multi;
mod view_state;
mod syntax_hl;
mod ops;
use ops::Find;
pub use lsp_ui::EditorEvent;

pub const FONT: &str = "PlemolJP Console";
static TAB_SIZE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(4);
static INSERT_SPACES: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
static BASE_FONT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x4160_0000);

/// タブ幅 (設定 editor.tab_size)
pub fn tab() -> usize {
    TAB_SIZE.load(std::sync::atomic::Ordering::Relaxed)
}

/// 設定 (editor.tab_size / insert_spaces / font_size) を反映する
pub fn set_editor_prefs(tab: usize, insert_spaces: bool, font_size: f32) {
    TAB_SIZE.store(tab.max(1), std::sync::atomic::Ordering::Relaxed);
    INSERT_SPACES.store(insert_spaces, std::sync::atomic::Ordering::Relaxed);
    BASE_FONT.store(font_size.to_bits(), std::sync::atomic::Ordering::Relaxed);
}

/// インデント 1 段ぶんの文字列
pub fn indent_unit() -> String {
    if INSERT_SPACES.load(std::sync::atomic::Ordering::Relaxed) {
        " ".repeat(tab())
    } else {
        "	".to_string()
    }
}

/// 拡大率 (Ctrl+= / Ctrl+- / Ctrl+0、Ctrl+ホイール)
static ZOOM: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x3f80_0000);

pub fn zoom() -> f32 {
    f32::from_bits(ZOOM.load(std::sync::atomic::Ordering::Relaxed))
}

/// 拡大率を変える (0.5〜3.0 に収める)
pub fn set_zoom(z: f32) {
    let z = (z * 10.0).round() / 10.0;
    ZOOM.store(z.clamp(0.5, 3.0).to_bits(), std::sync::atomic::Ordering::Relaxed);
}

pub fn font_size() -> f32 {
    f32::from_bits(BASE_FONT.load(std::sync::atomic::Ordering::Relaxed)) * zoom()
}
/// 半角 1 セルの幅 (px)。PlemolJP は半角 = 0.6em
pub fn cell_w() -> f32 {
    font_size() * 0.6
}
pub fn line_h() -> f32 {
    (font_size() * 1.4286).round()
}
/// 行番号の幅 (px)
fn gutter() -> f32 {
    font_size() * 4.0
}


/// 行の先頭から `col` 文字目までのセル数 (タブ展開込み)
fn cells_before(line: &str, col: usize) -> usize {
    let mut x = 0;
    for c in line.chars().take(col) {
        x += if c == '\t' { tab() - x % tab() } else { cell_width(c) };
    }
    x
}

/// セル位置 → 文字の列 (半分より右なら次の文字)
fn col_at_cell(line: &str, cell: f32) -> usize {
    let mut x = 0usize;
    for (i, c) in line.chars().enumerate() {
        let w = if c == '\t' { tab() - x % tab() } else { cell_width(c) };
        if cell < x as f32 + w as f32 / 2.0 {
            return i;
        }
        x += w;
    }
    line.chars().count()
}

pub struct EditorView {
    pub buf: Buffer,
    /// (anchor, head) 文字番号
    pub sel: (usize, usize),
    /// IME の組成中の範囲 (文字番号)
    marked: Option<Range<usize>>,
    pub focus: FocusHandle,
    scroll: UniformListScrollHandle,
    /// テキスト領域の位置 (描画時に更新)
    area: Rc<Cell<Bounds<Pixels>>>,
    /// 上下移動で保つ列 (セル)
    goal_cell: Option<usize>,
    pub path: Option<PathBuf>,
    pub find: Option<Find>,
    pub diags: Vec<diag::Diag>,
    pub completion: Option<lsp_ui::Completion>,
    pub hover: Option<String>,
    mm_bounds: Rc<Cell<Bounds<Pixels>>>,
    /// 画像・音声・動画のとき (その場合、本文は表示しない)
    pub media: Option<(PathBuf, MediaKind)>,
    pub disk_mtime: Option<std::time::SystemTime>,
    /// まだ名前の無い新規ファイル (保存すると「名前を付けて保存」になる)
    pub untitled: bool,
    pub conflict: bool,
    /// 追加のカーソル (主カーソルは `sel`)
    pub extra: Vec<(usize, usize)>,
    pub lang: Option<ke_syntax::Lang>,
    pub spans: std::sync::Arc<Vec<ke_syntax::Span>>,
    hl_requested: u64,
    hl_gen: u64,
    drag: bool,
}

impl EditorView {
    fn head(&self) -> usize {
        self.sel.1
    }
    fn sel_range(&self) -> Range<usize> {
        self.sel.0.min(self.sel.1)..self.sel.0.max(self.sel.1)
    }

    fn set_sel(&mut self, anchor: usize, head: usize, keep_goal: bool, cx: &mut Context<Self>) {
        self.sel = (anchor, head);
        self.extra.clear();
        if !keep_goal {
            self.goal_cell = None;
        }
        self.scroll_to_cursor();
        cx.notify();
    }

    fn scroll_to_cursor(&self) {
        let (l, _) = self.buf.line_col(self.head());
        self.scroll.scroll_to_item(l, ScrollStrategy::Nearest);
    }

    /// 選択範囲 (または組成中の範囲) を `text` で置き換える
    fn edit(&mut self, range: Range<usize>, text: &str, cx: &mut Context<Self>) {
        let before = self.sel;
        let n = text.chars().count();
        let pos = range.start + n;
        self.buf.replace(range, text, before, (pos, pos));
        self.marked = None;
        self.set_sel(pos, pos, false, cx);
    }

    fn move_to(&mut self, head: usize, extend: bool, cx: &mut Context<Self>) {
        let anchor = if extend { self.sel.0 } else { head };
        self.set_sel(anchor, head, false, cx);
    }

    fn move_vertical(&mut self, delta: isize, extend: bool, cx: &mut Context<Self>) {
        let (l, c) = self.buf.line_col(self.head());
        let goal = self.goal_cell.unwrap_or_else(|| cells_before(&self.buf.line(l), c));
        let nl = (l as isize + delta).clamp(0, self.buf.line_count() as isize - 1) as usize;
        let col = col_at_cell(&self.buf.line(nl), goal as f32);
        let head = self.buf.pos(nl, col);
        let anchor = if extend { self.sel.0 } else { head };
        self.sel = (anchor, head);
        self.goal_cell = Some(goal);
        self.scroll_to_cursor();
        cx.notify();
    }

    fn on_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &ev.keystroke;
        if self.find_key(ev, cx) {
            return;
        }
        let (ctrl, shift, alt) = (k.modifiers.control, k.modifiers.shift, k.modifiers.alt);
        // 補完の一覧が出ているとき
        if self.completion.is_some() {
            let handled = match k.key.as_str() {
                "down" | "up" => {
                    if let Some(c) = &mut self.completion {
                        let n = c.shown.len();
                        c.selected = if k.key == "down" { (c.selected + 1) % n } else { (c.selected + n - 1) % n };
                    }
                    true
                }
                "enter" | "tab" => {
                    self.accept_completion(cx);
                    true
                }
                "escape" => {
                    self.completion = None;
                    true
                }
                _ => false,
            };
            if handled {
                cx.stop_propagation();
                cx.notify();
                return;
            }
        }
        // ホバーは、Ctrl+Q 以外のキーで消える
        if self.hover.is_some() && !(ctrl && k.key == "q") {
            self.hover = None;
            cx.notify();
        }
        let len = self.buf.len_chars();
        let h = self.head();
        match (k.key.as_str(), ctrl) {
            ("f12", _) if shift => cx.emit(EditorEvent::References),
            ("f12", _) => cx.emit(EditorEvent::Definition),
            ("f2", _) => cx.emit(EditorEvent::Rename),
            ("q", true) => cx.emit(EditorEvent::Hover),
            (" ", true) | ("space", true) | ("i", true) => cx.emit(EditorEvent::Completion),
            ("f", _) if alt && shift => cx.emit(EditorEvent::Format),
            ("d", true) => self.select_next(cx),
            ("l", true) if shift => self.select_all_matches(cx),
            ("up", true) if alt => self.add_caret_vertical(false, cx),
            ("down", true) if alt => self.add_caret_vertical(true, cx),
            ("escape", _) if self.find.is_none() && self.has_multi() => {
                let s = self.sel;
                self.set_sel(s.0, s.1, false, cx)
            }
            ("left", _) if self.has_multi() => self.move_each(
                move |_, s| {
                    if !shift && s.0 != s.1 {
                        let a = s.0.min(s.1);
                        (a, a)
                    } else {
                        let h = s.1.saturating_sub(1);
                        (if shift { s.0 } else { h }, h)
                    }
                },
                cx,
            ),
            ("right", _) if self.has_multi() => self.move_each(
                move |b, s| {
                    if !shift && s.0 != s.1 {
                        let e = s.0.max(s.1);
                        (e, e)
                    } else {
                        let h = (s.1 + 1).min(b.len_chars());
                        (if shift { s.0 } else { h }, h)
                    }
                },
                cx,
            ),
            ("up", _) | ("down", _) if self.has_multi() => {
                let down = k.key == "down";
                self.move_each(
                    move |b, s| {
                        let (l, c) = b.line_col(s.1);
                        let nl = if down { (l + 1).min(b.line_count() - 1) } else { l.saturating_sub(1) };
                        let h = b.pos(nl, col_at_cell(&b.line(nl), cells_before(&b.line(l), c) as f32));
                        (if shift { s.0 } else { h }, h)
                    },
                    cx,
                )
            }
            ("home", _) if self.has_multi() => self.move_each(
                move |b, s| {
                    let h = b.line_start(b.line_col(s.1).0);
                    (if shift { s.0 } else { h }, h)
                },
                cx,
            ),
            ("end", _) if self.has_multi() => self.move_each(
                move |b, s| {
                    let h = b.pos(b.line_col(s.1).0, usize::MAX);
                    (if shift { s.0 } else { h }, h)
                },
                cx,
            ),
            ("backspace", _) if self.has_multi() => self.edit_each(
                |_, _, s| {
                    if s.0 != s.1 {
                        (s.0.min(s.1)..s.0.max(s.1), String::new())
                    } else {
                        (s.1.saturating_sub(1)..s.1, String::new())
                    }
                },
                cx,
            ),
            ("delete", _) if self.has_multi() => self.edit_each(
                |b, _, s| {
                    if s.0 != s.1 {
                        (s.0.min(s.1)..s.0.max(s.1), String::new())
                    } else {
                        (s.1..(s.1 + 1).min(b.len_chars()), String::new())
                    }
                },
                cx,
            ),
            ("enter", _) if self.has_multi() => {
                let eol = self.eol().to_string();
                self.edit_each(
                    move |b, _, s| {
                        let l = b.line_col(s.0.min(s.1)).0;
                        let indent: String = b.line(l).chars().take_while(|c| *c == ' ' || *c == '\t').collect();
                        (s.0.min(s.1)..s.0.max(s.1), format!("{eol}{indent}"))
                    },
                    cx,
                )
            }
            ("tab", false) if self.has_multi() && !shift => self.edit_each(
                |b, _, s| {
                    let (l, c) = b.line_col(s.0.min(s.1));
                    let col = cells_before(&b.line(l), c);
                    (s.0.min(s.1)..s.0.max(s.1), tab_fill(col))
                },
                cx,
            ),
            ("v", true) if self.has_multi() => {
                if let Some(t) = cx.read_from_clipboard().and_then(|c| c.text()) {
                    let t = t.replace("\r\n", "\n");
                    let lines: Vec<String> = t.split('\n').map(|s| s.to_string()).collect();
                    let n = self.all_sorted().0.len();
                    self.edit_each(move |_, i, s| (s.0.min(s.1)..s.0.max(s.1), if lines.len() == n { lines[i].clone() } else { t.clone() }), cx)
                }
            }
            ("c", true) | ("x", true) if self.has_multi() => {
                let t = self.selected_text_all();
                if !t.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(t));
                    if k.key == "x" {
                        self.edit_each(|_, _, s| (s.0.min(s.1)..s.0.max(s.1), String::new()), cx)
                    }
                }
            }
            ("f", true) if !shift => self.open_find(false, cx),
            ("h", true) => self.open_find(true, cx),
            ("f3", _) if self.find.is_some() => self.find_step(if shift { -1 } else { 1 }, cx),
            ("escape", _) if self.find.is_some() => self.close_find(cx),
            ("up", _) if alt && shift => self.duplicate_lines(false, cx),
            ("down", _) if alt && shift => self.duplicate_lines(true, cx),
            ("up", _) if alt => self.move_lines(false, cx),
            ("down", _) if alt => self.move_lines(true, cx),
            ("k", true) if shift => self.delete_lines(cx),
            ("/", true) => self.toggle_comment(cx),
            ("]", true) => self.indent(false, cx),
            ("[", true) => self.indent(true, cx),
            ("left", _) => {
                let t = if !shift && self.sel.0 != self.sel.1 { self.sel_range().start } else { h.saturating_sub(1) };
                self.move_to(t, shift, cx)
            }
            ("right", _) => {
                let t = if !shift && self.sel.0 != self.sel.1 { self.sel_range().end } else { (h + 1).min(len) };
                self.move_to(t, shift, cx)
            }
            ("up", _) => self.move_vertical(-1, shift, cx),
            ("down", _) => self.move_vertical(1, shift, cx),
            ("pageup", _) => self.move_vertical(-30, shift, cx),
            ("pagedown", _) => self.move_vertical(30, shift, cx),
            ("home", _) => {
                let (l, _) = self.buf.line_col(h);
                self.move_to(if ctrl { 0 } else { self.buf.line_start(l) }, shift, cx)
            }
            ("end", _) => {
                let (l, _) = self.buf.line_col(h);
                self.move_to(if ctrl { len } else { self.buf.pos(l, usize::MAX) }, shift, cx)
            }
            ("backspace", _) => {
                let r = self.sel_range();
                if !r.is_empty() {
                    self.edit(r, "", cx)
                } else if self.backspace_pair(cx) {
                } else if h > 0 {
                    self.edit(h - 1..h, "", cx)
                }
            }
            ("delete", _) => {
                let r = self.sel_range();
                if !r.is_empty() {
                    self.edit(r, "", cx)
                } else if h < len {
                    self.edit(h..h + 1, "", cx)
                }
            }
            ("enter", _) => {
                // 直前の行のインデントを引き継ぐ
                let (l, _) = self.buf.line_col(self.sel_range().start);
                let indent: String = self.buf.line(l).chars().take_while(|c| *c == ' ' || *c == '\t').collect();
                let r = self.sel_range();
                self.edit(r, &format!("\n{indent}"), cx)
            }
("tab", false) => {                if shift {                    self.indent(true, cx)                } else {                    let r = self.sel_range();                    let multi = self.buf.line_col(r.start).0 != self.buf.line_col(r.end).0;                    if multi {                        self.indent(false, cx)                    } else {                        let col = cells_before(&self.buf.line(self.buf.line_col(r.start).0), self.buf.line_col(r.start).1);                        self.edit(r, &tab_fill(col), cx)                    }                }            }
            ("s", true) => self.save(cx),
            ("a", true) => self.set_sel(0, len, false, cx),
            ("z", true) => {
                if let Some(s) = self.buf.undo() {
                    self.marked = None;
                    self.set_sel(s.0, s.1, false, cx)
                }
            }
            ("y", true) => {
                if let Some(s) = self.buf.redo() {
                    self.marked = None;
                    self.set_sel(s.0, s.1, false, cx)
                }
            }
            ("c", true) | ("x", true) => {
                let r = self.sel_range();
                if !r.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(self.buf.slice(r.clone())));
                    if k.key == "x" {
                        self.edit(r, "", cx)
                    }
                }
            }
            ("v", true) => {
                if let Some(t) = cx.read_from_clipboard().and_then(|c| c.text()) {
                    let r = self.sel_range();
                    self.edit(r, &t.replace("\r\n", "\n"), cx)
                }
            }
            _ => {}
        }
        let _ = window;
    }

    /// 1 行を、1 文字ずつセルに置いて描く (半角 = 1 セル、全角 = 2 セル)
    fn row(&self, i: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let text = self.buf.line(i);
        let ls = self.buf.line_start(i);
        let n = text.chars().count();
        let mut line = div().id(("row", i)).relative().h(px(line_h())).w_full().cursor_text();

        // 検索の一致
        if let Some(f) = &self.find {
            let from = f.matches.partition_point(|m| m.end <= ls);
            for (k, m) in f.matches.iter().enumerate().skip(from) {
                if m.start > ls + n {
                    break;
                }
                let a = m.start.max(ls) - ls;
                let b = m.end.min(ls + n) - ls;
                let x0 = cells_before(&text, a) as f32 * cell_w();
                let x1 = cells_before(&text, b) as f32 * cell_w();
                let col = if k == f.cur { 0xffd43b99 } else { 0xffd43b44 };
                line = line.child(div().absolute().left(px(gutter() + x0)).top_0().h_full().w(px(x1 - x0)).bg(rgba(col)));
            }
        }

        // 選択の背景 (主 + 追加)
        for s in self.render_sels() {
            let r = s.0.min(s.1)..s.0.max(s.1);
            if !r.is_empty() && r.start <= ls + n && r.end > ls {
                let a = r.start.max(ls) - ls;
                let b = r.end.min(ls + n + 1) - ls;
                let x0 = cells_before(&text, a) as f32 * cell_w();
                let mut x1 = cells_before(&text, b.min(n)) as f32 * cell_w();
                if b > n {
                    x1 += cell_w(); // 改行も選択されている
                }
                line = line.child(div().absolute().left(px(gutter() + x0)).top_0().h_full().w(px(x1 - x0)).bg(rgba(c_selection())));
            }
        }

        // 文字 (構文ハイライトの色つき)
        let spans = self.spans.clone();
        let theme = th();
        let pal: Vec<u32> = ke_syntax::SCOPES.iter().map(|s| theme.syntax_color(s)).collect();
        let mut si = spans.partition_point(|s| s.end <= self.buf.char_to_byte(ls));
        let mut byte = self.buf.char_to_byte(ls);
        let mut x = 0usize;
        for c in text.chars() {
            let w = if c == '\t' { tab() - x % tab() } else { cell_width(c) };
            while si < spans.len() && spans[si].end <= byte {
                si += 1;
            }
            if w > 0 && c != '\t' && c != ' ' {
                let mut g = div().absolute().left(px(gutter() + x as f32 * cell_w())).w(px(w as f32 * cell_w())).flex().justify_center();
                if si < spans.len() && spans[si].start <= byte {
                    g = g.text_color(rgb(pal[spans[si].scope as usize]));
                }
                line = line.child(g.child(c.to_string()));
            }
            byte += c.len_utf8();
            x += w;
        }

        // 組成中の下線
        if let Some(m) = &self.marked {
            if m.start < ls + n.max(1) && m.end > ls {
                let a = m.start.max(ls) - ls;
                let b = (m.end.min(ls + n) - ls).max(a);
                let x0 = cells_before(&text, a) as f32 * cell_w();
                let x1 = cells_before(&text, b) as f32 * cell_w();
                line = line.child(div().absolute().left(px(gutter() + x0)).bottom(px(2.0)).h(px(1.5)).w(px((x1 - x0).max(2.0))).bg(rgb(c_accent())));
            }
        }

        // 診断の下線 (エラー: 赤、警告: 黄)
        for d in self.diags.iter().filter(|d| d.line == i) {
            let x0 = cells_before(&text, d.c0) as f32 * cell_w();
            let x1 = cells_before(&text, d.c1.min(n.max(d.c0 + 1))) as f32 * cell_w();
            line = line.child(div().absolute().left(px(gutter() + x0)).bottom(px(1.0)).h(px(2.0)).w(px((x1 - x0).max(cell_w()))).bg(rgb(diag::severity_color(d.severity))));
        }
        // カーソル (主 + 追加)
        let (cl, _) = self.buf.line_col(self.head());
        for s in self.render_sels() {
            let (hl, hc) = self.buf.line_col(s.1);
            if hl == i {
                let x = cells_before(&text, hc) as f32 * cell_w();
                line = line.child(div().absolute().left(px(gutter() + x)).top(px(2.0)).h(px(line_h() - 4.0)).w(px(1.5)).bg(rgb(c_accent())));
            }
        }

        // 行番号
        let cur_line = cl == i;
        let num_color = if cur_line { rgb(c_text()) } else { rgb(c_gutter()) };
        line = line.child(div().absolute().left_0().w(px(gutter() - 12.0)).flex().justify_end().text_color(num_color).child((i + 1).to_string()));
        let _ = cx;
        line
    }

    /// 画面上の位置 → 文字番号
    fn char_at(&self, p: Point<Pixels>) -> usize {
        let a = self.area.get();
        let off = self.scroll.0.borrow().base_handle.offset();
        let l = (((p.y - a.origin.y).as_f32() - off.y.as_f32()) / line_h()).max(0.0) as usize;
        let l = l.min(self.buf.line_count() - 1);
        let col = col_at_cell(&self.buf.line(l), ((p.x - a.origin.x).as_f32() - gutter()) / cell_w());
        self.buf.pos(l, col)
    }
}

// --- IME ---
impl EntityInputHandler for EditorView {
    fn text_for_range(&mut self, range: Range<usize>, adjusted: &mut Option<Range<usize>>, _w: &mut Window, _cx: &mut Context<Self>) -> Option<String> {
        let (a, b) = (self.buf.utf16_to_char(range.start), self.buf.utf16_to_char(range.end));
        *adjusted = Some(self.buf.char_to_utf16(a)..self.buf.char_to_utf16(b));
        Some(self.buf.slice(a..b))
    }

    fn selected_text_range(&mut self, _ignore: bool, _w: &mut Window, _cx: &mut Context<Self>) -> Option<UTF16Selection> {
        let r = self.sel_range();
        Some(UTF16Selection { range: self.buf.char_to_utf16(r.start)..self.buf.char_to_utf16(r.end), reversed: self.sel.1 < self.sel.0 })
    }

    fn marked_text_range(&self, _w: &mut Window, _cx: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.as_ref().map(|m| self.buf.char_to_utf16(m.start)..self.buf.char_to_utf16(m.end))
    }

    fn unmark_text(&mut self, _w: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        cx.notify();
    }

    fn replace_text_in_range(&mut self, range: Option<Range<usize>>, text: &str, _w: &mut Window, cx: &mut Context<Self>) {
        if self.find_in_bar() {
            self.find_input(text, true, cx);
            return;
        }
        if range.is_none() && self.marked.is_none() && self.has_multi() {
            let t = text.to_string();
            self.edit_each(move |_, _, s| (s.0.min(s.1)..s.0.max(s.1), t.clone()), cx);
            return;
        }
if range.is_none() && self.marked.is_none() && self.auto_pair(text, cx) {            return;        }
        let r = match (range, &self.marked) {
            (Some(r), _) => self.buf.utf16_to_char(r.start)..self.buf.utf16_to_char(r.end),
            (None, Some(m)) => m.clone(),
            (None, None) => self.sel_range(),
        };
        self.edit(r, text, cx);
    }

    fn replace_and_mark_text_in_range(&mut self, range: Option<Range<usize>>, new_text: &str, new_sel: Option<Range<usize>>, _w: &mut Window, cx: &mut Context<Self>) {
if self.find_in_bar() {            self.find_input(new_text, false, cx);            return;        }
        let r = match (range, &self.marked) {
            (Some(r), _) => self.buf.utf16_to_char(r.start)..self.buf.utf16_to_char(r.end),
            (None, Some(m)) => m.clone(),
            (None, None) => self.sel_range(),
        };
        let start = r.start;
        let before = self.sel;
        let n = new_text.chars().count();
        self.buf.replace(r, new_text, before, (start + n, start + n));
        self.marked = if n == 0 { None } else { Some(start..start + n) };
        // 組成中の文字列内のカーソル (UTF-16 → 文字)
        let sel = new_sel.map(|s| {
            let base = self.buf.char_to_utf16(start);
            self.buf.utf16_to_char(base + s.start)..self.buf.utf16_to_char(base + s.end)
        });
        let (a, b) = sel.map(|s| (s.start, s.end)).unwrap_or((start + n, start + n));
        self.set_sel(a, b, false, cx);
    }

    /// IME の候補ウィンドウの位置 (組成中の文字の位置)
    fn bounds_for_range(&mut self, range_utf16: Range<usize>, element_bounds: Bounds<Pixels>, _w: &mut Window, _cx: &mut Context<Self>) -> Option<Bounds<Pixels>> {
        let c = self.buf.utf16_to_char(range_utf16.start);
        let (l, col) = self.buf.line_col(c);
        let x = cells_before(&self.buf.line(l), col) as f32 * cell_w();
        let off = self.scroll.0.borrow().base_handle.offset();
        let y = l as f32 * line_h() + off.y.as_f32();
        Some(Bounds::new(point(element_bounds.origin.x + px(gutter() + x), element_bounds.origin.y + px(y)), size(px(cell_w()), px(line_h()))))
    }

    fn character_index_for_point(&mut self, p: Point<Pixels>, _w: &mut Window, _cx: &mut Context<Self>) -> Option<usize> {
        let a = self.area.get();
        let off = self.scroll.0.borrow().base_handle.offset();
        let l = (((p.y - a.origin.y).as_f32() - off.y.as_f32()) / line_h()).max(0.0) as usize;
        let l = l.min(self.buf.line_count() - 1);
        let col = col_at_cell(&self.buf.line(l), ((p.x - a.origin.x).as_f32() - gutter()) / cell_w());
        Some(self.buf.char_to_utf16(self.buf.pos(l, col)))
    }
}

/// 描画時に、テキスト領域の位置を記録し、IME の入力ハンドラーを登録する要素
struct InputArea {
    view: Entity<EditorView>,
    pub focus: FocusHandle,
    area: Rc<Cell<Bounds<Pixels>>>,
}


impl Element for InputArea {
    type RequestLayoutState = ();
    type PrepaintState = ();
    fn id(&self) -> Option<ElementId> {
        None
    }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }
    fn request_layout(&mut self, _id: Option<&GlobalElementId>, _i: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.0).into();
        style.size.height = relative(1.0).into();
        style.position = Position::Absolute;
        (window.request_layout(style, [], cx), ())
    }
    fn prepaint(&mut self, _id: Option<&GlobalElementId>, _i: Option<&InspectorElementId>, bounds: Bounds<Pixels>, _r: &mut (), _w: &mut Window, _cx: &mut App) {
        self.area.set(bounds);
    }
    fn paint(&mut self, _id: Option<&GlobalElementId>, _i: Option<&InspectorElementId>, bounds: Bounds<Pixels>, _r: &mut (), _p: &mut (), window: &mut Window, cx: &mut App) {
        window.handle_input(&self.focus, ElementInputHandler::new(bounds, self.view.clone()), cx);
    }
}

impl EditorView {
    fn render_text(&mut self, _w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.find.as_ref().map(|f| f.version != self.buf.version()).unwrap_or(false) {
            self.refind(false, cx);
        }
        self.refresh_highlight(cx);
        if self.completion.as_ref().map(|c| c.version != self.buf.version()).unwrap_or(false) {
            self.refilter_completion();
        }
        let view = cx.entity();
        div()
            .id("editor")
            .track_focus(&self.focus)
            .key_context("Editor")
            .on_key_down(cx.listener(|this, ev, w, cx| this.on_key(ev, w, cx)))
            .on_scroll_wheel(cx.listener(|_this, ev: &ScrollEvent, _w, cx| {
                // Ctrl+ホイールで拡大縮小
                if ev.modifiers.control {
                    let dy = ev.delta.pixel_delta(px(20.0)).y.as_f32();
                    if dy != 0.0 {
                        set_zoom(zoom() + if dy > 0.0 { 0.1 } else { -0.1 });
                        cx.notify();
                    }
                    cx.stop_propagation();
                }
            }))
            .on_mouse_down(MouseButton::Left, cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                window.focus(&this.focus, cx);
                let head = this.char_at(ev.position);
                if ev.modifiers.alt {
                    this.marked = None;
                    this.add_caret(head, cx);
                    return;
                }
                let anchor = if ev.modifiers.shift { this.sel.0 } else { head };
                this.marked = None;
                this.drag = true;
                if let Some(f) = &mut this.find {
                    f.in_bar = false;
                }
                this.set_sel(anchor, head, false, cx);
            }))
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _w, cx| {
                if this.drag && ev.dragging() {
                    let head = this.char_at(ev.position);
                    this.set_sel(this.sel.0, head, false, cx);
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _ev: &MouseUpEvent, _w, _cx| this.drag = false))
            .size_full()
            .relative()
            .text_color(rgb(c_text()))
            .font_family(FONT)
            .text_size(px(font_size()))
            .child(InputArea { view, focus: self.focus.clone(), area: self.area.clone() })
            .child(div().absolute().top_0().left_0().bottom_0().right(px(if minimap_enabled() { minimap::MM_W } else { 0.0 })).child(
                uniform_list(
                    "lines",
                    self.buf.line_count(),
                    cx.processor(|this, range: Range<usize>, _w, cx| range.map(|i| this.row(i, cx)).collect::<Vec<_>>()),
                )
                .track_scroll(&self.scroll)
                .size_full(),
            ))
            .children(self.find_bar())
            .children(self.lsp_overlays())
            .children(self.minimap_view(cx))
    }
}


impl EditorView {
    pub fn new(buf: Buffer, path: Option<PathBuf>, cx: &mut Context<Self>) -> Self {
        EditorView {
            buf,
            sel: (0, 0),
            marked: None,
            focus: cx.focus_handle(),
            scroll: UniformListScrollHandle::new(),
            area: Rc::new(Cell::new(Bounds::default())),
            goal_cell: None,
            lang: path.as_deref().and_then(ke_syntax::detect),
            disk_mtime: path.as_ref().and_then(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok()),
            untitled: false,
            path,
            drag: false,
            find: None,
            diags: vec![],
            completion: None,
            hover: None,
            mm_bounds: Rc::new(Cell::new(Bounds::default())),
            media: None,
            conflict: false,
            extra: vec![],
            spans: Default::default(),
            hl_requested: u64::MAX,
            hl_gen: 0,
        }
    }

    /// 名前を付けて保存した後: パスと言語を決めて、保存済みにする
    pub fn finish_save_as(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.lang = ke_syntax::detect(&path);
        self.disk_mtime = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        self.path = Some(path);
        self.untitled = false;
        self.conflict = false;
        self.buf.mark_saved();
        self.hl_requested = u64::MAX;
        cx.notify();
    }

    pub fn save(&mut self, cx: &mut Context<Self>) {
        if self.path.is_none() && self.untitled {
            cx.emit(EditorEvent::SaveAs);
            return;
        }
        if let Some(p) = &self.path {
            // 一時ファイルに書いてから置き換える (文字コードは開いたときのまま)
            let tmp = p.with_extension("ke-tmp");
            match std::fs::write(&tmp, self.buf.to_bytes()).and_then(|_| std::fs::rename(&tmp, p)) {
                Ok(()) => {
                    self.buf.mark_saved();
                    self.conflict = false;
                    self.disk_mtime = std::fs::metadata(p).and_then(|m| m.modified()).ok();
                    cx.notify();
                }
                Err(e) => tracing::error!("保存に失敗: {e}"),
            }
        }
    }

    /// ディスク上のファイルが変わっていないか確かめる。未編集なら読み込み直し、編集中なら警告を出す
    pub fn check_disk(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.path.clone() else { return };
        let Ok(m) = std::fs::metadata(&p).and_then(|m| m.modified()) else { return };
        if Some(m) == self.disk_mtime {
            return;
        }
        self.disk_mtime = Some(m);
        if self.buf.is_dirty() {
            self.conflict = true;
        } else if let Ok(bytes) = std::fs::read(&p) {
            self.buf.reload(&bytes);
            let n = self.buf.len_chars();
            self.marked = None;
            self.set_sel(self.sel.0.min(n), self.sel.1.min(n), false, cx);
        }
        cx.notify();
    }

    /// 指定の行・列に移動して、`len` 文字を選ぶ (検索結果から開くとき)
    pub fn goto_range(&mut self, line: usize, col: usize, len: usize, cx: &mut Context<Self>) {
        let a = self.buf.pos(line, col);
        let b = (a + len).min(self.buf.len_chars());
        self.set_sel(a, b, false, cx);
    }

}

impl EditorView {
    /// 本文全体を置き換える (1 回の undo で戻せる)。フォルダー内置換で使う
    pub fn replace_whole(&mut self, new: &str, cx: &mut Context<Self>) {
        let n = self.buf.len_chars();
        let at = self.sel.1.min(n);
        self.edit(0..n, new, cx);
        let m = self.buf.len_chars();
        self.set_sel(at.min(m), at.min(m), false, cx);
    }
}

impl Render for EditorView {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        match self.media_view() {
            Some(m) => m,
            None => self.render_text(w, cx).into_any_element(),
        }
    }
}

/// Tab キーで入れる文字列 (スペースなら次のタブ位置まで、タブ文字ならそのまま)
pub fn tab_fill(col: usize) -> String {
    if INSERT_SPACES.load(std::sync::atomic::Ordering::Relaxed) {
        " ".repeat(tab() - col % tab())
    } else {
        "\t".to_string()
    }
}

static MINIMAP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// ミニマップを表示するか (設定 editor.minimap)
pub fn minimap_enabled() -> bool {
    MINIMAP.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn set_minimap(on: bool) {
    MINIMAP.store(on, std::sync::atomic::Ordering::Relaxed);
}
