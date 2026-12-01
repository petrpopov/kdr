# Аудит ключей `system.cfg`: читает ли порт и применяет ли

Проверено по коду порта (все чтения реестра `SystemConfig`/`registry*`, `VideoConfig`, маска скрытого движения, экран настроек), по существующим тестам и новым тестам `crates/kdgame/tests/unit/options_keys_audit.rs`. Каталог ключей и адреса оригинала — [options-keys.md](../../options-keys.md).

**Итог: из 56 ключей оригинала порт читает и применяет 29, остальные 27 не читает.** Из 27: 22 оригинал тоже не применяет или это устаревшее железо 2000-х (по каталогу «исключено» / «ни на что не влияет»), 5 оригинал применяет, а порт нет (см. «Задачи»).

Порт-ключи (`port.*`) — отдельно в конце.

## Таблица

| Ключ | Читает порт | Что меняется | Как проверено | Вердикт |
|---|---|---|---|---|
| `game.anispeed` | да, при загрузке уровня и «вживую» | скорость клипов и шаг тел | `level_live_settings` (сцена), `walking_speed_scales_linearly_with_anispeed` | OK |
| `game.animaquality` | да, при создании сцены | разброс `dt` поворота на месте ±1/(124·q) с (`sub_44AF50`: метка обновления тела `+380` сдвигается на `(r−0.5)/(62·q)`) | `logic::anim_jitter` (5 тестов) + прогон слоя scene/unit | OK (детерминированный разброс на тело, `q ≤ 0` — выключен) |
| `game.camera_speed` | да, один раз при загрузке уровня | скорость камеры | `camera_speed_starts_at_the_static_initializer…`; у оригинала тоже читается один раз (`byte_6F11BA`) | OK |
| `game.cursor_refreshtime` | нет | — | оригинал тоже не читает | не нужен |
| `game.dynamic_lights` | да, при создании декали | декали `dmark`/`blood`: нарастание и спад яркости по `SwitchTime`, без флага — белые и плотные (`sub_414F30`); `splash`: линейный спад всегда | `particles` (4 теста) | OK (проекции декалей на геометрию, `sub_424360`, нет — отдельная задача) |
| `game.environment` | да, при загрузке | эффекты окружения уровня | чтение в `load/stages.rs` | OK |
| `game.helper` | да | Подсказки помощника | доремастер читает перед показом | живой (B3a) |
| `game.hidden_movement.*.move/.shoot` (10) | да, при загрузке и «вживую» | маска показа хода (камера следует за ходом ИИ) | `level_live_settings`, `hidden_turn`, `camera.rs::the_hidden_movement_mask…` | OK (10) |
| `game.mark_exit_zone`, `game.mark_lands` | нет | — | оригинал на уровне их не проверяет; пишутся одним флажком вместе с `mark_wave_front` | не нужны |
| `game.mark_path` | да, при загрузке и «вживую» | слой пути на сетке | `level_live_settings` | OK |
| `game.mark_wave_front` | да, при загрузке и «вживую» | слой волны на сетке | `level_live_settings` | OK |
| `game.marks_on_walls` | да, при построении эффекта | декали `MarkEffect` (следы пуль, взрывов, кровь) не строятся (`sub_41DA60`: без флага `+2269` метка не проецируется) | `the_marks_on_walls_setting_removes_the_decal_systems_only` | OK (вывод по коду, живой замер не делался) |
| `game.mod` | да, `Assets::new` | подключённый мод в `Mods/` | `data/vfs.rs` | OK |
| `game.movies` | да | какие ролики уже показаны | `logic/ui/movies.rs` | OK |
| `game.player`, `game.show_banner`, `game.show_fos` | нет | — | оригинал тоже не читает | не нужны |
| `game.sound.{effects,ambient,music,voices}vol` (4) | да, при старте игры и в экране настроек | громкость групп звука `ISound` (3/5/1/2) | `boot_audio_applies_the_registry_volumes…`, `the_four_volume_records_map_to_the_groups…` | OK (4) |
| `game.type` | да, при расстановке | сложность (число и состав тел) | `game_type_maps_onto_the_four_branches…`, `the_default_populate_path_already_applies…` | OK |
| `system.input.sensitivity` | да, при загрузке и «вживую» | чувствительность мыши | `the_camera_takes_its_motion_from_the_device_scaled_by_the_sensitivity`, `level_live_settings` | OK |
| `system.net.refreshtime` | нет | — | сеть вырезана | не нужен |
| `system.sound.themes` | да | музыка тем уровня (выключается `0`) | `level_music.rs`, тест `level_music` | OK; у оригинала чтение не найдено перекрёстными ссылками |
| `system.sound.type`, `system.sound.update_freq` | нет | — | DirectSound-эпоха | не нужны |
| `system.video.bpp`, `device`, `driver`, `freq`, `triple` | в `VideoConfig` разбираются, но никто не использует | — | поиск использований полей | не нужны (DirectDraw/D3D 7) |
| `system.video.effectsquality` | да, при загрузке | число частиц (`MaxPartNum·q`) | `the_effects_quality_setting_reaches_the_placed_systems` | OK; «вживую» на идущем уровне не применяется (оригинал при старте тоже не применяет) |
| `system.video.gamma` | да, на старте и «вживую» | гамма-кривая экрана | `level_live_settings`, `gamma_ramp_*` | OK |
| `system.video.height`, `system.video.width` | нет | — | `the_legacy_resolution_keys_do_not_move_the_window`: значения не влияют на окно; окно порта — `INITIAL_WINDOW_SIZE` и любой размер, холст меню 800×600 | вводит в заблуждение, но безвреден (см. ниже) |
| `system.video.intel`, `mipmap`, `texquality`, `tl_optimization`, `usecompressing` | нет | — | устаревшее железо | не нужны |
| `system.video.lightmaps` | да, при загрузке | атлас и стадия освещения | `video().lightmaps`, гейт в `load/stages.rs` | OK |
| `system.video.reflection` | да, при сборке уровня | проходы `tcGen reflection` отбрасываются (`sub_4B2E00` кладёт флаг, `sub_4B4CA0` пропускает проход) | `the_reflection_setting_drops_the_tcgen_reflection_stage` | OK (со следующей загрузки уровня) |
| `system.video.shadowquality` | да, при создании прохода теней | `0` — теней нет, `1` — простое пятно `simpleshadow.tga` по габариту меша в базисе света (`sub_451D30`, `sub_451F10`), `2..6` — силуэт `1 << качество` (4…64) | `the_shadow_quality_picks_the_silhouette_edge`, `a_simple_shadow_is_the_light_basis_footprint_with_the_shipped_blob`, кадры людей `people_*_q{0,1,6}.png` | OK |
| `system.video.shadowrate` | да, при загрузке | период перестроения силуэта тени | `update_recomputes_immediately_then_freezes_until_the_shadow_rate_elapses` | OK |
| `system.video.windowed` | да, на старте | окно или полный экран | `window_policy_uses_cli_override_or_system_video_windowed_flag`, новый `a_first_run_without_the_windowed_key…` | OK после исправления (см. ниже) |

