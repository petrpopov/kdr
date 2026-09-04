//! ⭐ Блок G: два ряда иконок поверх `GameScreen` — видимые ВРАГИ и взламываемая ТЕХНИКА.
//!
//! Роль модуля — раскладка и наполнение обоих списков ЧИСТЫМИ функциями: сборка квадов и клик
//! живут в [`crate::level::scene`], здесь нет ни GPU, ни `GameScene`, поэтому всё ниже
//! проверяется юнит-тестом без окна.
//!
//! # Два менеджера, зеркальные по устройству и РАЗНЫЕ по правилам
//!
//! | | `EnemyIconMgr` (`GameScreen+148`) | `HackVehicleMgr` (`GameScreen+152`) |
//! |---|---|---|
//! | критерий | отношение к `"player"` == враг **и виден отряду** | `vehicle_size == robot` **и** маска команды РОВНО `player`; видимость НЕ важна |
//! | раскладка | правый край, снизу вверх, переполнение — столбцом левее ([`EnemyGrid`], `0x468060`) |
//! | | | верх экрана, слева направо, переполнение — строкой ниже ([`HackGrid`], `0x4681A0`) |
//! | клик | msg `8` (двойной ЛКМ) → плавно центрировать камеру, `0.2f` (`0x4654A0` → `0x56E030`); одинарный клик ничего не делает | msg `2` → выделить машину (`sub_56B0E0`); msg `8` → та же камера |
//! | «selected» | видит ли врага **текущий выбранный боец** | **является ли машина текущим выделенным телом** |
//!
//! ⚠️ **Иконка врага появляется, пока его видит хоть кто-то из отряда, а ПОДСВЕЧИВАЕТСЯ, только
//! когда его видит именно выбранный боец.** Это два разных условия, и в [`EnemyEntry`] они
//! разнесены по разным полям намеренно.
//!
//! # Техника: как оригинал НАБИРАЕТ список и чем подсвечивает (правка F4, 2026-08-13)
//!
//! [ДИЗ] `sub_570D30` (`0x570D30`) — единственный, кто пополняет список `HackVehicleMgr`
//! (`GameScreen+0x98`), и он обрабатывает **только событие `3`** (`je 0x570D5D` @ `0x570D3C`):
//!
//! ```text
//! 0x570D74  call 0x5B23E0   ; -> info машины
//! 0x570D7B  call 0x517300   ; 0x517302: cmp [ecx+0x34],1 ; sete al   = vehicle_size "robot"
//! 0x570D86  call 0x516670   ; текущая маска команды
//! 0x570D8B  cmp eax,4 ; jne ; РОВНО player  (2 = enemy, 8 = civilian)
//! 0x570D93  call 0x56C750   ; добавить в список
//! ```
//!
//! Событие `3` рождается ровно в одном месте всего образа — `ChangeTeam` (`sub_5287F0`, `push 3`
//! @ `0x528AC9`). ⇒ один взлом = ровно одна панель, структурно. Удаление — по событиям сущности
//! `1`/`6`, полная очистка — по событию Spawner `4`.
//!
//! [ДИЗ] Подсветка — НЕ «взломана»: в список не попадают не-взломанные, признак был бы
//! константой. Кадр иконки переключает «активность» тела:
//! `IconExtended::SetState` (`0x466690`: `mov [ecx+0x14],eax` / `test al,1` → `Static::SetState`)
//! и `ActiveContext::SetActive` (`0x51F950`: `cmp [ecx+0x30],al` / `je` / `mov [ecx+0x30],al` /
//! `push 0xB` / `call 0x50F660`) — смена флага сама рождает событие `11`, по которому
//! `sub_570CE0` переписывает состояние иконки. Флаг ставит слот 3 `GameFormDetail::Selector`
//! (`sub_572F80`), снимает слот 3 `Deselector` (`sub_571F50`); оба применяет `sub_56B0E0` при
//! смене выделения. Состояние `1` = `hv_icon_selected.tga`, `0` = `hv_icon.tga`.
//!
//! ⭐ Побочно, [ДИЗ] `sub_572F80` активирует **заодно носителя** (`sub_515EE0`): при выделении
//! бойца, сидящего в машине, подсвечивается и иконка самой машины, а `Deselector` симметрично
//! гасит. ⛔ **В порту не воспроизведено и не выдумано**: понятия «боец сидит в машине» у порта
//! нет вовсе — `GameScene::cursor_selection` пишет `in_vehicle: false` литералом, `carrier` везде
//! `None`. Заводить его ради подсветки значило бы изобрести механизм.
//!
//! ⛔ **РАСХОЖДЕНИЕ, продублированное в `oracle/KNOWN_DIVERGENCES.md`**: оригинал ведёт СПИСОК,
//! пополняемый событием смены команды, а порт пересобирает предикат
//! (`is_vehicle && is_robot && team == player && !dead`) каждый кадр. Два следствия, поимённо:
//!
//! 1. **Роботы, стоящие в команде игрока ИЗНАЧАЛЬНО.** Порт покажет их панелью с первого кадра,
//!    потому что предикат не спрашивает, как тело в эту команду попало. Проходит ли по такому
//!    роботу событие `3` в оригинале (то есть зовётся ли `ChangeTeam` при спавне/расстановке) —
//!    ⛔ **UNRESOLVED**: этот путь не прослежен, и наугад константу сюда никто не ставил.
//! 2. **Сохранение игры.** Список оригинала пишется в сейв (`sub_56D630`), то есть это
//!    СОСТОЯНИЕ, а не производная величина; у порта сохранять нечего — панели пересчитываются.
//!    ⇒ любое расхождение списка с предикатом (см. п. 1) оригинал бы пронёс через save/load,
//!    а порт — нет.
//!
//! # Что доказано дизассемблером, а что — вывод
//!
//! [ДИЗ] `sub_468060` (`0x468060`) и `sub_4681A0` (`0x4681A0`) — вся арифметика [`EnemyGrid`] и
//! [`HackGrid`], включая литералы `0xaa` (`0x468081`), `0x15e` (`0x4680af`), `-0x32`
//! (`0x4681d5`) и деление на шаг X (`idiv [0x6F2118]` @ `0x468218`).
//!
//! [ДИЗ] `sub_4618F0` (`0x4618F0`) — сборка одного виджета иконки: картинка ректом `(0, 0, W, H)`
//! с ДВУМЯ текстурами (индекс кадра = `selected`), затем текстовый ребёнок `"number"` шрифтом
//! `"oskar"` высотой 12 цветом `0xFFFF00`, поставленный неинтерактивным, чтобы клик проваливался
//! в родителя. Ни полосок здоровья, ни портрета — больше ни один дочерний виджет не создаётся.
//!
//! [ДИЗ] `sub_56C300` (`0x56C300`) — критерий добавления врага, `sub_570D30` (`0x570D30`) —
//! критерий добавления техники (разобран выше построчно).
//!
//! [ВЫВОД] Шаг сетки. Дефолты в `.data` (`0x6F20EC`/`0x6F20F0`, `0x6F2118`/`0x6F211C`) — `32/32`,
//! но `sub_4618F0` перезаписывает их размером ТЕКСТУРЫ через `sub_460290` → `GetSurfaceDesc`.
//! [ДАН] Шипнутые `.tga` — 22×15, 32 bpp; `sub_460290` читает размер поверхности DirectDraw, а не
//! файла, поэтому округляющий до степени двойки загрузчик дал бы `32×16`. Порт берёт размер СВОЕЙ
//! текстуры ([`ICON_SIZE`]) и записал вопрос в `oracle/KNOWN_DIVERGENCES.md`, а не выбрал наугад.
//!
//! ⭐ **Словарь кодов клика прочитан (KDR-68, 2026-09-04)**. Писатель кода — `sub_4BBF40`
//! (слот 33 `Static`, чей потомок «icon» принимает клик): он ВЫЧИСЛЯЕТ номер события мыши
//! в своё поле `+0x50` и уведомляет родителя слотом 12. Словарь: `1` = только наведение,
//! `2` = фронт нажатия ЛКМ (одинарный клик), `3` = отпускание ЛКМ, `4` = ЛКМ удерживается,
//! `5/6/7` = то же для ПКМ, `8` = двойной клик ЛКМ (флаг `0x70DA78`), `9` = двойной ПКМ.
//! Потребители: значок врага — только `8`; значок техники — `2` (выделить) и `8` (камера);
//! 14 HUD-кнопок (`sub_4657B0`, `cmp [esi+0x50], 2`) — только `2`. Детектор пары ≙ `CMouse`
//! ([`crate::level::double_click`]); спека —
//! `docs/superpowers/specs/2026-09-04-kdr68-icon-click-single-vs-double.md`.

