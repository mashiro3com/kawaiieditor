//! 多言語対応 (kawaiiplayer2 と同じ 9 言語)。
//!
//! - コード中の文字列は、日本語の原文をそのままキーにして `tr("…")` で包む。
//! - 翻訳は下の TABLE (ja | en | zh | zh-TW | ko | de | fr | it | es)。表に無い文字列は、原文 (日本語) のまま出る。
//! - 設定の `language` は "auto" (Windows の表示言語に合わせる) または言語コード。
use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    En = 0,
    Ja = 1,
    Zh = 2,
    Tw = 3,
    Ko = 4,
    De = 5,
    Fr = 6,
    It = 7,
    Es = 8,
}

pub const LANGS: [Lang; 9] = [Lang::En, Lang::Ja, Lang::Zh, Lang::Tw, Lang::Ko, Lang::De, Lang::Fr, Lang::It, Lang::Es];

impl Lang {
    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Ja => "ja",
            Lang::Zh => "zh",
            Lang::Tw => "zh-tw",
            Lang::Ko => "ko",
            Lang::De => "de",
            Lang::Fr => "fr",
            Lang::It => "it",
            Lang::Es => "es",
        }
    }

    /// その言語自身での名前 (言語の切り替え欄に出す)
    pub fn native_name(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::Ja => "日本語",
            Lang::Zh => "简体中文",
            Lang::Tw => "繁體中文",
            Lang::Ko => "한국어",
            Lang::De => "Deutsch",
            Lang::Fr => "Français",
            Lang::It => "Italiano",
            Lang::Es => "Español",
        }
    }

    pub fn from_code(code: &str) -> Option<Lang> {
        let full = code.trim().to_ascii_lowercase().replace('_', "-");
        if full == "zh-tw" || full.starts_with("zh-hant") || full == "zh-hk" || full == "zh-mo" {
            return Some(Lang::Tw);
        }
        let c = full.split('-').next().unwrap_or("");
        LANGS.iter().copied().find(|l| l.code() == c)
    }

    /// 表の列番号 (0 = 原文の日本語)
    fn column(self) -> usize {
        match self {
            Lang::Ja => 0,
            Lang::En => 1,
            Lang::Zh => 2,
            Lang::Tw => 3,
            Lang::Ko => 4,
            Lang::De => 5,
            Lang::Fr => 6,
            Lang::It => 7,
            Lang::Es => 8,
        }
    }

    /// 画面の文字を表示するフォントの家族名
    pub fn font_family(self) -> &'static str {
        match self {
            Lang::Zh => "Noto Sans SC",
            Lang::Tw => "LINE Seed TW_OTF",
            Lang::Ko => "LINE Seed Sans KR",
            _ => "LINE Seed JP_OTF",
        }
    }

    /// その言語に必要な、追加のフォントファイル (assets/fonts/)
    pub fn font_files(self) -> &'static [&'static str] {
        match self {
            Lang::Zh => &["NotoSansSC-Regular.otf", "NotoSansSC-Bold.otf"],
            Lang::Ko => &["LINESeedKR-Rg.otf", "LINESeedKR-Bd.otf"],
            Lang::Tw => &["LINESeedTW_OTF_Rg.otf", "LINESeedTW_OTF_Bd.otf"],
            _ => &[],
        }
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(Lang::Ja as u8);

pub fn set_language(l: Lang) {
    CURRENT.store(l as u8, Ordering::Relaxed);
}

pub fn language() -> Lang {
    let v = CURRENT.load(Ordering::Relaxed);
    LANGS.iter().copied().find(|l| *l as u8 == v).unwrap_or(Lang::Ja)
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn GetUserDefaultLocaleName(name: *mut u16, len: i32) -> i32;
}

/// Windows の表示言語から、対応している言語を選ぶ (対応外は英語)
pub fn detect_system_language() -> Lang {
    #[cfg(windows)]
    {
        let mut buf = [0u16; 85];
        let n = unsafe { GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
        if n > 0 {
            let s = String::from_utf16_lossy(&buf[..(n as usize).saturating_sub(1)]);
            if let Some(l) = Lang::from_code(&s) {
                return l;
            }
        }
    }
    for var in ["LC_ALL", "LANG", "LANGUAGE"] {
        if let Ok(v) = std::env::var(var) {
            if let Some(l) = Lang::from_code(&v) {
                return l;
            }
        }
    }
    Lang::En
}

/// 設定の言語指定 ("auto" または言語コード) を言語にする
pub fn resolve(setting: &str) -> Lang {
    if setting.is_empty() || setting == "auto" {
        detect_system_language()
    } else {
        Lang::from_code(setting).unwrap_or(Lang::En)
    }
}

fn index() -> &'static HashMap<&'static str, &'static [&'static str; 9]> {
    static INDEX: OnceLock<HashMap<&'static str, &'static [&'static str; 9]>> = OnceLock::new();
    INDEX.get_or_init(|| TABLE.iter().map(|row| (row[0], row)).collect())
}

pub fn lookup(key: &str, l: Lang) -> Option<&'static str> {
    index().get(key).map(|row| {
        let s = row[l.column()];
        if s.is_empty() {
            // 繁体字の訳が無ければ簡体字、それも無ければ英語
            let alt = if l == Lang::Tw { row[Lang::Zh.column()] } else { "" };
            if !alt.is_empty() {
                alt
            } else if row[1].is_empty() {
                row[0]
            } else {
                row[1]
            }
        } else {
            s
        }
    })
}

/// 原文 (日本語) → 現在の言語の文字列。表に無ければ原文のまま
pub fn tr(key: &'static str) -> &'static str {
    lookup(key, language()).unwrap_or(key)
}

/// 実行時に作った文字列の翻訳
pub fn tr_dyn(key: &str) -> String {
    lookup(key, language()).map(str::to_string).unwrap_or_else(|| key.to_string())
}

/// 列: [原文(日本語), English, 简体中文, 繁體中文, 한국어, Deutsch, Français, Italiano, Español]
pub static TABLE: &[[&str; 9]] = &[
    // ---- メニュー ----
    ["ファイル", "File", "文件", "檔案", "파일", "Datei", "Fichier", "File", "Archivo"],
    ["編集", "Edit", "编辑", "編輯", "편집", "Bearbeiten", "Édition", "Modifica", "Edición"],
    ["表示", "View", "查看", "檢視", "보기", "Ansicht", "Affichage", "Visualizza", "Ver"],
    ["ファイルを開く…", "Open File…", "打开文件…", "開啟檔案…", "파일 열기…", "Datei öffnen…", "Ouvrir un fichier…", "Apri file…", "Abrir archivo…"],
    ["フォルダーを開く…", "Open Folder…", "打开文件夹…", "開啟資料夾…", "폴더 열기…", "Ordner öffnen…", "Ouvrir un dossier…", "Apri cartella…", "Abrir carpeta…"],
    ["新しいファイル", "New File", "新建文件", "新增檔案", "새 파일", "Neue Datei", "Nouveau fichier", "Nuovo file", "Nuevo archivo"],
    ["名前を付けて保存", "Save As…", "另存为…", "另存新檔…", "다른 이름으로 저장…", "Speichern unter…", "Enregistrer sous…", "Salva con nome…", "Guardar como…"],
    ["保存", "Save", "保存", "儲存", "저장", "Speichern", "Enregistrer", "Salva", "Guardar"],
    ["タブを閉じる", "Close Tab", "关闭标签页", "關閉分頁", "탭 닫기", "Tab schließen", "Fermer l'onglet", "Chiudi scheda", "Cerrar pestaña"],
    ["設定", "Settings", "设置", "設定", "설정", "Einstellungen", "Paramètres", "Impostazioni", "Ajustes"],
    ["元に戻す", "Undo", "撤销", "復原", "실행 취소", "Rückgängig", "Annuler", "Annulla", "Deshacer"],
    ["やり直し", "Redo", "重做", "取消復原", "다시 실행", "Wiederholen", "Rétablir", "Ripeti", "Rehacer"],
    ["検索", "Find", "查找", "尋找", "찾기", "Suchen", "Rechercher", "Trova", "Buscar"],
    ["置換", "Replace", "替换", "取代", "바꾸기", "Ersetzen", "Remplacer", "Sostituisci", "Reemplazar"],
    ["サイドバーの表示切替", "Toggle Sidebar", "切换侧边栏", "切換側邊欄", "사이드바 전환", "Seitenleiste umschalten", "Afficher/masquer la barre latérale", "Mostra/nascondi barra laterale", "Alternar barra lateral"],
    ["パネルの表示切替", "Toggle Panel", "切换面板", "切換面板", "패널 전환", "Panel umschalten", "Afficher/masquer le panneau", "Mostra/nascondi pannello", "Alternar panel"],
    ["AI チャット", "AI Chat", "AI 聊天", "AI 聊天", "AI 채팅", "KI-Chat", "Chat IA", "Chat IA", "Chat de IA"],
    ["Discord: 表示中", "Discord: On", "Discord: 显示中", "Discord: 顯示中", "Discord: 표시 중", "Discord: An", "Discord : activé", "Discord: attivo", "Discord: activado"],
    ["Discord: 非表示", "Discord: Off", "Discord: 已隐藏", "Discord: 已隱藏", "Discord: 숨김", "Discord: Aus", "Discord : désactivé", "Discord: disattivo", "Discord: desactivado"],
    // ---- パネル・ターミナル ----
    ["ターミナル", "Terminal", "终端", "終端機", "터미널", "Terminal", "Terminal", "Terminale", "Terminal"],
    ["問題", "Problems", "问题", "問題", "문제", "Probleme", "Problèmes", "Problemi", "Problemas"],
    ["参照", "References", "引用", "參考", "참조", "Verweise", "Références", "Riferimenti", "Referencias"],
    ["ターミナルがありません。右上の ＋ か Ctrl+` で開きます", "No terminals. Open one with + (top right) or Ctrl+`", "没有终端。点击右上角的 ＋ 或按 Ctrl+` 打开", "沒有終端機。按右上角的 ＋ 或 Ctrl+` 開啟", "터미널이 없습니다. 오른쪽 위의 ＋ 또는 Ctrl+` 로 엽니다", "Kein Terminal. Mit + (oben rechts) oder Strg+` öffnen", "Aucun terminal. Ouvrez-en un avec + (en haut à droite) ou Ctrl+`", "Nessun terminale. Aprine uno con + (in alto a destra) o Ctrl+`", "Sin terminales. Abre uno con + (arriba a la derecha) o Ctrl+`"],
    // ---- エクスプローラー・右クリック ----
    ["エクスプローラー", "Explorer", "资源管理器", "檔案總管", "탐색기", "Explorer", "Explorateur", "Esplora risorse", "Explorador"],
    ["フォルダーを開いていません", "No folder opened", "尚未打开文件夹", "尚未開啟資料夾", "열린 폴더 없음", "Kein Ordner geöffnet", "Aucun dossier ouvert", "Nessuna cartella aperta", "Ninguna carpeta abierta"],
    ["フォルダーを開く", "Open Folder", "打开文件夹", "開啟資料夾", "폴더 열기", "Ordner öffnen", "Ouvrir un dossier", "Apri cartella", "Abrir carpeta"],
    ["開く", "Open", "打开", "開啟", "열기", "Öffnen", "Ouvrir", "Apri", "Abrir"],
    ["サイドで開く", "Open to the Side", "在侧边打开", "在側邊開啟", "측면에서 열기", "Seitlich öffnen", "Ouvrir sur le côté", "Apri a lato", "Abrir en el lateral"],
    ["プログラムで開く", "Open With…", "打开方式…", "開啟方式…", "연결 프로그램…", "Öffnen mit…", "Ouvrir avec…", "Apri con…", "Abrir con…"],
    ["エクスプローラーで開く", "Reveal in File Explorer", "在文件资源管理器中显示", "在檔案總管中顯示", "파일 탐색기에서 표시", "Im Datei-Explorer anzeigen", "Afficher dans l'Explorateur", "Mostra in Esplora file", "Mostrar en el Explorador"],
    ["新しいファイル…", "New File…", "新建文件…", "新增檔案…", "새 파일…", "Neue Datei…", "Nouveau fichier…", "Nuovo file…", "Nuevo archivo…"],
    ["新しいフォルダー…", "New Folder…", "新建文件夹…", "新增資料夾…", "새 폴더…", "Neuer Ordner…", "Nouveau dossier…", "Nuova cartella…", "Nueva carpeta…"],
    ["カット", "Cut", "剪切", "剪下", "잘라내기", "Ausschneiden", "Couper", "Taglia", "Cortar"],
    ["コピー", "Copy", "复制", "複製", "복사", "Kopieren", "Copier", "Copia", "Copiar"],
    ["貼り付け", "Paste", "粘贴", "貼上", "붙여넣기", "Einfügen", "Coller", "Incolla", "Pegar"],
    ["パスのコピー", "Copy Path", "复制路径", "複製路徑", "경로 복사", "Pfad kopieren", "Copier le chemin", "Copia percorso", "Copiar ruta"],
    ["相対パスのコピー", "Copy Relative Path", "复制相对路径", "複製相對路徑", "상대 경로 복사", "Relativen Pfad kopieren", "Copier le chemin relatif", "Copia percorso relativo", "Copiar ruta de acceso relativa"],
    ["名前の変更", "Rename", "重命名", "重新命名", "이름 바꾸기", "Umbenennen", "Renommer", "Rinomina", "Cambiar nombre"],
    ["削除", "Delete", "删除", "刪除", "삭제", "Löschen", "Supprimer", "Elimina", "Eliminar"],
    // ---- ウェルカム ----
    ["かわいくて軽いテキストエディタ", "A cute, lightweight text editor", "可爱又轻巧的文本编辑器", "可愛又輕巧的文字編輯器", "귀엽고 가벼운 텍스트 에디터", "Ein niedlicher, schlanker Texteditor", "Un éditeur de texte mignon et léger", "Un editor di testo carino e leggero", "Un editor de texto bonito y ligero"],
    ["スタート", "Start", "开始", "開始", "시작", "Start", "Démarrer", "Inizia", "Inicio"],
    ["最近", "Recent", "最近", "最近", "최근", "Zuletzt", "Récents", "Recenti", "Recientes"],
    // ---- AI チャット ----
    ["質問を入力 (Enter で送信)", "Ask a question (Enter to send)", "输入问题 (按 Enter 发送)", "輸入問題 (按 Enter 傳送)", "질문 입력 (Enter로 전송)", "Frage eingeben (Enter zum Senden)", "Posez une question (Entrée pour envoyer)", "Scrivi una domanda (Invio per inviare)", "Escribe una pregunta (Intro para enviar)"],
    ["考え中…", "Thinking…", "思考中…", "思考中…", "생각 중…", "Denke nach…", "Réflexion…", "Sto pensando…", "Pensando…"],
    ["応答がありません", "No response", "没有响应", "沒有回應", "응답이 없습니다", "Keine Antwort", "Aucune réponse", "Nessuna risposta", "Sin respuesta"],
    // ---- 設定 ----
    ["よく使う", "Commonly Used", "常用", "常用", "자주 사용", "Häufig verwendet", "Les plus utilisés", "Usate di frequente", "Más utilizados"],
    ["テーマ", "Theme", "主题", "主題", "테마", "Design", "Thème", "Tema", "Tema"],
    ["エディタ", "Editor", "编辑器", "編輯器", "에디터", "Editor", "Éditeur", "Editor", "Editor"],
    ["外観", "Appearance", "外观", "外觀", "모양", "Darstellung", "Apparence", "Aspetto", "Apariencia"],
    ["言語パッケージ", "Language Packages", "语言包", "語言套件", "언어 패키지", "Sprachpakete", "Packs de langues", "Pacchetti linguistici", "Paquetes de idioma"],
    ["言語", "Language", "语言", "語言", "언어", "Sprache", "Langue", "Lingua", "Idioma"],
    ["自動", "Auto", "自动", "自動", "자동", "Automatisch", "Automatique", "Automatico", "Automático"],
    ["設定を検索", "Search settings", "搜索设置", "搜尋設定", "설정 검색", "Einstellungen durchsuchen", "Rechercher dans les paramètres", "Cerca impostazioni", "Buscar ajustes"],
    ["表示言語", "Display Language", "显示语言", "顯示語言", "표시 언어", "Anzeigesprache", "Langue d'affichage", "Lingua di visualizzazione", "Idioma de visualización"],
    // ---- コマンドパレット ----
    ["ファイル名で検索 (> でコマンド)", "Search files by name (> for commands)", "按文件名搜索 (输入 > 使用命令)", "依檔名搜尋 (輸入 > 使用命令)", "파일 이름으로 검색 (> 로 명령)", "Dateien suchen (> für Befehle)", "Rechercher un fichier (> pour les commandes)", "Cerca file per nome (> per i comandi)", "Buscar archivos (> para comandos)"],
    ["設定を開く (Open Settings)", "Open Settings", "打开设置", "開啟設定", "설정 열기", "Einstellungen öffnen", "Ouvrir les paramètres", "Apri impostazioni", "Abrir ajustes"],
    ["Markdown プレビューを横に開く (Markdown Preview)", "Open Markdown Preview to the Side", "在侧边打开 Markdown 预览", "在側邊開啟 Markdown 預覽", "Markdown 미리 보기를 측면에서 열기", "Markdown-Vorschau seitlich öffnen", "Ouvrir l'aperçu Markdown sur le côté", "Apri anteprima Markdown a lato", "Abrir vista previa de Markdown en el lateral"],
    ["エディターを右に分割 / 解除 (Split Editor)", "Split Editor Right / Unsplit", "向右拆分编辑器 / 取消拆分", "向右分割編輯器 / 取消分割", "편집기 오른쪽 분할 / 해제", "Editor rechts teilen / Teilung aufheben", "Fractionner l'éditeur à droite / annuler", "Dividi editor a destra / annulla", "Dividir editor a la derecha / deshacer"],
    ["パネルの表示切替 (Toggle Panel)", "Toggle Panel", "切换面板", "切換面板", "패널 전환", "Panel umschalten", "Afficher/masquer le panneau", "Mostra/nascondi pannello", "Alternar panel"],
    ["新しいターミナル (New Terminal)", "New Terminal", "新建终端", "新增終端機", "새 터미널", "Neues Terminal", "Nouveau terminal", "Nuovo terminale", "Nuevo terminal"],
    ["AI チャットを開く / 閉じる (Open Chat)", "Open / Close AI Chat", "打开 / 关闭 AI 聊天", "開啟 / 關閉 AI 聊天", "AI 채팅 열기 / 닫기", "KI-Chat öffnen / schließen", "Ouvrir / fermer le chat IA", "Apri / chiudi chat IA", "Abrir / cerrar chat de IA"],
    ["Discord アクティビティの表示 / 非表示", "Show / Hide Discord Activity", "显示 / 隐藏 Discord 动态", "顯示 / 隱藏 Discord 動態", "Discord 활동 표시 / 숨기기", "Discord-Aktivität ein-/ausblenden", "Afficher / masquer l'activité Discord", "Mostra / nascondi attività Discord", "Mostrar / ocultar actividad de Discord"],
    // ---- 状態表示 ----
    ["プレーンテキスト", "Plain Text", "纯文本", "純文字", "일반 텍스트", "Nur Text", "Texte brut", "Testo normale", "Texto sin formato"],
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_codes() {
        assert_eq!(Lang::from_code("ja-JP"), Some(Lang::Ja));
        assert_eq!(Lang::from_code("zh-Hant-TW"), Some(Lang::Tw));
        assert_eq!(Lang::from_code("zh-CN"), Some(Lang::Zh));
        assert_eq!(Lang::from_code("pt-BR"), None);
        assert_eq!(resolve("de"), Lang::De);
    }

    #[test]
    fn table_has_no_empty_cells() {
        for row in TABLE {
            for (i, c) in row.iter().enumerate() {
                assert!(!c.is_empty(), "空の訳: {} (列 {i})", row[0]);
            }
        }
    }

    #[test]
    fn keys_are_unique_and_lookup_works() {
        let mut seen = std::collections::HashSet::new();
        for row in TABLE {
            assert!(seen.insert(row[0]), "キーの重複: {}", row[0]);
        }
        assert_eq!(lookup("保存", Lang::En), Some("Save"));
        assert_eq!(lookup("保存", Lang::Tw), Some("儲存"));
        assert_eq!(lookup("ない文字列", Lang::En), None);
    }
}
