//! 下部パネル (問題 / 参照) と、リネームの入力欄。
use crate::theme_glue::*;
use super::*;

#[derive(Clone, Copy, PartialEq)]
pub enum PanelMode {
    Problems,
    References,
    Terminal,
}

#[derive(Clone)]
pub struct RefRow {
    pub path: PathBuf,
    pub line: usize,
    pub col: usize,
    pub text: String,
}

pub struct RenameState {
    pub editor: Entity<EditorView>,
    pub path: PathBuf,
    pub pos: (u32, u32),
    pub old: String,
}

#[derive(Clone)]
struct PRow {
    path: PathBuf,
    line: usize,
    col: usize,
    sev: u8,
    msg: String,
}

impl Shell {
    fn problem_rows(&self, cx: &App) -> Vec<PRow> {
        let mut rows = vec![];
        for t in &self.tabs {
            for d in &t.editor.read(cx).diags {
                if d.severity <= 2 {
                    rows.push(PRow { path: t.path.clone(), line: d.line, col: d.c0, sev: d.severity, msg: d.message.lines().next().unwrap_or("").to_string() });
                }
            }
        }
        rows.sort_by_key(|r| (r.sev, r.path.clone(), r.line));
        rows
    }

    pub(crate) fn jump_to(&mut self, path: PathBuf, line: usize, col: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.open_file(path, window, cx);
        if let Some(t) = self.tabs.get(self.active) {
            t.editor.update(cx, |e, cx| e.goto_range(line, col, 0, cx));
        }
    }

    /// 参照の結果をパネルに出す
    pub(crate) fn show_references(&mut self, locs: Vec<lt::Location>, cx: &mut Context<Self>) {
        let mut rows: Vec<RefRow> = vec![];
        for l in locs.into_iter().take(300) {
            let Some(path) = ke_lsp::uri_to_path(l.uri.as_str()) else { continue };
            let line = l.range.start.line as usize;
            // 表示用に、その行の文字列を読む (開いているタブはその本文から)
            let text = match self.tabs.iter().find(|t| t.path == path) {
                Some(t) => t.editor.read(cx).buf.line(line.min(t.editor.read(cx).buf.line_count() - 1)),
                None => std::fs::read(&path).map(|b| ke_text::decode_bytes(&b).0.lines().nth(line).unwrap_or("").to_string()).unwrap_or_default(),
            };
            let col = text.chars().count().min(editor::diag::utf16_to_col(&text, l.range.start.character as usize));
            rows.push(RefRow { path, line, col, text: text.trim().to_string() });
        }
        self.refs = rows;
        self.panel = true;
        self.panel_mode = PanelMode::References;
        cx.notify();
    }

