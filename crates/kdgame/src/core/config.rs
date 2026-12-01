//! Реестр настроек движка с точечными ключами и наложение `system.cfg`.
//!
//! # Умолчания — реестр, НЕ файл
//!
//! `sub_4908A0` (`0x4908A0`) регистрирует **56 ключей с умолчаниями** (`sub_48FC80(key, int)`,
//! `sub_48FFC0(key, float)`, `sub_48F920(key, str)`), `system.cfg` накладывается сверху; читатели
//! спрашивают по ключу (`sub_48F550`), отсутствующий ключ даёт ЗАРЕГИСТРИРОВАННОЕ умолчание. Без
//! `system.cfg` (как игра поставляется) все ключи — умолчания; «ключа нет» ≠ «ноль»: угаданный `0`
//! вместо `1` у `game.hidden_movement.*` не давал камере следовать
//! ([`crate::logic::hidden_movement`]).
//!
//! # Где лежит файл: решение порта {ОТСТ}
//!
//! Оригинал (`sub_48F270`: `SHGetSpecialFolderLocation(CSIDL_APPDATA)` + `"KDRemaster"` +
//! `"system.cfg"`) пишет в `%APPDATA%\KDRemaster\system.cfg`, общий с `Options.exe` и с ремастером.
//! Порт (решение владельца) держит СВОЙ файл, отдельный от ремастера, в каталоге игры:
//! `<каталог игры>/kdrport_config/system.cfg` ([`CONFIG_SUBDIR`]). Подкаталог нужен потому, что в
//! каталоге игры уже лежит стоковый рукотворный `system.cfg` (47 байт), его порт не трогает.
//! Порядок выбора каталога ([`config_dir`], общий с `Options`: `options::paths`): каталог игры
//! (его сообщает [`set_game_root`] до первого чтения; без сообщения — поиск игры как у запуска) >
//! прежний профильный путь (запасной, если каталог игры недоступен на запись). Переопределения через
//! окружение НЕТ: тесты читают тот же файл, что и игра. Один раз при первом запуске
//! [`SystemConfig::load`] копирует файл из профиля ([`profile_config_dir`]), если нового ещё нет.
//!
//! # Запись заблокирована, пока её не включит игра
//!
//! [`SystemConfig::save`] пишет на диск ТОЛЬКО после [`enable_writes`] (его зовёт настоящий запуск
//! игры). Иначе (тесты, стенд, примеры) текст запоминается в памяти ([`last_saved_text`]), а
//! [`SystemConfig::load`] после такой «записи» читает его же: круг «ok → перечитать» проверяем, а
//! настоящий `kdrport_config/system.cfg` разработчика не меняется. Тест, которому нужно конкретное
//! значение, задаёт его в памяти ([`init_registry`]), а не через файл.
//!
//! # Формат и три особенности
//!
//! `sub_48F120` пишет `key "value"` (`%s "%d"\n` / `%s "%f"\n` (шесть знаков) / `%s "%s"\n`),
//! `"wt"` (`\n` → `\r\n`), ВСЕ ключи одним потоком в лексикографическом порядке
//! (`std::map<string,...>`): [`SystemConfig::serialize`]. Читают токенайзеры `sub_48EFE0` (ключ) и
//! `sub_48F080` (значение) в цикле `sub_48F810`; [`SystemConfig::parse`] повторяет особенности
//! буквально:
//!
//! - токен ключа до конца буфера без завершающего пробела не восстанавливается: разбор кончается
//!   (`sub_48EFE0`, `0x48F03D`);
//! - поиск ОТКРЫВАЮЩЕЙ `"` не смотрит на последний байт (`sub_48F080`, `0x48F0A3: cmp ecx, len-1`);
//! - скан значения разрушителен: при неудаче курсор остаётся у конца буфера, строка теряется БЕЗ
//!   отката (`sub_48F810` @ `0x48F889..0x48F8DD`), при успехе берётся ПЕРВАЯ пара `"..."` впереди,
//!   даже чужая (строка без кавычек крадёт значение следующей).
//!
//! Правленый вручную `system.cfg`, задевший их, ведёт себя как у оригинала.
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};

/// Зарегистрированное умолчание (`sub_4908A0`) с типом, который дал регистратор оригинала: `sub_48FC80` (int),
/// `sub_48FFC0` (float), `sub_48F920` (string).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Setting {
    Int(i64),
    Float(f32),
    Str(&'static str),
}

/// Умолчание `system.video.gamma`: `{ДИЗ sub_4908A0}` `sub_48FFC0("system.video.gamma", 0x3F4CCCCD)` = `0.8f`.
pub const DEFAULT_GAMMA: f32 = 0.8;
/// Умолчание `system.video.effectsquality`: `{ДИЗ sub_4908A0}` `1.0f`.
pub const DEFAULT_EFFECTS_QUALITY: f32 = 1.0;
/// Умолчание `game.anispeed`: `{ДИЗ sub_4908A0}` `0x3FC00000` = `1.5f` (не `2.0` из `.data`).
pub const DEFAULT_ANISPEED: f32 = 1.5;
/// Умолчание `system.video.shadowrate`: `{ДИЗ sub_4908A0}` `0x3DCCCCCD` = `0.1f`.
pub const DEFAULT_SHADOW_RATE: f32 = 0.1;

/// {ОТСТ решение владельца} Список порта = регистрации `sub_4908A0` БЕЗ [`RETIRED_KEYS`] (20 снятых с поддержки ключей: устаревшее железо и никем не читаемые, см. её описание); остальные 36 идут В ПОРЯДКЕ оригинала (сверка с дизассемблером построчно). В таблице «ключи, которых никто не читает» ниже остались только те, что порт ещё регистрирует.
/// ЗАМЕТКА: `system.video.width`/`height` пока в списке — их заменят ключи окна порта.
///
/// Прежнее описание:
///
/// Значения с потока инструкций (`tools/pe_disasm.py`, `0x4908A0..0x490BA9`), не Hex-Rays: целые —
/// операнды `push`, float — `mov dword ptr [esp], <bits>` (`0x3fd9999a` = `1.7f`, `0x3f4ccccd` =
/// `0.8f`, `0x3fc00000` = `1.5f`, `0x3e19999a` = `0.15f`, `0x3dcccccd` = `0.1f`, `0x40400000` =
/// `3.0f`). Строки (`sub_4908A0`): пустая из `unk_6820FC` (`game.mod`) и `"Player"`
/// (`game.player`).
///
/// # Ключи, которых никто не читает — НЕ «подключать»
///
/// Xref строки каждого ключа (`strings.tsv` IDA, включая недекомпилированные) дал семь без читателя
/// в `kdgame.exe`:
///
/// | key | state |
/// |---|---|
/// | `system.sound.type` | registered (`0`), never read, never written |
/// | `system.sound.update_freq` | registered (`1.0`), dead |
/// | `system.sound.themes` | registered (`1`), **READ**: загрузчик тем `sub_558480` зовёт `sub_522910(7)`, слот 7 `off_7035F8` — `system.sound.themes` (`{ДАН}`); 0 гасит музыку; ключ берётся ПО ИНДЕКСУ (xref строки не видит) |
/// | `game.cursor_refreshtime` | registered (`0.15`), dead |
/// | `game.show_fos` | registered (`0`), dead |
/// | `game.show_banner` | registered (`0`), dead |
/// | `game.helper` | `kdgame.exe` 1.64: пишется новой игрой (`sub_47A1F0`), читает его только мёртвый код помощника (`sub_522910(8)`); ЖИВОЙ у «Помощника» доремастера (`sub_509150` читает перед показом, `sub_4D4000` пишет 1 при новой игре), см. `logic::helper` |
///
/// `game.movies` — битовая маска просмотренных роликов (`sub_40C790` проверяет бит `i`,
/// `sub_40C880` пишет `sub_48FC80("game.movies", (1 << i) | old)`), не опция. `system.sound.*` не
/// вешать на `muffle` порта (оригинал не читает, кроме `themes`; доказательство для `kdgame.exe`,
/// не для `Options.exe` и DLL).
pub const DEFAULTS: &[(&str, Setting)] = &[
    ("system.video.reflection", Setting::Int(1)),
    ("system.input.sensitivity", Setting::Float(1.7)),
    ("system.sound.themes", Setting::Int(1)),
    ("game.sound.voicesvol", Setting::Int(50)),
    ("game.sound.ambientvol", Setting::Int(50)),
    ("game.sound.effectsvol", Setting::Int(50)),
    ("game.sound.musicvol", Setting::Int(50)),
    ("system.video.gamma", Setting::Float(DEFAULT_GAMMA)),
    (
        "system.video.effectsquality",
        Setting::Float(DEFAULT_EFFECTS_QUALITY),
    ),
    ("system.video.lightmaps", Setting::Int(1)),
    ("game.anispeed", Setting::Float(DEFAULT_ANISPEED)),
    ("game.animaquality", Setting::Float(1.0)),
    ("game.marks_on_walls", Setting::Int(1)),
    ("game.dynamic_lights", Setting::Int(1)),
    ("game.environment", Setting::Int(1)),
    ("game.camera_speed", Setting::Float(1.5)),
    (
        "system.video.shadowrate",
        Setting::Float(DEFAULT_SHADOW_RATE),
    ),
    ("system.video.shadowquality", Setting::Int(6)),
    ("game.mark_wave_front", Setting::Int(1)),
    ("game.mark_path", Setting::Int(1)),
    ("game.helper", Setting::Int(1)),
    ("game.movies", Setting::Int(0)),
    ("game.mod", Setting::Str("")),
    ("game.type", Setting::Int(2)),
    ("game.hidden_movement.enemy_related.move", Setting::Int(1)),
    ("game.hidden_movement.enemy_related.shoot", Setting::Int(1)),
    ("game.hidden_movement.friend_related.move", Setting::Int(1)),
    ("game.hidden_movement.friend_related.shoot", Setting::Int(1)),
    ("game.hidden_movement.neutral_related.move", Setting::Int(1)),
    (
        "game.hidden_movement.neutral_related.shoot",
        Setting::Int(1),
    ),
    (
        "game.hidden_movement.civilian_vehicles.move",
        Setting::Int(1),
    ),
    (
        "game.hidden_movement.civilian_vehicles.shoot",
        Setting::Int(1),
    ),
    (
        "game.hidden_movement.civilian_humans_traders.move",
        Setting::Int(1),
    ),
    (
        "game.hidden_movement.civilian_humans_traders.shoot",
        Setting::Int(1),
    ),
];

