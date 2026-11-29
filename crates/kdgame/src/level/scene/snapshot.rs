//! Снимки состояния сцены для отладки и тестов: тела, мир, события.

use crate::level::scene::*;
use crate::logic::placement::PopulationPlacement;

/// Снимок решения плеера музыки ([`GameScene::debug_theme`]) — что играет,
/// какая ступень напряжения и чем сцена плеер кормит.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub struct DebugTheme {
    /// Путь играющего файла (аргумент-вариант `ISound` слота +32, ≙ `ThemesManager+12`).
    pub file: String,
    /// Ступень напряжения 1..3 (≙ `ThemesManager+24`; пороги опасности 50/100).
    pub index: usize,
    /// Боевой режим сцены (`sub_5C3800`/`sub_5C38F0`).
    pub combat_mode: bool,
    /// Суммарная опасность видимых отрядом врагов — вход счётчика `sub_50E110`.
    pub danger_sum: i32,
}

/// Одно тело в снимке мира ([`GameScene::debug_snapshot`]) — шов headless-прогона.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub struct BodySnapshot {
    /// Номер тела в реестре (тот же, что у [`GameScene::body`]).
    pub number: usize,
    /// `sys_name` расстановки.
    pub sys_name: String,
    /// Отображаемое имя ([`PopulationPlacement::display_name`]).
    pub display_name: String,
    /// Текущий гекс.
    pub hex: usize,
    /// Позиция в мире (центр гекса или последнее известное место).
    pub position: [f32; 3],
    /// Команда (`team` расстановки: `player`/`enemy`/`civilian`/…).
    pub team: String,
    /// Подгруппа (`subteam` расстановки, например `police`).
    pub subteam: String,
    /// Сколько живых ОЗ сейчас (`None` — пула нет: торговец, техника).
    pub hp: Option<i32>,
    /// Предел ОЗ того же пула.
    pub max_hp: Option<i32>,
    /// Живой баланс ОД (`None` — ОД этому телу не считаются).
    pub mp: Option<i32>,
    /// Мертво ли тело ([`PopulationPlacement::is_gone`]).
    pub is_gone: bool,
    /// Цель ИИ прямо сейчас (`GameScene::ai_target_for`): ближайшее видимое враждебное тело.
    /// `None` — целей нет.
    pub target: Option<usize>,
    /// Раздел расстановки: `People`/`Vehicles`/`Traders`.
    pub section: String,
    /// Скорость ходьбы, измеренная при загрузке (`None` — ходить не умеет).
    pub walk_speed: Option<f32>,
}

/// Снимок мира для headless-прогона ([`GameScene::debug_snapshot`]).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub struct WorldSnapshot {
    /// Все тела реестра по возрастанию номера, включая мёртвые ([`BodySnapshot::is_gone`]).
    pub bodies: Vec<BodySnapshot>,
    /// Позиция камеры в мире.
    pub camera_position: [f32; 3],
    /// Точка наведения камеры (pivot ≙ `cam+260` оригинала) — то, на что камера
    /// СМОТРИТ по прилёте полёта; `camera_position` — это глаз, отставший от цели на
    /// [`Camera::FOCUS_DISTANCE`].
    pub camera_pivot: [f32; 3],
    /// МИРОВАЯ ТОЧКА, на которую камера будет смотреть по прилёте полёта
    /// ([`Camera::flight_target`]), если полёт в воздухе. Читается в тот же момент, что и
    /// снимок, поэтому фиксирует причинный эффект клика даже тогда, когда тело-цель вот-вот
    /// уйдёт со сцены по скриптовому `disappear`.
    pub camera_flight_target: Option<[f32; 3]>,
    /// Гекс под камерой, если он попадает в сетку.
    pub camera_hex: Option<usize>,
    /// Гекс ТОЧКИ НАВЕДЕНИЯ камеры (pivot ≙ `cam+260` оригинала), если он попадает
    /// в сетку. `camera_hex` — это проекция ГЛАЗА, которая при наклоне -45° лежит на ~7.8 м
    /// позади цели; «камера смотрит на тело» отвечает именно pivot.
    pub camera_pivot_hex: Option<usize>,
    /// Чей ход ([`GameScene::current_turn_side`]).
    pub turn_side: Option<&'static str>,
    /// Какой экран открыт поверх HUD ([`GameScene::current_screen`]).
    pub screen: Option<&'static str>,
    /// Кого выделил игрок.
    pub selected: Option<usize>,
    /// Номер тика, на котором снимок снят.
    pub tick: u64,
    /// Секунды внутриигровых часов на момент снимка.
    pub seconds: f32,
}

