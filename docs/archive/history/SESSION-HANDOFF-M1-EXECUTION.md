# kdgame Milestone 1 — handoff продолжения выполнения (сессия 2026-07-24, вечер)

> Историческая заметка. План и спецификация доступны в [архиве](../../archive.tar.xz), в каталогах `archive/superpowers/plans/` и `archive/superpowers/specs/`.

> **Что это:** мид-экзекьюшн handoff. План М1 выполнен до середины Task 7.1 **inline**
> (НЕ subagent-driven — пользователь так попросил). Продолжать отсюда БЕЗ ре-планирования:
> открыть план и идти по задачам, ставя галочки. Не перезатирает `HANDOFF.md` (общий статус)
> и [NEXT-SESSION-KICKOFF.md](NEXT-SESSION-KICKOFF.md) (стартовый кикофф, уже отработал).

## Координаты
- **Ветка:** `feat/kdgame` (не мерджена, не пушена). База main = `bdb9d9e`.
- **План:** `docs/superpowers/plans/2026-07-24-kdgame-boot-menu-milestone.md` (8 фаз / 18 задач, полный код в плане).
- **Спека:** `docs/superpowers/specs/2026-07-24-kdgame-boot-menu-milestone-design.md`.
- **Скилл-флоу:** `superpowers:executing-plans` (inline). TDD: тест → красный → код → зелёный → commit.
- **Игра:** `$KDR_GAME_DIR` (запуск: `KDR_GAME_DIR=<игра> cargo run -p kdr-game`).

## ⚠️ Окружение (грабли, уже решены — просто делай так)
- `cargo` НЕ в PATH шелла: каждый Bash-вызов начинай с `export PATH="$HOME/.cargo/bin:$PATH"`.
- Homebrew `ffmpeg` СЛОМАН (dylib x265). Рабочий: **`/opt/ffmpeg/ffmpeg`** (статический 7.0.2) —
  для транскода: `export PATH="/opt/ffmpeg:$PATH"`. (Транскод уже выполнен, повторять не надо.)
- Warning `block v0.1.6 future-incompat` — предсуществующий (objc-стек winit), игнорировать.
- `cat`/head по одиночным файлам иногда глючит через rtk-хук — использовать Read tool.

## Сделано (коммиты этой сессии, все на feat/kdgame)
| Task | Что | Commit |
|------|-----|--------|
| 0.1+0.2 | скелеты `crates/kdgame` (lib, core/shell модули) + `crates/video` + `skin_ui::scene` (FrameSource/UiEvent/SceneCmd/SceneCtx/Scene) | `b8a9ed3` |
| 1.1 | `core::cli` LaunchOptions (7 тестов) | `95058e7` |
| 2.1 | `core::config` SystemConfig/VideoConfig (4 теста) | `307d56d` |
| 3.1 | `core::menu` TSV Screen/Widget парсер (4 теста) | `a9d80d1` |
| 4.1 | `core::boot` BootPlan/MenuAction/next_menu (6 тестов; clippy clean) | `5672a6b` |
| 5.1 | `skin_ui::window` extract `create_gfx()` (рефактор; startup смок из каталога игры — окно живёт) | `04014d0` |
| 5.2 | `skin_ui::window` `run_scenes()` + `SceneDriver` + `present_canvas()` | `2d87599` |
| 6.1 | `tools/transcode_videos.sh` + **транскод ВЫПОЛНЕН** (.h264/.ogg/.fps лежат на T7 рядом с .bik) | `6e8bf5a` |
| 6.2 | `video::Openh264Source` (3 теста, реальный декод; clippy clean) | `def558f` |

Итого тестов: kdgame 21, video 3, skin_ui — свои 20 + новый widget-тест (см. ниже).

## Отклонения от плана (НЕ баги — осознанные решения, уже в коде)
1. **Транскод**: `-profile:v baseline` обязателен — openh264-декодер дропает B-кадры
   (изначально декодировалось 18 кадров из 181). Плюс `pad=ceil(iw/2)*2:ceil(ih/2)*2`
   (bink1 = 95×52, libx264 отвергает нечётные размеры). Транскодятся ВСЕ `binks-kdr/*.bik`
   (вкл. sign, heartbeat0), не только 5 из плана.
