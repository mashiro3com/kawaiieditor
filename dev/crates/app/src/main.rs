//! kawaiicodeeditor: シェル (タブ、エクスプローラー、ステータスバー、Ctrl+P)。
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod chat;
mod discord;
mod editor;
mod field;
mod fsops;
mod ipc;
mod lsp_edit;
mod lsp_glue;
mod panel;
mod markdown;
mod search;
mod split;
mod session_glue;
mod terminal;
mod settings_glue;
mod theme_glue;
use theme_glue::*;

use editor::{EditorEvent, EditorView, FONT};
use ke_lsp::lsp_types as lt;
use field::{FieldEvent, TextField};
use std::sync::atomic::{AtomicU64, Ordering};
use gpui_kit::prelude::*;
use gpui_kit::component::{Icon, Sizable, Size};
use gpui_kit::*;
use ke_text::Buffer;
use nucleo_matcher::pattern::{AtomKind, CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub fn asset_path(name: &str) -> PathBuf {
    let mut cands = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        for dir in exe.ancestors().skip(1).take(6) {
            cands.push(dir.join("assets").join(name));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        cands.push(cwd.join("assets").join(name));
    }
    cands.iter().find(|p| p.exists()).cloned().unwrap_or_else(|| PathBuf::from("assets").join(name))
}

// 配色 (既定: ダーク + ピンク。のちにテーマ JSON へ)
fn bga(c: u32) -> Rgba {
    rgba((c << 8) | 0xFF)
}

struct Tab {
    path: PathBuf,
    editor: Entity<EditorView>,
    /// 分割表示のとき、どちらのグループ (0 = 左, 1 = 右) のタブか
    group: usize,
}

struct Row {
    path: PathBuf,
    depth: usize,
    is_dir: bool,
}

struct QuickOpen {
    query: String,
    selected: usize,
    results: Vec<usize>,
    /// コマンドパレット (先頭が >) のとき、results は COMMANDS の番号
    cmd_mode: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Side {
    Explorer,
    Search,
}

/// 検索結果の 1 行 (ファイル見出し / 一致)
enum SRow {
    File(usize),
    Hit(usize, usize),
}

struct Shell {
    root: PathBuf,
    folder_open: bool,
    tabs: Vec<Tab>,
    active: usize,
    sidebar: bool,
    expanded: HashSet<PathBuf>,
    children: HashMap<PathBuf, Vec<(PathBuf, bool)>>,
    rows: Vec<Row>,
    files: Arc<Mutex<Vec<String>>>,
    quick: Option<QuickOpen>,
    menu: Option<usize>,
    recent: Vec<PathBuf>,
    focus: FocusHandle,
    tree_scroll: UniformListScrollHandle,
    quick_scroll: UniformListScrollHandle,
    dir_mtimes: HashMap<PathBuf, std::time::SystemTime>,
    quick_field: Entity<TextField>,
    search_field: Entity<TextField>,
    replace_field: Entity<TextField>,
    s_confirm: bool,
    s_msg: Option<String>,
    side: Side,
    s_hits: Vec<search::FileHits>,
    s_rows: Vec<SRow>,
    s_case: bool,
    s_regex: bool,
    s_busy: bool,
    s_err: Option<String>,
    s_truncated: bool,
    s_latest: Arc<AtomicU64>,
    s_scroll: UniformListScrollHandle,
    lsp: HashMap<&'static str, lsp_glue::LspSlot>,
    lsp_sent: HashMap<PathBuf, (i32, u64)>,
    lsp_pending: Vec<lsp_glue::PendingReq>,
    panel: bool,
    panel_mode: panel::PanelMode,
    refs: Vec<panel::RefRow>,
    panel_scroll: UniformListScrollHandle,
    /// 開いているターミナル (パネルを開いただけでは 0 個)
    terminals: Vec<Entity<terminal::TerminalView>>,
    term_active: usize,
    ctx: Option<fsops::CtxMenu>,
    fsp: Option<fsops::FsKind>,
    fsp_field: Entity<TextField>,
    fs_clip: Option<(PathBuf, bool)>,
    chat: chat::Chat,
    discord: discord::Presence,
    /// 右側の分割表示
    split: Option<split::Split>,
    /// ターミナルが終了して閉じたので、フォーカスを直す必要がある
    term_closed: bool,
    panel_h: f32,
    panel_drag: bool,
    shells: Vec<ke_term::ShellDef>,
    rename: Option<panel::RenameState>,
    rename_field: Entity<TextField>,
    prefs: settings_glue::Prefs,
    settings_open: bool,
    settings_search: Entity<TextField>,
    settings_cat: usize,
    enc_menu: bool,
    pkg_busy: Option<(String, String)>,
    pkg_rx: Option<std::sync::mpsc::Receiver<settings_glue::PkgMsg>>,
    pkg_notes: HashMap<String, String>,
    pkg_system: HashMap<String, bool>,
    dd: Option<&'static str>,
    ipc_rx: Option<std::sync::mpsc::Receiver<ipc::Msg>>,
    backup_ver: HashMap<PathBuf, u64>,
    notice: Option<(String, std::time::Instant)>,
    tick: u32,
    no_session: bool,
    close_armed: Option<PathBuf>,
}

/// 設定フォルダ (%APPDATA%kawaiicodeeditor)
fn config_dir() -> PathBuf {
    ke_core::paths::config_dir()
}

fn load_recent() -> Vec<PathBuf> {
    std::fs::read_to_string(config_dir().join("recent.txt")).map(|s| s.lines().filter(|l| !l.is_empty()).map(PathBuf::from).collect()).unwrap_or_default()
}

fn icon(name: &str, size: f32, color: u32) -> Icon {
    Icon::empty().path(format!("icons/{name}.svg")).text_color(rgb(color)).with_size(Size::Size(px(size)))
}

const MENUS: [(&str, &[(&str, &str)]); 3] = [
    ("ファイル", &[("ファイルを開く…", "Ctrl+O"), ("フォルダーを開く…", "Ctrl+Alt+O"), ("保存", "Ctrl+S"), ("タブを閉じる", "Ctrl+W"), ("設定", "Ctrl+,"), ("新しいファイル", "Ctrl+N"), ("名前を付けて保存", "Ctrl+Shift+S")]),
    ("編集", &[("元に戻す", "Ctrl+Z"), ("やり直し", "Ctrl+Y"), ("検索", "Ctrl+F"), ("置換", "Ctrl+H")]),
    ("表示", &[("サイドバーの表示切替", "Ctrl+B"), ("パネルの表示切替", "Ctrl+J"), ("AI チャット", "")]),
];

impl Shell {
    fn new(root: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let quick_field = cx.new(|cx| TextField::new(tr("ファイル名で検索 (> でコマンド)"), cx));
        let search_field = cx.new(|cx| TextField::new("検索", cx));
        let replace_field = cx.new(|cx| TextField::new("置換後の文字列", cx));
        let rename_field = cx.new(|cx| TextField::new("新しい名前", cx));
        let fsp_field = cx.new(|cx| TextField::new("名前", cx));
        cx.subscribe_in(&fsp_field, window, |this, _f, ev: &FieldEvent, window, cx| match ev {
            FieldEvent::Submit(_) => this.fs_submit(window, cx),
            FieldEvent::Escape => this.fs_cancel(window, cx),
            _ => {}
        })
        .detach();
let chat = chat::Chat::new(cx);        cx.subscribe_in(&chat.field, window, |this, _f, ev: &FieldEvent, window, cx| match ev {            FieldEvent::Submit(_) => this.chat_send(cx),            FieldEvent::Escape => this.toggle_chat(window, cx),            _ => {}        })        .detach();        cx.spawn(async move |this, cx| loop {            cx.background_executor().timer(std::time::Duration::from_secs(5)).await;            if this.update(cx, |t, cx| t.discord_tick(cx)).is_err() {                break;            }        })        .detach();
        let settings_search = cx.new(|cx| TextField::new(tr("設定を検索"), cx));
        cx.subscribe_in(&settings_search, window, |this, _f, ev: &FieldEvent, window, cx| this.on_settings_search(ev, window, cx)).detach();
        cx.subscribe_in(&rename_field, window, |this, _f, ev: &FieldEvent, window, cx| this.on_rename_field(ev, window, cx)).detach();
        cx.subscribe_in(&replace_field, window, |this, _f, ev: &FieldEvent, window, cx| match ev {
            FieldEvent::Changed => {
                this.s_confirm = false;
                cx.notify();
            }
            FieldEvent::Escape => this.focus_editor(window, cx),
            _ => {}
        })
        .detach();
        cx.subscribe_in(&quick_field, window, |this, _f, ev: &FieldEvent, window, cx| this.on_quick_field(ev, window, cx)).detach();
        cx.subscribe_in(&search_field, window, |this, _f, ev: &FieldEvent, window, cx| this.on_search_field(ev, window, cx)).detach();
        let mut s = Shell {
            root: root.clone().unwrap_or_default(),
            folder_open: root.is_some(),
            tabs: vec![],
            active: 0,
            sidebar: true,
            expanded: HashSet::new(),
            children: HashMap::new(),
            rows: vec![],
            files: Arc::new(Mutex::new(Vec::new())),
            quick: None,
            menu: None,
            recent: load_recent(),
            focus: cx.focus_handle(),
            tree_scroll: UniformListScrollHandle::new(),
            quick_scroll: UniformListScrollHandle::new(),
            dir_mtimes: HashMap::new(),
            quick_field,
            search_field,
            replace_field,
            s_confirm: false,
            s_msg: None,
            side: Side::Explorer,
            s_hits: vec![],
            s_rows: vec![],
            s_case: false,
            s_regex: false,
            s_busy: false,
            s_err: None,
            s_truncated: false,
            s_latest: Arc::new(AtomicU64::new(0)),
            s_scroll: UniformListScrollHandle::new(),
            lsp: HashMap::new(),
            lsp_sent: HashMap::new(),
            lsp_pending: vec![],
            panel: false,
            panel_mode: panel::PanelMode::Terminal,
            refs: vec![],
            panel_scroll: UniformListScrollHandle::new(),
            terminals: vec![],
            term_active: 0,
            ctx: None,
            fsp: None,
            fsp_field,
            fs_clip: None,
            chat,
            discord: discord::Presence::new(),
            split: None,
            term_closed: false,
            panel_h: 300.0,
            panel_drag: false,
            shells: ke_term::detect_shells(),
            rename: None,
            rename_field,
            prefs: settings_glue::Prefs::new(),
            settings_open: false,
            settings_search,
            settings_cat: 0,
            enc_menu: false,
            pkg_busy: None,
            pkg_rx: None,
            pkg_notes: HashMap::new(),
            pkg_system: HashMap::new(),
            dd: None,
            ipc_rx: None,
            backup_ver: HashMap::new(),
            notice: None,
            tick: 0,
            no_session: std::env::var("KE_NO_SESSION").is_ok(),
            close_armed: None,
        };
        if root.is_some() {
            s.reset_tree();
        }
        s
    }

    /// 開いたフォルダーのツリーとファイル一覧を作り直す
    fn reset_tree(&mut self) {
        self.expanded.clear();
        self.children.clear();
        self.expanded.insert(self.root.clone());
        self.rebuild_rows();
        // ファイル一覧は背景スレッドで集める (.gitignore を尊重)
        let files = Arc::new(Mutex::new(Vec::new()));
        self.files = files.clone();
        let root = self.root.clone();
        std::thread::spawn(move || {
            for e in ignore::WalkBuilder::new(&root).hidden(false).require_git(false).filter_entry(|e| e.file_name() != ".git").build().flatten() {
                if e.file_type().map(|t| t.is_file()).unwrap_or(false) {
                    if let Ok(rel) = e.path().strip_prefix(&root) {
                        let mut v = files.lock().unwrap();
                        if v.len() < 200_000 {
                            v.push(rel.to_string_lossy().replace(std::path::MAIN_SEPARATOR, "/"));
                        }
                    }
                }
            }
        });
    }

    fn add_recent(&mut self, p: &Path) {
        self.recent.retain(|r| r != p);
        self.recent.insert(0, p.to_path_buf());
        self.recent.truncate(8);
        let _ = std::fs::create_dir_all(config_dir());
        let _ = std::fs::write(config_dir().join("recent.txt"), self.recent.iter().map(|p| p.to_string_lossy().to_string()).collect::<Vec<_>>().join("\n"));
    }

    fn open_folder(&mut self, p: PathBuf, cx: &mut Context<Self>) {
        let p = PathBuf::from(std::fs::canonicalize(&p).unwrap_or(p).to_string_lossy().trim_start_matches(r"\\?\"));
        self.root = p.clone();
        self.folder_open = true;
        self.sidebar = true;
        self.quick = None;
        self.reset_tree();
        self.add_recent(&p);
        cx.notify();
    }

    /// 開くダイアログ (ファイル / フォルダー)
    fn pick(&mut self, folder: bool, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions { files: !folder, directories: folder, multiple: false, prompt: None });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                if let Some(p) = paths.into_iter().next() {
                    let _ = this.update_in(cx, |this, window, cx| if folder { this.open_folder(p, cx) } else { this.open_path(p, window, cx) });
                }
            }
        })
        .detach();
    }

    /// 最近のもの: フォルダーならフォルダーとして、ファイルならファイルとして開く
    fn open_path(&mut self, p: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if p.is_dir() {
            self.open_folder(p, cx);
        } else {
            if !self.folder_open {
                if let Some(parent) = p.parent() {
                    self.open_folder(parent.to_path_buf(), cx);
                }
            }
            self.add_recent(&p);
            self.open_file(p, window, cx);
        }
    }



    /// 拡大率を変えて、開いているエディタをすべて描き直す
    fn zoom_to(&mut self, z: f32, cx: &mut Context<Self>) {
        self.update_settings(|s| s.editor.zoom = z, cx);
    }
    // ---- 外部変更の検知 (1 秒ごとに更新日時を見る) ----
    fn start_watch(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(std::time::Duration::from_millis(1000)).await;
            if this.update(cx, |t, cx| t.poll_disk(cx)).is_err() {
                break;
            }
        })
        .detach();
    }

    fn poll_disk(&mut self, cx: &mut Context<Self>) {
        self.poll_prefs(cx);
        for t in &self.tabs {
            t.editor.update(cx, |e, cx| e.check_disk(cx));
        }
        // 開いているフォルダーの中身が変わったら、エクスプローラーを更新する
        let mut changed = false;
        let dirs: Vec<PathBuf> = self.expanded.iter().cloned().collect();
        for d in dirs {
            let Ok(m) = std::fs::metadata(&d).and_then(|m| m.modified()) else { continue };
            if self.dir_mtimes.insert(d.clone(), m).map(|old| old != m).unwrap_or(false) {
                self.children.remove(&d);
                changed = true;
            }
        }
        if changed {
            self.rebuild_rows();
            cx.notify();
        }
    }
    // ---- エクスプローラー ----
    fn read_dir(&mut self, dir: &Path) {
        if self.children.contains_key(dir) {
            return;
        }
        let mut v: Vec<(PathBuf, bool)> = std::fs::read_dir(dir)
            .map(|rd| rd.flatten().filter(|e| e.file_name() != ".git").map(|e| (e.path(), e.file_type().map(|t| t.is_dir()).unwrap_or(false))).collect())
            .unwrap_or_default();
        v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.file_name().map(|n| n.to_ascii_lowercase()).cmp(&b.0.file_name().map(|n| n.to_ascii_lowercase()))));
        self.children.insert(dir.to_path_buf(), v);
    }

    fn rebuild_rows(&mut self) {
        let mut rows = vec![];
        let root = self.root.clone();
        self.walk(&root, 0, &mut rows);
        self.rows = rows;
    }

    fn walk(&mut self, dir: &Path, depth: usize, out: &mut Vec<Row>) {
        self.read_dir(dir);
        let entries = self.children.get(dir).cloned().unwrap_or_default();
        for (p, is_dir) in entries {
            out.push(Row { path: p.clone(), depth, is_dir });
            if is_dir && self.expanded.contains(&p) {
                self.walk(&p, depth + 1, out);
            }
        }
    }

    fn toggle_dir(&mut self, p: &Path, cx: &mut Context<Self>) {
        if !self.expanded.remove(p) {
            self.expanded.insert(p.to_path_buf());
        }
        self.rebuild_rows();
        cx.notify();
    }

    // ---- タブ ----
    fn open_file(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(i) = self.tabs.iter().position(|t| t.path == path) {
            self.activate(i, window, cx);
            return;
        }
        // 画像・音声・動画は、中身を文字として開かず「アイテム」として見せる (SVG は文字なので対象外)
        if let Some(kind) = editor::media_kind(&path) {
            let p2 = path.clone();
            let editor = cx.new(|cx| EditorView::new_media(kind, p2, cx));
            cx.observe(&editor, |_, _, cx| cx.notify()).detach();
            let group = self.cur_group();
        self.tabs.push(Tab { path, editor, group });
            let i = self.tabs.len() - 1;
            self.activate(i, window, cx);
            return;
        }
        // 読めないファイルとバイナリは、中身を壊さないよう「保存できない」メッセージだけのタブで開く
        let bytes = std::fs::read(&path);
        let (buf, writable) = match bytes {
            Err(e) => (Buffer::from_str(&format!("開けません: {e}")), false),
            Ok(b) => {
                let utf16 = b.starts_with(&[0xFF, 0xFE]) || b.starts_with(&[0xFE, 0xFF]);
                if !utf16 && b.iter().take(8192).any(|x| *x == 0) {
                    (Buffer::from_str("このファイルはバイナリのため、テキストとして表示できません。"), false)
                } else {
                    (Buffer::from_bytes(&b), true)
                }
            }
        };
        let p2 = writable.then(|| path.clone());
        let editor = cx.new(|cx| EditorView::new(buf, p2, cx));
        cx.observe(&editor, |_, _, cx| cx.notify()).detach();
        cx.subscribe_in(&editor, window, |this, ed, ev: &EditorEvent, window, cx| this.on_editor_event(ed, ev, window, cx)).detach();
        let lang = editor.read(cx).lang;
        let group = self.cur_group();
        self.tabs.push(Tab { path, editor, group });
        if let Some(l) = lang {
            self.lsp_ensure(l, &self.tabs.last().map(|t| t.path.clone()).unwrap_or_default(), cx);
        }
        let i = self.tabs.len() - 1;
        self.activate(i, window, cx);
    }

    fn activate(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        if i < self.tabs.len() {
            self.split_on_activate(i);
        }
        self.active = i;
        let fh = self.tabs[i].editor.read(cx).focus.clone();
        window.focus(&fh, cx);
        cx.notify();
    }

    fn close_tab(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        if i >= self.tabs.len() {
            return;
        }
        let (cpath, clang) = (self.tabs[i].path.clone(), self.tabs[i].editor.read(cx).lang);
        // 未保存の変更があるタブは、1 回目は止めて知らせる (もう一度閉じると破棄)
        if self.tabs[i].editor.read(cx).buf.is_dirty() && self.tabs[i].editor.read(cx).path.is_some() && self.close_armed.as_ref() != Some(&cpath) {
            self.close_armed = Some(cpath);
            self.notify_user("未保存の変更があります。Ctrl+S で保存、もう一度閉じると破棄します", cx);
            return;
        }
        self.close_armed = None;
        self.split_on_close(i);
        self.lsp_close(&cpath, clang);
        self.tabs.remove(i);
        if self.tabs.is_empty() {
            self.active = 0;
            window.focus(&self.focus, cx);
        } else {
            let n = i.min(self.tabs.len() - 1);
            self.activate(n, window, cx);
        }
        cx.notify();
    }

    // ---- Ctrl+P ----
    fn open_quick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.quick = Some(QuickOpen { query: String::new(), selected: 0, results: vec![], cmd_mode: false });
        self.quick_field.update(cx, |f, cx| f.set_text("", cx));
        self.refilter();
        let fh = self.quick_field.read(cx).focus.clone();
        window.focus(&fh, cx);
        cx.notify();
    }

    fn close_quick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.quick = None;
        self.focus_editor(window, cx);
        cx.notify();
    }

    fn focus_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.tabs.get(self.active) {
            Some(t) => {
                let fh = t.editor.read(cx).focus.clone();
                window.focus(&fh, cx);
            }
            None => window.focus(&self.focus, cx),
        }
    }

    fn refilter(&mut self) {
        let files = self.files.lock().unwrap();
        let Some(q) = &mut self.quick else { return };
        q.selected = 0;
        // 先頭が > ならコマンド (VS Code のコマンドパレットと同じ)
        if let Some(rest) = q.query.strip_prefix('>') {
            q.cmd_mode = true;
            let words: Vec<String> = rest.split_whitespace().map(|w| w.to_lowercase()).collect();
            q.results = COMMANDS.iter().enumerate().filter(|(_, (_, label))| { let l = tr(label).to_lowercase(); words.iter().all(|w| l.contains(w)) }).map(|(i, _)| i).collect();
            return;
        }
        q.cmd_mode = false;
        if q.query.is_empty() {
            q.results = (0..files.len().min(50)).collect();
            return;
        }
        let mut m = Matcher::new(Config::DEFAULT.match_paths());
        let pat = Pattern::new(&q.query, CaseMatching::Smart, Normalization::Smart, AtomKind::Fuzzy);
        let mut buf = Vec::new();
        let mut scored: Vec<(u32, usize)> = files.iter().enumerate().filter_map(|(i, f)| pat.score(nucleo_matcher::Utf32Str::new(f, &mut buf), &mut m).map(|s| (s, i))).collect();
        scored.sort_by(|a, b| b.0.cmp(&a.0));
        q.results = scored.into_iter().take(50).map(|x| x.1).collect();
    }

    /// Ctrl+P の入力欄からのイベント
    fn on_quick_field(&mut self, ev: &FieldEvent, window: &mut Window, cx: &mut Context<Self>) {
        match ev {
            FieldEvent::Changed => {
                let t = self.quick_field.read(cx).text.clone();
                if let Some(q) = &mut self.quick {
                    q.query = t;
                }
                self.refilter();
            }
            FieldEvent::Escape => self.close_quick(window, cx),
            FieldEvent::Down | FieldEvent::Up => {
                let down = matches!(ev, FieldEvent::Down);
                if let Some(q) = &mut self.quick {
                    q.selected = if down { (q.selected + 1).min(q.results.len().saturating_sub(1)) } else { q.selected.saturating_sub(1) };
                    self.quick_scroll.scroll_to_item(q.selected, ScrollStrategy::Nearest);
                }
            }
            FieldEvent::Submit(_) => {
                let cmd_mode = self.quick.as_ref().map(|q| q.cmd_mode).unwrap_or(false);
                let pick = self.quick.as_ref().and_then(|q| q.results.get(q.selected).copied());
                if cmd_mode {
                    // コマンドの実行 (> を付けたとき)
                    self.close_quick(window, cx);
                    if let Some(i) = pick {
                        self.run_command(COMMANDS[i].0, window, cx);
                    }
                } else {
                    let rel = pick.and_then(|i| self.files.lock().unwrap().get(i).cloned());
                    self.close_quick(window, cx);
                    if let Some(rel) = rel {
                        self.open_file(self.root.join(rel), window, cx);
                    }
                }
            }
            FieldEvent::Tab => {}
        }
        cx.notify();
    }

    // ---- フォルダー検索 ----
    fn open_search_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.folder_open {
            return;
        }
        self.side = Side::Search;
        self.sidebar = true;
        let fh = self.search_field.read(cx).focus.clone();
        window.focus(&fh, cx);
        cx.notify();
    }

    fn on_search_field(&mut self, ev: &FieldEvent, window: &mut Window, cx: &mut Context<Self>) {
        match ev {
            FieldEvent::Changed | FieldEvent::Submit(_) => self.run_search(cx),
            FieldEvent::Escape => self.focus_editor(window, cx),
            _ => {}
        }
    }

    fn run_search(&mut self, cx: &mut Context<Self>) {
        let query = self.search_field.read(cx).text.clone();
        let gen = self.s_latest.fetch_add(1, Ordering::Relaxed) + 1;
        self.s_confirm = false;
        self.s_msg = None;
        if query.is_empty() {
            self.s_hits.clear();
            self.s_rows.clear();
            self.s_busy = false;
            self.s_err = None;
            cx.notify();
            return;
        }
        self.s_busy = true;
        let (root, case, regex, latest) = (self.root.clone(), self.s_case, self.s_regex, self.s_latest.clone());
        cx.spawn(async move |this, cx| {
            // 入力が続いている間は待つ
            cx.background_executor().timer(std::time::Duration::from_millis(200)).await;
            if latest.load(Ordering::Relaxed) != gen {
                return;
            }
            let l2 = latest.clone();
            let res = cx.background_executor().spawn(async move { search::search(&root, &query, case, regex, &l2, gen) }).await;
            let _ = this.update(cx, |this, cx| {
                if this.s_latest.load(Ordering::Relaxed) != gen {
                    return;
                }
                this.s_busy = false;
                match res {
                    Ok((hits, truncated)) => {
                        this.s_err = None;
                        this.s_truncated = truncated;
                        this.s_rows = hits.iter().enumerate().flat_map(|(fi, f)| std::iter::once(SRow::File(fi)).chain((0..f.hits.len()).map(move |hi| SRow::Hit(fi, hi)))).collect();
                        this.s_hits = hits;
                    }
                    Err(e) => {
                        this.s_err = Some(e.lines().last().unwrap_or("").to_string());
                        this.s_hits.clear();
                        this.s_rows.clear();
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }


    /// 「すべて置換」。1 回目の押下で確認、2 回目で実行する
    fn do_replace(&mut self, cx: &mut Context<Self>) {
        if self.s_hits.is_empty() {
            return;
        }
        if !self.s_confirm {
            self.s_confirm = true;
            cx.notify();
            return;
        }
        self.s_confirm = false;
        let query = self.search_field.read(cx).text.clone();
        let repl = self.replace_field.read(cx).text.clone();
        let (case, regex) = (self.s_case, self.s_regex);
        // 開いているタブは、本文を直接置換する (保存はしない。元に戻せる)
        let mut open_done = 0usize;
        let mut disk: Vec<PathBuf> = vec![];
        for f in &self.s_hits {
            if let Some(t) = self.tabs.iter().find(|t| t.path == f.path) {
                let text = t.editor.read(cx).buf.text();
                if let Ok((new, n)) = search::replace_in_text(&text, &query, &repl, case, regex) {
                    if n > 0 {
                        t.editor.update(cx, |e, cx| e.replace_whole(&new, cx));
                        open_done += n;
                    }
                }
            } else {
                disk.push(f.path.clone());
            }
        }
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let mut total = 0usize;
                    let mut files = 0usize;
                    let mut errs = 0usize;
                    for p in disk {
                        match search::replace_in_file(&p, &query, &repl, case, regex) {
                            Ok(0) => {}
                            Ok(n) => {
                                total += n;
                                files += 1;
                            }
                            Err(_) => errs += 1,
                        }
                    }
                    (total, files, errs)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                let (n, files, errs) = res;
                this.s_msg = Some(format!("{} 件を置換しました (保存済み {} ファイル{}。開いているタブは未保存)", n + open_done, files, if errs > 0 { format!("、失敗 {errs}") } else { String::new() }));
                this.run_search(cx);
                // run_search がメッセージを消すので、もう一度入れる
                this.s_msg = Some(format!("{} 件を置換しました (保存済み {} ファイル{}。開いているタブは未保存)", n + open_done, files, if errs > 0 { format!("、失敗 {errs}") } else { String::new() }));
                cx.notify();
            });
        })
        .detach();
    }
    /// 検索結果の一致を開く
    fn open_hit(&mut self, fi: usize, hi: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(f) = self.s_hits.get(fi) else { return };
        let (path, h) = (f.path.clone(), &f.hits[hi]);
        let (line, col, len) = (h.line, h.col, h.len);
        self.open_file(path, window, cx);
        if let Some(t) = self.tabs.get(self.active) {
            t.editor.update(cx, |e, cx| e.goto_range(line, col, len, cx));
        }
    }

    fn on_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &ev.keystroke;
        let ctrl = k.modifiers.control;
        match (k.key.as_str(), ctrl, k.modifiers.shift) {
            ("=", true, _) | ("+", true, _) | (";", true, true) => self.zoom_to(editor::zoom() + 0.1, cx),
            ("-", true, _) => self.zoom_to(editor::zoom() - 0.1, cx),
            ("0", true, _) => self.zoom_to(1.0, cx),
            ("o", true, _) => self.pick(k.modifiers.alt, window, cx),
            (",", true, _) => {
                if self.settings_open {
                    self.close_settings(window, cx)
                } else {
                    self.open_settings(window, cx)
                }
            }
            ("\\", true, _) => self.toggle_split(window, cx),
            ("p", true, true) => {
                if self.quick.is_some() {
                    self.close_quick(window, cx)
                } else {
                    self.open_commands(window, cx)
                }
            }
            ("p", true, false) if self.folder_open => {
                if self.quick.is_some() {
                    self.close_quick(window, cx)
                } else {
                    self.open_quick(window, cx)
                }
            }
            ("f", true, true) => self.open_search_view(window, cx),
            ("j", true, false) => self.toggle_panel(window, cx),
            ("n", true, false) => self.new_untitled(window, cx),
            ("s", true, true) => {
                if let Some(e) = self.tabs.get(self.active).map(|t| t.editor.clone()) {
                    self.save_as(e, window, cx)
                }
            }
            ("`", true, _) => self.focus_terminal(window, cx),
            ("b", true, _) => {
                self.sidebar = !self.sidebar;
                cx.notify();
            }
            ("w", true, _) => self.close_tab(self.active, window, cx),
            ("tab", true, shift) if !self.tabs.is_empty() => {
                let n = self.tabs.len();
                let i = if shift { (self.active + n - 1) % n } else { (self.active + 1) % n };
                self.activate(i, window, cx);
            }
            _ => {}
        }
    }

    // ---- 描画 ----
    pub(crate) fn tab_bar(&self, group: Option<usize>, cx: &mut Context<Self>) -> impl IntoElement {
        let mut bar = div().h(px(34.0)).flex().flex_none().bg(bga(c_surface())).border_b_1().border_color(rgb(c_border())).text_size(px(13.0));
        for (i, t) in self.tabs.iter().enumerate() {
            if group.is_some() && group != Some(t.group) {
                continue;
            }
            let dirty = t.editor.read(cx).buf.is_dirty();
            let name = t.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let active = i == self.active || matches!(&self.split, Some(split::Split::Tab(l, r)) if t.path == *l || t.path == *r);
            bar = bar.child(
                div()
                    .id(("tab", i))
                    .on_drag(split::DragTab(i, name.clone()), |d, _o, _w, cx| { let n = d.1.clone(); cx.new(|_| split::TabGhost(n)) })
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .cursor_pointer()
                    .text_color(rgb(if active { c_text() } else { c_muted() }))
                    .bg(rgb(if active { c_editor_bg() } else { c_surface() }))
                    .border_t_2()
                    .border_color(rgb(if active { c_accent() } else { c_surface() }))
                    .on_click(cx.listener(move |this, _, window, cx| this.activate(i, window, cx)))
                    .child(name)
                    .child(
                        div()
                            .id(("close", i))
                            .w(px(16.0))
                            .h(px(16.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_sm()
                            .hover(|s| s.bg(rgb(c_border())))
                            .child(if dirty { "●" } else { "×" })
                            .on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.close_tab(i, window, cx)
                            })),
                    ),
            );
        }
        bar
    }

    fn sidebar_el(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let name = self.root.file_name().map(|n| n.to_string_lossy().to_uppercase()).unwrap_or_default();
        div()
            .w(px(240.0))
            .flex_none()
            .flex()
            .flex_col()
            .bg(bga(c_surface()))
            .border_r_1()
            .border_color(rgb(c_border()))
            .text_size(px(13.0))
            .child(
                div()
                    .px_3()
                    .h(px(34.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_size(px(11.0))
                    .text_color(rgb(c_muted()))
                    .child(name)
                    .child({
                        let root = self.root.clone();
                        let btn = |id: &'static str, el: AnyElement| div().id(id).h(px(22.0)).min_w(px(22.0)).px_1().flex().items_center().justify_center().gap(px(1.0)).rounded_sm().cursor_pointer().hover(|s| s.bg(rgb(c_border()))).child(el);
                        let (r1, r2) = (root.clone(), root.clone());
                        div()
                            .flex()
                            .items_center()
                            .child(btn("ex-newfile", div().flex().items_center().child(icon("file-text", 14.0, c_muted())).child("+").into_any_element()).on_click(cx.listener(move |this, _, w, cx| this.fs_prompt(fsops::FsKind::NewFile(r1.clone()), "", w, cx))))
                            .child(btn("ex-newdir", div().flex().items_center().child(icon("folder-open", 14.0, c_muted())).child("+").into_any_element()).on_click(cx.listener(move |this, _, w, cx| this.fs_prompt(fsops::FsKind::NewFolder(r2.clone()), "", w, cx))))
                            .child(btn("ex-refresh", icon("refresh-cw", 14.0, c_muted()).into_any_element()).on_click(cx.listener(|this, _, _w, cx| {
                                this.children.clear();
                                this.rebuild_rows();
                                cx.notify();
                            })))
                            .child(btn("ex-collapse", div().child("−").into_any_element()).on_click(cx.listener(|this, _, _w, cx| {
                                this.expanded.clear();
                                this.rebuild_rows();
                                cx.notify();
                            })))
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .on_mouse_down(MouseButton::Right, cx.listener(|this, ev: &MouseDownEvent, _w, cx| {
                        // ファイルの無い空きところ: ルートのメニュー (新しいファイル / 貼り付けなど)
                        let root = this.root.clone();
                        this.ctx_menu_open(ev.position, root, true, cx)
                    }))
                    .child(
                uniform_list(
                    "tree",
                    self.rows.len(),
                    cx.processor(|this, range: Range<usize>, _w, cx| {
                        range
                            .map(|i| {
                                let r = &this.rows[i];
                                let (path, is_dir, depth) = (r.path.clone(), r.is_dir, r.depth);
                                let open = this.expanded.contains(&path);
                                let label = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                                let current = this.tabs.get(this.active).map(|t| t.path == path).unwrap_or(false);
                                div()
                                    .id(("row", i))
                                    .h(px(24.0))
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .pl(px(8.0 + depth as f32 * 14.0))
                                    .cursor_pointer()
                                    .text_color(rgb(if current { c_accent() } else { c_text() }))
                                    .hover(|s| s.bg(rgb(c_border())))
                                    .child(div().w(px(12.0)).text_color(rgb(c_muted())).child(if is_dir { if open { "▾" } else { "▸" } } else { "" }))
                                    .child(label)
                                    .on_mouse_down(MouseButton::Right, cx.listener({
                                        let path = path.clone();
                                        move |this, ev: &MouseDownEvent, _w, cx| {
                                            cx.stop_propagation();
                                            this.ctx_menu_open(ev.position, path.clone(), is_dir, cx)
                                        }
                                    }))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        if is_dir {
                                            this.toggle_dir(&path, cx)
                                        } else {
                                            this.open_file(path.clone(), window, cx)
                                        }
                                    }))
                            })
                            .collect::<Vec<_>>()
                    }),
                )
                .track_scroll(&self.tree_scroll)
                .size_full(),
                ),
            )
    }

    fn status_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut left = String::new();
        let mut right: Vec<AnyElement> = vec![];
        if let Some(t) = self.tabs.get(self.active) {
            let e = t.editor.read(cx);
            let (l, c) = e.buf.line_col(e.sel.1);
            left = t.path.strip_prefix(&self.root).unwrap_or(&t.path).to_string_lossy().replace(std::path::MAIN_SEPARATOR, "/");
            if e.buf.is_dirty() {
                left.push_str(" ●");
            }
            if e.conflict {
                left.push_str("   ⚠ ディスク上で変更されました (保存すると上書きします)");
            }
            if let Some((m, _)) = &self.notice {
                left.push_str("   ");
                left.push_str(m);
            }
            let n = e.sel.0.abs_diff(e.sel.1);
            right.push(format!("行 {}、列 {}{}", l + 1, c + 1, if n > 0 { format!(" ({n} 選択)") } else { String::new() }).into_any_element());
            right.push(e.lang.map(|l| l.name().to_string()).unwrap_or_else(|| tr("プレーンテキスト").to_string()).into_any_element());
            // LSP の状態と、診断の数
            let (ne, nw) = e.diag_counts();
            if let Some(l) = e.lang.and_then(|l| self.lsp_label(l)) {
                if l == "LSP なし" {
                    // 言語サーバーが無いとき: 押すと、設定の「言語」(インストール画面) を開く
                    right.insert(
                        0,
                        div()
                            .id("status-lsp")
                            .cursor_pointer()
                            .text_color(rgb(0xffd43b))
                            .hover(|s| s.text_color(rgb(c_accent())))
                            .child("LSP なし (インストール)")
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.settings_cat = 5;
                                this.open_settings(w, cx);
                            }))
                            .into_any_element(),
                    );
                } else {
                    right.insert(0, l.into_any_element());
                }
            }
            if ne + nw > 0 {
                right.insert(0, div().flex().gap_2().child(div().text_color(rgb(0xff6b6b)).child(format!("エラー {ne}"))).child(div().text_color(rgb(0xffd43b)).child(format!("警告 {nw}"))).into_any_element());
            }
            // 文字コードはクリックで切り替え (保存時の文字コードが変わる)
            right.push(
                div()
                    .id("status-enc")
                    .cursor_pointer()
                    .hover(|s| s.text_color(rgb(c_accent())))
                    .child(e.buf.enc.label())
                    .on_click(cx.listener(|this, _, _w, cx| {
                        this.enc_menu = !this.enc_menu;
                        cx.notify();
                    }))
                    .into_any_element(),
            );
            right.push((if e.buf.is_crlf() { "CRLF" } else { "LF" }).to_string().into_any_element());
        }
        div()
            .h(px(24.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_between()
            .px_3()
            .bg(bga(c_surface()))
            .border_t_1()
            .border_color(rgb(c_border()))
            .text_size(px(12.0))
            .text_color(rgb(c_muted()))
            .child(left)
            .child(div().flex().gap_4().children(right))
    }

    fn quick_el(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let q = self.quick.as_ref()?;
        let files = self.files.clone();
        let results = q.results.clone();
        let sel = q.selected;
        let cmd_mode = q.cmd_mode;
        let cmd_rows: Vec<String> = if cmd_mode { q.results.iter().map(|i| tr(COMMANDS[*i].1).to_string()).collect() } else { vec![] };
        Some(
            div().absolute().size_full()
            .child(div().absolute().size_full().block_mouse_except_scroll().on_mouse_down(MouseButton::Left, cx.listener(|this, _, w, cx| this.close_quick(w, cx))))
            .child(
            div().absolute().top(px(40.0)).w_full().flex().justify_center().child(
                div()
                    .w(px(560.0))
                    .block_mouse_except_scroll()
                    .flex()
                    .flex_col()
                    .rounded_md()
                    .bg(popup_bg())
                    .border_1()
                    .border_color(rgb(c_border()))
                    .shadow_lg()
                    .text_size(px(13.0))
                    .child(
                        div()
                            .m_2()
                            .px_2()
                            .h(px(30.0))
                            .flex()
                            .items_center()
                            .rounded_sm()
                            .bg(rgb(c_bg()))
                            .border_1()
                            .border_color(rgb(c_accent()))
                            .child(self.quick_field.clone()),
                    )
                    .child(
                        uniform_list(
                            "quick",
                            results.len(),
                            cx.processor(move |_this, range: Range<usize>, _w, _cx| {
                                let f = files.lock().unwrap();
                                range
                                    .map(|i| {
                                        let (dir, name) = if cmd_mode {
                                            (String::new(), cmd_rows[i].clone())
                                        } else {
                                            let rel = f.get(results[i]).cloned().unwrap_or_default();
                                            match rel.rsplit_once('/') {
                                                Some((d, n)) => (d.to_string(), n.to_string()),
                                                None => (String::new(), rel.clone()),
                                            }
                                        };
                                        div()
                                            .h(px(26.0))
                                            .px_3()
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .bg(rgb(if i == sel { c_border() } else { c_surface() }))
                                            .child(name)
                                            .child(div().text_size(px(11.0)).text_color(rgb(c_muted())).child(dir))
                                    })
                                    .collect::<Vec<_>>()
                            }),
                        )
                        .track_scroll(&self.quick_scroll)
                        .h(px((q.results.len().min(10) * 26) as f32 + 4.0)),
                    ),
            ),
            ),
        )
    }
}

