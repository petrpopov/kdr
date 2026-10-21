//! Состояние HUD: выбранное тело, строки мониторов, портреты, тексты стоимости и ходов.

/// Три текста цен выстрела в порядке полей `sub_4668F0` (`this+288/+292/+296`).
pub const SHOT_COST_WIDGETS: [&str; 3] = ["aimshot_mp", "snapshot_mp", "autoshot_mp"];

/// Два цвета цены выстрела из `sub_55E4B0`: зелёный — тело может оплатить (или вне боя, где не списывается ничего), красный — не может. Оба — десятичные литералы оригинала `65280` и `16711680` в кодировке `0x00RRGGBB`, как колонка `text_color`.
pub const COST_AFFORDABLE: u32 = 65280;

pub const COST_TOO_DEAR: u32 = 16_711_680;

/// Что монитор бойца пишет в `movepoints`/`maxmovepoints`, пока боя нет. {ДИЗ}
/// `PersonMonitor::update` (`sub_4682A0`), `0x468323..0x468355`:
///
/// ```text
/// 0x468323  test byte [edi], 0x10      ; грязный бит movepoints
/// 0x468328  cmp  byte [ebp-0xd], 0     ; кеш «НЕ в бою» (результат sub_5C3800)
/// 0x46832c  je   0x468335              ; В БОЮ  -> itoa(число)
/// 0x46832e  push 0x686014              ; ВНЕ БОЯ -> эта строка
/// 0x468349  mov  ecx, [ebx+0x5c]       ; виджет movepoints
/// 0x46834e  call [eax+0xa4]            ; setText
/// ```
///
/// То же для `maxmovepoints` — бит `0x80`, виджет `[ebx+0x64]`. {ДАН} `0x686014` = `2d 2d 00`,
/// `"--"`. Здоровье режима не знает (`test byte [edi],1` и `0x40`): HP всегда число. Режим влияет
/// ровно на эти два поля: {ДИЗ} `sub_467AF0` (`0x467B40..0x467B71`) опрашивает `sub_5C3800` каждый
/// кадр, сравнивает с кешем `byte [0x70d29e]` и при СМЕНЕ ставит мониторам `or dword [ecx+0xc],
/// 0x90` (биты `0x10` и `0x80`); подписки на событие нет.
pub const MP_MASKED: &str = "--";

/// Откуда `sub_466B30` строит путь иконки оружия: `off_6F2E38[0]` в `.data`, из образа литерал `"pictures/interface/inventory/"`, плюс строка предмета `+64` и `".tga"`. Эта строка `+64` — колонка `item_shader`, а не `item_model`: прежняя запись (по одному примеру `amc4` против STOCK-оверлея `datavz`) ошибалась. Замер всего корпуса против настоящего оверлея КДР (он перекрывает `datavz` и несёт свои `Pictures/Interface/Inventory/{WEAPONS,ammunition,ARMORS,equipment}/`): из 182 предметов `item_shader` разрешается у 181, `item_model` — у 45; не разрешается только `armors::base` (`inventory.base`) — числа в доке `crates/kdgame/src/logic/slot_view.rs` ([`icon_path`]) и корпусном тесте `crates/kdgame/tests/logic_slot_view.rs`.
///
/// [`icon_path`]: crate::logic::slot_view::icon_path
pub const ICON_PREFIX: &str = "pictures/interface/inventory/";

