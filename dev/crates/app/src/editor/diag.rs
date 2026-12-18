//! LSP の診断 (エラー・警告) の表示。
use super::*;

#[derive(Clone)]
pub struct Diag {
    pub line: usize,
    /// 行内の列 (文字)
    pub c0: usize,
    pub c1: usize,
    /// 1 = エラー、2 = 警告、3 = 情報、4 = ヒント
    pub severity: u8,
    pub message: String,
}

impl EditorView {
    /// サーバーから届いた診断を、今の本文の文字位置に直して保存する
    pub fn set_diagnostics(&mut self, list: &[ke_lsp::lsp_types::Diagnostic], cx: &mut Context<Self>) {
        let n = self.buf.line_count();
        self.diags = list
            .iter()
            .filter(|d| (d.range.start.line as usize) < n)
            .map(|d| {
                let line = d.range.start.line as usize;
                let text = self.buf.line(line);
                let c0 = utf16_to_col(&text, d.range.start.character as usize);
                // 範囲が複数行にまたがるときは行末まで
                let c1 = if d.range.end.line as usize == line { utf16_to_col(&text, d.range.end.character as usize) } else { text.chars().count() };
                let sev = match d.severity {
                    Some(s) if s == ke_lsp::lsp_types::DiagnosticSeverity::ERROR => 1,
                    Some(s) if s == ke_lsp::lsp_types::DiagnosticSeverity::WARNING => 2,
                    Some(s) if s == ke_lsp::lsp_types::DiagnosticSeverity::INFORMATION => 3,
                    Some(_) => 4,
                    None => 1,
                };
                Diag { line, c0, c1: c1.max(c0 + 1), severity: sev, message: d.message.clone() }
            })
            .collect();
        cx.notify();
    }

    /// (エラー数, 警告数)
    pub fn diag_counts(&self) -> (usize, usize) {
        (self.diags.iter().filter(|d| d.severity == 1).count(), self.diags.iter().filter(|d| d.severity == 2).count())
    }
}

/// UTF-16 の列 → 文字の列
pub fn utf16_to_col(line: &str, u: usize) -> usize {
    let mut acc = 0;
    for (i, c) in line.chars().enumerate() {
        if acc >= u {
            return i;
        }
        acc += c.len_utf16();
    }
    line.chars().count()
}

pub fn severity_color(s: u8) -> u32 {
    match s {
        1 => 0xff6b6b,
        2 => 0xffd43b,
        3 => 0x74c0fc,
        _ => c_muted(),
    }
}
