//! Кнопки и события HUD: `WidgetEvent`, `HudAction`, `HudHit`, таблицы кнопок и повторов.

/// 14 пар `(base, hot)`, которые `sub_461C70` кладёт в `this+164+8k` / `this+168+8k`, в порядке индекса `k = (offset - 168) / 8`. Половина пар называет ОДИН виджет дважды: двумя строками (картинка и прозрачный слой нажатия поверх) описаны только `run`/`sit`/`special`/`use`/`endturn`/`menu`.
pub const BUTTONS: [(&str, &str); 14] = [
    ("run", "run_hot"),
    ("sit", "sit_hot"),
    ("special", "special_hot"),
    ("use", "use_hot"),
    ("eyes", "eyes"),
    ("roof", "roof"),
    ("journal", "journal"),
    ("endturn", "endturn_hot"),
    ("menu", "menu_hot"),
    ("visibility", "visibility"),
    ("autoshot", "autoshot"),
    ("snapshot", "snapshot"),
    ("aimshot", "aimshot"),
    ("backpack", "backpack"),
];

/// Индекс, который `sub_56B350` передаёт в `sub_466610(gameScreen, 8, 1)` при открытии внутриигрового меню, а `GameForm::on_enter` (`sub_56F9F0`) — с `0` при закрытии.
///
/// Разведка пометила пару «индекс 8 ↔ строки `menu`/`menu_hot`» как {ВЫВ}: она прочла арифметику (`[gs + 8*idx + 0xA4]`), но не порядок заполнения в конструкторе. Порту гадать не нужно: [`BUTTONS`] восстановлена по смещениям того же конструктора, и её слот 8 — именно `("menu", "menu_hot")`. Вывод и таблица порта сходятся, и эта константа — единственное место, где об этом сказано.
pub const MENU_BUTTON: usize = 8;

/// Пара `roof`/`roof_hot` — слот 5 [`BUTTONS`]: её картинка и есть состояние крыш (`sub_570080` читает его `sub_4649D0(gs, 5)`).
pub const ROOF_BUTTON: usize = 5;

/// Три виджета, которые `sub_4657B0` считает ПОВТОРЯЕМЫМИ: нажатие зажигает их, отпускание действует, уход указателя возвращает обратно. `sub_461C70` держит их в `this+276/+280/+284`, поэтому арифметика индекса у `sub_4647E0` — `+ 4 * j`, а не `+ 8 * k`, как у пар.
pub const REPEATS: [&str; 3] = ["reload", "up_arrow", "down_arrow"];

/// ≙ `Widget+80` — код события, который `Dialog::OnChildEvent` оставляет на виджете перед передачей экрану; по нему переключается `sub_4657B0`.
///
/// Числа оригинальные, ИМЕНА выведены. Разведка записи не нашла, и смысл кодов прочитан по форме веток `sub_4657B0`: `2` ставит повторяемую кнопку в нажатую картинку, `3` снимает её и ЗАПУСКАЕТ действие, `4` зажигает при наведении, `10` возвращает назад. `5` встречается только в ветке `weapon_icon`, рядом с `2`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WidgetEvent {
    /// Левая кнопка нажата над виджетом.
    Press = 2,
    /// Отпущена — именно она действует.
    Click = 3,
    /// Указатель пришёл.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    Enter = 4,
    /// Второй вид нажатия, только у `weapon_icon`.
    AltPress = 5,
    /// Указатель ушёл.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    Leave = 10,
}

