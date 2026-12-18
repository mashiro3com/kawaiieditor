//! シェルと LSP クライアントをつなぐ (サーバーの起動、文書の同期、診断の受け取り)。
use super::*;
use ke_lsp::lsp_types as lt;
use ke_syntax::Lang;
use serde_json::{json, Value};

#[derive(Clone, Copy)]
pub enum ReqKind {
    Definition,
    Hover,
    Completion,
    Format,
    References,
    Rename,
}

pub struct PendingReq {
    pub kind: ReqKind,
    pub rx: std::sync::mpsc::Receiver<Result<Value, String>>,
    pub editor: Entity<EditorView>,
}

pub enum LspSlot {
    Starting,
    Ready(ke_lsp::Client),
    Failed(String),
}

fn language_id(l: Lang) -> &'static str {
    match l {
        Lang::Rust => "rust",
        Lang::TypeScript => "typescript",
        Lang::Tsx => "typescriptreact",
        Lang::JavaScript => "javascript",
        Lang::Python => "python",
        Lang::C => "c",
        Lang::Cpp => "cpp",
        Lang::Go => "go",
        _ => "plaintext",
    }
}

/// 同じサーバーを使う言語は 1 つにまとめる (TypeScript / TSX / JavaScript)
fn server_key(l: Lang) -> &'static str {
    match l {
        Lang::TypeScript | Lang::Tsx | Lang::JavaScript => "TypeScript",
        Lang::C | Lang::Cpp => "C++",
        other => other.name(),
    }
}

