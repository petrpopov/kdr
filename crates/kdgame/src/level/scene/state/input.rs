//! Ввод и интерфейс: клавиши и мышь, курсор, корень интерфейса, модальные вопросы, связь с оболочкой, «Помощник», отладочные флаги.

use crate::level::scene::*;

/// Ввод: нажатые клавиши и кнопки мыши, смещение курсора, захват, двойной щелчок, размер кадра и масштаб интерфейса.
pub(in crate::level::scene) struct InputState {
    /// Раскладка клавиш из `kdrport_config/keys.cfg` (умолчания — клавиши оригинала и добавки порта); читается при сборке сцены.
    pub(in crate::level::scene) keymap: SceneKeymap,
    pub(in crate::level::scene) pressed: PressedKeys,
    pub(in crate::level::scene) captured: bool,
    /// Стрелка ОС сейчас видна вместо курсора игры: указатель вне окна ([`UiEvent::PointerInside`]: выехала строка меню или Dock полноэкранного окна, второй монитор) или окно без фокуса (Cmd-Tab). Тогда игра свой курсор не рисует — иначе на экране два курсора. {ОТСТ порта}: у оригинала окно DirectInput держит мышь эксклюзивно, стрелки ОС над игрой не бывает.
    pub(in crate::level::scene) os_pointer_shown: bool,
    /// Детектор пары кликов ≙ `CMouse` оригинала ([`crate::level::double_click`]).
    /// Обновляется на каждое нажатие левой кнопки до разбора: пара живёт на МЫШИ, а не на виджете.
    pub(in crate::level::scene) double_click: crate::level::double_click::DoubleClick,
    /// Физический размер кадра по последнему [`GameScene::render`]; нужен [`GameScene::update_cursor_pick`], который бывает из цикла событий.
    /// `(0, 0)` до первого кадра = «целиться не во что».
    pub(in crate::level::scene) frame_size: (u32, u32),
    /// Разрешение мира, выбранное игроком в полном экране без рамки ([`skin_ui::scene::GpuScene::set_world_resolution`]); `None` — по кадру.
    pub(in crate::level::scene) world_resolution: Option<(u32, u32)>,
    /// HiDPI: масштаб интерфейсного слоя. Целый ([`skin_ui::scene::GpuFrame::whole_ui_scale`]), пока у уровня нет HD-картинок; с ними режим «авто» берёт дробный множитель кратный 1/16 ([`crate::logic::ui_scale::effective_ui_scale_f32`]).
    /// Раскладка и хит-тест интерфейса идут в логических пикселях «[`Self::frame_size`] ÷ [`Self::ui_scale`]» ([`GameScene::ui_canvas`]),
    /// иначе HUD 640×480 на retina был бы мелким. Физическим остаётся кадр; пишется из [`GameScene::render`] и [`UiEvent::ScaleFactorChanged`]. `1` до первого кадра.
    pub(in crate::level::scene) ui_scale: f32,
    /// Собственный курсор порта ≙ `CMouse+0x10`/`+0x14` (снимок `dword_70DA40`/`dword_70DA44`),
    /// физические пиксели кадра; не позиция ОС-указателя: двигают относительные счётчики
    /// (`UiEvent::RelativeMouseMotion` → [`GameScene::advance_own_cursor`], ≙ {ДИЗ} `0x4AD1F3`), зажим
    /// `[-1, W] × [-1, H]` ({ДИЗ} `0x46AE56`: `sub_4AD600(-1, -1, width, height)`), арифметика —
    /// [`crate::logic::cursor`]. Нужен полосе краевого скролла (`x < 2.0`, `x > W - 3`, {ДИЗ}
    /// `0x682300`, `0x403094`): с позицией ОС события за кромкой пропадали. `None` до первого
    /// кадра, затем [`GameScene::own_cursor`] сеет центром (`sub_46AE20` → `sub_4AD640(width >> 1,
    /// height >> 1)`, {ДИЗ} `0x46AE61`).
    pub(in crate::level::scene) cursor_screen: Option<(f32, f32)>,
    /// Зажатые кнопки мыши `(left, right, middle)` для жестов камеры (`sub_402CF0`).
    /// ПСК: какая глобальная оригинала (`dword_70DA68`, `dword_70DA5C`, `dword_70DA74`) какая кнопка — не определено.
    /// ОТСТУПЛЕНИЕ: орбита — правая кнопка, зум — левая+правая, сдвиг сцены — средняя (левая занята тактическим кликом).
    pub(in crate::level::scene) mouse: MouseButtons,
    /// Сдвиг мыши с прошлого тика, уже умноженный на [`Self::mouse_sensitivity`] (`dword_70DA48`/`dword_70DA4C`).
    /// Копится из `UiEvent::RelativeMouseMotion`, а НЕ из разности `CursorPosition`: оригинал читает относительные счётчики
    /// DirectInput (`CMouse::poll`, {ДИЗ} `0x4AD1AA`), а позиция ОС уже прошла кривую ускорения. `CursorPosition` ведёт только выбор и краевой скролл.
    pub(in crate::level::scene) cursor_delta: (f32, f32),
    /// `system.input.sensitivity` — `CMouse+0xC`, множитель внутри устройства ({ДИЗ} `0x4AD1AA..0x4AD1BF`: `movss xmm3,[edi+0xC]`; `mulss xmm1,xmm3`; `+= [edi+0x18]`).
    /// Масштабирует орбиту, сдвиг и зум-перетаскивание, но не колесо. Дефолт `1.7` ({ДИЗ} `sub_4908A0`, `0x3fd9999a`).
    /// Ползунок настроек действует сразу (`sub_4AD680`): поле обновляет [`GameScene::refresh_live_settings`].
    pub(in crate::level::scene) mouse_sensitivity: f32,
    /// Какие из пяти клавиш-модификаторов зажаты в этом кадре — половина `byte_70DC88[DIK]` каждого предиката `UsualCursorAdviser` (`sub_56DCE0`, `sub_56DA30`, `sub_56D9D0`, `sub_56DCB0`, `sub_56DCD0`).
    /// Оригинал читает массив DirectInput; winit узнаёт о клавише из события, поэтому состояние защёлкивается. Через него достижимы `Use`, `Attack`, `Treatment`, `Rotate`, `Swap`.
    pub(in crate::level::scene) held_keys: cursor_manager::HeldKeys,
    /// YOLO «подвинуть» (E5): зажата ли клавиша `push_aside`. Вне [`cursor_manager::HeldKeys`] намеренно: тот строго по оригиналу (пять предикатов `UsualCursorAdviser`), а режим порта добавляется поверх цепочки ([`GameScene::push_mode_on`]).
    pub(in crate::level::scene) push_held: bool,
}

