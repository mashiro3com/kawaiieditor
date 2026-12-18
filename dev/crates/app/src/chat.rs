//! チャット: Claude Code / Google Gemini / Codex の CLI に、質問を 1 回ずつ渡して、答えを表示する。
//! 実行は読み取り専用の既定のまま (ファイルの書き換えや、コマンド実行の許可は、こちらからは出さない)。
use super::*;
use crate::theme_glue::*;
use std::io::Read;
use std::sync::{Arc, Mutex};

pub const AGENTS: [(&str, &str); 3] = [("Claude Code", "claude"), ("Gemini", "gemini"), ("Codex", "codex")];

#[derive(Default)]
pub struct Run {
    pub bytes: Vec<u8>,
    pub err: Vec<u8>,
    pub done: bool,
    pub ok: bool,
}

pub struct Chat {
    pub open: bool,
    pub agent: usize,
    /// (自分の発言か, 本文)
    pub msgs: Vec<(bool, String)>,
    pub run: Option<Arc<Mutex<Run>>>,
    pub field: Entity<TextField>,
    /// エージェントごとに、会話を続けているか (Claude は --continue で続ける)
    pub continued: [bool; 3],
    pub scroll: ScrollHandle,
}

/// PATH から実行ファイルを探す (.exe / .cmd / .bat)
pub fn find_exe(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        for ext in ["exe", "cmd", "bat"] {
            let p = dir.join(format!("{name}.{ext}"));
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

/// 引数の作り方 (エージェントごと)
pub fn build_args(agent: usize, prompt: &str, continued: bool, full: bool) -> Vec<String> {
    let s = |x: &str| x.to_string();
    match agent {
        0 => {
            let mut v = vec![s("-p"), prompt.to_string()];
            if continued {
                v.push(s("--continue"));
            }
            // edit: ファイルの編集は確認なし。full: コマンド実行も含め、すべて確認なし
            if full {
                v.push(s("--dangerously-skip-permissions"));
            } else {
                v.extend([s("--permission-mode"), s("acceptEdits")]);
            }
            v
        }
        1 => {
            let mut v = vec![s("-p"), prompt.to_string()];
            v.extend(if full { [s("--approval-mode"), s("yolo")] } else { [s("--approval-mode"), s("auto_edit")] });
            v
        }
        _ => {
            let mut v = vec![s("exec"), s("--skip-git-repo-check")];
            v.push(if full { s("--dangerously-bypass-approvals-and-sandbox") } else { s("--full-auto") });
            v.extend([s("--"), prompt.to_string()]);
            v
        }
    }
}

impl Chat {
    pub fn new(cx: &mut Context<Shell>) -> Chat {
        Chat { open: false, agent: 0, msgs: vec![], run: None, field: cx.new(|cx| TextField::new(tr("質問を入力 (Enter で送信)"), cx)), continued: [false; 3], scroll: ScrollHandle::new() }
    }
}

impl Shell {
    pub(crate) fn toggle_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.chat.open = !self.chat.open;
        if self.chat.open {
            let fh = self.chat.field.read(cx).focus.clone();
            window.focus(&fh, cx);
        } else {
            self.focus_editor(window, cx);
        }
        cx.notify();
    }

    /// 入力欄の内容を、選んだエージェントへ送る
    pub(crate) fn chat_send(&mut self, cx: &mut Context<Self>) {
        if self.chat.run.is_some() {
            return;
        }
        let prompt = self.chat.field.read(cx).text.trim().to_string();
        if prompt.is_empty() {
            return;
        }
        self.chat.field.update(cx, |f, cx| f.set_text("", cx));
        self.chat.msgs.push((true, prompt.clone()));
        let agent = self.chat.agent;
        let (name, exe) = AGENTS[agent];
        let Some(exe_path) = find_exe(exe) else {
            self.chat.msgs.push((false, format!("{name} が見つかりません (PATH に `{exe}` がありません)。先に、{name} の CLI を入れてください")));
            cx.notify();
            return;
        };
        let args = build_args(agent, &prompt, self.chat.continued[agent], self.prefs.settings.chat.permission == "full");
        self.chat.continued[agent] = true;
        let cwd = if self.folder_open { self.root.clone() } else { std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default() };
        let run = Arc::new(Mutex::new(Run::default()));
        self.chat.run = Some(run.clone());
        self.chat.msgs.push((false, String::new()));
        std::thread::spawn(move || {
            let mut cmd = std::process::Command::new(&exe_path);
            cmd.args(&args).current_dir(&cwd).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x0800_0000); // コンソール窓を出さない
            }
            match cmd.spawn() {
                Ok(mut child) => {
                    let mut err = child.stderr.take();
                    let r2 = run.clone();
                    let t = std::thread::spawn(move || {
                        let mut b = vec![];
                        if let Some(e) = &mut err {
                            let _ = e.read_to_end(&mut b);
                        }
                        r2.lock().unwrap().err = b;
                    });
                    if let Some(mut out) = child.stdout.take() {
                        let mut buf = [0u8; 4096];
                        while let Ok(n) = out.read(&mut buf) {
                            if n == 0 {
                                break;
                            }
                            run.lock().unwrap().bytes.extend_from_slice(&buf[..n]);
                        }
                    }
                    let ok = child.wait().map(|s| s.success()).unwrap_or(false);
                    let _ = t.join();
                    let mut r = run.lock().unwrap();
                    r.ok = ok;
                    r.done = true;
                }
                Err(e) => {
                    let mut r = run.lock().unwrap();
                    r.err = format!("起動できません: {e}").into_bytes();
                    r.done = true;
                }
            }
        });
        // 出力を画面へ流す
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(std::time::Duration::from_millis(100)).await;
            let Ok(done) = this.update(cx, |t, cx| t.chat_poll(cx)) else { break };
            if done {
                break;
            }
        })
        .detach();
        cx.notify();
    }

    /// 出力を取り込む。終わっていたら true
    fn chat_poll(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(run) = self.chat.run.clone() else { return true };
        let (text, done, ok, err) = {
            let r = run.lock().unwrap();
            (String::from_utf8_lossy(&r.bytes).to_string(), r.done, r.ok, String::from_utf8_lossy(&r.err).to_string())
        };
        let mut body = text.trim_end().to_string();
        if done && (!ok || body.is_empty()) && !err.trim().is_empty() {
            if !body.is_empty() {
                body.push_str("\n\n");
            }
            body.push_str(err.trim());
        }
        if done && body.is_empty() {
            body = format!("({})", tr("応答がありません"));
        }
        if let Some(last) = self.chat.msgs.last_mut() {
            last.1 = body;
        }
        if done {
            self.chat.run = None;
        }
        self.chat.scroll.scroll_to_bottom();
        cx.notify();
        done
    }

    pub(crate) fn chat_el(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        if !self.chat.open {
            return None;
        }
        let busy = self.chat.run.is_some();
        let mut tabs = div().flex().gap_1();
        for (i, (name, exe)) in AGENTS.iter().enumerate() {
            let on = i == self.chat.agent;
            let has = find_exe(exe).is_some();
            tabs = tabs.child(
                div()
                    .id(("chat-agent", i))
                    .px_2()
                    .h(px(24.0))
                    .flex()
                    .items_center()
                    .rounded_sm()
                    .cursor_pointer()
                    .bg(if on { rgb(c_border()) } else { rgba(0) })
                    .text_color(rgb(if on { c_text() } else if has { c_muted() } else { c_border() }))
                    .hover(|s| s.bg(rgb(c_border())))
                    .child(name.to_string())
                    .on_click(cx.listener(move |this, _, _w, cx| {
                        this.chat.agent = i;
                        cx.notify();
                    })),
            );
        }
        let mut list = div().id("chat-list").flex_1().min_h_0().overflow_y_scroll().track_scroll(&self.chat.scroll).flex().flex_col().gap_3().p_3();
        if self.chat.msgs.is_empty() {
            let (name, exe) = AGENTS[self.chat.agent];
            let note = if find_exe(exe).is_some() { format!("{name} に質問できます") } else { format!("{name} が見つかりません。`{exe}` を PATH に入れてください") };
            list = list.child(div().text_color(rgb(c_muted())).child(note));
        }
        for (mine, text) in &self.chat.msgs {
            list = list.child(if *mine {
                div().self_end().max_w(px(300.0)).px_3().py_2().rounded_md().bg(rgb(c_border())).child(text.clone())
            } else {
                div().text_color(rgb(c_text())).child(if text.is_empty() { tr("考え中…").to_string() } else { text.clone() })
            });
        }
        Some(
            div()
                .w(px(380.0))
                .flex_none()
                .flex()
                .flex_col()
                .bg(bga(c_surface()))
                .border_l_1()
                .border_color(rgb(c_border()))
                .text_size(px(13.0))
                .child(
                    div()
                        .h(px(34.0))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_between()
                        .px_2()
                        .border_b_1()
                        .border_color(rgb(c_border()))
                        .child(div().px_2().text_color(rgb(c_text())).child("AI チャット"))
                        .child(
                            div()
                                .flex()
                                .gap_1()
                                .child(div().id("chat-new").px_2().h(px(22.0)).flex().items_center().rounded_sm().cursor_pointer().text_color(rgb(c_muted())).hover(|s| s.bg(rgb(c_border()))).child("＋").on_click(cx.listener(|this, _, _w, cx| {
                                    if this.chat.run.is_none() {
                                        this.chat.msgs.clear();
                                        this.chat.continued = [false; 3];
                                        cx.notify();
                                    }
                                })))
                                .child(div().id("chat-close").w(px(22.0)).h(px(22.0)).flex().items_center().justify_center().rounded_sm().cursor_pointer().hover(|s| s.bg(rgb(c_border()))).child("×").on_click(cx.listener(|this, _, w, cx| this.toggle_chat(w, cx)))),
                        ),
                )
                .child(list)
                .child(
                    div()
                        .flex_none()
                        .m_2()
                        .p_2()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .rounded_md()
                        .bg(rgb(c_bg()))
                        .border_1()
                        .border_color(rgb(if busy { c_border() } else { c_accent() }))
                        .child(div().h(px(26.0)).flex().items_center().child(self.chat.field.clone()))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(tabs)
                                .child(
                                    div()
                                        .id("chat-send")
                                        .w(px(26.0))
                                        .h(px(26.0))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .rounded_full()
                                        .cursor_pointer()
                                        .bg(rgb(if busy { c_border() } else { c_accent() }))
                                        .text_color(rgb(c_bg()))
                                        .child("↑")
                                        .on_click(cx.listener(|this, _, _w, cx| this.chat_send(cx))),
                                ),
                        ),
                ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::build_args;

    #[test]
    fn args_per_agent() {
        assert_eq!(build_args(0, "hi", false, false), vec!["-p", "hi", "--permission-mode", "acceptEdits"]);
        assert_eq!(build_args(0, "hi", true, true), vec!["-p", "hi", "--continue", "--dangerously-skip-permissions"]);
        assert_eq!(build_args(1, "hi", true, false), vec!["-p", "hi", "--approval-mode", "auto_edit"]);
        assert_eq!(build_args(2, "-x", false, false), vec!["exec", "--skip-git-repo-check", "--full-auto", "--", "-x"]);
    }
}
