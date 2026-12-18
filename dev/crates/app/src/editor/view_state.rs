//! 表示位置 (カーソル・スクロール) の保存と復元。
use super::*;

impl EditorView {
    /// (カーソルの行, 列, 画面の先頭の行)
    pub fn view_state(&self) -> (usize, usize, usize) {
        let (l, c) = self.buf.line_col(self.sel.1);
        let off = self.scroll.0.borrow().base_handle.offset();
        (l, c, (-off.y.as_f32() / line_h()).max(0.0) as usize)
    }

    pub fn restore_view(&mut self, line: usize, col: usize, top: usize, cx: &mut Context<Self>) {
        let p = self.buf.pos(line, col);
        self.sel = (p, p);
        self.scroll.scroll_to_item(top, ScrollStrategy::Top);
        cx.notify();
    }
}
