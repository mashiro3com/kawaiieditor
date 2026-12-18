//! 分割表示: 右側に、Markdown のプレビュー、または別のファイルを並べる。
use super::*;
use crate::markdown;
use crate::theme_glue::*;

/// 右側のペイン
pub enum Split {
    /// Markdown のプレビュー (元のファイル, 表示)
    Preview(PathBuf, Entity<PreviewView>),
    /// 別のファイルを並べる (左, 右)。クリックしたほうが、操作の対象 (active) になる
    Tab(PathBuf, PathBuf),
}

/// Markdown のプレビュー。元のエディタを見て、編集のたびに作り直す
pub struct PreviewView {
    src: Entity<EditorView>,
    base: PathBuf,
    version: u64,
    blocks: Vec<markdown::Block>,
}

impl PreviewView {
    pub fn new(src: Entity<EditorView>, base: PathBuf, cx: &mut Context<Self>) -> Self {
        cx.observe(&src, |this, src, cx| {
            let (v, text) = {
                let e = src.read(cx);
                (e.buf.version(), None::<String>.or_else(|| (e.buf.version() != this.version).then(|| e.buf.text())))
            };
            if let Some(t) = text {
                this.version = v;
                this.blocks = markdown::parse(&t);
                cx.notify();
            }
        })
        .detach();
        let (version, blocks) = {
            let e = src.read(cx);
            (e.buf.version(), markdown::parse(&e.buf.text()))
        };
        PreviewView { src, base, version, blocks }
    }
}

impl Render for PreviewView {
    fn render(&mut self, _w: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let _ = &self.src;
        div().id("md-preview").size_full().overflow_y_scroll().bg(rgb(c_editor_bg())).child(div().p_5().max_w(px(900.0)).child(markdown::render(&self.blocks, &self.base, false)))
    }
}

fn is_markdown(p: &std::path::Path) -> bool {
    matches!(p.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref(), Some("md" | "markdown" | "mdx"))
}

/// タブのドラッグ (tabs の番号)
#[derive(Clone)]
pub struct DragTab(pub usize, pub String);

/// ドラッグ中に、カーソルについてくる小さな表示
pub struct TabGhost(pub String);

impl Render for TabGhost {
    fn render(&mut self, _w: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div().px_3().py_1().rounded_sm().bg(rgb(c_surface())).border_1().border_color(rgb(c_accent())).text_size(px(13.0)).text_color(rgb(c_text())).child(self.0.clone())
    }
}

impl Shell {
    /// 今のタブの所属グループ (新しく開いたファイルは、そこに入る)
    pub(crate) fn cur_group(&self) -> usize {
        match self.split {
            Some(Split::Tab(..)) => self.tabs.get(self.active).map(|t| t.group).unwrap_or(0),
            _ => 0,
        }
    }

    fn unsplit(&mut self) {
        self.split = None;
        for t in &mut self.tabs {
            t.group = 0;
        }
    }

    /// コマンド: Markdown プレビューを右に開く
    pub(crate) fn open_preview(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let Some(t) = self.tabs.get(self.active) else {
            self.notify_user("Markdown ファイルを開いてください", cx);
            return;
        };
        if !is_markdown(&t.path) {
            self.notify_user("Markdown (.md) のファイルで使えます", cx);
            return;
        }
        let (path, src) = (t.path.clone(), t.editor.clone());
        let base = path.parent().map(|p| p.to_path_buf()).unwrap_or_default();
        let view = cx.new(|cx| PreviewView::new(src, base, cx));
        self.unsplit();
        self.split = Some(Split::Preview(path, view));
        cx.notify();
    }

    /// コマンド: エディターを右に分割 (別のファイルを右へ)。分割中なら、解除する
    pub(crate) fn toggle_split(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if self.split.is_some() {
            self.unsplit();
            cx.notify();
            return;
        }
        if self.tabs.len() < 2 {
            self.notify_user("分割するには、ファイルを 2 つ以上開いてください (Markdown は「Markdown プレビュー」で分割できます)", cx);
            return;
        }
        let j = (self.active + 1) % self.tabs.len();
        self.tabs[j].group = 1;
        self.split = Some(Split::Tab(self.tabs[self.active].path.clone(), self.tabs[j].path.clone()));
        cx.notify();
    }

    /// そのグループの、今見せるタブ (無ければ None)
    fn group_first(&self, g: usize, except: Option<usize>) -> Option<usize> {
        self.tabs.iter().enumerate().find(|(i, t)| t.group == g && Some(*i) != except).map(|(i, _)| i)
    }

    /// タブを切り替えたとき、そのグループの表示を合わせる
    pub(crate) fn split_on_activate(&mut self, i: usize) {
        let Some(t) = self.tabs.get(i) else { return };
        let (g, p) = (t.group, t.path.clone());
        if let Some(Split::Tab(l, r)) = &mut self.split {
            if g == 0 {
                *l = p;
            } else {
                *r = p;
            }
        }
    }

    /// タブを閉じる前に呼ぶ。分割の表示を直す (グループが空になったら解除)
    pub(crate) fn split_on_close(&mut self, i: usize) {
        let Some(t) = self.tabs.get(i) else { return };
        let (g, path) = (t.group, t.path.clone());
        match &self.split {
            Some(Split::Preview(p, _)) if *p == path => self.split = None,
            Some(Split::Tab(..)) => {
                let repl = self.group_first(g, Some(i));
                if let Some(j) = repl {
                    let np = self.tabs[j].path.clone();
                    if let Some(Split::Tab(l, r)) = &mut self.split {
                        let slot = if g == 0 { l } else { r };
                        if *slot == path {
                            *slot = np;
                        }
                    }
                } else {
                    self.split = None;
                    for (k, t) in self.tabs.iter_mut().enumerate() {
                        if k != i {
                            t.group = 0;
                        }
                    }
                }
            }
            _ => {}
        }
    }