    pub(crate) fn panel_el(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        if !self.panel {
            return None;
        }
        let mode = self.panel_mode;
        let problems = self.problem_rows(cx);
        let refs = self.refs.clone();
        let root = self.root.clone();
        let tab = |id: &'static str, label: String, on: bool, m: PanelMode, cx: &mut Context<Self>| {
            div()
                .id(id)
                .px_3()
                .h(px(28.0))
                .flex()
                .items_center()
                .cursor_pointer()
                .border_b_2()
                .border_color(if on { rgb(c_accent()) } else { rgba(0) })
                .text_color(rgb(if on { c_text() } else { c_muted() }))
                .child(label)
                .on_click(cx.listener(move |this, _, w, cx| this.show_panel(m, w, cx)))
        };
        let n = match mode {
            PanelMode::Problems => problems.len(),
            PanelMode::References => refs.len(),
            PanelMode::Terminal => 0,
        };
        Some(
            div()
                .h(px(self.panel_h))
                .relative()
                .child(div().id("panel-grip").absolute().top(px(-3.0)).left_0().w_full().h(px(6.0)).cursor(CursorStyle::ResizeUpDown).on_mouse_down(MouseButton::Left, cx.listener(|this, _, _w, cx| {
                    this.panel_drag = true;
                    cx.notify();
                })))
                .flex_none()
                .flex()
                .flex_col()
                .bg(bga(c_surface()))
                .border_t_1()
                .border_color(rgb(c_border()))
                .text_size(px(12.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .child(tab("pt-term", tr("ターミナル").to_string(), mode == PanelMode::Terminal, PanelMode::Terminal, cx))
                        .child(tab("pt-problems", format!("{} ({})", tr("問題"), problems.len()), mode == PanelMode::Problems, PanelMode::Problems, cx))
                        .child(tab("pt-refs", format!("{} ({})", tr("参照"), refs.len()), mode == PanelMode::References, PanelMode::References, cx))
                        .child(div().ml_auto().flex().items_center().gap_2().children((mode == PanelMode::Terminal).then(|| {
                            div()
                                .id("term-new")
                                .w(px(22.0))
                                .h(px(22.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_sm()
                                .cursor_pointer()
                                .hover(|s| s.bg(rgb(c_border())))
                                .child("＋")
                                .on_click(cx.listener(|this, _, w, cx| this.add_terminal(w, cx)))
                        })).child(
                            div()
                                .id("panel-close")
                                .mr_2()
                                .w(px(22.0))
                                .h(px(22.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_sm()
                                .cursor_pointer()
                                .hover(|s| s.bg(rgb(c_border())))
                                .child("×")
                                .on_click(cx.listener(|this, _, _w, cx| {
                                    this.panel = false;
                                    cx.notify();
                                })),
                        )),
                )
                .child(if mode == PanelMode::Terminal {
                    let mut row = div().flex_1().min_h_0().flex();
                    if let Some(t) = self.terminals.get(self.term_active) {
                        row = row.child(div().flex_1().min_w_0().child(t.clone()));
                    } else {
                        row = row.child(div().flex_1().p_3().text_color(rgb(c_muted())).child(tr("ターミナルがありません。右上の ＋ か Ctrl+` で開きます")));
                    }
                    if !self.terminals.is_empty() {
                        let mut list = div().w(px(150.0)).flex_none().flex().flex_col().border_l_1().border_color(rgb(c_border())).py_1();
                        for (i, t) in self.terminals.iter().enumerate() {
                            let on = i == self.term_active;
                            list = list.child(
                                div()
                                    .id(("term-item", i))
                                    .h(px(24.0))
                                    .px_2()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .cursor_pointer()
                                    .bg(if on { rgb(c_border()) } else { rgba(0) })
                                    .hover(|s| s.bg(rgb(c_border())))
                                    .text_color(rgb(if on { c_text() } else { c_muted() }))
                                    .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().child(format!("▸ {}", t.read(cx).shell_name.split(" (").next().unwrap_or(""))))
                                    .child(div().id(("term-x", i)).w(px(18.0)).h(px(18.0)).flex().items_center().justify_center().rounded_sm().hover(|s| s.bg(rgb(c_surface()))).child("×").on_click(cx.listener(move |this, _, w, cx| {
                                        cx.stop_propagation();
                                        this.close_terminal(i, w, cx);
                                    })))
                                    .on_click(cx.listener(move |this, _, w, cx| {
                                        this.term_active = i;
                                        let fh = this.terminals[i].read(cx).focus.clone();
                                        w.focus(&fh, cx);
                                        cx.notify();
                                    })),
                            );
                        }
                        row = row.child(list);
                    }
                    row.into_any_element()
                } else {
                    uniform_list(
                        "panel-rows",
                        n,
                        cx.processor(move |_this, range: Range<usize>, _w, cx| {
                            range
                                .map(|i| {
                                    let (path, line, col, head, body, color) = if mode == PanelMode::Problems {
                                        let r = &problems[i];
                                        (r.path.clone(), r.line, r.col, if r.sev == 1 { "●" } else { "▲" }.to_string(), r.msg.clone(), if r.sev == 1 { 0xff6b6b } else { 0xffd43b })
                                    } else {
                                        let r = &refs[i];
                                        (r.path.clone(), r.line, r.col, String::new(), r.text.clone(), c_muted())
                                    };
                                    let rel = path.strip_prefix(&root).unwrap_or(&path).to_string_lossy().replace(std::path::MAIN_SEPARATOR, "/");
                                    let p2 = path.clone();
                                    div()
                                        .id(("prow", i))
                                        .h(px(22.0))
                                        .px_3()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .cursor_pointer()
                                        .hover(|s| s.bg(rgb(c_border())))
                                        .child(div().w(px(14.0)).text_color(rgb(color)).child(head))
                                        .child(div().text_color(rgb(if mode == PanelMode::Problems { c_text() } else { 0xd0bfff })).child(body))
                                        .child(div().ml_auto().text_color(rgb(c_muted())).child(format!("{rel}:{}", line + 1)))
                                        .on_click(cx.listener(move |this, _, w, cx| this.jump_to(p2.clone(), line, col, w, cx)))
                                })
                                .collect::<Vec<_>>()
                        }),
                    )
                    .track_scroll(&self.panel_scroll)
                    .flex_1()
                    .into_any_element()
                })
        )
    }

    // ---- リネーム ----
    pub(crate) fn open_rename(&mut self, ed: &Entity<EditorView>, window: &mut Window, cx: &mut Context<Self>) {
        let (path, pos, word) = {
            let e = ed.read(cx);
            (e.path.clone(), e.lsp_position(), e.word_at_cursor())
        };
        let Some(path) = path else { return };
        if word.is_empty() {
            return;
        }
        self.rename = Some(RenameState { editor: ed.clone(), path, pos, old: word.clone() });
        self.rename_field.update(cx, |f, cx| f.set_text(&word, cx));
        // 開発用: KE_DEV_RENAME_TO があれば、入力欄を出さずにそのまま実行する
        if let Ok(to) = std::env::var("KE_DEV_RENAME_TO") {
            self.rename_field.update(cx, |f, cx| f.set_text(&to, cx));
            self.submit_rename(window, cx);
            return;
        }
        let fh = self.rename_field.read(cx).focus.clone();
        window.focus(&fh, cx);
        cx.notify();
    }

    pub(crate) fn on_rename_field(&mut self, ev: &FieldEvent, window: &mut Window, cx: &mut Context<Self>) {
        match ev {
            FieldEvent::Escape => {
                self.rename = None;
                self.focus_editor(window, cx);
                cx.notify();
            }
            FieldEvent::Submit(_) => self.submit_rename(window, cx),
            _ => {}
        }
    }

    fn submit_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let new = self.rename_field.read(cx).text.trim().to_string();
        let Some(r) = self.rename.take() else { return };
        self.focus_editor(window, cx);
        if new.is_empty() || new == r.old {
            cx.notify();
            return;
        }
        self.request_rename(&r, &new, cx);
        cx.notify();
    }

    pub(crate) fn rename_el(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let r = self.rename.as_ref()?;
        Some(
            div().absolute().size_full()
            .child(div().absolute().size_full().block_mouse_except_scroll().on_mouse_down(MouseButton::Left, cx.listener(|this, _, w, cx| {
                this.rename = None;
                this.focus_editor(w, cx);
                cx.notify();
            })))
            .child(
            div().absolute().top(px(40.0)).w_full().flex().justify_center().child(
                div()
                    .w(px(460.0))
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
                    .child(div().text_size(px(11.0)).text_color(rgb(c_muted())).child(format!("「{}」の名前を変更 (Enter で実行 / Esc で中止)", r.old)))
                    .child(div().h(px(30.0)).px_2().rounded_sm().bg(rgb(c_bg())).border_1().border_color(rgb(c_accent())).child(self.rename_field.clone())),
            ),
            ),
        )
    }
}

impl Shell {
    /// パネルを開いて、指定のタブを表示する (ターミナルは、開いたままのものがあればそれに入力を向ける。無ければ 0 個のまま)
    pub(crate) fn show_panel(&mut self, mode: PanelMode, window: &mut Window, cx: &mut Context<Self>) {
        self.panel = true;
        self.panel_mode = mode;
        if mode == PanelMode::Terminal {
            if let Some(t) = self.terminals.get(self.term_active) {
                let fh = t.read(cx).focus.clone();
                window.focus(&fh, cx);
            }
        }
        cx.notify();
    }

    /// Ctrl+J: パネルの表示 / 非表示
    pub(crate) fn toggle_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.panel {
            self.panel = false;
            self.focus_editor(window, cx);
            cx.notify();
        } else {
            let mode = self.panel_mode;
            self.show_panel(mode, window, cx);
        }
    }

    /// Ctrl+` : ターミナルを表示する (1 つも無ければ、新しく開く)
    pub(crate) fn focus_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.terminals.is_empty() {
            self.add_terminal(window, cx);
        } else {
            self.show_panel(PanelMode::Terminal, window, cx);
        }
    }

