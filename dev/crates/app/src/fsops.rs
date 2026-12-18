//! エクスプローラーのファイル操作 (右クリックメニュー、新規作成、名前の変更、削除、カット / コピー / 貼り付け)。
use super::*;
use crate::theme_glue::*;

/// 入力欄つきの操作
#[derive(Clone, Debug, PartialEq)]
pub enum FsKind {
    NewFile(PathBuf),
    NewFolder(PathBuf),
    Rename(PathBuf),
    Delete(PathBuf),
}

/// 右クリックメニュー
pub struct CtxMenu {
    pub pos: Point<Pixels>,
    pub path: PathBuf,
    pub is_dir: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    Open,
    OpenSide,
    OpenWith,
    Reveal,
    NewFile,
    NewFolder,
    Cut,
    Copy,
    Paste,
    CopyPath,
    CopyRel,
    Rename,
    Delete,
}

/// メニューの項目 (None は区切り線)。VS Code のエクスプローラーに合わせる
pub fn menu_items(is_dir: bool, can_paste: bool, is_root: bool) -> Vec<Option<(Act, &'static str, &'static str)>> {
    let mut v: Vec<Option<(Act, &str, &str)>> = vec![];
    if is_dir {
        v.push(Some((Act::NewFile, "新しいファイル…", "")));
        v.push(Some((Act::NewFolder, "新しいフォルダー…", "")));
        v.push(Some((Act::Reveal, "エクスプローラーで開く", "")));
    } else {
        v.push(Some((Act::Open, "開く", "")));
        v.push(Some((Act::OpenSide, "サイドで開く", "")));
        v.push(Some((Act::OpenWith, "プログラムで開く", "")));
        v.push(Some((Act::Reveal, "エクスプローラーで開く", "")));
    }
    v.push(None);
    if !is_root {
        v.push(Some((Act::Cut, "カット", "Ctrl+X")));
        v.push(Some((Act::Copy, "コピー", "Ctrl+C")));
    }
    if is_dir {
        // コピー / カットしたものが無いときは、押しても何も起きない
        let _ = can_paste;
        v.push(Some((Act::Paste, "貼り付け", "Ctrl+V")));
    }
    v.push(None);
    v.push(Some((Act::CopyPath, "パスのコピー", "")));
    v.push(Some((Act::CopyRel, "相対パスのコピー", "")));
    if !is_root {
        v.push(None);
        v.push(Some((Act::Rename, "名前の変更", "F2")));
        v.push(Some((Act::Delete, "削除", "Delete")));
    }
    v
}

/// 同じ名前があるとき、「名前 copy.拡張子」「名前 copy 2.拡張子」…にする
pub fn unique_name(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
        _ => (name.to_string(), String::new()),
    };
    for n in 1.. {
        let cand = dir.join(if n == 1 { format!("{stem} copy{ext}") } else { format!("{stem} copy {n}{ext}") });
        if !cand.exists() {
            return cand;
        }
    }
    unreachable!()
}

pub fn copy_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    if src.is_dir() {
        std::fs::create_dir_all(dst)?;
        for e in std::fs::read_dir(src)? {
            let e = e?;
            copy_recursive(&e.path(), &dst.join(e.file_name()))?;
        }
        Ok(())
    } else {
        std::fs::copy(src, dst).map(|_| ())
    }
}

