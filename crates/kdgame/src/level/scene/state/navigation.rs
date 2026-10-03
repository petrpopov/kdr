use crate::level::scene::*;

/// Навигация: режим карты, эпизод, карта, флаги и посещённые уровни.
pub(in crate::level::scene) struct Navigation {
    /// Модальное описание флага (`FlagDescScreen`, `sub_45DCF0`); `None`, пока игрок не кликнул по маркеру карты. Пока висит — ест весь ввод (`45F7E0`).
    pub(in crate::level::scene) flag_desc: Option<FlagDescWindow>,
    /// Нажатие на `ok` модального окна; закрывает только отпускание над той же кнопкой (`sub_45EA50`, фаза 3).
    pub(in crate::level::scene) flag_desc_ok_pressed: bool,
    /// Режим карты NavigationSheet: `sub_471BB0` кнопки `localmap`/`citymap`, показ `sub_472980(0|1)`; конструктор `sub_46F5B0` зажигает `localmap` (`this+124 = 1`), поэтому старт — 0.
    pub(in crate::level::scene) mode: usize,
    /// Карта эпизода (`MapEpisode<эпизод+1>`, runtime-диалог `sub_471FB0`), разобранная в виджеты для рисования и кликов по меткам уровней.
    pub(in crate::level::scene) episode: Option<EpisodeMap>,
    /// Реестр карт — имена уровней, где побывал игрок ≙ список синглтона `0x70FC14` (`sub_52B920`).
    /// `sub_52C870` наполняет его на КАЖДОМ входе в уровень (`UsualLevelEnter`, `0x510A51`): имя в списке — no-op, новое — push_back и `sub_57CBF0()`.
    /// Переезжает между уровнями в [`Incoming::maps`]; новая игра сносит (`sub_50E530`).
    pub(in crate::level::scene) visited_levels: Vec<String>,
    /// «Появилась новая карта» ≙ `byte_70FC20`: взводится новым именем ([`Self::visited_levels`]), гасится активацией листа navigation кликом по вкладке (`sub_591650`);
    /// от него [`GameScene::navigation_update_lit`] (предикат `sub_58D9E0` → `sub_52D190`).
    pub(in crate::level::scene) dirty: bool,
    /// Локальная карта вкладки navigation — `Levels/<уровень>.tga`, считает [`GameScene::sync_in_game_screens`], рисуется в `level_map` (`sub_472980`, ветка localmap).
    pub(in crate::level::scene) map: Option<String>,
    /// Точки [`NAVIGATION_FLAG_TABLE`] текущего уровня — маркеры `Levels/Flags/<цвет>_n.tga` в координатах картинки карты [ДАН].
    pub(in crate::level::scene) flags: Vec<NavigationFlag>,
    /// Полная таблица [`NAVIGATION_FLAG_TABLE`], прочитанная лениво один раз.
    pub(in crate::level::scene) flag_rows: Option<Vec<NavigationFlagRow>>,
}
