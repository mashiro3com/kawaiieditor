//! 内蔵ターミナルの画面 (描画・キー入力・日本語入力)。中身は `ke-term`。
use crate::editor::{cell_w, font_size, line_h, FONT};
use crate::theme_glue::*;
use gpui_kit::prelude::*;
use gpui_kit::*;
use ke_term::{Cell as TCell, ShellSpec, Snapshot, Terminal};
use std::cell::Cell;
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

const PAD: f32 = 8.0;

pub struct TerminalView {
    term: Option<Terminal>,
    snap: Option<Snapshot>,
    pub focus: FocusHandle,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    pub shell_name: String,
    /// シェルが終了したときのメッセージ
    ended: bool,
    /// フォントの実際の半角の幅 (描画のたびに測る)
    cw: f32,
}

impl TerminalView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        // 画面の更新 (シェルの出力があったときだけ描き直す)
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_millis(33)).await;
            let alive = this.update(cx, |t, cx| {
                let mut redraw = false;
                if let Some(term) = &t.term {
                    if term.take_dirty() {
                        t.snap = Some(term.snapshot());
                        redraw = true;
                    }
                    if term.exited() && !t.ended {
                        // exit などでシェルが終わったら、持ち主へ知らせて閉じてもらう
                        t.ended = true;
                        cx.emit(TerminalEvent::Exited);
                        redraw = true;
                    }
                }
                if redraw {
                    cx.notify();
                }
            });
            if alive.is_err() {
                break;
            }
        })
        .detach();
        TerminalView { term: None, snap: None, focus: cx.focus_handle(), bounds: Rc::new(Cell::new(Bounds::default())), shell_name: String::new(), ended: false, cw: cell_w() }
    }

    pub fn is_running(&self) -> bool {
        self.term.is_some() && !self.ended
    }

    /// シェルを (再) 起動する
    pub fn start(&mut self, spec: &ShellSpec, name: &str, cwd: Option<PathBuf>, cx: &mut Context<Self>) {
        self.term = None;
        self.snap = None;
        self.ended = false;
        self.shell_name = name.to_string();
        match Terminal::spawn(spec, cwd, 100, 24) {
            Ok(t) => {
                self.term = Some(t);
            }
            Err(e) => {
                tracing::error!("ターミナルを起動できません: {e}");
                self.ended = true;
                cx.emit(TerminalEvent::Exited);
            }
        }
        cx.notify();
    }

    pub fn stop(&mut self) {
        self.term = None;
        self.snap = None;
    }

    pub fn send_text(&self, text: &str) {
        if let Some(t) = &self.term {
            t.write(text.as_bytes());
        }
    }

    fn paste_clipboard(&self, cx: &mut Context<Self>) {
        let Some(t) = &self.term else { return };
        if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
            let text = text.replace("\r\n", "\n").replace('\n', "\r");
            if t.bracketed_paste() {
                t.write(format!("\x1b[200~{text}\x1b[201~").as_bytes());
            } else {
                t.write(text.as_bytes());
            }
        }
    }

    fn on_key(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) {
        let k = &ev.keystroke;
        let (ctrl, alt, shift) = (k.modifiers.control, k.modifiers.alt, k.modifiers.shift);
        let key = k.key.as_str();
        if self.ended {
            return;
        }
        // エディタ全体のショートカットは、アプリに任せる (シェルには送らない)
        let app_key = (ctrl && !alt && matches!(key, "j" | "p" | "b" | "o" | "w" | "," | "`" | "tab" | "q"))
            || (ctrl && shift && matches!(key, "p" | "f" | "m" | "l" | "d" | "k" | "s"))
            || (ctrl && alt && key == "o");
        if app_key {
            return;
        }
        let Some(term) = &self.term else { return };
        // 貼り付け
        if ctrl && key == "v" {
            self.paste_clipboard(cx);
            cx.stop_propagation();
            return;
        }
        if let Some(bytes) = key_bytes(key, ctrl, alt, shift, term.app_cursor()) {
            term.scroll_to_bottom();
            term.write(&bytes);
            cx.stop_propagation();
        }
    }
}

