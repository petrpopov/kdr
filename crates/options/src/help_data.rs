//! Данные справки по настройкам (`docs/wiki/`): когда ключ подействует и короткий текст справки.
//!
//! Подпись, умолчание, диапазон, группа и «есть ли в оригинале» берутся из каталога ([`crate::catalog::OPTIONS`]); здесь только то, чего в нём нет. Сверка с кодом:
//! * «когда подействует» — те же сроки называет консольная `set` игры (`kdgame::level::scene::console`), она берёт их отсюда ([`Apply::console_text`]);
//! * тест `every_option_has_help` следит, чтобы у каждого ключа каталога была запись.

/// Когда правка ключа доходит до игры.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Apply {
    /// Сразу, пока игра идёт.
    Now,
    /// Со следующей загруженной карты.
    NextMap,
    /// Со следующего показа экрана загрузки.
    NextLoad,
    /// Со следующего перехода на другую карту.
    NextTransition,
    /// Только в новой игре.
    NewGame,
    /// После перезапуска игры.
    Restart,
}

impl Apply {
    /// Короткий ответ для справки.
    #[must_use]
    pub fn title(self) -> &'static str {
        match self {
            Apply::Now => "сразу",
            Apply::NextMap => "со следующей карты",
            Apply::NextLoad => "со следующей загрузки уровня",
            Apply::NextTransition => "со следующего перехода на другую карту",
            Apply::NewGame => "только в новой игре",
            Apply::Restart => "после перезапуска игры",
        }
    }

    /// Фраза, которой консольная `set` отвечает игроку (не менять без правки теста игры: ответы консоли закреплены тестами).
    #[must_use]
    pub fn console_text(self) -> &'static str {
        match self {
            Apply::Now => "действует сразу",
            Apply::NextMap => "действует со следующей карты",
            Apply::NextLoad => "действует со следующей загрузки",
            Apply::NextTransition => "действует со следующего перехода на карту",
            Apply::NewGame => "действует только в новой игре",
            Apply::Restart => "действует после перезапуска игры",
        }
    }
}

/// Справка по одному ключу.
#[derive(Clone, Copy, Debug)]
pub struct Help {
    pub key: &'static str,
    pub apply: Apply,
    /// Текст справки вместо короткой подсказки каталога (пусто — подсказки достаточно).
    pub details: &'static str,
}

const fn h(key: &'static str, apply: Apply, details: &'static str) -> Help {
    Help {
        key,
        apply,
        details,
    }
}

use Apply::{NewGame, NextLoad, NextMap, NextTransition, Now, Restart};

const HIDDEN_NOTE: &str = "Выключено — камера не показывает тех, кого не видно.";