impl Shell {
    fn btn(&self, id: &'static str, icon_name: &str, label: &str, f: impl Fn(&mut Shell, &mut Window, &mut Context<Shell>) + 'static, cx: &mut Context<Self>) -> Stateful<Div> {
        div()
            .id(id)
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .h(px(32.0))
            .rounded_md()
            .cursor_pointer()
            .text_color(rgb(c_accent()))
            .hover(|s| s.bg(rgb(c_border())))
            .child(icon(icon_name, 16.0, c_accent()))
            .child(tr_dyn(label))
            .on_click(cx.listener(move |this, _, w, cx| f(this, w, cx)))
    }

    fn menu_action(&mut self, m: usize, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        let editor = self.tabs.get(self.active).map(|t| t.editor.clone());
        match (m, i) {
            (0, 0) => self.pick(false, window, cx),
            (0, 1) => self.pick(true, window, cx),
            (0, 2) => {
                if let Some(e) = editor {
                    e.update(cx, |e, cx| e.save(cx))
                }
            }
            (0, 3) => self.close_tab(self.active, window, cx),
            (0, 5) => self.new_untitled(window, cx),
            (0, 6) => {
                if let Some(e) = editor {
                    self.save_as(e, window, cx)
                }
            }
            (0, 4) => self.open_settings(window, cx),
            (1, 0) => {
                if let Some(e) = editor {
                    e.update(cx, |e, cx| e.undo_cmd(false, cx))
                }
            }
            (1, 1) => {
                if let Some(e) = editor {
                    e.update(cx, |e, cx| e.undo_cmd(true, cx))
                }
            }
            (1, 2) | (1, 3) => {
                if let Some(e) = editor {
                    e.update(cx, |e, cx| e.open_find(i == 3, cx))
                }
            }
            (2, 0) => self.sidebar = !self.sidebar,
            (2, 1) => self.toggle_panel(window, cx),
            (2, 2) => self.toggle_chat(window, cx),
            _ => {}
        }
        cx.notify();
    }