/// Зажатые кнопки мыши (защёлка фронтов `UiEvent`): левая, правая, средняя.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::level::scene) struct MouseButtons {
    pub(in crate::level::scene) left: bool,
    pub(in crate::level::scene) right: bool,
    pub(in crate::level::scene) middle: bool,
}

impl MouseButtons {
    /// Держится ли кнопка жеста камеры (орбита — правая, панорама — средняя): жест камеры владеет курсором.
    pub(in crate::level::scene) fn camera_gesture(self) -> bool {
        self.right || self.middle
    }
}

/// Курсор: выбранное под ним, признак пересчёта, буферы выбора, таблица и менеджер курсоров.
pub(in crate::level::scene) struct CursorState {
    /// Переиспользуемый буфер кандидатов-тел для [`GameScene::update_cursor_pick`] (без выделения на каждое движение мыши).
    pub(in crate::level::scene) body_scratch: Vec<BodyCandidate>,
    /// Переиспользуемый буфер кандидатов вида 4 для [`GameScene::update_cursor_pick`].
    /// Индекс — позиция записи в [`WorldObjects::level`]; обратно в имя — [`GameScene::object_name_by_index`].
    pub(in crate::level::scene) object_scratch: Vec<crate::logic::pick::ObjectCandidate>,
    /// Результат единого трейса курсора (`crate::logic::pick::pick_ray`), производное от позы камеры, [`InputState::cursor_screen`], [`InputState::frame_size`], [`GameScene::bodies`].
    /// `None` до первого обновления или без [`World::grid`]; обновление — по [`CursorState::pick_dirty`].
    pub(in crate::level::scene) pick: Option<Pick>,
    /// `true`, когда [`CursorState::pick`] устарел: сменились поза камеры, курсор или размер кадра.
    /// Ставится на каждом таком событии; сбрасывает единственное место [`GameScene::refresh_cursor_pick_if_dirty`]
    /// (раз за `render` и ещё раз в начале [`GameScene::handle_tactical_click`] — на случай клика в одной пачке с движением).
    /// Обновления только по `CursorPosition` не хватало: камера под неподвижным курсором оставляла выбор на старом гексе,
    /// а безусловный трейс каждый кадр дорог.
    pub(in crate::level::scene) pick_dirty: bool,
    /// `Scripts/Interface/Cursors.txt` как его держит `MenuMgr::ic_MouseCursor` (`0x478430`): двенадцать строк, порядок строки = индекс картинки. Читается в [`load_interface`].
    /// Пустая таблица — не ошибка: [`GameScene::cursor_mode`] оставляет системный курсор видимым.
    pub(in crate::level::scene) table: crate::logic::cursors::CursorTable,
    /// Менеджер курсора ЭТОГО кадра: `sub_570DA0` (`GameForm::updateCursor`) пересчитывает его каждый кадр до отрисовки картинки.
    /// Цепочка `sub_56ED30` живёт в кадровом `sub_570DA0`, а `mgr->onClick` (слот 1) зовётся ПОСЛЕ неё и только при ЛКМ — иначе картинка отставала бы на клик.
    /// Старт — [`CursorManager::Null`] (`onClick` = `nullsub_1`): клик до первого кадра ничего не делает.
    pub(in crate::level::scene) manager: CursorManager,
}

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
    /// YOLO «Промотка катсцен»: катсцена проматывается ([`GameScene::start_cutscene_skip`]).
    pub(in crate::level::scene) cutscene_skip: bool,
    /// Затемнение промотки: `0` — картинка видна, `1` — экран чёрный, промотка идёт.
    pub(in crate::level::scene) cutscene_fade: f32,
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
    /// Текст характеристики, который показывает `DescriptionScreen` вместо карточки предмета: ПКМ по названию на листе персонажа ([`GameScene::open_trait_description`]) ставит `traits_desc.<имя>.desc` из `locale2.txt`. Живёт ровно как окно; предмет и характеристика взаимоисключающие.
    pub(in crate::level::scene) description_trait: Option<String>,
    /// Какой экран лежал ПОД окном описания (инвентарь или торговля), чтобы закрытие описания вернуло его, а не сбросило всё в HUD. {ВЫВОД ПОРТА}: `Screens::show` стека не имеет; открыватель `sub_550410` кладёт `DescDlg` вторым слоем формы поверх, и Esc `DescDlg` (`sub_54F770`) гасит только его.
    pub(in crate::level::scene) description_return: Option<crate::logic::screens::GameScreenState>,
    /// Какой экран лежал ПОД биографией героя (`HeroInfoScreen`), чтобы закрытие вернуло его. {ДИЗ} `sub_45E4C0`: биография — не `Screens::show`, а вложенный цикл `ModalLoop`: прячет братьев (лист персонажа), показывает себя, крутит ввод, по выходу возвращает братьям прежнюю видимость.
    pub(in crate::level::scene) hero_info_return: Option<crate::logic::screens::GameScreenState>,
    /// Зажатая стрелка прокрутки текстбокса: пока левая кнопка держится, шаг повторяется ([`GameScene::tick_scroll_hold`]).
    pub(in crate::level::scene) scroll_hold: Option<ScrollHold>,
    /// Зажатая кнопка прокрутки полки земли ([`GameScene::tick_ground_hold`]).
    pub(in crate::level::scene) ground_hold:
        Option<crate::level::scene::ui::ground_scroll::GroundHold>,
    /// Недобранный до шага остаток колеса над текстбоксом: `(лист, виджет, сырые единицы)` ([`crate::logic::text_scroll::wheel_pixels`]). Другой текстбокс начинает с нуля.
    pub(in crate::level::scene) wheel_carry: Option<(String, String, f32)>,
    /// Кадры `binks-kdr/sign.bik` — ключи картинок в [`Self::resources`] по порядку, плюс период кадра в секундах; грузятся при первом мигании значка журнала ([`GameScene::ensure_journal_sign`]).
    pub(in crate::level::scene) journal_sign: Option<(Vec<String>, f32)>,
    /// YOLO: счётчик кадров и статистика партии справа ([`StatsOverlay`]).
    pub(in crate::level::scene) stats: StatsOverlay,
    /// YOLO: надпись «Карта … загружена» вверху экрана ([`MapBanner`]).
    pub(in crate::level::scene) map_banner: MapBanner,
    /// YOLO: перечень объектов для подписей по Tab; `None` — Tab отпущен ([`GameScene::prepare_object_labels`]).
    pub(in crate::level::scene) object_labels:
        Option<Vec<crate::level::scene::world::InteractiveObject>>,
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

