//! セッションの保存・復元、未保存の内容の退避 (ホットエグジット)、単一インスタンスの受け取り、通知。
use super::*;
use ke_core::session::{self, Session, TabState};
use std::time::Instant;

impl Shell {
    pub(crate) fn notify_user(&mut self, msg: &str, cx: &mut Context<Self>) {
        self.notice = Some((msg.to_string(), Instant::now()));
        cx.notify();
    }

    /// セッションを復元する (フォルダーは Shell::new で開いてある)
    pub(crate) fn restore_session(&mut self, s: &Session, window: &mut Window, cx: &mut Context<Self>) {
        self.sidebar = s.sidebar;
        for t in &s.tabs {
            let path = session::path_of(t);
            let backup = t.backup.as_deref().and_then(session::read_backup);
            if !path.exists() && backup.is_none() {
                continue;
            }
            if !path.exists() {
                continue; // 退避だけが残っていても、元のファイルが無ければ開かない
            }
            self.open_file(path.clone(), window, cx);
            if let Some(tab) = self.tabs.iter().find(|x| x.path == path) {
                let ed = tab.editor.clone();
                ed.update(cx, |e, cx| {
                    // 未保存だった内容を戻す (元に戻すと、ディスクの内容に戻れる)
                    if let Some(text) = &backup {
                        e.replace_whole(text, cx);
                    }
                    e.restore_view(t.line, t.col, t.top_line, cx);
                });
            }
        }
        if !self.tabs.is_empty() {
            let i = s.active.min(self.tabs.len() - 1);
            self.activate(i, window, cx);
        }
    }

    /// 開いているタブの状態を保存する。未保存の内容は退避ファイルに書く
    pub(crate) fn save_session(&mut self, window: &Window, cx: &mut Context<Self>) {
        let mut tabs = vec![];
        let mut keep = vec![];
        for t in &self.tabs {
            let e = t.editor.read(cx);
            // 画像などのアイテムや、読めなかったファイルは記録しない
            if e.path.is_none() && e.media.is_none() {
                continue;
            }
            let (line, col, top_line) = e.view_state();
            let mut backup = None;
            if e.path.is_some() && e.buf.is_dirty() {
                let ver = e.buf.version();
                let name = session::backup_name(&t.path);
                if self.backup_ver.get(&t.path) != Some(&ver) || !ke_core::paths::backup_dir().join(&name).exists() {
                    if session::write_backup(&t.path, &e.buf.text()).is_ok() {
                        self.backup_ver.insert(t.path.clone(), ver);
                    }
                }
                keep.push(name.clone());
                backup = Some(name);
            } else {
                self.backup_ver.remove(&t.path);
            }
            tabs.push(TabState { path: t.path.to_string_lossy().to_string(), line, col, top_line, backup });
        }
        let b = window.bounds().size;
        let s = Session {
            folder: self.folder_open.then(|| self.root.to_string_lossy().to_string()),
            tabs,
            active: self.active,
            sidebar: self.sidebar,
            window_size: Some((b.width.as_f32(), b.height.as_f32())),
        };
        let _ = s.save();
        session::prune_backups(&keep);
    }

    /// 100ms ごとに呼ばれる: 通知の期限、2 秒ごとのセッション保存、2 つ目の起動からの依頼
    pub(crate) fn session_tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((_, t)) = &self.notice {
            if t.elapsed().as_secs() >= 4 {
                self.notice = None;
                cx.notify();
            }
        }
        self.tick += 1;
        if self.tick % 20 == 0 && !self.no_session {
            self.save_session(window, cx);
        }
        let mut msgs = vec![];
        if let Some(rx) = &self.ipc_rx {
            while let Ok(m) = rx.try_recv() {
                msgs.push(m);
            }
        }
        for m in msgs {
            let ipc::Msg::Open(paths) = m;
            for p in paths {
                if p.is_dir() {
                    self.open_folder(p, cx);
                } else if p.is_file() {
                    self.open_path(p, window, cx);
                }
            }
            window.activate_window();
        }
    }
}
