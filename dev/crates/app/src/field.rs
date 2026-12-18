//! 1 行の入力欄 (IME 対応)。Ctrl+P やフォルダー検索で使う。
use crate::theme_glue::*;
use gpui_kit::prelude::*;
use gpui_kit::*;
use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;

pub enum FieldEvent {
    Changed,
    Submit(bool),
    Escape,
    Up,
    Down,
    Tab,
}

pub struct TextField {
    pub text: String,
    /// カーソル位置 (文字番号)
    cursor: usize,
    /// IME の変換中の範囲 (文字番号)
    marked: Option<Range<usize>>,
    pub focus: FocusHandle,
    placeholder: SharedString,
    bounds: Rc<Cell<Bounds<Pixels>>>,
}

impl EventEmitter<FieldEvent> for TextField {}

fn c2u(s: &str, ci: usize) -> usize {
    s.chars().take(ci).map(|c| c.len_utf16()).sum()
}

fn u2c(s: &str, ui: usize) -> usize {
    let mut u = 0;
    for (i, c) in s.chars().enumerate() {
        if u >= ui {
            return i;
        }
        u += c.len_utf16();
    }
    s.chars().count()
}

fn slice(s: &str, r: Range<usize>) -> String {
    s.chars().skip(r.start).take(r.end - r.start).collect()
}

impl TextField {
    pub fn new(placeholder: &str, cx: &mut Context<Self>) -> Self {
        TextField { text: String::new(), cursor: 0, marked: None, focus: cx.focus_handle(), placeholder: placeholder.to_string().into(), bounds: Rc::new(Cell::new(Bounds::default())) }
    }

    pub fn set_placeholder(&mut self, s: &str, cx: &mut Context<Self>) {
        self.placeholder = s.to_string().into();
        cx.notify();
    }

    pub fn set_text(&mut self, s: &str, cx: &mut Context<Self>) {
        self.text = s.to_string();
        self.cursor = s.chars().count();
        self.marked = None;
        cx.notify();
    }

    fn len(&self) -> usize {
        self.text.chars().count()
    }

    fn replace(&mut self, r: Range<usize>, s: &str) {
        let mut out = slice(&self.text, 0..r.start);
        out.push_str(s);
        out.push_str(&slice(&self.text, r.end..self.len()));
        self.text = out;
    }

    fn on_key(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) {
        let k = &ev.keystroke;
        let (ctrl, shift) = (k.modifiers.control, k.modifiers.shift);
        let len = self.len();
        match (k.key.as_str(), ctrl) {
            ("left", _) => self.cursor = self.cursor.saturating_sub(1),
            ("right", _) => self.cursor = (self.cursor + 1).min(len),
            ("home", _) => self.cursor = 0,
            ("end", _) => self.cursor = len,
            ("backspace", _) if self.cursor > 0 => {
                self.replace(self.cursor - 1..self.cursor, "");
                self.cursor -= 1;
                cx.emit(FieldEvent::Changed);
            }
            ("delete", _) if self.cursor < len => {
                self.replace(self.cursor..self.cursor + 1, "");
                cx.emit(FieldEvent::Changed);
            }
            ("v", true) => {
                if let Some(t) = cx.read_from_clipboard().and_then(|c| c.text()) {
                    let t = t.replace(['\r', '\n'], " ");
                    self.replace(self.cursor..self.cursor, &t);
                    self.cursor += t.chars().count();
                    cx.emit(FieldEvent::Changed);
                }
            }
            ("enter", _) => cx.emit(FieldEvent::Submit(shift)),
            ("escape", _) => cx.emit(FieldEvent::Escape),
            ("up", _) => cx.emit(FieldEvent::Up),
            ("down", _) => cx.emit(FieldEvent::Down),
            ("tab", _) => cx.emit(FieldEvent::Tab),
            ("backspace", _) | ("delete", _) => {}
            _ => return, // それ以外 (Ctrl+P など) は親に任せる
        }
        cx.stop_propagation();
        cx.notify();
    }
}

impl EntityInputHandler for TextField {
    fn text_for_range(&mut self, range: Range<usize>, adjusted: &mut Option<Range<usize>>, _w: &mut Window, _cx: &mut Context<Self>) -> Option<String> {
        let (a, b) = (u2c(&self.text, range.start), u2c(&self.text, range.end));
        *adjusted = Some(c2u(&self.text, a)..c2u(&self.text, b));
        Some(slice(&self.text, a..b))
    }