/// Ключи ПОРТА: оригинал их не знает и не регистрирует ({ОТСТ} решение владельца). Лежат в том же `system.cfg`, пишутся тем же потоком в лексикографическом порядке вместе с [`DEFAULTS`]; файл без них читается с этими умолчаниями. Оригинальный `kdgame.exe` чужие ключи при записи теряет, но порт-файл он и не читает.
///
/// * [`UI_SCALE_KEY`] — масштаб интерфейса УРОВНЯ: `0` авто (по размеру окна и масштабу ОС), `1`..`4` ровно ×1..×4, `5` как у ОС ([`crate::logic::ui_scale`]);
/// * [`RENDER_SCALE_KEY`] — масштаб 3D: доля разрешения кадра, в которой рисуется мир уровня, в процентах (`100`: по размеру кадра); интерфейс всегда в полном разрешении;
/// * [`MENU_BLUR_KEY`] — размытый фон по краям меню (`1`), иначе чёрные поля;
/// * [`MENU_NATIVE_KEY`] — главное меню в родном размере 100% по центру окна (`1`), иначе целым множителем на всё окно (`0`, как раньше);
/// * [`LOADING_BLUR_KEY`] — поля вокруг экрана загрузки (родной размер) заполняет размытая копия картинки (`1`), иначе чёрные (`0`);
/// * [`HD_ART_KEY`] — HD-картинки интерфейса (4× разрешение) из `kdrport_hd/`, если файл есть (`1`), иначе оригинальные (`0`);
/// * [`HOVER_SOUNDS_KEY`] — звук наведения (блок `journal_button_selected`) для кнопок, у которых данные своего не несут (`1`); `0` — молчат, как у оригинала;
/// * [`BLUR_BRIGHTNESS_KEY`] — яркость размытого фона по краям меню (и экрана загрузки), в процентах от яркости картинки;
/// * [`YOLO_ENABLED_KEY`] — общий выключатель YOLO-функций (`0` — игра как оригинал);
/// * [`YOLO_PUSH_ALLY_KEY`] — YOLO: подвинуть союзника по клавише и щелчку (`0`: клавиша мертва);
/// * [`YOLO_UNDO_MOVE_KEY`] — YOLO: отменить последний приказ идти по клавише (`0`: клавиша мертва);
/// * [`YOLO_CONCURRENT_ORDERS_KEY`] — YOLO: приказ идти или стрелять другому бойцу, пока первый ещё идёт (`0`: ждать, как в оригинале);
/// * [`YOLO_BOARD_TRAMS_KEY`] — YOLO: садиться в скриптовый трамвай/автобус стороны «враг» (`0`: нельзя, как в оригинале ремастера);
/// * [`YOLO_SCRIPT_DOORS_NO_WAIT_KEY`] — YOLO: скриптовое `open`/`close` вне катсцены не держит очередь актов и ввод на время движения створки (`0`: ждать, как в оригинале);
/// * [`YOLO_DOOR_SPEED_KEY`] — YOLO: скорость дверей в процентах (`100`: как в оригинале), см. [`crate::logic::world::doors::door_speed_percent`];
/// * [`YOLO_STRAY_KILLS_NO_GRUDGE_KEY`] — YOLO: смерть не той цели, в которую целились, не ссорит фракцию с игроком (`0`: ссорит любая, как в оригинале);
/// * [`YOLO_DEBUG_PORT_KEY`] — YOLO: отладочный порт на `127.0.0.1:<номер>` с запуска, как `-debugport` (`0`: нет порта);
/// * [`YOLO_SQUAD_GROUP_KEY`] — YOLO: выделение отряда группой (Ctrl/Cmd+A, Shift+цифра) и групповой приказ идти (`0`: один выбранный, как в оригинале);
/// * [`YOLO_PEACE_HIDE_MOVE_COST_KEY`] — YOLO: вне боя ходовой курсор не подписывает цену хода в ОД (`0`: подписывает, как в оригинале);
/// * [`YOLO_HIDE_AI_BRAWL_KEY`] — YOLO: в ходе ИИ действия, где отряд не участвует (ИИ против ИИ), проигрываются мгновенно и без камеры (`0`: показываются, как в оригинале);
/// * [`YOLO_QUIET_QUESTS_KEY`] — YOLO: квестовый разговор по щелчку на персонаже идёт без реплик, в ленту пишется строка о квесте (`0`: реплики показываются, как в оригинале);
/// * [`YOLO_MANUAL_STORY_EXIT_KEY`] — YOLO: проверенный финал ВЗ начинается после подхода и разговора с собеседником, а не сам по условию (`0`: как в оригинале; действует только на две проверенные пары);
/// * [`YOLO_SKIP_CUTSCENES_KEY`] — YOLO: Esc во время катсцены `sscene` проматывает её до конца с тем же исходом (`0`: Esc в катсцене только закрывает реплику, как в оригинале);
/// * [`YOLO_CLOSE_OPEN_DOORS_KEY`] — YOLO: щелчок «использовать» по створке открытой двери закрывает её (`0`: над открытой дверью курсор-стрелка, щелчок ничего не делает, как в оригинале);
/// * [`YOLO_OPEN_DOORS_ON_WAY_KEY`] — YOLO: щелчок по объекту за закрытыми дверями ведёт бойца открывать двери на пути (`0`: «Вне пределов досягаемости», как в оригинале);
/// * [`YOLO_BUY_TO_BACKPACK_KEY`] — YOLO: купленное ложится сразу в рюкзак покупателя, если там есть место (`0`: на прилавок, как в оригинале);
/// * [`YOLO_AUTO_SORT_KEY`] — YOLO: предмет с земли или от торговца укладывает рюкзак плотно и склеивает обоймы, в том числе когда без перекладки места нет (`0`: как в оригинале);
/// * [`YOLO_MODERN_EXPLOSIONS_KEY`] — YOLO: взрывы рисуются через буферы эффектов — дым ложится одним слоем, края облака мягкие, огонь не выгорает в белый (`0`: как в оригинале);
/// * [`YOLO_MODERN_GLASS_KEY`] — YOLO: стекло уровня (окно + отражение) рисуется прозрачным с отражением по Френелю, без белой заливки (`0`: как в оригинале); действует с загрузки карты;
/// * [`YOLO_SORT_HOTKEY_KEY`] — YOLO: Ctrl/Cmd+S при открытом инвентаре раскладывает рюкзак и карманы выбранного бойца заново (нужное — в карманы) (`0`: клавиша ничего не делает);
/// * [`YOLO_AUTOSAVE_TURN_KEY`], [`YOLO_AUTOSAVE_TURN_NAME_KEY`] — YOLO: автосейв в `save0` перед концом хода игрока, подпись по шаблону (`0`: нет автосейва, как в оригинале);
/// * [`YOLO_AUTOSAVE_LEVEL_KEY`], [`YOLO_AUTOSAVE_LEVEL_NAME_KEY`] — YOLO: автосейв в `save1` при смене карты, подпись по шаблону (`0`: нет автосейва, как в оригинале);
/// * [`YOLO_MAP_BANNER_KEY`], [`YOLO_MAP_BANNER_SECONDS_KEY`] — YOLO: надпись «Карта … загружена» вверху экрана на несколько секунд после загрузки карты (`0`: надписи нет, как в оригинале; `4` секунды);
/// * [`YOLO_OBJECT_LABELS_KEY`] — YOLO: по Tab подписаны и объекты карты (двери, пульты, хранилища, лифты), нужные сюжету — своим цветом (`0`: только люди и техника, как в оригинале);
/// * [`CONSOLE_ENABLED_KEY`] — консоль на тильде доступна и без режима разработчика (`0`: только в режиме разработчика);
/// * [`LOG_ENABLED_KEY`] — лог запуска в файл (`1`);
/// * [`WINDOW_MODE_KEY`], [`WINDOW_WIDTH_KEY`], [`WINDOW_HEIGHT_KEY`], [`WINDOW_MAXIMIZED_KEY`], [`WINDOW_REMEMBER_KEY`] — окно и полный экран ([`WindowConfig`]); заменяют `system.video.windowed`/`width`/`height` оригинала (значение `windowed` при первом чтении переезжает в режим);
/// * [`LOADING_NATIVE_KEY`] — экран загрузки в родном размере по центру (`1`), иначе целым множителем, как до коммита `bad0311b`.
pub const PORT_DEFAULTS: &[(&str, Setting)] = &[
    (UI_SCALE_KEY, Setting::Int(0)),
    (RENDER_SCALE_KEY, Setting::Int(RENDER_SCALE_MAX as i64)),
    (
        WINDOW_WIDTH_KEY,
        Setting::Int(options::port_config::BY_SCREEN),
    ),
    (
        WINDOW_HEIGHT_KEY,
        Setting::Int(options::port_config::BY_SCREEN),
    ),
    (WINDOW_MODE_KEY, Setting::Int(0)),
    (WINDOW_MAXIMIZED_KEY, Setting::Int(0)),
    (WINDOW_REMEMBER_KEY, Setting::Int(1)),
    (MENU_BLUR_KEY, Setting::Int(1)),
    (MENU_NATIVE_KEY, Setting::Int(0)),
    (
        BLUR_BRIGHTNESS_KEY,
        Setting::Int(BLUR_BRIGHTNESS_DEFAULT as i64),
    ),
    (LOADING_NATIVE_KEY, Setting::Int(1)),
    (LOADING_BLUR_KEY, Setting::Int(0)),
    (HD_ART_KEY, Setting::Int(1)),
    (HOVER_SOUNDS_KEY, Setting::Int(0)),
    (LOG_ENABLED_KEY, Setting::Int(1)),
    (DEBUG_ENABLED_KEY, Setting::Int(0)),
    (CONSOLE_ENABLED_KEY, Setting::Int(0)),
    (YOLO_ENABLED_KEY, Setting::Int(0)),
    (MUSIC_NO_HEAVY_KEY, Setting::Int(0)),
    (MUSIC_PEACE_ONLY_KEY, Setting::Int(0)),
    (VOICE_COMMAND_CHANCE_KEY, Setting::Int(100)),
    (VOICE_LAZY_NPC_CHANCE_KEY, Setting::Int(100)),
    (VOICE_LAZY_PLAYER_CHANCE_KEY, Setting::Int(100)),
    (VOICE_MISS_CHANCE_KEY, Setting::Int(100)),
    (VOICE_ONE_AT_A_TIME_KEY, Setting::Int(0)),
    (RUN_ACCURACY_PENALTY_KEY, Setting::Int(100)),
    (YOLO_PUSH_ALLY_KEY, Setting::Int(0)),
    (YOLO_UNDO_MOVE_KEY, Setting::Int(0)),
    (YOLO_CONCURRENT_ORDERS_KEY, Setting::Int(0)),
    (YOLO_SCRIPT_DOORS_NO_WAIT_KEY, Setting::Int(0)),
    (YOLO_DOOR_SPEED_KEY, Setting::Int(100)),
    (YOLO_STRAY_KILLS_NO_GRUDGE_KEY, Setting::Int(0)),
    (YOLO_DEBUG_PORT_KEY, Setting::Int(0)),
    (YOLO_BOARD_TRAMS_KEY, Setting::Int(0)),
    (YOLO_SQUAD_GROUP_KEY, Setting::Int(0)),
    (YOLO_PEACE_HIDE_MOVE_COST_KEY, Setting::Int(0)),
    (YOLO_HIDE_AI_BRAWL_KEY, Setting::Int(0)),
    (YOLO_SKIP_CUTSCENES_KEY, Setting::Int(0)),
    (YOLO_QUIET_QUESTS_KEY, Setting::Int(0)),
    (YOLO_MANUAL_STORY_EXIT_KEY, Setting::Int(0)),
    (YOLO_CLOSE_OPEN_DOORS_KEY, Setting::Int(0)),
    (YOLO_OPEN_DOORS_ON_WAY_KEY, Setting::Int(0)),
    (YOLO_BUY_TO_BACKPACK_KEY, Setting::Int(0)),
    (YOLO_AUTO_SORT_KEY, Setting::Int(0)),
    (YOLO_SORT_HOTKEY_KEY, Setting::Int(0)),
    (YOLO_MODERN_EXPLOSIONS_KEY, Setting::Int(0)),
    (YOLO_MODERN_GLASS_KEY, Setting::Int(0)),
    (YOLO_AUTOSAVE_TURN_KEY, Setting::Int(0)),
    (
        YOLO_AUTOSAVE_TURN_NAME_KEY,
        Setting::Str(AUTOSAVE_TURN_NAME_DEFAULT),
    ),
    (YOLO_AUTOSAVE_LEVEL_KEY, Setting::Int(0)),
    (
        YOLO_AUTOSAVE_LEVEL_NAME_KEY,
        Setting::Str(AUTOSAVE_LEVEL_NAME_DEFAULT),
    ),
    (YOLO_MAP_BANNER_KEY, Setting::Int(0)),
    (YOLO_MAP_BANNER_SECONDS_KEY, Setting::Int(4)),
    (YOLO_OBJECT_LABELS_KEY, Setting::Int(0)),
    (PATHFINDING_KEY, Setting::Int(0)),
    (BIG_SQUAD_KEY, Setting::Int(0)),
    (CARRY_TRANSPORT_KEY, Setting::Int(0)),
    (CARRY_ROBOTS_KEY, Setting::Int(0)),
    (KEEP_VEHICLES_KEY, Setting::Int(0)),
    (DISARMED_DRIVER_KEY, Setting::Int(0)),
    (YOLO_IMPLANT_EXTRACTION_KEY, Setting::Int(0)),
    (YOLO_FPS_COUNTER_KEY, Setting::Int(0)),
    (YOLO_GAME_STATS_KEY, Setting::Int(0)),
    (FPS_SHOWN_KEY, Setting::Int(0)),
    (STATS_SHOWN_KEY, Setting::Int(0)),
];

