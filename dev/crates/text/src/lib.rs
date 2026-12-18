//! テキストバッファ (ropey)。UI 非依存。位置はすべて「文字 (char) の番号」。
mod encoding;
pub use encoding::{choices as encoding_choices, decode as decode_bytes, encode as encode_text, FileEnc};
use ropey::Rope;
use std::ops::Range;
use unicode_width::UnicodeWidthChar;

/// 1 回の編集 (undo/redo の単位)。`start` から `removed` を消して `inserted` を入れた。
#[derive(Clone, Debug)]
struct Edit {
    start: usize,
    removed: String,
    inserted: String,
    /// この編集の前後のカーソル (anchor, head)
    before: (usize, usize),
    after: (usize, usize),
    /// 同じ番号の編集は、まとめて undo / redo する
    group: u64,
}

pub struct Buffer {
    version: u64,
    saved_version: u64,
    next_group: u64,
    open_group: Option<u64>,
    rope: Rope,
    pub enc: FileEnc,
    undo: Vec<Edit>,
    redo: Vec<Edit>,
}

impl Buffer {
    pub fn from_str(s: &str) -> Self {
        Buffer { version: 0, saved_version: 0, next_group: 1, open_group: None, rope: Rope::from_str(s), enc: FileEnc::UTF8, undo: vec![], redo: vec![] }
    }

    /// ファイルを開く。文字コードは自動判定する
    pub fn open(path: &std::path::Path) -> std::io::Result<Self> {
        let bytes = std::fs::read(path)?;
        Ok(Buffer::from_bytes(&bytes))
    }

    pub fn from_bytes(bytes: &[u8]) -> Self {
        let (text, enc) = decode_bytes(bytes);
        let mut b = Buffer::from_str(&text);
        b.enc = enc;
        b
    }

    /// 保存用のバイト列 (文字コードに合わせて変換)
    pub fn to_bytes(&self) -> Vec<u8> {
        encode_text(&self.rope.to_string(), self.enc)
    }

    /// ディスクの内容で置き換える (undo の履歴は消える)
    pub fn reload(&mut self, bytes: &[u8]) {
        let (text, enc) = decode_bytes(bytes);
        self.rope = Rope::from_str(&text);
        self.enc = enc;
        self.undo.clear();
        self.redo.clear();
        self.version += 1;
        self.saved_version = self.version;
    }

    /// 保存時の文字コードを変える (本文はそのまま)
    pub fn set_encoding(&mut self, enc: FileEnc) {
        self.enc = enc;
        self.version += 1;
    }

