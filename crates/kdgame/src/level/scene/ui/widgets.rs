//! Интерфейс: запись в виджеты, лист героя, карточки предметов, отрисовка слотов.

use crate::level::scene::*;

/// Writes `value` into a `text` or a `textbox` widget alike — the two are different `Body`
/// variants and the shipped screens use both. Silently does nothing if the widget is missing
/// or is not a text-bearing body.
pub fn set_widget_text(screen: &mut crate::logic::interface::Screen, widget: &str, value: String) {
    use crate::logic::interface::Body;
    let Some(w) = screen.widget_mut(widget) else {
        return;
    };
    match &mut w.body {
        Body::Text(style) => style.text = value,
        Body::TextBox(tb) => tb.style.text = value,
        // Буфер ввода живёт в теле `edit`/`multiedit` (`sub_471210` читает его
        // слотом 168 при принятии) — сеттер обязан уметь и его.
        Body::Edit(edit) | Body::MultiEdit(edit) => edit.style.text = value,
        _ => {}
    }
}

/// ≙ блок виджета `move` в `sub_46D580` (`0x46D580`) — очки действия на ЭКРАНЕ ГЕРОЯ
/// (`InventoryScreen.txt`, лист персонажа).
///
/// Вне боя пишется `---/NNN` (маскируются только ТЕКУЩИЕ, максимум виден), в бою `NNN/NNN`, оба
/// числа в формате `%0.3d`. Обе строки формата и оговорка про расхождение с монитором бойца —
/// [`crate::level::hud::hero_move_text`].
///
/// Отдельной функцией, а не строкой внутри [`GameScene::sync_in_game_screens`], по той же причине,
/// по какой рядом живут [`set_widget_text`] и [`item_card_columns`]: так путь, которым ходит игра,
/// можно прогнать тестом по НАСТОЯЩЕМУ разобранному экрану.
pub fn set_hero_move(
    screen: &mut crate::logic::interface::Screen,
    current_mp: i32,
    max_mp: i32,
    in_combat: bool,
) {
    set_widget_text(
        screen,
        "move",
        crate::level::hud::hero_move_text(current_mp, max_mp, in_combat),
    );
}

/// Имя виджета большого портрета листа персонажа — `InventoryScreen.txt`, тип `widget`, регион
/// `166,62,350,234` (прямо над кнопкой `dismiss`). [ДАН]
pub(in crate::level::scene) const HERO_PORTRAIT_WIDGET: &str = "hero_portrait";

/// Восемь виджетов ЛЕВОЙ колонки листа персонажа, в порядке индексов менеджера повышения.
///
/// [ДИЗ] `sub_58AD60` (`0x58AD60`) читает у слота 3 менеджера восемь чисел и кладёт их в поля
/// `a2[6]`..`a2[12]` и `a2[18]`, а `sub_46D580` (`0x46D580`) раздаёт эти поля виджетам по именам —
/// отсюда и порядок: индекс `0` → `strength`, …, `6` → `sight`, `7` → `health`.
///
/// ⚠️ **Уточняет разведку.** `docs/audit/recon-stats-experience-and-events.md` §1.4 оставила
/// индексы `2` и `7` как «реакция или зрение — не установлено», а `6` назвала здоровьем с пометкой
/// [ВЫВ]. Порядок присваиваний в `sub_58AD60` снимает вопрос: `2` = реакция, `6` = зрение, `7` =
/// здоровье. Косвенное подтверждение: у индекса `6` единственный float-геттер (`sub_5164C0`), а
/// дробная колонка в `people.txt` как раз `sight_radius`.
pub(in crate::level::scene) const HERO_TRAIT_WIDGETS: [&str; 8] = [
    "strength",
    "dexterity",
    "reaction",
    "accuracy",
    "wisdom",
    "mechanics",
    "sight",
    "health",
];