/// Всё, что работающая игра говорит о HUD за один кадр: входы `sub_571B50` + `sub_571D00` + `sub_466B30` + `sub_4668F0` + `sub_4669B0` в одном значении, чтобы модуль не знал про [`crate::level::scene::GameScene`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HudState {
    /// `GameForm+0x30` — выбранное тело; `None` — весь путь сброса `sub_56BEC0`.
    pub selected: Option<SelectedBody>,
    /// Строка на монитор бойца, не больше [`MONITORS`].
    pub monitors: Vec<MonitorRow>,
    /// YOLO «Отряд больше шести»: сколько панелей нужно пулу мониторов; `0` и всё до [`MONITORS`] — оригинальные восемь.
    pub monitor_capacity: usize,
    /// `sub_5C3800` ИНВЕРТИРОВАННЫЙ ([`crate::level::scene::GameScene::combat_mode`]): `true`, пока виден враждебный. Вне боя все цены выстрелов показываются доступными: вне боя ничего не списывается (`|| v14 != 0` в `sub_55E4B0`).
    pub in_combat: bool,
    /// Переключатель `roof` — флаг `sub_570080`.
    pub roofs_hidden: bool,
    /// Переключатель `visibility` — флаг `sub_56B670`.
    pub visibility_shown: bool,
    /// Строки окна сообщений, старые первыми.
    pub messages: Vec<String>,
    /// Строки панелей `VehicleMonitor`: ЧЛЕНСТВО — списком-состоянием `HackVehicleMgr` (событийный ростер сцены), значения живые, как у [`Self::monitors`]; порядок — добавления (порядок взлома).
    pub vehicles: Vec<VehicleRow>,
    /// Показания глобального тактового счётчика ≙ `dword_70D960` — топливо мигания `levelup` ({ПСК sub_467800}: переворот фазы, когда `dword_70D960 − штамп > 0.5`); порт подаёт [`crate::level::scene::GameScene::clock_seconds`] — свою модель того же аккумулятора.
    pub clock_seconds: f32,
    /// Насколько выдвинута панель, в ПИКСЕЛЯХ видимой высоты: три точки покоя цели протяжённости `GameScreen::MessageWindow` (`0` убрана, `132` — полушаг, на который `sub_56E350` поднимает убранную, `265` — весь лист). Лист рисуется обрезанным до этой высоты и ПОД строками `GameScreen`, поэтому правая колонка `message_control` и `metal2` остаются поверх его края.
    pub message_extent_px: i32,
    /// YOLO «группа отряда» ({ВЫВ решение порта}): группа выделена (тогда [`Self::selected`] — `None`) — вид и доступность кнопок «бег» и «сидя» по её членам; `None` — группы нет.
    pub group: Option<GroupStances>,
}

/// {ВЫВ решение порта} Вид кнопки стойки при группе: у всех членов — включена, ни у кого — выключена, у части — половинная (диагональ под 45°: сверху-слева картинка «включено», снизу-справа «выключено», [`crate::level::ui::diagonal_half`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ToggleLook {
    #[default]
    Off,
    Half,
    On,
}

impl ToggleLook {
    /// Вид по числу членов со стойкой `have` из `total`.
    #[must_use]
    pub fn of(have: usize, total: usize) -> ToggleLook {
        if have == 0 {
            ToggleLook::Off
        } else if have >= total {
            ToggleLook::On
        } else {
            ToggleLook::Half
        }
    }
}

/// {ВЫВ решение порта} Кнопки «бег» (`k = 0`) и «сидя» (`k = 1`) при группе: вид по её членам, включена — если стойка доступна хоть одному.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GroupStances {
    pub running: ToggleLook,
    pub crouching: ToggleLook,
    pub can_run: bool,
    pub can_crouch: bool,
}

/// Выбранное тело в виде, который читают три обновителя.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SelectedBody {
    /// `sub_515D60(person, 1..4)` — счётчик ран головы, тела, рук, ног В ЭТОМ порядке (порядок кодов зон, не виджетов).
    pub wounds: [i32; 4],
    /// Три ответа `sub_516DF0`, упакованные: бит 0 электро, бит 1 шок, бит 2 пламя.
    pub effects: u32,
    /// `*(graph+44) == 1`.
    pub running: bool,
    /// `*(graph+48) == 1`.
    pub crouching: bool,
    /// `sub_514A70` — `canRun`.
    pub can_run: bool,
    /// `sub_514AF0` — `canCrouch`.
    pub can_crouch: bool,
    /// `GameForm+0x28 & 1`.
    pub sticky_use: bool,
    /// `GameForm+0x28 & 4`.
    pub sticky_hack: bool,
    /// `sub_516C40` — `+72` хранилища, то есть ОТКУДА берётся активный предмет тела: `false` руки (слот `3`), `true` курсор быстрого доступа над группой `8`.
    ///
    /// {ВЫВ, F5} `GameFormDetail::QuickSlotSelector` (`sub_572D00`) читает ровно это и делает две вещи: виджет `13` показывается НАЖАТЫМ, пока флаг ненулевой, а стрелки (`1`/`2`) включены, только пока он `1` ([`Hud::sync`](crate::level::hud::Hud::sync)). Прежнее имя `backpack_open` было неверным дважды: ничего не открывает, и рюкзак — не та группа, что выбирается.
    pub fast_access: bool,
    /// `sub_537FC0(item)` для АКТИВНОГО предмета: основа `item_shader`, к которой клеится [`ICON_PREFIX`] (почему эта колонка, а не `item_model`, — там). `None` без активного предмета: `sub_466B30(this, nullptr)` — иконка скрыта, `ammo_desc` пуст. АКТИВНЫЙ предмет — `sub_516A10(storage, 0x7FF)`, как спрашивает `GameFormDetail::WeaponSelector` (`sub_5736C0`), а не предмет в руках; пока флаг быстрого доступа снят, это одно и то же.
    pub weapon_icon: Option<String>,
    /// Что говорит `ammo_desc`; патрон называет только оружейная ветка `WeaponSelector`.
    pub ammo_text: String,
    /// Цена одного выстрела по режимам `[aimed, snap, auto]`; `None` только в слоте очереди у оружия, которое КНОПКА autoshot отвергает (`qty_in_auto_shot <= 1`, ≙ [`crate::logic::shot::burst_available`]): цена отвечает для любого оружия ([`crate::logic::shot::mp_cost`]), гейт — на кнопке.
    pub shot_costs: [Option<i32>; 3],
    /// Активный предмет — ОРУЖИЕ: ветка `class == 1` у `WeaponSelector` (`sub_56F860`), единственная из четырёх, трогающая три кнопки режима огня. Не то же, что `weapon_icon.is_some()`: у гранаты или медикита под курсором быстрого доступа иконка ЕСТЬ, а `aimshot`/`snapshot`/`autoshot` должны оставаться серыми.
    pub active_is_weapon: bool,
    /// Какой из трёх выбран — индекс в [`SHOT_COST_WIDGETS`].
    pub fire_mode: usize,
    /// Живой баланс, с которым сравниваются цены.
    pub current_mp: i32,
    /// `sub_566AD0` — делает ли что-то кнопка `reload`.
    pub can_reload: bool,
}

