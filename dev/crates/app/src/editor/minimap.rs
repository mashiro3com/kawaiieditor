//! 右側のミニマップ (コード全体の縮小表示)。クリック / ドラッグで、その位置へ移動できる。
use super::*;

pub const MM_W: f32 = 84.0;
const ROW_H: f32 = 2.0;
const COL_W: f32 = 1.0;

struct Run {
    row: u32,
    x: f32,
    w: f32,
    color: u32,
}

/// ミニマップの描画 (四角を直接塗る。1 行を数 px の高さで、色の付いた文字のまとまりを横棒にする)
struct MinimapEl {
    runs: Vec<Run>,
    /// 表示中の範囲 (ミニマップの行で、先頭と行数)
    viewport: (f32, f32),
    bounds: Rc<Cell<Bounds<Pixels>>>,
}

impl Element for MinimapEl {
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
        (window.request_layout(style, [], cx), ())
    }
    fn prepaint(&mut self, _id: Option<&GlobalElementId>, _i: Option<&InspectorElementId>, bounds: Bounds<Pixels>, _r: &mut (), _w: &mut Window, _cx: &mut App) {
        self.bounds.set(bounds);
    }
    fn paint(&mut self, _id: Option<&GlobalElementId>, _i: Option<&InspectorElementId>, bounds: Bounds<Pixels>, _r: &mut (), _p: &mut (), window: &mut Window, _cx: &mut App) {
        // 今見ている範囲 (うっすら明るく)
        let (vs, vn) = self.viewport;
        let vp = Bounds::new(point(bounds.origin.x, bounds.origin.y + px(vs * ROW_H)), size(bounds.size.width, px((vn * ROW_H).max(6.0))));
        window.paint_quad(fill(vp, rgba((c_text() << 8) | 0x18)));
        for r in &self.runs {
            let b = Bounds::new(point(bounds.origin.x + px(4.0 + r.x), bounds.origin.y + px(r.row as f32 * ROW_H)), size(px(r.w.max(1.0)), px(ROW_H - 0.6)));
            window.paint_quad(fill(b, rgba((r.color << 8) | 0xB0)));
        }
    }
}

impl EditorView {
    /// ミニマップの要素 (表示するときだけ Some)
    pub fn minimap_view(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !minimap_enabled() || self.media.is_some() {
            return None;
        }
        let area = self.area.get();
        let h = area.size.height.as_f32();
        if h < 40.0 {
            return None;
        }
        let total = self.buf.line_count();
        let capacity = ((h / ROW_H).floor() as usize).max(1);
        let lh = line_h();
        let off = self.scroll.0.borrow().base_handle.offset();
        let first_vis = (-off.y.as_f32() / lh).max(0.0);
        let vis_lines = h / lh;
        // 行数が多いときは、見ている位置に合わせて、ミニマップの窓をずらす
        let start = if total <= capacity { 0 } else { ((first_vis / (total as f32 - vis_lines).max(1.0)) * (total - capacity) as f32).round() as usize };
        let end = (start + capacity).min(total);
        let theme = th();
        let spans = self.spans.clone();
        let mut runs: Vec<Run> = vec![];
        for (row, line_no) in (start..end).enumerate() {
            let text = self.buf.line(line_no);
            if text.trim().is_empty() {
                continue;
            }
            let b0 = self.buf.char_to_byte(self.buf.line_start(line_no));
            let mut si = spans.partition_point(|s| s.end <= b0);
            let (mut byte, mut x) = (b0, 0usize);
            let mut cur: Option<(usize, u32)> = None; // (開始 x, 色)
            let flush = |runs: &mut Vec<Run>, cur: &mut Option<(usize, u32)>, x_end: usize| {
                if let Some((x0, color)) = cur.take() {
                    runs.push(Run { row: row as u32, x: x0 as f32 * COL_W, w: (x_end - x0) as f32 * COL_W, color });
                }
            };
            for ch in text.chars() {
                let w = if ch == '\t' { tab() } else { cell_width(ch).max(1) };
                if x >= (MM_W - 8.0) as usize {
                    break;
                }
                while si < spans.len() && spans[si].end <= byte {
                    si += 1;
                }
                if ch == ' ' || ch == '\t' {
                    flush(&mut runs, &mut cur, x);
                } else {
                    let color = if si < spans.len() && spans[si].start <= byte { theme.syntax_color(ke_syntax::SCOPES[spans[si].scope as usize]) } else { theme.text_muted };
                    match cur {
                        Some((_, c)) if c == color => {}
                        _ => {
                            flush(&mut runs, &mut cur, x);
                            cur = Some((x, color));
                        }
                    }
                }
                byte += ch.len_utf8();
                x += w;
            }
            flush(&mut runs, &mut cur, x.min((MM_W - 8.0) as usize));
        }
        let viewport = ((first_vis - start as f32).max(0.0), vis_lines.min(capacity as f32));
        let el = MinimapEl { runs, viewport, bounds: self.mm_bounds.clone() };
        let bounds = self.mm_bounds.clone();
        let first_line = start;
        let go = move |this: &mut Self, y: f32, cx: &mut Context<Self>| {
            let b = bounds.get();
            let row = ((y - b.origin.y.as_f32()) / ROW_H).max(0.0) as usize;
            this.scroll.scroll_to_item((first_line + row).min(this.buf.line_count().saturating_sub(1)), ScrollStrategy::Center);
            cx.notify();
        };
        let go2 = go.clone();
        Some(
            div()
                .id("minimap")
                .absolute()
                .top_0()
                .right_0()
                .w(px(MM_W))
                .h_full()
                .cursor_pointer()
                .child(el)
                .on_mouse_down(MouseButton::Left, cx.listener(move |this, ev: &MouseDownEvent, _w, cx| {
                    cx.stop_propagation();
                    go(this, ev.position.y.as_f32(), cx);
                }))
                .on_mouse_move(cx.listener(move |this, ev: &MouseMoveEvent, _w, cx| {
                    if ev.dragging() {
                        go2(this, ev.position.y.as_f32(), cx);
                    }
                }))
                .into_any_element(),
        )
    }
}
