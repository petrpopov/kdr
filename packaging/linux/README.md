# Linux: ярлыки

Без установщика. Вручную: бинари `kdr` и `kdr-options` — в `PATH`; `kdr.desktop` и `kdr-options.desktop` —
в `~/.local/share/applications/`; `kdr.png` — в `~/.local/share/icons/hicolor/256x256/apps/kdr.png`
(`gtk-update-icon-cache` по желанию). Иконка — «синий кристалл» оригинала (`assets/icons/README.md`).
`StartupWMClass` должен совпадать с app_id окна (winit/eframe берут имя бинаря).
