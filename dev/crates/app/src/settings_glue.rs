//! 設定・テーマ・キーバインドの読み込みと反映、自動保存、設定画面。
use super::*;
use ke_core::keymap::{Keymap, Translate};
use ke_core::settings::Settings;
use std::time::{Instant, SystemTime};

fn mtime(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

/// 設定まわりの状態
pub struct Prefs {
    pub settings: Settings,
    pub kmap: Keymap,
    /// 読み込みで出たエラー (設定画面に出す)
    pub errors: Vec<String>,
    mtimes: HashMap<PathBuf, Option<SystemTime>>,
    sys_dark: bool,
    sys_checked: Instant,
    /// 自動保存: ファイルごとの (見た版, その時刻)
    auto: HashMap<PathBuf, (u64, Instant)>,
    /// キー割り当ての置き換え中 (再入しないための印)
    pub remapping: std::rc::Rc<std::cell::Cell<bool>>,
}

impl Prefs {
    pub fn new() -> Prefs {
        Prefs { settings: Settings::default(), kmap: Keymap::default(), errors: vec![], mtimes: HashMap::new(), sys_dark: true, sys_checked: Instant::now(), auto: HashMap::new(), remapping: Default::default() }
    }
}

impl Shell {
    /// 起動時に、設定・キーバインド・テーマを読んで反映する
    pub(crate) fn load_prefs(&mut self, cx: &mut Context<Self>) {
        self.prefs.sys_dark = ke_core::theme::system_is_dark();
        self.reload_prefs(cx);
    }

    fn reload_prefs(&mut self, cx: &mut Context<Self>) {
        self.prefs.errors.clear();
        let (s, err) = Settings::load();
        if let Some(e) = err {
            self.prefs.errors.push(format!("config.toml: {e}"));
        }
        self.prefs.settings = s;
        let (k, err) = Keymap::load();
        if let Some(e) = err {
            self.prefs.errors.push(format!("keybindings.json: {e}"));
        }
        self.prefs.kmap = k;
        self.apply_prefs(cx);
        self.record_mtimes();
    }

    fn watched(&self) -> Vec<PathBuf> {
        let mut v = vec![ke_core::paths::config_file(), ke_core::paths::keybindings_file()];
        let t = &self.prefs.settings.theme;
        if t.accent == "custom" && !t.custom.is_empty() {
            v.push(ke_core::paths::themes_dir().join(format!("{}.json", t.custom)));
        }
        v
    }

    fn record_mtimes(&mut self) {
        for p in self.watched() {
            let m = mtime(&p);
            self.prefs.mtimes.insert(p, m);
        }
    }

    /// 設定をアプリに反映する (エディタの表示、テーマ、キャラクター)
    pub(crate) fn apply_prefs(&mut self, cx: &mut Context<Self>) {
        let s = self.prefs.settings.clone();
        editor::set_editor_prefs(s.editor.tab_size, s.editor.insert_spaces, s.editor.font_size);
        editor::set_zoom(s.editor.zoom);
        editor::set_minimap(s.editor.minimap);
        let lang = ke_core::i18n::resolve(&s.language);
        ke_core::i18n::set_language(lang);
        ensure_lang_fonts(lang, cx);
        self.quick_field.update(cx, |f, cx| f.set_placeholder(tr("ファイル名で検索 (> でコマンド)"), cx));
        self.settings_search.update(cx, |f, cx| f.set_placeholder(tr("設定を検索"), cx));
        self.chat.field.update(cx, |f, cx| f.set_placeholder(tr("質問を入力 (Enter で送信)"), cx));
        let (pal, err) = ke_core::theme::resolve(&s.theme, self.prefs.sys_dark);
        if let Some(e) = err {
            self.prefs.errors.push(e);
        }
        theme_glue::set_theme(pal);
        for t in &self.tabs {
            t.editor.update(cx, |_, cx| cx.notify());
        }
        cx.notify();
    }

    /// 設定を変えて、保存して、反映する (設定画面から)
    pub(crate) fn update_settings(&mut self, f: impl FnOnce(&mut Settings), cx: &mut Context<Self>) {
        f(&mut self.prefs.settings);
        self.prefs.settings.sanitize();
        if let Err(e) = self.prefs.settings.save() {
            self.prefs.errors.push(format!("config.toml を保存できません: {e}"));
        }
        self.prefs.errors.retain(|e| !e.starts_with("テーマ"));
        self.apply_prefs(cx);
        self.record_mtimes();
    }

    /// 1 秒ごと: ファイルの変更の検知、システムのテーマ追従、自動保存
    pub(crate) fn poll_prefs(&mut self, cx: &mut Context<Self>) {
        let changed = self.watched().into_iter().any(|p| self.prefs.mtimes.get(&p).copied().flatten() != mtime(&p));
        if changed {
            self.reload_prefs(cx);
        }
        if self.prefs.settings.theme.mode == "system" && self.prefs.sys_checked.elapsed().as_secs() >= 5 {
            self.prefs.sys_checked = Instant::now();
            let d = ke_core::theme::system_is_dark();
            if d != self.prefs.sys_dark {
                self.prefs.sys_dark = d;
                self.apply_prefs(cx);
            }
        }
        // 自動保存 (編集が止まって一定時間たったら)
        if self.prefs.settings.files.auto_save == "delay" {
            let delay = std::time::Duration::from_millis(self.prefs.settings.files.auto_save_delay_ms);
            for t in &self.tabs {
                let (ver, dirty, has_path) = {
                    let e = t.editor.read(cx);
                    (e.buf.version(), e.buf.is_dirty(), e.path.is_some())
                };
                if !has_path {
                    continue;
                }
                let ent = self.prefs.auto.entry(t.path.clone()).or_insert((ver, Instant::now()));
                if ent.0 != ver {
                    *ent = (ver, Instant::now());
                } else if dirty && ent.1.elapsed() >= delay {
                    t.editor.update(cx, |e, cx| e.save(cx));
                }
            }
        }
    }

    /// キー割り当ての置き換え。キャプチャ段階で呼ぶ。処理したら true
    pub(crate) fn remap_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.prefs.kmap.is_empty() || self.prefs.remapping.get() {
            return false;
        }
        let k = &ev.keystroke;
        let mut s = String::new();
        if k.modifiers.control {
            s.push_str("ctrl+");
        }
        if k.modifiers.alt {
            s.push_str("alt+");
        }
        if k.modifiers.shift {
            s.push_str("shift+");
        }
        s.push_str(&k.key);
        match self.prefs.kmap.translate(&s) {
            Translate::Pass => false,
            Translate::Block => {
                cx.stop_propagation();
                true
            }
            Translate::To(to) => {
                cx.stop_propagation();
                let flag = self.prefs.remapping.clone();
                // "ctrl+shift+k" → 修飾キーとキー
                let mut ks = Keystroke { modifiers: Modifiers::default(), key: String::new(), key_char: None };
                for part in to.split('+') {
                    match part {
                        "ctrl" => ks.modifiers.control = true,
                        "alt" => ks.modifiers.alt = true,
                        "shift" => ks.modifiers.shift = true,
                        "" => ks.key = "+".into(),
                        other => ks.key = other.to_string(),
                    }
                }
                if !ks.key.is_empty() {
                    // 今のイベントの処理が終わってから、置き換えたキーを送る
                    window.defer(cx, move |window, cx| {
                        flag.set(true);
                        window.dispatch_keystroke(ks, cx);
                        flag.set(false);
                    });
                }
                true
            }
        }
    }

    // ---- 設定画面 ----
    fn sbtn(&self, id: impl Into<ElementId>, label: &str, on: bool, f: impl Fn(&mut Shell, &mut Window, &mut Context<Shell>) + 'static, cx: &mut Context<Self>) -> Stateful<Div> {
        div()
            .id(id)
            .h(px(28.0))
            .px_3()
            .flex()
            .items_center()
            .rounded_md()
            .cursor_pointer()
            .text_size(px(13.0))
            .bg(rgb(if on { c_accent_dim() } else { c_surface() }))
            .border_1()
            .border_color(rgb(if on { c_accent() } else { c_border() }))
            .text_color(rgb(if on { c_text() } else { c_muted() }))
            .hover(|s| s.border_color(rgb(c_accent())))
            .child(label.to_string())
            .on_click(cx.listener(move |this, _, w, cx| f(this, w, cx)))
    }

    // ---- 設定 (VS Code のような、浮かぶモーダル) ----

    /// 設定項目の一覧 (今の値つき)
    fn setting_defs(&self) -> Vec<SettingDef> {
        let s = &self.prefs.settings;
        let opts = |v: &[(&str, &str)]| v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<Vec<_>>();
        let mut accents = opts(&[("ピンク", "pink"), ("青", "blue"), ("緑", "green")]);
        for name in ke_core::theme::list_custom().into_iter().take(20) {
            accents.push((format!("カスタム: {name}"), format!("custom:{name}")));
        }
        let accent_now = if s.theme.accent == "custom" { format!("custom:{}", s.theme.custom) } else { s.theme.accent.clone() };
        let mut v = vec![
            SettingDef { key: "theme.mode", cat: 1, title: "テーマ: モード", desc: "ダーク / ライト / Windows の設定に合わせる。", ctl: Ctl::Drop(opts(&[("ダーク", "dark"), ("ライト", "light"), ("システムに合わせる", "system")])), value: s.theme.mode.clone() },
            SettingDef { key: "theme.accent", cat: 1, title: "テーマ: アクセントカラー", desc: "強調の色。themes フォルダーに置いた JSON は「カスタム」として選べる。", ctl: Ctl::Drop(accents), value: accent_now },
            SettingDef { key: "theme.folder", cat: 1, title: "テーマ: カスタムテーマ", desc: "テーマの JSON を置くフォルダーを開く (保存すると即時に反映)。", ctl: Ctl::Action("フォルダーを開く"), value: String::new() },
            SettingDef { key: "editor.font_size", cat: 2, title: "エディタ: フォントサイズ", desc: "本文の文字の大きさ (px)。Ctrl+= / Ctrl+- でも拡大縮小できる。", ctl: Ctl::Drop((8..=32).map(|n| (n.to_string(), n.to_string())).collect()), value: format!("{}", s.editor.font_size.round() as i32) },
            SettingDef { key: "editor.tab_size", cat: 2, title: "エディタ: タブ幅", desc: "インデント 1 段ぶんの幅 (文字数)。", ctl: Ctl::Drop(opts(&[("1", "1"), ("2", "2"), ("3", "3"), ("4", "4"), ("6", "6"), ("8", "8")])), value: s.editor.tab_size.to_string() },
            SettingDef { key: "editor.minimap", cat: 2, title: "エディタ: ミニマップ", desc: "右側に、コード全体の縮小表示を出す。クリックやドラッグで、その位置へ移動できる。", ctl: Ctl::Check, value: s.editor.minimap.to_string() },
            SettingDef { key: "editor.insert_spaces", cat: 2, title: "エディタ: スペースでインデント", desc: "Tab キーでスペースを入れる。オフにするとタブ文字を入れる。", ctl: Ctl::Check, value: s.editor.insert_spaces.to_string() },
            SettingDef { key: "files.auto_save", cat: 3, title: "ファイル: 自動保存", desc: "編集が止まってから、何秒後に自動で保存するか。", ctl: Ctl::Drop(autosave_opts(s.files.auto_save_delay_ms)), value: if s.files.auto_save == "off" { "off".to_string() } else { s.files.auto_save_delay_ms.to_string() } },
            SettingDef { key: "file.config", cat: 3, title: "ファイル: 設定ファイル", desc: "config.toml を直接編集する。", ctl: Ctl::Action("config.toml を開く"), value: String::new() },
            SettingDef { key: "file.keys", cat: 3, title: "ファイル: キーバインド", desc: "keybindings.json を直接編集して、キーの割り当てを変える。", ctl: Ctl::Action("keybindings.json を開く"), value: String::new() },
            SettingDef { key: "window.character", cat: 4, title: "外観: キャラクターを表示", desc: "右下のキャラクターの表示 / 非表示。", ctl: Ctl::Check, value: s.window.character.to_string() },
            SettingDef { key: "window.character_opacity", cat: 4, title: "外観: キャラクターの濃さ (ファイルを開いているとき)", desc: "タブでファイルを開いているときの、右下のキャラクターの濃さ。文字が読みやすいよう、薄めが初期値。", ctl: Ctl::Drop(pct_opts(&[0, 3, 5, 8, 11, 15, 20, 30, 50], (s.window.character_opacity * 100.0).round() as i32)), value: ((s.window.character_opacity * 100.0).round() as i32).to_string() },
            SettingDef { key: "window.character_opacity_start", cat: 4, title: "外観: キャラクターの濃さ (スタート画面)", desc: "ファイルを何も開いていないスタート画面での、キャラクターの濃さ。", ctl: Ctl::Drop(pct_opts(&[0, 20, 35, 55, 70, 85, 100], (s.window.character_opacity_start * 100.0).round() as i32)), value: ((s.window.character_opacity_start * 100.0).round() as i32).to_string() },
        ];
v.push(SettingDef { key: "pkg.js_tool", cat: 5, title: "言語パッケージ: JavaScript の管理ツール", desc: "", ctl: Ctl::Drop(opts(&[("自動 (入っているものを使う)", "auto"), ("bun", "bun"), ("npm", "npm")])), value: s.packages.js_tool.clone() });
        // ターミナル: 使えるシェルの一覧 (この PC で見つかったものだけ)
        let mut shells = vec![("自動 (おすすめ)".to_string(), "auto".to_string())];
        for sh in &self.shells {
            shells.push((sh.name.to_string(), sh.id.to_string()));
        }
        {
            let mut langs: Vec<(String, String)> = vec![("auto".to_string(), tr("自動").to_string())];
            langs.extend(ke_core::i18n::LANGS.iter().map(|l| (l.code().to_string(), l.native_name().to_string())));
            v.push(SettingDef { key: "language", cat: 4, title: "表示言語", desc: "メニューや画面の言語。「自動」は Windows の表示言語に合わせます。", ctl: Ctl::Drop(langs.into_iter().map(|(a, b)| (b, a)).collect()), value: s.language.clone() });
        }
        v.push(SettingDef { key: "chat.permission", cat: 4, title: "チャット: エージェントに任せる範囲", desc: "Claude Code / Gemini / Codex に、どこまで確認なしでやらせるか。「すべて」は、コマンドの実行も確認なしになります。", ctl: Ctl::Drop(opts(&[("ファイルの編集まで (確認なし)", "edit"), ("すべて (コマンド実行も確認なし)", "full")])), value: s.chat.permission.clone() });
        v.push(SettingDef { key: "discord.enabled", cat: 4, title: "Discord: アクティビティを表示", desc: "今開いているファイル名とフォルダー名を、Discord のアクティビティに出す (右上のボタンでも切り替え)。Discord アプリが起動しているときだけ動きます。", ctl: Ctl::Check, value: s.discord.enabled.to_string() });
        v.push(SettingDef { key: "terminal.shell", cat: 6, title: "ターミナル: シェル", desc: "ターミナルで起動するシェル。変更は、次に起動するターミナルから反映されます。", ctl: Ctl::Drop(shells), value: s.terminal.shell.clone() });
        v.push(SettingDef { key: "terminal.restart", cat: 6, title: "ターミナル: 新しいターミナル", desc: "設定のシェルで、新しいターミナルを開きます。", ctl: Ctl::Action("新しいターミナルを開く"), value: String::new() });
        for p in ke_lsp::pkg::PACKAGES {
            v.push(SettingDef { key: p.id, cat: 5, title: p.name, desc: p.desc, ctl: Ctl::Pkg(p.id), value: String::new() });
        }
        // 表示言語は、見つけやすいよう先頭に置く
        if let Some(i) = v.iter().position(|d| d.key == "language") {
            let d = v.remove(i);
            v.insert(0, d);
        }
        v
    }

    /// 設定を 1 つ変える
    fn apply_setting(&mut self, key: &str, value: &str, window: &mut Window, cx: &mut Context<Self>) {
        let v = value.to_string();
        match key {
            "theme.mode" => self.update_settings(|s| s.theme.mode = v, cx),
            "theme.accent" => self.update_settings(
                |s| match v.strip_prefix("custom:") {
                    Some(name) => {
                        s.theme.accent = "custom".into();
                        s.theme.custom = name.to_string();
                    }
                    None => s.theme.accent = v,
                },
                cx,
            ),
            "editor.font_size" => self.update_settings(|s| s.editor.font_size = v.parse().unwrap_or(14.0), cx),
            "editor.tab_size" => self.update_settings(|s| s.editor.tab_size = v.parse().unwrap_or(4), cx),
            "editor.minimap" => self.update_settings(|s| s.editor.minimap = v == "true", cx),
            "editor.insert_spaces" => self.update_settings(|s| s.editor.insert_spaces = v == "true", cx),
            "files.auto_save" => self.update_settings(
                |s| {
                    if v == "off" {
                        s.files.auto_save = "off".into();
                    } else {
                        s.files.auto_save = "delay".into();
                        s.files.auto_save_delay_ms = v.parse().unwrap_or(1000);
                    }
                },
                cx,
            ),
            "window.character" => self.update_settings(|s| s.window.character = v == "true", cx),
            "window.character_opacity_start" => self.update_settings(|s| s.window.character_opacity_start = v.parse::<f32>().unwrap_or(55.0) / 100.0, cx),
            "window.character_opacity" => self.update_settings(|s| s.window.character_opacity = v.parse::<f32>().unwrap_or(11.0) / 100.0, cx),
            "language" => self.update_settings(|s| s.language = v, cx),
            "chat.permission" => self.update_settings(|s| s.chat.permission = v, cx),
            "discord.enabled" => self.update_settings(|s| s.discord.enabled = v == "true", cx),
            "terminal.shell" => self.update_settings(|s| s.terminal.shell = v, cx),
            "terminal.restart" => {
                self.new_terminal(cx);
                self.settings_open = false;
                self.show_panel(panel::PanelMode::Terminal, window, cx);
            }
            "pkg.js_tool" => self.update_settings(|s| s.packages.js_tool = v, cx),
            "theme.folder" => self.open_in_explorer(ke_core::paths::themes_dir(), cx),
            "file.config" => self.open_config_file(ke_core::paths::config_file(), None, window, cx),
            "file.keys" => self.open_config_file(ke_core::paths::keybindings_file(), Some("[\n]\n"), window, cx),
            _ => {}
        }
        self.dd = None;
        cx.notify();
    }

    pub(crate) fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings_open = true;
        self.refresh_pkg_system();
        self.dd = None;
        let fh = self.settings_search.read(cx).focus.clone();
        window.focus(&fh, cx);
        cx.notify();
    }

    /// 検索欄のイベント (Esc で、開いているドロップダウン → モーダルの順に閉じる)
    pub(crate) fn on_settings_search(&mut self, ev: &FieldEvent, window: &mut Window, cx: &mut Context<Self>) {
        match ev {
            FieldEvent::Escape => {
                if self.dd.is_some() {
                    self.dd = None;
                    cx.notify();
                } else {
                    self.close_settings(window, cx);
                }
            }
            FieldEvent::Changed => cx.notify(),
            _ => {}
        }
    }

    pub(crate) fn settings_modal(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        if !self.settings_open {
            return None;
        }
        let query = self.settings_search.read(cx).text.trim().to_lowercase();
        let cats = [tr("よく使う"), tr("テーマ"), tr("エディタ"), tr("ファイル"), tr("外観"), tr("言語パッケージ"), tr("ターミナル")];
        let defs = self.setting_defs();
        let shown: Vec<&SettingDef> = defs.iter().filter(|d| if query.is_empty() { self.settings_cat == 0 || d.cat == self.settings_cat } else { d.title.to_lowercase().contains(&query) || d.desc.to_lowercase().contains(&query) }).collect();
        // 左のカテゴリ
        let mut nav = div().w(px(190.0)).flex_none().flex().flex_col().gap_1().pt_2();
        for (i, name) in cats.iter().enumerate() {
            let on = query.is_empty() && self.settings_cat == i;
            nav = nav.child(
                div()
                    .id(("scat", i))
                    .px_3()
                    .h(px(28.0))
                    .flex()
                    .items_center()
                    .rounded_sm()
                    .cursor_pointer()
                    .text_size(px(13.0))
                    .text_color(rgb(if on { c_text() } else { c_muted() }))
                    .bg(rgb(if on { c_accent_dim() } else { c_surface() }))
                    .hover(|s| s.bg(rgb(c_border())))
                    .child(name.to_string())
                    .on_click(cx.listener(move |this, _, _w, cx| {
                        this.settings_cat = i;
                        this.dd = None;
                        this.settings_search.update(cx, |f, cx| f.set_text("", cx));
                        cx.notify();
                    })),
            );
        }
        // 右の項目
        let mut list = div().id("settings-scroll").flex_1().min_w_0().overflow_y_scroll().pl_6().pr_4().pb_6().flex().flex_col().gap_5();
        list = list.child(div().text_size(px(22.0)).child(if query.is_empty() { cats[self.settings_cat].to_string() } else { "検索結果".to_string() }));
        // 言語パッケージは、カードのグリッドで並べる
        let mut grid = div().flex().flex_wrap().gap_4();
        let mut grid_n = 0;
        for d in &shown {
            if let Ctl::Pkg(id) = &d.ctl {
                grid = grid.child(self.pkg_card(d, id, cx));
                grid_n += 1;
                continue;
            }
            let key = d.key;
            let control: AnyElement = match &d.ctl {
                Ctl::Check => {
                    let on = d.value == "true";
                    let next = (!on).to_string();
                    div()
                        .id(SharedString::from(format!("sck-{key}")))
                        .w(px(22.0))
                        .h(px(22.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_sm()
                        .cursor_pointer()
                        .border_1()
                        .border_color(rgb(if on { c_accent() } else { c_border() }))
                        .bg(rgb(if on { c_accent() } else { c_bg() }))
                        .text_color(rgb(c_bg()))
                        .text_size(px(14.0))
                        .child(if on { "✓" } else { "" })
                        .on_click(cx.listener(move |this, _, w, cx| this.apply_setting(key, &next, w, cx)))
                        .into_any_element()
                }
                Ctl::Pkg(id) => self.pkg_control(id, cx),
                Ctl::Action(label) => self.sbtn(SharedString::from(format!("sac-{key}")), label, false, move |t, w, cx| t.apply_setting(key, "", w, cx), cx).w(px(220.0)).into_any_element(),
                Ctl::Drop(options) => {
                    let label = options.iter().find(|(_, v)| *v == d.value).map(|(l, _)| l.clone()).unwrap_or_else(|| d.value.clone());
                    let open = self.dd == Some(key);
                    let mut wrap = div().relative().w(px(280.0)).child(
                        div()
                            .id(SharedString::from(format!("sdd-{key}")))
                            .h(px(32.0))
                            .px_3()
                            .flex()
                            .items_center()
                            .justify_between()
                            .rounded_sm()
                            .cursor_pointer()
                            .border_1()
                            .border_color(rgb(if open { c_accent() } else { c_border() }))
                            .bg(rgb(c_bg()))
                            .text_size(px(13.0))
                            .hover(|s| s.border_color(rgb(c_accent())))
                            .child(label)
                            .child(icon("chevron-down", 16.0, c_muted()))
                            .on_click(cx.listener(move |this, _, _w, cx| {
                                this.dd = if this.dd == Some(key) { None } else { Some(key) };
                                cx.notify();
                            })),
                    );
                    if open {
                        let mut pop = div()
                            .absolute()
                            .top(px(36.0))
                            .left_0()
                            .w(px(280.0))
                            .max_h(px(260.0))
                            .id(SharedString::from(format!("sddp-{key}")))
                            .overflow_y_scroll()
                            .py_1()
                            .rounded_md()
                            .bg(popup_bg_strong())
                            .border_1()
                            .border_color(rgb(c_border()))
                            .shadow_lg()
                            .block_mouse_except_scroll()
                            .text_size(px(13.0));
                        for (j, (l, v)) in options.iter().enumerate() {
                            let (v2, on) = (v.clone(), *v == d.value);
                            pop = pop.child(
                                div()
                                    .id(("sddo", j))
                                    .h(px(28.0))
                                    .px_3()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .cursor_pointer()
                                    .text_color(rgb(if on { c_accent() } else { c_text() }))
                                    .hover(|s| s.bg(rgb(c_border())))
                                    .child(l.clone())
                                    .child(if on { "✓" } else { "" })
                                    .on_click(cx.listener(move |this, _, w, cx| this.apply_setting(key, &v2, w, cx))),
                            );
                        }
                        wrap = wrap.child(deferred(pop).with_priority(10));
                    }
                    wrap.into_any_element()
                }
            };
            let row = div().flex().flex_col().gap_1().child(div().text_size(px(13.0)).child(d.title.to_string())).children((!d.desc.is_empty()).then(|| div().text_size(px(12.0)).text_color(rgb(c_muted())).child(d.desc.to_string()))).child(div().mt_1().child(control));
            list = list.child(row);
        }
        if grid_n > 0 {
            list = list.child(grid);
        }
        if shown.is_empty() {
            list = list.child(div().text_color(rgb(c_muted())).child("該当する設定がありません"));
        }
        let mut errs = div().flex().flex_col();
        for e in &self.prefs.errors {
            errs = errs.child(div().text_color(rgb(0xff6b6b)).text_size(px(12.0)).child(e.clone()));
        }
        // 全体: 暗い背景 (外をクリックで閉じる) と、中央のカード (兄弟にして、カード内のクリックを奪わない)
        Some(
            div()
                .absolute()
                .size_full()
                .child(
                    div().absolute().size_full().block_mouse_except_scroll().bg(rgba(0x00000099)).on_mouse_down(MouseButton::Left, cx.listener(|this, _, w, cx| this.close_settings(w, cx))),
                )
                .child(
                    div().absolute().size_full().flex().items_center().justify_center().child(
                        div()
                            .w(relative(0.84))
                            .max_w(px(1040.0))
                            .h(relative(0.86))
                            .flex()
                            .flex_col()
                            .relative()
                            .rounded_lg()
                            .bg(popup_bg())
                            .border_1()
                            .border_color(rgb(c_border()))
                            .shadow_lg()
                            .overflow_hidden()
                            .block_mouse_except_scroll()
                            .child(
                                // タイトルバー
                                div()
                                    .h(px(40.0))
                                    .flex_none()
                                    .px_4()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .border_b_1()
                                    .border_color(rgb(c_border()))
                                    .child(icon("settings", 16.0, c_muted()))
                                    .child(div().text_size(px(13.0)).child("設定"))
                                    .child(
                                        div()
                                            .id("settings-close")
                                            .ml_auto()
                                            .w(px(26.0))
                                            .h(px(26.0))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .rounded_sm()
                                            .cursor_pointer()
                                            .hover(|s| s.bg(rgb(c_border())))
                                            .child(icon("x", 16.0, c_text()))
                                            .on_click(cx.listener(|this, _, w, cx| this.close_settings(w, cx))),
                                    ),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_h_0()
                                    .px_5()
                                    .pt_3()
                                    .flex()
                                    .flex_col()
                                    .gap_2()
                                    .child(div().h(px(34.0)).px_3().flex().items_center().gap_2().rounded_sm().bg(rgb(c_bg())).border_1().border_color(rgb(c_border())).child(icon("search", 16.0, c_muted())).child(div().flex_1().h_full().child(self.settings_search.clone())))
                                    .child(errs)
                                    .child(div().flex_1().min_h_0().flex().child(nav).child(div().w(px(1.0)).flex_none().bg(rgb(c_border())).my_2()).child(list)),
                            )
                            // ドロップダウンの外をクリックしたら、ドロップダウンだけ閉じる
                            .children(self.dd.is_some().then(|| div().absolute().size_full().block_mouse_except_scroll().on_mouse_down(MouseButton::Left, cx.listener(|this, _, _w, cx| {
                                this.dd = None;
                                cx.notify();
                            }))))
                    ),
                ),
        )
    }

    pub(crate) fn close_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings_open = false;
        self.focus_editor(window, cx);
        cx.notify();
    }

    /// 設定ファイルを (無ければ既定の内容で作って) タブで開く
    pub(crate) fn open_config_file(&mut self, path: PathBuf, template: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        if !path.exists() {
            if let Some(d) = path.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            let body = match template {
                Some(t) => t.to_string(),
                None => self.prefs.settings.to_toml(),
            };
            let _ = std::fs::write(&path, body);
        }
        self.settings_open = false;
        self.open_file(path, window, cx);
    }

    pub(crate) fn open_in_explorer(&mut self, dir: PathBuf, _cx: &mut Context<Self>) {
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::process::Command::new("explorer").arg(&dir).spawn();
    }
}

