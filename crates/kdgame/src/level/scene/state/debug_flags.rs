use crate::level::scene::*;

/// Отладка и читы: вселение в любого, диагностика выбора, бессмертные, путь читов и живые настройки.
pub(in crate::level::scene) struct DebugFlags {
    /// Отладка (`-possess-any` / `KeyP` вживую): обходит проверку [`crate::logic::squad::can_select`].
    pub(in crate::level::scene) possess_any: bool,
    /// Где чит-клавиша `D` ищет `cheats.txt` ([`GameScene::cheat_give_items`]). `None` — рабочий каталог процесса;
    /// переопределяет только тестовый шов `GameScene::debug_set_cheats_path`.
    pub(in crate::level::scene) cheats_path: Option<std::path::PathBuf>,
    /// Печатать ли диагностику в [`GameScene::select`] (по умолчанию да; `false` для тестов с массовым выбором, `GameScene::set_selection_diagnostics`).
    /// Отказ в [`GameScene::handle_tactical_click`] этим не гасится: у него свой фильтр [`Self::refused_selection_diagnostics`].
    pub(in crate::level::scene) selection_diagnostics: bool,
    /// Номера сущностей, для которых [`GameScene::handle_tactical_click`] уже печатал отказ «нельзя выбрать» (причина печатается один раз).
    /// Номер освобождается (`disappear`) и выдаётся заново `{ДИЗ 0x516EB7..0x516ECC}`, а новый жилец может быть другой команды,
    /// поэтому запись чистится при освобождении ([`GameScene::forget_body_number`]).
    pub(in crate::level::scene) refused_selection_diagnostics: BTreeSet<usize>,
    /// Режим «бога» headless-прогона: команды (`team`), чьи тела не падают ниже 1 ОЗ. Пишет [`GameScene::debug_god_mode`], читает [`GameScene::apply_bullet_arrival`].
    pub(in crate::level::scene) god_teams: HashSet<String>,
    /// Тела-исключения того же режима: защищаются поимённо.
    pub(in crate::level::scene) god_bodies: HashSet<usize>,
    /// Последние значения реестра, виденные [`GameScene::refresh_live_settings`]: правка из экрана опций доходит до уровня, а закреплённое тестом не затирается.
    pub(in crate::level::scene) live_settings: LiveSettings,
    /// Весь реестр, каким его видел последний кадр ([`GameScene::refresh_live_settings`]): по разнице с ним правки игрока переносятся в `LevelData::system_config`, с которым строится следующая карта.
    pub(in crate::level::scene) registry_seen: SystemConfig,
    /// Запрошенный снимок сцены ([`GameScene::request_scene_dump`]): `Some(весь уровень?)`; исполняет следующий кадр.
    pub(in crate::level::scene) scene_dump_requested: Option<bool>,
}

impl DebugFlags {
    /// Снятие номера с отладочных записей: только отказы выбора. `god_bodies` НЕ чистится.
    pub(in crate::level::scene) fn forget(&mut self, number: usize) {
        self.refused_selection_diagnostics.remove(&number);
    }
}