/// Все записи справки, по алфавиту ключей (как каталог).
pub const HELP: &[Help] = &[
    h(
        "game.animaquality",
        NextMap,
        "Чем выше, тем ровнее персонажи поворачиваются на месте. На скорость не влияет.",
    ),
    h(
        "game.anispeed",
        Now,
        "Во сколько раз быстрее или медленнее движутся персонажи.",
    ),
    h("game.camera_speed", Now, ""),
    h("game.dynamic_lights", Now, ""),
    h(
        "game.environment",
        NextMap,
        "Небо и дали за краем карты. Выключено — там пусто.",
    ),
    h("game.helper", Now, ""),
    h(
        "game.hidden_movement.civilian_humans_traders.move",
        Now,
        HIDDEN_NOTE,
    ),
    h(
        "game.hidden_movement.civilian_humans_traders.shoot",
        Now,
        HIDDEN_NOTE,
    ),
    h(
        "game.hidden_movement.civilian_vehicles.move",
        Now,
        HIDDEN_NOTE,
    ),
    h(
        "game.hidden_movement.civilian_vehicles.shoot",
        Now,
        HIDDEN_NOTE,
    ),
    h("game.hidden_movement.enemy_related.move", Now, ""),
    h("game.hidden_movement.enemy_related.shoot", Now, ""),
    h("game.hidden_movement.friend_related.move", Now, HIDDEN_NOTE),
    h(
        "game.hidden_movement.friend_related.shoot",
        Now,
        HIDDEN_NOTE,
    ),
    h(
        "game.hidden_movement.neutral_related.move",
        Now,
        HIDDEN_NOTE,
    ),
    h(
        "game.hidden_movement.neutral_related.shoot",
        Now,
        HIDDEN_NOTE,
    ),
    h("game.mark_path", Now, ""),
    h("game.mark_wave_front", Now, ""),
    h("game.marks_on_walls", Now, ""),
    h(
        "game.mod",
        Restart,
        "Папка модификации в `Mods/`. Пусто — обычная игра.",
    ),
    h("game.movies", Now, ""),
    h("game.sound.ambientvol", Now, ""),
    h("game.sound.effectsvol", Now, ""),
    h("game.sound.musicvol", Now, ""),
    h("game.sound.voicesvol", Now, ""),
    h("game.type", NewGame, ""),
    h(
        "port.console.enabled",
        Now,
        "~ открывает консоль. Без режима разработчика работают только безопасные команды.",
    ),
    h(
        "port.debug.enabled",
        Now,
        "Читы, консоль, снимок сцены, осмотр хекса под курсором.",
    ),
    h(
        "port.hd_art",
        NextLoad,
        "1 — HD-картинки, 0 — оригинальные. Нет HD-файла — оригинал. Меню (главное, настройки, видео, титры, сейвы, вопрос) при HD-арте занимает всё окно по высоте (4:3, поля размыты); текст рисуется HD-глифами. Готовый HD-атлас шрифта — `kdrport_hd/<игра>/fonts/<имя>.tga` ровно в 4 раза больше атласа; без него атлас строится увеличением оригинала. В уровне HD-картинки (панели, иконки, курсоры, портреты) и HD-шрифты рисуются сглаженно, а режим «Авто» масштаба интерфейса берёт нецелый множитель. Ролики (сюжетные, заставки, петли меню) — `kdrport_hd/<игра>/<путь>.mkv` (AV1 и звук FLAC), фильмы растягиваются на всё окно.",
    ),
    h("port.loading.blur_background", NextLoad, ""),
    h(
        "port.loading.native_size",
        NextLoad,
        "Картинка загрузки 1:1 по центру. Выключено — растягивается целым множителем.",
    ),
    h(
        "port.log.enabled",
        Restart,
        "Лог пишется в папку `kdrport_logs/` рядом с игрой. При ошибке пришлите эту папку.",
    ),
    h("port.menu.blur_background", Now, ""),
    h(
        "port.menu.blur_brightness",
        Now,
        "100 — яркость самой картинки, 20 — совсем тёмный фон.",
    ),
    h(
        "port.menu.native_size",
        Now,
        "Меню 1:1 по центру: мельче, но без ступенек. Выключено — растягивается целым множителем.",
    ),
    h("port.overlay.fps_shown", Now, ""),
    h("port.overlay.stats_shown", Now, ""),
    h("port.sound.hover_fallback", Now, ""),
    h(
        "port.ui.scale",
        Now,
        "«Авто» с HD-картинками (опция port.hd_art) вписывает интерфейс нецелым множителем: в 2560×1440 это ×1,31 вместо ×1. Без HD-файлов, а также режимы ×1…×4 и «Как в системе» — только целый множитель.",
    ),
    h(
        "port.video.scale3d",
        Now,
        "100 — полное разрешение, 50 — вдвое меньше по каждой стороне (в четыре раза меньше работы видеокарты).",
    ),
    h(
        "port.window.height",
        Restart,
        "0 — по экрану. Меньше — быстрее.",
    ),
    h("port.window.maximized", Restart, ""),
    h("port.window.mode", Restart, ""),
    h("port.window.remember_size", Now, ""),
    h("port.window.width", Restart, "0 — по экрану."),
    h("port.yolo.auto_sort", Now, ""),
    h("port.yolo.autosave_level", Now, ""),
    h("port.yolo.autosave_level_name", Now, ""),
    h("port.yolo.autosave_turn", Now, ""),
    h("port.yolo.autosave_turn_name", Now, ""),
    h("port.yolo.big_squad", Now, ""),
    h("port.yolo.board_trams", Now, ""),
    h("port.yolo.buy_to_backpack", Now, ""),
    h("port.yolo.carry_robots", NextTransition, ""),
    h("port.yolo.carry_transport", NextTransition, ""),
    h("port.yolo.close_open_doors", Now, ""),
    h("port.yolo.concurrent_orders", Now, ""),
    h("port.yolo.debug_port", Restart, ""),
    h("port.yolo.disarmed_driver", Now, ""),
    h(
        "port.yolo.door_speed",
        Now,
        "100 — обычная скорость, 400 — вчетверо быстрее.",
    ),
    h("port.yolo.enabled", Now, ""),
    h("port.yolo.fps_counter", Now, ""),
    h("port.yolo.game_stats", Now, ""),
    h("port.yolo.hide_ai_brawl", Now, ""),
    h("port.yolo.implant_extraction", Now, ""),
    h("port.yolo.keep_vehicles", NextTransition, ""),
    h("port.yolo.map_banner", Now, ""),
    h("port.yolo.map_banner_seconds", Now, ""),
    h("port.yolo.modern_explosions", Now, ""),
    h("port.yolo.modern_glass", NextMap, ""),
    h("port.yolo.music_no_heavy", Now, ""),
    h("port.yolo.music_peace_only", Now, ""),
    h("port.yolo.object_labels", Now, ""),
    h("port.yolo.open_doors_on_way", Now, ""),
    h("port.yolo.pathfinding", Now, ""),
    h("port.yolo.peace_hide_move_cost", Now, ""),
    h("port.yolo.push_ally", Now, ""),
    h("port.yolo.quiet_quests", Now, ""),
    h("port.yolo.run_accuracy_penalty", Now, ""),
    h("port.yolo.script_doors_no_wait", Now, ""),
    h("port.yolo.skip_cutscenes", Now, ""),
    h("port.yolo.sort_hotkey", Now, ""),
    h("port.yolo.squad_group", Now, ""),
    h("port.yolo.stray_kills_no_grudge", Now, ""),
    h("port.yolo.undo_move", Now, ""),
    h("port.yolo.voice_command_chance", Now, ""),
    h("port.yolo.voice_lazy_npc_chance", Now, ""),
    h("port.yolo.voice_lazy_player_chance", Now, ""),
    h("port.yolo.voice_miss_chance", Now, ""),
    h("port.yolo.voice_one_at_a_time", Now, ""),
    h("system.input.sensitivity", Now, ""),
    h("system.sound.themes", Now, ""),
    h("system.video.effectsquality", NextMap, ""),
    h("system.video.gamma", Now, ""),
    h("system.video.lightmaps", NextMap, ""),
    h("system.video.reflection", NextMap, ""),
    h("system.video.shadowquality", NextMap, ""),
    h("system.video.shadowrate", NextMap, ""),
];