    fn menu_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut bar = div().h(px(30.0)).flex_none().flex().items_center().px_2().gap_1().bg(bga(c_surface())).border_b_1().border_color(rgb(c_border())).text_size(px(13.0));
        for (i, (label, _)) in MENUS.iter().enumerate() {
            let open = self.menu == Some(i);
            bar = bar.child(
                div()
                    .id(("menu", i))
                    .w(px(72.0))
                    .h(px(24.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_sm()
                    .cursor_pointer()
                    .bg(if open { rgb(c_border()) } else { rgba(0) })
                    .hover(|s| s.bg(rgb(c_border())))
                    .child(tr_dyn(label))
                    .on_click(cx.listener(move |this, _, _w, cx| {
                        this.menu = if this.menu == Some(i) { None } else { Some(i) };
                        cx.notify();
                    })),
            );
        }
        let pill = |id: &'static str, label: String, on: bool| div().id(id).px_2().h(px(22.0)).flex().items_center().rounded_sm().cursor_pointer().text_size(px(12.0)).text_color(rgb(if on { c_accent() } else { c_muted() })).hover(|s| s.bg(rgb(c_border()))).child(label);
        let discord_on = self.prefs.settings.discord.enabled;
        bar.child(div().ml_auto().flex().items_center().gap_1().child(pill("btn-discord", if discord_on { tr("Discord: 表示中").into() } else { tr("Discord: 非表示").into() }, discord_on).on_click(cx.listener(|this, _, _w, cx| this.toggle_discord(cx)))).child(pill("btn-chat", tr("AI チャット").into(), self.chat.open).on_click(cx.listener(|this, _, w, cx| this.toggle_chat(w, cx)))))
    }

    fn menu_dropdown(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let m = self.menu?;
        let mut list = div()
            .absolute()
            .top(px(30.0))
            .left(px(8.0 + m as f32 * 76.0))
            .w(px(280.0))
            .py_1()
            .rounded_md()
            .bg(popup_bg_strong())
            .border_1()
            .border_color(rgb(c_border()))
            .shadow_lg()
            .text_size(px(13.0));
        for (i, (label, key)) in MENUS[m].1.iter().enumerate() {
            list = list.child(
                div()
                    .id(("mi", i))
                    .h(px(28.0))
                    .px_3()
                    .flex()
                    .items_center()
                    .justify_between()
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(c_border())))
                    .child(tr_dyn(label))
                    .child(div().text_size(px(11.0)).text_color(rgb(c_muted())).child(key.to_string()))
                    .on_click(cx.listener(move |this, _, w, cx| this.menu_action(m, i, w, cx))),
            );
        }
        // 背景 (外をクリックしたら閉じる) と一覧は兄弟にする。一覧のクリックを背景が奪わないように、
        // どちらも下の要素へクリックを通さない (occlude)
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
                            this.menu = None;
                            cx.notify();
                        })),
                )
                .child(list.block_mouse_except_scroll()),
        )
    }

    fn activity_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let item = |id: &'static str, name: &str, active: bool| {
            div()
                .id(id)
                .w(px(44.0))
                .h(px(44.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .border_l_2()
                .border_color(if active { rgb(c_accent()) } else { rgba(0) })
                .hover(|s| s.bg(rgb(c_border())))
                .child(icon(name, 22.0, if active { c_text() } else { c_muted() }))
        };
        div()
            .w(px(44.0))
            .flex_none()
            .flex()
            .flex_col()
            .justify_between()
            .bg(bga(c_bg()))
            .border_r_1()
            .border_color(rgb(c_border()))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(item("act-files", "files", self.sidebar && self.side == Side::Explorer).on_click(cx.listener(|this, _, _w, cx| {
                        if this.side == Side::Explorer {
                            this.sidebar = !this.sidebar;
                        } else {
                            this.side = Side::Explorer;
                            this.sidebar = true;
                        }
                        cx.notify();
                    })))
                    .child(item("act-search", "search", self.sidebar && self.side == Side::Search).on_click(cx.listener(|this, _, w, cx| {
                        if this.side == Side::Search && this.sidebar {
                            this.sidebar = false;
                            cx.notify();
                        } else {
                            this.open_search_view(w, cx);
                        }
                    }))),
            )
            .child(item("act-settings", "settings", self.settings_open).on_click(cx.listener(|this, _, w, cx| this.open_settings(w, cx))))
    }

    /// ファイルを開いていないときの画面 (VS Code のウェルカム画面に倣う)
    fn welcome(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut recent = div().flex().flex_col().gap_1();
        for (i, p) in self.recent.iter().take(5).enumerate() {
            let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| p.to_string_lossy().to_string());
            let p2 = p.clone();
            recent = recent.child(
                div()
                    .id(("recent", i))
                    .flex()
                    .gap_3()
                    .cursor_pointer()
                    .text_size(px(13.0))
                    .hover(|s| s.underline())
                    .child(div().text_color(rgb(c_accent())).child(name))
                    .child(div().text_color(rgb(c_muted())).child(p.parent().map(|d| d.to_string_lossy().to_string()).unwrap_or_default()))
                    .on_click(cx.listener(move |this, _, w, cx| this.open_path(p2.clone(), w, cx))),
            );
        }
        div()
            .size_full()
            .p(px(48.0))
            .flex()
            .flex_col()
            .gap_4()
            .child(div().text_size(px(34.0)).child("kawaiicodeeditor"))
            .child(div().text_color(rgb(c_muted())).child(tr("かわいくて軽いテキストエディタ")))
            .child(div().mt_4().text_size(px(18.0)).child(tr("スタート")))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(self.btn("w-open-file", "file-plus", &format!("{}  (Ctrl+O)", tr("ファイルを開く…")), |t, w, cx| t.pick(false, w, cx), cx))
                    .child(self.btn("w-open-folder", "folder-open", &format!("{}  (Ctrl+Alt+O)", tr("フォルダーを開く…")), |t, w, cx| t.pick(true, w, cx), cx)),
            )
            .children((!self.recent.is_empty()).then(|| div().mt_4().text_size(px(18.0)).child(tr("最近"))))
            .child(recent)
            .into_any_element()
    }
}