pub enum TerminalEvent {
    /// シェルが終了した (起動できなかった場合も)
    Exited,
}

impl EventEmitter<TerminalEvent> for TerminalView {}

/// キー → シェルに送るバイト列。文字キー (そのまま入力されるもの) は None (入力は別の経路で届く)
fn key_bytes(key: &str, ctrl: bool, alt: bool, shift: bool, app_cursor: bool) -> Option<Vec<u8>> {
    let md = 1 + shift as u8 + 2 * alt as u8 + 4 * ctrl as u8; // xterm の修飾キー番号
    let csi = |n: &str, c: char| -> Vec<u8> {
        if md > 1 {
            format!("\x1b[{n};{md}{c}").into_bytes()
        } else if n == "1" {
            format!("\x1b[{c}").into_bytes()
        } else {
            format!("\x1b[{n}{c}").into_bytes()
        }
    };
    let arrow = |c: char| -> Vec<u8> {
        if md == 1 && app_cursor {
            format!("\x1bO{c}").into_bytes()
        } else {
            csi("1", c)
        }
    };
    Some(match key {
        "enter" => b"\r".to_vec(),
        "backspace" => if ctrl { vec![0x08] } else { vec![0x7f] },
        "tab" => if shift { b"\x1b[Z".to_vec() } else { b"\t".to_vec() },
        "escape" => vec![0x1b],
        "up" => arrow('A'),
        "down" => arrow('B'),
        "right" => arrow('C'),
        "left" => arrow('D'),
        "home" => csi("1", 'H'),
        "end" => csi("1", 'F'),
        "pageup" => csi("5", '~'),
        "pagedown" => csi("6", '~'),
        "delete" => csi("3", '~'),
        "insert" => csi("2", '~'),
        "f1" => b"\x1bOP".to_vec(),
        "f2" => b"\x1bOQ".to_vec(),
        "f3" => b"\x1bOR".to_vec(),
        "f4" => b"\x1bOS".to_vec(),
        "f5" => csi("15", '~'),
        "f6" => csi("17", '~'),
        "f7" => csi("18", '~'),
        "f8" => csi("19", '~'),
        "f9" => csi("20", '~'),
        "f10" => csi("21", '~'),
        "f11" => csi("23", '~'),
        "f12" => csi("24", '~'),
        // Ctrl+英字 → 制御コード (Ctrl+C = 0x03 など)
        k if ctrl && !alt && k.len() == 1 && k.as_bytes()[0].is_ascii_alphabetic() => vec![k.as_bytes()[0].to_ascii_lowercase() & 0x1f],
        "[" if ctrl => vec![0x1b],
        "\\" if ctrl => vec![0x1c],
        "]" if ctrl => vec![0x1d],
        " " | "space" if ctrl => vec![0x00],
        // Alt+文字 → ESC + 文字
        k if alt && !ctrl && k.chars().count() == 1 => {
            let mut v = vec![0x1b];
            v.extend_from_slice(if shift { k.to_uppercase() } else { k.to_string() }.as_bytes());
            v
        }
        _ => return None,
    })
}

impl EntityInputHandler for TerminalView {
    fn text_for_range(&mut self, _r: Range<usize>, adjusted: &mut Option<Range<usize>>, _w: &mut Window, _cx: &mut Context<Self>) -> Option<String> {
        *adjusted = Some(0..0);
        Some(String::new())
    }

    fn selected_text_range(&mut self, _ignore: bool, _w: &mut Window, _cx: &mut Context<Self>) -> Option<UTF16Selection> {
        Some(UTF16Selection { range: 0..0, reversed: false })
    }

    fn marked_text_range(&self, _w: &mut Window, _cx: &mut Context<Self>) -> Option<Range<usize>> {
        None
    }

    fn unmark_text(&mut self, _w: &mut Window, _cx: &mut Context<Self>) {}

    /// 入力された文字 (確定した日本語を含む) を、シェルへ送る
    fn replace_text_in_range(&mut self, _r: Option<Range<usize>>, text: &str, _w: &mut Window, _cx: &mut Context<Self>) {
        if let Some(t) = &self.term {
            t.scroll_to_bottom();
            t.write(text.replace('\n', "\r").as_bytes());
        }
    }

