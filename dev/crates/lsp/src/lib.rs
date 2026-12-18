//! LSP クライアント (stdio の JSON-RPC)。UI 非依存で、スレッドとチャンネルだけで動く。
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read as _, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Windows: 子プロセスのコンソール窓を出さない (リリース版は、コンソールを持たないため)
fn no_window(mut c: Command) -> Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c
}

pub mod pkg;
pub use lsp_types;

/// サーバーから届く通知
pub enum Event {
    Diagnostics { path: PathBuf, version: Option<i32>, diags: Vec<lsp_types::Diagnostic> },
    /// サーバーが終了した
    Exited,
}

type Pending = Arc<Mutex<HashMap<i64, Sender<Result<Value, String>>>>>;

pub struct Client {
    stdin: Arc<Mutex<ChildStdin>>,
    next_id: AtomicI64,
    pending: Pending,
    pub events: Receiver<Event>,
    child: Child,
    /// サーバーが返した capabilities
    pub capabilities: Value,
}

pub fn path_to_uri(p: &Path) -> String {
    url::Url::from_file_path(p).map(|u| u.to_string()).unwrap_or_default()
}

pub fn uri_to_path(uri: &str) -> Option<PathBuf> {
    url::Url::parse(uri).ok()?.to_file_path().ok()
}

