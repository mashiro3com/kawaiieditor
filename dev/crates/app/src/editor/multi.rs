//! マルチカーソル。`sel` が主カーソル、`extra` が追加のカーソル。
use super::*;

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

impl EditorView {
    /// 全カーソルを位置順に並べ、重なるものをまとめる。(一覧, 主カーソルの番号)
    pub fn all_sorted(&self) -> (Vec<(usize, usize)>, usize) {
        let mut v: Vec<((usize, usize), bool)> = self.extra.iter().map(|s| (*s, false)).collect();
        v.push((self.sel, true));
        v.sort_by_key(|(s, _)| (s.0.min(s.1), s.0.max(s.1)));
        let mut out: Vec<((usize, usize), bool)> = vec![];
        for (s, prim) in v {
            if let Some((last, lp)) = out.last_mut() {
                let (ls, le) = (last.0.min(last.1), last.0.max(last.1));
                let (ss, se) = (s.0.min(s.1), s.0.max(s.1));
                if ss < le || (ss == ls && se == le) {
                    // 重なり: 範囲を結合 (向きは主カーソルのものを優先)
                    let (a, b) = (ls.min(ss), le.max(se));
                    let rev = if prim { s.1 < s.0 } else { last.1 < last.0 };
                    *last = if rev { (b, a) } else { (a, b) };
                    *lp |= prim;
                    continue;
                }
            }
            out.push((s, prim));
        }
        let p = out.iter().position(|(_, p)| *p).unwrap_or(0);
        (out.into_iter().map(|(s, _)| s).collect(), p)
    }

    /// 全カーソルを設定する。`p` が主カーソルの番号
    pub fn set_all(&mut self, mut v: Vec<(usize, usize)>, p: usize, cx: &mut Context<Self>) {
        let primary = v.remove(p.min(v.len() - 1));
        self.extra = v;
        self.sel = primary;
        self.goal_cell = None;
        self.scroll_to_cursor();
        cx.notify();
    }

    pub fn has_multi(&self) -> bool {
        !self.extra.is_empty()
    }

    /// 全カーソル (主 + 追加)。描画用
    pub fn render_sels(&self) -> Vec<(usize, usize)> {
        let mut v = self.extra.clone();
        v.push(self.sel);
        v
    }

    /// 各カーソルを `f(バッファ, 番号, 選択) -> (置き換える範囲, 文字列)` で編集する。1 回の undo にまとめる
    pub fn edit_each(&mut self, f: impl Fn(&Buffer, usize, (usize, usize)) -> (Range<usize>, String), cx: &mut Context<Self>) {
        let (sels, p) = self.all_sorted();
        let mut items: Vec<(Range<usize>, String)> = vec![];
        let mut last_end = 0;
        for (i, s) in sels.iter().enumerate() {
            let (r, t) = f(&self.buf, i, *s);
            if r.start < last_end {
                continue; // 重なる編集は捨てる
            }
            last_end = r.end;
            items.push((r, t));
        }
        // 編集後のカーソル位置 (前の編集による長さの増減を足す)
        let mut carets = vec![];
        let mut delta: isize = 0;
        for (r, t) in &items {
            let n = t.chars().count() as isize;
            carets.push((r.start as isize + delta + n) as usize);
            delta += n - (r.end - r.start) as isize;
        }
        let before = self.sel;
        let primary_caret = carets[p.min(carets.len() - 1)];
        self.buf.begin_group();
        for (r, t) in items.iter().rev() {
            self.buf.replace(r.clone(), t, before, (primary_caret, primary_caret));
        }
        self.buf.end_group();
        self.marked = None;
        let p = p.min(carets.len() - 1);
        self.set_all(carets.into_iter().map(|c| (c, c)).collect(), p, cx);
    }

    /// 各カーソルを `f(バッファ, 選択) -> 新しい選択` で動かす
    pub fn move_each(&mut self, f: impl Fn(&Buffer, (usize, usize)) -> (usize, usize), cx: &mut Context<Self>) {
        let (sels, p) = self.all_sorted();
        let moved: Vec<(usize, usize)> = sels.iter().map(|s| f(&self.buf, *s)).collect();
        self.sel = moved[p];
        self.extra = moved.iter().enumerate().filter(|(i, _)| *i != p).map(|(_, s)| *s).collect();
        // 動いた結果、重なったものをまとめる
        let (v, p2) = self.all_sorted();
        self.set_all(v, p2, cx);
    }

