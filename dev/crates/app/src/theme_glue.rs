//! 今のテーマ (配色) をアプリ全体で共有する。
use ke_core::theme::Palette;
use std::sync::{Arc, OnceLock, RwLock};

fn cell() -> &'static RwLock<Arc<Palette>> {
    static T: OnceLock<RwLock<Arc<Palette>>> = OnceLock::new();
    T.get_or_init(|| RwLock::new(Arc::new(Palette::builtin(true, "pink"))))
}

pub fn th() -> Arc<Palette> {
    cell().read().unwrap().clone()
}

pub fn set_theme(p: Palette) {
    *cell().write().unwrap() = Arc::new(p);
}

pub fn c_bg() -> u32 {
    th().background
}
pub fn c_surface() -> u32 {
    th().surface
}
pub fn c_editor_bg() -> u32 {
    th().editor_bg
}
pub fn c_border() -> u32 {
    th().border
}
pub fn c_text() -> u32 {
    th().text
}
pub fn c_muted() -> u32 {
    th().text_muted
}
pub fn c_accent() -> u32 {
    th().accent
}
/// 選択範囲の色 (RRGGBBAA)
pub fn c_selection() -> u32 {
    th().selection
}
pub fn c_gutter() -> u32 {
    th().gutter
}
/// アクセントを下地になじませた色 (トグルが「入」のときなど)
pub fn c_accent_dim() -> u32 {
    let p = th();
    let mix = |a: u32, b: u32| ((a as f32) * 0.35 + (b as f32) * 0.65) as u32;
    let (a, s) = (p.accent, p.surface);
    (mix((a >> 16) & 0xFF, (s >> 16) & 0xFF) << 16) | (mix((a >> 8) & 0xFF, (s >> 8) & 0xFF) << 8) | mix(a & 0xFF, s & 0xFF)
}

/// ポップアップ (設定モーダル・ドロップダウン・パレットなど) の背景。うっすら透けさせる
pub fn popup_bg() -> gpui_kit::Rgba {
    gpui_kit::rgba((c_surface() << 8) | 0xE8)
}

/// 文字が重なる一覧 (ドロップダウンの選択肢・補完・メニュー) の背景。透けは、さらに控えめにする
pub fn popup_bg_strong() -> gpui_kit::Rgba {
    gpui_kit::rgba((c_surface() << 8) | 0xF6)
}
pub use ke_core::i18n::{tr, tr_dyn};