/// 言語ごとの既定のサーバー (コマンド, 引数)
pub fn default_server(lang: &str) -> Option<(&'static str, &'static [&'static str])> {
    Some(match lang {
        "Rust" => ("rust-analyzer", &[]),
        "TypeScript" | "TypeScript React" | "JavaScript" => ("typescript-language-server", &["--stdio"]),
        "Python" => ("pyright-langserver", &["--stdio"]),
        "C" | "C++" => ("clangd", &[]),
        "Go" => ("gopls", &[]),
        _ => return None,
    })
}

fn write_msg(stdin: &Mutex<ChildStdin>, v: &Value) -> std::io::Result<()> {
    let body = v.to_string();
    let mut s = stdin.lock().unwrap();
    write!(s, "Content-Length: {}\r\n\r\n{}", body.len(), body)?;
    s.flush()
}

fn read_msg(r: &mut impl BufRead) -> Option<Value> {
    let mut len = None;
    loop {
        let mut line = String::new();
        if r.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some(v) = line.strip_prefix("Content-Length:") {
            len = v.trim().parse::<usize>().ok();
        }
    }
    let mut buf = vec![0u8; len?];
    r.read_exact(&mut buf).ok()?;
    serde_json::from_slice(&buf).ok()
}

impl Client {
    /// サーバーを起動して initialize まで済ませる (時間がかかるので背景スレッドで呼ぶ)
    pub fn start(cmd: &str, args: &[&str], root: &Path) -> Result<Client, String> {
        let exe = resolve_server(cmd, root)?;
        let mut child = no_window(Command::new(exe)).args(args).current_dir(root).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e| format!("{cmd} を起動できません: {e}"))?;
        let stdin = Arc::new(Mutex::new(child.stdin.take().ok_or("stdin")?));
        let stdout = child.stdout.take().ok_or("stdout")?;
        let pending: Pending = Arc::new(Mutex::new(HashMap::new()));
        let (tx, rx) = channel();
        {
            let (pending, stdin) = (pending.clone(), stdin.clone());
            std::thread::spawn(move || {
                let mut r = BufReader::new(stdout);
                while let Some(msg) = read_msg(&mut r) {
                    let method = msg.get("method").and_then(|m| m.as_str()).map(|s| s.to_string());
                    let id = msg.get("id").cloned();
                    match (method, id) {
                        // 応答
                        (None, Some(id)) => {
                            if let Some(i) = id.as_i64() {
                                if let Some(s) = pending.lock().unwrap().remove(&i) {
                                    let _ = s.send(match msg.get("error") {
                                        Some(e) => Err(e.get("message").and_then(|m| m.as_str()).unwrap_or("error").to_string()),
                                        None => Ok(msg.get("result").cloned().unwrap_or(Value::Null)),
                                    });
                                }
                            }
                        }
                        // サーバーからの要求: 設定の問い合わせには空で、それ以外は null で答える
                        (Some(m), Some(id)) => {
                            let result = if m == "workspace/configuration" {
                                let n = msg["params"]["items"].as_array().map(|a| a.len()).unwrap_or(0);
                                Value::Array(vec![Value::Null; n])
                            } else {
                                Value::Null
                            };
                            let _ = write_msg(&stdin, &json!({"jsonrpc": "2.0", "id": id, "result": result}));
                        }
                        // 通知
                        (Some(m), None) => {
                            if m == "textDocument/publishDiagnostics" {
                                if let Ok(p) = serde_json::from_value::<lsp_types::PublishDiagnosticsParams>(msg["params"].clone()) {
                                    if let Some(path) = uri_to_path(p.uri.as_str()) {
                                        let _ = tx.send(Event::Diagnostics { path, version: p.version, diags: p.diagnostics });
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                }
                let _ = tx.send(Event::Exited);
            });
        }
        let mut c = Client { stdin, next_id: AtomicI64::new(1), pending, events: rx, child, capabilities: Value::Null };
        let root_uri = path_to_uri(root);
        let name = root.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let rx = c.request(
            "initialize",
            json!({
                "processId": std::process::id(),
                "rootUri": root_uri,
                "workspaceFolders": [{"uri": root_uri, "name": name}],
                "clientInfo": {"name": "kawaiicodeeditor"},
                "capabilities": {
                    "general": {"positionEncodings": ["utf-16"]},
                    "workspace": {"configuration": true, "workspaceFolders": true},
                    "window": {"workDoneProgress": true},
                    "textDocument": {
                        "synchronization": {"didSave": true},
                        "publishDiagnostics": {"relatedInformation": false},
                        "completion": {"completionItem": {"snippetSupport": false, "documentationFormat": ["plaintext"]}},
                        "hover": {"contentFormat": ["plaintext", "markdown"]},
                        "definition": {},
                        "references": {},
                        "rename": {"prepareSupport": false},
                        "formatting": {},
                        "signatureHelp": {"signatureInformation": {"documentationFormat": ["plaintext"]}},
                        "documentSymbol": {"hierarchicalDocumentSymbolSupport": true}
                    }
                }
            }),
        );
        let res = rx.recv_timeout(Duration::from_secs(60)).map_err(|_| "initialize がタイムアウトしました".to_string())??;
        c.capabilities = res.get("capabilities").cloned().unwrap_or(Value::Null);
        c.notify("initialized", json!({}));
        Ok(c)
    }

    pub fn notify(&self, method: &str, params: Value) {
        let _ = write_msg(&self.stdin, &json!({"jsonrpc": "2.0", "method": method, "params": params}));
    }

    /// 要求を送り、応答を受け取るチャンネルを返す
    pub fn request(&self, method: &str, params: Value) -> Receiver<Result<Value, String>> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = channel();
        self.pending.lock().unwrap().insert(id, tx);
        if write_msg(&self.stdin, &json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})).is_err() {
            if let Some(s) = self.pending.lock().unwrap().remove(&id) {
                let _ = s.send(Err("サーバーに送れません".into()));
            }
        }
        rx
    }

    // ---- 文書の同期 ----
    pub fn did_open(&self, path: &Path, language_id: &str, version: i32, text: &str) {
        self.notify("textDocument/didOpen", json!({"textDocument": {"uri": path_to_uri(path), "languageId": language_id, "version": version, "text": text}}));
    }

    /// 全文で同期する (範囲なしの変更は仕様上どのサーバーでも受け付けられる)
    pub fn did_change_full(&self, path: &Path, version: i32, text: &str) {
        self.notify("textDocument/didChange", json!({"textDocument": {"uri": path_to_uri(path), "version": version}, "contentChanges": [{"text": text}]}));
    }

    pub fn did_save(&self, path: &Path) {
        self.notify("textDocument/didSave", json!({"textDocument": {"uri": path_to_uri(path)}}));
    }

    pub fn did_close(&self, path: &Path) {
        self.notify("textDocument/didClose", json!({"textDocument": {"uri": path_to_uri(path)}}));
    }

    /// 終了する
    pub fn shutdown(mut self) {
        let rx = self.request("shutdown", Value::Null);
        let _ = rx.recv_timeout(Duration::from_secs(2));
        self.notify("exit", Value::Null);
        std::thread::sleep(Duration::from_millis(100));
        let _ = self.child.kill();
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uri_roundtrip() {
        let p = if cfg!(windows) { PathBuf::from(r"C:\Users\x y\日本語\a.rs") } else { PathBuf::from("/tmp/x y/日本語/a.rs") };
        let u = path_to_uri(&p);
        assert!(u.starts_with("file:///"));
        assert_eq!(uri_to_path(&u).unwrap(), p);
    }

    /// 本物の rust-analyzer で、型エラーの診断が返ってくる (rust-analyzer が無ければ飛ばす)
    #[test]
    fn rust_analyzer_reports_error() {
        if no_window(Command::new("rust-analyzer")).arg("--version").output().map(|o| o.status.success()).unwrap_or(false) == false {
            eprintln!("rust-analyzer が無いので飛ばします");
            return;
        }
        let dir = std::env::temp_dir().join(format!("ke_lsp_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"t\"\nversion = \"0.1.0\"\nedition = \"2021\"\n").unwrap();
        let src = "fn main() {\n    let x: i32 = \"hello\";\n}\n";
        std::fs::write(dir.join("src/main.rs"), src).unwrap();
        let c = Client::start("rust-analyzer", &[], &dir).expect("起動");
        let file = dir.join("src/main.rs");
        c.did_open(&file, "rust", 1, src);
        let mut found = None;
        let start = std::time::Instant::now();
        while start.elapsed() < Duration::from_secs(90) {
            if let Ok(Event::Diagnostics { path, diags, .. }) = c.events.recv_timeout(Duration::from_secs(1)) {
                if path == file && diags.iter().any(|d| d.severity == Some(lsp_types::DiagnosticSeverity::ERROR)) {
                    found = Some(diags);
                    break;
                }
            }
        }
        c.shutdown();
        let _ = std::fs::remove_dir_all(&dir);
        let d = found.expect("エラーの診断が届かなかった");
        assert_eq!(d[0].range.start.line, 1);
    }
}

/// PATH から実行ファイルを探す (Windows では .exe / .cmd / .bat も試す)
fn find_in_path(name: &str) -> Option<PathBuf> {
    let paths = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&paths) {
        for ext in ["", ".exe", ".cmd", ".bat"] {
            let p = dir.join(format!("{name}{ext}"));
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

/// サーバーの実体を探す。見つからなければ、起動を試みずにエラーにする
/// (rustup のランチャーは、コンポーネントが無いと待ち続けることがあるため)
pub fn resolve_server(cmd: &str, root: &Path) -> Result<PathBuf, String> {
    // 設定の「言語」からインストールしたものを、最優先で使う
    if let Some(p) = pkg::PACKAGES.iter().find(|p| p.bin == cmd) {
        if let Some(exe) = pkg::installed_exe(p.id) {
            return Ok(exe);
        }
    }
    if cmd == "rust-analyzer" {
        // プロジェクトの toolchain (rust-toolchain.toml / 既定) の rust-analyzer
        if let Ok(o) = no_window(Command::new("rustup")).args(["which", "rust-analyzer"]).current_dir(root).stdin(Stdio::null()).stderr(Stdio::null()).output() {
            if o.status.success() {
                let p = PathBuf::from(String::from_utf8_lossy(&o.stdout).trim());
                if p.is_file() {
                    return Ok(p);
                }
            }
        }
        // どれかの toolchain に入っていればそれを使う
        let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from);
        if let Some(home) = home {
            if let Ok(rd) = std::fs::read_dir(home.join(".rustup").join("toolchains")) {
                for e in rd.flatten() {
                    for n in ["rust-analyzer.exe", "rust-analyzer"] {
                        let p = e.path().join("bin").join(n);
                        if p.is_file() {
                            return Ok(p);
                        }
                    }
                }
            }
        }
        return Err("rust-analyzer が見つかりません (設定の「言語」からインストールできます)".into());
    }
    find_in_path(cmd).ok_or_else(|| format!("{cmd} が見つかりません (設定の「言語」からインストールできます)"))
}