    /// Alt+クリック: そこにカーソルを足す (新しいカーソルが主になる)
    pub fn add_caret(&mut self, pos: usize, cx: &mut Context<Self>) {
        if self.sel.0 == pos && self.sel.1 == pos {
            return;
        }
        self.extra.push(self.sel);
        self.sel = (pos, pos);
        let (v, p) = self.all_sorted();
        self.set_all(v, p, cx);
    }

    fn word_at(&self, pos: usize) -> Option<Range<usize>> {
        let n = self.buf.len_chars();
        let at = |i: usize| self.buf.slice(i..i + 1).chars().next();
        let mut s = pos;
        while s > 0 && at(s - 1).map(is_word).unwrap_or(false) {
            s -= 1;
        }
        let mut e = pos;
        while e < n && at(e).map(is_word).unwrap_or(false) {
            e += 1;
        }
        (s < e).then_some(s..e)
    }

    /// Ctrl+D: 何も選んでいなければ単語を選び、選んでいれば次の同じ文字列を追加する
    pub fn select_next(&mut self, cx: &mut Context<Self>) {
        let r = self.sel_range();
        if r.is_empty() {
            if let Some(w) = self.word_at(r.start) {
                self.set_sel(w.start, w.end, false, cx);
            }
            return;
        }
        let text = self.buf.slice(r.clone());
        let Ok(all) = self.buf.find_all(&text, true, false) else { return };
        let (sels, _) = self.all_sorted();
        let taken = |m: &Range<usize>| sels.iter().any(|s| s.0.min(s.1) == m.start && s.0.max(s.1) == m.end);
        let next = all.iter().find(|m| m.start >= r.end && !taken(m)).or_else(|| all.iter().find(|m| !taken(m))).cloned();
        if let Some(m) = next {
            self.extra.push(self.sel);
            self.sel = (m.start, m.end);
            let (v, p) = self.all_sorted();
            self.set_all(v, p, cx);
        }
    }

    /// Ctrl+Shift+L: 選択(または単語)と同じ文字列をすべて選ぶ
    pub fn select_all_matches(&mut self, cx: &mut Context<Self>) {
        let mut r = self.sel_range();
        if r.is_empty() {
            let Some(w) = self.word_at(r.start) else { return };
            r = w;
        }
        let text = self.buf.slice(r.clone());
        let Ok(all) = self.buf.find_all(&text, true, false) else { return };
        if all.is_empty() {
            return;
        }
        let p = all.iter().position(|m| m.start == r.start).unwrap_or(0);
        self.set_all(all.into_iter().map(|m| (m.start, m.end)).collect(), p, cx);
    }

    /// Ctrl+Alt+↑↓: 上(下)の行の同じ位置にカーソルを足す
    pub fn add_caret_vertical(&mut self, down: bool, cx: &mut Context<Self>) {
        let (sels, _) = self.all_sorted();
        let edge = if down { sels.last() } else { sels.first() }.copied().unwrap_or(self.sel);
        let (l, c) = self.buf.line_col(edge.1);
        let cell = cells_before(&self.buf.line(l), c);
        let nl = if down { l + 1 } else { l.wrapping_sub(1) };
        if nl >= self.buf.line_count() {
            return;
        }
        let pos = self.buf.pos(nl, col_at_cell(&self.buf.line(nl), cell as f32));
        self.extra.push(self.sel);
        self.sel = (pos, pos);
        let (v, p) = self.all_sorted();
        self.set_all(v, p, cx);
    }

    /// 全カーソルの選択範囲の文字列 (改行でつなぐ)
    pub fn selected_text_all(&self) -> String {
        let (sels, _) = self.all_sorted();
        sels.iter().filter(|s| s.0 != s.1).map(|s| self.buf.slice(s.0.min(s.1)..s.0.max(s.1))).collect::<Vec<_>>().join("\n")
    }
}