    /// エディタ領域の左右の半分に、ドロップできる帯を重ねる (ドラッグ中だけ色が付く)
    pub(crate) fn drop_zones(&self, area: AnyElement, cx: &mut Context<Self>) -> AnyElement {
        let zone = |right: bool, cx: &mut Context<Self>| {
            let d = div().absolute().top_0().bottom_0().w_1_2().drag_over::<DragTab>(|s, _, _, _| s.bg(rgba((c_accent() << 8) | 0x38)).border_2().border_color(rgb(c_accent())));
            let d = if right { d.right_0() } else { d.left_0() };
            d.on_drop(cx.listener(move |this, d: &DragTab, w, cx| this.drop_tab(d.0, right, w, cx)))
        };
        div().size_full().relative().child(area).child(zone(false, cx)).child(zone(true, cx)).into_any_element()
    }

    /// タブを右 / 左の半分にドロップした (そのグループへ移す)
    pub(crate) fn drop_tab(&mut self, i: usize, right: bool, window: &mut Window, cx: &mut Context<Self>) {
        if i >= self.tabs.len() || self.tabs.len() < 2 {
            return;
        }
        let g = right as usize;
        let dropped = self.tabs[i].path.clone();
        match self.split {
            Some(Split::Tab(..)) => {
                let from = self.tabs[i].group;
                self.tabs[i].group = g;
                // 元のグループが空になったら、分割を解除する
                if from != g && self.group_first(from, None).is_none() {
                    self.unsplit();
                } else if from != g {
                    // 元のグループの表示を、残りのタブへ
                    let rest = self.group_first(from, None).map(|j| self.tabs[j].path.clone());
                    if let (Some(Split::Tab(l, r)), Some(p)) = (&mut self.split, rest) {
                        if from == 0 { *l = p } else { *r = p }
                    }
                }
            }
            _ => {
                // 分割していない (またはプレビュー中): 他のタブを反対側に残す
                self.split = None;
                for t in &mut self.tabs {
                    t.group = 1 - g;
                }
                self.tabs[i].group = g;
                let other = self.tabs.iter().find(|t| t.group != g).map(|t| t.path.clone()).unwrap_or_default();
                self.split = Some(if right { Split::Tab(other, dropped.clone()) } else { Split::Tab(dropped.clone(), other) });
            }
        }
        if let Some(Split::Tab(l, r)) = &mut self.split {
            if right { *r = dropped } else { *l = dropped }
        }
        self.active = i;
        let fh = self.tabs[i].editor.read(cx).focus.clone();
        window.focus(&fh, cx);
        cx.notify();
    }

    /// プレビューのタブ (VS Code と同じく、タブとして見せる)
    fn preview_bar(&self, path: &PathBuf, cx: &mut Context<Self>) -> Div {
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        div().h(px(34.0)).flex().flex_none().bg(bga(c_surface())).border_b_1().border_color(rgb(c_border())).text_size(px(13.0)).child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .px_3()
                .text_color(rgb(c_text()))
                .bg(rgb(c_editor_bg()))
                .border_t_2()
                .border_color(rgb(c_accent()))
                .child(format!("Preview {name}"))
                .child(
                    div()
                        .id("preview-close")
                        .w(px(16.0))
                        .h(px(16.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_sm()
                        .cursor_pointer()
                        .hover(|s| s.bg(rgb(c_border())))
                        .child("×")
                        .on_click(cx.listener(|this, _, _w, cx| {
                            this.split = None;
                            cx.notify();
                        })),
                ),
        )
    }

    /// エディタ領域 (タブ列つき)。分割していれば、それぞれのグループが自分のタブ列を持つ
    pub(crate) fn editor_area(&mut self, main: AnyElement, cx: &mut Context<Self>) -> AnyElement {
        let col = || div().flex_1().min_w_0().h_full().flex().flex_col();
        match &self.split {
            None => div().size_full().flex().flex_col().child(self.tab_bar(None, cx)).child(div().flex_1().min_h_0().child(main)).into_any_element(),
            Some(Split::Preview(path, view)) => {
                let (path, view) = (path.clone(), view.clone());
                let bar = self.preview_bar(&path, cx);
                div()
                    .size_full()
                    .flex()
                    .child(col().child(self.tab_bar(None, cx)).child(div().flex_1().min_h_0().child(main)))
                    .child(col().border_l_1().border_color(rgb(c_border())).child(bar).child(div().flex_1().min_h_0().child(view)))
                    .into_any_element()
            }
            Some(Split::Tab(l, r)) => {
                let find = |p: &PathBuf| self.tabs.iter().position(|t| &t.path == p);
                let (Some(li), Some(ri)) = (find(l), find(r)) else {
                    self.unsplit();
                    return div().size_full().flex().flex_col().child(self.tab_bar(None, cx)).child(div().flex_1().min_h_0().child(main)).into_any_element();
                };
                let act = self.active;
                let pane = |i: usize, g: usize, cx: &mut Context<Self>| {
                    col()
                        .capture_any_mouse_down(cx.listener(move |this, _, _w, cx| {
                            if this.active != i {
                                this.active = i;
                                cx.notify();
                            }
                        }))
                        .child(self.tab_bar(Some(g), cx))
                        .child(div().flex_1().min_h_0().child(self.tabs[i].editor.clone()))
                };
                let _ = act;
                let (left, right) = (pane(li, 0, cx), pane(ri, 1, cx));
                div().size_full().flex().child(left).child(right.border_l_1().border_color(rgb(c_border()))).into_any_element()
            }
        }
    }
}