/// ТЕЛО ЦЕЛИКОМ — нагрузка записи реестра, второго хозяина нет. `[ДИЗ 0x516F38: mov [edx+eax*4],
/// ecx]`: у оригинала в слоте сам объект-сущность: `+4` номер (= индекс слота), `+8` слово вида,
/// `+0x10` держатель наглядной части. `sub_51F590` обнуляет слот и зовёт удаляющий деструктор
/// (`{ДИЗ 0x51F5C2, 0x51F5CD}`): удаление из реестра И ЕСТЬ уничтожение, «отцепить, но оставить»
/// нет. Раньше тело лежало в ДВУХ структурах (запись и четыре хранилища с ключом-номером):
/// `disappear` снимал запись, хранилище донашивало тело; теперь слот занят ⇔ тело есть. Три из
/// четырёх хранилищ порт-сторонние: наглядная часть у движка на сущности (`+0x10`), клипы — в её
/// `GraphHuman`, товара нет (торговец — вид `0x400`, прилавок собирает `sub_53F8A0`).
///
/// | поле | у оригинала |
/// |---|---|
/// | `placement` | поля самой сущности |
/// | `drawn` | держатель наглядной части, `сущность+0x10` |
/// | `stance_pools` | наборы клипов её `GraphHuman` |
/// | `stock` | ничего: прилавок собирает `sub_53F8A0` по запросу |
/// | `death_strategy` | `сущность+0x2C` (`[ДИЗ 0x518C04: mov ecx, [esi + 0x2c]]`) |
/// | `playing` | что играет инстанс наглядной части |
/// | **`bus`** | **`сущность+0x1C` — шина оповещений, два слова прямо в объекте** |
///
/// `bus` в записи потому что `{ДИЗ 0x515A20..0x515A23}` `add ecx, 0x1c` берёт шину СМЕЩЕНИЕМ ОТ
/// СУЩНОСТИ: общей таблицы шин нет, ушедшая запись уносит шину с собой.
pub struct Body {
    /// Всё логическое состояние тела — гекс, сторона, очки хода, карманы, здоровье, поза.
    pub(in crate::level::scene) placement: PopulationPlacement,
    /// Индекс тела в `PreparedLevel::characters`; `None` — тело не рисуется (торговец, несобравшийся скин). Нумерация СВОЯ и плотная, перевод обязателен — [`GameScene::drawn_body`].
    pub(in crate::level::scene) drawn: Option<usize>,
    /// Инстанс фигуры, УБРАННЫЙ с карты посадкой в носитель ([`GameScene::park_figure`]): слот в `PreparedLevel::characters` и сам инстанс, чтобы высадка вернула фигуру на то же место плотного списка.
    pub(in crate::level::scene) drawn_parked:
        Option<(usize, crate::level::gpu::PlacedCharacterInstance)>,
    /// Автобус 1.8 снят с карты на конечной маршрута (`sub_597C10`, у `game.exe` `sub_50F4B0`:
    /// снять с сетки `sub_574EA0`, погасить видимость) и ждёт въезда ([`GameScene::bus_put_on_map`]).
    /// Слово записи оригинал не трогает — узел ИИ продолжает тикать; у порта клетку такого тела не
    /// занимает [`World::occupancy_by_hex`], фигура запаркована ([`GameScene::park_figure`]).
    pub(in crate::level::scene) off_map: bool,
    /// Наборы клипов обеих стоек; `None` — за телом нет вида (техника, торговец, несобравшийся скин).
    pub(in crate::level::scene) stance_pools: Option<BodyPools>,
    /// Что этот торговец продаёт; `None` у всех, кто не прилавок. Экземпляры, а не `StockEntry { sys_name, count }`: ролл `TraderThingFactory` (`sub_54A260`) при посадке разворачивается в отдельные [`carried::Carried`] (заводское заполнение: пустой ствол, полная обойма, [`crate::logic::trade::assortment`]) ещё в [`load_population`], дальше полка живёт предметами: продажа (`sub_588B00` → `sub_517210`) дописывает проданные экземпляры, покупка (`sub_5888C0`) забирает ИМЕННО этот экземпляр с его состоянием. «Имя + счётчик» не хранит состояния и не отличает экземпляры.
    pub(in crate::level::scene) stock: Option<Vec<carried::Carried>>,
    /// Стратегия гибели тела — поле `начинка+0x2C`, у которого смерть спрашивает, уходить ли записи ([`crate::logic::death::DeathStrategy`]). Ставится при создании вместе со словом вида и той же развилкой по секции ([`crate::logic::spawn_runtime::death_strategy_for`]): у оригинала обе записи делает одна фабрика `EntityBuilder`. Лежит на записи, а не размещении: у оригинала это поле сущности, не логического состояния.
    pub(in crate::level::scene) death_strategy: crate::logic::death::DeathStrategy,
    /// Какое движение тело играет сейчас — поле сущности `+0x158` ([`PlayingAction`]). `None` — движение ни разу не заказывали, инстанс стоит на строке слепка загрузки ([`SNAPSHOT_ACTION`]), переустанавливать нечего. Пишет [`GameScene::note_action_played`] там же, где разовый пуш (`set_character_action_override`); читает [`GameScene::all_body_actions`] при пересборке.
    pub(in crate::level::scene) playing: Option<PlayingAction>,
    /// Шина оповещений ЭТОЙ сущности — два слова по `сущность+0x1C` (`{ДИЗ 0x515A23: add ecx, 0x1c}`). Шина у каждой сущности СВОЯ, глобального диспетчера в движке нет, поэтому она поле записи, а не сцены. Заполняется там же, где тело садится в реестр ([`seat_bodies`]): у оригинала подписчиков заводят конструктор сущности и конструкторы её стратегий.
    pub(in crate::level::scene) bus: observers::ObserverBus<EntityEvent>,
    /// В ком это тело СИДИТ — поле `контекст+0x118`; единственный писатель `sub_51FAD0` (`[ДИЗ 0x51FAE0: mov dword ptr [ecx + 0x118], eax]`), читатель `sub_515EE0` (`[ДИЗ 0x515EE0: mov eax, [ecx + 0x118]; ret]`).
    /// ОТСТУПЛЕНИЕ: у оригинала здесь УКАЗАТЕЛЬ, у порта — номер. Движок сравнивает носителей и так и этак: `sub_5814D0` и `sub_598770` сверяют указатель (`{ДИЗ 0x58159F: cmp eax, ebx}`), `sub_5824F0` и `sub_56BB00` — НОМЕР через `sub_59C750` с обеих сторон (`{ДИЗ 0x58262D}`, `{ДИЗ 0x56BC4F}`); способы расходятся ровно на переиспользованном номере (слот погибшего носителя занял новый жилец, и по номеру пассажир «сидит» уже в нём). Тот же класс расхождения у стрелка (`Self::forget_body_number`); здесь закрыт с той же стороны: [`GameScene::forget_body_number`] высаживает всех, кто сидел в уходящем номере.
    pub(in crate::level::scene) carrier: Option<usize>,
    /// Стратегия экипажа этого носителя — объект `контекст+0x48` (`[ДИЗ 0x515EF2: mov ecx, [edx + 0x48]]`), таблица методов `StrategyDetail::UsualCrewStrategy` {ДАН vtables.tsv}. `None` ≙ `контекст+0x48 == 0` и это НЕ «такого носителя не бывает»: обе двери оригинала на нулевую стратегию отвечают молча — `sub_515EF0` возвращает `0` (`{ДИЗ 0x515F02: xor eax, eax}`), `sub_515920` пропускает слот 5 (`{ДИЗ 0x51592B: je 0x515938}`).
    /// Кто получает стратегию, разведка не установила: конструктор `VehicleContext` (`sub_512240`) кладёт в `+0x48` ноль, установщика не нашли. Порт заводит её ЛЕНИВО, первой посадкой ([`GameScene::board_carrier`]); наблюдаемо то же (пустая стратегия и её отсутствие отвечают одинаково на оба вопроса оригинала), выдумывать фабрику не приходится.
    pub(in crate::level::scene) crew: Option<crate::logic::carrier::CrewStrategy>,
    /// Сколько бойцов ОТРЯДА ИГРОКА сидит в этом носителе — поле `узел сцены+0x38`, узел —
    /// `контекст+0x24` (`sub_516740`).
    ///
    /// ```text
    /// 0x581f4f  call 0x516670        ; младший байт ПАССАЖИРА
    /// 0x581f54  cmp  eax, 4          ; ...отряд игрока?
    /// 0x581f59  mov  edx, [esi+0x38] / lea ecx,[edx+1] / mov [esi+0x38], ecx
    /// 0x581f62  test edx, edx / jne  ; ...и ТОЛЬКО если было НОЛЬ
    /// 0x581f66  push 2 / call 0x5557c0   ; оповещение подписчикам узла кодом 2
    /// ```
    ///
    /// Зеркало в слоте 5: `[ДИЗ 0x5815F9: dec dword ptr [esi + 0x38]; 0x5815FC: jne]` — оповещение
    /// уходит, когда вышел ПОСЛЕДНИЙ. ОТСТУПЛЕНИЕ: оповещение порт не шлёт: подписчики на ТРЕТЬЕЙ
    /// шине (узлов сцены, `sub_554EF0()` + `sub_5557C0`), у порта две, и шина без подписчика была
    /// бы кодом, которого игра не зовёт (`logic::observers`, свойство 4); счётчик ведётся.
    pub(in crate::level::scene) player_aboard: u32,
}

