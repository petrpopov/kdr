# Иконки порта

Знак KDRPort (кольцо с точкой), отрендеренный из вектора в размеры `16…1024` px.

- `kdr.ico` (`16…256`) встраивается в Windows-бинари (`build.rs`).
- `.icns` для macOS `.app` собирается из PNG при упаковке (`tools/make_macos_app.sh`, `sips` + `iconutil`).
- PNG (`kdr-*.png`) используются для окон winit/egui и пакета Linux (`packaging/linux/`).