/// ≙ `GameScreenController::onButton` (`sub_56DEE0`) и `onRepeat` (`sub_56DE20`) плюс три ветки, которые `sub_4657B0` разрешает по ИМЕНИ, а не по индексу.
///
/// Один enum на все три: с точки зрения вызывающего это одна диспетчеризация — клик пришёл в HUD, и вот что игра должна сделать.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HudAction {
    /// `k = 0`, `sub_56B490`/`sub_56B580` — бег ⇄ стойка.
    ToggleRun,
    /// `k = 1`, `sub_56B4E0`/`sub_56B580` — присед ⇄ стойка.
    ToggleCrouch,
    /// `k = 2`, `sub_56B700` — липкий бит ВЗЛОМА, `GameForm+0x28 ^= 4`.
    ToggleHack,
    /// `k = 3`, `sub_56B7B0` — липкий бит ИСПОЛЬЗОВАНИЯ.
    ToggleUse,
    /// `k = 4`, `sub_56FF10`.
    ToggleEyes,
    /// `k = 5`, `sub_570080` — тот же код, что у клавиши `Home`.
    ToggleRoof,
    /// `k = 6`, `sub_56B2B0`.
    OpenJournal,
    /// `k = 7`, `*(controller+12) = 6` — состояние сессии «ход окончен».
    EndTurn,
    /// `k = 8`, `sub_56B350`.
    OpenMenu,
    /// `k = 9`, `sub_56B670` — переключает липкий бит конусов обзора (`GameForm+40` бит 2).
    ///
    /// Бит принадлежит КОНУСНОЙ подсистеме (белые контуры, `sub_547CC0(0, …)`), а не слоям тактических меток; порт моделирует бит полем, конусов пока нет — ничего не рисует (`GameScene::visibility_zones_sticky`).
    ToggleVisibility,
    /// `k = 10`, `sub_56B440`.
    SelectAutoshot,
    /// `k = 11`, `sub_56B530`.
    SelectSnapshot,
    /// `k = 12`, `sub_56B3F0`.
    SelectAimshot,
    /// `k = 13`, `sub_56B780` — эта кнопка НЕ открывает инвентарь.
    ///
    /// {ВЫВ, F5} `sub_56B780` гоняет ту же цепочку, что клавиша `B`: `sub_538050` (тело →
    /// хранилище), `sub_516C40` (геттер `+72`), `sub_51FC00(!value)` (сеттер и уведомление `0x1F`).
    /// Ветка клавиши `B` гоняет ровно эти вызовы и экран не открывает {ДИЗ}; что `sub_56B780` —
    /// кнопка — та же цепочка, стоит в разделе «Подтверждения из HUD {ВЫВ}» (Hex-Rays;
    /// «байт-в-байт» в разведке, но метка {ВЫВ}, порт не повышает). Флаг выбирает источник
    /// АКТИВНОГО предмета (`sub_516A10`): `!= 1` — слот `3` (руки), `== 1` — курсор
    /// `StrategyDetail::UsualFastAccessStrategy`, группа `8` (все слоты, кроме `0`); тоже {ВЫВ}.
    /// Кнопки инвентаря в HUD нет: `I` (DIK `0x17`, `sub_56B270` → `sub_550850`) — единственный
    /// вход в `InventoryScreen`.
    ToggleFastAccess,
    /// `j = 0`, `sub_56DE20(0)` → `sub_566AD0`.
    Reload,
    /// `j = 2` — [`REPEATS`]`[2]`, `down_arrow` — `sub_56EFF0(hero, 1)`: ПРЕДЫДУЩИЙ предмет быстрого доступа. Клавиша `[` — тот же вызов.
    ///
    /// {ВЫВ, F5} `sub_56DE20` выполняет эту ветку, только пока тот же флаг `+72` равен `1` ([`HudAction::ToggleFastAccess`]); с руками как источником предмета обе стрелки мертвы — поэтому [`Hud::sync`](crate::level::hud::Hud::sync) включает два виджета только по этому флагу. Условие для двух КЛАВИШ снято с дизассемблера {ДИЗ}; условие для двух ВИДЖЕТОВ — из раздела, целиком построенного на псевдокоде Hex-Rays {ВЫВ}.
    PreviousItem,
    /// `j = 1` — [`REPEATS`]`[1]`, `up_arrow` — `sub_56EFF0(hero, 0)`: СЛЕДУЮЩИЙ предмет быстрого доступа, под тем же условием, что [`HudAction::PreviousItem`]. Клавиша `]` — тот же вызов.
    NextItem,
    /// `weapon_icon`, `sub_56E1A0` ветка ПКМ (`dword_70DA60`) — экран описания активного предмета.
    DescribeWeapon,
    /// `weapon_icon`, `sub_56E1A0` ветка ЛКМ (`dword_70DA54`) — `sub_56B5D0`: активный сканер включается (`sub_5303D0`), иначе липкий бит атаки. Описания на ЛКМ у оригинала нет.
    UseActiveItem,
    /// `message_up` (ВЕРХНЯЯ зона правой колонки), затем `message_control->SetState(2)` — встроенный `sub_464BA0` в `sub_4657B0`: цель размера панели делает один полушаг к ПОЛНОСТЬЮ ОТКРЫТОЙ. Тот же вызов у `Num +` (`sub_56A420`, DIK `0x4E`).
    ExpandMessages,
    /// `message_down` (НИЖНЯЯ зона), затем `message_control->SetState(1)` — встроенный `sub_4647A0`: один полушаг к ОПУЩЕННОЙ. Тот же вызов у `Num −` (DIK `0x4A`).
    CollapseMessages,
    /// `message_scroll_up` на левой колонке панели, затем `message_scroll->SetState(2)` — `sub_465BD0` прокручивает текстбокс на ОДНУ строку вверх (слот `+220`, шаг `1`; код `4` повторяет её под покоящимся курсором).
    ScrollMessagesUp,
    /// `message_scroll_down`, затем `message_scroll->SetState(1)` — одна строка вниз, так же.
    ScrollMessagesDown,
    /// Клик по панели бойца: `sub_56E140(idx, mode)` с режимом `1`.
    SelectSquadMember(usize),
    /// ОТПУСКАНИЕ ПКМ над панелью бойца: `sub_4654D0` даёт код `2` (`dword_70DA64` = отпускание ПКМ), а `sub_56E0A0` case 2 открывает `sub_550850` — ИНВЕНТАРЬ ЭТОГО бойца, тот же экран, что клавиша `I` у выделенного. У `vehiclemonitor` (`sub_56E140`) случая 2 нет: ПКМ там ничего не делает, и экшен для него не рождается.
    OpenInventoryOf(usize),
}

