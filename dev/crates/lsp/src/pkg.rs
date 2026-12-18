//! 言語パッケージ (言語サーバー) の、あとからのインストール。
//! 本体には同梱せず、利用者が選んだものだけを `%LOCALAPPDATA%\kawaiieditor\packages\<id>\` に入れる。
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub enum Asset {
    /// ファイル名が一致するもの
    Exact(&'static str),
    /// 先頭と末尾が一致するもの
    Between(&'static str, &'static str),
}

pub enum Install {
    /// GitHub の最新リリースの zip を展開して、中の実行ファイルを使う
    Github { repo: &'static str, asset: Asset },
    /// bun または npm で、フォルダー内にインストールする (どちらを使うかは設定で選べる)
    Npm { packages: &'static [&'static str] },
    /// `go install` でフォルダー内にインストールする (Go が必要)
    Go { module: &'static str },
}

pub struct PkgDef {
    pub id: &'static str,
    pub name: &'static str,
    /// このパッケージが担当する言語サーバーのキー (`default_server` のキー)
    pub server_keys: &'static [&'static str],
    /// 実行ファイル名 (拡張子なし)
    pub bin: &'static str,
    pub desc: &'static str,
    pub how: Install,
}

pub const PACKAGES: &[PkgDef] = &[
    PkgDef {
        id: "rust-analyzer",
        name: "Rust (rust-analyzer)",
        server_keys: &["Rust"],
        bin: "rust-analyzer",
        desc: "Rust の補完・診断・定義ジャンプなど。GitHub の公式リリース (約 20 MB) をダウンロードします。",
        how: Install::Github { repo: "rust-lang/rust-analyzer", asset: Asset::Exact("rust-analyzer-x86_64-pc-windows-msvc.zip") },
    },
    PkgDef {
        id: "clangd",
        name: "C / C++ (clangd)",
        server_keys: &["C++"],
        bin: "clangd",
        desc: "C / C++ の補完・診断など。GitHub の公式リリース (約 40 MB) をダウンロードします。",
        how: Install::Github { repo: "clangd/clangd", asset: Asset::Between("clangd-windows-", ".zip") },
    },
    PkgDef {
        id: "typescript-language-server",
        name: "TypeScript / JavaScript",
        server_keys: &["TypeScript"],
        bin: "typescript-language-server",
        desc: "TypeScript / JavaScript の補完・診断など。bun か Node.js (npm) が必要です。",
        how: Install::Npm { packages: &["typescript-language-server", "typescript"] },
    },
    PkgDef {
        id: "pyright",
        name: "Python (pyright)",
        server_keys: &["Python"],
        bin: "pyright-langserver",
        desc: "Python の補完・型チェックなど。bun か Node.js (npm) が必要です。",
        how: Install::Npm { packages: &["pyright"] },
    },
    PkgDef {
        id: "gopls",
        name: "Go (gopls)",
        server_keys: &["Go"],
        bin: "gopls",
        desc: "Go の補完・診断など。Go (go コマンド) が必要です。",
        how: Install::Go { module: "golang.org/x/tools/gopls" },
    },
];

pub fn by_id(id: &str) -> Option<&'static PkgDef> {
    PACKAGES.iter().find(|p| p.id == id)
}

/// 言語サーバーのキー ("Rust" など) を担当するパッケージ
pub fn for_server_key(key: &str) -> Option<&'static PkgDef> {
    PACKAGES.iter().find(|p| p.server_keys.contains(&key))
}

pub fn pkg_dir(id: &str) -> PathBuf {
    ke_core::paths::data_dir().join("packages").join(id)
}

fn exe_names(bin: &str) -> [String; 3] {
    [format!("{bin}.exe"), format!("{bin}.cmd"), bin.to_string()]
}

