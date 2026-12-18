//! 検索・置換、行操作、括弧の自動補完。
use super::*;

pub struct Find {
    pub query: String,
    pub repl: String,
    pub show_repl: bool,
    pub case: bool,
    pub regex: bool,
    /// 0 = 検索欄、1 = 置換欄
    pub field: u8,
    /// キー入力が検索バーに向いているか
    pub in_bar: bool,
    pub matches: Vec<Range<usize>>,
    pub cur: usize,
    pub err: Option<String>,
    pub version: u64,
    /// IME の変換中の文字列 (確定前)
    pub compose: String,
}

fn comment_token(path: &Option<PathBuf>) -> &'static str {
    match path.as_ref().and_then(|p| p.extension()).and_then(|e| e.to_str()).unwrap_or("") {
        "py" | "toml" | "yaml" | "yml" | "sh" | "bash" | "ps1" | "rb" | "conf" | "ini" | "gitignore" => "#",
        _ => "//",
    }
}

impl EditorView {
    pub fn eol(&self) -> &'static str {
        if self.buf.is_crlf() {
            "\r\n"
        } else {
            "\n"
        }
    }

    // ---------- 検索・置換 ----------
    pub fn open_find(&mut self, repl: bool, cx: &mut Context<Self>) {
        let r = self.sel_range();
        let seed = if !r.is_empty() && self.buf.line_col(r.start).0 == self.buf.line_col(r.end).0 { Some(self.buf.slice(r)) } else { None };
        let f = self.find.get_or_insert_with(|| Find {
            query: String::new(),
            repl: String::new(),
            show_repl: false,
            case: false,
            regex: false,
            field: 0,
            in_bar: true,
            matches: vec![],
            cur: 0,
            err: None,
            version: u64::MAX,
            compose: String::new(),
        });
        f.in_bar = true;
        f.show_repl |= repl;
        f.field = if repl && !f.query.is_empty() { 1 } else { 0 };
        if let Some(s) = seed {
            f.query = s;
        }
        self.refind(true, cx);
    }

    pub fn close_find(&mut self, cx: &mut Context<Self>) {
        self.find = None;
        cx.notify();
    }

    /// 一致を数え直す。`jump` なら、カーソル以降の最初の一致を選ぶ
    pub fn refind(&mut self, jump: bool, cx: &mut Context<Self>) {
        let Some(f) = &mut self.find else { return };
        match self.buf.find_all(&f.query, f.case, f.regex) {
            Ok(m) => {
                f.matches = m;
                f.err = None;
            }
            Err(e) => {
                f.matches.clear();
                f.err = Some(e);
            }
        }
        f.version = self.buf.version();
        let head = self.sel.1.min(self.sel.0);
        f.cur = f.matches.iter().position(|m| m.start >= head).unwrap_or(0);
        if jump && !f.matches.is_empty() {
            let r = f.matches[f.cur].clone();
            self.scroll_select(r.start, r.end, cx);
        }
        cx.notify();
    }

    fn scroll_select(&mut self, a: usize, b: usize, cx: &mut Context<Self>) {
        self.marked = None;
        self.set_sel(a, b, false, cx);
    }

    pub fn find_step(&mut self, dir: isize, cx: &mut Context<Self>) {
        let Some(f) = &mut self.find else { return };
        if f.matches.is_empty() {
            return;
        }
        let n = f.matches.len() as isize;
        f.cur = ((f.cur as isize + dir).rem_euclid(n)) as usize;
        let r = f.matches[f.cur].clone();
        self.scroll_select(r.start, r.end, cx);
    }

    fn replacement_for(&self, m: &Range<usize>) -> String {
        let Some(f) = &self.find else { return String::new() };
        if f.regex {
            if let Ok(re) = regex::RegexBuilder::new(&f.query).case_insensitive(!f.case).multi_line(true).build() {
                return re.replace(&self.buf.slice(m.clone()), f.repl.as_str()).into_owned();
            }
        }
        f.repl.clone()
    }

    pub fn replace_current(&mut self, cx: &mut Context<Self>) {
        let Some(f) = &self.find else { return };
        let Some(m) = f.matches.get(f.cur).cloned() else { return };
        let text = self.replacement_for(&m);
        let at = m.start;
        self.edit(m, &text, cx);
        self.set_sel(at, at, false, cx);
        self.refind(true, cx);
    }

    /// 全て置換 (1 回の undo で戻せる)
    pub fn replace_all(&mut self, cx: &mut Context<Self>) {
        let Some(f) = &self.find else { return };
        if f.matches.is_empty() {
            return;
        }
        let ms = f.matches.clone();
        let (first, last) = (ms[0].start, ms[ms.len() - 1].end);
        let mut out = String::new();
        let mut pos = first;
        for m in &ms {
            out.push_str(&self.buf.slice(pos..m.start));
            out.push_str(&self.replacement_for(m));
            pos = m.end;
        }
        out.push_str(&self.buf.slice(pos..last));
        self.edit(first..last, &out, cx);
        self.refind(false, cx);
    }

    /// 検索バーがキー入力を受けているとき。処理したら true
    pub fn find_key(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let k = &ev.keystroke;
        let (ctrl, shift, alt) = (k.modifiers.control, k.modifiers.shift, k.modifiers.alt);
        let Some(f) = &mut self.find else { return false };
        if !f.in_bar {
            return false;
        }
        let mut changed = false;
        match k.key.as_str() {
            "escape" => {
                self.close_find(cx);
                return true;
            }
            "enter" if ctrl && alt => self.replace_all(cx),
            "enter" => {
                if f.field == 1 {
                    self.replace_current(cx)
                } else {
                    self.find_step(if shift { -1 } else { 1 }, cx)
                }
            }
            "tab" if f.show_repl => {
                f.field = 1 - f.field;
                cx.notify();
            }
            "f3" => self.find_step(if shift { -1 } else { 1 }, cx),
            "c" if alt => {
                f.case = !f.case;
                changed = true;
            }
            "r" if alt => {
                f.regex = !f.regex;
                changed = true;
            }
            "backspace" => {
                let s = if f.field == 0 { &mut f.query } else { &mut f.repl };
                s.pop();
                changed = f.field == 0;
                cx.notify();
            }
            "v" if ctrl => {
                if let Some(t) = cx.read_from_clipboard().and_then(|c| c.text()) {
                    let t = t.replace("\r\n", "\n").replace('\n', " ");
                    let s = if f.field == 0 { &mut f.query } else { &mut f.repl };
                    s.push_str(&t);
                    changed = f.field == 0;
                    cx.notify();
                }
            }
            // エディタの操作 (保存、元に戻すなど) はそのまま通す
            "s" | "z" | "y" | "a" | "x" | "c" | "p" | "b" | "w" | "tab" if ctrl => return false,
            _ => return false,
        }
        if changed {
            self.refind(true, cx);
        }
        true
    }

    // ---------- 行操作 ----------
    fn sel_lines(&self) -> (usize, usize) {
        let r = self.sel_range();
        let first = self.buf.line_col(r.start).0;
        let mut last = self.buf.line_col(r.end).0;
        // 範囲選択が次の行の先頭で終わっているときは、その行を含めない
        if last > first && r.end == self.buf.line_start(last) {
            last -= 1;
        }
        (first, last)
    }

    /// 行 first..=last (改行を含む) の文字範囲
    fn lines_range(&self, first: usize, last: usize) -> Range<usize> {
        let start = self.buf.line_start(first);
        let end = if last + 1 < self.buf.line_count() { self.buf.line_start(last + 1) } else { self.buf.len_chars() };
        start..end
    }

    /// 行 first..=last を `new_lines` に置き換える (元の末尾の改行は保つ)
    fn set_lines(&mut self, first: usize, last: usize, new_lines: &[String], sel: (usize, usize), cx: &mut Context<Self>) {
        let range = self.lines_range(first, last);
        let eol = self.eol();
        let had_nl = last + 1 < self.buf.line_count();
        let mut text = new_lines.join(eol);
        if had_nl {
            text.push_str(eol);
        }
        let before = self.sel;
        self.buf.replace(range, &text, before, sel);
        self.marked = None;
        self.set_sel(sel.0, sel.1, false, cx);
    }

    pub fn move_lines(&mut self, down: bool, cx: &mut Context<Self>) {
        let (first, last) = self.sel_lines();
        let n = self.buf.line_count();
        if (!down && first == 0) || (down && last + 1 >= n) {
            return;
        }
        let eol_len = self.eol().chars().count();
        let (lo, hi) = if down { (first, last + 1) } else { (first - 1, last) };
        let mut lines: Vec<String> = (lo..=hi).map(|i| self.buf.line(i)).collect();
        let delta: isize;
        if down {
            let moved = lines.pop().unwrap();
            delta = (moved.chars().count() + eol_len) as isize;
            lines.insert(0, moved);
        } else {
            let moved = lines.remove(0);
            delta = -((moved.chars().count() + eol_len) as isize);
            lines.push(moved);
        }
        let sel = ((self.sel.0 as isize + delta) as usize, (self.sel.1 as isize + delta) as usize);
        self.set_lines(lo, hi, &lines, sel, cx);
    }

    pub fn duplicate_lines(&mut self, down: bool, cx: &mut Context<Self>) {
        let (first, last) = self.sel_lines();
        let lines: Vec<String> = (first..=last).map(|i| self.buf.line(i)).collect();
        let mut both = lines.clone();
        both.extend(lines.iter().cloned());
        let eol_len = self.eol().chars().count();
        let block: usize = lines.iter().map(|l| l.chars().count() + eol_len).sum();
        let sel = if down { (self.sel.0 + block, self.sel.1 + block) } else { self.sel };
        // 最終行に改行がない場合も、set_lines が改行の有無を保つので 2 倍に並べるだけでよい
        self.set_lines(first, last, &both, sel, cx);
    }

    pub fn delete_lines(&mut self, cx: &mut Context<Self>) {
        let (first, last) = self.sel_lines();
        let mut range = self.lines_range(first, last);
        let eol_len = self.eol().chars().count();
        if range.end == self.buf.len_chars() && first > 0 {
            // 最終行を消すときは、直前の改行も消す
            range.start -= eol_len;
        }
        let at = range.start;
        let before = self.sel;
        self.buf.replace(range, "", before, (at, at));
        self.marked = None;
        let (l, _) = self.buf.line_col(at.min(self.buf.len_chars()));
        let p = self.buf.pos(l, 0);
        self.set_sel(p, p, false, cx);
    }

    /// 各行を変換する。変換は (新しい行, 変更した列) を返す。選択位置は行ごとの増減に合わせてずらす
    fn transform_lines(&mut self, f: impl Fn(&str) -> (String, usize), cx: &mut Context<Self>) {
        let (first, last) = self.sel_lines();
        let mut new_lines = vec![];
        let mut deltas = vec![];
        for i in first..=last {
            let old = self.buf.line(i);
            let (new, col) = f(&old);
            deltas.push((col, new.chars().count() as isize - old.chars().count() as isize));
            new_lines.push(new);
        }
        let shift = |pos: usize| -> usize {
            let (l, c) = self.buf.line_col(pos);
            // その行より前の行の増減 + その行の増減
            let mut d: isize = 0;
            for (k, (col, delta)) in deltas.iter().enumerate() {
                let line = first + k;
                if line < l || (line == l && c >= *col) {
                    d += delta;
                }
            }
            let lo = self.buf.line_start(l) as isize;
            ((pos as isize + d).max(lo)) as usize
        };
        let sel = (shift(self.sel.0), shift(self.sel.1));
        self.set_lines(first, last, &new_lines, sel, cx);
    }

    pub fn indent(&mut self, outdent: bool, cx: &mut Context<Self>) {
        if outdent {
            self.transform_lines(
                |l| {
                    if let Some(r) = l.strip_prefix('\t') {
                        (r.to_string(), 0)
                    } else {
                        let n = l.chars().take(tab()).take_while(|c| *c == ' ').count();
                        (l.chars().skip(n).collect(), 0)
                    }
                },
                cx,
            );
        } else {
            self.transform_lines(|l| if l.is_empty() { (String::new(), 0) } else { (format!("{}{l}", indent_unit()), 0) }, cx);
        }
    }

    pub fn toggle_comment(&mut self, cx: &mut Context<Self>) {
        let tok = comment_token(&self.path);
        let (first, last) = self.sel_lines();
        let lines: Vec<String> = (first..=last).map(|i| self.buf.line(i)).collect();
        let all = lines.iter().filter(|l| !l.trim().is_empty()).all(|l| l.trim_start().starts_with(tok));
        let min_indent = lines.iter().filter(|l| !l.trim().is_empty()).map(|l| l.chars().take_while(|c| *c == ' ' || *c == '\t').count()).min().unwrap_or(0);
        self.transform_lines(
            |l| {
                if l.trim().is_empty() {
                    return (l.to_string(), 0);
                }
                let ind = l.chars().take_while(|c| *c == ' ' || *c == '\t').count();
                if all {
                    let rest: String = l.chars().skip(ind).collect();
                    let rest = rest.strip_prefix(tok).unwrap_or(&rest);
                    let rest = rest.strip_prefix(' ').unwrap_or(rest);
                    (format!("{}{}", l.chars().take(ind).collect::<String>(), rest), ind)
                } else {
                    let head: String = l.chars().take(min_indent).collect();
                    let tail: String = l.chars().skip(min_indent).collect();
                    (format!("{head}{tok} {tail}"), min_indent)
                }
            },
            cx,
        );
    }

    // ---------- 括弧の自動補完 ----------
    /// 1 文字の入力を補完付きで処理する。処理したら true
    pub fn auto_pair(&mut self, text: &str, cx: &mut Context<Self>) -> bool {
        let mut it = text.chars();
        let (Some(c), None) = (it.next(), it.next()) else { return false };
        let close = match c {
            '(' => ')',
            '[' => ']',
            '{' => '}',
            '"' => '"',
            '\'' => '\'',
            '`' => '`',
            ')' | ']' | '}' => c,
            _ => return false,
        };
        let r = self.sel_range();
        let at = |i: usize| -> Option<char> { (i < self.buf.len_chars()).then(|| self.buf.slice(i..i + 1).chars().next()).flatten() };
        let is_word = |ch: Option<char>| ch.map(|x| x.is_alphanumeric() || x == '_').unwrap_or(false);
        // 閉じ括弧の上書き
        if matches!(c, ')' | ']' | '}' | '"' | '\'' | '`') && r.is_empty() && at(r.start) == Some(c) {
            let p = r.start + 1;
            self.set_sel(p, p, false, cx);
            return true;
        }
        if matches!(c, ')' | ']' | '}') {
            return false;
        }
        // 選択範囲を囲む
        if !r.is_empty() {
            let inner = self.buf.slice(r.clone());
            let s = r.start;
            let n = inner.chars().count();
            let before = self.sel;
            self.buf.replace(r, &format!("{c}{inner}{close}"), before, (s + 1, s + 1 + n));
            self.marked = None;
            self.set_sel(s + 1, s + 1 + n, false, cx);
            return true;
        }
        let prev = if r.start > 0 { at(r.start - 1) } else { None };
        let next = at(r.start);
        let quote = matches!(c, '"' | '\'' | '`');
        let ok = if quote { !is_word(prev) && !is_word(next) } else { next.map(|x| x.is_whitespace() || matches!(x, ')' | ']' | '}' | ',' | ';')).unwrap_or(true) };
        if !ok {
            return false;
        }
        let p = r.start + 1;
        let before = self.sel;
        self.buf.replace(r.clone(), &format!("{c}{close}"), before, (p, p));
        self.marked = None;
        self.set_sel(p, p, false, cx);
        true
    }

    /// Backspace で、空の括弧の組を一緒に消す。処理したら true
    pub fn backspace_pair(&mut self, cx: &mut Context<Self>) -> bool {
        let h = self.head();
        if self.sel.0 != self.sel.1 || h == 0 || h >= self.buf.len_chars() {
            return false;
        }
        let pair: String = self.buf.slice(h - 1..h + 1);
        if matches!(pair.as_str(), "()" | "[]" | "{}" | "\"\"" | "''" | "``") {
            self.edit(h - 1..h + 1, "", cx);
            return true;
        }
        false
    }
}

