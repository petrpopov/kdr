# Linux: ярлыки

Без установщика. Вручную: добавьте в `PATH` всю распакованную папку `KDRPort` (оставьте `kdrport_update` рядом с программами); `kdrport.desktop` и
`kdrport-options.desktop` — в `~/.local/share/applications/`; `kdrport.png` — в
`~/.local/share/icons/hicolor/256x256/apps/kdrport.png` (`gtk-update-icon-cache` по желанию).
Иконка — «синий кристалл» оригинала (`assets/icons/README.md`).
`StartupWMClass` должен совпадать с app_id окна (winit/eframe берут имя бинаря).
Окно выбора папки игры использует системный диалог через xdg-desktop-portal (на обычном рабочем
столе он есть; без него кнопка «Выбрать…» ничего не покажет).