/// Размер одной иконки в пикселях — он же ШАГ сетки в обоих менеджерах (`sub_4618F0` пишет
/// `dwWidth`/`dwHeight` поверхности и в рект картинки, и в шаг раскладки).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IconSize {
    pub width: i32,
    pub height: i32,
}

impl Default for IconSize {
    fn default() -> Self {
        ICON_SIZE
    }
}

/// [ДАН] Размер шипнутых `pictures/interface/gamescreen/*_icon.tga` — 22×15, 32 bpp, альфа 255
/// везде. См. модульный докомментарий о том, почему это не обязательно `32×16`.
pub const ICON_SIZE: IconSize = IconSize {
    width: 22,
    height: 15,
};

/// [ДИЗ] `sub ecx, 0xaa` @ `0x468081` — на сколько выше нижнего края экрана стоит НИЗ колонки
/// врагов.
pub const ENEMY_BOTTOM_MARGIN: i32 = 170;

/// [ДИЗ] `cmp eax, 0x15e` @ `0x4680af` — выше этой линии колонка врагов не поднимается, какой бы
/// свободной ни была правая сторона.
pub const ENEMY_TOP_LIMIT: i32 = 350;

/// [ДИЗ] `lea eax, [ecx-0x32]` @ `0x4681d5` — отступ ряда техники и от левой панели, и от правой.
pub const HACK_MARGIN: i32 = 50;