/// Ключи, которые порт больше не знает ({ОТСТ решение владельца}): оригинал их регистрирует (`sub_4908A0`), но они устарели (видеодрайвер/устройство DirectDraw и Direct3D 7, `bpp`, `freq`, тройная буферизация, `intel`, `mipmap`, `texquality`, `tl_optimization`, `usecompressing`), относятся к мёртвым подсистемам (`system.sound.type`, `update_freq`, `system.net.refreshtime`) либо никем не читаются даже у оригинала (`game.cursor_refreshtime`, `player`, `show_banner`, `show_fos`, `mark_exit_zone`, `mark_lands`; два последних — вторая и третья строка одного флажка «сетка» на экране настроек, на уровне оригинал их не смотрит). При чтении игнорируются, при записи пропадают (файл порта отделён от оригинала: `<игра>/kdrport_config/system.cfg`). Список зеркалит `options::catalog::RETIRED_KEYS` (тест `retired_keys_agree_between_game_and_options`).
pub const RETIRED_KEYS: &[&str] = &[
    "game.cursor_refreshtime",
    "game.mark_exit_zone",
    "game.mark_lands",
    "game.player",
    "game.show_banner",
    "game.show_fos",
    "system.net.refreshtime",
    "system.sound.type",
    "system.sound.update_freq",
    "system.video.bpp",
    "system.video.device",
    "system.video.driver",
    "system.video.freq",
    "system.video.intel",
    "system.video.mipmap",
    "system.video.texquality",
    "system.video.tl_optimization",
    "system.video.triple",
    "system.video.usecompressing",
    "system.video.width",
    "system.video.height",
    "system.video.windowed",
];

/// Ключ порта: ширина окна в оконном режиме (логические точки), см. [`WindowConfig`].
pub const WINDOW_WIDTH_KEY: &str = "port.window.width";
/// Ключ порта: высота окна в оконном режиме (логические точки), см. [`WindowConfig`].
pub const WINDOW_HEIGHT_KEY: &str = "port.window.height";
/// Ключ порта: режим окна: `0` окно, `1` полный экран без рамки, `2` эксклюзивный полный экран ([`WindowMode`]).
pub const WINDOW_MODE_KEY: &str = "port.window.mode";
/// Ключ порта: открывать окно развёрнутым на весь экран рабочего стола (режим «окно»).
pub const WINDOW_MAXIMIZED_KEY: &str = "port.window.maximized";
/// Ключ порта: запоминать размер и место окна НАСТРОЕК (`options_ui`); размер окна игры задают только ширина и высота, игра их сама не пишет.
pub const WINDOW_REMEMBER_KEY: &str = "port.window.remember_size";
/// Запасной размер окна, если размер «по экрану», а монитор не найден: ровно `2 ×` холст меню 800×600 (целый масштаб меню, без полей). До 2026-10-13 это было умолчание ключей; теперь умолчание — «по экрану» ([`options::port_config::BY_SCREEN`], `0`).
pub const WINDOW_FALLBACK_SIZE: (u32, u32) = (1600, 1200);
/// Нижняя граница окна: меньше холста меню 800×600 и HUD уровня не помещаются.
pub const WINDOW_MIN_SIZE: (u32, u32) = crate::core::consts::CANVAS_SIZE;
/// Верхняя граница ручного ввода (8K).
pub const WINDOW_MAX_SIZE: (u32, u32) = (7680, 4320);

/// Ключ порта: режим масштаба интерфейса уровня, см. [`PORT_DEFAULTS`].
pub const UI_SCALE_KEY: &str = "port.ui.scale";
/// Ключ порта: масштаб 3D, процентов (`RENDER_SCALE_MIN..=RENDER_SCALE_MAX`), см. [`PORT_DEFAULTS`].
pub const RENDER_SCALE_KEY: &str = "port.video.scale3d";
/// Нижняя граница масштаба 3D: ниже мир уже не узнать.
pub const RENDER_SCALE_MIN: u32 = 50;
/// Верхняя граница и умолчание масштаба 3D: мир в полном разрешении кадра.
pub const RENDER_SCALE_MAX: u32 = 100;
/// Масштаб 3D из реестра процесса, зажатый в допустимые пределы (рукой из файла можно вписать что угодно).
#[must_use]
pub fn render_scale_percent() -> u32 {
    registry_int(RENDER_SCALE_KEY).clamp(i64::from(RENDER_SCALE_MIN), i64::from(RENDER_SCALE_MAX))
        as u32
}
/// Ключ порта: размытый фон меню, см. [`PORT_DEFAULTS`].
pub const MENU_BLUR_KEY: &str = "port.menu.blur_background";
/// Ключ порта: главное меню в родном размере (100%), см. [`PORT_DEFAULTS`]. Поля вокруг заполняет размытый фон при [`MENU_BLUR_KEY`], иначе чёрные.
pub const MENU_NATIVE_KEY: &str = "port.menu.native_size";
/// Ключ порта: яркость размытого фона по краям, в процентах (`BLUR_BRIGHTNESS_MIN..=100`), см. [`PORT_DEFAULTS`].
pub const BLUR_BRIGHTNESS_KEY: &str = "port.menu.blur_brightness";
/// Умолчание яркости размытого фона: то, что было до появления ползунка ({ДАН} `skin_ui::backdrop::DEFAULT_BRIGHTNESS_PERCENT`).
pub const BLUR_BRIGHTNESS_DEFAULT: u8 = skin_ui::backdrop::DEFAULT_BRIGHTNESS_PERCENT;
/// Нижняя граница ползунка: темнее почти чёрные поля, ради которых ползунок и нужен.
pub const BLUR_BRIGHTNESS_MIN: u8 = 20;
/// Яркость размытого фона из конфига, зажатая в допустимые пределы (рукой из файла можно вписать что угодно).
#[must_use]
pub fn blur_brightness(config: &SystemConfig) -> u8 {
    config
        .int(BLUR_BRIGHTNESS_KEY)
        .clamp(i64::from(BLUR_BRIGHTNESS_MIN), 100) as u8
}
/// Ключ порта: писать ли лог запуска в `kdrport_logs/kdrport_<дата>_<время>.log` (`1`), иначе запуск без файла ([`crate::core::logging`]); читает ещё РОДИТЕЛЬСКИЙ процесс до игры, см. [`PORT_DEFAULTS`].
pub const LOG_ENABLED_KEY: &str = "port.log.enabled";
/// Ключ порта: экран загрузки в родном размере, см. [`PORT_DEFAULTS`].
pub const LOADING_NATIVE_KEY: &str = "port.loading.native_size";
/// Ключ порта: размытый фон по краям экрана загрузки, см. [`PORT_DEFAULTS`].
pub const LOADING_BLUR_KEY: &str = "port.loading.blur_background";
/// Ключ порта: HD-картинки интерфейса, см. [`PORT_DEFAULTS`] и [`crate::data::Assets::hd_picture`].
pub const HD_ART_KEY: &str = "port.hd_art";
/// Ключ порта: звук наведения для кнопок без своего, см. [`PORT_DEFAULTS`] и `shell::scenes::widget_mouse_sounds`.
pub const HOVER_SOUNDS_KEY: &str = "port.sound.hover_fallback";
/// Ключ порта: режим разработчика (`1`): включает отладочные горячие клавиши уровня (читы `Q`/`A`/`O`/`D`, вселение `P`, снимок `F11`, инспектор гекса `X`), см. [`crate::core::dev_mode`] и [`PORT_DEFAULTS`].
pub const DEBUG_ENABLED_KEY: &str = "port.debug.enabled";
/// Ключ порта: консоль на тильде (`console_toggle`) открывается и без режима разработчика (`1`); `0` — только в режиме разработчика, см. [`crate::core::dev_mode::console_allowed`] и [`PORT_DEFAULTS`].
pub const CONSOLE_ENABLED_KEY: &str = "port.console.enabled";