/// Содержимое одного монитора бойца — запись `sub_4669B0` без полей, которыми порту нечего заполнять (шестисегментная полоса `+8`/`+12` и состояние портрета `+28`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MonitorRow {
    /// Индекс тела в этой сцене — чтобы клик назвал выбранное тело.
    pub body: usize,
    pub health: i32,
    pub max_health: i32,
    pub movepoints: i32,
    pub max_movepoints: i32,
    /// Рисуется ли `icon` на выбранной картинке.
    pub selected: bool,
    /// `sys_name` бойца — для пути портрета.
    pub sys_name: String,
    /// Какой из трёх вариантов портрета показать.
    pub portrait: PortraitState,
    /// ≙ бит 0 слова статуса записи (`sub_4682A0`, развилка `0x468323..0x468355`): боец сидит в носителе — панель зажигает `invehicle` (`pictures/interface/GameScreen/invehicle.tga`), и КЛИК по панели выделяет сидящего (единственный способ: с сетки он снят).
    pub in_vehicle: bool,
    /// ≙ бит 2 слова статуса: у бойца нераспределённые очки уровня — панель зажигает `levelup` и МИГАЕТ им (штамп `this+88` против `dword_70D960`, {ПСК sub_467800}).
    pub levelup: bool,
    /// ≙ бит 3 слова статуса: боец в панике — панель зажигает `inpanic`.
    pub in_panic: bool,
    /// ≙ бит 1 слова статуса: боец в движении — панель зажигает `inmovement`.
    pub in_movement: bool,
}

/// Панели бойцов `PersonMonitor` — `pm0..pm{N-1}` одним столбиком: {ДИЗ sub_463640} `for (i = 0; i < dword_6F2120; ++i) sprintf("pm%d")`, смещение `i * (region.h + 2)`; {ДАН} `dword_6F2120 = 8` в `.data` и `kdgame.exe`, и `polmis.exe`. Восемь — это и абсолютный предел отряда `sub_5C64B0` ([`crate::logic::squad::SQUAD_LIMIT`]): гости `cannot_dismiss = yes` (Мортимер и Морган ВЗ) вступают седьмым и восьмым. Шесть — число панелей ТЕХНИКИ (`vm0..vm5`, [`VEHICLE_MONITORS`]), не бойцов.
pub const MONITORS: usize = 8;

/// Период переворота фазы мигания `levelup` — {ПСК sub_467800}: `if (*(float*)&dword_70D960 − штамп) > 0.5 → toggle`; порт подаёт `clock_seconds` в секундах вместо счётчика кадров, полпериода = 0.5 с.
pub const LEVELUP_BLINK_PERIOD: f32 = 0.5;

