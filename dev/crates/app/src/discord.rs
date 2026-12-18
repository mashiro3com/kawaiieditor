//! Discord のアクティビティ (Rich Presence)。Discord アプリの IPC (名前付きパイプ) へ、今開いているファイルを知らせる。
//! 外部のサービスへは何も送らない (パイプの先は、この PC の Discord アプリだけ)。
use std::io::{Read, Write};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

/// 組み込みのアプリケーション ID (Discord Developer Portal で作ったもの)。空なら、設定で指定する
pub const DEFAULT_CLIENT_ID: &str = "1579009625603317920";

#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    /// 表示する内容 (details: 1 行目, state: 2 行目)
    Show { client_id: String, details: String, state: String },
    /// 表示をやめる (パイプも閉じる)
    Hide,
}

pub struct Presence {
    tx: Sender<Cmd>,
    last: Option<Cmd>,
}

impl Presence {
    pub fn new() -> Presence {
        let (tx, rx) = channel();
        std::thread::spawn(move || worker(rx));
        Presence { tx, last: None }
    }

    /// 同じ内容なら、何もしない
    pub fn send(&mut self, cmd: Cmd) {
        if self.last.as_ref() != Some(&cmd) {
            self.last = Some(cmd.clone());
            let _ = self.tx.send(cmd);
        }
    }
}

fn frame(op: u32, json: &str) -> Vec<u8> {
    let mut v = Vec::with_capacity(8 + json.len());
    v.extend_from_slice(&op.to_le_bytes());
    v.extend_from_slice(&(json.len() as u32).to_le_bytes());
    v.extend_from_slice(json.as_bytes());
    v
}

fn read_frame(f: &mut std::fs::File) -> std::io::Result<(u32, String)> {
    let mut h = [0u8; 8];
    f.read_exact(&mut h)?;
    let op = u32::from_le_bytes([h[0], h[1], h[2], h[3]]);
    let len = u32::from_le_bytes([h[4], h[5], h[6], h[7]]) as usize;
    if len > 1 << 20 {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "too large"));
    }
    let mut b = vec![0u8; len];
    f.read_exact(&mut b)?;
    Ok((op, String::from_utf8_lossy(&b).to_string()))
}

fn json_str(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn connect(client_id: &str) -> Option<std::fs::File> {
    for n in 0..10 {
        let path = format!(r"\\.\pipe\discord-ipc-{n}");
        let Ok(mut f) = std::fs::OpenOptions::new().read(true).write(true).open(&path) else { continue };
        let hello = format!("{{\"v\":1,\"client_id\":{}}}", json_str(client_id));
        if f.write_all(&frame(0, &hello)).is_err() {
            continue;
        }
        // READY を待つ (Discord が応答しないときは、ここで止まるので、別スレッドの中でだけ行う)
        match read_frame(&mut f) {
            Ok((1, _)) => return Some(f),
            _ => continue,
        }
    }
    None
}

fn activity_json(details: &str, state: &str, start: u64) -> String {
    let nonce = format!("{start}-{}", details.len());
    format!(
        "{{\"cmd\":\"SET_ACTIVITY\",\"args\":{{\"pid\":{},\"activity\":{{\"details\":{},\"state\":{},\"timestamps\":{{\"start\":{start}}}}}}},\"nonce\":{}}}",
        std::process::id(),
        json_str(details),
        json_str(state),
        json_str(&nonce)
    )
}

fn worker(rx: Receiver<Cmd>) {
    let mut conn: Option<(String, std::fs::File)> = None;
    let mut next_try = Instant::now();
    let started = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let mut want: Option<Cmd> = None;
    loop {
        match rx.recv_timeout(Duration::from_secs(5)) {
            Ok(c) => want = Some(c),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => return,
        }
        match &want {
            Some(Cmd::Hide) | None => {
                conn = None; // 閉じると、Discord 側の表示も消える
            }
            Some(Cmd::Show { client_id, details, state }) => {
                if client_id.is_empty() {
                    continue;
                }
                if conn.as_ref().map(|(id, _)| id != client_id).unwrap_or(false) {
                    conn = None;
                }
                if conn.is_none() && Instant::now() >= next_try {
                    conn = connect(client_id).map(|f| (client_id.clone(), f));
                    if conn.is_none() {
                        next_try = Instant::now() + Duration::from_secs(15); // Discord が起動していない
                    }
                }
                if let Some((_, f)) = &mut conn {
                    let ok = f.write_all(&frame(1, &activity_json(details, state, started))).is_ok() && read_frame(f).is_ok();
                    if !ok {
                        conn = None;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_layout() {
        let f = frame(1, "{}");
        assert_eq!(&f[..8], &[1, 0, 0, 0, 2, 0, 0, 0]);
        assert_eq!(&f[8..], b"{}");
    }

    #[test]
    fn json_escapes() {
        assert_eq!(json_str("a\"b\\c\nd"), "\"a\\\"b\\\\c\\nd\"");
    }

    #[test]
    fn activity_has_fields() {
        let j = activity_json("編集中: a.rs", "kawaiicodeeditor", 5);
        assert!(j.contains("\"details\":\"編集中: a.rs\"") && j.contains("SET_ACTIVITY") && j.contains("\"start\":5"));
    }
}

#[cfg(test)]
mod live {
    use super::*;

    /// 実際の Discord アプリが起動しているときだけ通る (cargo test -- --ignored)
    #[test]
    #[ignore]
    fn connects_to_running_discord() {
        let mut f = connect(DEFAULT_CLIENT_ID).expect("Discord に接続できません (起動していないか、ID が違う)");
        f.write_all(&frame(1, &activity_json("編集中: test.rs", "kawaiicodeeditor", 1))).unwrap();
        let (op, body) = read_frame(&mut f).unwrap();
        assert_eq!(op, 1, "{body}");
        assert!(body.contains("SET_ACTIVITY") && !body.contains("\"evt\":\"ERROR\""), "{body}");
    }
}