impl EditorView {
    /// 検索バー (エディタ右上)
    pub fn find_bar(&self) -> Option<Div> {
        let f = self.find.as_ref()?;
        let field = |text: &str, placeholder: &str, active: bool| {
            let shown = if text.is_empty() && !active { div().text_color(rgb(c_muted())).child(placeholder.to_string()) } else { div().child(format!("{text}{}", if active { "▏" } else { "" })) };
            div()
                .w(px(210.0))
                .h(px(26.0))
                .px_2()
                .flex()
                .items_center()
                .rounded_sm()
                .bg(rgb(c_bg()))
                .border_1()
                .border_color(rgb(if active { c_accent() } else { c_border() }))
                .overflow_hidden()
                .child(shown)
        };
        let toggle = |label: &str, on: bool| div().w(px(26.0)).h(px(26.0)).flex().items_center().justify_center().rounded_sm().text_size(px(12.0)).bg(rgb(if on { c_accent_dim() } else { c_surface() })).child(label.to_string());
        let count = if let Some(e) = &f.err {
            format!("エラー: {}", e.lines().last().unwrap_or(""))
        } else if f.query.is_empty() {
            String::new()
        } else if f.matches.is_empty() {
            "一致なし".to_string()
        } else {
            format!("{} / {}", f.cur + 1, f.matches.len())
        };
        let mut bar = div()
            .absolute()
            .top(px(6.0))
            .right(px(24.0))
            .block_mouse_except_scroll()
            .p_2()
            .flex()
            .flex_col()
            .gap_1()
            .rounded_md()
            .bg(popup_bg())
            .border_1()
            .border_color(rgb(c_border()))
            .shadow_lg()
            .text_size(px(13.0))
            .text_color(rgb(c_text()))
            .font_family("LINE Seed JP_OTF")
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(field(&format!("{}{}", f.query, if f.field == 0 { f.compose.as_str() } else { "" }), "検索", f.in_bar && f.field == 0))
                    .child(toggle("Aa", f.case))
                    .child(toggle(".*", f.regex))
                    .child(div().w(px(90.0)).text_size(px(12.0)).text_color(rgb(c_muted())).child(count)),
            );
        if f.show_repl {
            bar = bar.child(div().flex().items_center().gap_1().child(field(&format!("{}{}", f.repl, if f.field == 1 { f.compose.as_str() } else { "" }), "置換", f.in_bar && f.field == 1)).child(div().text_size(px(11.0)).text_color(rgb(c_muted())).child("Enter: 置換 / Ctrl+Alt+Enter: 全て")));
        }
        Some(bar)
    }
}

