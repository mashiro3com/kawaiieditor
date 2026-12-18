//! フォルダー全体の検索 (背景スレッドで実行する)。
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub struct Hit {
    /// 0 始まりの行
    pub line: usize,
    /// 行内の列 (文字)
    pub col: usize,
    /// 一致の長さ (文字)
    pub len: usize,
    /// 表示用に切り詰めた行
    pub text: String,
    /// `text` の中での一致の開始位置 (文字)
    pub text_col: usize,
}

pub struct FileHits {
    pub path: PathBuf,
    pub rel: String,
    pub hits: Vec<Hit>,
}

pub const MAX_HITS: usize = 5000;
const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;

/// 検索する。`gen` が `latest` と違ったら (新しい検索が始まったら) 途中でやめる
pub fn search(root: &Path, query: &str, case: bool, regex: bool, latest: &AtomicU64, gen: u64) -> Result<(Vec<FileHits>, bool), String> {
    if query.is_empty() {
        return Ok((vec![], false));
    }
    let pat = if regex { query.to_string() } else { regex::escape(query) };
    let re = regex::RegexBuilder::new(&pat).case_insensitive(!case).build().map_err(|e| e.to_string())?;
    let mut out: Vec<FileHits> = vec![];
    let mut total = 0usize;
    let mut truncated = false;
    'files: for e in ignore::WalkBuilder::new(root).hidden(false).require_git(false).filter_entry(|e| e.file_name() != ".git" && e.file_name() != "target" && e.file_name() != "node_modules").build().flatten() {
        if latest.load(Ordering::Relaxed) != gen {
            return Ok((out, false));
        }
        if !e.file_type().map(|t| t.is_file()).unwrap_or(false) {
            continue;
        }
        let Ok(meta) = e.metadata() else { continue };
        if meta.len() > MAX_FILE_BYTES {
            continue;
        }
        let Ok(bytes) = std::fs::read(e.path()) else { continue };
        // バイナリは飛ばす (先頭に NUL があれば)
        if bytes.iter().take(8192).any(|b| *b == 0) && !(bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF])) {
            continue;
        }
        let (text, _) = ke_text::decode_bytes(&bytes);
        let mut hits = vec![];
        for (ln, line) in text.lines().enumerate() {
            for m in re.find_iter(line) {
                if m.start() == m.end() {
                    continue;
                }
                let col = line[..m.start()].chars().count();
                let len = line[m.start()..m.end()].chars().count();
                // 長い行は、一致の周りだけを見せる
                let start = col.saturating_sub(30);
                let shown: String = line.chars().skip(start).take(200).collect();
                hits.push(Hit { line: ln, col, len, text: shown, text_col: col - start });
                total += 1;
                if total >= MAX_HITS {
                    truncated = true;
                    break;
                }
            }
            if truncated {
                break;
            }
        }
        if !hits.is_empty() {
            let rel = e.path().strip_prefix(root).unwrap_or(e.path()).to_string_lossy().replace(std::path::MAIN_SEPARATOR, "/");
            out.push(FileHits { path: e.path().to_path_buf(), rel, hits });
        }
        if truncated {
            break 'files;
        }
    }
    Ok((out, truncated))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_in_files() {
        let dir = std::env::temp_dir().join(format!("ke_search_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("a.txt"), "hello world\nあいう hello\n").unwrap();
        std::fs::write(dir.join("sub/b.txt"), "nothing\nHELLO again\n").unwrap();
        std::fs::write(dir.join("bin.dat"), [0u8, 1, 2, 104, 101, 108, 108, 111]).unwrap();
        let latest = AtomicU64::new(1);
        let (r, trunc) = search(&dir, "hello", false, false, &latest, 1).unwrap();
        assert!(!trunc);
        let total: usize = r.iter().map(|f| f.hits.len()).sum();
        assert_eq!(total, 3);
        assert!(r.iter().any(|f| f.rel == "sub/b.txt" && f.hits[0].line == 1));
        let a = r.iter().find(|f| f.rel == "a.txt").unwrap();
        assert_eq!((a.hits[1].line, a.hits[1].col, a.hits[1].len), (1, 4, 5));
        let (r2, _) = search(&dir, "hello", true, false, &latest, 1).unwrap();
        assert_eq!(r2.iter().map(|f| f.hits.len()).sum::<usize>(), 2);
        assert!(search(&dir, "(", false, true, &latest, 1).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// 文章全体で置換する。(置換後の文章, 置換した数)
pub fn replace_in_text(text: &str, query: &str, repl: &str, case: bool, regex: bool) -> Result<(String, usize), String> {
    if query.is_empty() {
        return Ok((text.to_string(), 0));
    }
    let pat = if regex { query.to_string() } else { regex::escape(query) };
    let re = regex::RegexBuilder::new(&pat).case_insensitive(!case).build().map_err(|e| e.to_string())?;
    let n = re.find_iter(text).filter(|m| m.start() != m.end()).count();
    let out = if regex { re.replace_all(text, repl).into_owned() } else { re.replace_all(text, regex::NoExpand(repl)).into_owned() };
    Ok((out, n))
}

/// ディスク上のファイルを置換して保存する (文字コードはそのまま)。置換した数を返す
pub fn replace_in_file(path: &Path, query: &str, repl: &str, case: bool, regex: bool) -> Result<usize, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let buf = ke_text::Buffer::from_bytes(&bytes);
    let (new, n) = replace_in_text(&buf.text(), query, repl, case, regex)?;
    if n == 0 {
        return Ok(0);
    }
    let out = ke_text::encode_text(&new, buf.enc);
    let tmp = path.with_extension("ke-tmp");
    std::fs::write(&tmp, out).and_then(|_| std::fs::rename(&tmp, path)).map_err(|e| e.to_string())?;
    Ok(n)
}

#[cfg(test)]
mod replace_tests {
    use super::*;

    #[test]
    fn replaces_text() {
        assert_eq!(replace_in_text("a.b a.b", "a.b", "X", false, false).unwrap(), ("X X".to_string(), 2));
        assert_eq!(replace_in_text("Foo foo", "foo", "$0!", false, false).unwrap().0, "$0! $0!");
        assert_eq!(replace_in_text("a1 b22", r"(\w)(\d+)", "$2$1", false, true).unwrap().0, "1a 22b");
        assert!(replace_in_text("x", "(", "y", false, true).is_err());
    }

    #[test]
    fn replaces_file_keeping_encoding() {
        let p = std::env::temp_dir().join(format!("ke_repl_{}.txt", std::process::id()));
        let (sj, _, _) = encoding_rs::SHIFT_JIS.encode("日本語のテキストです。猫と猫と犬。\n二行目の文章です。\n");
        std::fs::write(&p, &sj).unwrap();
        assert_eq!(replace_in_file(&p, "猫", "ねこ", false, false).unwrap(), 2);
        let raw = std::fs::read(&p).unwrap();
        let (back, _, _) = encoding_rs::SHIFT_JIS.decode(&raw);
        assert!(back.contains("ねことねこと犬"));
        let _ = std::fs::remove_file(&p);
    }
}