/// Модальные вопросы: меню, выход, найм, увольнение, доставка.
pub(in crate::level::scene) struct Questions {
    /// Вопрос поверх внутриигрового меню: подтверждение `exit` или перезаписи слота ([`MenuQuestion`]). Рядом с меню, потому что у оригинала это вложенный `ModalLoop`, а порт блокирует ввод флагом.
    pub(in crate::level::scene) menu: Option<MenuQuestion>,
    /// «Вы действительно хотите выйти на уровень %s?» — второе место, где оригинал поднимает окно да/нет.
    /// {ДАН} фраза `gf_can_exit_level` в `Scripts/Logic/str_res.txt:105`; {ДИЗ} состояние `6` `sub_569F30` (`0x569F30`, единственный xref ключа)
    /// форматирует её с `LevelName` назначения и отдаёт `sub_550A90` → `sub_46B260` → `sub_47A9C0`.
    /// Отдельное поле, а не второй пользователь [`Questions::menu`]: тот отвечает в [`GameScene::pump_ingame_menu`], который идёт только при поднятом [`ShellState::options`],
    /// а этот вопрос задаётся без меню; две ветки `yes` (выход в меню / переход на карту) не должны путаться.
    pub(in crate::level::scene) exit: Option<ExitQuestion>,
    /// Окно `gqs_add_hero` «Взять %s в команду?» — третье модальное окно уровня, у каждого свой «да».
    /// Здесь «да» лишь кладёт ответ, вступление выполняет акт `add_hero`, держащий очередь ([`crate::logic::pol::act_entity::recruit_update`]);
    /// у оригинала окно показывает `sub_5C71E0` изнутри `sub_5C62E0`, вступление — следующей строкой.
    pub(in crate::level::scene) recruit: Option<RecruitQuestion>,
    /// Висящий вопрос увольнения из экрана героя ([`DismissQuestion`]); модален — ест весь ввод ([`GameScene::pump_dismiss_question`]).
    pub(in crate::level::scene) dismiss: Option<DismissQuestion>,
    /// «Вы желаете отдать предметы?» (`qqs_want_give_item`) — модальная форма тракта «принеси предмет» (`sub_629330` → `sub_550A90`), четвёртое окно со своим «да».
    /// Поднимает кампания из кадра ([`crate::logic::pol::world::ScriptWorld::bring_ask`]); ответ ждёт [`crate::logic::pol::world::ScriptWorld::bring_answer`].
    pub(in crate::level::scene) bring: Option<BringQuestion>,
    /// YOLO «извлечение имплантов»: «Вы действительно хотите удалить имплант?» ([`ImplantQuestion`]); модален, ест весь ввод. Появляется только при включённой опции; у оригинала окна нет.
    pub(in crate::level::scene) implant: Option<ImplantQuestion>,
}