/// Ключи, которые показывает внутриигровое окно настроек (его «ОК» пишет их в реестр и в файл): 25 ключей оригинала (`kdgame::logic::ui::options`).
pub const IN_GAME_WINDOW_KEYS: &[&str] = &[
    "game.anispeed",
    "game.camera_speed",
    "game.dynamic_lights",
    "game.environment",
    "game.hidden_movement.civilian_humans_traders.move",
    "game.hidden_movement.civilian_humans_traders.shoot",
    "game.hidden_movement.civilian_vehicles.move",
    "game.hidden_movement.civilian_vehicles.shoot",
    "game.hidden_movement.enemy_related.move",
    "game.hidden_movement.enemy_related.shoot",
    "game.hidden_movement.friend_related.move",
    "game.hidden_movement.friend_related.shoot",
    "game.hidden_movement.neutral_related.move",
    "game.hidden_movement.neutral_related.shoot",
    "game.mark_path",
    "game.mark_wave_front",
    "game.marks_on_walls",
    "game.sound.ambientvol",
    "game.sound.effectsvol",
    "game.sound.musicvol",
    "game.sound.voicesvol",
    "system.input.sensitivity",
    "system.video.effectsquality",
    "system.video.gamma",
    "system.video.shadowquality",
];

/// Справка по ключу.
#[must_use]
pub fn help(key: &str) -> Option<&'static Help> {
    HELP.iter().find(|entry| entry.key == key)
}