/// Виджеты ПРАВОЙ колонки листа (`max` + имя левой) — блок B
/// плюс временная (`sub_589BE0`); имена — из шипнутого `InventoryScreen.txt` [ДАН]. Кнопки
/// leveluper'а именуются `<имя левой колонки>_flash_plus`/`_flash_minus` и разбираются в
/// [`Self::handle_screen_widget`] по [`HERO_TRAIT_WIDGETS`], чтобы порядок индексов жил в одном
/// списке.
pub(in crate::level::scene) const HERO_MAX_TRAIT_WIDGETS: [&str; 8] = [
    "maxstrength",
    "maxdexterity",
    "maxreaction",
    "maxaccuracy",
    "maxwisdom",
    "maxmechanics",
    "maxsight",
    "maxhealth",
];

/// Значения под [`HERO_TRAIT_WIDGETS`], в том же порядке; `None` там, где у порта числа нет вовсе
/// (машина, торговец, нерасшифрованный ряд) — тогда виджет остаётся с авторским плейсхолдером, а
/// не получает выдуманный ноль.
///
/// Правая колонка (`maxstrength`…`maxhealth`) — блок `B` данных персонажа (`sub_515D10`):
/// `people.txt` колонок максимума не несёт, поэтому она восстанавливается как «база +
/// применённая прокачка» и живёт в [`hero_max_trait_values`] — KDR-147,
/// та задача «экран характеристик с распределением очков», под которую здесь стояла оговорка.
///
/// **Каждый канал здесь — действующий канал `A` оригинала, то есть БАЗА
/// ПЛЮС БОНУС снаряжения** (`sub_516C50` ≙ интеллект — пара уже была живой, `sub_516760` ≙ сила,
/// реакция/точность — та же форма; зрение — `A[14] + A.float[26]`). Публичной функцией сделана
/// для parity-теста писателя имплантов (`sub_516F50`/`sub_516CD0`): лист обязан читать ТЕ ЖЕ
/// каналы, что выстрел и взлом, — сравнение идёт через настоящий читатель, не пересчётом в тесте.
#[must_use]
pub fn hero_trait_values(placement: &PopulationPlacement) -> [Option<i32>; 8] {
    [
        // Сила: канал `A[11] + A[21]` (`sub_516760`) — база плюс бонус имплантов.
        placement
            .strength
            .map(|value| value + placement.strength_bonus),
        // Ловкость: канал `A[13]` (`sub_581860`) — БЕЗ пары-бонуса, поэтому применённая
        // прокачка ([`PopulationPlacement::levelup`], D21/P5) — единственная живая добавка.
        placement
            .dexterity
            .map(|value| value + placement.levelup[crate::logic::levelup::DEXTERITY]),
        // Реакция: канал `A[9] + A[22]` — та же пара база+бонус.
        placement
            .reaction
            .map(|value| value + placement.reaction_bonus),
        // Точность: канал `A[10] + A[20]`; колонка `people.txt` целая, снимок хранится как
        // `f32` ради формулы точности ([`Self::effective_accuracy`]) — на экран уходит целая
        // часть, как её печатает `itoa`. Минус долг за бег `H[68]` (D19/P4): лист читает ТЕМ
        // ЖЕ каналом, что и выстрел, — штраф обязан быть виден в обоих.
        placement.accuracy.map(|value| {
            (value + placement.accuracy_bonus as f32 - placement.run_accuracy_debt as f32) as i32
        }),
        // Интеллект: `sub_516C50` = `A[8] + A[18]`, база ПЛЮС модификатор снаряжения — ровно та
        // пара, что порт уже держит двумя полями.
        Some(placement.wisdom + placement.wisdom_bonus),
        // Механика: канал `A[14]` (`sub_5165A0`) — без пары-бонуса, прокачка живёт в
        // [`PopulationPlacement::levelup`].
        placement
            .mechanics
            .map(|value| value + placement.levelup[crate::logic::levelup::MECHANICS]),
        // Зрение: `A[14] + A.float[26]` — единственный float-канал писателя; на экран уходит
        // целая часть радиуса.
        placement
            .sight
            .map(|(radius, _angle)| (radius + placement.sight_bonus) as i32),
        placement.health.map(|health| health.current),
    ]
}