/// Ширина панели `VehicleMonitor` — `485,0,639,66` в `Scripts/interface/VehicleMonitor.txt`.
///
/// ⚠️ Константа, а не измерение: порт этой панели ещё НЕ строит
/// ([`crate::level::hud::Hud`] держит только `GameScreen`, шесть `PersonMonitor` и
/// `MessageWindow`), а `sub_4681A0` вычитает именно её ширину из ширины экрана. Взять число из
/// шипнутого файла честнее, чем притвориться, что справа ничего нет.
pub const VEHICLE_MONITOR_WIDTH: i32 = 154;

/// [ДИЗ] `sub_4618F0`: лицо шрифта дочернего виджета `"number"`.
pub const NUMBER_FACE: &str = "oskar";

/// [ДИЗ] `sub_4618F0`: высота текстового бокса номера.
pub const NUMBER_HEIGHT: i32 = 12;

/// [ДИЗ] `sub_4618F0`: `text_color` номера — жёлтый.
pub const NUMBER_COLOR: u32 = 0x00FF_FF00;

/// Две текстуры иконки врага, ИНДЕКСИРУЕМЫЕ `selected` — `[обычная, подсвеченная]`, порядок
/// `sub_4BC060` (`Static::SetState`).
pub const ENEMY_PICTURES: [&str; 2] = [
    "pictures/interface/gamescreen/enemy_icon.tga",
    "pictures/interface/gamescreen/enemy_icon_selected.tga",
];

/// То же для взламываемой техники.
pub const HACK_PICTURES: [&str; 2] = [
    "pictures/interface/gamescreen/hv_icon.tga",
    "pictures/interface/gamescreen/hv_icon_selected.tga",
];

/// Каждая картинка обоих менеджеров — для ленивой догрузки: ни одну из четырёх не называет ни один
/// виджет `Scripts/interface/*.txt`, поэтому перепись по `ui::screen_assets` их не видит.
#[must_use]
pub fn pictures() -> [&'static str; 4] {
    [
        ENEMY_PICTURES[0],
        ENEMY_PICTURES[1],
        HACK_PICTURES[0],
        HACK_PICTURES[1],
    ]
}

/// ⭐ [ДИЗ] `sub_468060` (`0x468060`): колонка врагов у правого края, снизу вверх.
///
/// ```text
/// baseY  = screen_h - 170                                      ; sub ecx, 0xaa @ 0x468081
/// limitY = min(rect.top первой СВОБОДНОЙ панели vm0..vm5, 350) ; cmp eax, 0x15e @ 0x4680af
/// rows   = (baseY - limitY) / H
/// col = n / rows;  row = n % rows
/// x = screen_w - W * (col + 1)
/// y = baseY     - H * (row + 1)
/// ```
///
/// Массив `GameScreen+0x58` — шесть панелей (пары `{Widget*, bool used}`, шаг 8), скан ищет первую
/// СВОБОДНУЮ, то есть низ занятой части колонки мониторов. В порте это
/// [`crate::level::hud::Hud::free_panel_top`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnemyGrid {
    screen_width: i32,
    base_y: i32,
    limit_y: i32,
    rows: i32,
    size: IconSize,
}