    fn selected_text_range(&mut self, _ignore: bool, _w: &mut Window, _cx: &mut Context<Self>) -> Option<UTF16Selection> {
        let u = c2u(&self.text, self.cursor);
        Some(UTF16Selection { range: u..u, reversed: false })
    }

    fn marked_text_range(&self, _w: &mut Window, _cx: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.as_ref().map(|m| c2u(&self.text, m.start)..c2u(&self.text, m.end))
    }

    fn unmark_text(&mut self, _w: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        cx.notify();
    }

    fn replace_text_in_range(&mut self, range: Option<Range<usize>>, text: &str, _w: &mut Window, cx: &mut Context<Self>) {
        let text = text.replace(['\r', '\n'], " ");
        let r = match (range, &self.marked) {
            (Some(r), _) => u2c(&self.text, r.start)..u2c(&self.text, r.end),
            (None, Some(m)) => m.clone(),
            (None, None) => self.cursor..self.cursor,
        };
        let start = r.start;
        self.replace(r, &text);
        self.cursor = start + text.chars().count();
        self.marked = None;
        cx.emit(FieldEvent::Changed);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(&mut self, range: Option<Range<usize>>, new_text: &str, new_sel: Option<Range<usize>>, _w: &mut Window, cx: &mut Context<Self>) {
        let r = match (range, &self.marked) {
            (Some(r), _) => u2c(&self.text, r.start)..u2c(&self.text, r.end),
            (None, Some(m)) => m.clone(),
            (None, None) => self.cursor..self.cursor,
        };
        let start = r.start;
        let n = new_text.chars().count();
        self.replace(r, new_text);
        self.marked = (n > 0).then(|| start..start + n);
        self.cursor = new_sel.map(|s| start + u2c(new_text, s.end)).unwrap_or(start + n);
        cx.notify();
    }

    /// IME の候補ウィンドウの位置 (入力欄の中の、変換中の文字のあたり)
    fn bounds_for_range(&mut self, range_utf16: Range<usize>, element_bounds: Bounds<Pixels>, _w: &mut Window, _cx: &mut Context<Self>) -> Option<Bounds<Pixels>> {
        let c = u2c(&self.text, range_utf16.start);
        let cells: usize = self.text.chars().take(c).map(|ch| if ch.is_ascii() { 1 } else { 2 }).sum();
        Some(Bounds::new(point(element_bounds.origin.x + px(cells as f32 * 7.5), element_bounds.origin.y), size(px(8.0), element_bounds.size.height)))
    }

    fn character_index_for_point(&mut self, _p: Point<Pixels>, _w: &mut Window, _cx: &mut Context<Self>) -> Option<usize> {
        Some(c2u(&self.text, self.cursor))
    }
}

/// 描画時に IME の入力ハンドラーを登録する要素
struct FieldInput {
    view: Entity<TextField>,
    focus: FocusHandle,
    bounds: Rc<Cell<Bounds<Pixels>>>,
}

impl Element for FieldInput {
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

impl Render for TextField {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.focus.is_focused(window);
        let (before, mid, after) = match &self.marked {
            Some(m) => (slice(&self.text, 0..m.start), slice(&self.text, m.clone()), slice(&self.text, m.end..self.len())),
            None => (slice(&self.text, 0..self.cursor), String::new(), slice(&self.text, self.cursor..self.len())),
        };
        let caret = div().w(px(1.5)).h(px(16.0)).bg(rgb(c_accent()));
        let mut row = div().flex().items_center().child(before);
        if self.marked.is_some() {
            row = row.child(div().underline().text_color(rgb(c_accent())).child(mid)).child(after);
        } else {
            row = row.children(focused.then_some(caret)).child(after);
        }
        div()
            .id("text-field")
            .track_focus(&self.focus)
            .key_context("TextField")
            .on_key_down(cx.listener(|this, ev, _w, cx| this.on_key(ev, cx)))
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| {
                window.focus(&this.focus, cx);
            }))
            .relative()
            .size_full()
            .flex()
            .items_center()
            .overflow_hidden()
            .child(FieldInput { view: cx.entity(), focus: self.focus.clone(), bounds: self.bounds.clone() })
            .child(if self.text.is_empty() && self.marked.is_none() { div().flex().items_center().children(focused.then(|| div().w(px(1.5)).h(px(16.0)).bg(rgb(c_accent())))).child(div().text_color(rgb(c_muted())).child(self.placeholder.clone())).into_any_element() } else { row.into_any_element() })
    }
}