/// Ключ порта: общий выключатель YOLO-функций («по фану», которых нет в оригинале), см. [`crate::core::yolo`] и [`PORT_DEFAULTS`].
pub const YOLO_ENABLED_KEY: &str = "port.yolo.enabled";
/// YOLO: потолок боевой темы на вторую, см. [`crate::logic::audio::music`] и [`PORT_DEFAULTS`].
pub const MUSIC_NO_HEAVY_KEY: &str = "port.yolo.music_no_heavy";
/// YOLO: боевая тема не включается (всегда мирная); перекрывает [`MUSIC_NO_HEAVY_KEY`].
pub const MUSIC_PEACE_ONLY_KEY: &str = "port.yolo.music_peace_only";
/// YOLO: множитель (0..=100 %) шанса реплик при приказе идти/атаковать.
pub const VOICE_COMMAND_CHANCE_KEY: &str = "port.yolo.voice_command_chance";
/// YOLO: множитель (0..=100 %) шанса реплики «lazy» у тел НЕ стороны игрока.
pub const VOICE_LAZY_NPC_CHANCE_KEY: &str = "port.yolo.voice_lazy_npc_chance";
/// YOLO: множитель (0..=100 %) шанса реплики «lazy» у тел стороны игрока.
pub const VOICE_LAZY_PLAYER_CHANCE_KEY: &str = "port.yolo.voice_lazy_player_chance";
/// YOLO: множитель (0..=100 %) шанса реплики «critical miss».
pub const VOICE_MISS_CHANCE_KEY: &str = "port.yolo.voice_miss_chance";
/// YOLO: фоновые реплики (lazy, приказ, промах) не начинаются, пока кто-то говорит.
pub const VOICE_ONE_AT_A_TIME_KEY: &str = "port.yolo.voice_one_at_a_time";
/// YOLO: множитель (0..=300 %) штрафа точности за бег (`DecAccuracyDrv`, `sub_5C0720`): 100 — как у оригинала, 0 — бег точность не сбивает, см. [`crate::logic::accuracy::run_penalty_percent`].
pub const RUN_ACCURACY_PENALTY_KEY: &str = "port.yolo.run_accuracy_penalty";
/// Ключ порта: YOLO «подвинуть союзника» (E5), см. [`crate::core::yolo::flag`] и [`PORT_DEFAULTS`].
pub const YOLO_PUSH_ALLY_KEY: &str = "port.yolo.push_ally";
/// Ключ порта: YOLO «отмена хода» (E4), см. [`crate::core::yolo::flag`] и [`PORT_DEFAULTS`].
pub const YOLO_UNDO_MOVE_KEY: &str = "port.yolo.undo_move";
/// Ключ порта: YOLO «приказы нескольким бойцам сразу», см. [`crate::core::yolo::flag`] и [`PORT_DEFAULTS`].
pub const YOLO_CONCURRENT_ORDERS_KEY: &str = "port.yolo.concurrent_orders";
/// Ключ порта: YOLO «не ждать скриптовых дверей», см. [`crate::core::yolo::flag`] и [`PORT_DEFAULTS`].
pub const YOLO_SCRIPT_DOORS_NO_WAIT_KEY: &str = "port.yolo.script_doors_no_wait";
/// YOLO: скорость дверей (100..=400 %): делит время хода створки, см. [`crate::logic::world::doors::door_speed_percent`].
pub const YOLO_DOOR_SPEED_KEY: &str = "port.yolo.door_speed";
/// Ключ порта: YOLO «случайные жертвы не ссорят с фракцией», см. [`crate::core::yolo::flag`] и [`PORT_DEFAULTS`].
pub const YOLO_STRAY_KILLS_NO_GRUDGE_KEY: &str = "port.yolo.stray_kills_no_grudge";
/// YOLO: номер отладочного порта (`0` — нет), читается один раз при запуске, см. [`crate::core::debug_port::port_from_config`].
pub const YOLO_DEBUG_PORT_KEY: &str = "port.yolo.debug_port";
/// Ключ порта: YOLO «садиться в трамвай», см. [`crate::core::yolo::flag`] и [`PORT_DEFAULTS`].
pub const YOLO_BOARD_TRAMS_KEY: &str = "port.yolo.board_trams";
/// Ключ порта: YOLO «группа отряда», см. [`crate::core::yolo::flag`] и [`PORT_DEFAULTS`].
pub const YOLO_SQUAD_GROUP_KEY: &str = "port.yolo.squad_group";
/// Ключ порта: YOLO «вне боя без цены хода под курсором», см. [`crate::core::yolo::flag`] и [`PORT_DEFAULTS`].
pub const YOLO_PEACE_HIDE_MOVE_COST_KEY: &str = "port.yolo.peace_hide_move_cost";
/// Ключ порта: YOLO «не показывать бой ИИ с ИИ», см. [`crate::core::yolo::flag`], [`PORT_DEFAULTS`] и `GameScene::ai_brawl_hidden_walk`.
pub const YOLO_HIDE_AI_BRAWL_KEY: &str = "port.yolo.hide_ai_brawl";
/// Ключ порта: YOLO «квесты без разговоров», см. [`crate::core::yolo::flag`], [`PORT_DEFAULTS`] и [`crate::logic::pol::quiet_talk`].
pub const YOLO_QUIET_QUESTS_KEY: &str = "port.yolo.quiet_quests";
/// Ключ порта: YOLO «финал миссии по разговору» — проверенный сюжетный финал ВЗ начинается после
/// подхода и разговора с собеседником, см. [`crate::core::yolo::flag`], [`PORT_DEFAULTS`] и
/// [`crate::logic::pol::story_exit`].
pub const YOLO_MANUAL_STORY_EXIT_KEY: &str = "port.yolo.manual_story_exit";
/// Ключ порта: YOLO «проматывать катсцены», см. [`crate::core::yolo::flag`], [`PORT_DEFAULTS`] и `GameScene::start_cutscene_skip`.
pub const YOLO_SKIP_CUTSCENES_KEY: &str = "port.yolo.skip_cutscenes";
/// Ключ порта: YOLO «закрывать открытые двери щелчком», см. [`crate::core::yolo::flag`], [`PORT_DEFAULTS`] и `GameScene::open_door_refuses_use`.
pub const YOLO_CLOSE_OPEN_DOORS_KEY: &str = "port.yolo.close_open_doors";
/// Ключ порта: YOLO «открывать двери по пути», см. [`crate::core::yolo::flag`], [`PORT_DEFAULTS`] и `GameScene::start_door_chain`.
pub const YOLO_OPEN_DOORS_ON_WAY_KEY: &str = "port.yolo.open_doors_on_way";
/// Ключ порта: YOLO «покупка сразу в рюкзак», см. [`crate::core::yolo::flag`], [`PORT_DEFAULTS`] и `GameScene::trade_buy`.
pub const YOLO_BUY_TO_BACKPACK_KEY: &str = "port.yolo.buy_to_backpack";
/// Ключ порта: YOLO «автосортировка рюкзака», см. [`crate::core::yolo::flag`], [`PORT_DEFAULTS`] и [`crate::logic::backpack_pack`].
pub const YOLO_AUTO_SORT_KEY: &str = "port.yolo.auto_sort";
/// Ключ порта: YOLO «сортировка инвентаря клавишей» (действие `sort_inventory`, Ctrl/Cmd+S), см. [`crate::core::yolo::flag`] и [`crate::logic::backpack_pack::repack_with_pockets`].
pub const YOLO_SORT_HOTKEY_KEY: &str = "port.yolo.sort_hotkey";
/// Ключ порта: YOLO «современные взрывы» (буферы эффектов, мягкие частицы, сжатие яркости огня), см. [`crate::core::yolo::flag`], [`PORT_DEFAULTS`] и `level::gpu::modern_fx`.
pub const YOLO_MODERN_EXPLOSIONS_KEY: &str = "port.yolo.modern_explosions";
/// Ключ порта: YOLO «современное стекло» (прозрачное стекло с отражением по Френелю), см. [`crate::core::yolo::flag`], [`PORT_DEFAULTS`] и `level::gpu::modern_glass`.
pub const YOLO_MODERN_GLASS_KEY: &str = "port.yolo.modern_glass";
/// Ключ порта: YOLO «автосейв перед концом хода» (слот `save0`), см. [`crate::core::yolo::flag`], [`PORT_DEFAULTS`] и `GameScene::request_end_turn`.
pub const YOLO_AUTOSAVE_TURN_KEY: &str = "port.yolo.autosave_turn";
/// Ключ порта: шаблон подписи автосейва хода ([`crate::logic::saves::autosave_description`]).
pub const YOLO_AUTOSAVE_TURN_NAME_KEY: &str = "port.yolo.autosave_turn_name";
pub use options::catalog::AUTOSAVE_TURN_NAME_DEFAULT;
/// Ключ порта: YOLO «автосейв при смене карты» (слот `save1`), см. [`crate::core::yolo::flag`], [`PORT_DEFAULTS`] и `GameScene::autosave_before_exit`.
pub const YOLO_AUTOSAVE_LEVEL_KEY: &str = "port.yolo.autosave_level";
/// Ключ порта: шаблон подписи автосейва смены карты ([`crate::logic::saves::autosave_description`]).
pub const YOLO_AUTOSAVE_LEVEL_NAME_KEY: &str = "port.yolo.autosave_level_name";
pub use options::catalog::AUTOSAVE_LEVEL_NAME_DEFAULT;
/// Ключ порта: YOLO «надпись „Карта … загружена“» вверху экрана после загрузки карты, см. [`crate::core::yolo::flag`] и `level::scene::ui::map_banner`.
pub const YOLO_MAP_BANNER_KEY: &str = "port.yolo.map_banner";
/// Ключ порта: сколько секунд держится надпись [`YOLO_MAP_BANNER_KEY`] ([`MAP_BANNER_SECONDS_RANGE`]).
pub const YOLO_MAP_BANNER_SECONDS_KEY: &str = "port.yolo.map_banner_seconds";
/// Ключ порта: YOLO «подписи объектов по Tab» — над дверями, пультами, хранилищами и лифтами, нужные сюжету другим цветом, см. [`crate::core::yolo::flag`] и `level::scene::ui::object_labels`.
pub const YOLO_OBJECT_LABELS_KEY: &str = "port.yolo.object_labels";
/// Допустимые значения [`YOLO_MAP_BANNER_SECONDS_KEY`], секунды; тот же диапазон у ползунка окна настроек.
pub const MAP_BANNER_SECONDS_RANGE: std::ops::RangeInclusive<i64> = 1..=30;