    /// 変換中の文字は、確定するまで送らない
    fn replace_and_mark_text_in_range(&mut self, _r: Option<Range<usize>>, _t: &str, _s: Option<Range<usize>>, _w: &mut Window, _cx: &mut Context<Self>) {}

    /// IME の候補ウィンドウは、カーソルのあたりに出す
    fn bounds_for_range(&mut self, _r: Range<usize>, element_bounds: Bounds<Pixels>, _w: &mut Window, _cx: &mut Context<Self>) -> Option<Bounds<Pixels>> {
        let (r, c) = self.snap.as_ref().and_then(|s| s.cursor).unwrap_or((0, 0));
        Some(Bounds::new(point(element_bounds.origin.x + px(PAD + c as f32 * self.cw), element_bounds.origin.y + px(r as f32 * line_h())), size(px(self.cw), px(line_h()))))
    }

    fn character_index_for_point(&mut self, _p: Point<Pixels>, _w: &mut Window, _cx: &mut Context<Self>) -> Option<usize> {
        Some(0)
    }
}

/// 描画時に、入力ハンドラーの登録と、領域の大きさの記録をする要素
struct TermInput {
    view: Entity<TerminalView>,
    focus: FocusHandle,
    bounds: Rc<Cell<Bounds<Pixels>>>,
}

impl Element for TermInput {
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
        self.bounds.set(bounds);
    }
    fn paint(&mut self, _id: Option<&GlobalElementId>, _i: Option<&InspectorElementId>, bounds: Bounds<Pixels>, _r: &mut (), _p: &mut (), window: &mut Window, cx: &mut App) {
        window.handle_input(&self.focus, ElementInputHandler::new(bounds, self.view.clone()), cx);
    }
}

/// 1 行を、同じ見た目の文字のまとまり (run) ごとの要素にする
fn row_el(sn: &Snapshot, r: usize, default_fg: u32, cursor: Option<usize>, cw: f32) -> Option<Div> {
    let lh = line_h();
    let mut row = div().absolute().top(px(r as f32 * lh)).left(px(PAD)).h(px(lh)).w_full();
    let mut any = false;
    // 背景色
    let mut c = 0;
    while c < sn.cols {
        let cell = sn.cell(r, c);
        if let Some(bg) = cell.bg {
            let mut e = c + 1;
            while e < sn.cols && sn.cell(r, e).bg == Some(bg) {
                e += 1;
            }
            row = row.child(div().absolute().left(px(c as f32 * cw)).top_0().h_full().w(px((e - c) as f32 * cw)).bg(rgb(bg)));
            any = true;
            c = e;
        } else {
            c += 1;
        }
    }
    // 文字
    let style = |x: &TCell| (x.fg, x.bold, x.italic, x.underline);
    let mut c = 0;
    while c < sn.cols {
        let cell = sn.cell(r, c);
        if cell.spacer {
            c += 1;
            continue;
        }
        let st = style(cell);
        let start = c;
        let mut text = String::new();
        while c < sn.cols {
            let x = sn.cell(r, c);
            if !x.spacer && style(x) != st {
                break;
            }
            if !x.spacer {
                text.push(x.ch);
            }
            c += 1;
        }
        if text.trim().is_empty() && !st.3 {
            continue;
        }
        let mut e = div().absolute().left(px(start as f32 * cw)).top_0().h_full().text_color(rgb(st.0.unwrap_or(default_fg))).child(text);
        if st.1 {
            e = e.font_weight(FontWeight::BOLD);
        }
        if st.2 {
            e = e.italic();
        }
        if st.3 {
            e = e.underline();
        }
        row = row.child(e);
        any = true;
    }
    // カーソル (ブロック)
    if let Some(cc) = cursor {
        row = row.child(div().absolute().left(px(cc as f32 * cw)).top_0().h_full().w(px(cw)).bg(rgba((c_accent() << 8) | 0xA0)));
        any = true;
    }
    any.then_some(row)
}