/// Одна строка `VehicleMonitor`: содержимое, которое порт кладёт в панель пула `vm0..vm5` для робота из списка взлома. Виджеты листа (`health`, `movepoints`, `icon`) названы в `Scripts/interface/VehicleMonitor.txt`; писатель их текстов в оригинале не снят ({ВЫВ}, [`VEHICLE_MONITORS`]), порт заполняет живыми значениями тела — как `PersonMonitor::update` (`sub_4682A0`) кормит левые панели.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct VehicleRow {
    /// Номер тела (`GameScene::entities`) — он же ключ клика по строке.
    pub body: usize,
    /// Текст `health`: текущий пул живого тела (`sub_4666F0` пишет `itoa` живого пула).
    pub health: i32,
    /// Текст `movepoints`: живой баланс ОД (`sub_466820`); вне боя маскируется, как у монитора бойца ([`MP_MASKED`]) — {ВЫВ}: маскирует ли vm-панель оригинал, не снято; выбрана ветка монитора как родственная.
    pub movepoints: i32,
    /// Состояние `icon`-статика: два, 1 = `car_push.tga`. Это «выделено сейчас» (как кадр 22×15 значка — `IconExtended::SetState` `sub_466690`: флаг → `sub_4BC060(1)`), а не «взломано»: не-взломанных в списке нет по построению.
    pub selected: bool,
}

/// Сколько панелей `VehicleMonitor` строит `sub_461C70`: тот же ctor строит их циклом `sprintf("vm%d", i)` из ШЕСТИ (`lea esi, [edi+58h]`, `new(0x6C)` на итерацию, ctor `sub_4637F0`, раскладка — литерал `off_6F20FC` → `"VehicleMonitor"`, {ДИЗ 0x461E06..0x461E4F}). Каждая несёт 6 мест `place0..5` (2×3 внутри панели, `sub_4637F0`), тексты `health`/`movepoints` и `icon`-статик с ДВУМЯ состояниями (`static_states 2`; состояние 1 — `car_push.tga`, 0 — пустое: фон `car.tga` виден сам).
///
/// Утверждение `recon-vehicle-monitor.md` «экземпляр панели создаётся на каждого робота» ({ВЫВ} там) опровергнуто: xref `sub_4637F0` ЕДИНСТВЕННЫЙ и принадлежит ctor'у `GameScreen`. Пул строится всегда, панели рождаются скрытыми (`byte+12 = 0` в `sub_4637F0`), список взломанных роботов ведёт `HackVehicleMgr` (`GameScreen+152`) своими 22×15 значками (`sub_56C750` → `sub_463120` → `sub_462E50`). Кто занимает панели пула и пишет тексты — по всему образу НЕ НАЙДЕНО (строчные xrefs `health`/`movepoints` других писателей в тракте `GameScreen` не имеют). Порт занимает панель №n роботом №n списка взлома — {ВЫВ}; это же даёт кликабельную строку.
pub const VEHICLE_MONITORS: usize = 6;

/// Какой из трёх вариантов портрета показывает монитор бойца. Коды — значения поля `a2[1]` записи монитора в `sub_4682A0`; суффиксы — из образа по `off_6F2100` (`_gray`) и `off_6F2104` (`_dead`).
///
/// Селектор кода `0` ПРОЧИТАН — «жив, но не выделен»: {ДИЗ} развилка `0x4683FB`; состояние пишет `Icon::setPortrait` (`0x4668C0`) по событию `0x0B` от `ActiveContext::SetActive` (`0x51F950`), которое поднимают `Selector` (`sub_572F80`) и `Deselector` (`sub_571F50`). Прежняя запись «селектор кода 0 не прочитан» лишала порт `Gray` ни разу.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PortraitState {
    Gray = 0,
    #[default]
    Normal = 1,
    Dead = 2,
}

/// Зазор между двумя стопкой мониторов — `i * (region.bottom - region.top + 2)` в `sub_461C70`.
pub(super) const MONITOR_GAP: i32 = 2;

/// Логический путь портрета монитора: `"pictures/interface/portraits/" + sys_name + suffix + ".tga"`; пустой `sys_name` — пустая строка (грузить нечего).
#[must_use]
pub fn portrait_path(sys_name: &str, state: PortraitState) -> String {
    if sys_name.is_empty() {
        return String::new();
    }
    let suffix = match state {
        PortraitState::Gray => "_gray",
        PortraitState::Normal => "",
        PortraitState::Dead => "_dead",
    };
    format!("pictures/interface/portraits/{sys_name}{suffix}.tga")
}