impl EnemyGrid {
    /// `free_panel_top` — абсолютный `rect.top` первой свободной панели мониторов.
    #[must_use]
    pub fn new(screen_width: i32, screen_height: i32, free_panel_top: i32, size: IconSize) -> Self {
        let base_y = screen_height - ENEMY_BOTTOM_MARGIN;
        let limit_y = free_panel_top.min(ENEMY_TOP_LIMIT);
        // ⚠️ Порт, не оригинал: `sub_468060` делит без проверки и на вырожденном экране разделил
        // бы на ноль. Одна строка -- худшее, что здесь может выйти, и это лучше падения.
        let rows = ((base_y - limit_y) / size.height.max(1)).max(1);
        EnemyGrid {
            screen_width,
            base_y,
            limit_y,
            rows,
            size,
        }
    }

    /// Сколько иконок помещается в один столбец.
    #[must_use]
    pub fn rows(&self) -> i32 {
        self.rows
    }

    /// Нижняя линия колонки — `screen_h - 170`.
    #[must_use]
    pub fn base_y(&self) -> i32 {
        self.base_y
    }

    /// Верхняя граница колонки — `min(первая свободная панель, 350)`.
    #[must_use]
    pub fn limit_y(&self) -> i32 {
        self.limit_y
    }

    /// Левый верхний угол `n`-й иконки, отсчёт с нуля.
    #[must_use]
    pub fn slot(&self, n: usize) -> (i32, i32) {
        let n = n as i32;
        let col = n / self.rows;
        let row = n % self.rows;
        (
            self.screen_width - self.size.width * (col + 1),
            self.base_y - self.size.height * (row + 1),
        )
    }
}

/// ⭐ [ДИЗ] `sub_4681A0` (`0x4681A0`): ряд техники по верху экрана, слева направо.
///
/// ```text
/// maxX   = screen_w - vm0.width - 50   ; lea eax,[ecx-0x32] @ 0x4681d5
/// startX = <правый край панели мониторов> + 50
/// cols   = (maxX - startX) / W         ; idiv [0x6F2118] @ 0x468218
/// x = startX + W * (n % cols)
/// y =          H * (n / cols)
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HackGrid {
    start_x: i32,
    max_x: i32,
    columns: i32,
    size: IconSize,
}

impl HackGrid {
    /// `panel_right` — правый край панели мониторов слева (`pm0`).
    #[must_use]
    pub fn new(screen_width: i32, panel_right: i32, size: IconSize) -> Self {
        let start_x = panel_right + HACK_MARGIN;
        let max_x = screen_width - VEHICLE_MONITOR_WIDTH - HACK_MARGIN;
        // Та же портовая страховка, что и в [`EnemyGrid::new`], и по той же причине.
        let columns = ((max_x - start_x) / size.width.max(1)).max(1);
        HackGrid {
            start_x,
            max_x,
            columns,
            size,
        }
    }

    /// Сколько иконок помещается в одну строку.
    #[must_use]
    pub fn columns(&self) -> i32 {
        self.columns
    }

    /// Левый край ряда.
    #[must_use]
    pub fn start_x(&self) -> i32 {
        self.start_x
    }

    /// Правая граница ряда — `screen_w - vm0.width - 50`.
    #[must_use]
    pub fn max_x(&self) -> i32 {
        self.max_x
    }

    /// Левый верхний угол `n`-й иконки, отсчёт с нуля.
    #[must_use]
    pub fn slot(&self, n: usize) -> (i32, i32) {
        let n = n as i32;
        (
            self.start_x + self.size.width * (n % self.columns),
            self.size.height * (n / self.columns),
        )
    }
}

/// Кандидат в список врагов: тело, которое ХОТЬ КТО-ТО из отряда видит.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnemyEntry {
    /// ⭐ `R4a1`: НОМЕР СУЩНОСТИ — слот `GameScene::entities`, он же ключ `GameScene::body`.
    pub body: usize,
    /// Видит ли это тело ИМЕННО выбранный боец — только это зажигает жёлтую рамку.
    pub seen_by_selected: bool,
    /// Имя сущности — подсказка иконки.
    pub name: String,
}

