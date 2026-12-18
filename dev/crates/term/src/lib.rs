//! 内蔵ターミナルの本体 (UI 非依存)。疑似端末 (Windows では ConPTY) とエスケープシーケンスの解釈は
//! `alacritty_terminal` に任せ、ここでは「起動・入力・サイズ変更・画面のスナップショット」だけを出す。
use alacritty_terminal::event::{Event, EventListener, WindowSize};
use alacritty_terminal::event_loop::{EventLoop, EventLoopSender, Msg};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::{Config, Term, TermMode};
use alacritty_terminal::tty::{self, Options, Shell};
use alacritty_terminal::vte::ansi::{Color, NamedColor};
use std::borrow::Cow;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// 起動するシェル
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShellSpec {
    pub program: String,
    pub args: Vec<String>,
}

/// 画面の 1 マス
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub ch: char,
    /// 文字色 (RRGGBB)。None は既定の文字色
    pub fg: Option<u32>,
    /// 背景色 (RRGGBB)。None は既定の背景
    pub bg: Option<u32>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    /// 全角文字の 2 マス目 (描かない)
    pub spacer: bool,
    pub wide: bool,
}

pub struct Snapshot {
    pub cols: usize,
    pub rows: usize,
    pub cells: Vec<Cell>,
    /// カーソル (行, 列)。非表示や、スクロールで見えないときは None
    pub cursor: Option<(usize, usize)>,
}

impl Snapshot {
    pub fn cell(&self, row: usize, col: usize) -> &Cell {
        &self.cells[row * self.cols + col]
    }

    /// 1 行ぶんの文字列 (末尾の空白は除く)。テスト・コピー用
    pub fn line_text(&self, row: usize) -> String {
        let s: String = (0..self.cols).filter(|c| !self.cell(row, *c).spacer).map(|c| self.cell(row, c).ch).collect();
        s.trim_end().to_string()
    }
}

#[derive(Clone)]
struct Proxy {
    dirty: Arc<AtomicBool>,
    exited: Arc<AtomicBool>,
    title: Arc<Mutex<String>>,
    sender: Arc<Mutex<Option<EventLoopSender>>>,
}

impl EventListener for Proxy {
    fn send_event(&self, event: Event) {
        match event {
            Event::Wakeup => self.dirty.store(true, Ordering::Relaxed),
            Event::Title(t) => {
                *self.title.lock().unwrap() = t;
                self.dirty.store(true, Ordering::Relaxed);
            }
            Event::ResetTitle => self.title.lock().unwrap().clear(),
            // シェルからの要求 (カーソル位置の問い合わせへの返答など) は、そのまま書き戻す
            Event::PtyWrite(s) => {
                if let Some(tx) = self.sender.lock().unwrap().as_ref() {
                    let _ = tx.send(Msg::Input(Cow::Owned(s.into_bytes())));
                }
            }
            Event::Exit | Event::ChildExit(_) => {
                self.exited.store(true, Ordering::Relaxed);
                self.dirty.store(true, Ordering::Relaxed);
            }
            _ => {}
        }
    }
}

struct Size {
    cols: usize,
    rows: usize,
}

impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.rows
    }
    fn screen_lines(&self) -> usize {
        self.rows
    }
    fn columns(&self) -> usize {
        self.cols
    }
}

pub struct Terminal {
    term: Arc<FairMutex<Term<Proxy>>>,
    sender: EventLoopSender,
    dirty: Arc<AtomicBool>,
    exited: Arc<AtomicBool>,
    title: Arc<Mutex<String>>,
    /// ライトテーマ用の配色にするか
    light: AtomicBool,
    cols: usize,
    rows: usize,
}

fn window_size(cols: usize, rows: usize) -> WindowSize {
    WindowSize { num_lines: rows as u16, num_cols: cols as u16, cell_width: 8, cell_height: 16 }
}