/// 名前として使えるか (区切りや禁止文字を含まない)
pub fn valid_name(n: &str) -> bool {
    let n = n.trim();
    !n.is_empty() && n != "." && n != ".." && !n.chars().any(|c| matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|')) && !n.ends_with('.')
}

impl Shell {
    pub(crate) fn ctx_menu_open(&mut self, pos: Point<Pixels>, path: PathBuf, is_dir: bool, cx: &mut Context<Self>) {
        self.ctx = Some(CtxMenu { pos, path, is_dir });
        cx.notify();
    }

    fn rel_path(&self, p: &Path) -> String {
        p.strip_prefix(&self.root).unwrap_or(p).to_string_lossy().replace(std::path::MAIN_SEPARATOR, "/")
    }

    /// そのパスの置き場 (フォルダーならそれ自身、ファイルなら親)
    fn target_dir(&self, p: &Path, is_dir: bool) -> PathBuf {
        if is_dir {
            p.to_path_buf()
        } else {
            p.parent().map(|x| x.to_path_buf()).unwrap_or_else(|| self.root.clone())
        }
    }

    pub(crate) fn fs_act(&mut self, act: Act, path: PathBuf, is_dir: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.ctx = None;
        match act {
            Act::Open => {
                if is_dir {
                    self.toggle_dir(&path, cx)
                } else {
                    self.open_file(path, window, cx)
                }
            }
            Act::OpenSide => {
                self.open_file(path.clone(), window, cx);
                if let Some(i) = self.tabs.iter().position(|t| t.path == path) {
                    self.drop_tab(i, true, window, cx);
                }
            }
            Act::OpenWith => {
                // Windows の「プログラムから開く」ダイアログ
                let _ = std::process::Command::new("rundll32.exe").arg("shell32.dll,OpenAs_RunDLL").arg(&path).spawn();
            }
            Act::Reveal => {
                use std::os::windows::process::CommandExt;
                let mut c = std::process::Command::new("explorer");
                if is_dir {
                    c.arg(&path);
                } else {
                    c.raw_arg(format!("/select,\"{}\"", path.display()));
                }
                let _ = c.spawn();
            }
            Act::NewFile => self.fs_prompt(FsKind::NewFile(self.target_dir(&path, is_dir)), "", window, cx),
            Act::NewFolder => self.fs_prompt(FsKind::NewFolder(self.target_dir(&path, is_dir)), "", window, cx),
            Act::Cut => self.fs_clip = Some((path, true)),
            Act::Copy => self.fs_clip = Some((path, false)),
            Act::Paste => self.fs_paste(&self.target_dir(&path, is_dir), cx),
            Act::CopyPath => cx.write_to_clipboard(ClipboardItem::new_string(path.to_string_lossy().to_string())),
            Act::CopyRel => cx.write_to_clipboard(ClipboardItem::new_string(self.rel_path(&path))),
            Act::Rename => {
                let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                self.fs_prompt(FsKind::Rename(path), &name, window, cx)
            }
            Act::Delete => self.fs_prompt(FsKind::Delete(path), "", window, cx),
        }
        cx.notify();
    }

    /// 入力欄 (または確認) を出す
    pub(crate) fn fs_prompt(&mut self, kind: FsKind, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.fsp = Some(kind);
        self.fsp_field.update(cx, |f, cx| f.set_text(text, cx));
        let fh = self.fsp_field.read(cx).focus.clone();
        window.focus(&fh, cx);
        cx.notify();
    }

    pub(crate) fn fs_cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.fsp = None;
        self.focus_editor(window, cx);
        cx.notify();
    }

    fn fs_refresh(&mut self, cx: &mut Context<Self>) {
        self.children.clear();
        self.rebuild_rows();
        cx.notify();
    }

    fn fs_paste(&mut self, dir: &Path, cx: &mut Context<Self>) {
        let Some((src, cut)) = self.fs_clip.clone() else { return };
        let Some(name) = src.file_name().map(|n| n.to_string_lossy().to_string()) else { return };
        if dir.starts_with(&src) {
            self.notify_user("フォルダーを、その中へは貼り付けられません", cx);
            return;
        }
        let dst = if cut && src.parent() == Some(dir) { src.clone() } else { unique_name(dir, &name) };
        let res = if cut {
            if dst == src {
                Ok(())
            } else {
                std::fs::rename(&src, &dst).or_else(|_| copy_recursive(&src, &dst).and_then(|_| if src.is_dir() { std::fs::remove_dir_all(&src) } else { std::fs::remove_file(&src) }))
            }
        } else {
            copy_recursive(&src, &dst)
        };
        match res {
            Ok(()) => {
                if cut {
                    self.retarget_tabs(&src, &dst, cx);
                    self.fs_clip = None;
                }
                self.expanded.insert(dir.to_path_buf());
                self.fs_refresh(cx);
            }
            Err(e) => self.notify_user(&format!("貼り付けできません: {e}"), cx),
        }
    }

    /// 名前の変更 / 移動で、開いているタブのパスを合わせる
    fn retarget_tabs(&mut self, old: &Path, new: &Path, cx: &mut Context<Self>) {
        let mut touched = false;
        for t in &mut self.tabs {
            if let Ok(rest) = t.path.strip_prefix(old) {
                let np = if rest.as_os_str().is_empty() { new.to_path_buf() } else { new.join(rest) };
                t.path = np.clone();
                t.editor.update(cx, |e, _| e.path = Some(np));
                touched = true;
            }
        }
        if touched {
            self.split = None;
            for t in &mut self.tabs {
                t.group = 0;
            }
        }
        if self.expanded.remove(old) {
            self.expanded.insert(new.to_path_buf());
        }
    }

    /// 入力欄で Enter
    pub(crate) fn fs_submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(kind) = self.fsp.clone() else { return };
        let text = self.fsp_field.read(cx).text.trim().to_string();
        match kind {
            FsKind::NewFile(dir) | FsKind::NewFolder(dir) => {
                let is_file = matches!(self.fsp, Some(FsKind::NewFile(_)));
                // "a/b/c.txt" のように、途中のフォルダーも作れる
                let parts: Vec<&str> = text.split('/').filter(|s| !s.is_empty()).collect();
                if parts.is_empty() || !parts.iter().all(|p| valid_name(p)) {
                    self.notify_user("使えない名前です", cx);
                    return;
                }
                let target = parts.iter().fold(dir.clone(), |a, p| a.join(p));
                if target.exists() {
                    self.notify_user("同じ名前がすでにあります", cx);
                    return;
                }
                let res = if is_file {
                    target.parent().map(std::fs::create_dir_all).transpose().and_then(|_| std::fs::write(&target, b"").map(|_| ()))
                } else {
                    std::fs::create_dir_all(&target)
                };
                if let Err(e) = res {
                    self.notify_user(&format!("作成できません: {e}"), cx);
                    return;
                }
                self.fsp = None;
                let mut d = dir;
                self.expanded.insert(d.clone());
                for p in &parts[..parts.len().saturating_sub(1)] {
                    d = d.join(p);
                    self.expanded.insert(d.clone());
                }
                self.fs_refresh(cx);
                if is_file {
                    self.open_file(target, window, cx);
                } else {
                    self.focus_editor(window, cx);
                }
            }
            FsKind::Rename(old) => {
                if !valid_name(&text) {
                    self.notify_user("使えない名前です", cx);
                    return;
                }
                let new = old.with_file_name(&text);
                if new == old {
                    self.fs_cancel(window, cx);
                    return;
                }
                if new.exists() {
                    self.notify_user("同じ名前がすでにあります", cx);
                    return;
                }
                match std::fs::rename(&old, &new) {
                    Ok(()) => {
                        self.retarget_tabs(&old, &new, cx);
                        self.fsp = None;
                        self.fs_refresh(cx);
                        self.focus_editor(window, cx);
                    }
                    Err(e) => self.notify_user(&format!("名前を変更できません: {e}"), cx),
                }
            }
            FsKind::Delete(p) => {
                // ごみ箱へ移す (元に戻せる)
                match trash::delete(&p) {
                    Ok(()) => {
                        // 開いているタブは、確認なしで閉じる
                        while let Some(i) = self.tabs.iter().position(|t| t.path.starts_with(&p)) {
                            self.close_armed = Some(self.tabs[i].path.clone());
                            self.close_tab(i, window, cx);
                        }
                        self.fsp = None;
                        self.fs_refresh(cx);
                        self.focus_editor(window, cx);
                    }
                    Err(e) => self.notify_user(&format!("削除できません: {e}"), cx),
                }
            }
        }
        cx.notify();
    }

    /// 右クリックメニュー
    pub(crate) fn ctx_el(&self, window: &Window, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let m = self.ctx.as_ref()?;
        let items = menu_items(m.is_dir, self.fs_clip.is_some(), m.path == self.root);
        let h: f32 = items.iter().map(|i| if i.is_some() { 26.0 } else { 9.0 }).sum::<f32>() + 8.0;
        let vp = window.viewport_size();
        let x = m.pos.x.as_f32().min(vp.width.as_f32() - 250.0).max(0.0);
        let y = m.pos.y.as_f32().min(vp.height.as_f32() - h).max(0.0);
        let mut list = div()
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(240.0))
            .py_1()
            .rounded_md()
            .bg(popup_bg_strong())
            .border_1()
            .border_color(rgb(c_border()))
            .shadow_lg()
            .text_size(px(13.0))
            .block_mouse_except_scroll();
        for (n, it) in items.into_iter().enumerate() {
            match it {
                None => list = list.child(div().my(px(4.0)).h(px(1.0)).bg(rgb(c_border()))),
                Some((act, label, key)) => {
                    let (path, is_dir) = (m.path.clone(), m.is_dir);
                    list = list.child(
                        div()
                            .id(("ctx", n))
                            .h(px(26.0))
                            .px_3()
                            .flex()
                            .items_center()
                            .justify_between()
                            .cursor_pointer()
                            .hover(|s| s.bg(rgb(c_border())))
                            .child(tr(label))
                            .child(div().text_color(rgb(c_muted())).text_size(px(11.0)).child(key))
                            .on_click(cx.listener(move |this, _, w, cx| this.fs_act(act, path.clone(), is_dir, w, cx))),
                    );
                }
            }
        }
        Some(
            div()
                .absolute()
                .size_full()
                .child(
                    div()
                        .absolute()
                        .size_full()
                        .block_mouse_except_scroll()
                        .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _w, cx| {
                            this.ctx = None;
                            cx.notify();
                        }))
                        .on_mouse_down(MouseButton::Right, cx.listener(|this, _, _w, cx| {
                            this.ctx = None;
                            cx.notify();
                        })),
                )
                .child(list),
        )
    }

    /// 入力欄 / 削除の確認
    pub(crate) fn fsp_el(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let kind = self.fsp.as_ref()?;
        let name_of = |p: &Path| p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let (title, delete) = match kind {
            FsKind::NewFile(d) => (format!("新しいファイル ({} の中)  Enter で作成 / Esc で中止", name_of(d)), false),
            FsKind::NewFolder(d) => (format!("新しいフォルダー ({} の中)  Enter で作成 / Esc で中止", name_of(d)), false),
            FsKind::Rename(p) => (format!("「{}」の名前を変更  Enter で実行 / Esc で中止", name_of(p)), false),
            FsKind::Delete(p) => (format!("「{}」をごみ箱へ移しますか?  Enter で実行 / Esc で中止", name_of(p)), true),
        };
        let field = div().h(px(if delete { 0.0 } else { 30.0 })).px_2().rounded_sm().bg(rgb(c_bg())).border_1().border_color(rgb(c_accent())).overflow_hidden().child(self.fsp_field.clone());
        Some(
            div()
                .absolute()
                .size_full()
                .child(div().absolute().size_full().block_mouse_except_scroll().on_mouse_down(MouseButton::Left, cx.listener(|this, _, w, cx| this.fs_cancel(w, cx))))
                .child(
                    div().absolute().top(px(40.0)).w_full().flex().justify_center().child(
                        div()
                            .w(px(480.0))
                            .block_mouse_except_scroll()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .p_3()
                            .rounded_md()
                            .bg(popup_bg())
                            .border_1()
                            .border_color(rgb(c_border()))
                            .shadow_lg()
                            .text_size(px(13.0))
                            .child(div().text_size(px(12.0)).text_color(rgb(c_muted())).child(title))
                            .child(field),
                    ),
                ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{unique_name, valid_name};

    #[test]
    fn names() {
        assert!(valid_name("a.txt") && valid_name(".gitignore"));
        assert!(!valid_name("") && !valid_name("a/b") && !valid_name("a:b") && !valid_name("..") && !valid_name("x."));
    }

    #[test]
    fn unique_names() {
        let d = std::env::temp_dir().join(format!("ke-fsops-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("a.txt"), "").unwrap();
        assert_eq!(unique_name(&d, "a.txt"), d.join("a copy.txt"));
        std::fs::write(d.join("a copy.txt"), "").unwrap();
        assert_eq!(unique_name(&d, "a.txt"), d.join("a copy 2.txt"));
        assert_eq!(unique_name(&d, "b.txt"), d.join("b.txt"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn copy_dirs() {
        let d = std::env::temp_dir().join(format!("ke-fsops2-{}", std::process::id()));
        std::fs::create_dir_all(d.join("s/sub")).unwrap();
        std::fs::write(d.join("s/sub/x.txt"), "hi").unwrap();
        super::copy_recursive(&d.join("s"), &d.join("t")).unwrap();
        assert_eq!(std::fs::read_to_string(d.join("t/sub/x.txt")).unwrap(), "hi");
        let _ = std::fs::remove_dir_all(&d);
    }
}
