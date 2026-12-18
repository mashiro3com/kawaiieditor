//! Windows: 実行ファイルにアイコンと名前を埋め込む (タスクバー、エクスプローラー、Alt+Tab に出る)。
fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../assets/icon.ico");
        res.set("ProductName", "kawaiicodeeditor");
        res.set("FileDescription", "kawaiicodeeditor");
        res.set("InternalName", "kawaiicodeeditor");
        res.set("OriginalFilename", "kawaiicodeeditor.exe");
        if let Err(e) = res.compile() {
            println!("cargo:warning=アイコンを埋め込めません: {e}");
        }
        println!("cargo:rerun-if-changed=../../assets/icon.ico");
    }
}
