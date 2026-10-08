//! Windows: вшить иконку и сведения о продукте в `kdr-options.exe` (как у оригинального `Options.exe`).
//! На других платформах ничего не делает. Нет `windres` — предупреждение, сборка не падает.

fn main() {
    println!("cargo:rerun-if-changed=../../assets/icons/kdr.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon("../../assets/icons/kdr.ico")
        .set("ProductName", "Код Доступа: Рай")
        .set("FileDescription", "Настройки порта KDR (Options)")
        .set("OriginalFilename", "kdr-options.exe");
    if let Err(error) = res.compile() {
        println!("cargo:warning=иконка не вшита в kdr-options.exe: {error}");
    }
}