impl Render for Shell {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
if self.term_closed {            self.term_closed = false;            if !self.settings_open && self.quick.is_none() {                match self.terminals.get(self.term_active) {                    Some(t) if self.panel => {                        let fh = t.read(cx).focus.clone();                        w.focus(&fh, cx);                    }                    _ => self.focus_editor(w, cx),                }            }        }
        // 設定・Ctrl+P・リネームの入力欄が出ている間は、フォーカスを入力欄に保つ (モーダル内をクリックしても外れないように)
        let want = if self.settings_open {
            Some(self.settings_search.read(cx).focus.clone())
        } else if self.quick.is_some() {
            Some(self.quick_field.read(cx).focus.clone())
        } else if self.fsp.is_some() {
            Some(self.fsp_field.read(cx).focus.clone())
        } else if self.rename.is_some() {
            Some(self.rename_field.read(cx).focus.clone())
        } else {
            None
        };
        if let Some(fh) = want {
            if !fh.is_focused(w) {
                w.focus(&fh, cx);
            }
        }
        // ファイル一覧の収集が終わる前に開いた Ctrl+P を、集まったら更新する
        if self.quick.as_ref().map(|q| q.results.is_empty()).unwrap_or(false) && !self.files.lock().unwrap().is_empty() {
            self.refilter();
            cx.notify();
        }
        let has_tab = self.tabs.get(self.active).is_some();
        let main: AnyElement = match self.tabs.get(self.active) {
            Some(t) => t.editor.clone().into_any_element(),
            None => self.welcome(cx),
        };
        let area = self.editor_area(main, cx);
        // 右下の大きなキャラクター (透過)。編集中は文字が読めるよう薄くする
        let chara = div()
            .absolute()
            .right(px(12.0))
            .bottom(px(8.0))
            .w(px(440.0))
            .h(px(440.0))
            .opacity(if !self.prefs.settings.window.character { 0.0 } else if has_tab { self.prefs.settings.window.character_opacity } else { self.prefs.settings.window.character_opacity_start })
            .child(img(asset_path("empty_tachie.png")).size_full().object_fit(ObjectFit::Contain));
        let sidebar: Option<AnyElement> = self.sidebar.then(|| match (self.folder_open, self.side) {
            (false, _) => self.sidebar_empty(cx).into_any_element(),
            (true, Side::Explorer) => self.sidebar_el(cx).into_any_element(),
            (true, Side::Search) => self.sidebar_search(cx).into_any_element(),
        });
        div()
            .id("shell")
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(|this, ev: &KeyDownEvent, w, cx| {
                this.remap_key(ev, w, cx);
            }))
            .on_key_down(cx.listener(|this, ev, w, cx| this.on_key(ev, w, cx)))
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, w, cx| {
                if this.panel_drag {
                    // 下パネルの高さを、マウスの位置に合わせる (ステータスバーの 24px を除く)
                    let h = w.viewport_size().height.as_f32() - ev.position.y.as_f32() - 24.0;
                    this.panel_h = h.clamp(120.0, (w.viewport_size().height.as_f32() - 200.0).max(160.0));
                    cx.notify();
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _w, cx| {
                if this.panel_drag {
                    this.panel_drag = false;
                    cx.notify();
                }
            }))
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(bga(c_bg()))
            .text_color(rgb(c_text()))
            .font_family(ke_core::i18n::language().font_family())
            .child(self.menu_bar(cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(self.activity_bar(cx))
                    .children(sidebar)
                    .child(div().flex_1().min_w_0().relative().flex().flex_col().bg(bga(c_editor_bg())).child(chara).child(div().flex_1().min_h_0().child(self.drop_zones(area, cx))).children(self.panel_el(cx)))
                    .children(self.chat_el(cx)),
            )
            .child(self.status_bar(cx))
            .children(self.quick_el(cx))
            .children(self.rename_el(cx))
            .children(self.fsp_el(cx))
            .children(self.ctx_el(w, cx))
            .children(self.settings_modal(cx))
            .children(self.enc_menu_el(cx))
            .children(self.menu_dropdown(cx))
    }
}