impl Terminal {
    pub fn spawn(spec: &ShellSpec, cwd: Option<PathBuf>, cols: usize, rows: usize) -> std::io::Result<Terminal> {
        let (cols, rows) = (cols.max(2), rows.max(1));
        let dirty = Arc::new(AtomicBool::new(true));
        let exited = Arc::new(AtomicBool::new(false));
        let title = Arc::new(Mutex::new(String::new()));
        let sender_slot = Arc::new(Mutex::new(None));
        let proxy = Proxy { dirty: dirty.clone(), exited: exited.clone(), title: title.clone(), sender: sender_slot.clone() };
        let term = Arc::new(FairMutex::new(Term::new(Config::default(), &Size { cols, rows }, proxy.clone())));
        let mut env = std::collections::HashMap::new();
        env.insert("TERM".to_string(), "xterm-256color".to_string());
        env.insert("COLORTERM".to_string(), "truecolor".to_string());
        let opts = Options { shell: Some(Shell::new(spec.program.clone(), spec.args.clone())), working_directory: cwd, drain_on_exit: true, env, escape_args: true };
        let pty = tty::new(&opts, window_size(cols, rows), 0)?;
        let event_loop = EventLoop::new(term.clone(), proxy, pty, false, false)?;
        let sender = event_loop.channel();
        *sender_slot.lock().unwrap() = Some(sender.clone());
        let _ = event_loop.spawn();
        Ok(Terminal { term, sender, dirty, exited, title, light: AtomicBool::new(false), cols, rows })
    }

    /// シェルへキー入力 (文字・制御コード) を送る
    pub fn write(&self, bytes: &[u8]) {
        let _ = self.sender.send(Msg::Input(Cow::Owned(bytes.to_vec())));
    }

    pub fn resize(&mut self, cols: usize, rows: usize) {
        let (cols, rows) = (cols.max(2), rows.max(1));
        if (cols, rows) == (self.cols, self.rows) {
            return;
        }
        self.cols = cols;
        self.rows = rows;
        self.term.lock().resize(Size { cols, rows });
        let _ = self.sender.send(Msg::Resize(window_size(cols, rows)));
        self.dirty.store(true, Ordering::Relaxed);
    }

    /// 配色を、ライト / ダークに合わせる (変わったら、画面を描き直す)
    pub fn set_light(&self, light: bool) {
        if self.light.swap(light, Ordering::Relaxed) != light {
            self.dirty.store(true, Ordering::Relaxed);
        }
    }

    pub fn size(&self) -> (usize, usize) {
        (self.cols, self.rows)
    }

    /// 画面が変わっていたら true (取り出すと false に戻る)
    pub fn take_dirty(&self) -> bool {
        self.dirty.swap(false, Ordering::Relaxed)
    }

    pub fn exited(&self) -> bool {
        self.exited.load(Ordering::Relaxed)
    }

    pub fn title(&self) -> String {
        self.title.lock().unwrap().clone()
    }

    /// 履歴をさかのぼる (正の数 = 上へ)
    pub fn scroll(&self, lines: i32) {
        self.term.lock().scroll_display(Scroll::Delta(lines));
        self.dirty.store(true, Ordering::Relaxed);
    }

    pub fn scroll_to_bottom(&self) {
        self.term.lock().scroll_display(Scroll::Bottom);
        self.dirty.store(true, Ordering::Relaxed);
    }

    /// 括弧付きペースト (ブラケットペースト) に対応しているか
    pub fn bracketed_paste(&self) -> bool {
        self.term.lock().mode().contains(TermMode::BRACKETED_PASTE)
    }

    /// アプリケーションカーソルモード (矢印キーの送り方が変わる) か
    pub fn app_cursor(&self) -> bool {
        self.term.lock().mode().contains(TermMode::APP_CURSOR)
    }

    pub fn snapshot(&self) -> Snapshot {
        let term = self.term.lock();
        let grid = term.grid();
        let (cols, rows) = (self.cols, self.rows);
        let light = self.light.load(Ordering::Relaxed);
        let off = grid.display_offset() as i32;
        let mut cells = Vec::with_capacity(cols * rows);
        for r in 0..rows {
            let line = Line(r as i32 - off);
            for c in 0..cols {
                let cell = &grid[line][Column(c)];
                let flags = cell.flags;
                let (mut fg, mut bg) = (resolve(cell.fg, light), resolve(cell.bg, light));
                if flags.contains(Flags::INVERSE) {
                    // 反転: 既定色のときは、白黒を入れ替える
                    let (f, b) = (fg, bg);
                    fg = Some(b.unwrap_or(if light { 0xFFFFFF } else { 0x000000 }));
                    bg = Some(f.unwrap_or(if light { 0x333333 } else { 0xCCCCCC }));
                }
                cells.push(Cell {
                    ch: if flags.contains(Flags::HIDDEN) { ' ' } else { cell.c },
                    fg,
                    bg,
                    bold: flags.contains(Flags::BOLD),
                    italic: flags.contains(Flags::ITALIC),
                    underline: flags.intersects(Flags::ALL_UNDERLINES),
                    spacer: flags.contains(Flags::WIDE_CHAR_SPACER),
                    wide: flags.contains(Flags::WIDE_CHAR),
                });
            }
        }
        let cur = grid.cursor.point;
        let cr = cur.line.0 + off;
        let cursor = (off == 0 && term.mode().contains(TermMode::SHOW_CURSOR) && cr >= 0 && (cr as usize) < rows && cur.column.0 < cols).then_some((cr as usize, cur.column.0));
        Snapshot { cols, rows, cells, cursor }
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = self.sender.send(Msg::Shutdown);
    }
}