/// フォルダーの下から、実行ファイルを探す (深さ 5 まで)
fn find_exe(dir: &Path, bin: &str, depth: usize) -> Option<PathBuf> {
    if depth > 5 {
        return None;
    }
    let names = exe_names(bin);
    let rd = std::fs::read_dir(dir).ok()?;
    let mut subdirs = vec![];
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            // node_modules の中身は .bin だけ見る
            subdirs.push(p);
        } else if p.file_name().map(|n| names.iter().any(|x| n.to_string_lossy().eq_ignore_ascii_case(x))).unwrap_or(false) {
            return Some(p);
        }
    }
    for s in subdirs {
        let name = s.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if name == "node_modules" {
            if let Some(p) = find_exe(&s.join(".bin"), bin, depth + 1) {
                return Some(p);
            }
            continue;
        }
        if let Some(p) = find_exe(&s, bin, depth + 1) {
            return Some(p);
        }
    }
    None
}

/// インストール済みなら、実行ファイルの場所
pub fn installed_exe(id: &str) -> Option<PathBuf> {
    let p = by_id(id)?;
    let dir = pkg_dir(id);
    if !dir.exists() {
        return None;
    }
    // 壊れた実行ファイル (中身が実行形式でないもの) は、起動すると OS のエラーダイアログが出るので、入っていないものとして扱う
    find_exe(&dir, p.bin, 0).filter(|e| looks_runnable(e))
}

fn system32(exe: &str) -> PathBuf {
    std::env::var_os("SystemRoot").map(|r| PathBuf::from(r).join("System32").join(exe)).filter(|p| p.is_file()).unwrap_or_else(|| PathBuf::from(exe))
}

fn hidden(mut c: Command) -> Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c.stdin(Stdio::null());
    c
}