impl Body {
    /// Логическое состояние тела.
    #[must_use]
    pub fn placement(&self) -> &PopulationPlacement {
        &self.placement
    }

    /// `N2` ≙ `sub_515EE0`: в ком это тело сидит.
    #[must_use]
    pub fn carrier(&self) -> Option<usize> {
        self.carrier
    }

    /// `N2` ≙ `sub_515EF0`: сколько сейчас в экипаже. Ноль и у носителя без стратегии
    /// (`{ДИЗ 0x515F02: xor eax, eax}`), и у пустого.
    #[must_use]
    pub fn crew_count(&self) -> u32 {
        self.crew
            .as_ref()
            .map_or(0, crate::logic::carrier::CrewStrategy::count)
    }

    /// `N2` ≙ слот 8 `sub_5816E0`: кто за рулём.
    #[must_use]
    pub fn driver(&self) -> Option<usize> {
        self.crew.as_ref().and_then(|crew| crew.driver())
    }
}

/// Какое движение тело играет ПРЯМО СЕЙЧАС — поле ЗАПИСИ, не инстанса. У оригинала оно ПОЛЕ
/// СУЩНОСТИ (`Person`/`Vehicle`, `RealEntity`) `+0x158`, одной маской (строка матрицы клипов =
/// номер взведённого бита, `[ДИЗ 0x44A035: bsf eax, [ebp-0x10]]`; `{ДИЗ 0x448B4E}`, `[ДИЗ
/// 0x448C8F]`); писатель один — `sub_448B40` (через `sub_449280` слот 4 и `sub_44E1C0`); тот же
/// байт читает гейт подписи по `Tab` (`e+344 != 128`, `Self::banner_overlays`). Рядом `[ДИЗ
/// 0x44A03C..0x44A10E]`: `+0x150` строка стойки, `+0x154` набор, `+0x15C` проигрыватель (24 байта,
/// `{ДИЗ 0x44A11C: push 0x18; call 0x63FA60}`), `+0x160` ВЫБРАННЫЙ клип — пересобирать нечего.
/// «Зациклено ли» у сущности НЕТ и заводить нельзя: выводится из маски — три группы (разовые,
/// зацикленные, застывающие) одной проверкой битов, [`crate::logic::idle::dispatch_group`]; поэтому
/// два поля, третье — вызов от [`Self::action`].
/// Перепись: всё, что сцена сообщает рендеру ПОСЛЕ загрузки. Пересборку (`World::invalidate_gpu`; население строится заново
/// только при изменившемся слепке тел, `GpuLevel::population_rebuilt`) гоняют `GameScene::spawn_by_sys_id` и `GameScene::undraw_bodies` — на `china_town` КАЖДЫЙ
/// ход (`_bus_turn.act`):
///
/// | # | что сообщается | чем | как часто | переустанавливается ли пересборкой |
/// |---|---|---|---|---|
/// | 1 | место и поворот тела | `set_character_transform_override` | по повороту + каждый кадр у ходока | да, `GameScene::all_body_transforms` |
/// | 2 | строка матрицы клипов (стойка) | `set_character_stance_pools_override` | разово, на [`GameScene::set_stance`] | да, `GameScene::all_body_stance_pools` |
/// | 3 | предмет в руке | `set_character_held_kind_override` | по изменению | да, `GameScene::all_body_held_kinds` |
/// | 3б | облик тела по броне | `set_character_kind_override` | по изменению | да, `GameScene::all_body_kinds` |
/// | 4 | текущее движение | `set_character_action_override` | разово; у ходока каждый кадр | да, `GameScene::all_body_actions` |
/// | 5 | подсветка клеток | `set_grid_overlay` | по флагу `grid_overlay_dirty` | да, флаг взводится в ветке сборки |
/// | 6 | скрытое тело (вид из глаз) | `set_hidden_character` | КАЖДЫЙ кадр, безусловно | не нужно: следующий кадр ставит заново |
/// | 7 | спрайты событийных эффектов | `set_event_effect_sprites` | каждый кадр | не нужно, по той же причине |
/// | 8 | интерфейс (HUD, панель, курсор) | `set_ui` | каждый кадр | не нужно |
/// | 9 | занавес | `set_curtain` | каждый кадр | не нужно |
/// | 10 | скорость анимации | `set_anispeed` | каждый кадр | не нужно: следующий кадр ставит заново |
///
/// Если пересборка застигла пункт: `1`–`3` роняли фигуру в точку загрузки, ставили из приседа,
/// возвращали предмет времён загрузки; `5` гасил дальность хода и путь; `6`–`9` ничего не теряют
/// (содержимое кадра); `4` терял клип — незаметно у ходока (пушит каждый кадр), заметно у выстрела,
/// боли, смерти. Пункт `10`: живое изменение ползунка (`GameScene::set_anispeed`) писало только
/// поле сцены, `GpuLevel::set_anispeed` стоял в ветке СБОРКИ — теперь КАЖДЫЙ кадр, как у оригинала
/// (глобалы `dword_70C378`/`dword_6F1EAC`, `0x441FE4`, `0x4423B0`, `0x455933`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayingAction {
    /// Строка матрицы клипов ≙ маска `+0x158`.
    pub(in crate::level::scene) action: Action,
    /// Показание часов уровня, с которого клип идёт ≙ время внутри проигрывателя `+0x15C`.
    pub(in crate::level::scene) since_clock: f32,
    /// Выбранный вариант строки ≙ `+0x160` оригинала (`[ДИЗ 0x44A1FA: mov dword ptr [ebx + 0x160], edi]` пишет `sub_44A000`, тот же заход сущности, что смена `+0x158`). `None` — ячейка строки пуста (счёт 0): у оригинала `sub_44A000` на ней выходит, не играя ничего, у порта это место занимает собственный жребий инстанса (`crate::level::skin_pass::Instance::restore_action`, ветка `fixed_clip: None`). Пишет [`GameScene::note_action_played`] жребием `сцена::rng.next_below(счёт)` по ячейке текущей стойки ([`crate::level::skin_pass::StancePools::cell`]), каким выбирается и клип смерти; читает [`GameScene::all_body_actions`] при пересборке — заказанный вариант переживает её.
    pub(in crate::level::scene) clip: Option<usize>,
    /// Дедлайн и жребий клипа нужны логике, но пересборка не должна показать скрытый заказ.
    pub(in crate::level::scene) hidden_brawl: bool,
}

impl PlayingAction {
    /// Строка матрицы клипов, которую тело играет.
    #[must_use]
    pub const fn action(self) -> Action {
        self.action
    }

    /// С какого показания часов уровня клип идёт.
    #[must_use]
    pub const fn since_clock(self) -> f32 {
        self.since_clock
    }

    /// Выбранный вариант строки — тот самый `+0x160`.
    #[must_use]
    pub const fn clip(self) -> Option<usize> {
        self.clip
    }
}

/// Строка матрицы клипов, на которой стоит ТОЛЬКО ЧТО СОБРАННЫЙ инстанс (`crate::level::skin_pass::Instance::create`). Тело, чья запись говорит ровно это с начала уровня, из [`GameScene::all_body_actions`] выпадает — то же правило «выпадает тот, у кого слепок и так держит нужное», что у трёх соседних сборщиков.
pub(in crate::level::scene) const SNAPSHOT_ACTION: Action = Action::Stay;