/// ライトテーマ用 (白い背景で、黄色や水色が読めるよう、暗めにしたもの)
const ANSI_LIGHT: [u32; 16] = [
    0x000000, 0xCD3131, 0x00A000, 0x949800, 0x0451A5, 0xBC05BC, 0x0598BC, 0x555555, // 通常
    0x666666, 0xCD3131, 0x14A014, 0x8A8F00, 0x0451A5, 0xBC05BC, 0x0598BC, 0x777777, // 明るい
];

/// ダークテーマ用
const ANSI: [u32; 16] = [
    0x000000, 0xCD3131, 0x0DBC79, 0xE5E510, 0x2472C8, 0xBC3FBC, 0x11A8CD, 0xE5E5E5, // 通常
    0x666666, 0xF14C4C, 0x23D18B, 0xF5F543, 0x3B8EEA, 0xD670D6, 0x29B8DB, 0xFFFFFF, // 明るい
];

/// 色の指定 → RRGGBB。既定の文字色・背景色は None
fn resolve(c: Color, light: bool) -> Option<u32> {
    let ansi = if light { &ANSI_LIGHT } else { &ANSI };
    match c {
        Color::Spec(rgb) => Some(((rgb.r as u32) << 16) | ((rgb.g as u32) << 8) | rgb.b as u32),
        Color::Indexed(i) => Some(indexed(i, light)),
        Color::Named(n) => match n {
            NamedColor::Foreground | NamedColor::Background | NamedColor::Cursor | NamedColor::BrightForeground | NamedColor::DimForeground => None,
            other => {
                let i = other as usize;
                if i < 16 {
                    Some(ansi[i])
                } else {
                    // Dim* は、対応する通常色
                    let base = i - NamedColor::DimBlack as usize;
                    ansi.get(base).copied()
                }
            }
        },
    }
}