/// PATH から実行ファイルを探す
pub fn find_in_path(name: &str) -> Option<PathBuf> {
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

/// 外部コマンドを実行して、出力の行を進捗として流す
fn run(mut cmd: Command, progress: &mut dyn FnMut(&str)) -> Result<(), String> {
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = hidden(cmd).spawn().map_err(|e| format!("実行できません: {e}"))?;
    let stderr = child.stderr.take();
    let err_thread = std::thread::spawn(move || {
        let mut s = String::new();
        if let Some(e) = stderr {
            for l in BufReader::new(e).lines().map_while(Result::ok) {
                s.push_str(&l);
                s.push('\n');
            }
        }
        s
    });
    if let Some(out) = child.stdout.take() {
        for l in BufReader::new(out).lines().map_while(Result::ok) {
            if !l.trim().is_empty() {
                progress(l.trim());
            }
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    let err = err_thread.join().unwrap_or_default();
    if status.success() {
        Ok(())
    } else {
        Err(format!("失敗しました ({}): {}", status.code().unwrap_or(-1), err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("")))
    }
}

/// インストールする (時間がかかるので、背景のスレッドで呼ぶ)。実行ファイルの場所を返す
/// `js_pref`: JavaScript 系のパッケージを入れる道具の希望 ("auto" | "bun" | "npm")
pub fn install(id: &str, js_pref: &str, progress: &mut dyn FnMut(&str)) -> Result<PathBuf, String> {
    let p = by_id(id).ok_or("不明なパッケージです")?;
    let dir = pkg_dir(id);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let res = match &p.how {
        Install::Github { repo, asset } => install_github(repo, asset, &dir, progress),
        Install::Npm { packages } => {
            // bun と npm の両方がある人は、bun を使っているはずなので、bun を優先する
            let (has_bun, has_npm) = (find_in_path("bun").is_some(), find_in_path("npm").is_some());
            // 希望の道具が無いときは、勝手に別のものを使わず、案内を出す
            let chosen = match js_pref {
                "bun" => has_bun.then_some(JsTool::Bun),
                "npm" => has_npm.then_some(JsTool::Npm),
                _ => js_tool(has_bun, has_npm),
            };
            if chosen.is_none() && (has_bun || has_npm) {
                return Err(format!("{js_pref} が見つかりません。設定の「言語」で、使う道具を変えられます"));
            }
            match chosen {
                Some(JsTool::Bun) => {
                    progress("bun でインストール中…");
                    let mut c = Command::new(find_in_path("bun").ok_or("bun が見つかりません")?);
                    c.args(["add", "--cwd"]).arg(&dir).args(packages.iter());
                    run(c, progress)
                }
                Some(JsTool::Npm) => {
                    progress("npm でインストール中…");
                    let mut c = Command::new(find_in_path("npm").ok_or("npm が見つかりません")?);
                    c.args(["install", "--prefix"]).arg(&dir).args(["--no-fund", "--no-audit", "--loglevel=error"]).args(packages.iter());
                    run(c, progress)
                }
                None => Err("bun か Node.js (npm) が見つかりません。どちらかを先にインストールしてください".to_string()),
            }
        }
        Install::Go { module } => {
            let go = find_in_path("go").ok_or("Go (go コマンド) が見つかりません。先に Go をインストールしてください")?;
            progress("go install 中…");
            let mut c = Command::new(go);
            c.arg("install").arg(format!("{module}@latest")).env("GOBIN", &dir);
            run(c, progress)
        }
    };
    if let Err(e) = res {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(e);
    }
    match find_exe(&dir, p.bin, 0) {
        Some(exe) => Ok(exe),
        None => {
            let _ = std::fs::remove_dir_all(&dir);
            Err("インストールは終わりましたが、実行ファイルが見つかりません".into())
        }
    }
}

fn install_github(repo: &str, asset: &Asset, dir: &Path, progress: &mut dyn FnMut(&str)) -> Result<(), String> {
    let curl = system32("curl.exe");
    let tar = system32("tar.exe");
    progress("最新のバージョンを調べています…");
    // 外部へ送るのは、公開リポジトリの名前と、固定のアプリ名だけ
    let api = format!("https://api.github.com/repos/{repo}/releases/latest");
    let out = hidden(Command::new(&curl)).args(["-sSL", "--max-time", "30", "-H", "User-Agent: kawaiicodeeditor", "-H", "Accept: application/vnd.github+json", &api]).output().map_err(|e| format!("curl を実行できません: {e}"))?;
    if !out.status.success() {
        return Err("ネットワークに接続できません".into());
    }
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|_| "リリース情報を読めません (GitHub の応答が不正です)".to_string())?;
    let url = v["assets"]
        .as_array()
        .and_then(|a| {
            a.iter().find(|x| {
                let n = x["name"].as_str().unwrap_or("");
                match asset {
                    Asset::Exact(e) => n == *e,
                    Asset::Between(a, b) => n.starts_with(a) && n.ends_with(b),
                }
            })
        })
        .and_then(|x| x["browser_download_url"].as_str())
        .ok_or("対応するファイルがリリースに見つかりません")?
        .to_string();
    // ダウンロード先は、GitHub のドメインに限る
    if !url.starts_with("https://github.com/") {
        return Err("想定外のダウンロード先です".into());
    }
    let tag = v["tag_name"].as_str().unwrap_or("");
    progress(&format!("ダウンロード中… {tag}"));
    let zip = dir.join("download.zip");
    let mut c = Command::new(&curl);
    c.args(["-sSL", "--fail", "--max-time", "600", "-H", "User-Agent: kawaiicodeeditor", "-o"]).arg(&zip).arg(&url);
    run(c, progress)?;
    progress("展開中…");
    let mut c = Command::new(&tar);
    c.arg("-xf").arg(&zip).arg("-C").arg(dir);
    run(c, progress)?;
    let _ = std::fs::remove_file(&zip);
    std::fs::write(dir.join("VERSION.txt"), format!("{repo} {tag}\n{url}\n")).ok();
    Ok(())
}

pub fn uninstall(id: &str) -> Result<(), String> {
    let dir = pkg_dir(id);
    if dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_covers_default_servers() {
        for key in ["Rust", "TypeScript", "Python", "C++", "Go"] {
            assert!(for_server_key(key).is_some(), "{key} のパッケージが無い");
        }
        assert_eq!(for_server_key("Rust").unwrap().id, "rust-analyzer");
    }

    #[test]
    fn finds_exe_in_nested_dirs() {
        let d = std::env::temp_dir().join(format!("ke_pkg_find_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("clangd_18/bin")).unwrap();
        std::fs::write(d.join("clangd_18/bin/clangd.exe"), b"x").unwrap();
        std::fs::create_dir_all(d.join("node_modules/.bin")).unwrap();
        std::fs::write(d.join("node_modules/.bin/pyright-langserver.cmd"), b"x").unwrap();
        assert!(find_exe(&d, "clangd", 0).unwrap().ends_with("clangd.exe"));
        assert!(find_exe(&d, "pyright-langserver", 0).unwrap().ends_with("pyright-langserver.cmd"));
        assert!(find_exe(&d, "nothing", 0).is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// ネットワークを使う実機テスト: `cargo test -p ke-lsp -- --ignored install_rust_analyzer`
    #[test]
    #[ignore]
    fn install_rust_analyzer() {
        std::env::set_var("KE_DATA_DIR", std::env::temp_dir().join(format!("ke_pkg_net_{}", std::process::id())));
        assert!(installed_exe("rust-analyzer").is_none());
        let mut log = vec![];
        let exe = install("rust-analyzer", "auto", &mut |s| log.push(s.to_string())).expect("install");
        println!("{exe:?} {log:?}");
        assert!(exe.is_file());
        let out = Command::new(&exe).arg("--version").output().unwrap();
        assert!(String::from_utf8_lossy(&out.stdout).contains("rust-analyzer"));
        assert!(installed_exe("rust-analyzer").is_some());
        uninstall("rust-analyzer").unwrap();
        assert!(installed_exe("rust-analyzer").is_none());
    }
}

#[cfg(test)]
mod npm_tests {
    use super::*;

    /// ネットワークと Node.js が必要な実機テスト: `cargo test -p ke-lsp -- --ignored install_typescript`
    #[test]
    #[ignore]
    fn install_typescript() {
        std::env::set_var("KE_DATA_DIR", std::env::temp_dir().join(format!("ke_pkg_npm_{}", std::process::id())));
        let mut log = vec![];
        let exe = install("typescript-language-server", "auto", &mut |s| log.push(s.to_string())).expect("install");
        println!("{exe:?} {log:?}");
        assert!(exe.is_file());
        assert!(installed_exe("typescript-language-server").is_some());
        uninstall("typescript-language-server").unwrap();
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum JsTool {
    Bun,
    Npm,
}

/// JavaScript のパッケージを入れる道具の選び方: bun があれば bun、なければ npm
pub fn js_tool(has_bun: bool, has_npm: bool) -> Option<JsTool> {
    if has_bun {
        Some(JsTool::Bun)
    } else if has_npm {
        Some(JsTool::Npm)
    } else {
        None
    }
}

#[cfg(test)]
mod js_tool_tests {
    use super::*;

    #[test]
    fn bun_is_preferred_when_both_exist() {
        assert_eq!(js_tool(true, true), Some(JsTool::Bun));
        assert_eq!(js_tool(false, true), Some(JsTool::Npm));
        assert_eq!(js_tool(true, false), Some(JsTool::Bun));
        assert_eq!(js_tool(false, false), None);
    }
}

/// `.exe` なら、先頭が "MZ" (Windows の実行形式) であること。それ以外 (.cmd など) はそのまま通す
fn looks_runnable(p: &Path) -> bool {
    if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) {
        let mut buf = [0u8; 2];
        return std::fs::File::open(p).and_then(|mut f| std::io::Read::read_exact(&mut f, &mut buf)).is_ok() && &buf == b"MZ";
    }
    true
}

#[cfg(test)]
mod runnable_tests {
    use super::*;

    #[test]
    fn text_file_named_exe_is_not_runnable() {
        let d = std::env::temp_dir().join(format!("ke_pkg_run_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        std::fs::write(d.join("fake.exe"), "dummy").unwrap();
        std::fs::write(d.join("real.exe"), b"MZ\x90\x00").unwrap();
        std::fs::write(d.join("x.cmd"), "echo").unwrap();
        assert!(!looks_runnable(&d.join("fake.exe")));
        assert!(looks_runnable(&d.join("real.exe")));
        assert!(looks_runnable(&d.join("x.cmd")));
        let _ = std::fs::remove_dir_all(&d);
    }
}
