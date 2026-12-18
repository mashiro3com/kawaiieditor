//! 文字コードの判定・変換。
use encoding_rs::{Encoding, UTF_16BE, UTF_16LE, UTF_8};

/// ファイルの文字コード (BOM の有無を含む)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileEnc {
    pub encoding: &'static Encoding,
    pub bom: bool,
}

impl FileEnc {
    pub const UTF8: FileEnc = FileEnc { encoding: UTF_8, bom: false };

    /// 表示名 (例: "UTF-8", "UTF-8 (BOM)", "Shift_JIS")
    pub fn label(&self) -> String {
        let n = self.encoding.name();
        if self.bom {
            format!("{n} (BOM)")
        } else {
            n.to_string()
        }
    }
}

/// バイト列を判定して文字列にする。BOM → UTF-8 として正しいか → 推定 (Shift_JIS / EUC-JP など) の順
pub fn decode(bytes: &[u8]) -> (String, FileEnc) {
    if let Some((enc, bom_len)) = Encoding::for_bom(bytes) {
        let (s, _) = enc.decode_without_bom_handling(&bytes[bom_len..]);
        return (s.into_owned(), FileEnc { encoding: enc, bom: true });
    }
    if let Ok(s) = std::str::from_utf8(bytes) {
        return (s.to_string(), FileEnc::UTF8);
    }
    let mut det = chardetng::EncodingDetector::new();
    det.feed(&bytes[..bytes.len().min(1 << 20)], bytes.len() <= (1 << 20));
    let enc = det.guess(None, true);
    let (s, _) = enc.decode_without_bom_handling(bytes);
    (s.into_owned(), FileEnc { encoding: enc, bom: false })
}

/// 文字列を指定の文字コードのバイト列にする
pub fn encode(text: &str, fe: FileEnc) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() + 3);
    if fe.encoding == UTF_16LE || fe.encoding == UTF_16BE {
        // encoding_rs は UTF-16 へのエンコードを持たないので自前で作る
        let le = fe.encoding == UTF_16LE;
        if fe.bom {
            out.extend_from_slice(if le { &[0xFF, 0xFE] } else { &[0xFE, 0xFF] });
        }
        for u in text.encode_utf16() {
            out.extend_from_slice(&if le { u.to_le_bytes() } else { u.to_be_bytes() });
        }
        return out;
    }
    if fe.bom && fe.encoding == UTF_8 {
        out.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
    }
    let (b, _, _) = fe.encoding.encode(text);
    out.extend_from_slice(&b);
    out
}

/// 選べる文字コード (ステータスバーの切り替え用)
pub fn choices() -> Vec<FileEnc> {
    vec![
        FileEnc::UTF8,
        FileEnc { encoding: UTF_8, bom: true },
        FileEnc { encoding: encoding_rs::SHIFT_JIS, bom: false },
        FileEnc { encoding: encoding_rs::EUC_JP, bom: false },
        FileEnc { encoding: UTF_16LE, bom: true },
        FileEnc { encoding: UTF_16BE, bom: true },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf8_plain() {
        let (s, e) = decode("こんにちは".as_bytes());
        assert_eq!(s, "こんにちは");
        assert_eq!(e, FileEnc::UTF8);
    }

    #[test]
    fn utf8_bom_roundtrip() {
        let mut b = vec![0xEF, 0xBB, 0xBF];
        b.extend_from_slice("abc".as_bytes());
        let (s, e) = decode(&b);
        assert_eq!((s.as_str(), e.bom), ("abc", true));
        assert_eq!(encode(&s, e), b);
    }

    #[test]
    fn shift_jis_roundtrip() {
        let text = "日本語のテキストファイルです。Shift_JIS で保存されています。\n二行目の文章もあります。\n";
        let (bytes, _, _) = encoding_rs::SHIFT_JIS.encode(text);
        let (s, e) = decode(&bytes);
        assert_eq!(s, text);
        assert_eq!(e.encoding, encoding_rs::SHIFT_JIS);
        assert_eq!(encode(&s, e), bytes.to_vec());
    }

    #[test]
    fn utf16_roundtrip() {
        let mut b = vec![0xFF, 0xFE];
        for u in "aあ".encode_utf16() {
            b.extend_from_slice(&u.to_le_bytes());
        }
        let (s, e) = decode(&b);
        assert_eq!(s, "aあ");
        assert_eq!(e.encoding, UTF_16LE);
        assert_eq!(encode(&s, e), b);
    }
}