impl Shell {
    fn sidebar_empty(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .w(px(240.0))
            .flex_none()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .bg(bga(c_surface()))
            .border_r_1()
            .border_color(rgb(c_border()))
            .text_size(px(13.0))
            .child(div().text_size(px(11.0)).text_color(rgb(c_muted())).child(tr("エクスプローラー")))
            .child(div().text_color(rgb(c_muted())).child(tr("フォルダーを開いていません")))
            .child(self.btn("sb-open-folder", "folder-open", tr("フォルダーを開く"), |t, w, cx| t.pick(true, w, cx), cx))
    }
}

fn main() {
    // 引数のパスは、絶対パスにしておく (2 つ目の起動から 1 つ目へ渡すため)
    let args: Vec<PathBuf> = std::env::args()
        .skip(1)
        .map(PathBuf::from)
        .map(|p| {
            let a = std::fs::canonicalize(&p).unwrap_or(p);
            PathBuf::from(a.to_string_lossy().trim_start_matches(r"\\?\"))
        })
        .collect();
    // すでに起動していれば、そちらで開いて終了する (開発用: KE_NO_SINGLE=1 で無効)
    let single = std::env::var("KE_NO_SINGLE").is_err();
    if single && ipc::forward(&args) {
        return;
    }
    let ipc_rx = if single { ipc::serve() } else { None };
    let session = if std::env::var("KE_NO_SESSION").is_ok() { None } else { ke_core::session::Session::load() };
    // フォルダーの引数があればそれを開く。なければ前回のフォルダー。ファイルだけなら、その親フォルダー
    let dir_arg = args.iter().find(|p| p.is_dir()).cloned();
    let files: Vec<PathBuf> = args.iter().filter(|p| p.is_file()).cloned().collect();
    let root = dir_arg
        .or_else(|| session.as_ref().and_then(|s| s.folder.as_ref()).map(PathBuf::from).filter(|p| p.is_dir()))
        .or_else(|| files.first().and_then(|f| f.parent().map(|d| d.to_path_buf())));
    // 前回の大きさが無いときの初期サイズ (大きめ。画面が小さければ、画面の 90% に収める)
    let saved_size = session.as_ref().and_then(|s| s.window_size).filter(|(w, h)| *w >= 640.0 && *h >= 420.0 && *w < 8000.0 && *h < 6000.0);
    gpui_kit::application().with_assets(gpui_kit::assets::AllAssets).run(move |cx| {
        gpui_kit::init(cx);
        let mut fonts = Vec::new();
        for f in ["LINESeedJP_OTF_Rg.otf", "LINESeedJP_OTF_Bd.otf", "PlemolJPConsole-Regular.ttf", "PlemolJPConsole-Bold.ttf"] {
            if let Ok(b) = std::fs::read(asset_path(&format!("fonts/{f}"))) {
                fonts.push(std::borrow::Cow::Owned(b));
            }
        }
        let _ = cx.text_system().add_fonts(fonts);
let win_size = saved_size.unwrap_or_else(|| {            let (dw, dh) = cx.primary_display().map(|d| (d.bounds().size.width.as_f32(), d.bounds().size.height.as_f32())).unwrap_or((1920.0, 1080.0));            (1440.0_f32.min(dw * 0.9), 900.0_f32.min(dh * 0.9))        });
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(win_size.0), px(win_size.1)), cx))),
            window_min_size: Some(size(px(640.0), px(420.0))),
            titlebar: Some(TitlebarOptions { title: Some("kawaiicodeeditor".into()), ..Default::default() }),
            ..Default::default()
        };
        let _ = FONT;
        gpui_kit::open_window(options, cx, |window, cx| {
            let shell = cx.new(|cx| Shell::new(root, window, cx));
            shell.update(cx, |s, cx| {
                s.ipc_rx = ipc_rx;
                s.load_prefs(cx);
                // 前回のタブを戻してから、引数のファイルを開く
                if let Some(sess) = &session {
                    s.restore_session(sess, window, cx);
                }
                let had_files = !files.is_empty();
                for f in files {
                    s.open_file(f, window, cx);
                }
                if !had_files && s.tabs.is_empty() {
                    window.focus(&s.focus, cx);
                }
                dev_hooks(s, window, cx);
                s.start_watch(cx);
                s.start_lsp_loop(window, cx);
            });
            // 閉じる直前にも、状態を保存する (未保存の内容は退避される)
            let sh = shell.clone();
            window.on_window_should_close(cx, move |window, cx| {
                sh.update(cx, |s, cx| {
                    if !s.no_session {
                        s.save_session(window, cx);
                    }
                });
                true
            });
            shell
        })
        .expect("ウィンドウを開けません");
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        cx.activate(true);
    });
}