pub enum Ctl {
    Drop(Vec<(String, String)>),
    Check,
    Action(&'static str),
    /// 言語パッケージ (言語サーバー) のインストール / 削除
    Pkg(&'static str),
}

pub struct SettingDef {
    pub key: &'static str,
    /// 1 = テーマ、2 = エディタ、3 = ファイル、4 = 外観
    pub cat: usize,
    pub title: &'static str,
    pub desc: &'static str,
    pub ctl: Ctl,
    pub value: String,
}

impl Shell {
    /// ステータスバーの文字コードを押したときの一覧 (保存時の文字コードを選ぶ)
    pub(crate) fn enc_menu_el(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        if !self.enc_menu {
            return None;
        }
        let editor = self.tabs.get(self.active)?.editor.clone();
        let cur = editor.read(cx).buf.enc;
        let mut list = div()
            .absolute()
            .bottom(px(28.0))
            .right(px(86.0))
            .w(px(180.0))
            .py_1()
            .rounded_md()
            .bg(popup_bg_strong())
            .border_1()
            .border_color(rgb(c_border()))
            .shadow_lg()
            .block_mouse_except_scroll()
            .text_size(px(12.0));
        list = list.child(div().px_3().h(px(22.0)).flex().items_center().text_color(rgb(c_muted())).child("保存時の文字コード"));
        for (i, enc) in ke_text::encoding_choices().into_iter().enumerate() {
            let ed = editor.clone();
            let on = enc == cur;
            list = list.child(
                div()
                    .id(("enc-opt", i))
                    .h(px(26.0))
                    .px_3()
                    .flex()
                    .items_center()
                    .justify_between()
                    .cursor_pointer()
                    .text_color(rgb(if on { c_accent() } else { c_text() }))
                    .hover(|s| s.bg(rgb(c_border())))
                    .child(enc.label())
                    .child(if on { "✓" } else { "" })
                    .on_click(cx.listener(move |this, _, _w, cx| {
                        ed.update(cx, |e, cx| {
                            e.buf.set_encoding(enc);
                            cx.notify();
                        });
                        this.enc_menu = false;
                        cx.notify();
                    })),
            );
        }
        Some(
            div()
                .absolute()
                .size_full()
                .child(div().absolute().size_full().block_mouse_except_scroll().on_mouse_down(MouseButton::Left, cx.listener(|this, _, _w, cx| {
                    this.enc_menu = false;
                    cx.notify();
                })))
                .child(list),
        )
    }
}

/// パーセントの選択肢。今の値が候補に無くても (古い設定ファイルなど)、「N%」として選択肢に入れる
fn pct_opts(presets: &[i32], current: i32) -> Vec<(String, String)> {
    let mut v: Vec<i32> = presets.to_vec();
    if !v.contains(&current) {
        v.push(current);
        v.sort();
    }
    v.into_iter().map(|n| (format!("{n}%"), n.to_string())).collect()
}

pub enum PkgMsg {
    Progress(String),
    Done(String, Result<PathBuf, String>),
}

impl Shell {
    /// 言語パッケージの行 (状態の表示と、インストール / 削除のボタン)
    fn pkg_control(&self, id: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let busy_here = self.pkg_busy.as_ref().filter(|(b, _)| b == id).map(|(_, m)| m.clone());
        let installed = ke_lsp::pkg::installed_exe(id);
        let status = if let Some(m) = &busy_here {
            format!("インストール中: {m}")
        } else if let Some(p) = &installed {
            { let _ = p; "インストール済み ✓".to_string() }
        } else if self.pkg_system.get(id).copied().unwrap_or(false) {
            "この PC にあるものを使用中".to_string()
        } else {
            "未インストール".to_string()
        };
        let mut row = div().flex().flex_col().gap_2();
        row = row.child(div().text_size(px(12.0)).text_color(rgb(if installed.is_some() || busy_here.is_some() { c_accent() } else { c_muted() })).child(status));
        if let Some(note) = self.pkg_notes.get(id) {
            let bad = note.starts_with("失敗") || note.contains("見つかりません") || note.contains("接続");
            row = row.child(div().text_size(px(12.0)).text_color(rgb(if bad { 0xff6b6b } else { c_muted() })).child(note.clone()));
        }
        let mut buttons = div().flex().gap_2();
        if self.pkg_busy.is_none() {
            let label = if installed.is_some() { "再インストール" } else { "インストール" };
            buttons = buttons.child(self.sbtn(SharedString::from(format!("pk-in-{id}")), label, false, move |t, _w, cx| t.pkg_install(id, cx), cx).w(px(150.0)));
            if installed.is_some() {
                buttons = buttons.child(self.sbtn(SharedString::from(format!("pk-rm-{id}")), "削除", false, move |t, _w, cx| t.pkg_remove(id, cx), cx).w(px(80.0)));
            }
        }
        row.child(buttons).into_any_element()
    }

    /// この PC に、すでに使える言語サーバーがあるかを調べておく (設定を開いたときと、変更のあと)
    pub(crate) fn refresh_pkg_system(&mut self) {
        self.pkg_system.clear();
        for p in ke_lsp::pkg::PACKAGES {
            // インストールしたものは除いて、PC にあるものだけを見る
            let found = ke_lsp::pkg::find_in_path(p.bin).is_some() || (p.id == "rust-analyzer" && ke_lsp::resolve_server("rust-analyzer", &self.root).map(|e| ke_lsp::pkg::installed_exe("rust-analyzer").as_ref() != Some(&e)).unwrap_or(false));
            self.pkg_system.insert(p.id.to_string(), found);
        }
    }

    pub(crate) fn pkg_install(&mut self, id: &'static str, cx: &mut Context<Self>) {
        if self.pkg_busy.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.pkg_rx = Some(rx);
        self.pkg_busy = Some((id.to_string(), "準備中…".to_string()));
        self.pkg_notes.remove(id);
let js_pref = self.prefs.settings.packages.js_tool.clone();
        std::thread::spawn(move || {
            let t2 = tx.clone();
            let r = ke_lsp::pkg::install(id, &js_pref, &mut |s| {
                let _ = t2.send(PkgMsg::Progress(s.to_string()));
            });
            let _ = tx.send(PkgMsg::Done(id.to_string(), r));
        });
        cx.notify();
    }

    pub(crate) fn pkg_remove(&mut self, id: &'static str, cx: &mut Context<Self>) {
        if self.pkg_busy.is_some() {
            return;
        }
        let note = match ke_lsp::pkg::uninstall(id) {
            Ok(()) => "削除しました".to_string(),
            Err(e) => format!("失敗: {e}"),
        };
        self.pkg_notes.insert(id.to_string(), note);
        if let Some(def) = ke_lsp::pkg::by_id(id) {
            self.lsp_restart(def.server_keys, cx);
        }
        self.refresh_pkg_system();
        cx.notify();
    }

    /// インストールの進み具合を受け取る (100ms ごと)
    pub(crate) fn pkg_poll(&mut self, cx: &mut Context<Self>) {
        let mut msgs = vec![];
        if let Some(rx) = &self.pkg_rx {
            while let Ok(m) = rx.try_recv() {
                msgs.push(m);
            }
        }
        for m in msgs {
            match m {
                PkgMsg::Progress(s) => {
                    if let Some((_, p)) = &mut self.pkg_busy {
                        *p = s;
                    }
                }
                PkgMsg::Done(id, res) => {
                    self.pkg_busy = None;
                    self.pkg_rx = None;
                    match res {
                        Ok(_) => {
                            self.pkg_notes.insert(id.clone(), "インストールしました".to_string());
                            if let Some(def) = ke_lsp::pkg::by_id(&id) {
                                self.lsp_restart(def.server_keys, cx);
                            }
                        }
                        Err(e) => {
                            self.pkg_notes.insert(id, format!("失敗: {e}"));
                        }
                    }
                    self.refresh_pkg_system();
                }
            }
            cx.notify();
        }
    }
}

/// 言語のバッジの文字。公式ロゴに似せないよう、色はテーマに合わせた中立のものにする。
/// どの言語のロゴも使わない (商標・規約の問題を避けるため)
fn pkg_badge(id: &str) -> &'static str {
    match id {
        "rust-analyzer" => "Rs",
        "clangd" => "C++",
        "typescript-language-server" => "TS",
        "pyright" => "Py",
        "gopls" => "Go",
        _ => "?",
    }
}

/// カードに出す、対応する言語の名前
fn pkg_langs(id: &str) -> &'static str {
    match id {
        "rust-analyzer" => "Rust",
        "clangd" => "C · C++",
        "typescript-language-server" => "TypeScript · JavaScript",
        "pyright" => "Python",
        "gopls" => "Go",
        _ => "",
    }
}

