//! 構文ハイライトの更新 (背景スレッド) と、色の対応表。
use super::*;
use ke_syntax::Highlighter;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

fn highlighter() -> &'static Mutex<Highlighter> {
    static H: OnceLock<Mutex<Highlighter>> = OnceLock::new();
    H.get_or_init(|| Mutex::new(Highlighter::new()))
}


impl EditorView {
    /// 本文が変わっていたら、背景でハイライトを作り直す (描画のたびに呼んでよい)
    pub fn refresh_highlight(&mut self, cx: &mut Context<Self>) {
        let Some(lang) = self.lang else { return };
        if self.hl_requested == self.buf.version() {
            return;
        }
        self.hl_requested = self.buf.version();
        // 巨大ファイルでは色付けしない (軽量モード)
        if self.buf.len_chars() > 3_000_000 {
            return;
        }
        self.hl_gen += 1;
        let gen = self.hl_gen;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(30)).await;
            let text = this.update(cx, |this, _| (this.hl_gen == gen).then(|| this.buf.text())).ok().flatten();
            let Some(text) = text else { return };
            let spans = cx.background_executor().spawn(async move { highlighter().lock().map(|mut h| h.highlight(lang, &text)).unwrap_or_default() }).await;
            let _ = this.update(cx, |this, cx| {
                if this.hl_gen == gen {
                    this.spans = Arc::new(spans);
                    cx.notify();
                }
            });
        })
        .detach();
    }
}