/// Значения ПРАВОЙ колонки листа персонажа
/// (`maxstrength..maxhealth`), в порядке [`HERO_TRAIT_WIDGETS`] — блок B оригинала плюс
/// временная прибавка менеджера повышения (`sub_589BE0`), которую при показе прибавляет
/// кадровый синк ([`Self::sync_in_game_screens`]), как и у левой колонки.
///
/// Блок B — «максимум»: база `people.txt` плюс применённая прокачка
/// ([`PopulationPlacement::levelup`]), БЕЗ бонусов снаряжения (у оригинала пары `X[n]+X[n+10]`
/// есть только у блока A) и БЕЗ долга бега. HP — исключение: применение растит `health.max`
/// напрямую (`sub_589840` → B-сеттер `sub_51FC30`), поэтому B(HP) = `health.max`, а не
/// база + [`PopulationPlacement::levelup`].
///
/// До этой функции правая колонка листа не заполнялась вовсе — источник (блок B) появился
/// вместе с leveluper'ом; см. прежнюю оговорку в [`hero_trait_values`].
#[must_use]
pub fn hero_max_trait_values(placement: &PopulationPlacement) -> [Option<i32>; 8] {
    let levelup = &placement.levelup;
    [
        placement
            .strength
            .map(|value| value + levelup[crate::logic::levelup::STRENGTH]),
        placement
            .dexterity
            .map(|value| value + levelup[crate::logic::levelup::DEXTERITY]),
        placement
            .reaction
            .map(|value| value + levelup[crate::logic::levelup::REACTION]),
        placement
            .accuracy
            .map(|value| value as i32 + levelup[crate::logic::levelup::ACCURACY]),
        Some(placement.wisdom + levelup[crate::logic::levelup::WISDOM]),
        placement
            .mechanics
            .map(|value| value + levelup[crate::logic::levelup::MECHANICS]),
        placement
            .sight
            .map(|(radius, _angle)| (radius + levelup[crate::logic::levelup::SIGHT] as f32) as i32),
        placement.health.map(|health| health.max),
    ]
}

/// `"%0.2d"` — два знакоместа с ведущим нулём, как их печатает `sub_46C4E0` в `sub_46D580`.
/// Родственник [`crate::level::hud::hero_move_text`]'s `%0.3d`, и по той же причине повторяется
/// именно printf, а не `{:02}`: чтобы правка формата не поехала молча.
#[must_use]
pub(in crate::level::scene) fn printf_0_2d(value: i32) -> String {
    let sign = if value < 0 { "-" } else { "" };
    format!("{sign}{:02}", value.unsigned_abs())
}