impl Shell {
    /// 言語の目印 (ロゴは使わず、短い文字のバッジにする)
    fn pkg_logo(&self, id: &str, size: f32) -> AnyElement {
        let t = pkg_badge(id);
        let (bg, fg) = (c_border(), c_accent());
        div()
            .w(px(size))
            .h(px(size))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded_lg()
            .bg(rgb(bg))
            .text_color(rgb(fg))
            .text_size(px(size * if t.chars().count() > 2 { 0.34 } else { 0.42 }))
            .font_weight(FontWeight::BOLD)
            .child(t)
            .into_any_element()
    }

    fn pkg_card(&self, d: &SettingDef, id: &'static str, cx: &mut Context<Self>) -> AnyElement {
        div()
            .w(px(300.0))
            .min_h(px(214.0))
            .p_4()
            .flex()
            .flex_col()
            .gap_3()
            .rounded_lg()
            .bg(rgb(c_bg()))
            .border_1()
            .border_color(rgb(c_border()))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(self.pkg_logo(id, 48.0))
                    .child(div().flex().flex_col().min_w_0().child(div().text_size(px(14.0)).truncate().child(d.title.to_string())).child(div().text_size(px(11.0)).text_color(rgb(c_muted())).child(pkg_langs(id)))),
            )
            .child(div().text_size(px(12.0)).text_color(rgb(c_muted())).h(px(54.0)).overflow_hidden().child(d.desc.to_string()))
            .child(self.pkg_control(id, cx))
            .into_any_element()
    }
}

/// 自動保存の選択肢: オフ / N 秒後。今の値が候補に無くても、選択肢に入れる
fn autosave_opts(current_ms: u64) -> Vec<(String, String)> {
    let mut ms: Vec<u64> = vec![500, 1000, 2000, 3000, 5000, 10_000, 30_000];
    if !ms.contains(&current_ms) {
        ms.push(current_ms);
        ms.sort();
    }
    let mut v = vec![("オフ".to_string(), "off".to_string())];
    for m in ms {
        let label = if m % 1000 == 0 { format!("{} 秒後", m / 1000) } else { format!("{:.1} 秒後", m as f64 / 1000.0) };
        v.push((label, m.to_string()));
    }
    v
}