/// Попадание куда-то в HUD.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HudHit {
    /// Виджет самого `GameScreen`.
    Widget(String),
    /// i-я панель бойца.
    Monitor(usize),
    /// i-я панель `VehicleMonitor` — строка взломанного робота №i списка (`hack_vehicle_roster`); клик/двойной клик идут по словарю значка техники (`sub_465730`: код 2 → выделить, код 8 → камера).
    VehicleMonitor(usize),
    /// Любое место окна сообщений.
    MessageWindow,
}

/// ≙ переключатель `GameScreenController::onButton` (`sub_56DEE0`, `0x56DEE0`).
#[must_use]
pub fn button_action(button: usize) -> Option<HudAction> {
    Some(match button {
        0 => HudAction::ToggleRun,
        1 => HudAction::ToggleCrouch,
        2 => HudAction::ToggleHack,
        3 => HudAction::ToggleUse,
        4 => HudAction::ToggleEyes,
        5 => HudAction::ToggleRoof,
        6 => HudAction::OpenJournal,
        7 => HudAction::EndTurn,
        8 => HudAction::OpenMenu,
        9 => HudAction::ToggleVisibility,
        10 => HudAction::SelectAutoshot,
        11 => HudAction::SelectSnapshot,
        12 => HudAction::SelectAimshot,
        13 => HudAction::ToggleFastAccess,
        _ => return None,
    })
}

/// ≙ `GameScreenController::onRepeat` (`sub_56DE20`, `0x56DE20`): `0` — перезарядка, `1`/`2` —
/// курсор БЫСТРОГО ДОСТУПА (F5; не «предмет в руке»: руки — то, ОТ чего переключает флаг,
/// [`HudAction::ToggleFastAccess`]).
///
/// `1` — СЛЕДУЮЩИЙ, `2` — ПРЕДЫДУЩИЙ; два прохода разведки спорят: разведка привязок цитирует
/// case→аргумент из `sub_56DE20` («case 1 → `sub_56EFF0(e,0)`, case 2 → `sub_56EFF0(e,1)`») и
/// сводит клавиши с теми же аргументами («`[` … `sub_56EFF0(e,1)`; дубль виджета 2», «`]` …
/// `sub_56EFF0(e,0)`; дубль виджета 1») — два независимых утверждения, `1 = next`, `2 = previous`;
/// разведка экранов пишет «`[` … (= HUD `up_arrow`)», то есть `1 = previous`, но доказательства
/// case→аргумент не приводит. Порт следует первой; обе {ВЫВ} (Hex-Rays), проигравшая записана.
/// Порядок [`REPEATS`] не оспаривается: поля ctor — `276=reload`, `280=up_arrow`, `284=down_arrow`.
#[must_use]
pub fn repeat_action(repeat: usize) -> Option<HudAction> {
    Some(match repeat {
        0 => HudAction::Reload,
        1 => HudAction::NextItem,
        2 => HudAction::PreviousItem,
        _ => return None,
    })
}