impl EditorView {
    /// 開発用: `KE_DEV_OPS=down,down,comment,find:foo` のように起動時に操作を実行する
    pub fn dev_op(&mut self, op: &str, cx: &mut Context<Self>) {
        let (name, arg) = op.split_once(':').unwrap_or((op, ""));
        match name {
            "down" => self.move_vertical(1, false, cx),
            "up" => self.move_vertical(-1, false, cx),
            "end" => self.move_to(self.buf.pos(self.buf.line_col(self.head()).0, usize::MAX), false, cx),
            "selline" => {
                let (l, _) = self.buf.line_col(self.head());
                self.set_sel(self.buf.line_start(l), self.buf.pos(l, usize::MAX), false, cx)
            }
            "selshiftdown" => self.move_vertical(1, true, cx),
            "movedown" => self.move_lines(true, cx),
            "moveup" => self.move_lines(false, cx),
            "dupdown" => self.duplicate_lines(true, cx),
            "delline" => self.delete_lines(cx),
            "comment" => self.toggle_comment(cx),
            "indent" => self.indent(false, cx),
            "outdent" => self.indent(true, cx),
            "type" => {
                for c in arg.chars() {
                    let s = c.to_string();
                    if !self.auto_pair(&s, cx) {
                        let r = self.sel_range();
                        self.edit(r, &s, cx);
                    }
                }
            }
            "find" => {
                self.open_find(false, cx);
                if let Some(f) = &mut self.find {
                    f.query = arg.to_string();
                }
                self.refind(true, cx);
            }
            "replace" => {
                self.open_find(true, cx);
                if let Some(f) = &mut self.find {
                    let (a, b) = arg.split_once('=').unwrap_or((arg, ""));
                    f.query = a.to_string();
                    f.repl = b.to_string();
                }
                self.refind(true, cx);
            }
            "replaceall" => self.replace_all(cx),
            "complete" => cx.emit(EditorEvent::Completion),
            "def" => cx.emit(EditorEvent::Definition),
            "hover" => cx.emit(EditorEvent::Hover),
            "format" => cx.emit(EditorEvent::Format),
            "references" => cx.emit(EditorEvent::References),
            "rename" => cx.emit(EditorEvent::Rename),
            "col" => {
                let (l, _) = self.buf.line_col(self.head());
                let p = self.buf.pos(l, arg.parse().unwrap_or(0));
                self.set_sel(p, p, false, cx)
            }
            "next" => self.select_next(cx),
            "allmatches" => self.select_all_matches(cx),
            "caretdown" => self.add_caret_vertical(true, cx),
            "mtype" => {
                let t = arg.to_string();
                if self.has_multi() {
                    self.edit_each(move |_, _, s| (s.0.min(s.1)..s.0.max(s.1), t.clone()), cx);
                } else {
                    let r = self.sel_range();
                    self.edit(r, &t, cx);
                }
            }
            "mbksp" => self.edit_each(|_, _, s| if s.0 != s.1 { (s.0.min(s.1)..s.0.max(s.1), String::new()) } else { (s.1.saturating_sub(1)..s.1, String::new()) }, cx),
            "undo" => {
                if let Some(s) = self.buf.undo() {
                    self.set_sel(s.0, s.1, false, cx)
                }
            }
            _ => {}
        }
    }
}

impl EditorView {
    pub fn find_in_bar(&self) -> bool {
        self.find.as_ref().map(|f| f.in_bar).unwrap_or(false)
    }

    /// 検索バーへの文字入力 (キー入力・IME の両方がここを通る)。`commit` が false なら変換中
    pub fn find_input(&mut self, text: &str, commit: bool, cx: &mut Context<Self>) {
        let Some(f) = &mut self.find else { return };
        if !commit {
            f.compose = text.to_string();
            cx.notify();
            return;
        }
        f.compose.clear();
        let text = text.replace(['\r', '\n'], " ");
        let is_query = f.field == 0;
        let s = if is_query { &mut f.query } else { &mut f.repl };
        s.push_str(&text);
        if is_query {
            self.refind(true, cx);
        } else {
            cx.notify();
        }
    }
}

impl EditorView {
    /// メニューからの元に戻す / やり直し
    pub fn undo_cmd(&mut self, redo: bool, cx: &mut Context<Self>) {
        let s = if redo { self.buf.redo() } else { self.buf.undo() };
        if let Some(s) = s {
            self.marked = None;
            self.set_sel(s.0, s.1, false, cx);
        }
    }
}