/// 開発・テスト用の環境変数 (KE_DEV_*)
fn dev_hooks(s: &mut Shell, window: &mut Window, cx: &mut Context<Shell>) {
    // KE_DEV_QUICK=<検索語>: 起動時に Ctrl+P を開く
    if let Ok(q) = std::env::var("KE_DEV_QUICK") {
        s.open_quick(window, cx);
        s.quick_field.update(cx, |f, cx| f.set_text(&q, cx));
        if let Some(x) = &mut s.quick {
            x.query = q;
        }
        s.refilter();
    }
    // KE_DEV_SEARCH=<検索語> (KE_DEV_REPLACE=<置換後>): フォルダー検索を開く
    if let Ok(q) = std::env::var("KE_DEV_SEARCH") {
        s.search_field.update(cx, |f, cx| f.set_text(&q, cx));
        s.open_search_view(window, cx);
        s.run_search(cx);
        if let Ok(r) = std::env::var("KE_DEV_REPLACE") {
            s.replace_field.update(cx, |f, cx| f.set_text(&r, cx));
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(std::time::Duration::from_millis(2500)).await;
                let _ = this.update(cx, |t, cx| {
                    t.do_replace(cx);
                    t.do_replace(cx);
                });
            })
            .detach();
        }
    }
    if let Ok(m) = std::env::var("KE_DEV_MENU") {
        s.menu = m.parse().ok();
    }
    if let Ok(id) = std::env::var("KE_DEV_PKG") {
        if let Some(p) = ke_lsp::pkg::by_id(&id) {
            s.pkg_install(p.id, cx);
        }
    }
    if std::env::var("KE_DEV_ENC").is_ok() {
        s.enc_menu = true;
    }
    // KE_DEV_CMD=<コマンド id>: 6 秒後にコマンドパレットのコマンドを実行する
    if let Ok(id) = std::env::var("KE_DEV_CMD") {
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(6000)).await;
            let _ = this.update_in(cx, |t, w, cx| t.run_command(&id, w, cx));
        })
        .detach();
    }
    // KE_DEV_TERM=<コマンド>: ターミナルを開いて、2.5 秒後にそのコマンドを実行する
    if let Ok(cmd) = std::env::var("KE_DEV_TERM") {
        s.show_panel(panel::PanelMode::Terminal, window, cx);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(2500)).await;
            let _ = this.update(cx, |t, cx| {
                t.new_terminal(cx);
                if let Some(tv) = t.terminals.last() {
                    tv.update(cx, |tv, _| tv.send_text(&format!("{cmd}\r")))
                }
            });
        })
        .detach();
    }
    if std::env::var("KE_DEV_PANEL").is_ok() {
        s.panel = true;
    }
    if std::env::var("KE_DEV_SETTINGS").is_ok() {
        s.open_settings(window, cx);
if let Ok(q) = std::env::var("KE_DEV_SQ") {            s.settings_search.update(cx, |f, cx| f.set_text(&q, cx));        }
if let Ok(k) = std::env::var("KE_DEV_DD") {            s.dd = Some(Box::leak(k.into_boxed_str()));        }        if let Ok(c) = std::env::var("KE_DEV_CAT") {            s.settings_cat = c.parse().unwrap_or(0);        }
    }
    // KE_DEV_LATE="op;op": LSP が準備できた頃 (25 秒後) に実行する
    if let Ok(ops) = std::env::var("KE_DEV_LATE") {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_secs(25)).await;
            let _ = this.update(cx, |t, cx| {
                if let Some(tab) = t.tabs.first() {
                    tab.editor.update(cx, |e, cx| ops.split(';').for_each(|o| e.dev_op(o, cx)));
                }
            });
        })
        .detach();
    }
    // KE_DEV_OPS="op;op": 起動直後に最初のタブで実行する
    if let (Ok(ops), Some(t)) = (std::env::var("KE_DEV_OPS"), s.tabs.first()) {
        t.editor.update(cx, |e, cx| ops.split(';').for_each(|o| e.dev_op(o, cx)));
    }
}

