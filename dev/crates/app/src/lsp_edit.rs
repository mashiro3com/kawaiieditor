//! LSP の WorkspaceEdit (リネームなど) を、複数のファイルに適用する。
use ke_lsp::lsp_types as lt;
use std::path::{Path, PathBuf};

/// WorkspaceEdit を (ファイル, 編集の一覧) にまとめる
pub fn collect(we: lt::WorkspaceEdit) -> Vec<(PathBuf, Vec<lt::TextEdit>)> {
    let mut out: Vec<(PathBuf, Vec<lt::TextEdit>)> = vec![];
    if let Some(ch) = we.changes {
        for (uri, edits) in ch {
            if let Some(p) = ke_lsp::uri_to_path(uri.as_str()) {
                out.push((p, edits));
            }
        }
    }
    if let Some(dc) = we.document_changes {
        let docs: Vec<lt::TextDocumentEdit> = match dc {
            lt::DocumentChanges::Edits(v) => v,
            lt::DocumentChanges::Operations(ops) => ops
                .into_iter()
                .filter_map(|o| match o {
                    lt::DocumentChangeOperation::Edit(e) => Some(e),
                    _ => None,
                })
                .collect(),
        };
        for d in docs {
            if let Some(p) = ke_lsp::uri_to_path(d.text_document.uri.as_str()) {
                let edits = d
                    .edits
                    .into_iter()
                    .map(|e| match e {
                        lt::OneOf::Left(t) => t,
                        lt::OneOf::Right(a) => a.text_edit,
                    })
                    .collect();
                out.push((p, edits));
            }
        }
    }
    out
}

/// ディスク上のファイルに編集を適用して保存する (文字コードはそのまま)。編集した数を返す
pub fn apply_to_file(path: &Path, edits: Vec<lt::TextEdit>) -> Result<usize, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let mut buf = ke_text::Buffer::from_bytes(&bytes);
    let to_char = |buf: &ke_text::Buffer, p: lt::Position| {
        let l = (p.line as usize).min(buf.line_count() - 1);
        buf.pos(l, crate::editor::diag::utf16_to_col(&buf.line(l), p.character as usize))
    };
    let mut items: Vec<(std::ops::Range<usize>, String)> = edits.into_iter().map(|e| (to_char(&buf, e.range.start)..to_char(&buf, e.range.end), e.new_text)).collect();
    items.sort_by_key(|(r, _)| r.start);
    let n = items.len();
    for (r, t) in items.iter().rev() {
        buf.replace(r.clone(), t, (0, 0), (0, 0));
    }
    let tmp = path.with_extension("ke-tmp");
    std::fs::write(&tmp, buf.to_bytes()).and_then(|_| std::fs::rename(&tmp, path)).map_err(|e| e.to_string())?;
    Ok(n)
}
