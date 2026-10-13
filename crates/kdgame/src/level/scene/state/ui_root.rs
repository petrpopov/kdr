use crate::level::scene::*;

/// Интерфейс уровня: шрифты, HUD, ресурсы, экраны, формы, режим сцены и листы внутриигровых экранов (только данные).
pub(in crate::level::scene) struct UiRoot {
    /// ≙ `FontMgr` (`sub_4B89E0`, синглтон `dword_70E848`): каждое лицо `.mlf` загружается не более одного раза; пусто без каталога шрифтов (игра идёт без текста).
    /// Лицо выбирается ПО ИМЕНИ в `Scripts/interface/*.txt` (`sub_48DB70` спрашивает `text_font` виджета): один `GameScreen.txt` называет два (`oskar`, `mila_s`).
    pub(in crate::level::scene) fonts: crate::model::font_mgr::FontMgr,
    /// ≙ `GameScreen` (`sub_461C70`): HUD, шесть мониторов персон и окно сообщений ([`crate::level::hud::Hud`]); `None`, если `Scripts/interface/GameScreen.txt` нет или это не экран.
    pub(in crate::level::scene) hud: Option<crate::level::hud::Hud>,
    /// Картинки и атласы глифов для [`Self::hud`] и внутриигровых экранов; грузятся один раз, иконки оружия — по первой надобности.
    pub(in crate::level::scene) resources: crate::level::ui::UiResources,
    /// ≙ синглтон `sub_4816D0`: какой внутриигровой экран поверх HUD.
    pub(in crate::level::scene) screens: crate::logic::screens::Screens,
    /// ≙ `FormMgr` (`sub_54F5D0`, синглтон `dword_70FDE0`) и его занавес: экран скрытого движения, закрывающий мир на ходу компьютера.
    /// Поднимается из [`GameScene::pump_turn_ring`] на [`TurnEvent::Started`] не-игрока (≙ слот 1 vtable-2 `ComputerPlayer`, `sub_5574D0` → `FormMgr::enter_hm`),
    /// опускается на ходу игрока (`sub_556CA0`/`sub_557090` → `FormMgr::enter_game`).
    pub(in crate::level::scene) forms: crate::logic::hidden_movement_screen::FormMgr,
    /// ≙ счётчик `dword_711688` и состояние, которое меняют `sub_634BD0`/`sub_6350B0`: РЕЖИМ катсцены `sscene(...)` ([`crate::logic::script_scene::ScriptSceneMode`]).
    /// Поднимают и опускают только акты кампании ([`crate::logic::pol::world::ScriptWorld::enter_scene_mode`]), как у оригинала только `SceneLock`.
    pub(in crate::level::scene) scene_mode: crate::logic::script_scene::ScriptSceneMode,
    /// Размер устройства по последней отрисовке [`GameScene::interface_overlay`], от него меряются две полосы [`crate::logic::script_scene::ScriptSceneScreen`]
    /// (≙ `sub_493130`/`sub_493140` в конструкторе экрана). Засеян авторской базой.
    pub(in crate::level::scene) scene_mode_size: (i32, i32),
    /// Остальные пять экранов: каждый разобран из своего `Scripts/interface/*.txt`, ключ — [`GameScreenState::screen_name`](crate::logic::screens::GameScreenState::screen_name).
    /// Не загрузился — отсутствует, HUD рисуется как без открытого. Большинство пока КАРКАСЫ (построены, якорены, кликаются, рисуются);
    /// вкладки журнала — отдельная работа ([`crate::logic::trade`]); `InventoryScreen` — исключение, см. [`GameScene::inventory_layout`].
    pub(in crate::level::scene) in_game_screens: BTreeMap<String, crate::logic::interface::Screen>,
    /// Какой из [`Self::in_game_screens`] игрок открыл последним, чтобы `Esc` его закрыл: [`crate::logic::screens::Screens`] хранит ОДИН текущий экран без стека
    /// (получатель события `0xE` оригинала не читался).
    pub(in crate::level::scene) screen_page: usize,
    /// Кнопка открытого экрана, ЗАЖАТАЯ сейчас: `Button+0x40 == 1` (`Pushed`) у оригинала; отпускание по ней узнаёт, чьё действие выполнять.
    /// `{ДИЗ}` `sub_4BD3E0` (`0x4BD3E0`): НАЖАТИЕ ставит `Pushed` и только, действие (слот 48 хозяина) выполняет ОТПУСКАНИЕ, возвращая `Selected`;
    /// иначе окно реплики закрывалось в том же кадре и нажатую картинку никто не успевал показать.
    /// Пара `(лист-диспетчер, виджет)`: вложенный лист журнала диспетчится СВОИМ именем.
    pub(in crate::level::scene) armed_screen_button: Option<(String, String)>,
    /// ≙ `WidgetSoundMgr::Player` (синглтон `dword_70D8D8`, {ДИЗ 0x48C830}): тот же проигрыватель блоков `interface.seng`, что у меню, но для виджетов ИГРОВЫХ экранов (журнал, окно реплики, инвентарь, торговля): колонки `button_sound_*` кнопок и `static_sound_click` статиков, разбор мыши — [`crate::shell::scenes::widget_mouse_sounds`].
    pub(in crate::level::scene) widget_sounds: crate::shell::scenes::WidgetSoundPlayer,
    /// Предмет, чью карточку показывает `DescriptionScreen`: `DescDlg` (`sub_54F8F0`) получает предмет аргументом и читает карточку из него, а не из «оружия в руках»; ставит открыватель ([`GameScene::open_description_of`]).
    pub(in crate::level::scene) description_item: Option<crate::logic::carried::Carried>,
    /// Какой экран лежал ПОД окном описания (инвентарь или торговля), чтобы закрытие описания вернуло его, а не сбросило всё в HUD. {ВЫВОД ПОРТА}: `Screens::show` стека не имеет; открыватель `sub_550410` кладёт `DescDlg` вторым слоем формы поверх, и Esc `DescDlg` (`sub_54F770`) гасит только его.
    pub(in crate::level::scene) description_return: Option<crate::logic::screens::GameScreenState>,
    /// Какой экран лежал ПОД биографией героя (`HeroInfoScreen`), чтобы закрытие вернуло его. {ДИЗ} `sub_45E4C0`: биография — не `Screens::show`, а вложенный цикл `ModalLoop`: прячет братьев (лист персонажа), показывает себя, крутит ввод, по выходу возвращает братьям прежнюю видимость.
    pub(in crate::level::scene) hero_info_return: Option<crate::logic::screens::GameScreenState>,
    /// Зажатая стрелка прокрутки текстбокса: пока левая кнопка держится, шаг повторяется ([`GameScene::tick_scroll_hold`]).
    pub(in crate::level::scene) scroll_hold: Option<ScrollHold>,
    /// Недобранный до шага остаток колеса над текстбоксом: `(лист, виджет, сырые единицы)` ([`crate::logic::text_scroll::wheel_pixels`]). Другой текстбокс начинает с нуля.
    pub(in crate::level::scene) wheel_carry: Option<(String, String, f32)>,
    /// Кадры `binks-kdr/sign.bik` — ключи картинок в [`Self::resources`] по порядку, плюс период кадра в секундах; грузятся при первом мигании значка журнала ([`GameScene::ensure_journal_sign`]).
    pub(in crate::level::scene) journal_sign: Option<(Vec<String>, f32)>,
    /// YOLO: счётчик кадров и статистика партии справа ([`StatsOverlay`]).
    pub(in crate::level::scene) stats: StatsOverlay,
}

/// Стрелка `up`/`down` текстбокса, зажатая мышью: `{ДИЗ}` `sub_487920` шлёт шаг на нажатие (событие 2) и на удержание (событие 4), частота — [`crate::logic::text_scroll::REPEAT_SECONDS`].
#[derive(Debug, Clone)]
pub(in crate::level::scene) struct ScrollHold {
    pub(in crate::level::scene) screen: String,
    pub(in crate::level::scene) widget: String,
    pub(in crate::level::scene) arrow: crate::logic::text_scroll::Arrow,
    /// Секунд с последнего шага.
    pub(in crate::level::scene) since_step: f32,
}