/// Ключ порта (YOLO): способ поиска маршрута: `0` — спуск по волне как у оригинала, `1` — A*, `2` — меньше поворотов, см. [`crate::logic::path::PathAlgo`]. Действует только при [`YOLO_ENABLED_KEY`].
pub const PATHFINDING_KEY: &str = "port.yolo.pathfinding";
/// Ключ порта (YOLO): отряд больше шести (предел «5 на категорию» и «всего 8» снят, красные хексы выхода дорисовываются, аватарки во втором столбике), см. [`crate::core::yolo`] и [`PORT_DEFAULTS`].
pub const BIG_SQUAD_KEY: &str = "port.yolo.big_squad";
/// Ключ порта (YOLO): машина с бойцом внутри, целиком стоящая на участке перехода, переезжает с отрядом (экипаж остаётся внутри); у доремастера так всегда, см. [`crate::logic::transport_carry`] и [`PORT_DEFAULTS`].
pub const CARRY_TRANSPORT_KEY: &str = "port.yolo.carry_transport";
/// Ключ порта (YOLO): взломанные роботы, приведённые на участок перехода, переезжают с отрядом, см. [`crate::logic::transport_carry`] и [`PORT_DEFAULTS`].
pub const CARRY_ROBOTS_KEY: &str = "port.yolo.carry_robots";
/// Ключ порта (YOLO): брошенная машина ждёт отряд там, где её оставили, см. [`crate::logic::vehicle_memory`] и [`PORT_DEFAULTS`].
pub const KEEP_VEHICLES_KEY: &str = "port.yolo.keep_vehicles";
/// Ключ порта (YOLO): машина ИИ с пустым боезапасом высаживает водителя и больше не стреляет, см. [`crate::logic::dismount`] и [`PORT_DEFAULTS`].
pub const DISARMED_DRIVER_KEY: &str = "port.yolo.disarmed_driver";
/// Ключ порта (YOLO): вынуть имплант с вопросом и последствиями (`1`); `0` — молча и без последствий, как у оригинала, см. [`crate::core::yolo_gear`].
pub const YOLO_IMPLANT_EXTRACTION_KEY: &str = "port.yolo.implant_extraction";

/// Ключ порта (YOLO): счётчик кадров по клавише `fps_overlay` (`U`), см. `crate::level::scene` (оверлей статистики).
pub const YOLO_FPS_COUNTER_KEY: &str = "port.yolo.fps_counter";
/// Ключ порта (YOLO): статистика партии по клавише `stats_overlay` (`P`): убитые отрядом и закрытые задания ([`crate::logic::game_stats`]).
pub const YOLO_GAME_STATS_KEY: &str = "port.yolo.game_stats";
/// Служебный ключ порта: счётчик кадров сейчас показан (клавиша переключает, состояние переживает перезапуск).
pub const FPS_SHOWN_KEY: &str = "port.overlay.fps_shown";
/// Служебный ключ порта: статистика партии сейчас показана (клавиша переключает, состояние переживает перезапуск).
pub const STATS_SHOWN_KEY: &str = "port.overlay.stats_shown";

/// Умолчание `key` или `None`, если ни `sub_4908A0`, ни порт его не регистрировали.
#[must_use]
pub fn registered_default(key: &str) -> Option<Setting> {
    DEFAULTS
        .iter()
        .chain(PORT_DEFAULTS)
        .find(|(name, _)| *name == key)
        .map(|(_, value)| *value)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SystemConfig {
    kv: HashMap<String, String>,
}

/// Подмножество настроек, нужное загрузке (с умолчаниями).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VideoConfig {
    pub windowed: bool,
    /// `system.video.lightmaps`: грузить ли запечённый атлас лайтмапов (умолчание 1 по `sub_4908A0`; `sub_4B2E00` убирает
    /// стадию `map $lightmap` при 0).
    pub lightmaps: bool,
    /// `system.video.gamma`: показатель аппаратной гамма-кривой экрана, которую оригинал грузит
    /// `IDirectDrawGammaControl::SetGammaRamp` (`LIGHTING-AND-GAMMA.md` Q2, `sub_4ACDA0` @ `0x4acda0`,
    /// умолчание `sub_48FFC0("system.video.gamma", 1061997773 /* = 0.8f */)`). Уже зажато в
    /// `[GAMMA_MIN, GAMMA_MAX]`, как `sub_4ACDA0` зажимает `a3` перед записью в `dword_6F3640`.
    pub gamma: f32,
    /// `system.video.effectsquality`: множитель числа частиц `MaxPartNum * effects_quality + base`
    /// (`0x409EC0`); умолчание `1.0` (`sub_4908A0`), слайдер зажимает `[0,1]` шагом `0.025`.
    ///
    /// ОТСТУПЛЕНИЕ: оригинал при старте значение не применяет (экран опций лишь возвращает его в
    /// ВИДЖЕТ, `sub_47FFE0` → `sub_4BD980`), поле держит `1.0` до слайдера; порт берёт из файла
    /// (надмножество: при `1.0` без `system.cfg` то же).
    pub effects_quality: f32,
    /// `system.video.shadowrate`: минимум секунд между перестроениями силуэта тени персонажа
    /// (`level/shadow_pass.rs`); умолчание `0.1`. `sub_43D260` умножает период на 1.0/10.0/1000.0 по флагу
    /// рендер-состояния владельца — не моделируется.
    pub shadow_rate: f32,
}

/// Режим окна порта ([`WINDOW_MODE_KEY`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowMode {
    /// Обычное окно с рамкой.
    Windowed,
    /// Полный экран без рамки на рабочем столе (`Fullscreen::Borderless`): мгновенная смена, не трогает режим монитора; `width×height` — разрешение 3D-мира, который растягивается на экран; кадр и интерфейс — в разрешении экрана.
    Borderless,
    /// Эксклюзивный полный экран с режимом монитора `width×height` (физические пиксели); нет ТОЧНО такого режима — как [`WindowMode::Borderless`] (строка в журнале, кадр `width×height`).
    Exclusive,
}

/// Окно порта из настроек: размер в логических точках (на HiDPI окно в физических пикселях больше во столько раз, во сколько масштаб ОС), зажатый в [`WINDOW_MIN_SIZE`]..[`WINDOW_MAX_SIZE`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowConfig {
    /// Явный размер `(ширина, высота)`; `None` — «по экрану» ({ДИЗ ПОРТА} решение владельца 2026-10-13: умолчание; ключ `0`), размер берёт окно у монитора (`skin_ui::window::screen_fit_size`).
    pub size: Option<(u32, u32)>,
    pub mode: WindowMode,
    pub maximized: bool,
}

/// Зажим `sub_4ACDA0` до использования: `dword_6F3640 = a3 < 0.5 ? 0.5 : (a3 > 6.0 ? 6.0 : a3)`.
pub const GAMMA_MIN: f32 = 0.5;
pub const GAMMA_MAX: f32 = 6.0;

/// Зажим слайдера опций на `system.video.effectsquality` (`sub_4BD980`); сам сеттер не зажимает.
pub const EFFECTS_QUALITY_MIN: f32 = 0.0;
pub const EFFECTS_QUALITY_MAX: f32 = 1.0;

impl Default for VideoConfig {
    fn default() -> Self {
        // Каждое поле — умолчание `sub_4908A0` (`DEFAULTS`), КРОМЕ `windowed`: оригинал регистрирует `0`
        // (полный экран), порт грузится в окне, чтобы запуск разработчика не захватил рабочий стол.
        // Разрешение из конфига не читается ни там, ни там (`sub_46BCE0` фиксирует 800×600).
        Self {
            windowed: true,
            lightmaps: true,
            gamma: DEFAULT_GAMMA,
            effects_quality: DEFAULT_EFFECTS_QUALITY,
            shadow_rate: DEFAULT_SHADOW_RATE,
        }
    }
}

/// Зажим слайдера на `system.video.shadowrate`: период `<= 0` сделал бы перестроение
/// ([`crate::level::shadow_pass::ShadowPass::update`]) каждым кадром; ручная правка не даст отрицательного ожидания.
pub const SHADOW_RATE_MIN: f32 = 0.0;

fn is_ws(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\r' | b'\n')
}