/// M8/B3-3: turn one [`crate::logic::trade::StockEntry`] into the [`carried::Carried`] the trade
/// screen prices and shows an icon for — the "separate step" `crate::logic::trade::assortment`'s
/// own doc leaves for a caller that HAS [`ItemTables`] (the spawn path that rolls the entry does
/// not). Mirrors [`loadout`]'s private `build_direct`, not reused from it: that function is keyed
/// by [`crate::logic::items::ItemKind`] (five cases), this by
/// [`crate::logic::trade::TradeCategory`] (ten, because `traders.txt`'s own sections split
/// `equipment.txt` five ways where a spawn column never needs to).
///
/// Every resolved item is built EMPTY, per [`crate::logic::trade::assortment`]'s own doc: an
/// ammunition entry is a FULL pack (`count = Some(basic_quality)` — NOT `entry.count`, which is
/// how many SEPARATE packs are for sale, not how many rounds sit in one of them), and a weapon
/// carries no magazine at all (`ammo: None`). `None` only when the entry's own `sys_name` names no
/// row of the table its category points at — never observed on the shipped corpus (`traders.txt`'s
/// item rows are the same names `weapons.txt`/`ammunition.txt`/… carry), but a lookup miss is not
/// invented into an item.
#[must_use]
pub(in crate::level::scene) fn carried_for_stock(
    entry: &crate::logic::trade::StockEntry,
    tables: &ItemTables,
) -> Option<carried::Carried> {
    use crate::logic::trade::TradeCategory;
    let name = entry.sys_name.as_str();
    match entry.category {
        TradeCategory::Weapons => {
            tables
                .weapons
                .contains_key(name)
                .then(|| carried::Carried::Weapon {
                    weapon: name.to_owned(),
                    ammo: None,
                    rounds: None,
                })
        }
        TradeCategory::Ammunition => {
            tables
                .ammunition
                .get(name)
                .map(|info| carried::Carried::Ammo {
                    ammo: name.to_owned(),
                    count: Some(info.stack_cap()),
                })
        }
        TradeCategory::Grenades => tables
            .grenades
            .contains_key(name)
            .then(|| carried::Carried::Grenade(name.to_owned())),
        TradeCategory::Armour => tables
            .armors
            .contains_key(name)
            .then(|| carried::Carried::Armor(name.to_owned())),
        TradeCategory::Implant => tables
            .equipment
            .contains_key(name)
            .then(|| carried::Carried::Implant(name.to_owned())),
        TradeCategory::Medikit => {
            tables
                .equipment
                .contains_key(name)
                .then(|| carried::Carried::Medikit {
                    equipment: name.to_owned(),
                    charge: None,
                })
        }
        TradeCategory::Camera => tables
            .equipment
            .contains_key(name)
            .then(|| carried::Carried::Camera(name.to_owned())),
        TradeCategory::Shield => tables
            .equipment
            .contains_key(name)
            .then(|| carried::Carried::Shield(name.to_owned())),
        TradeCategory::Scanner => tables
            .equipment
            .contains_key(name)
            .then(|| carried::Carried::Scanner(name.to_owned())),
        // No table backs a key ([`carried::Carried::sys_name`]'s own doc) -- the name is
        // everything there is, so this never misses.
        TradeCategory::Keys => Some(carried::Carried::Key(name.to_owned())),
    }
}

/// M8/B3-3: an item's own `min_rank` — the gate half of
/// [`crate::logic::trade::rank_allows`]'s first argument (`ThingInfo+4`).
///
/// `ammunition.txt` has no such column at all (`ItemCommon`'s own module doc: "`weight` and
/// `min_rank` are NOT common"), so a round answers `0` — never a gate — and the two [`Carried`]
/// variants [`carried_for_stock`] never produces ([`carried::Carried::Money`]/
/// [`carried::Carried::Key`]) do the same, for the same reason: neither table carries the column
/// either.
#[must_use]
pub(in crate::level::scene) fn item_min_rank(item: &carried::Carried, tables: &ItemTables) -> i32 {
    match item {
        carried::Carried::Weapon { weapon, .. } => tables
            .weapons
            .get(weapon.as_str())
            .map_or(0, |info| info.min_rank),
        carried::Carried::Armor(name) => tables
            .armors
            .get(name.as_str())
            .map_or(0, |info| info.min_rank),
        carried::Carried::Grenade(name) => tables
            .grenades
            .get(name.as_str())
            .map_or(0, |info| info.min_rank),
        carried::Carried::Implant(name)
        | carried::Carried::Camera(name)
        | carried::Carried::Shield(name)
        | carried::Carried::Scanner(name) => tables
            .equipment
            .get(name.as_str())
            .map_or(0, |info| info.min_rank),
        carried::Carried::Medikit { equipment, .. } => tables
            .equipment
            .get(equipment.as_str())
            .map_or(0, |info| info.min_rank),
        carried::Carried::Ammo { .. }
        | carried::Carried::Key(_)
        | carried::Carried::Money(_)
        | carried::Carried::Info { .. } => 0,
    }
}