impl Shell {
    /// この言語のサーバーが未起動なら、背景で起動する
    pub(crate) fn lsp_ensure(&mut self, lang: Lang, file: &Path, cx: &mut Context<Self>) {
        if !self.folder_open {
            return;
        }
        let key = server_key(lang);
        if self.lsp.contains_key(key) {
            return;
        }
        let Some((cmd, args)) = ke_lsp::default_server(key) else { return };
        self.lsp.insert(key, LspSlot::Starting);
        let root = project_root(file, &self.root);
        cx.spawn(async move |this, cx| {
            let res = cx.background_executor().spawn(async move { ke_lsp::Client::start(cmd, args, &root) }).await;
            let _ = this.update(cx, |t, cx| {
                match res {
                    Ok(c) => {
                        t.lsp.insert(key, LspSlot::Ready(c));
                    }
                    Err(e) => {
                        t.lsp.insert(key, LspSlot::Failed(e));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// 200ms ごとに、変更した文書をサーバーへ送り、届いた診断を反映する
    pub(crate) fn start_lsp_loop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| loop {
            cx.background_executor().timer(std::time::Duration::from_millis(100)).await;
            if this.update_in(cx, |t, window, cx| t.lsp_poll(window, cx)).is_err() {
                break;
            }
        })
        .detach();
    }

    /// 変更した文書をサーバーへ送る
    fn lsp_sync(&mut self, cx: &mut Context<Self>) {
        for t in &self.tabs {
            let e = t.editor.read(cx);
            let Some(lang) = e.lang else { continue };
            let Some(LspSlot::Ready(c)) = self.lsp.get(server_key(lang)) else { continue };
            let ver = e.buf.version();
            match self.lsp_sent.get(&t.path).copied() {
                None => {
                    c.did_open(&t.path, language_id(lang), 1, &e.buf.text());
                    self.lsp_sent.insert(t.path.clone(), (1, ver));
                }
                Some((sent, bv)) if bv != ver => {
                    c.did_change_full(&t.path, sent + 1, &e.buf.text());
                    self.lsp_sent.insert(t.path.clone(), (sent + 1, ver));
                }
                _ => {}
            }
        }
    }

    /// エディタからの依頼 (定義へ移動、ホバー、補完、整形) をサーバーへ送る
    pub(crate) fn on_editor_event(&mut self, ed: &Entity<EditorView>, ev: &EditorEvent, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(ev, EditorEvent::Rename) {
            self.open_rename(ed, window, cx);
            return;
        }
        if matches!(ev, EditorEvent::SaveAs) {
            self.save_as(ed.clone(), window, cx);
            return;
        }
        let (path, lang, pos) = {
            let e = ed.read(cx);
            (e.path.clone(), e.lang, e.lsp_position())
        };
        let (Some(path), Some(lang)) = (path, lang) else { return };
        self.lsp_sync(cx);
        let Some(LspSlot::Ready(c)) = self.lsp.get(server_key(lang)) else { return };
        let td = json!({"uri": ke_lsp::path_to_uri(&path)});
        let position = json!({"line": pos.0, "character": pos.1});
        let (kind, rx) = match ev {
            EditorEvent::Definition => (ReqKind::Definition, c.request("textDocument/definition", json!({"textDocument": td, "position": position}))),
            EditorEvent::Hover => (ReqKind::Hover, c.request("textDocument/hover", json!({"textDocument": td, "position": position}))),
            EditorEvent::Completion => (ReqKind::Completion, c.request("textDocument/completion", json!({"textDocument": td, "position": position, "context": {"triggerKind": 1}}))),
            EditorEvent::Format => (ReqKind::Format, c.request("textDocument/formatting", json!({"textDocument": td, "options": {"tabSize": 4, "insertSpaces": true}}))),
            EditorEvent::References => (ReqKind::References, c.request("textDocument/references", json!({"textDocument": td, "position": position, "context": {"includeDeclaration": true}}))),
            EditorEvent::Rename | EditorEvent::SaveAs => return,
        };
        self.lsp_pending.push(PendingReq { kind, rx, editor: ed.clone() });
    }

    /// 届いた応答を処理する
    fn lsp_responses(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        use std::sync::mpsc::TryRecvError;
        let mut done: Vec<(ReqKind, Entity<EditorView>, Value)> = vec![];
        self.lsp_pending.retain(|p| match p.rx.try_recv() {
            Ok(Ok(v)) => {
                done.push((p.kind, p.editor.clone(), v));
                false
            }
            Ok(Err(_)) | Err(TryRecvError::Disconnected) => false,
            Err(TryRecvError::Empty) => true,
        });
        for (kind, ed, v) in done {
            match kind {
                ReqKind::Definition => {
                    let loc = match serde_json::from_value::<lt::GotoDefinitionResponse>(v) {
                        Ok(lt::GotoDefinitionResponse::Scalar(l)) => Some((l.uri, l.range.start)),
                        Ok(lt::GotoDefinitionResponse::Array(a)) => a.into_iter().next().map(|l| (l.uri, l.range.start)),
                        Ok(lt::GotoDefinitionResponse::Link(a)) => a.into_iter().next().map(|l| (l.target_uri, l.target_selection_range.start)),
                        Err(_) => None,
                    };
                    if let Some((uri, pos)) = loc {
                        if let Some(p) = ke_lsp::uri_to_path(uri.as_str()) {
                            self.open_file(p, window, cx);
                            if let Some(t) = self.tabs.get(self.active) {
                                t.editor.update(cx, |e, cx| e.goto_lsp(pos, cx));
                            }
                        }
                    }
                }
                ReqKind::Hover => {
                    let text = serde_json::from_value::<lt::Hover>(v).ok().map(|h| editor::lsp_ui::hover_text(&h)).filter(|t| !t.trim().is_empty());
                    ed.update(cx, |e, cx| e.set_hover(text, cx));
                }
                ReqKind::Completion => {
                    let items = match serde_json::from_value::<lt::CompletionResponse>(v) {
                        Ok(lt::CompletionResponse::Array(a)) => a,
                        Ok(lt::CompletionResponse::List(l)) => l.items,
                        Err(_) => vec![],
                    };
                    ed.update(cx, |e, cx| e.open_completion(items, cx));
                }
                ReqKind::Format => {
                    let edits = serde_json::from_value::<Vec<lt::TextEdit>>(v).unwrap_or_default();
                    ed.update(cx, |e, cx| e.apply_text_edits(edits, cx));
                }
                ReqKind::References => {
                    let locs = serde_json::from_value::<Vec<lt::Location>>(v).unwrap_or_default();
                    self.show_references(locs, cx);
                }
                ReqKind::Rename => {
                    if let Ok(we) = serde_json::from_value::<lt::WorkspaceEdit>(v) {
                        for (path, edits) in lsp_edit::collect(we) {
                            // 開いているタブは本文を直接編集する (未保存の変更になり、元に戻せる)。それ以外はファイルに書く
                            let open = self.tabs.iter().find(|t| same_path(&t.path, &path)).map(|t| t.editor.clone());
                            match open {
                                Some(e) => e.update(cx, |e, cx| e.apply_text_edits(edits, cx)),
                                None => {
                                    let _ = lsp_edit::apply_to_file(&path, edits);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    fn lsp_poll(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.session_tick(window, cx);
        self.pkg_poll(cx);
        self.lsp_sync(cx);
        self.lsp_responses(window, cx);
        // 届いた通知
        let mut diags: Vec<(PathBuf, Vec<ke_lsp::lsp_types::Diagnostic>)> = vec![];
        let mut exited: Vec<&'static str> = vec![];
        for (k, slot) in &self.lsp {
            if let LspSlot::Ready(c) = slot {
                while let Ok(ev) = c.events.try_recv() {
                    match ev {
                        ke_lsp::Event::Diagnostics { path, diags: d, .. } => diags.push((path, d)),
                        ke_lsp::Event::Exited => {
                            exited.push(*k);
                            break;
                        }
                    }
                }
            }
        }
        for k in exited {
            self.lsp.insert(k, LspSlot::Failed("サーバーが終了しました".into()));
            cx.notify();
        }
        for (path, d) in diags {
            if let Some(t) = self.tabs.iter().find(|t| same_path(&t.path, &path)) {
                t.editor.update(cx, |e, cx| e.set_diagnostics(&d, cx));
            }
        }
    }

    pub(crate) fn lsp_close(&mut self, path: &Path, lang: Option<Lang>) {
        self.lsp_sent.remove(path);
        if let Some(l) = lang {
            if let Some(LspSlot::Ready(c)) = self.lsp.get(server_key(l)) {
                c.did_close(path);
            }
        }
    }

    /// ステータスバー用: この言語のサーバーの状態
    pub(crate) fn lsp_label(&self, lang: Lang) -> Option<String> {
        let key = server_key(lang);
        ke_lsp::default_server(key)?;
        Some(match self.lsp.get(key)? {
            LspSlot::Starting => "LSP 起動中…".to_string(),
            LspSlot::Ready(_) => "LSP".to_string(),
            LspSlot::Failed(_) => "LSP なし".to_string(),
        })
    }
}

/// サーバーに渡すプロジェクトのルート。ファイルから上へたどり、言語ごとの目印のあるフォルダーを探す
fn project_root(file: &Path, fallback: &Path) -> PathBuf {
    let markers = ["Cargo.toml", "package.json", "tsconfig.json", "pyproject.toml", "go.mod", "compile_commands.json", ".git"];
    let mut best: Option<PathBuf> = None;
    for dir in file.ancestors().skip(1) {
        if markers.iter().any(|m| dir.join(m).exists()) {
            // Cargo のワークスペースは、いちばん上の Cargo.toml を採用する
            best = Some(dir.to_path_buf());
            if !dir.join("Cargo.toml").exists() {
                break;
            }
            if std::fs::read_to_string(dir.join("Cargo.toml")).map(|s| s.contains("[workspace]")).unwrap_or(false) {
                break;
            }
        }
        if let Some(b) = &best {
            if !dir.starts_with(b) && b != dir {
                // 目印のあるフォルダーより上は、Cargo.toml が続く間だけ見る
                if !dir.join("Cargo.toml").exists() {
                    break;
                }
            }
        }
    }
    best.unwrap_or_else(|| fallback.to_path_buf())
}

/// Windows ではドライブ文字の大文字小文字が違うことがあるので、そろえて比べる
fn same_path(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| p.to_string_lossy().replace('/', std::path::MAIN_SEPARATOR_STR).to_lowercase();
    norm(a) == norm(b)
}

impl Shell {
    /// リネームの要求を送る (結果は応答の処理で、各ファイルに適用する)
    pub(crate) fn request_rename(&mut self, r: &panel::RenameState, new_name: &str, cx: &mut Context<Self>) {
        let lang = r.editor.read(cx).lang;
        let Some(lang) = lang else { return };
        self.lsp_sync(cx);
        let Some(LspSlot::Ready(c)) = self.lsp.get(server_key(lang)) else { return };
        let rx = c.request(
            "textDocument/rename",
            json!({"textDocument": {"uri": ke_lsp::path_to_uri(&r.path)}, "position": {"line": r.pos.0, "character": r.pos.1}, "newName": new_name}),
        );
        self.lsp_pending.push(PendingReq { kind: ReqKind::Rename, rx, editor: r.editor.clone() });
    }
}

impl Shell {
    /// 言語パッケージを入れた / 削除したあとに、その言語のサーバーを起動し直す
    pub(crate) fn lsp_restart(&mut self, keys: &[&str], cx: &mut Context<Self>) {
        for k in keys {
            self.lsp.remove(*k);
        }
        let tabs: Vec<(Lang, PathBuf)> = self.tabs.iter().filter_map(|t| t.editor.read(cx).lang.map(|l| (l, t.path.clone()))).collect();
        for (lang, path) in tabs {
            if keys.contains(&server_key(lang)) {
                self.lsp_sent.remove(&path);
                self.lsp_ensure(lang, &path, cx);
            }
        }
    }
}