/// `sub_48EFE0` (`0x48EFE0`): токен ключа — пропустить пробелы, взять байты до следующего
/// пробельного. Токен у конца буфера без завершающего пробела (`0x48F03D: cmp eax,[edi+0x1C]; jne`)
/// даёт `None`: последний ключ файла без `\n` теряется
/// (`loses_the_last_key_when_the_file_has_no_trailing_newline`).
fn read_key(buf: &[u8], pos: &mut usize) -> Option<String> {
    let len = buf.len();
    while *pos < len && is_ws(buf[*pos]) {
        *pos += 1;
    }
    let start = *pos;
    while *pos < len && !is_ws(buf[*pos]) {
        *pos += 1;
    }
    if *pos >= len {
        return None;
    }
    Some(String::from_utf8_lossy(&buf[start..*pos]).into_owned())
}

/// `sub_48F080` (`0x48F080`): токен значения — открывающая `"`, байты как есть, закрывающая `"`.
///
/// - поиск открывающей кавычки не смотрит на последний байт: граница `len - 1` (`0x48F0A3: mov
///   eax,[edi+0x1C]; dec eax; cmp ecx,eax; je`,
///   `never_finds_an_opening_quote_sitting_in_the_buffers_last_byte`);
/// - курсор движется разрушительно и при неудаче
///   (`a_failed_value_read_still_advances_the_cursor`, для [`SystemConfig::parse`] —
///   `an_entirely_unquoted_file_parses_to_nothing`).
fn read_value(buf: &[u8], pos: &mut usize) -> Option<String> {
    let len = buf.len();
    // Поиск открывающей кавычки не смотрит на buf[len - 1].
    let bound = len.saturating_sub(1);
    while *pos < bound && buf[*pos] != b'"' {
        *pos += 1;
    }
    if *pos >= bound {
        *pos = bound;
        return None;
    }
    *pos += 1; // skip the opening quote
    let start = *pos;
    while *pos < len && buf[*pos] != b'"' {
        *pos += 1;
    }
    if *pos >= len {
        return None;
    }
    let value = String::from_utf8_lossy(&buf[start..*pos]).into_owned();
    *pos += 1; // skip the closing quote
    Some(value)
}

/// Подкаталог `system.cfg` порта внутри каталога игры (`options::CONFIG_SUBDIR`: одно значение на игру и `Options`).
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub const CONFIG_SUBDIR: &str = options::CONFIG_SUBDIR;

/// Каталог игры, сообщённый запуском ([`set_game_root`]); `None` — не сообщён (тесты, примеры).
static GAME_ROOT: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Запоминает каталог игры, чтобы [`config_dir`] клал `system.cfg` порта рядом с ним. Зовётся
/// запуском ДО первого чтения настроек (`Assets::new` читает `game.mod`).
pub fn set_game_root(root: impl Into<PathBuf>) {
    *GAME_ROOT.lock().unwrap_or_else(|e| e.into_inner()) = Some(root.into());
}

/// Каталог `system.cfg`: основной — `<каталог игры>/kdrport_config`; запасной — профиль ремастера.
/// Корень — сообщённый [`set_game_root`] либо найденный `options::discover_game_root` (тесты).
#[must_use]
pub fn config_dir() -> PathBuf {
    let reported = GAME_ROOT.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let root = reported.or_else(options::discover_game_root);
    options::resolve_config_dir(root.as_deref())
}

/// Профильный каталог ремастера: источник разовой миграции и запасной путь порта.
#[must_use]
pub fn profile_config_dir() -> PathBuf {
    options::paths::profile_config_dir()
}

/// Запись на диск разрешена только настоящему запуску игры: пока флаг не поднят, [`SystemConfig::save`]
/// лишь запоминает текст в памяти ([`last_saved_text`]).
static WRITES_ENABLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Включает запись `system.cfg` на диск. Зовёт только настоящий запуск (`shell::app::run`).
pub fn enable_writes() {
    WRITES_ENABLED.store(true, std::sync::atomic::Ordering::SeqCst);
}

pub(crate) fn writes_enabled() -> bool {
    WRITES_ENABLED.load(std::sync::atomic::Ordering::SeqCst)
}

/// Что «записал» последний [`SystemConfig::save`] при заблокированной записи (память вместо диска).
static LAST_SAVED: Mutex<Option<String>> = Mutex::new(None);

/// Последний текст [`SystemConfig::save`] при заблокированной записи; `None` — не сохраняли.
#[doc(hidden)]
#[must_use]
pub fn last_saved_text() -> Option<String> {
    LAST_SAVED.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Забывает память «записи» (начало изолированного теста).
#[doc(hidden)]
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub fn forget_last_saved() {
    *LAST_SAVED.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Папка общих настроек порта (`port.cfg`, `keys.cfg`; `options::port_config`), если общий файл уже есть; `None` — `port.*` и клавиши по-старому в [`config_dir`] игры. Папку пользователя можно подменить `KDR_USER_DIR`.
#[must_use]
pub fn port_dir() -> Option<PathBuf> {
    options::port_config::active_dir_in(options::port_config::dir().as_deref())
}

/// Общий файл порта (`<папка пользователя>/port.cfg`), если он есть ([`port_dir`]).
#[must_use]
pub fn port_file_path() -> Option<PathBuf> {
    port_dir().map(|dir| options::port_config::path_in(&dir))
}

/// Файл раскладки клавиш: общий (папка пользователя), если перенос сделан, иначе рядом с `system.cfg` игры.
#[must_use]
pub fn keys_file_path() -> PathBuf {
    options::keymap::keys_path(&port_dir().unwrap_or_else(config_dir))
}

/// Один раз создаёт общий файл порта из настроек последней выбранной установки (`options::port_config::migrate_in`). Только при включённой записи.
fn migrate_port_config() {
    if !writes_enabled() {
        return;
    }
    let root = GAME_ROOT.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let Some(dir) = options::port_config::dir() else {
        return;
    };
    match options::port_config::migrate_in(&dir, root.as_deref()) {
        Ok(done) => {
            if let Some(line) = done.describe(&options::port_config::path_in(&dir)) {
                eprintln!("kdrport: {line}");
            }
        }
        Err(error) => eprintln!(
            "kdrport: общие настройки порта не созданы ({error}); port.* остаются в system.cfg игры"
        ),
    }
}

/// [`config_dir`]`().join("system.cfg")` — путь, который читает [`SystemConfig::load`] и пишет [`SystemConfig::save`].
#[must_use]
pub fn file_path() -> PathBuf {
    config_dir().join("system.cfg")
}

/// Один раз переносит настройки ремастера в файл порта: нового `system.cfg` ещё нет, а профильный
/// есть — копия (старый остаётся). Только при включённой записи ([`enable_writes`]) и когда порт
/// пишет в каталог игры: при запасном профильном пути копировать некуда.
fn migrate_profile_config() {
    if !writes_enabled() {
        return;
    }
    let target = file_path();
    let source = profile_config_dir().join("system.cfg");
    if target == source || target.exists() || !source.is_file() {
        return;
    }
    match std::fs::copy(&source, &target) {
        Ok(_) => eprintln!(
            "kdrport: system.cfg перенесён из профиля ({}) в каталог игры ({})",
            source.display(),
            target.display()
        ),
        Err(error) => eprintln!("kdrport: не удалось перенести system.cfg из профиля ({error})"),
    }
}

/// ≙ `dword_70D90C`, ЕДИНЫЙ реестр настроек процесса: читает `sub_48F550`, пишут `sub_48FC80`/`sub_48FFC0`,
/// засевает `sub_4908A0` (56 умолчаний), целиком сбрасывает в файл `sub_48F120`.
static REGISTRY: OnceLock<Mutex<SystemConfig>> = OnceLock::new();

/// Реестр настроек процесса; файл `system.cfg` грузится при первом обращении.
///
/// Экземпляр должен быть ОДИН: иначе `shell::app::run` отдавал сценам клоны и при выходе записывал
/// свой устаревший клон, затирая только что записанное экраном опций. Мутировать настройки — только
/// через него; `SystemConfig`, переданный по ссылке подсистеме, остаётся значением (тестируется без глобала).
#[must_use]
pub fn registry() -> &'static Mutex<SystemConfig> {
    REGISTRY.get_or_init(|| Mutex::new(SystemConfig::load()))
}

/// Явно засевает [`registry`] ≙ `sub_4908A0` + наложение файла до любого чтения; вызывается один раз из
/// [`crate::shell::app::run`] и фиксирует реестр в тестах.
pub fn init_registry(config: SystemConfig) {
    // Снимок «что сейчас в файле» для слияния правок ([`super::config_sync`]).
    super::config_sync::begin(&config);
    match REGISTRY.get() {
        Some(lock) => *lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = config,
        None => {
            // Проигравшая гонка означала бы два одновременных запуска оболочки; в однопоточной оболочке не бывает.
            let _ = REGISTRY.set(Mutex::new(config));
        }
    }
}

/// Реестр, если он УЖЕ засеян ([`init_registry`] зовёт оболочка на старте): горячие места (кадр, выбор способа вывода) не должны сами грузить `system.cfg` с диска и мигрировать профиль — в тестах без запуска оболочки это гонка с тестами путей. Не засеян — значения идут из зарегистрированных умолчаний.
fn seeded_registry() -> Option<&'static Mutex<SystemConfig>> {
    REGISTRY.get()
}

/// Флажок из реестра процесса без клона всего конфига: для горячих мест ([`MENU_BLUR_KEY`], [`LOADING_NATIVE_KEY`]); отравление игнорируется; реестр не засеян — умолчание ключа ([`seeded_registry`]).
#[must_use]
pub fn registry_flag(key: &str) -> bool {
    match seeded_registry() {
        Some(lock) => lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .flag(key),
        None => matches!(registered_default(key), Some(Setting::Int(value)) if value != 0),
    }
}

/// Прочитать несколько значений реестра за один заход (без клона конфига); реестр не засеян — читается конфиг с умолчаниями ([`seeded_registry`]).
pub fn with_registry<R>(read: impl FnOnce(&SystemConfig) -> R) -> R {
    match seeded_registry() {
        Some(lock) => read(&lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner())),
        None => read(&SystemConfig::default()),
    }
}

/// Целое из реестра процесса: см. [`registry_flag`].
#[must_use]
pub fn registry_int(key: &str) -> i64 {
    match seeded_registry() {
        Some(lock) => lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .int(key),
        None => match registered_default(key) {
            Some(Setting::Int(value)) => value,
            _ => 0,
        },
    }
}