/// xterm の 256 色
fn indexed(i: u8, light: bool) -> u32 {
    match i {
        0..=15 => if light { ANSI_LIGHT[i as usize] } else { ANSI[i as usize] },
        16..=231 => {
            let n = i - 16;
            let lv = |v: u8| if v == 0 { 0u32 } else { 55 + 40 * v as u32 };
            (lv(n / 36) << 16) | (lv((n / 6) % 6) << 8) | lv(n % 6)
        }
        _ => {
            let g = 8 + 10 * (i - 232) as u32;
            (g << 16) | (g << 8) | g
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_conversion() {
        assert_eq!(indexed(1, false), 0xCD3131);
        assert_eq!(indexed(16, false), 0x000000);
        assert_eq!(indexed(231, false), 0xFFFFFF);
        assert_eq!(indexed(232, false), 0x080808);
        // ライトテーマの黄色は、白い背景で読めるよう暗い
        assert_eq!(resolve(Color::Named(NamedColor::Yellow), true), Some(0x949800));
        assert_ne!(resolve(Color::Named(NamedColor::Yellow), true), resolve(Color::Named(NamedColor::Yellow), false));
        assert_eq!(resolve(Color::Named(NamedColor::Foreground), false), None);
        assert_eq!(resolve(Color::Named(NamedColor::Red), false), Some(0xCD3131));
    }

    /// 実際に cmd.exe を ConPTY で起動して、出力が画面に載ることを確かめる
    #[cfg(windows)]
    #[test]
    fn runs_cmd_and_reads_screen() {
        let spec = ShellSpec { program: "cmd.exe".into(), args: vec![] };
        let t = Terminal::spawn(&spec, None, 80, 20).expect("spawn");
        std::thread::sleep(std::time::Duration::from_millis(800));
        t.write(b"echo kawaii-term-test\r");
        let mut found = false;
        for _ in 0..40 {
            std::thread::sleep(std::time::Duration::from_millis(150));
            let s = t.snapshot();
            if (0..s.rows).any(|r| s.line_text(r).contains("kawaii-term-test") && !s.line_text(r).contains("echo")) {
                found = true;
                break;
            }
        }
        assert!(found, "出力が画面に載らなかった");
        t.write(b"exit\r");
    }
}

/// 選べるシェル
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShellDef {
    pub id: &'static str,
    pub name: &'static str,
    pub spec: ShellSpec,
}

fn find_in_path(name: &str) -> Option<PathBuf> {
    let paths = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&paths) {
        let p = dir.join(name);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

fn system_root() -> PathBuf {
    std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
}

/// この PC で使えるシェルの一覧 (見つかったものだけ)。順番は、おすすめ順
pub fn detect_shells() -> Vec<ShellDef> {
    let mut v: Vec<ShellDef> = vec![];
    let mut add = |id: &'static str, name: &'static str, program: Option<PathBuf>, args: &[&str]| {
        if let Some(p) = program.filter(|p| p.is_file()) {
            v.push(ShellDef { id, name, spec: ShellSpec { program: p.to_string_lossy().to_string(), args: args.iter().map(|s| s.to_string()).collect() } });
        }
    };
    let pf = std::env::var_os("ProgramFiles").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Program Files"));
    add("pwsh", "PowerShell 7 (pwsh)", find_in_path("pwsh.exe").or_else(|| Some(pf.join(r"PowerShell\7\pwsh.exe"))), &["-NoLogo"]);
    add("powershell", "Windows PowerShell", Some(system_root().join(r"System32\WindowsPowerShell\v1.0\powershell.exe")), &["-NoLogo"]);
    add("cmd", "コマンド プロンプト (cmd)", std::env::var_os("ComSpec").map(PathBuf::from).or_else(|| Some(system_root().join(r"System32\cmd.exe"))), &[]);
    add("git-bash", "Git Bash", Some(pf.join(r"Git\bin\bash.exe")).filter(|p| p.is_file()).or_else(|| find_in_path("bash.exe").filter(|p| p.to_string_lossy().to_lowercase().contains("git"))), &["--login", "-i"]);
    add("wsl", "WSL (Linux)", Some(system_root().join(r"System32\wsl.exe")), &[]);
    add("nu", "Nushell (nu)", find_in_path("nu.exe"), &[]);
    add("fish", "fish", find_in_path("fish.exe"), &[]);
    add("zsh", "zsh", find_in_path("zsh.exe"), &[]);
    v
}

/// 設定の値 ("auto" またはシェルの id) から、起動するシェルを決める
pub fn choose_shell(pref: &str, available: &[ShellDef]) -> Option<ShellSpec> {
    if pref != "auto" {
        if let Some(s) = available.iter().find(|s| s.id == pref) {
            return Some(s.spec.clone());
        }
    }
    // 自動: PowerShell 7 → Windows PowerShell → cmd の順
    for id in ["pwsh", "powershell", "cmd"] {
        if let Some(s) = available.iter().find(|s| s.id == id) {
            return Some(s.spec.clone());
        }
    }
    available.first().map(|s| s.spec.clone())
}

#[cfg(test)]
mod shell_tests {
    use super::*;

    #[test]
    fn auto_prefers_powershell_then_cmd() {
        let mk = |id: &'static str| ShellDef { id, name: id, spec: ShellSpec { program: id.into(), args: vec![] } };
        let all = vec![mk("cmd"), mk("powershell"), mk("wsl")];
        assert_eq!(choose_shell("auto", &all).unwrap().program, "powershell");
        assert_eq!(choose_shell("wsl", &all).unwrap().program, "wsl");
        // 指定したシェルが無いときは、自動にもどる
        assert_eq!(choose_shell("pwsh", &all).unwrap().program, "powershell");
        assert!(choose_shell("auto", &[]).is_none());
    }

    #[cfg(windows)]
    #[test]
    fn detects_at_least_cmd() {
        assert!(detect_shells().iter().any(|s| s.id == "cmd"));
    }
}
