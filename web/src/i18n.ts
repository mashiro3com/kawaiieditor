// ページの文言。アプリが対応している 9 言語 (日本語・英語・簡体字中国語・繁体字中国語・韓国語・ドイツ語・フランス語・イタリア語・スペイン語)。
// 数値はすべて、ソースにある定義と、実際のファイルから取ったもの。測っていない速さ・軽さの数字は載せない。
export const LANGS = ["ja", "en", "zh", "tw", "ko", "de", "fr", "it", "es"] as const;
export type Lang = (typeof LANGS)[number];

/** 言語の切り替えに出す名前 (その言語自身での表記) */
export const NATIVE: Record<Lang, string> = { ja: "日本語", en: "English", zh: "简体中文", tw: "繁體中文", ko: "한국어", de: "Deutsch", fr: "Français", it: "Italiano", es: "Español" };

/** ページの場所。日本語が基準で、ほかは /<コード>/ */
export const pathFor = (l: Lang) => (l === "ja" ? "/" : `/${l}/`);
export const archivePathFor = (l: Lang) => (l === "ja" ? "/archive/" : `/${l}/archive/`);
export const htmlLang = (l: Lang) => ({ ja: "ja", en: "en", zh: "zh-Hans", tw: "zh-Hant", ko: "ko", de: "de", fr: "fr", it: "it", es: "es" })[l];

export interface Feature {
  id: "split" | "terminal" | "chat" | "explorer" | "theme" | "language";
  title: string;
  body: string;
  alt: string;
}

export interface Copy {
  title: string;
  description: string;
  nav: { features: string; spec: string; download: string; language: string; skip: string; onPage: string };
  hero: { badge: string; title: string; lead: string; platform: string; secondary: string; shotAlt: string };
  features: { title: string; lead: string; items: Feature[]; small: [string, string][] };
  spec: { title: string; lead: string; rows: [string, string][] };
  close: { title: string; lead: string; button: string; version: string; smartscreen: string };
  archive: { link: string; title: string; lead: string; latest: string; download: string; changes: string; size: string; back: string; notes: Record<string, string[]> };
  footer: { text: string; mascotAlt: string };
}

const FOOT = "© 2026 mashiro3. All rights reserved.";