/// Кандидат в список техники: робот В КОМАНДЕ ИГРОКА, видимость роли не играет.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HackEntry {
    pub body: usize,
    /// Является ли эта машина ТЕКУЩИМ ВЫДЕЛЕННЫМ телом — только это зажигает жёлтую рамку.
    ///
    /// ⚠️ До 2026-08-13 поле называлось `hacked` и заполнялось командой; это было невозможно по
    /// построению — не-взломанных в списке нет, флаг был бы константой. Настоящий признак —
    /// «активность» (`ActiveContext::SetActive` `0x51F950` → событие `11` → `sub_570CE0`).
    pub is_selected_body: bool,
    pub name: String,
    pub health: i32,
    pub max_health: i32,
}

/// Какой из двух менеджеров поставил иконку — от этого зависит, что делает клик.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconKind {
    /// `EnemyIconMgr`: клик только центрирует камеру.
    Enemy,
    /// `HackVehicleMgr`: клик ещё и выделяет машину.
    Vehicle,
}

/// [ДИЗ] `sub_4654A0` (`0x4654A0`) → `sub_56E030` (`0x56E030`): с какой длительностью полёта клик
/// по иконке центрирует камеру. Константа `0.2f` вписана обоими менеджерами.
pub const CAMERA_SECONDS: f32 = 0.2;

/// Одна поставленная иконка — всё, что нужно и для отрисовки, и для клика.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Icon {
    /// ⭐ `R4a1`: НОМЕР СУЩНОСТИ — слот `GameScene::entities`, он же ключ `GameScene::body`.
    pub body: usize,
    pub kind: IconKind,
    /// [ДИЗ] `sprintf("%d", n + 1)` — порядковый номер В СПИСКЕ, с единицы, а не индекс тела.
    pub number: usize,
    pub selected: bool,
    pub x: i32,
    pub y: i32,
    /// Уже выбранная по `selected` из [`ENEMY_PICTURES`]/[`HACK_PICTURES`].
    pub picture: &'static str,
    /// Текст подсказки. ⚠️ Порт её пока НЕ рисует — слоя всплывающих подсказок в нём нет вообще
    /// (`Hud::tip_at` тоже никем не вызван). Строка строится и покрыта тестом, чтобы слой, когда
    /// он появится, не переизобретал формат.
    pub tip: String,
}

/// Итог кадра — оба списка сразу, в порядке отрисовки.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IconFrame {
    pub enemies: Vec<Icon>,
    pub vehicles: Vec<Icon>,
}

impl IconFrame {
    /// Обе пачки подряд — для обхода на отрисовке и на клике.
    pub fn all(&self) -> impl Iterator<Item = &Icon> {
        self.enemies.iter().chain(self.vehicles.iter())
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.enemies.is_empty() && self.vehicles.is_empty()
    }
}

/// Расставить врагов по [`EnemyGrid`] в порядке, в котором они пришли.
#[must_use]
pub fn place_enemies(grid: &EnemyGrid, entries: &[EnemyEntry]) -> Vec<Icon> {
    entries
        .iter()
        .enumerate()
        .map(|(n, entry)| {
            let (x, y) = grid.slot(n);
            Icon {
                body: entry.body,
                kind: IconKind::Enemy,
                number: n + 1,
                selected: entry.seen_by_selected,
                x,
                y,
                picture: ENEMY_PICTURES[usize::from(entry.seen_by_selected)],
                tip: entry.name.clone(),
            }
        })
        .collect()
}

/// Расставить технику по [`HackGrid`].
#[must_use]
pub fn place_vehicles(grid: &HackGrid, entries: &[HackEntry]) -> Vec<Icon> {
    entries
        .iter()
        .enumerate()
        .map(|(n, entry)| {
            let (x, y) = grid.slot(n);
            Icon {
                body: entry.body,
                kind: IconKind::Vehicle,
                number: n + 1,
                selected: entry.is_selected_body,
                x,
                y,
                picture: HACK_PICTURES[usize::from(entry.is_selected_body)],
                tip: vehicle_tip(&entry.name, entry.health, entry.max_health),
            }
        })
        .collect()
}

/// [ДИЗ] `0x461A70–0x461B83`: подсказка техники — `"{имя} ({cur}/{max})"` из полей `entity+60` и
/// `entity+64`. У врага подсказка — голое имя, поэтому своей функции ей не нужно.
#[must_use]
pub fn vehicle_tip(name: &str, health: i32, max_health: i32) -> String {
    format!("{name} ({health}/{max_health})")
}