impl Questions {
    /// Открыт ли какой-нибудь из пяти вопросов (меню, выход, вербовка, выдача, увольнение). Вопрос удаления дневника ([`JournalUi::question`]) сюда НЕ входит.
    #[must_use]
    pub(in crate::level::scene) fn any_open(&self) -> bool {
        self.menu.is_some()
            || self.exit.is_some()
            || self.recruit.is_some()
            || self.bring.is_some()
            || self.dismiss.is_some()
            || self.implant.is_some()
    }

    /// Центрирует все открытые вопросы в окне `width`×`height`, как [`crate::level::hud::Hud::layout`] ставит панели HUD. Все пять — одна и та же модальная форма вопроса; вопрос удаления дневника перецентрирует его владелец.
    pub(in crate::level::scene) fn layout_all(&mut self, width: i32, height: i32) {
        if let Some(menu) = self.menu.as_mut() {
            menu.question.layout(width, height);
        }
        if let Some(pending) = self.exit.as_mut() {
            pending.question.layout(width, height);
        }
        if let Some(pending) = self.recruit.as_mut() {
            pending.question.layout(width, height);
        }
        if let Some(pending) = self.bring.as_mut() {
            pending.question.layout(width, height);
        }
        if let Some(pending) = self.dismiss.as_mut() {
            pending.question.layout(width, height);
        }
        if let Some(pending) = self.implant.as_mut() {
            pending.question.layout(width, height);
        }
    }
}

