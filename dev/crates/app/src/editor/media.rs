//! 画像・音声・動画ファイルの「アイテム」表示。中身を文字として開かず、画像はそのまま、音声と動画はカードで見せる。
use super::*;
use crate::theme_glue::*;
use std::path::Path;
use gpui_kit::component::{Icon, Sizable, Size};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Image,
    Audio,
    Video,
}

/// 拡張子から種類を判定する。SVG は文字として編集できるので対象外
pub fn media_kind(path: &Path) -> Option<MediaKind> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "ico" | "tif" | "tiff" => MediaKind::Image,
        "mp3" | "wav" | "flac" | "ogg" | "oga" | "m4a" | "aac" | "opus" | "wma" | "aiff" | "mid" | "midi" => MediaKind::Audio,
        "mp4" | "mkv" | "webm" | "avi" | "mov" | "wmv" | "flv" | "m4v" | "mpg" | "mpeg" => MediaKind::Video,
        _ => return None,
    })
}

fn human_size(n: u64) -> String {
    let n = n as f64;
    if n < 1024.0 {
        format!("{n} B")
    } else if n < 1024.0 * 1024.0 {
        format!("{:.1} KB", n / 1024.0)
    } else if n < 1024.0 * 1024.0 * 1024.0 {
        format!("{:.1} MB", n / 1024.0 / 1024.0)
    } else {
        format!("{:.2} GB", n / 1024.0 / 1024.0 / 1024.0)
    }
}

impl EditorView {
    pub fn new_media(kind: MediaKind, path: PathBuf, cx: &mut Context<Self>) -> Self {
        let mut v = EditorView::new(Buffer::from_str(""), None, cx);
        v.media = Some((path, kind));
        v
    }

    /// 項目の情報 (種類、サイズ、更新日時、画像なら縦横のピクセル数)
    fn media_info(path: &Path, kind: MediaKind) -> Vec<(String, String)> {
        let mut rows = vec![];
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_uppercase();
        rows.push(("種類".to_string(), format!("{} ({})", match kind {
            MediaKind::Image => "画像",
            MediaKind::Audio => "音声",
            MediaKind::Video => "動画",
        }, ext)));
        if let Ok(m) = std::fs::metadata(path) {
            rows.push(("サイズ".to_string(), human_size(m.len())));
            if let Ok(t) = m.modified() {
                let secs = t.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                rows.push(("更新".to_string(), format_time(secs)));
            }
        }
        if kind == MediaKind::Image {
            if let Ok((w, h)) = image::image_dimensions(path) {
                rows.push(("大きさ".to_string(), format!("{w} × {h} px")));
            }
        }
        rows.push(("場所".to_string(), path.parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default()));
        rows
    }

    /// 画像は枠に収まるように (縦横比を保って、元の大きさより大きくはしない)。音声・動画はカード
    pub fn media_view(&self) -> Option<AnyElement> {
        let (path, kind) = self.media.as_ref()?;
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let info = Self::media_info(path, *kind);
        let natural = if *kind == MediaKind::Image { image::image_dimensions(path).ok() } else { None };
        // 表示エリア: 親の大きさにぴったり合う (relative) 箱の中に、絶対配置で収める。
        // 割合 (%) の連鎖に頼ると、中身の大きさに引っ張られてはみ出すため
        let visual: AnyElement = match kind {
            MediaKind::Image => {
                let mut im = img(path.clone()).size_full().object_fit(ObjectFit::Contain);
                if let Some((w, h)) = natural {
                    im = im.max_w(px(w as f32)).max_h(px(h as f32));
                }
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .relative()
                    .overflow_hidden()
                    .child(
                        div()
                            .absolute()
                            .top(px(20.0))
                            .bottom(px(8.0))
                            .left(px(24.0))
                            .right(px(24.0))
                            .rounded_md()
                            .bg(rgb(c_editor_bg()))
                            .border_1()
                            .border_color(rgb(c_border()))
                            .overflow_hidden()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(im),
                    )
                    .into_any_element()
            }
            _ => div()
                .flex_1()
                .min_h_0()
                .w_full()
                .relative()
                .overflow_hidden()
                .child(
                    div().absolute().size_full().flex().items_center().justify_center().child(
                        div()
                            .w(px(200.0))
                            .h(px(200.0))
                            .rounded_xl()
                            .bg(rgb(c_editor_bg()))
                            .border_1()
                            .border_color(rgb(c_border()))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(Icon::empty().path(if *kind == MediaKind::Audio { "icons/audio-lines.svg" } else { "icons/clapperboard.svg" }).text_color(rgb(c_accent())).with_size(Size::Size(px(88.0)))),
                    ),
                )
                .into_any_element(),
        };
        // 情報の表。長い場所 (パス) は、はみ出さないよう途中を省略する
        let mut table = div().flex().flex_col().gap_1().text_size(px(12.0)).max_w(px(720.0)).w_full().px_4();
        for (k, v) in info {
            table = table.child(div().flex().gap_3().min_w_0().child(div().w(px(56.0)).flex_none().text_color(rgb(c_muted())).child(k)).child(div().min_w_0().flex_1().truncate().text_color(rgb(c_text())).child(v)));
        }
        Some(
            div()
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .overflow_hidden()
                .font_family("LINE Seed JP_OTF")
                .text_color(rgb(c_text()))
                .child(visual)
                .child(div().flex_none().w_full().pt_2().pb_4().flex().flex_col().items_center().gap_2().child(div().text_size(px(15.0)).max_w(px(720.0)).truncate().child(name)).child(table))
                .into_any_element(),
        )
    }
}

fn format_time(secs: u64) -> String {
    // 簡易な UTC 表示 (日本時間に +9 時間)
    let t = secs + 9 * 3600;
    let days = (t / 86400) as i64;
    let (h, m) = ((t % 86400) / 3600, (t % 3600) / 60);
    // 1970-01-01 からの日数 → 年月日
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if mo <= 2 { y + 1 } else { y };
    format!("{y}-{mo:02}-{d:02} {h:02}:{m:02}")
}