## Что нашлось и исправлено

1. **Круг «запуск → выход → запуск» менял режим окна.** Порт без ключа `system.video.windowed` играет в окне ({ОТСТ}), а запись при выходе (`sub_48F120`) кладёт в файл зарегистрированное умолчание оригинала, `0` (полный экран). Второй запуск без единой правки пользователя открывался бы на весь экран. Исправлено: `SystemConfig::pin_port_defaults` закрепляет окно при старте (`shell/app.rs`); явный выбор пользователя не трогается. Тесты: `a_first_run_without_the_windowed_key_stays_windowed_after_the_exit_write` (без правки падает: в файл пишется `"0"`), `an_explicit_fullscreen_choice_survives_the_pin`.
2. **«Разрешение 1024» в `system.cfg`.** Это зарегистрированное умолчание оригинала (1024×768); ни оригинал (`sub_46BCE0` закрепляет 800×600), ни порт ключи `width`/`height` не читают, и окно порта от них не зависит (тест `the_legacy_resolution_keys_do_not_move_the_window`). Они остаются в файле только потому, что запись при выходе пишет все 56 ключей. В Options (`kdrport-options`) они стоят во вкладке «Устаревшее и служебное» (видна только при «Показать все опции») и помечены «устарело, исключено»; обычному пользователю их не показывают. Размер окна порта сейчас не настраивается вовсе.

## Запись и потери ключей