impl Shell {
    /// フォルダー検索パネル
    fn sidebar_search(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let toggle = |id: &'static str, label: &str, on: bool| {
            div()
                .id(id)
                .w(px(26.0))
                .h(px(26.0))
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .rounded_sm()
                .cursor_pointer()
                .text_size(px(12.0))
                .bg(rgb(if on { c_accent_dim() } else { c_surface() }))
                .hover(|s| s.bg(rgb(c_border())))
                .child(tr_dyn(label))
        };
        let total: usize = self.s_hits.iter().map(|f| f.hits.len()).sum();
        let summary = if let Some(m) = &self.s_msg {
            m.clone()
        } else if let Some(e) = &self.s_err {
            format!("エラー: {e}")
        } else if self.s_busy {
            "検索中…".to_string()
        } else if self.search_field.read(cx).text.is_empty() {
            String::new()
        } else if total == 0 {
            "一致なし".to_string()
        } else {
            format!("{} 件 / {} ファイル{}", total, self.s_hits.len(), if self.s_truncated { " (上限に達しました)" } else { "" })
        };
        div()
            .w(px(300.0))
            .flex_none()
            .flex()
            .flex_col()
            .bg(bga(c_surface()))
            .border_r_1()
            .border_color(rgb(c_border()))
            .text_size(px(13.0))
            .child(div().px_3().h(px(34.0)).flex().items_center().text_size(px(11.0)).text_color(rgb(c_muted())).child("検索"))
            .child(
                div()
                    .px_2()
                    .pb_2()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(div().flex_1().h(px(28.0)).px_2().rounded_sm().bg(rgb(c_bg())).border_1().border_color(rgb(c_accent())).child(self.search_field.clone()))
                    .child(toggle("s-case", "Aa", self.s_case).on_click(cx.listener(|this, _, _w, cx| {
                        this.s_case = !this.s_case;
                        this.run_search(cx);
                    })))
                    .child(toggle("s-regex", ".*", self.s_regex).on_click(cx.listener(|this, _, _w, cx| {
                        this.s_regex = !this.s_regex;
                        this.run_search(cx);
                    }))),
            )
.child(                div()                    .px_2()                    .pb_2()                    .flex()                    .items_center()                    .gap_1()                    .child(div().flex_1().h(px(28.0)).px_2().rounded_sm().bg(rgb(c_bg())).border_1().border_color(rgb(c_border())).child(self.replace_field.clone()))                    .child(                        div()                            .id("s-replace-all")                            .h(px(28.0))                            .px_2()                            .flex()                            .flex_none()                            .items_center()                            .rounded_sm()                            .cursor_pointer()                            .text_size(px(12.0))                            .bg(rgb(if self.s_confirm { c_accent() } else { c_accent_dim() }))                            .hover(|s| s.bg(rgb(c_accent())))                            .child(if self.s_confirm { "本当に置換" } else { "すべて置換" })                            .on_click(cx.listener(|this, _, _w, cx| this.do_replace(cx))),                    ),            )
            .child(div().px_3().pb_1().text_size(px(11.0)).text_color(rgb(c_muted())).child(summary))
            .child(
                uniform_list(
                    "search-rows",
                    self.s_rows.len(),
                    cx.processor(|this, range: Range<usize>, _w, cx| {
                        range
                            .map(|i| match this.s_rows[i] {
                                SRow::File(fi) => {
                                    let f = &this.s_hits[fi];
                                    let (dir, name) = match f.rel.rsplit_once('/') {
                                        Some((d, n)) => (d.to_string(), n.to_string()),
                                        None => (String::new(), f.rel.clone()),
                                    };
                                    div()
                                        .id(("sf", i))
                                        .h(px(24.0))
                                        .px_3()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .overflow_hidden()
                                        .child(div().text_color(rgb(c_text())).child(name))
                                        .child(div().text_size(px(11.0)).text_color(rgb(c_muted())).child(dir))
                                        .child(div().ml_auto().text_size(px(11.0)).text_color(rgb(c_accent())).child(f.hits.len().to_string()))
                                }
                                SRow::Hit(fi, hi) => {
                                    let h = &this.s_hits[fi].hits[hi];
                                    let chars: Vec<char> = h.text.chars().collect();
                                    let a = h.text_col.min(chars.len());
                                    let b = (a + h.len).min(chars.len());
                                    let (pre, mid, post): (String, String, String) = (chars[..a].iter().collect(), chars[a..b].iter().collect(), chars[b..].iter().collect());
                                    div()
                                        .id(("sh", i))
                                        .h(px(22.0))
                                        .pl(px(24.0))
                                        .pr_2()
                                        .flex()
                                        .items_center()
                                        .overflow_hidden()
                                        .cursor_pointer()
                                        .hover(|s| s.bg(rgb(c_border())))
                                        .text_color(rgb(c_muted()))
                                        .font_family(FONT)
                                        .text_size(px(12.0))
                                        .child(div().flex_none().w(px(34.0)).text_color(rgb(c_gutter())).child((h.line + 1).to_string()))
                                        .child(pre.trim_start().to_string())
                                        .child(div().bg(rgba(c_selection())).text_color(rgb(c_text())).child(mid))
                                        .child(post)
                                        .on_click(cx.listener(move |this, _, w, cx| this.open_hit(fi, hi, w, cx)))
                                }
                            })
                            .collect::<Vec<_>>()
                    }),
                )
                .track_scroll(&self.s_scroll)
                .flex_1(),
            )
    }
}

