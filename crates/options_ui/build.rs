//! Windows: вшить иконку и сведения о продукте в `kdrport-options.exe` (как у оригинального `Options.exe`).
//! На других платформах ничего не делает. Нет `windres` — предупреждение, сборка не падает.

fn main() {
    // Коммит и метка выпуска для строки версии (`options::init_build_version!`).
    build_version::emit();
    println!("cargo:rerun-if-changed=../../assets/icons/kdr.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon("../../assets/icons/kdr.ico")
        .set("ProductName", "KDRPort")
        .set("FileDescription", "KDRPort Options — настройки порта")
        .set("OriginalFilename", "kdrport-options.exe");
    if let Err(error) = res.compile() {
        println!("cargo:warning=иконка не вшита в kdrport-options.exe: {error}");
    }
}