    #[allow(dead_code)]
    fn open_stream(path: &std::path::Path) -> std::io::Result<Self> {
        let f = std::fs::File::open(path)?;
        Ok(Buffer { version: 0, saved_version: 0, next_group: 1, open_group: None, rope: Rope::from_reader(std::io::BufReader::new(f))?, enc: FileEnc::UTF8, undo: vec![], redo: vec![] })
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    /// 検索。一致の範囲 (文字番号) を昇順で返す。空の一致は除く
    pub fn find_all(&self, query: &str, case_sensitive: bool, regex: bool) -> Result<Vec<Range<usize>>, String> {
        if query.is_empty() {
            return Ok(vec![]);
        }
        let pat = if regex { query.to_string() } else { regex::escape(query) };
        let re = regex::RegexBuilder::new(&pat).case_insensitive(!case_sensitive).multi_line(true).build().map_err(|e| e.to_string())?;
        let text = self.rope.to_string();
        Ok(re.find_iter(&text).filter(|m| m.start() != m.end()).map(|m| self.rope.byte_to_char(m.start())..self.rope.byte_to_char(m.end())).collect())
    }

    pub fn is_dirty(&self) -> bool {
        self.version != self.saved_version
    }

    pub fn mark_saved(&mut self) {
        self.saved_version = self.version;
    }

    /// 最初の改行が CRLF なら true
    pub fn is_crlf(&self) -> bool {
        self.rope.len_chars() > 1 && self.rope.lines().next().map(|l| l.to_string().ends_with("
")).unwrap_or(false)
    }

    pub fn char_to_byte(&self, c: usize) -> usize {
        self.rope.char_to_byte(c.min(self.rope.len_chars()))
    }

    pub fn len_chars(&self) -> usize {
        self.rope.len_chars()
    }

    /// 行数 (末尾の改行の後の空行も 1 行と数える)
    pub fn line_count(&self) -> usize {
        self.rope.len_lines()
    }

    /// 改行を除いた行の文字列
    pub fn line(&self, i: usize) -> String {
        let mut t = self.rope.line(i).to_string();
        while t.ends_with('\n') || t.ends_with('\r') {
            t.pop();
        }
        t
    }

    /// 改行を除いた行の長さ (文字数)
    pub fn line_len(&self, i: usize) -> usize {
        self.line(i).chars().count()
    }

    pub fn line_start(&self, i: usize) -> usize {
        self.rope.line_to_char(i)
    }

    pub fn char_to_line(&self, c: usize) -> usize {
        self.rope.char_to_line(c.min(self.len_chars()))
    }

    /// (行, 列) → 文字番号。列は行末に丸める
    pub fn pos(&self, line: usize, col: usize) -> usize {
        let line = line.min(self.line_count() - 1);
        self.line_start(line) + col.min(self.line_len(line))
    }

    /// 文字番号 → (行, 列)
    pub fn line_col(&self, c: usize) -> (usize, usize) {
        let c = c.min(self.len_chars());
        let l = self.rope.char_to_line(c);
        (l, c - self.line_start(l))
    }

    pub fn slice(&self, r: Range<usize>) -> String {
        self.rope.slice(r).to_string()
    }

    pub fn text(&self) -> String {
        self.rope.to_string()
    }

    // --- UTF-16 (IME / LSP との変換) ---
    pub fn char_to_utf16(&self, c: usize) -> usize {
        self.rope.char_to_utf16_cu(c.min(self.len_chars()))
    }
    pub fn utf16_to_char(&self, u: usize) -> usize {
        self.rope.utf16_cu_to_char(u.min(self.rope.len_utf16_cu()))
    }

    // --- 編集 ---
    fn apply(&mut self, start: usize, removed_len: usize, inserted: &str) -> String {
        let removed = self.rope.slice(start..start + removed_len).to_string();
        self.rope.remove(start..start + removed_len);
        self.rope.insert(start, inserted);
        removed
    }

    /// `range` を `text` に置き換える。undo に積む。
    pub fn replace(&mut self, range: Range<usize>, text: &str, before: (usize, usize), after: (usize, usize)) {
        let removed = self.apply(range.start, range.end - range.start, text);
        self.version += 1;
        let group = self.open_group.unwrap_or_else(|| {
            self.next_group += 1;
            self.next_group
        });
        self.undo.push(Edit { start: range.start, removed, inserted: text.to_string(), before, after, group });
        self.redo.clear();
    }

    /// これ以降の編集を 1 つのグループ (1 回の undo) にまとめる
    pub fn begin_group(&mut self) {
        self.next_group += 1;
        self.open_group = Some(self.next_group);
    }

    pub fn end_group(&mut self) {
        self.open_group = None;
    }

    /// 戻す。戻した後のカーソルを返す
    pub fn undo(&mut self) -> Option<(usize, usize)> {
        let g = self.undo.last()?.group;
        let mut sel = (0, 0);
        while self.undo.last().map(|e| e.group == g).unwrap_or(false) {
            let e = self.undo.pop()?;
            self.version += 1;
            self.apply(e.start, e.inserted.chars().count(), &e.removed);
            sel = e.before;
            self.redo.push(e);
        }
        Some(sel)
    }

    pub fn redo(&mut self) -> Option<(usize, usize)> {
        let g = self.redo.last()?.group;
        let mut sel = (0, 0);
        while self.redo.last().map(|e| e.group == g).unwrap_or(false) {
            let e = self.redo.pop()?;
            self.version += 1;
            self.apply(e.start, e.removed.chars().count(), &e.inserted);
            sel = e.after;
            self.undo.push(e);
        }
        Some(sel)
    }
}

/// 文字のセル幅 (半角 = 1、全角 = 2)。タブは呼び出し側で展開する。
pub fn cell_width(c: char) -> usize {
    c.width().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines() {
        let b = Buffer::from_str("a\r\nいう\nlast");
        assert_eq!(b.line_count(), 3);
        assert_eq!(b.line(0), "a");
        assert_eq!(b.line(1), "いう");
        assert_eq!(b.line(2), "last");
    }

    #[test]
    fn widths() {
        assert_eq!(cell_width('a'), 1);
        assert_eq!(cell_width('あ'), 2);
    }

    #[test]
    fn edit_undo_redo() {
        let mut b = Buffer::from_str("hello");
        b.replace(5..5, " 世界", (5, 5), (8, 8));
        assert_eq!(b.text(), "hello 世界");
        b.replace(0..1, "J", (0, 1), (1, 1));
        assert_eq!(b.text(), "Jello 世界");
        assert_eq!(b.undo(), Some((0, 1)));
        assert_eq!(b.text(), "hello 世界");
        assert_eq!(b.undo(), Some((5, 5)));
        assert_eq!(b.text(), "hello");
        assert_eq!(b.redo(), Some((8, 8)));
        assert_eq!(b.text(), "hello 世界");
    }

    #[test]
    fn pos_and_utf16() {
        let b = Buffer::from_str("ab\n😀c\n");
        assert_eq!(b.line_col(4), (1, 1));
        assert_eq!(b.pos(1, 99), 5);
        // 絵文字は UTF-16 で 2 単位
        assert_eq!(b.char_to_utf16(4), 4 + 1);
        assert_eq!(b.utf16_to_char(5), 4);
    }
}

#[cfg(test)]
mod find_tests {
    use super::*;

    #[test]
    fn find_plain_and_case() {
        let b = Buffer::from_str("Foo foo\nあfOo");
        assert_eq!(b.find_all("foo", false, false).unwrap(), vec![0..3, 4..7, 9..12]);
        assert_eq!(b.find_all("foo", true, false).unwrap(), vec![4..7]);
    }

    #[test]
    fn find_regex() {
        let b = Buffer::from_str("a1 b22 c333");
        assert_eq!(b.find_all(r"\d+", true, true).unwrap(), vec![1..2, 4..6, 8..11]);
        assert!(b.find_all("(", true, true).is_err());
        assert_eq!(b.find_all("(", true, false).unwrap(), Vec::<Range<usize>>::new());
    }
}

#[cfg(test)]
mod group_tests {
    use super::*;

    #[test]
    fn grouped_edits_undo_together() {
        let mut b = Buffer::from_str("ab\ncd");
        b.begin_group();
        b.replace(3..3, "X", (0, 0), (0, 0)); // 後ろから適用
        b.replace(0..0, "X", (0, 0), (0, 0));
        b.end_group();
        assert_eq!(b.text(), "Xab\nXcd");
        b.undo();
        assert_eq!(b.text(), "ab\ncd");
        b.redo();
        assert_eq!(b.text(), "Xab\nXcd");
    }
}