impl Render for TerminalView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // 表示領域の大きさに合わせて、桁数・行数を決める
        let b = self.bounds.get();
        // フォントの実際の半角の幅を測る (cell_w の見込みと違うと、文字の間隔がずれるため)
        let ts = window.text_system();
        let fid = ts.resolve_font(&font(FONT));
        let cw = ts.advance(fid, px(font_size()), 'm').map(|s| s.width.as_f32()).unwrap_or_else(|_| cell_w());
        self.cw = cw;
        let lh = line_h();
        if b.size.width.as_f32() > 0.0 {
            let cols = (((b.size.width.as_f32() - PAD * 2.0) / cw).floor() as usize).max(10);
            let rows = ((b.size.height.as_f32() / lh).floor() as usize).max(2);
            if let Some(t) = &mut self.term {
                t.resize(cols, rows);
            }
        }
        // 白い背景のテーマでは、黄色などが読めるよう、ライト用の配色にする
        if let Some(t) = &self.term {
            t.set_light(!th().dark);
        }
        let focused = self.focus.is_focused(window);
        let default_fg = c_text();
        let mut body = div()
            .id("terminal")
            .track_focus(&self.focus)
            .key_context("Terminal")
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _w, cx| this.on_key(ev, cx)))
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, w, cx| {
                w.focus(&this.focus, cx);
            }))
            .on_scroll_wheel(cx.listener(|this, ev: &ScrollEvent, _w, cx| {
                if let Some(t) = &this.term {
                    let dy = ev.delta.pixel_delta(px(line_h())).y.as_f32();
                    t.scroll((dy / line_h()).round() as i32);
                    cx.notify();
                }
            }))
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(rgb(c_editor_bg()))
            .font_family(FONT)
            .text_size(px(font_size()))
            .text_color(rgb(default_fg))
            .child(TermInput { view: cx.entity(), focus: self.focus.clone(), bounds: self.bounds.clone() });
        match (&self.snap, &self.term) {
            (Some(sn), Some(_)) => {
                let cur = sn.cursor.filter(|_| focused);
                for r in 0..sn.rows {
                    let cursor_col = cur.and_then(|(cr, cc)| (cr == r).then_some(cc));
                    if let Some(row) = row_el(sn, r, default_fg, cursor_col, cw) {
                        body = body.child(row);
                    }
                }
            }
            _ => {
                let msg = if self.ended { "ターミナルを起動できませんでした" } else { "ターミナルを起動しています…" };
                body = body.child(div().p_3().text_color(rgb(c_muted())).child(msg));
            }
        }
        body
    }
}

#[cfg(test)]
mod tests {
    use super::key_bytes;

    #[test]
    fn special_keys() {
        assert_eq!(key_bytes("enter", false, false, false, false), Some(b"\r".to_vec()));
        assert_eq!(key_bytes("backspace", false, false, false, false), Some(vec![0x7f]));
        assert_eq!(key_bytes("up", false, false, false, false), Some(b"\x1b[A".to_vec()));
        assert_eq!(key_bytes("up", false, false, false, true), Some(b"\x1bOA".to_vec()));
        assert_eq!(key_bytes("left", true, false, false, false), Some(b"\x1b[1;5D".to_vec()));
        assert_eq!(key_bytes("delete", false, false, false, false), Some(b"\x1b[3~".to_vec()));
        assert_eq!(key_bytes("tab", false, false, true, false), Some(b"\x1b[Z".to_vec()));
    }

    #[test]
    fn control_and_alt_keys() {
        assert_eq!(key_bytes("c", true, false, false, false), Some(vec![0x03]));
        assert_eq!(key_bytes("d", true, false, false, false), Some(vec![0x04]));
        assert_eq!(key_bytes("x", false, true, false, false), Some(b"\x1bx".to_vec()));
    }

    #[test]
    fn plain_characters_are_not_sent_from_key_events() {
        // 文字は、入力ハンドラー (IME 対応) の経路で届くので、キーイベントからは送らない
        assert_eq!(key_bytes("a", false, false, false, false), None);
        assert_eq!(key_bytes("1", false, false, true, false), None);
    }
}