/// Вопрос меню и «чей он»: `resave` — перезапись занятого слота (`mm_resaving`), `None` — вопрос выхода
/// ([`OptionsOutcome::ConfirmExit`](crate::shell::options_screen::OptionsOutcome::ConfirmExit)). Ставятся и гасятся вместе, поэтому живут в одном значении.
pub(in crate::level::scene) struct MenuQuestion {
    pub(in crate::level::scene) question: crate::shell::question_box::QuestionBox,
    pub(in crate::level::scene) resave: Option<crate::logic::saves::SaveSlot>,
}

/// Связь с оболочкой: окно настроек, признак конца игры, отложенные переходы, каталог сейвов и сюжетный ролик.
pub(in crate::level::scene) struct ShellState {
    /// Уровень, запрошенный скриптом `level(X)`, переключение — в конце кадра.
    /// У оригинала `sub_523B10` отдаёт имя менеджеру экранов (`dword_70D3F4`); у порта сцена заменяет себя
    /// через [`SceneCmd::Switch`] из `tick`, поэтому имя паркуется здесь и обрабатывается в хвосте [`GpuScene::tick`].
    /// Из [`GameScene::pump_campaign`] нельзя: кампания там занята, а сцена — её мир.
    pub(in crate::level::scene) pending_level_change: Option<String>,
    /// Сюжетный ролик от `movie()` ([`ScriptWorld::play_movie`](crate::logic::pol::world::ScriptWorld::play_movie)): полноэкранный проигрыватель ПОВЕРХ живого уровня.
    /// ≙ вложенный цикл `sub_46BCE0` внутри `PoL::MovieAct` (`0x630350`): пока он идёт, ни ввода, ни камеры, ни хода.
    /// Это оверлей, а не [`SceneCmd::Switch`]: пересборка сбросила бы живое состояние (трупы, двери, спавн),
    /// а поднимается он изнутри [`GameScene::pump_campaign`], где сцена себя заменить не может.
    pub(in crate::level::scene) movie: Option<FilmScene>,
    /// Последний собранный интерфейсный кадр ролика ([`super::super::gpu_scene::movie_frame_ui`]).
    pub(in crate::level::scene) movie_ui_cache: Option<super::super::gpu_scene::MovieUiCache>,
    /// Уход на карту-заглушку, отложенный до конца её ролика ([`crate::level::scene::transit_map`]): ролик играет над ЭТОЙ картой, уход — в кадре, где он кончился.
    pub(in crate::level::scene) transit_departure:
        Option<super::super::transit_map::TransitDeparture>,
    /// Ролик заглушки, уже показанный над этой картой: повторный уход на заглушку его не поднимает, а перешагивает её ([`crate::level::scene::transit_map::TransitStep::Skip`]).
    pub(in crate::level::scene) prefilmed: Option<String>,
    /// Экран загрузки, ещё не снятый с прибывшего уровня ([`crate::shell::loading_screen::LoadingHold`]): у оригинала он висит поверх мира два кадра после загрузки, и первые такты очереди актов идут под ним.
    /// Ставит только тот, кто показывал экран ([`GameScene::hold_loading_screen`]); уровень, открытый без экрана (тесты), его не имеет.
    pub(in crate::level::scene) loading_hold: Option<crate::shell::loading_screen::LoadingHold>,
    /// ≙ собственный `OptionsScreen` у `GameScreen`: `sub_465160` создаёт его (`operator new(0xA8)` → `sub_47CCC0`) и сразу переводит в **режим 1** (`0x4651E6 push 1; call 0x4807E0`).
    /// Открывают `M` (DIK `0x32`) и кнопка HUD 8 (`sub_56B350`); пока он открыт, `FormMgr::pump` (`sub_54F6E0`) форму игры не тикает — пауза [`GameScene::tick`].
    /// ОТСТУПЛЕНИЕ: у оригинала это дочерний экран `GameScreen` (место в [`IN_GAME_SCREENS`]), порт держит отдельным оверлеем: [`crate::shell::options_screen::OptionsScreenView`]
    /// — виджет со своим состоянием (25 правок, живой `OptionsWrapper`, перетаскивание), а табличный рендерер закрасил бы пустой лист поверх него.
    pub(in crate::level::scene) options: Option<crate::shell::options_screen::OptionsScreenView>,
    /// Тот же диалог, что [`Self::options`], пока он закрыт: `sub_465160` строит ребёнка один раз, `back` лишь гасит флаг активности — правки, `dirtyNew`, вкладка и совет дня переживают закрытие.
    /// Два поля, а не объект с флагом: `self.options.is_some()` уже значит «меню открыто» у десятка читателей (в том числе пауза [`GameScene::tick`]).
    pub(in crate::level::scene) parked_options:
        Option<crate::shell::options_screen::OptionsScreenView>,
    /// ≙ байт `+18` синглтона `dword_7112EC` — «игра кончена» (читает `sub_5C37F0`). `None` — идёт; `Some(win)` — флаг поднят (`true` — `wingame`, `false` — `loosegame`).
    /// Пишут только акты конца игры; четыре места записи по побайтовому скану оригинала: `0x5C32B1` (ctor, 0), `0x5C3AC3` (0 — сброс новой игры), `0x630BCB` (`WinGameAct`, 1), `0x63331C` (`LooseGameAct`, 1).
    /// ОТСТУПЛЕНИЕ: лежит на сцене, а не в `PolRuntime`: читатель — кадровый цикл УРОВНЯ ([`GpuScene::tick`] ≙ ветка флага `sub_46B900`, `{ДИЗ 0x46bb21: test al,al; jne 0x46bb2c}`);
    /// оригинал держит флаг до сброса новой игры (`sub_5C3AC0`), порт сносит сцену сменой сцены, новая игра строит её с флагом вниз.
    pub(in crate::level::scene) game_ended: Option<bool>,
    /// Отложенная смена сцены на ФОРМУ МЕНЮ — победный путь `wingame` (`sub_47B240(sub_403D20(), off_6F28AC)`, `off_6F28AC` = `CreditsMenu`).
    /// Как [`Self::pending_level_change`]: `end_game` зовётся из тика очереди актов ([`GameScene::pump_campaign`]), где сцена себя не заменит.
    pub(in crate::level::scene) pending_menu: Option<&'static str>,
    /// YOLO «автосейв при смене карты»: карта открыта переходом по скрипту (`level(X)`, приказ ВЗ), сейв ждёт, пока скрипт отпустит игрока ([`GameScene::pump_pending_autosave`]). Перед уходом по скрипту сохранять нельзя: кампания уже переключена на новую карту, триггер помечен сработавшим, а очередь актов в сейв не пишется — загрузка оставила бы отряд на старой карте без перехода.
    pub(in crate::level::scene) autosave_on_quiet: bool,
    /// Каталог сейвов `<игра>/saves`; по умолчанию рядом с корнем ассетов, тесты подменяют [`GameScene::debug_set_saves_dir`].
    pub(in crate::level::scene) saves_dir: std::path::PathBuf,
}