- При выходе игра пишет весь реестр (`SystemConfig::save`, как `sub_4AE740`): ключи оригинала (минус снятые устаревшие) плюс порт-ключи, лексикографически, `\r\n`. Неизвестные игре ключи файла сохраняются при записи (как и у `kdrport-options`); снятые устаревшие ключи при чтении игнорируются и пропадают.
- Если Options и игра открыты одновременно, выигрывает тот, кто пишет позже: игра пишет при выходе. Изменения в Options действуют на следующий запуск.
- Запись при выходе не меняет окно/разрешение (после исправления 1).

## Задачи (не сделано)

Из ключей оригинала не применяются только устаревшие (снятые из файла порта) и один пункт, общий для декалей:

1. Проекция декалей на геометрию уровня (`sub_424360`, до 3000 треугольников): декаль (след, пятно света, простая тень) пока плоский четырёхугольник на земле, на склонах и ступенях возможны расхождения. Нужна и для полного эффекта `game.marks_on_walls`.
2. Частота перестроения теней: оригинал умножает `shadowrate` на `sub_43D260` (в 10 раз для тел с флагами `&3`, 1000 для далёких), порт берёт `shadowrate` как есть для всех.

## Порт-ключи

| Ключ | Читатель | Вердикт |
|---|---|---|
| `port.ui.scale` | `logic/ui/ui_scale.rs` (масштаб интерфейса уровня, курсор `input/cursor.rs`) | OK (по коммиту `bcb89a90` и его тестам) |
| `port.video.scale3d` | `core/config.rs` (`render_scale_percent`) → `level/scene/gpu_scene.rs` (`render_frame`) → `level/gpu/render.rs` (`refresh_targets`) | OK (GPU-тесты `level_render_scale`) |
| `port.menu.blur_background` | `shell/scenes/menu.rs` | OK |
| `port.menu.native_size` | `shell/scenes/menu.rs` (`menu_presentation`) | OK (тест `the_menu_view_follows_the_port_keys_of_system_cfg`) |
| `port.menu.blur_brightness` | `shell/scenes/menu.rs` (`menu_presentation` → `config::blur_brightness`) | OK (тест `the_blur_brightness_slider_reaches_the_menu_view`) |
| `port.loading.blur_background` | `shell/loading_screen/mod.rs` (`loading_presentation`), `level/scene/gpu_scene.rs` (`loading_frame_ui_in`: удержанный кадр на уровне) | OK (тест `the_held_loading_frame_gets_a_blurred_backdrop_only_when_the_key_is_on`) |
| `port.sound.hover_fallback` | `shell/scenes/widget_sounds.rs` (`widget_mouse_sounds`: общий путь меню, окна настроек, видео-меню и экранов уровня) | OK (тест `hover_fallback_plays_the_journal_block_only_for_buttons_without_their_own`) |
| `port.loading.native_size` | `shell/loading_screen/mod.rs` | OK |
| `port.log.enabled` | `core/logging.rs` (в работе у другой задачи) | не проверялся: код ещё не закоммичен |


## Решения владельца 2026-10-08 ({ОТСТ})

- **Сняты 23 ключа оригинала** (устаревшее железо и никем не читаемые): список — `options::catalog::RETIRED_KEYS` / `core::config::RETIRED_KEYS`, в `docs/options-keys.md` раздел «Снятые с поддержки». Читаются без ошибки, при записи пропадают. Среди них `system.video.width`/`height` (то самое «разрешение 1024») и `system.video.windowed`.
- **Окно порта:** `port.window.mode` (0 окно, 1 полный экран без рамки, 2 эксклюзивный), `port.window.width`/`height` (логические точки; в эксклюзивном — пиксели режима монитора), `port.window.maximized`, `port.window.remember_size`. Старое `system.video.windowed` при первом чтении переезжает в `port.window.mode`. Проверено на 13 размерах окна от 800×600 до 7680×4320 (клики, поле зрения, холст меню, автомасштаб интерфейса).
- **Игра при выходе не теряет чужие ключи** файла (кроме снятых).
- **Находка:** `game.dynamic_lights` в порте УЖЕ читается: `particles/factory.rs` при создании декали `MarkEffect` кладёт его в `MarkSystem` (у оригинала `sub_414F30` перепроецирует и перекрашивает вершины декалей `dmark`/`blood` только при включённом флаге). Источников света в смысле ламп у оригинала нет; запись «в порте нет динамических источников» в каталоге устарела — проверяет другая задача.
