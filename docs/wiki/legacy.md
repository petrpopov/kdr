# Служебное и устаревшее

[К оглавлению справки](README.md)

Служебные ключи: обычно их не правят руками.

### game.mod

**Модификация** · редкая настройка (в окне видна при «Показать все опции»)

Папка выбранной модификации внутри `Mods/`. Пусто — играется обычная игра.

- **Значения:** строка
- **Умолчание:** пусто
- **Когда подействует:** после перезапуска игры. Выбирается на вкладке «Модификации» окна kdrport-options.
- **Где менять:** окно `kdrport-options` и файл `kdrport_config/system.cfg`
- **Есть в оригинале:** да, ключ есть в оригинале, порт его применяет

### game.movies

**Просмотренные ролики (маска)** · редкая настройка (в окне видна при «Показать все опции»)

Запоминает, какие ролики вы уже видели, чтобы в меню «Ролики» открывались только они. Это набор битов: каждый ролик — свой бит.

- **Значения:** целое число, не меньше 0
- **Умолчание:** 0
- **Когда подействует:** сразу. Служебный ключ, руками не правится.
- **Где менять:** окно `kdrport-options` и файл `kdrport_config/system.cfg`; консоль игры в режиме разработчика: `set <ключ> <значение>`
- **Есть в оригинале:** да, ключ есть в оригинале, порт его применяет

## Снятые с поддержки ключи оригинала

Устаревшее железо 2000-х (DirectDraw/Direct3D 7, тройная буферизация, сжатие текстур, звуковой драйвер, сеть) и ключи, которых не читает даже оригинал. Порт их не использует: при чтении файла они игнорируются, при записи пропадают.

- `game.cursor_refreshtime`
- `game.mark_exit_zone`
- `game.mark_lands`
- `game.player`
- `game.show_banner`
- `game.show_fos`
- `system.net.refreshtime`
- `system.sound.type`
- `system.sound.update_freq`
- `system.video.bpp`
- `system.video.device`
- `system.video.driver`
- `system.video.freq`
- `system.video.intel`
- `system.video.mipmap`
- `system.video.texquality`
- `system.video.tl_optimization`
- `system.video.triple`
- `system.video.usecompressing`
- `system.video.width`
- `system.video.height`
- `system.video.windowed`