    /// 新しいターミナルを開いて、入力を向ける
    pub(crate) fn add_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.new_terminal(cx);
        self.show_panel(PanelMode::Terminal, window, cx);
    }

    /// 設定のシェルで、新しいターミナルを作る (表示はしない)
    pub(crate) fn new_terminal(&mut self, cx: &mut Context<Self>) {
        let pref = self.prefs.settings.terminal.shell.clone();
        let Some(spec) = ke_term::choose_shell(&pref, &self.shells.iter().map(|s| (*s).clone()).collect::<Vec<_>>()) else { return };
        let name = self.shells.iter().find(|s| s.spec == spec).map(|s| s.name.to_string()).unwrap_or_default();
        let cwd = if self.folder_open { Some(self.root.clone()) } else { std::env::var_os("USERPROFILE").map(PathBuf::from) };
        let view = cx.new(|cx| terminal::TerminalView::new(cx));
        // exit などでシェルが終わったら、そのターミナルを閉じる
        cx.subscribe(&view, |this, v, ev: &terminal::TerminalEvent, cx| match ev {
            terminal::TerminalEvent::Exited => {
                if let Some(i) = this.terminals.iter().position(|t| t == &v) {
                    this.remove_terminal(i, cx);
                    this.term_closed = true;
                }
            }
        })
        .detach();
        view.update(cx, |t, cx| t.start(&spec, &name, cwd, cx));
        self.terminals.push(view);
        self.term_active = self.terminals.len() - 1;
        cx.notify();
    }

    fn remove_terminal(&mut self, i: usize, cx: &mut Context<Self>) {
        if i >= self.terminals.len() {
            return;
        }
        self.terminals.remove(i);
        if self.term_active >= i && self.term_active > 0 {
            self.term_active -= 1;
        }
        cx.notify();
    }

    /// ターミナルを閉じる (×)
    pub(crate) fn close_terminal(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.remove_terminal(i, cx);
        match self.terminals.get(self.term_active) {
            Some(t) => {
                let fh = t.read(cx).focus.clone();
                window.focus(&fh, cx);
            }
            None => self.focus_editor(window, cx),
        }
    }
}