/// «Помощник»: открытое окно-подсказка, очередь ожидающих и защёлка F1 (`docs/spec-b3a-helper.md`).
#[derive(Default)]
pub(in crate::level::scene) struct HelperUi {
    /// Открытое окно `HelperScreen` — модальный слой над всем (в оригинале вложенный цикл `sub_4BA970`).
    pub(in crate::level::scene) window: Option<HelperWindow>,
    /// Окна, которым пора показаться, но предыдущее ещё открыто: показываются по одному (две строки `new_hero` — два окна подряд).
    pub(in crate::level::scene) queue: std::collections::VecDeque<crate::logic::helper::Show>,
    /// F1 отпущена с прошлого кадра ≙ `byte_6CAB8B` (массив отпусканий `0x6CAB50` + DIK `0x3B`), который менеджер читает каждый тик (`sub_50B130`).
    pub(in crate::level::scene) f1: bool,
    /// Форма, в которой игра стояла на прошлом кадре: смена — событие 11 «вход в форму». `None` — кадров уровня ещё не было.
    pub(in crate::level::scene) form: Option<crate::level::scene::ui::HelperForm>,
    /// Остаток колеса, не добравший до шага строки (`sub_4879E0`).
    pub(in crate::level::scene) wheel_carry: f32,
    /// Левая кнопка нажата над `ok` / над галкой: действует отпускание над тем же виджетом.
    pub(in crate::level::scene) pressed_widget: Option<String>,
    /// Было ли непрочитанное в журнале на прошлом кадре: фронт «нет → есть» — «новый квест» (кнопка журнала начинает мигать, текст `new_quest`). `None` — первый кадр.
    pub(in crate::level::scene) unread_before: Option<bool>,
}

