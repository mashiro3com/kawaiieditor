//! 単一インスタンス。2 つ目の起動は、開くファイルを 1 つ目のウィンドウへ渡して終了する。
//! 自分の PC 内 (127.0.0.1) だけの TCP で、合言葉を確かめてからやり取りする。
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

const MAGIC: &str = "KAWAIIEDITOR1";

pub enum Msg {
    /// 前面に出す。開くものがあれば、パスも
    Open(Vec<PathBuf>),
}

/// 設定フォルダーごとに別のポートを使う (開発・テスト用の隔離のため)
fn port() -> u16 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in ke_core::paths::data_dir().to_string_lossy().to_lowercase().bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    47000 + (h % 1000) as u16
}

/// すでに起動しているなら、そちらへ渡して true を返す
pub fn forward(paths: &[PathBuf]) -> bool {
    let Ok(mut s) = TcpStream::connect_timeout(&([127, 0, 0, 1], port()).into(), Duration::from_millis(300)) else { return false };
    let _ = s.set_read_timeout(Some(Duration::from_millis(1500)));
    let _ = s.set_write_timeout(Some(Duration::from_millis(1500)));
    let mut msg = format!("{MAGIC}\n");
    for p in paths {
        msg.push_str(&p.to_string_lossy());
        msg.push('\n');
    }
    msg.push_str("END\n");
    if s.write_all(msg.as_bytes()).is_err() {
        return false;
    }
    let mut reply = String::new();
    BufReader::new(s).read_line(&mut reply).is_ok() && reply.trim() == "OK"
}

/// 受け付けを始める。ポートが使えなければ None (単一インスタンスにはしない)
pub fn serve() -> Option<Receiver<Msg>> {
    let l = TcpListener::bind(("127.0.0.1", port())).ok()?;
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        for conn in l.incoming().flatten() {
            let _ = conn.set_read_timeout(Some(Duration::from_millis(1500)));
            let mut r = BufReader::new(&conn);
            let mut first = String::new();
            if r.read_line(&mut first).is_err() || first.trim() != MAGIC {
                continue;
            }
            let mut paths = vec![];
            loop {
                let mut line = String::new();
                match r.read_line(&mut line) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {}
                }
                let l = line.trim_end_matches(['\r', '\n']);
                if l == "END" {
                    break;
                }
                if !l.is_empty() && paths.len() < 64 {
                    paths.push(PathBuf::from(l));
                }
            }
            let _ = (&conn).write_all(b"OK\n");
            let _ = tx.send(Msg::Open(paths));
        }
    });
    Some(rx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn second_instance_forwards() {
        std::env::set_var("KE_DATA_DIR", std::env::temp_dir().join(format!("ke_ipc_test_{}", std::process::id())));
        assert!(!forward(&[]), "まだ誰も待っていない");
        let rx = serve().expect("bind");
        assert!(forward(&[PathBuf::from("C:/a/b.txt"), PathBuf::from("C:/c d/e.rs")]));
        match rx.recv_timeout(Duration::from_secs(2)).unwrap() {
            Msg::Open(p) => assert_eq!(p, vec![PathBuf::from("C:/a/b.txt"), PathBuf::from("C:/c d/e.rs")]),
        }
    }
}