export const copy: Record<Lang, Copy> = {
  ja: {
    title: "kawaiicodeeditor | かわいくて軽い、コードエディタ",
    description: "かわいくて軽いコードエディタ。分割表示、Markdown プレビュー、ターミナル、AI チャットまで、ひとつのウィンドウで。Windows 用。",
    nav: { features: "機能", spec: "仕様", download: "ダウンロード", language: "言語", skip: "本文へ移動", onPage: "ページ内" },
    hero: {
      badge: "Windows 用のコードエディタ",
      title: "かわいく書いて、|軽く動く。",
      lead: "分割表示、ターミナル、AI チャットまで入った、小さなコードエディタ。",
      platform: "Windows 10 / 11 (64ビット)",
      secondary: "機能を見る",
      shotAlt: "kawaiicodeeditor のダークテーマ。Rust のコードが色付きで表示されている。",
    },
    features: {
      title: "書くのに、要るものだけ。",
      lead: "画面を切り替えずに、書いて、確かめて、聞けます。",
      items: [
        { id: "split", title: "分割して、プレビュー", body: "タブをドラッグして、右へ。Markdown は、書いた横で、そのままプレビューできます。", alt: "左に Markdown、右にそのプレビューを並べた画面" },
        { id: "terminal", title: "ターミナルを内蔵", body: "Ctrl+J で下のパネルを開閉。PowerShell やコマンド プロンプトなど、好きなシェルを選べて、いくつでも開けます。", alt: "下のパネルでターミナルを開いた画面" },
        { id: "chat", title: "AI に、そのまま聞く", body: "Claude Code / Gemini / Codex を、右のパネルから呼べます (それぞれの CLI が必要です)。作業フォルダーのまま質問できます。", alt: "右側に AI チャットを開いた画面" },
        { id: "explorer", title: "ファイルの操作は、右クリックで", body: "サイドで開く、パスのコピー、名前の変更、削除 (ごみ箱へ)。エクスプローラーの右クリックからも開けます。", alt: "ファイルを右クリックしたメニュー" },
        { id: "theme", title: "ライトにも、ダークにも", body: "テーマは、ライト / ダーク / Windows に合わせる。アクセントの色も選べ、JSON で自分のテーマも作れます。", alt: "ライトテーマのエディタ" },
        { id: "language", title: "9 つの言語で", body: "表示は、日本語・英語・中国語 (簡体字・繁体字)・韓国語・ドイツ語・フランス語・イタリア語・スペイン語。設定で、すぐ切り替わります。", alt: "韓国語で表示したエディタ" },
      ],
      small: [
        ["15 言語の色付け", "Rust、C / C++、Go、Python、JavaScript / TypeScript、HTML / CSS など"],
        ["LSP で補完・診断", "定義へ移動、参照、名前の変更。言語サーバーは、必要なものだけ後から入れられます"],
        ["ミニマップ", "右端にコード全体を縮小表示。クリックで、その場所へ"],
        ["検索と置換", "ファイル内も、フォルダー全体も。複数カーソルにも対応"],
      ],
    },
    spec: {
      title: "仕様",
      lead: "入れるのに、特別なものは要りません。",
      rows: [
        ["対応 OS", "Windows 10 / 11 (64ビット)"],
        ["インストーラー", "約 54MB"],
        ["表示言語", "日本語、英語、中国語 (簡体字・繁体字)、韓国語、ドイツ語、フランス語、イタリア語、スペイン語"],
        ["外部への送信", "何も送りません。Discord 表示と AI チャットは、オンにしたとき、使ったときだけ"],
      ],
    },
    close: {
      title: "さっそく、書いてみよう。",
      lead: "Windows に、すぐ入れられます。",
      button: "ダウンロード",
      version: "最新版",
      smartscreen: "署名をしていないため、初回の起動で Windows の SmartScreen が警告を出すことがあります。",
    },
    archive: {
      link: "過去の版",
      title: "過去の版",
      lead: "これまでに公開した版と、その変更点です。",
      latest: "最新",
      download: "ダウンロード",
      changes: "変更点",
      size: "大きさ",
      back: "トップへ戻る",
      notes: { "0.1.0": ["初回公開。"] },
    },
    footer: { text: FOOT, mascotAlt: "ポップちゃん" },
  },
  en: {
    title: "kawaiicodeeditor | A cute, lightweight code editor",
    description: "A cute, lightweight code editor. Split view, Markdown preview, a terminal and AI chat in one window. For Windows.",
    nav: { features: "Features", spec: "Specs", download: "Download", language: "Language", skip: "Skip to content", onPage: "On this page" },
    hero: {
      badge: "A code editor for Windows",
      title: "Write cute,|run light.",
      lead: "A small code editor with split view, a terminal and AI chat built in.",
      platform: "Windows 10 / 11 (64-bit)",
      secondary: "See features",
      shotAlt: "kawaiicodeeditor in the dark theme, showing syntax-highlighted Rust code.",
    },
    features: {
      title: "Just what you need to write.",
      lead: "Write, check and ask without switching windows.",
      items: [
        { id: "split", title: "Split and preview", body: "Drag a tab to the right. Markdown previews right beside what you write.", alt: "Markdown on the left and its preview on the right" },
        { id: "terminal", title: "A built-in terminal", body: "Toggle the bottom panel with Ctrl+J. Pick the shell you like — PowerShell, Command Prompt and more — and open as many as you need.", alt: "The terminal open in the bottom panel" },
        { id: "chat", title: "Ask an AI right there", body: "Call Claude Code, Gemini or Codex from the right-hand panel, in your working folder (each CLI must be installed).", alt: "The AI chat open on the right" },
        { id: "explorer", title: "Right-click your files", body: "Open to the side, copy the path, rename, delete (to the Recycle Bin). It also adds an entry to the Explorer right-click menu.", alt: "The menu on right-clicking a file" },
        { id: "theme", title: "Light or dark", body: "Light, dark, or follow Windows. Choose an accent colour, or write your own theme in JSON.", alt: "The editor in the light theme" },
        { id: "language", title: "In nine languages", body: "Japanese, English, Chinese (Simplified and Traditional), Korean, German, French, Italian and Spanish. Switch in the settings and it changes at once.", alt: "The editor shown in Korean" },
      ],
      small: [
        ["Colour for 15 languages", "Rust, C / C++, Go, Python, JavaScript / TypeScript, HTML / CSS and more"],
        ["Completion and diagnostics via LSP", "Go to definition, references, rename. Add language servers later, only the ones you need"],
        ["Minimap", "The whole file at a glance on the right edge. Click to jump"],
        ["Find and replace", "In a file or across the whole folder, with multiple cursors"],
      ],
    },
    spec: {
      title: "Specs",
      lead: "Nothing special to install it.",
      rows: [
        ["System", "Windows 10 / 11 (64-bit)"],
        ["Installer", "About 54 MB"],
        ["Languages", "Japanese, English, Chinese (Simplified and Traditional), Korean, German, French, Italian and Spanish"],
        ["Data sent out", "None. Discord activity and AI chat only when you turn them on or use them"],
      ],
    },
    close: {
      title: "Let's start writing.",
      lead: "Install it on Windows.",
      button: "Download",
      version: "Latest",
      smartscreen: "The installer is not signed, so Windows SmartScreen may show a warning the first time you run it.",
    },
    archive: {
      link: "Past versions",
      title: "Past versions",
      lead: "Every version we have released, and what changed.",
      latest: "Latest",
      download: "Download",
      changes: "Changes",
      size: "Size",
      back: "Back to top",
      notes: { "0.1.0": ["First release."] },
    },
    footer: { text: FOOT, mascotAlt: "Pop-chan" },
  },
  zh: {
    title: "kawaiicodeeditor | 可爱又轻巧的代码编辑器",
    description: "可爱又轻巧的代码编辑器。拆分视图、Markdown 预览、终端和 AI 聊天，都在一个窗口里。适用于 Windows。",
    nav: { features: "功能", spec: "规格", download: "下载", language: "语言", skip: "跳到正文", onPage: "本页内容" },
    hero: {
      badge: "适用于 Windows 的代码编辑器",
      title: "写得可爱，|跑得轻快。",
      lead: "小巧的代码编辑器，内置拆分视图、终端和 AI 聊天。",
      platform: "Windows 10 / 11 (64 位)",
      secondary: "查看功能",
      shotAlt: "深色主题的 kawaiicodeeditor，显示带语法高亮的 Rust 代码。",
    },
    features: {
      title: "只要写代码需要的。",
      lead: "不用切换窗口，就能编写、确认和提问。",
      items: [
        { id: "split", title: "拆分并预览", body: "把标签页拖到右边。Markdown 可以在你写的旁边直接预览。", alt: "左边是 Markdown，右边是它的预览" },
        { id: "terminal", title: "内置终端", body: "按 Ctrl+J 开关底部面板。可以选 PowerShell、命令提示符等喜欢的 Shell，想开几个都行。", alt: "在底部面板中打开的终端" },
        { id: "chat", title: "直接问 AI", body: "在右侧面板中调用 Claude Code / Gemini / Codex，在当前工作文件夹中提问 (需要已安装各自的 CLI)。", alt: "右侧打开的 AI 聊天" },
        { id: "explorer", title: "右键操作文件", body: "在侧边打开、复制路径、重命名、删除 (移到回收站)。资源管理器的右键菜单里也能打开。", alt: "右键点击文件后的菜单" },
        { id: "theme", title: "浅色，深色，都可以", body: "主题可选浅色 / 深色 / 跟随 Windows。可选强调色，也可以用 JSON 做自己的主题。", alt: "浅色主题的编辑器" },
        { id: "language", title: "9 种语言", body: "日语、英语、中文 (简体和繁体)、韩语、德语、法语、意大利语、西班牙语。在设置中选择，立即切换。", alt: "以韩语显示的编辑器" },
      ],
      small: [
        ["15 种语言的语法着色", "Rust、C / C++、Go、Python、JavaScript / TypeScript、HTML / CSS 等"],
        ["通过 LSP 补全与诊断", "转到定义、查找引用、重命名。语言服务器可稍后按需安装"],
        ["缩略图", "在右边缘缩小显示整个文件，点击即可跳转"],
        ["查找与替换", "在文件内或整个文件夹中，并支持多光标"],
      ],
    },
    spec: {
      title: "规格",
      lead: "安装不需要任何特别的东西。",
      rows: [
        ["系统", "Windows 10 / 11 (64 位)"],
        ["安装程序", "约 54MB"],
        ["显示语言", "日语、英语、中文 (简体和繁体)、韩语、德语、法语、意大利语、西班牙语"],
        ["向外发送", "不发送任何数据。Discord 动态和 AI 聊天，仅在你开启或使用时才会联网"],
      ],
    },
    close: {
      title: "现在就开始写吧。",
      lead: "安装到 Windows 即可使用。",
      button: "下载",
      version: "最新版",
      smartscreen: "安装程序未签名，首次运行时 Windows SmartScreen 可能会显示警告。",
    },
    archive: {
      link: "历史版本",
      title: "历史版本",
      lead: "已发布的所有版本及其更新内容。",
      latest: "最新",
      download: "下载",
      changes: "更新内容",
      size: "大小",
      back: "返回首页",
      notes: { "0.1.0": ["首次发布。"] },
    },
    footer: { text: FOOT, mascotAlt: "波普酱" },
  },
  tw: {
    title: "kawaiicodeeditor | 可愛又輕巧的程式碼編輯器",
    description: "可愛又輕巧的程式碼編輯器。分割檢視、Markdown 預覽、終端機與 AI 聊天，都在同一個視窗。適用於 Windows。",
    nav: { features: "功能", spec: "規格", download: "下載", language: "語言", skip: "跳到內文", onPage: "本頁內容" },
    hero: {
      badge: "適用於 Windows 的程式碼編輯器",
      title: "寫得可愛，|跑得輕快。",
      lead: "小巧的程式碼編輯器，內建分割檢視、終端機與 AI 聊天。",
      platform: "Windows 10 / 11 (64 位元)",
      secondary: "查看功能",
      shotAlt: "深色主題的 kawaiicodeeditor，顯示帶語法醒目提示的 Rust 程式碼。",
    },
    features: {
      title: "只要寫程式需要的。",
      lead: "不必切換視窗，就能撰寫、確認與提問。",
      items: [
        { id: "split", title: "分割並預覽", body: "把分頁拖到右邊。Markdown 可以在你寫的旁邊直接預覽。", alt: "左邊是 Markdown，右邊是它的預覽" },
        { id: "terminal", title: "內建終端機", body: "按 Ctrl+J 開關底部面板。可選 PowerShell、命令提示字元等喜歡的 Shell，想開幾個都行。", alt: "在底部面板中開啟的終端機" },
        { id: "chat", title: "直接問 AI", body: "在右側面板呼叫 Claude Code / Gemini / Codex，在目前的工作資料夾中提問 (需要已安裝各自的 CLI)。", alt: "右側開啟的 AI 聊天" },
        { id: "explorer", title: "右鍵操作檔案", body: "在側邊開啟、複製路徑、重新命名、刪除 (移到資源回收筒)。檔案總管的右鍵選單也能開啟。", alt: "對檔案按右鍵後的選單" },
        { id: "theme", title: "淺色，深色，都可以", body: "主題可選淺色 / 深色 / 跟隨 Windows。可選強調色，也能用 JSON 製作自己的主題。", alt: "淺色主題的編輯器" },
        { id: "language", title: "9 種語言", body: "日語、英語、中文 (簡體與繁體)、韓語、德語、法語、義大利語、西班牙語。在設定中選擇，立即切換。", alt: "以韓語顯示的編輯器" },
      ],
      small: [
        ["15 種語言的語法上色", "Rust、C / C++、Go、Python、JavaScript / TypeScript、HTML / CSS 等"],
        ["透過 LSP 補全與診斷", "移至定義、尋找參考、重新命名。語言伺服器可稍後依需要安裝"],
        ["縮圖", "在右邊緣縮小顯示整個檔案，點一下即可跳轉"],
        ["尋找與取代", "在檔案內或整個資料夾中，並支援多游標"],
      ],
    },
    spec: {
      title: "規格",
      lead: "安裝不需要任何特別的東西。",
      rows: [
        ["系統", "Windows 10 / 11 (64 位元)"],
        ["安裝程式", "約 54MB"],
        ["顯示語言", "日語、英語、中文 (簡體與繁體)、韓語、德語、法語、義大利語、西班牙語"],
        ["對外傳送", "不傳送任何資料。Discord 動態與 AI 聊天，僅在你開啟或使用時才會連線"],
      ],
    },
    close: {
      title: "現在就開始寫吧。",
      lead: "安裝到 Windows 即可使用。",
      button: "下載",
      version: "最新版",
      smartscreen: "安裝程式未經簽署，第一次執行時 Windows SmartScreen 可能會顯示警告。",
    },
    archive: {
      link: "歷史版本",
      title: "歷史版本",
      lead: "已發布的所有版本及其更新內容。",
      latest: "最新",
      download: "下載",
      changes: "更新內容",
      size: "大小",
      back: "回到首頁",
      notes: { "0.1.0": ["首次發布。"] },
    },
    footer: { text: FOOT, mascotAlt: "波普醬" },
  },
  ko: {
    title: "kawaiicodeeditor | 귀엽고 가벼운 코드 에디터",
    description: "귀엽고 가벼운 코드 에디터. 분할 보기, Markdown 미리 보기, 터미널, AI 채팅을 한 창에서. Windows용.",
    nav: { features: "기능", spec: "사양", download: "다운로드", language: "언어", skip: "본문으로 이동", onPage: "이 페이지" },
    hero: {
      badge: "Windows용 코드 에디터",
      title: "귀엽게 쓰고,|가볍게 달린다.",
      lead: "분할 보기, 터미널, AI 채팅까지 들어 있는 작은 코드 에디터.",
      platform: "Windows 10 / 11 (64비트)",
      secondary: "기능 보기",
      shotAlt: "다크 테마의 kawaiicodeeditor. 구문 강조가 적용된 Rust 코드.",
    },
    features: {
      title: "쓰는 데 필요한 것만.",
      lead: "창을 바꾸지 않고, 쓰고 확인하고 물어볼 수 있습니다.",
      items: [
        { id: "split", title: "나누고, 미리 보기", body: "탭을 오른쪽으로 끌어 놓으세요. Markdown은 쓰는 옆에서 바로 미리 볼 수 있습니다.", alt: "왼쪽은 Markdown, 오른쪽은 미리 보기" },
        { id: "terminal", title: "내장 터미널", body: "Ctrl+J로 아래 패널을 열고 닫습니다. PowerShell, 명령 프롬프트 등 원하는 셸을 골라 몇 개든 열 수 있습니다.", alt: "아래 패널에서 연 터미널" },
        { id: "chat", title: "AI에게 바로 묻기", body: "오른쪽 패널에서 Claude Code / Gemini / Codex를 불러, 작업 폴더에서 바로 질문할 수 있습니다 (각 CLI가 설치되어 있어야 합니다).", alt: "오른쪽에 연 AI 채팅" },
        { id: "explorer", title: "파일은 오른쪽 클릭으로", body: "측면에서 열기, 경로 복사, 이름 바꾸기, 삭제(휴지통으로). 탐색기의 오른쪽 클릭 메뉴에서도 열 수 있습니다.", alt: "파일을 오른쪽 클릭한 메뉴" },
        { id: "theme", title: "라이트도, 다크도", body: "테마는 라이트 / 다크 / Windows에 맞춤. 강조 색을 고를 수 있고 JSON으로 나만의 테마도 만들 수 있습니다.", alt: "라이트 테마의 에디터" },
        { id: "language", title: "9개 언어로", body: "일본어, 영어, 중국어(간체·번체), 한국어, 독일어, 프랑스어, 이탈리아어, 스페인어. 설정에서 고르면 바로 바뀝니다.", alt: "한국어로 표시한 에디터" },
      ],
      small: [
        ["15개 언어 구문 색상", "Rust, C / C++, Go, Python, JavaScript / TypeScript, HTML / CSS 등"],
        ["LSP로 자동 완성·진단", "정의로 이동, 참조, 이름 바꾸기. 언어 서버는 필요한 것만 나중에 설치"],
        ["미니맵", "오른쪽 가장자리에 파일 전체를 축소 표시. 클릭하면 그 위치로 이동"],
        ["찾기와 바꾸기", "파일 안에서도, 폴더 전체에서도. 멀티 커서 지원"],
      ],
    },
    spec: {
      title: "사양",
      lead: "설치에 특별한 것은 필요 없습니다.",
      rows: [
        ["시스템", "Windows 10 / 11 (64비트)"],
        ["설치 프로그램", "약 54MB"],
        ["표시 언어", "일본어, 영어, 중국어(간체·번체), 한국어, 독일어, 프랑스어, 이탈리아어, 스페인어"],
        ["외부 전송", "아무것도 보내지 않습니다. Discord 표시와 AI 채팅은 켜거나 사용할 때만"],
      ],
    },
    close: {
      title: "지금 바로 써 보세요.",
      lead: "Windows에 바로 설치할 수 있습니다.",
      button: "다운로드",
      version: "최신 버전",
      smartscreen: "설치 프로그램에 서명이 없어, 처음 실행할 때 Windows SmartScreen 경고가 표시될 수 있습니다.",
    },
    archive: {
      link: "이전 버전",
      title: "이전 버전",
      lead: "지금까지 공개한 버전과 변경 사항입니다.",
      latest: "최신",
      download: "다운로드",
      changes: "변경 사항",
      size: "크기",
      back: "처음으로",
      notes: { "0.1.0": ["첫 공개."] },
    },
    footer: { text: FOOT, mascotAlt: "팝짱" },
  },
  de: {
    title: "kawaiicodeeditor | Ein niedlicher, schlanker Code-Editor",
    description: "Ein niedlicher, schlanker Code-Editor. Geteilte Ansicht, Markdown-Vorschau, Terminal und KI-Chat in einem Fenster. Für Windows.",
    nav: { features: "Funktionen", spec: "Daten", download: "Download", language: "Sprache", skip: "Zum Inhalt springen", onPage: "Auf dieser Seite" },
    hero: {
      badge: "Ein Code-Editor für Windows",
      title: "Niedlich schreiben,|leicht laufen.",
      lead: "Ein kleiner Code-Editor mit geteilter Ansicht, Terminal und KI-Chat.",
      platform: "Windows 10 / 11 (64 Bit)",
      secondary: "Funktionen ansehen",
      shotAlt: "kawaiicodeeditor im dunklen Design mit farbig hervorgehobenem Rust-Code.",
    },
    features: {
      title: "Nur, was man zum Schreiben braucht.",
      lead: "Schreiben, prüfen und fragen, ohne das Fenster zu wechseln.",
      items: [
        { id: "split", title: "Teilen und Vorschau", body: "Ziehen Sie einen Tab nach rechts. Markdown zeigt die Vorschau gleich neben dem Text.", alt: "Links Markdown, rechts die Vorschau" },
        { id: "terminal", title: "Eingebautes Terminal", body: "Mit Strg+J das untere Panel ein- und ausblenden. Wählen Sie Ihre Shell – PowerShell, Eingabeaufforderung und mehr – und öffnen Sie beliebig viele.", alt: "Das Terminal im unteren Panel" },
        { id: "chat", title: "Die KI gleich fragen", body: "Rufen Sie Claude Code, Gemini oder Codex im rechten Panel auf, direkt in Ihrem Arbeitsordner (die jeweilige CLI muss installiert sein).", alt: "Der KI-Chat auf der rechten Seite" },
        { id: "explorer", title: "Dateien per Rechtsklick", body: "Seitlich öffnen, Pfad kopieren, umbenennen, löschen (in den Papierkorb). Auch im Rechtsklickmenü des Explorers verfügbar.", alt: "Das Menü beim Rechtsklick auf eine Datei" },
        { id: "theme", title: "Hell oder dunkel", body: "Hell, dunkel oder wie Windows. Akzentfarbe wählen oder ein eigenes Design in JSON schreiben.", alt: "Der Editor im hellen Design" },
        { id: "language", title: "In neun Sprachen", body: "Japanisch, Englisch, Chinesisch (vereinfacht und traditionell), Koreanisch, Deutsch, Französisch, Italienisch und Spanisch. In den Einstellungen wählen – sofort wirksam.", alt: "Der Editor auf Koreanisch" },
      ],
      small: [
        ["Farbe für 15 Sprachen", "Rust, C / C++, Go, Python, JavaScript / TypeScript, HTML / CSS und mehr"],
        ["Vervollständigung und Diagnose per LSP", "Zur Definition springen, Verweise, Umbenennen. Sprachserver später nach Bedarf installieren"],
        ["Minimap", "Die ganze Datei am rechten Rand im Überblick. Klicken zum Springen"],
        ["Suchen und Ersetzen", "In einer Datei oder im ganzen Ordner, mit mehreren Cursorn"],
      ],
    },
    spec: {
      title: "Daten",
      lead: "Zur Installation ist nichts Besonderes nötig.",
      rows: [
        ["System", "Windows 10 / 11 (64 Bit)"],
        ["Installationsprogramm", "Etwa 54 MB"],
        ["Sprachen", "Japanisch, Englisch, Chinesisch (vereinfacht und traditionell), Koreanisch, Deutsch, Französisch, Italienisch und Spanisch"],
        ["Datenübertragung", "Keine. Discord-Aktivität und KI-Chat nur, wenn Sie sie einschalten oder nutzen"],
      ],
    },
    close: {
      title: "Fangen wir an zu schreiben.",
      lead: "Für Windows.",
      button: "Herunterladen",
      version: "Neueste Version",
      smartscreen: "Das Installationsprogramm ist nicht signiert; Windows SmartScreen kann beim ersten Start eine Warnung anzeigen.",
    },
    archive: {
      link: "Frühere Versionen",
      title: "Frühere Versionen",
      lead: "Alle bisher veröffentlichten Versionen und ihre Änderungen.",
      latest: "Neueste",
      download: "Herunterladen",
      changes: "Änderungen",
      size: "Größe",
      back: "Zurück zum Anfang",
      notes: { "0.1.0": ["Erstveröffentlichung."] },
    },
    footer: { text: FOOT, mascotAlt: "Pop-chan" },
  },
  fr: {
    title: "kawaiicodeeditor | Un éditeur de code mignon et léger",
    description: "Un éditeur de code mignon et léger. Affichage fractionné, aperçu Markdown, terminal et chat IA dans une seule fenêtre. Pour Windows.",
    nav: { features: "Fonctions", spec: "Fiche", download: "Télécharger", language: "Langue", skip: "Aller au contenu", onPage: "Sur cette page" },
    hero: {
      badge: "Un éditeur de code pour Windows",
      title: "Écrire mignon,|tourner léger.",
      lead: "Un petit éditeur de code avec affichage fractionné, terminal et chat IA intégrés.",
      platform: "Windows 10 / 11 (64 bits)",
      secondary: "Voir les fonctions",
      shotAlt: "kawaiicodeeditor en thème sombre, avec du code Rust coloré.",
    },
    features: {
      title: "Juste ce qu'il faut pour écrire.",
      lead: "Écrivez, vérifiez et posez vos questions sans changer de fenêtre.",
      items: [
        { id: "split", title: "Fractionner et prévisualiser", body: "Faites glisser un onglet vers la droite. Le Markdown s'affiche en aperçu juste à côté de ce que vous écrivez.", alt: "Markdown à gauche, son aperçu à droite" },
        { id: "terminal", title: "Un terminal intégré", body: "Ctrl+J ouvre et ferme le panneau du bas. Choisissez votre shell — PowerShell, Invite de commandes, etc. — et ouvrez-en autant que nécessaire.", alt: "Le terminal ouvert dans le panneau du bas" },
        { id: "chat", title: "Demander à une IA, sur place", body: "Appelez Claude Code, Gemini ou Codex depuis le panneau de droite, dans votre dossier de travail (chaque CLI doit être installée).", alt: "Le chat IA ouvert à droite" },
        { id: "explorer", title: "Clic droit sur vos fichiers", body: "Ouvrir sur le côté, copier le chemin, renommer, supprimer (vers la Corbeille). Aussi dans le menu contextuel de l'Explorateur.", alt: "Le menu du clic droit sur un fichier" },
        { id: "theme", title: "Clair ou sombre", body: "Clair, sombre ou comme Windows. Choisissez une couleur d'accent ou écrivez votre thème en JSON.", alt: "L'éditeur en thème clair" },
        { id: "language", title: "En neuf langues", body: "Japonais, anglais, chinois (simplifié et traditionnel), coréen, allemand, français, italien et espagnol. Choisissez dans les paramètres : le changement est immédiat.", alt: "L'éditeur affiché en coréen" },
      ],
      small: [
        ["Couleurs pour 15 langages", "Rust, C / C++, Go, Python, JavaScript / TypeScript, HTML / CSS, etc."],
        ["Complétion et diagnostics via LSP", "Aller à la définition, références, renommer. Serveurs de langage à ajouter plus tard, seulement ceux dont vous avez besoin"],
        ["Minimap", "Tout le fichier d'un coup d'œil sur le bord droit. Cliquez pour y aller"],
        ["Rechercher et remplacer", "Dans un fichier ou tout le dossier, avec plusieurs curseurs"],
      ],
    },
    spec: {
      title: "Fiche technique",
      lead: "Rien de spécial n'est nécessaire pour l'installer.",
      rows: [
        ["Système", "Windows 10 / 11 (64 bits)"],
        ["Programme d'installation", "Environ 54 Mo"],
        ["Langues", "Japonais, anglais, chinois (simplifié et traditionnel), coréen, allemand, français, italien et espagnol"],
        ["Données envoyées", "Aucune. L'activité Discord et le chat IA seulement si vous les activez ou les utilisez"],
      ],
    },
    close: {
      title: "Commençons à écrire.",
      lead: "Pour Windows.",
      button: "Télécharger",
      version: "Dernière version",
      smartscreen: "Le programme d'installation n'est pas signé : Windows SmartScreen peut afficher un avertissement au premier lancement.",
    },
    archive: {
      link: "Versions précédentes",
      title: "Versions précédentes",
      lead: "Toutes les versions publiées et leurs changements.",
      latest: "Dernière",
      download: "Télécharger",
      changes: "Changements",
      size: "Taille",
      back: "Retour à l'accueil",
      notes: { "0.1.0": ["Première version."] },
    },
    footer: { text: FOOT, mascotAlt: "Pop-chan" },
  },
  it: {
    title: "kawaiicodeeditor | Un editor di codice carino e leggero",
    description: "Un editor di codice carino e leggero. Vista divisa, anteprima Markdown, terminale e chat IA in una sola finestra. Per Windows.",
    nav: { features: "Funzioni", spec: "Specifiche", download: "Scarica", language: "Lingua", skip: "Vai al contenuto", onPage: "In questa pagina" },
    hero: {
      badge: "Un editor di codice per Windows",
      title: "Scrivi carino,|vai leggero.",
      lead: "Un piccolo editor di codice con vista divisa, terminale e chat IA integrati.",
      platform: "Windows 10 / 11 (64 bit)",
      secondary: "Vedi le funzioni",
      shotAlt: "kawaiicodeeditor con tema scuro, con codice Rust colorato.",
    },
    features: {
      title: "Solo ciò che serve per scrivere.",
      lead: "Scrivi, controlla e chiedi senza cambiare finestra.",
      items: [
        { id: "split", title: "Dividi e anteprima", body: "Trascina una scheda a destra. Il Markdown si vede in anteprima proprio accanto a ciò che scrivi.", alt: "Markdown a sinistra e la sua anteprima a destra" },
        { id: "terminal", title: "Terminale integrato", body: "Ctrl+J apre e chiude il pannello in basso. Scegli la shell che preferisci — PowerShell, Prompt dei comandi e altre — e aprine quante vuoi.", alt: "Il terminale aperto nel pannello in basso" },
        { id: "chat", title: "Chiedi subito a un'IA", body: "Richiama Claude Code, Gemini o Codex dal pannello a destra, direttamente nella tua cartella di lavoro (serve la rispettiva CLI).", alt: "La chat IA aperta a destra" },
        { id: "explorer", title: "Clic destro sui file", body: "Apri a lato, copia il percorso, rinomina, elimina (nel Cestino). Disponibile anche nel menu contestuale di Esplora risorse.", alt: "Il menu del clic destro su un file" },
        { id: "theme", title: "Chiaro o scuro", body: "Chiaro, scuro o come Windows. Scegli il colore di accento o scrivi il tuo tema in JSON.", alt: "L'editor con tema chiaro" },
        { id: "language", title: "In nove lingue", body: "Giapponese, inglese, cinese (semplificato e tradizionale), coreano, tedesco, francese, italiano e spagnolo. Scegli nelle impostazioni: cambia subito.", alt: "L'editor mostrato in coreano" },
      ],
      small: [
        ["Colori per 15 linguaggi", "Rust, C / C++, Go, Python, JavaScript / TypeScript, HTML / CSS e altri"],
        ["Completamento e diagnostica con LSP", "Vai alla definizione, riferimenti, rinomina. I server di linguaggio si aggiungono dopo, solo quelli che servono"],
        ["Minimappa", "Tutto il file a colpo d'occhio sul bordo destro. Clicca per spostarti"],
        ["Trova e sostituisci", "In un file o in tutta la cartella, con più cursori"],
      ],
    },
    spec: {
      title: "Specifiche",
      lead: "Per installarlo non serve nulla di speciale.",
      rows: [
        ["Sistema", "Windows 10 / 11 (64 bit)"],
        ["Programma di installazione", "Circa 54 MB"],
        ["Lingue", "Giapponese, inglese, cinese (semplificato e tradizionale), coreano, tedesco, francese, italiano e spagnolo"],
        ["Dati inviati", "Nessuno. Attività Discord e chat IA solo se li attivi o li usi"],
      ],
    },
    close: {
      title: "Iniziamo a scrivere.",
      lead: "Per Windows.",
      button: "Scarica",
      version: "Ultima versione",
      smartscreen: "Il programma di installazione non è firmato: Windows SmartScreen può mostrare un avviso al primo avvio.",
    },
    archive: {
      link: "Versioni precedenti",
      title: "Versioni precedenti",
      lead: "Tutte le versioni pubblicate e le loro modifiche.",
      latest: "Ultima",
      download: "Scarica",
      changes: "Modifiche",
      size: "Dimensione",
      back: "Torna all'inizio",
      notes: { "0.1.0": ["Prima versione."] },
    },
    footer: { text: FOOT, mascotAlt: "Pop-chan" },
  },
  es: {
    title: "kawaiicodeeditor | Un editor de código bonito y ligero",
    description: "Un editor de código bonito y ligero. Vista dividida, vista previa de Markdown, terminal y chat de IA en una sola ventana. Para Windows.",
    nav: { features: "Funciones", spec: "Ficha", download: "Descargar", language: "Idioma", skip: "Ir al contenido", onPage: "En esta página" },
    hero: {
      badge: "Un editor de código para Windows",
      title: "Escribe bonito,|corre ligero.",
      lead: "Un pequeño editor de código con vista dividida, terminal y chat de IA incluidos.",
      platform: "Windows 10 / 11 (64 bits)",
      secondary: "Ver funciones",
      shotAlt: "kawaiicodeeditor con el tema oscuro, mostrando código Rust con colores.",
    },
    features: {
      title: "Solo lo que hace falta para escribir.",
      lead: "Escribe, comprueba y pregunta sin cambiar de ventana.",
      items: [
        { id: "split", title: "Dividir y previsualizar", body: "Arrastra una pestaña a la derecha. El Markdown se previsualiza justo al lado de lo que escribes.", alt: "Markdown a la izquierda y su vista previa a la derecha" },
        { id: "terminal", title: "Terminal integrada", body: "Ctrl+J abre y cierra el panel inferior. Elige tu shell — PowerShell, Símbolo del sistema y más — y abre todas las que quieras.", alt: "La terminal abierta en el panel inferior" },
        { id: "chat", title: "Pregunta a una IA ahí mismo", body: "Llama a Claude Code, Gemini o Codex desde el panel derecho, en tu carpeta de trabajo (hace falta la CLI correspondiente).", alt: "El chat de IA abierto a la derecha" },
        { id: "explorer", title: "Clic derecho en tus archivos", body: "Abrir en el lateral, copiar la ruta, cambiar nombre, eliminar (a la Papelera). También en el menú contextual del Explorador.", alt: "El menú al hacer clic derecho en un archivo" },
        { id: "theme", title: "Claro u oscuro", body: "Claro, oscuro o como Windows. Elige el color de énfasis o escribe tu propio tema en JSON.", alt: "El editor con el tema claro" },
        { id: "language", title: "En nueve idiomas", body: "Japonés, inglés, chino (simplificado y tradicional), coreano, alemán, francés, italiano y español. Elige en los ajustes y cambia al instante.", alt: "El editor mostrado en coreano" },
      ],
      small: [
        ["Colores para 15 lenguajes", "Rust, C / C++, Go, Python, JavaScript / TypeScript, HTML / CSS y más"],
        ["Autocompletado y diagnósticos con LSP", "Ir a la definición, referencias, cambiar nombre. Los servidores de lenguaje se añaden después, solo los que necesites"],
        ["Minimapa", "Todo el archivo de un vistazo en el borde derecho. Haz clic para saltar"],
        ["Buscar y reemplazar", "En un archivo o en toda la carpeta, con varios cursores"],
      ],
    },
    spec: {
      title: "Ficha",
      lead: "No hace falta nada especial para instalarlo.",
      rows: [
        ["Sistema", "Windows 10 / 11 (64 bits)"],
        ["Instalador", "Unos 54 MB"],
        ["Idiomas", "Japonés, inglés, chino (simplificado y tradicional), coreano, alemán, francés, italiano y español"],
        ["Datos enviados", "Ninguno. La actividad de Discord y el chat de IA solo si los activas o los usas"],
      ],
    },
    close: {
      title: "Empecemos a escribir.",
      lead: "Para Windows.",
      button: "Descargar",
      version: "Última versión",
      smartscreen: "El instalador no está firmado, por lo que Windows SmartScreen puede mostrar una advertencia la primera vez.",
    },
    archive: {
      link: "Versiones anteriores",
      title: "Versiones anteriores",
      lead: "Todas las versiones publicadas y sus cambios.",
      latest: "Última",
      download: "Descargar",
      changes: "Cambios",
      size: "Tamaño",
      back: "Volver al inicio",
      notes: { "0.1.0": ["Primera versión."] },
    },
    footer: { text: FOOT, mascotAlt: "Pop-chan" },
  },
};