/// Куда лечь тексту номера внутри иконки.
///
/// ⛔ **Решение порта.** `sub_4618F0` создаёт `"number"` дочерним виджетом со своим ректом, и
/// этот рект в разведке не назван — известны только шрифт, высота 12 и цвет. Левый верхний угол
/// иконки со сдвигом в один пиксель — наименьшее допущение, какое можно сделать, не выдумывая
/// чисел.
#[must_use]
pub fn number_origin(x: i32, y: i32) -> (i32, i32) {
    (x + 1, y + 1)
}

/// Иконка под точкой устройства, или `None`.
///
/// Иконки двух менеджеров не пересекаются (один ряд по верху, одна колонка справа), поэтому
/// порядок обхода на результат не влияет.
#[must_use]
pub fn hit(frame: &IconFrame, size: IconSize, x: i32, y: i32) -> Option<&Icon> {
    frame.all().find(|icon| {
        x >= icon.x && x < icon.x + size.width && y >= icon.y && y < icon.y + size.height
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enemy_column_hugs_the_right_edge_and_grows_upward() {
        let grid = EnemyGrid::new(1280, 720, 0, ICON_SIZE);
        assert_eq!(grid.base_y(), 720 - 170);
        assert_eq!(grid.limit_y(), 0);
        assert_eq!(grid.rows(), 550 / 15);
        // Первая иконка -- в правом нижнем углу колонки, ВЫШЕ базовой линии на свою высоту.
        assert_eq!(grid.slot(0), (1280 - 22, 550 - 15));
        // Вторая -- прямо над первой.
        assert_eq!(grid.slot(1), (1280 - 22, 550 - 30));
    }

    #[test]
    fn enemy_icon_overflow_moves_a_column_to_the_left() {
        // Родное 640x480: baseY = 310, зажим 350 не срабатывает НИКОГДА (310 < 350), высоту
        // колонки задаёт только стопка мониторов. Пять живых панелей -> первая свободная в 295.
        let grid = EnemyGrid::new(640, 480, 295, ICON_SIZE);
        assert_eq!(grid.rows(), 1);
        assert_eq!(grid.slot(0), (640 - 22, 310 - 15));
        assert_eq!(grid.slot(1), (640 - 44, 310 - 15));
    }

    /// ⚠️ Открытое расхождение, зафиксированное тестом, а не спрятанное: полный отряд из шести
    /// мониторов кладёт первую свободную панель на `348`, а `baseY` на 640x480 равен `310`, то
    /// есть места под колонку врагов не остаётся вовсе. Порт вместо деления на отрицательное
    /// число рисует один ряд.
    #[test]
    fn a_full_squad_at_640x480_leaves_no_room_and_the_port_still_answers() {
        let grid = EnemyGrid::new(640, 480, 348, ICON_SIZE);
        assert!(grid.base_y() < grid.limit_y());
        assert_eq!(grid.rows(), 1);
    }

    #[test]
    fn enemy_icon_limit_is_clamped_at_350() {
        // Панели кончились -- скан не нашёл свободной, и остаётся только зажим 0x15e.
        let grid = EnemyGrid::new(1280, 720, i32::MAX, ICON_SIZE);
        assert_eq!(grid.limit_y(), ENEMY_TOP_LIMIT);
        assert_eq!(grid.rows(), (550 - 350) / 15);
    }

    #[test]
    fn enemy_icons_wrap_by_rows_not_by_columns() {
        let grid = EnemyGrid::new(1280, 720, 500, ICON_SIZE);
        // baseY 550, limitY 350 (зажат) -> rows = 13.
        assert_eq!(grid.rows(), 13);
        let (first_x, _) = grid.slot(0);
        let (twelfth_x, _) = grid.slot(12);
        let (thirteenth_x, thirteenth_y) = grid.slot(13);
        assert_eq!(first_x, twelfth_x, "первые 13 -- один столбец");
        assert_eq!(thirteenth_x, first_x - 22, "14-я уходит столбцом левее");
        assert_eq!(thirteenth_y, 550 - 15, "и начинает его снова снизу");
    }

    #[test]
    fn hack_icon_row_runs_along_the_top() {
        let grid = HackGrid::new(1280, 108, ICON_SIZE);
        assert_eq!(grid.start_x(), 158);
        assert_eq!(grid.max_x(), 1280 - 154 - 50);
        assert_eq!(grid.columns(), (1076 - 158) / 22);
        assert_eq!(grid.slot(0), (158, 0));
        assert_eq!(grid.slot(1), (158 + 22, 0));
    }

    #[test]
    fn hack_icon_overflow_moves_a_row_down() {
        let grid = HackGrid::new(640, 108, ICON_SIZE);
        // (640 - 154 - 50 - 158) / 22 = 278 / 22 = 12
        assert_eq!(grid.columns(), 12);
        assert_eq!(grid.slot(12), (158, 15));
        assert_eq!(grid.slot(13), (158 + 22, 15));
    }

    #[test]
    fn an_enemy_seen_only_by_a_squadmate_is_listed_but_not_highlighted() {
        let grid = EnemyGrid::new(1280, 720, 116, ICON_SIZE);
        let icons = place_enemies(
            &grid,
            &[
                EnemyEntry {
                    body: 7,
                    seen_by_selected: false,
                    name: "controler".to_owned(),
                },
                EnemyEntry {
                    body: 9,
                    seen_by_selected: true,
                    name: "bandit".to_owned(),
                },
            ],
        );
        assert_eq!(icons[0].body, 7);
        assert_eq!(icons[0].number, 1, "номер -- порядковый, с единицы");
        assert!(!icons[0].selected);
        assert_eq!(icons[0].picture, ENEMY_PICTURES[0]);
        assert_eq!(icons[0].tip, "controler");
        assert_eq!(icons[1].number, 2);
        assert!(icons[1].selected);
        assert_eq!(icons[1].picture, ENEMY_PICTURES[1], "жёлтая рамка");
    }

    #[test]
    fn only_the_currently_selected_vehicle_wears_the_selected_frame() {
        let grid = HackGrid::new(1280, 108, ICON_SIZE);
        let icons = place_vehicles(
            &grid,
            &[
                HackEntry {
                    body: 3,
                    is_selected_body: true,
                    name: "robot_guard".to_owned(),
                    health: 40,
                    max_health: 120,
                },
                // Тоже взломан (иначе его в списке бы не было), но НЕ выделен.
                HackEntry {
                    body: 4,
                    is_selected_body: false,
                    name: "patrol_drone".to_owned(),
                    health: 10,
                    max_health: 10,
                },
            ],
        );
        assert_eq!(icons[0].picture, HACK_PICTURES[1]);
        assert!(icons[0].selected);
        assert_eq!(icons[0].tip, "robot_guard (40/120)");
        assert_eq!(
            icons[1].picture, HACK_PICTURES[0],
            "не выделен -- без рамки"
        );
        assert!(!icons[1].selected);
    }

    #[test]
    fn hit_testing_finds_the_icon_under_a_point_and_nothing_beside_it() {
        let enemy_grid = EnemyGrid::new(1280, 720, 116, ICON_SIZE);
        let hack_grid = HackGrid::new(1280, 108, ICON_SIZE);
        let frame = IconFrame {
            enemies: place_enemies(
                &enemy_grid,
                &[EnemyEntry {
                    body: 4,
                    seen_by_selected: true,
                    name: String::new(),
                }],
            ),
            vehicles: place_vehicles(
                &hack_grid,
                &[HackEntry {
                    body: 5,
                    is_selected_body: false,
                    name: String::new(),
                    health: 1,
                    max_health: 1,
                }],
            ),
        };
        assert_eq!(
            hit(&frame, ICON_SIZE, 1279, 549).map(|i| (i.body, i.kind)),
            Some((4, IconKind::Enemy))
        );
        assert_eq!(
            hit(&frame, ICON_SIZE, 158, 0).map(|i| (i.body, i.kind)),
            Some((5, IconKind::Vehicle))
        );
        // Ровно за правым/нижним краем -- полуоткрытый прямоугольник, как везде в `level::ui`.
        assert_eq!(hit(&frame, ICON_SIZE, 158 + 22, 0), None);
        assert_eq!(hit(&frame, ICON_SIZE, 640, 360), None);
    }

    #[test]
    fn every_shipped_icon_picture_is_named_once() {
        let all = pictures();
        assert_eq!(all.len(), 4);
        for (index, path) in all.iter().enumerate() {
            assert!(path.starts_with("pictures/interface/gamescreen/"));
            assert!(!all[..index].contains(path));
        }
    }
}