/// Портрет ЛИСТА ПЕРСОНАЖА — большой, не монитора. {ДИЗ} `sub_46E0B0` (`0x46E0B0`) строит путь как `off_6F25F8 + sys_name + off_6F25FC` и отдаёт виджету `hero_portrait` (`0x46E1C3 push dword ptr [0x6f25fc]`); указатели в образе: `[0x6F25F8] -> 0x685060 "Pictures/Interface/Portraits/"`, `[0x6F25FC] -> 0x6864B4 "_big.tga"`. {ДАН} поставка: 37 файлов `*_big.tga` по 64.9 КБ против 4.8 КБ у мониторных. Это НЕ [`portrait_path`] с четвёртым состоянием: у монитора три состояния одного размера, а `_big` — другой размер и потребитель (`InventoryScreen`); смешение предложило бы монитору состояние, которого у него нет.
#[must_use]
pub fn hero_portrait_path(sys_name: &str) -> String {
    if sys_name.is_empty() {
        return String::new();
    }
    format!("pictures/interface/portraits/{sys_name}_big.tga")
}

/// ≙ `sub_571B50` (`0x571B50`): массив из пяти int для `setBodyState` по счётчикам ран зон выбранного тела и трём статусным эффектам. Пороги дизассемблированы (`cmp ecx,1` / `cmp ecx,5` / `cmp ecx,0xf` с `setg`, модуль); порядок аргументов — зон `head, body, hands, legs` (коды `sub_515D60`), в том же порядке читает массив `setBodyState`.
#[must_use]
pub fn body_state(wounds: [i32; 4], effects: u32) -> [i32; 5] {
    let step = |count: i32| {
        if count <= 1 {
            1
        } else if count <= 5 {
            2
        } else {
            3 + i32::from(count > 15)
        }
    };
    [
        step(wounds[0]),
        step(wounds[1]),
        step(wounds[2]),
        step(wounds[3]),
        effects as i32,
    ]
}

/// ≙ `sub_55E4B0` (`0x55E4B0`): текст и цвет цены выстрела. Зелёный, когда тело может оплатить ИЛИ боя нет: `v9 = v7 >= v4 || v14 != 0`, `v14` — `sub_5C3800` (`true` при «боя НЕТ»); иначе красный. Режим, которого у оружия нет, ничего не показывает.
#[must_use]
pub fn shot_cost_texts(
    costs: [Option<i32>; 3],
    current_mp: i32,
    in_combat: bool,
) -> [(String, u32); 3] {
    costs.map(|cost| match cost {
        None => (String::new(), COST_AFFORDABLE),
        Some(price) => {
            let affordable = current_mp >= price || !in_combat;
            (
                price.to_string(),
                if affordable {
                    COST_AFFORDABLE
                } else {
                    COST_TOO_DEAR
                },
            )
        }
    })
}

/// ≙ `printf`'s `%0.3d` для одного целого: минимум три цифры, добитые нулями слева. Флаг `0` при заданной ТОЧНОСТИ в C игнорируется: `%0.3d` ≡ `%.3d`, знак минуса в три цифры не входит (`-5` → `-005`, не `-05`). Отрицательных ОД у порта нет, но повторяется именно printf, а не `{:03}`, чтобы правка формата не поехала молча.
#[must_use]
pub(super) fn printf_0_3d(value: i32) -> String {
    let sign = if value < 0 { "-" } else { "" };
    format!("{sign}{:03}", value.unsigned_abs())
}

/// Виджет `moral` листа персонажа: `"%0.3d/%0.3d"` — текущая и максимальная мораль (`sub_46D580`, поля `a2[19]`/`a2[20]` из `sub_516740` и `sub_4BB400`). {ДИЗ}
#[must_use]
pub fn hero_moral_text(current: i32, max: i32) -> String {
    format!("{}/{}", printf_0_3d(current), printf_0_3d(max))
}

/// Что ЭКРАН ГЕРОЯ (`InventoryScreen.txt`) пишет в текстовый виджет `move`. {ДИЗ} `sub_46D580`
/// (`0x46D580`) — лист персонажа; развилка по `sub_5C3800` (та же «боя НЕТ»), формат разный:
///
/// ```text
/// вне боя:  sub_46C4E0("---/%0.3d")   << max            -> findWidget("move")->setText(...)
/// в бою:    sub_46C4E0("%0.3d/%0.3d") << current << max -> findWidget("move")->setText(...)
/// ```
///
/// Расхождение с монитором настоящее: монитор вне боя прячет ОБА числа ([`MP_MASKED`]), экран героя
/// — только ТЕКУЩИЕ (`---/050`); не причёсывать. {ДАН} `move` в
/// `Scripts/interface/InventoryScreen.txt` — `text_text` = `000/000` (плейсхолдер: три знакоместа).
#[must_use]
pub fn hero_move_text(current_mp: i32, max_mp: i32, in_combat: bool) -> String {
    if in_combat {
        format!("{}/{}", printf_0_3d(current_mp), printf_0_3d(max_mp))
    } else {
        format!("---/{}", printf_0_3d(max_mp))
    }
}