/// コマンドパレットのコマンド: (id, 表示名)。今のところ、必要なものだけ
const COMMANDS: &[(&str, &str)] = &[("chat.toggle", "AI チャットを開く / 閉じる (Open Chat)"), ("discord.toggle", "Discord アクティビティの表示 / 非表示"), ("settings.open", "設定を開く (Open Settings)"), ("markdown.preview", "Markdown プレビューを横に開く (Markdown Preview)"), ("view.split", "エディターを右に分割 / 解除 (Split Editor)"), ("view.panel", "パネルの表示切替 (Toggle Panel)"), ("terminal.new", "新しいターミナル (New Terminal)")];

impl Shell {
    /// Ctrl+Shift+P: コマンドパレットを開く (Ctrl+P の入力欄に > が付いた状態)
    fn open_commands(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_quick(window, cx);
        self.quick_field.update(cx, |f, cx| f.set_text(">", cx));
        if let Some(q) = &mut self.quick {
            q.query = ">".to_string();
        }
        self.refilter();
        cx.notify();
    }

    pub(crate) fn run_command(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        match id {
            "settings.open" => self.open_settings(window, cx),
            "markdown.preview" => self.open_preview(window, cx),
            "view.split" => self.toggle_split(window, cx),
            "file.new" => self.new_untitled(window, cx),
            "dev.ctx_root" => {
                let r = self.root.clone();
                self.ctx_menu_open(point(px(120.0), px(300.0)), r, true, cx)
            }
            "dev.ctx_file" => {
                if let Some(r) = self.rows.iter().find(|r| !r.is_dir).map(|r| r.path.clone()) {
                    self.ctx_menu_open(point(px(120.0), px(200.0)), r, false, cx)
                }
            }
            "chat.toggle" => self.toggle_chat(window, cx),
            "discord.toggle" => self.toggle_discord(cx),
            "dev.drop_right" => self.drop_tab(1, true, window, cx),
            "view.panel" => self.toggle_panel(window, cx),
            "terminal.new" => self.add_terminal(window, cx),
            _ => {}
        }
    }
}

impl Shell {
    /// Discord のアクティビティを、今の状態に合わせる (5 秒ごと)
    pub(crate) fn discord_tick(&mut self, _cx: &mut Context<Self>) {
        let d = &self.prefs.settings.discord;
        let id = if d.client_id.trim().is_empty() { discord::DEFAULT_CLIENT_ID.to_string() } else { d.client_id.trim().to_string() };
        if !d.enabled || id.is_empty() {
            self.discord.send(discord::Cmd::Hide);
            return;
        }
        let details = match self.tabs.get(self.active) {
            Some(t) => format!("編集中: {}", t.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()),
            None => "待機中".to_string(),
        };
        let state = if self.folder_open { self.root.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default() } else { "kawaiicodeeditor".to_string() };
        self.discord.send(discord::Cmd::Show { client_id: id, details, state });
    }

    /// 右上の Discord ボタン: アクティビティの表示 / 非表示
    pub(crate) fn toggle_discord(&mut self, cx: &mut Context<Self>) {
        let on = !self.prefs.settings.discord.enabled;
        self.update_settings(|s| s.discord.enabled = on, cx);
        let id_empty = self.prefs.settings.discord.client_id.trim().is_empty() && discord::DEFAULT_CLIENT_ID.is_empty();
        if on && id_empty {
            self.notify_user("Discord のアプリケーション ID が未設定です (config.toml の [discord] client_id)", cx);
        }
        self.discord_tick(cx);
        cx.notify();
    }
}

/// その言語に必要なフォントを登録する (登録済みは飛ばす)
fn ensure_lang_fonts(l: ke_core::i18n::Lang, cx: &App) {
    static LOADED: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    let mut loaded = LOADED.lock().unwrap();
    let mut fonts: Vec<std::borrow::Cow<'static, [u8]>> = vec![];
    for f in l.font_files() {
        if loaded.contains(f) {
            continue;
        }
        if let Ok(b) = std::fs::read(asset_path(&format!("fonts/{f}"))) {
            fonts.push(std::borrow::Cow::Owned(b));
            loaded.push(f);
        }
    }
    if !fonts.is_empty() {
        let _ = cx.text_system().add_fonts(fonts);
    }
}

impl Shell {
    /// Ctrl+N: 名前の無い新しいファイルを開く
    pub(crate) fn new_untitled(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut n = 1;
        while self.tabs.iter().any(|t| t.path == PathBuf::from(format!("Untitled-{n}"))) {
            n += 1;
        }
        let path = PathBuf::from(format!("Untitled-{n}"));
        let editor = cx.new(|cx| {
            let mut e = EditorView::new(Buffer::from_str(""), None, cx);
            e.untitled = true;
            e
        });
        cx.observe(&editor, |_, _, cx| cx.notify()).detach();
        cx.subscribe_in(&editor, window, |this, ed, ev: &EditorEvent, window, cx| this.on_editor_event(ed, ev, window, cx)).detach();
        let group = self.cur_group();
        self.tabs.push(Tab { path, editor, group });
        let i = self.tabs.len() - 1;
        self.activate(i, window, cx);
    }

    /// 名前を付けて保存 (名前の無いファイルの保存、または Ctrl+Shift+S)
    pub(crate) fn save_as(&mut self, ed: Entity<EditorView>, _window: &mut Window, cx: &mut Context<Self>) {
        let dir = if self.folder_open { self.root.clone() } else { std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default() };
        let rx = cx.prompt_for_new_path(&dir, None);
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(path))) = rx.await else { return };
            let bytes = ed.update(cx, |e, _| e.buf.to_bytes());

            if let Err(e) = std::fs::write(&path, bytes) {
                let _ = this.update(cx, |t, cx| t.notify_user(&format!("保存できません: {e}"), cx));
                return;
            }
            let _ = this.update(cx, |t, cx| {
                ed.update(cx, |e, cx| e.finish_save_as(path.clone(), cx));
                if let Some(tab) = t.tabs.iter_mut().find(|x| x.editor == ed) {
                    tab.path = path.clone();
                }
                t.split = None;
                for x in &mut t.tabs {
                    x.group = 0;
                }
                t.add_recent(&path);
                t.children.clear();
                t.rebuild_rows();
                cx.notify();
            });
        })
        .detach();
    }
}