/// M8/B3-3: the `name`/`description` `TradeScreen`'s `commodity`/`description` widgets show for
/// one item — the SAME per-record dispatch [`crate::logic::slot_view::icon_path`] already uses
/// (a weapon's own record wins over the cartridge loaded into it, and so on down the chain), just
/// reading `common` off whichever record answers instead of `common.item_shader`.
#[must_use]
pub(in crate::level::scene) fn item_common<'a>(
    item: &carried::Carried,
    tables: &'a ItemTables,
) -> Option<&'a crate::logic::items::ItemCommon> {
    if let Some(weapon) = item.weapon(tables) {
        return Some(&weapon.common);
    }
    if let Some(ammo) = item.ammo(tables) {
        return Some(&ammo.common);
    }
    if let Some(armor) = item.armor(tables) {
        return Some(&armor.common);
    }
    if let Some(grenade) = item.grenade(tables) {
        return Some(&grenade.common);
    }
    if let Some(equipment) = item.equipment(tables) {
        return Some(&equipment.common);
    }
    None
}

/// Builds the two multi-line columns of the item card from label-value pairs.
///
/// Both strings are joined with `"\n"` in one pass so the line counts are structurally
/// identical — a caller that built them separately could silently desynchronise.
pub fn item_card_columns(pairs: &[(String, String)]) -> (String, String) {
    let mut left = String::new();
    let mut right = String::new();
    for (i, (label, value)) in pairs.iter().enumerate() {
        if i > 0 {
            left.push('\n');
            right.push('\n');
        }
        left.push_str(label);
        right.push_str(value);
    }
    (left, right)
}

/// Блок B ≙ `sub_47AB80`'s blit: положить картинку курсора последним квадом кадра.
///
/// Прямоугольник уже обрезан [`crate::level::cursor_draw::cursor_blit`] по правилу оригинала
/// (`min(screen - mouse, size)`), и он же подаётся как `clip` — [`crate::level::ui::UiBuilder::
/// picture`] кладёт картинку НАТУРАЛЬНЫМ размером, так что обрезка возможна только через `clip`.
///
/// **И четыре строки подсказки ПОВЕРХ картинки** — тот же `sub_47AB80`: сперва блит
/// (`0x47ADE4`), потом цикл по четырём текстовым виджетам (`0x47AE20`). Порядок его, не наш.
///
/// Каждая строка — своё место (`text_xy_i` текущей строки `Cursors.txt`) и свой цвет
/// (`0x47AD1F push [ecx+eax+0x18]` → слот 160 вместе с именем шрифта). Шрифт один на все четыре
/// и на все картинки: `MenuMgr+796`, колонка `font`.
/// Что в строках лежит сегодня — [`GameScene::cursor_hint_lines`].
///
/// ⚠️ Обрезающий прямоугольник у строк — весь кадр, а не прямоугольник картинки: подсказка
/// намеренно вылезает за 32×32 стрелки (у `CT_NORMAL` первая строка стоит на `0,-10`, то есть
/// ВЫШЕ курсора).
pub(in crate::level::scene) fn draw_cursor(
    builder: &mut crate::level::ui::UiBuilder<'_>,
    quad: Option<&(String, crate::level::ui::Rect)>,
    hints: &[(String, u32, i32, i32)],
    font: &str,
    clip: crate::level::ui::Rect,
) {
    if let Some((logical, rect)) = quad {
        builder.picture(logical, rect[0], rect[1], *rect);
    }
    for (text, colour, x, y) in hints {
        builder.line(
            font,
            text,
            *x,
            *y,
            crate::level::ui::text_color(*colour),
            clip,
        );
    }
}

