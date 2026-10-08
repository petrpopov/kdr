# Иконки порта

Источник: ресурс `RT_GROUP_ICON`/`RT_ICON` из оригинальных `kdgame.exe`, `Options.exe`, `StartUp.exe`
(`ParadiseCrackedRemaster`). Во всех трёх одно и то же изображение 64×64 RGBA — «синий кристалл»;
пиксельно совпадает с `crates/startup/assets/icon.png`. Оригинал: `original-64.png`.

Остальное — производные: 16/32/48 — уменьшение (Lanczos), 128/256/512 — **увеличение** (Lanczos),
потому что в оригинале иконки крупнее 64 нет. `kdr.ico` (16…256) встраивается в Windows-бинари
(`build.rs`), `kdr.icns` — для macOS `.app` (`tools/make_macos_app.sh`), PNG — окна winit/egui
и Linux (`packaging/linux/`). Для более чёткой иконки на больших размерах нужен заранее
увеличенный (нейросетью) вариант — заменить `kdr-*.png`, `kdr.ico`, `kdr.icns`.