2. **FPS**: план предполагал константу 15fps — реально клипы 10..30 fps. Скрипт пишет
   sidecar `<clip>.fps` (ffprobe), `Openh264Source::open` его читает (дефолт 15).
3. **NAL-сплиттер**: свой `annexb.rs` из плана НЕ нужен — используется `openh264::nal_units()`.
   `dimensions()` берётся через трейт `openh264::formats::YUVSource` (импорт обязателен).
4. **`looping(bool)`** builder добавлен в `Openh264Source` (в плане не было) — без него
   меню-декорации замёрзнут после первого прохода. Для декораций: `.looping(true)`.
   В `decode_next` стоит guard от бесконечного цикла (максимум один wrap за вызов).
5. **`video/Cargo.toml`**: symphonia = workspace (ogg/vorbis), БЕЗ isomp4/aac фич —
   формат = Annex-B `.h264` + `.ogg` (решение из Phase 6 плана).
6. Звук фильмов (.ogg дорожки) ещё НИГДЕ не подключён — см. план Phase 7/риски
   (роутить через muffle/cpal при wiring, или зафиксировать в KNOWN_DIVERGENCES как follow-up).

## ►► ТЕКУЩАЯ ТОЧКА: Task 7.1 (skin_ui::VideoWidget) — код написан, НЕ проверен/закоммичен
Uncommitted: `crates/skin_ui/src/scene.rs` (реализация `VideoWidget` + тест `widget_tests`
уже вписаны в файл), `Cargo.lock` (openh264 и пр. — коммитить вместе с 7.1).

**Первая команда следующей сессии:**
```bash
export PATH="$HOME/.cargo/bin:$PATH"
cargo fmt -p skin_ui && cargo test -p skin_ui widget_tests::   # ожидание: 1 passed
git add crates/skin_ui/src/scene.rs Cargo.lock
git commit -m "feat(skin_ui): VideoWidget — region-bound FrameSource compositor"
```

## Осталось (по плану, порядок строгий)
- **7.2** `shell::instance` — fs2 lock (код в плане; тривиально).
- **7.3** `shell::scenes` — `Assets` (пути: screen_file/asset/film/clip). ⚠️ `clip()` в плане
  мапит `.bik`→`.h264` — оставить как есть, sidecar `.fps` подхватится сам.
- **7.4** `FilmScene` (очередь роликов, скип по клику/клавише). Тесту нужен `make_menu_stub()` —
  завести `EmptyScene`.
- **7.5** `MenuScene` — ⚠️ заменить `cursor_x()/cursor_y()` плейсхолдеры плана на трекинг
  `self.mouse` (в плане прямо сказано); видео-декорации создавать c `.looping(true)`;
  сверить имена API `skin_ui::widget::Hotspot/HotspotImages/HotspotSounds/Rect` и
  `skin_ui::tga::load` с реальными сигнатурами (план их предполагал, не проверял).
- **7.6** `shell::app::run` + `crates/game` → `kdgame::run()` (бинарь `kdr`, пакет `kdr-game` —
  проверить фактическое имя пакета в `crates/game/Cargo.toml`!). Manual smoke на маке юзера.
- **8.1** golden-тесты: menu_golden/config_golden/build_smoke (реальные данные, env-gated).
  ⚠️ Перед menu_golden ПРОВЕРИТЬ реальный `MainMenu.txt`
  (`Data_unpacked/kdr_scripts/Scripts/interface/`) — имена колонок/кнопок план предполагал.
- **8.2** oracle-артефакты: visual_gate.rs (deferred) + portmap.json + KNOWN_DIVERGENCES.md
  (сюда пункты 1–6 из «отклонений» выше!) + CAPTURE.md.
- **8.3** README + `cargo test --workspace` + fmt/clippy + HANDOFF.md/docs/current.md +
  `superpowers:finishing-a-development-branch`.

## Тест-команды (быстрая проверка что ничего не сломано)
```bash
export PATH="$HOME/.cargo/bin:$PATH"
cargo test -p kdgame -p video -p skin_ui        # ядро М1
cargo clippy -p kdgame -p video --all-targets -- -D warnings
```