/// Блок G ≙ `sub_4618F0` (`0x4618F0`): один виджет иконки — картинка, поверх неё номер.
///
/// [ДИЗ] `0x461A70–0x461B83`: у иконки ровно ДВА ребёнка. Картинка — рект `(0, 0, W, H)` с двумя
/// текстурами, индекс кадра равен `selected` (`sub_4BC060`); текст — шрифт `"oskar"`, высота 12,
/// цвет `0xFFFF00`, содержимое `sprintf("%d", n + 1)`. **Полосок здоровья, портрета и чего-либо
/// ещё нет** — больше ни один дочерний виджет не создаётся.
///
/// ⚠️ Hex-Rays напечатал у `SetRect` два аргумента вместо пяти; раскладка ниже считана по `push`,
/// а не по псевдокоду.
///
/// ⛔ Подсказка ([`crate::level::enemy_icons::Icon::tip`]) НЕ рисуется: слоя всплывающих подсказок
/// в порте нет вообще — `Hud::tip_at` существует и тоже никем не вызван. Пустая рамка была бы
/// шумом, а строка построена и покрыта тестом.
pub(in crate::level::scene) fn draw_icons(
    builder: &mut crate::level::ui::UiBuilder<'_>,
    frame: &crate::level::enemy_icons::IconFrame,
    clip: crate::level::ui::Rect,
) {
    use crate::level::enemy_icons as icons;
    let color = crate::level::ui::text_color(icons::NUMBER_COLOR);
    for icon in frame.all() {
        builder.picture(icon.picture, icon.x, icon.y, clip);
        let (text_x, text_y) = icons::number_origin(icon.x, icon.y);
        builder.line(
            icons::NUMBER_FACE,
            &icon.number.to_string(),
            text_x,
            text_y,
            color,
            clip,
        );
    }
}