/// Окно подсказки: лист `HelperScreen.txt` со сдвигом, картинка и галки.
pub(in crate::level::scene) struct HelperWindow {
    /// Лист `Scripts/Interface/HelperScreen.txt`.
    pub(in crate::level::scene) screen: crate::logic::interface::Screen,
    /// Сдвиг листа: окно по центру холста.
    pub(in crate::level::scene) offset: (i32, i32),
    /// Картинка `Pictures/Interface/HelperScreen/Images/<image>.tga` — по центру `image_place`.
    pub(in crate::level::scene) image: Option<String>,
    /// Какой помощник показан.
    pub(in crate::level::scene) show: crate::logic::helper::Show,
    /// Состояние двух галок.
    pub(in crate::level::scene) checks: crate::logic::helper::WindowChecks,
}

/// Отладка и читы: вселение в любого, диагностика выбора, бессмертные, путь читов и живые настройки.
pub(in crate::level::scene) struct DebugFlags {
    /// Отладка (`-possess-any` / `Ctrl+P` вживую): обходит проверку [`crate::logic::squad::can_select`].
    pub(in crate::level::scene) possess_any: bool,
    /// Консоль сверху (`~`): открыта ли, строка ввода, история, вывод и реестр команд ([`console`]).
    pub(in crate::level::scene) console: console::Console,
    /// Печатать ли диагностику в [`GameScene::select`] (по умолчанию да; `false` для тестов с массовым выбором, `GameScene::set_selection_diagnostics`).
    /// Отказ в [`GameScene::handle_tactical_click`] этим не гасится: у него свой фильтр [`Self::refused_selection_diagnostics`].
    pub(in crate::level::scene) selection_diagnostics: bool,
    /// Номера сущностей, для которых [`GameScene::handle_tactical_click`] уже печатал отказ «нельзя выбрать» (причина печатается один раз).
    /// Номер освобождается (`disappear`) и выдаётся заново `{ДИЗ 0x516EB7..0x516ECC}`, а новый жилец может быть другой команды,
    /// поэтому запись чистится при освобождении ([`GameScene::forget_body_number`]).
    pub(in crate::level::scene) refused_selection_diagnostics: BTreeSet<usize>,
    /// Режим «бога» headless-прогона: команды (`team`), чьи тела не падают ниже 1 ОЗ. Пишет [`GameScene::debug_god_mode`], читает [`GameScene::god_protects`].
    pub(in crate::level::scene) god_teams: HashSet<String>,
    /// Тела-исключения того же режима: защищаются поимённо.
    pub(in crate::level::scene) god_bodies: HashSet<usize>,
    /// Консоль `life on`: родной максимум здоровья тела до подъёма запаса (номер → максимум), чтобы `life off` вернул стандартные жизни. Пишет [`GameScene::debug_cheat_squad_health`], снимает [`GameScene::debug_restore_squad_health`] и [`Self::forget`].
    pub(in crate::level::scene) native_health_max: std::collections::BTreeMap<usize, i32>,
    /// Консоль `ap on`: очки хода отряда держатся на 999 и в каждый следующий ход игрока ([`GameScene::begin_side_turn`]); `ap off` снимает.
    pub(in crate::level::scene) ap_cheat: bool,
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
        self.native_health_max.remove(&number);
    }
}