/// Строка из реестра процесса: см. [`registry_flag`].
#[must_use]
pub fn registry_text(key: &str) -> String {
    match seeded_registry() {
        Some(lock) => lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .text(key)
            .to_owned(),
        None => match registered_default(key) {
            Some(Setting::Str(value)) => value.to_owned(),
            _ => String::new(),
        },
    }
}

/// Снимок [`registry`] для тех, кому нужно значение (загрузчик уровня держит один на карту); отравление игнорируется.
#[must_use]
pub fn registry_snapshot() -> SystemConfig {
    registry()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
}

/// ≙ `dword_6F3640`: гамма, на которой СЕЙЧАС работает ДВИЖОК (НЕ `system.video.gamma` реестра).
///
/// `sub_4ACDA0` (`0x4acda0`) зажимает аргумент в `[GAMMA_MIN, GAMMA_MAX]`, сохраняет здесь, строит
/// 256-значную кривую и грузит `IDirectDrawGammaControl::SetGammaRamp`. Вызывающие:
///
/// * слайдер `sub_480740` — только движок, БЕЗ записи в реестр (`logic::options`): на экране сразу,
///   реестр держит старое;
/// * `OptionsUpdater` `sub_409FC0` — `sub_48FFC0("system.video.gamma", v)` И `sub_4ACDA0(v)`:
///   `ok`/`cancel` двигают оба;
/// * загрузка (`sub_4AE070`) засевает из реестра без масштаба.
///
/// Решая по реестру, порт ничего не показал бы при перетаскивании и оставил бы новую картинку после
/// `cancel`: отдельная ячейка. Начало `1.0`: `.data` `0x6F3640` (`00 00 80 3f`) — тождественная
/// кривая. Биты в атомике (читается раз в кадр, пишется экраном опций).
static ENGINE_GAMMA: AtomicU32 = AtomicU32::new(0x3f80_0000);

/// Гамма движка (`ENGINE_GAMMA`); уже зажата, годна как знаменатель показателя.
#[must_use]
pub fn engine_gamma() -> f32 {
    f32::from_bits(ENGINE_GAMMA.load(Ordering::Relaxed))
}

/// ≙ `sub_4ACDA0`: зажать и передать движку. Зажим оригинала (`0x4acdb5`/`0x4acdce` пишут `0x3f000000`/
/// `0x40c00000` — `0.5f`/`6.0f`) применяется ДО записи. Аппаратной кривой у порта нет: она
/// считается аналитически в `level/present_blit.wgsl`, который читает значение раз в кадр.
pub fn set_engine_gamma(value: f32) {
    // Ветки оригинала `a3 >= 0.5`, затем `a3 <= 6.0`: `NaN` попал бы в нижнюю и дал `0.5`, а `clamp`
    // пропускает `NaN`. Недостижимо (источник — слайдер или разобранный float).
    let clamped = value.clamp(GAMMA_MIN, GAMMA_MAX);
    ENGINE_GAMMA.store(clamped.to_bits(), Ordering::Relaxed);
    // Это и есть вызов `SetGammaRamp`: кривая оригинала живёт в ДИСПЛЕЕ и покрывает меню, диалог настроек и
    // ролики так же, как 3D-кадр. Порт рисует их разными презентерами, значение должно дойти до обоих:
    // уровень читает его через `GameScene::refresh_live_settings`, сцены-холсты — через blit `skin_ui`.
    if let Some(sink) = GAMMA_SINK.get() {
        sink(clamped);
    }
}

/// Приёмник гаммы движка: слой `core` не знает презентера, поэтому хост (оболочка или стенд)
/// ставит его один раз ([`install_gamma_sink`]), а [`set_engine_gamma`] отдаёт ему зажатое значение.
static GAMMA_SINK: std::sync::OnceLock<fn(f32)> = std::sync::OnceLock::new();

/// Поставить приёмник гаммы (повторный вызов ничего не меняет). Хосты зовут его ДО первого
/// [`set_engine_gamma`], иначе значение осядет только в ячейке движка.
pub fn install_gamma_sink(sink: fn(f32)) {
    let _ = GAMMA_SINK.set(sink);
}