/// M8/B3-1: `InventoryScreen`'s two layers over its own backdrop, drawn once every frame the
/// screen is up — the hovered group's `selected_image` (its OWN `si_x, si_y`, not the group's
/// rect: [`crate::logic::slots::SlotDef`] carries the two as separate columns because the
/// original's highlight picture is not the same size as the slot it decorates), then every
/// placed item's icon.
///
/// M8/B3-2: a THIRD layer, the item on the cursor — [`crate::logic::slot_drag::Held`], drawn
/// LAST so it sits above every group's own icons (the cursor is always the topmost thing the
/// original draws over an open inventory). Its box is [`crate::logic::slot_view::item_rect`]'s
/// own formula, just anchored at `cursor - held.grab` instead of a placed cell's corner — the
/// same reason [`Held::grab`] exists at all: the box follows the item's OWN top-left, not the
/// raw pointer.
///
/// Icons go through [`crate::level::ui::UiBuilder::picture_centered`], not
/// [`crate::level::ui::UiBuilder::picture`] — see that method's own doc for the one disassembled
/// data point ([`crate::level::hud`]'s `weapon_icon`, `sub_466B30`) this reconstruction rests on.
///
/// Блок F: `variants` — ответ `sub_486360` (`0x486360`) на каждый предмет, в нумерации
/// `[группа][предмет]`. Он выбирает ИНДЕКС растра, а не тонирование в кадре: у объекта вида
/// оригинала четыре готовые текстуры, и подсветка — это `[view+0x5C + 4*idx]`. Пустой срез = всё
/// на базовом растре, что и есть поведение до этого блока.
///
/// **L1:** `origin` — угол, в котором стоит сам экран
/// ([`crate::logic::screens::center_child_screen`]). Раскладка ячеек приходит из СВОЕЙ таблицы
/// (`InventorySlots.txt` / `TradeSlots.txt`) в авторских координатах листа, поэтому её приходится
/// сдвигать здесь; в оригинале за это отвечает матрица переноса родителя (слот 23, `sub_4BABC0`),
/// через которую рисуются все его дети. Курсор для попадания переводится в ту же авторскую
/// систему; перетаскиваемый предмет — нет, он висит НА КУРСОРЕ и живёт в координатах устройства.
pub(in crate::level::scene) fn draw_inventory_slots(
    builder: &mut crate::level::ui::UiBuilder<'_>,
    layout: &crate::logic::slot_view::SlotLayout,
    variants: &[Vec<crate::logic::slot_view::IconVariant>],
    held: Option<&crate::logic::slot_drag::Held>,
    cursor: Option<(i32, i32)>,
    origin: (i32, i32),
    clip: crate::level::ui::Rect,
) {
    use crate::logic::slot_view::SlotHit;
    let (origin_x, origin_y) = origin;
    let shifted = |rect: [i32; 4]| {
        [
            rect[0] + origin_x,
            rect[1] + origin_y,
            rect[2] + origin_x,
            rect[3] + origin_y,
        ]
    };
    if let Some((x, y)) = cursor {
        let hovered_group = match layout.hit(x - origin_x, y - origin_y) {
            Some(SlotHit::Item { group, .. } | SlotHit::Cell { group, .. }) => Some(group),
            None => None,
        };
        if let Some(group) = hovered_group.and_then(|index| layout.groups.get(index)) {
            if !group.def.selected_image.is_empty() {
                builder.picture(
                    &group.def.selected_image,
                    group.def.si_x + origin_x,
                    group.def.si_y + origin_y,
                    clip,
                );
            }
        }
    }
    for (group_index, group) in layout.groups.iter().enumerate() {
        for (item_index, item) in group.items.iter().enumerate() {
            let variant = variants
                .get(group_index)
                .and_then(|group_variants| group_variants.get(item_index))
                .copied()
                .unwrap_or_default();
            let icon = crate::logic::slot_view::variant_path(&item.icon, variant);
            builder.picture_centered(&icon, shifted(item.rect), clip);
            // Полоса подписи — низ ИКОНКИ (своего размера), а не ячейки: у оригинала
            // `text`-виджет ребёнок `SEItemView` с боксом `(0, H-20, W, H)` в координатах
            // самой картинки.
            let icon_rect = builder
                .centered_rect(&icon, shifted(item.rect))
                .unwrap_or_else(|| shifted(item.rect));
            draw_item_count(builder, &item.count, icon_rect, clip);
        }
    }
    if let (Some(held), Some((x, y))) = (held, cursor) {
        let left = x - held.grab.0;
        let top = y - held.grab.1;
        let rect = crate::logic::slot_view::item_rect(
            (left, top),
            crate::logic::slots::Placed { x: 0, y: 0 },
            held.footprint,
        );
        builder.picture_centered(&held.icon, rect, clip);
        // Цифра едет на курсоре вместе с иконкой — у оригинала это тот же объект вида
        // (`SEItemView` с его `text`-виджетом), что и у лежащего предмета.
        let icon_rect = builder
            .centered_rect(&held.icon, rect)
            .unwrap_or_else(|| rect);
        draw_item_count(
            builder,
            &crate::logic::slot_view::count_label(&held.item),
            icon_rect,
            clip,
        );
    }
}

/// цифра-подпись количества на иконке предмета ≙ дочерний `text`-виджет
/// `SEItemView::ctor sub_4834C0`: шрифт `"oskar"`, цвет `56576`, бокс — НИЖНИЕ 20 пикселей
/// иконки, `align = 3` = `BOTTOM|RIGHT`. Содержимое — [`crate::logic::slot_view::count_label`]
/// (≙ `sub_52C1F0`); пустая строка ничего не рисует, как пустой текст виджета у оригинала.
pub(in crate::level::scene) fn draw_item_count(
    builder: &mut crate::level::ui::UiBuilder<'_>,
    count: &str,
    rect: crate::level::ui::Rect,
    clip: crate::level::ui::Rect,
) {
    const COUNT_FACE: &str = "oskar";
    const COUNT_COLOR: u32 = 56_576;
    const COUNT_BAND: i32 = 20;
    if count.is_empty() {
        return;
    }
    let [left, _, right, bottom] = rect;
    builder.text_in_box(
        COUNT_FACE,
        count,
        [left, bottom - COUNT_BAND, right, bottom],
        crate::model::text::HAlign::Right,
        crate::model::text::VAlign::Bottom,
        crate::level::ui::text_color(COUNT_COLOR),
        clip,
    );
}
