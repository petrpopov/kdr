# Служебное и устаревшее

[К оглавлению справки](README.md)

Служебные ключи: обычно их не правят руками.

### game.mod

**Модификация**

Папка модификации в `Mods/`. Пусто — обычная игра.

- **Значения:** строка
- **Умолчание:** пусто
- **Требует перезапуска игры:** да

### game.movies

**Просмотренные ролики (маска)**

Служебное: какие ролики уже просмотрены.

- **Значения:** целое число, не меньше 0
- **Умолчание:** 0
- **Требует перезапуска игры:** нет

### port.overlay.fps_shown

**Счётчик кадров показан**

Служебное: переключается клавишей «Счётчик кадров».

- **Значения:** 0 — выключено, 1 — включено
- **Умолчание:** выключено (0)
- **Требует перезапуска игры:** нет

### port.overlay.stats_shown

**Статистика игры показана**

Служебное: переключается клавишей «Статистика игры».

- **Значения:** 0 — выключено, 1 — включено
- **Умолчание:** выключено (0)
- **Требует перезапуска игры:** нет

## Снятые с поддержки ключи оригинала

Ключи устаревшего железа и ключи, которые ни на что не влияют: при чтении файла игнорируются, при записи пропадают.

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