impl SystemConfig {
    /// Цикл разбора `sub_48F810` с `read_key`/`read_value` как у оригинала: неудача чтения ключа
    /// кончает ВЕСЬ разбор; неудача чтения значения теряет вставку строки без отката курсора, поэтому
    /// одна битая строка глотает остальное (три особенности — в `//!` модуля).
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let buf = text.as_bytes();
        let mut pos = 0usize;
        let mut kv = HashMap::new();
        while let Some(key) = read_key(buf, &mut pos) {
            if let Some(value) = read_value(buf, &mut pos) {
                let upgraded = options::catalog::upgrade_autosave_name_template(&key, &value);
                if upgraded == value {
                    kv.insert(key, value);
                } else {
                    kv.insert(key, upgraded.to_owned());
                }
            }
            // Неудачное значение не перечитывается как ключ: `sub_48F810` возвращается к началу цикла, `pos`
            // уже съеден скан-ом `read_value`.
        }
        // {ОТСТ решение владельца} Файл прежнего порта нёс `system.video.windowed`: его значение переезжает в режим окна, если режима ещё нет.
        if !kv.contains_key(WINDOW_MODE_KEY) {
            if let Some(windowed) = kv
                .get("system.video.windowed")
                .and_then(|value| value.parse::<i64>().ok())
            {
                kv.insert(
                    WINDOW_MODE_KEY.to_owned(),
                    i64::from(windowed == 0).to_string(),
                );
            }
        }
        Self { kv }
    }

    /// Загружает из [`file_path`]; нет файла или не читается — пустой конфиг (все ключи — умолчания).
    #[must_use]
    pub fn load() -> Self {
        // Запись заблокирована (тесты, стенд): круг «сохранил → перечитал» идёт через память, а
        // файл машины не читается вовсе — иначе итог теста зависел от настроек владельца
        // (`game.mod "vz_grenades"` подменял `unit_inv.txt`, и тест чисел боя краснел только у
        // него). Без сохранённого в памяти — умолчания движка.
        if !writes_enabled() {
            return last_saved_text().map_or_else(Self::default, |text| Self::parse(&text));
        }
        migrate_profile_config();
        migrate_port_config();
        let mut config = match std::fs::read_to_string(file_path()) {
            Ok(s) => Self::parse(&s),
            Err(_) => Self::default(),
        };
        // Для `port.*` общий файл главнее файла игры (`options::port_config`).
        if let Some(port) = port_file_path().and_then(|path| std::fs::read_to_string(path).ok()) {
            config.overlay_port(&Self::parse(&port));
        }
        config
    }

    /// `port.*` берутся из `port` (общий файл), прежние `port.*` убираются.
    pub fn overlay_port(&mut self, port: &SystemConfig) {
        self.kv
            .retain(|key, _| !options::port_config::is_port_key(key));
        for (key, value) in &port.kv {
            if options::port_config::is_port_key(key) {
                self.kv.insert(key.clone(), value.clone());
            }
        }
    }

    /// Те же ключи, только из `scope` (сравнение снимков одного файла).
    #[must_use]
    pub(crate) fn restricted_to(&self, scope: options::port_config::Scope) -> SystemConfig {
        SystemConfig {
            kv: self
                .kv
                .iter()
                .filter(|(key, _)| scope.contains(key))
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect(),
        }
    }

    /// `sub_48F120` (`0x48F120`): писатель движка байт в байт. `fopen(path, "wt")`, затем ВСЕ
    /// зарегистрированные ключи (`DEFAULTS` и порт-ключи [`PORT_DEFAULTS`], лексикографически — как обходит `std::map<string,...>`), по
    /// строке `key "value"\r\n` (`"wt"` превращает `\n` в `\r\n`; возвращается именно он). Значение — из
    /// `self`, если файл нёс ключ, иначе зарегистрированное умолчание ([`Self::int`]/[`Self::float`]/[`Self::text`]).
    #[must_use]
    pub fn serialize(&self) -> Vec<u8> {
        self.serialize_in(options::port_config::Scope::All)
    }

    /// [`Self::serialize`] только для ключей `scope`: файл игры без `port.*`, общий файл — только они (`options::port_config`).
    #[must_use]
    pub fn serialize_in(&self, scope: options::port_config::Scope) -> Vec<u8> {
        let mut keys: Vec<&str> = DEFAULTS
            .iter()
            .chain(PORT_DEFAULTS)
            .map(|(key, _)| *key)
            .filter(|key| scope.contains(key))
            .collect();
        // {ОТСТ решение владельца} Чужие ключи файла (их знает только более новая игра или `Options`, либо рукотворная правка) не теряются при записи: оригинал `sub_48F120` пишет только зарегистрированные, порт добавляет прочитанные незнакомые. Снятые с поддержки ключи ([`RETIRED_KEYS`]) в файл больше не попадают.
        let mut unknown: Vec<&str> = self
            .kv
            .keys()
            .map(String::as_str)
            .filter(|key| registered_default(key).is_none() && !RETIRED_KEYS.contains(key))
            .filter(|key| scope.contains(key))
            .collect();
        keys.append(&mut unknown);
        keys.sort_unstable();
        let mut out = Vec::new();
        for key in keys {
            let line = match registered_default(key) {
                Some(Setting::Int(_)) => format!("{key} \"{}\"", self.int(key)),
                Some(Setting::Float(_)) => format!("{key} \"{:.6}\"", self.float(key)),
                Some(Setting::Str(_)) => format!("{key} \"{}\"", self.text(key)),
                None => format!("{key} \"{}\"", self.get_str(key).unwrap_or("")),
            };
            out.extend_from_slice(line.as_bytes());
            out.extend_from_slice(b"\r\n");
        }
        out
    }

    /// Пишет байты [`Self::serialize`] в [`file_path`], создавая каталог. `Shell::~Shell` (`sub_4AE740`)
    /// пишет файл безусловно при выходе; порт повторяет: [`crate::shell::app::run`] зовёт это после цикла
    /// событий.
    ///
    /// Диск трогается только после [`enable_writes`]; до того текст оседает в памяти ([`last_saved_text`]).
    pub fn save(&self) -> std::io::Result<()> {
        let text = self.serialize();
        if !writes_enabled() {
            *LAST_SAVED.lock().unwrap_or_else(|e| e.into_inner()) =
                Some(String::from_utf8_lossy(&text).into_owned());
            return Ok(());
        }
        let dir = config_dir();
        std::fs::create_dir_all(&dir)?;
        match port_file_path() {
            Some(port) => {
                use options::port_config::Scope;
                std::fs::write(dir.join("system.cfg"), self.serialize_in(Scope::Game))?;
                std::fs::write(port, self.serialize_in(Scope::Port))
            }
            None => std::fs::write(dir.join("system.cfg"), text),
        }
    }

    /// Тестовый шов: записать сериализацию по явному пути, минуя каталог игры.
    #[cfg(test)]
    pub(crate) fn save_to_for_test(&self, path: &std::path::Path) {
        std::fs::write(path, self.serialize()).unwrap();
    }

    /// Значение ключа в том виде, в каком его пишет [`Self::serialize`]: по нему сравниваются снимки.
    /// Сырые строки сравнивать нельзя: файл несёт `1.500000`, реестр после `set_float` — `1.5`.
    fn canonical(&self, key: &str) -> String {
        match registered_default(key) {
            Some(Setting::Int(_)) => self.int(key).to_string(),
            Some(Setting::Float(_)) => format!("{:.6}", self.float(key)),
            Some(Setting::Str(_)) => self.text(key).to_owned(),
            None => self.get_str(key).unwrap_or("").to_owned(),
        }
    }

    /// Ключи, значения которых у `self` и `other` различаются (по [`Self::canonical`]); снятые с поддержки не считаются.
    #[must_use]
    pub(crate) fn differing_keys(&self, other: &SystemConfig) -> Vec<String> {
        let mut keys: Vec<&String> = self.kv.keys().chain(other.kv.keys()).collect();
        keys.sort_unstable();
        keys.dedup();
        keys.into_iter()
            .filter(|key| !RETIRED_KEYS.contains(&key.as_str()))
            .filter(|key| self.canonical(key) != other.canonical(key))
            .cloned()
            .collect()
    }

    /// Переносит из `source` в `self` сырые значения перечисленных ключей (те, что в `source` есть).
    pub(crate) fn take_keys_from(&mut self, source: &SystemConfig, keys: &[String]) {
        for key in keys {
            if let Some(value) = source.kv.get(key) {
                self.kv.insert(key.clone(), value.clone());
            }
        }
    }

    /// `sub_48FC80` (`0x48FC80`): int-регистратор/писатель: все чекбоксы экрана опций и целые
    /// настройки (`push <value>; push <key ptr>; call 0x48fc80`), им же `sub_4908A0` регистрирует
    /// int-умолчание. Оригинал хранит типизированный узел `Options::XVar` `dword_70D90C`; порт —
    /// строку ([`Self::parse`]), int десятичным (`%s "%d"\n`).
    ///
    /// Оригинал ещё поднимает байт «конфиг грязный» `byte_70D8F8`; у порта [`Self::save`]
    /// безусловен (`docs/audit/recon-options-screen-apply.md` §7: флаг ставится 56 регистрациями
    /// `sub_4908A0` и не сбрасывается).
    pub fn set_int(&mut self, key: &str, value: i64) {
        self.kv.insert(key.to_owned(), value.to_string());
    }

    /// `sub_48FFC0` (`0x48FFC0`): float-регистратор/писатель, брат [`Self::set_int`] (`gamma`,
    /// `sensitivity`, `anispeed`, `camera_speed`, `effectsquality`). Хранится кратчайшая round-trip
    /// запись (`format!("{value}")`), НЕ `{:.6}` из `serialize` (шесть знаков — формат ФАЙЛА, `%s
    /// "%f"\n`, `sub_48F120`): иначе `set_float` → [`Self::get_float`] терял бы точность, а откат
    /// экрана опций сравнивает float реестра побитно.
    pub fn set_float(&mut self, key: &str, value: f32) {
        self.kv.insert(key.to_owned(), format!("{value}"));
    }

    /// Переносит в `self` ключи, которые реестр поменял между двумя наблюдениями: значение из `now` для
    /// каждого ключа, где `now` отличается от `seen`. Прочие ключи `self` не трогаются — так снимок,
    /// с которым загружен уровень (тест или съёмка мог закрепить свой), следует только за правками
    /// игрока. Удалений у реестра не бывает: писатели (`sub_48FC80`/`sub_48FFC0`) только вставляют.
    pub fn adopt_changes(&mut self, seen: &SystemConfig, now: &SystemConfig) {
        for (key, value) in &now.kv {
            if seen.kv.get(key) != Some(value) {
                self.kv.insert(key.clone(), value.clone());
            }
        }
    }

    pub fn get_str(&self, key: &str) -> Option<&str> {
        self.kv.get(key).map(String::as_str)
    }
    pub fn get_int(&self, key: &str) -> Option<i64> {
        self.get_str(key).and_then(|s| s.parse().ok())
    }
    pub fn get_bool(&self, key: &str) -> Option<bool> {
        self.get_int(key).map(|n| n != 0)
    }
    pub fn get_float(&self, key: &str) -> Option<f32> {
        self.get_str(key).and_then(|s| s.parse().ok())
    }

    /// `sub_48F550`, чтение int: значение файла, иначе зарегистрированное `sub_4908A0`; `0` для ключа,
    /// которого не видел ни один регистратор (у оригинала ответа тоже нет).
    #[must_use]
    pub fn int(&self, key: &str) -> i64 {
        self.get_int(key).unwrap_or(match registered_default(key) {
            Some(Setting::Int(n)) => n,
            Some(Setting::Float(f)) => f as i64,
            _ => 0,
        })
    }

    #[must_use]
    pub fn flag(&self, key: &str) -> bool {
        self.int(key) != 0
    }

    #[must_use]
    pub fn float(&self, key: &str) -> f32 {
        self.get_float(key)
            .unwrap_or(match registered_default(key) {
                Some(Setting::Float(f)) => f,
                Some(Setting::Int(n)) => n as f32,
                _ => 0.0,
            })
    }

    #[must_use]
    pub fn text(&self, key: &str) -> &str {
        match self.get_str(key) {
            Some(value) => value,
            None => match registered_default(key) {
                Some(Setting::Str(value)) => value,
                _ => "",
            },
        }
    }

    /// Окно порта ([`WindowConfig`]): размер в логических точках, зажатый в границы («по экрану», если хоть одна сторона `0`), режим и флажки. Режим вне `0..=2` — окно.
    #[must_use]
    pub fn window(&self) -> WindowConfig {
        let clamp = |key: &str, min: u32, max: u32| {
            u32::try_from(self.int(key).clamp(i64::from(min), i64::from(max))).unwrap_or(min)
        };
        let by_screen = options::port_config::size_is_by_screen(
            self.int(WINDOW_WIDTH_KEY),
            self.int(WINDOW_HEIGHT_KEY),
        );
        WindowConfig {
            size: (!by_screen).then(|| {
                (
                    clamp(WINDOW_WIDTH_KEY, WINDOW_MIN_SIZE.0, WINDOW_MAX_SIZE.0),
                    clamp(WINDOW_HEIGHT_KEY, WINDOW_MIN_SIZE.1, WINDOW_MAX_SIZE.1),
                )
            }),
            mode: match self.int(WINDOW_MODE_KEY) {
                1 => WindowMode::Borderless,
                2 => WindowMode::Exclusive,
                _ => WindowMode::Windowed,
            },
            maximized: self.flag(WINDOW_MAXIMIZED_KEY),
        }
    }

    pub fn video(&self) -> VideoConfig {
        let d = VideoConfig::default();
        VideoConfig {
            windowed: self.window().mode == WindowMode::Windowed,
            lightmaps: self
                .get_bool("system.video.lightmaps")
                .unwrap_or(d.lightmaps),
            gamma: self
                .get_float("system.video.gamma")
                .unwrap_or(d.gamma)
                .clamp(GAMMA_MIN, GAMMA_MAX),
            effects_quality: self
                .get_float("system.video.effectsquality")
                .unwrap_or(d.effects_quality)
                .clamp(EFFECTS_QUALITY_MIN, EFFECTS_QUALITY_MAX),
            shadow_rate: self
                .get_float("system.video.shadowrate")
                .unwrap_or(d.shadow_rate)
                .max(SHADOW_RATE_MIN),
        }
    }
}

/// Тестовая обвязка записи настроек. Кнопка `ok` `shell::options_screen` кончается
/// [`SystemConfig::save`] (`sub_4811A0` -> `sub_48F120`); запись на диск в тестах заблокирована
/// ([`enable_writes`] не зовут), «записанное» оседает в памяти ([`last_saved_text`]). Охранник
/// [`ScratchConfigDir`] чистит эту память на входе и выходе и держит [`lock_env`], чтобы параллельные
/// тесты не видели «запись» друг друга.
#[cfg(test)]
pub(crate) mod testing {
    /// Один замок на все тесты, трогающие память «записи» (она глобальна на процесс).
    static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// [`ENV_LOCK`] без учёта отравления: упавший посторонний тест не должен ронять остальные.
    pub(crate) fn lock_env() -> std::sync::MutexGuard<'static, ()> {
        ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn unique_scratch_dir(label: &str) -> std::path::PathBuf {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "kdgame-config-test-{label}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    /// Включает запись на диск на время `body` (тесты миграции); вызывающий держит [`lock_env`].
    pub(crate) fn with_writes(body: impl FnOnce()) {
        super::WRITES_ENABLED.store(true, std::sync::atomic::Ordering::SeqCst);
        body();
        super::WRITES_ENABLED.store(false, std::sync::atomic::Ordering::SeqCst);
    }

    /// Изоляция одного теста, достигающего `ok`: пустая память «записи» до и после; диск не трогается.
    pub(crate) struct ScratchConfigDir {
        _env: std::sync::MutexGuard<'static, ()>,
    }

    impl ScratchConfigDir {
        pub(crate) fn new(_label: &str) -> Self {
            let env = lock_env();
            super::forget_last_saved();
            Self { _env: env }
        }

        /// Что «записано» на диск (в памяти): `None` — ещё ничего не писали.
        pub(crate) fn saved(&self) -> Option<String> {
            super::last_saved_text()
        }
    }

    impl Drop for ScratchConfigDir {
        fn drop(&mut self) {
            super::forget_last_saved();
        }
    }
}

#[cfg(test)]
mod tests;
