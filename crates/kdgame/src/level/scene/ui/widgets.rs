//! Интерфейс: запись в виджеты, лист героя, карточки предметов, отрисовка слотов.

use crate::level::scene::*;
use crate::logic::placement::PopulationPlacement;

/// Пишет `value` в виджет `text` или `textbox` одинаково: это разные варианты `Body`, шипнутые экраны используют оба. Молча ничего не делает, если виджета нет или тело не текстовое.
pub fn set_widget_text(screen: &mut crate::logic::interface::Screen, widget: &str, value: String) {
    use crate::logic::interface::Body;
    let Some(w) = screen.widget_mut(widget) else {
        return;
    };
    match &mut w.body {
        Body::Text(style) => style.text = value,
        // Другой текст читают с начала: сдвиг прежнего не переносится ({ВЫВ}: `sub_45F500` перед `SetText` ставит `+220(2)` — «в начало»; прочие писатели текста у оригинала непрочитаны, берётся то же правило).
        Body::TextBox(tb) => {
            if tb.style.text != value {
                tb.scroll_offset = 0;
            }
            tb.style.text = value;
        }
        // Буфер ввода живёт в теле `edit`/`multiedit` (`sub_471210` читает его слотом 168 при принятии): сеттер обязан уметь и его.
        Body::Edit(edit) | Body::MultiEdit(edit) => edit.style.text = value,
        _ => {}
    }
}

/// ≙ блок виджета `move` в `sub_46D580` (`0x46D580`) — очки действия на ЭКРАНЕ ГЕРОЯ (`InventoryScreen.txt`, лист персонажа). Вне боя `---/NNN` (маскируются только ТЕКУЩИЕ), в бою `NNN/NNN`, оба числа `%0.3d`; формат и оговорка про расхождение с монитором бойца — [`crate::level::hud::hero_move_text`]. Отдельной функцией, а не строкой внутри `GameScene::sync_in_game_screens`, по той же причине, что [`set_widget_text`] и [`item_card_columns`]: путь, которым ходит игра, можно прогнать тестом по НАСТОЯЩЕМУ разобранному экрану.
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

/// Имя виджета большого портрета листа персонажа — `InventoryScreen.txt`, тип `widget`, регион `166,62,350,234` (прямо над кнопкой `dismiss`) {ДАН}.
pub(in crate::level::scene) const HERO_PORTRAIT_WIDGET: &str = "hero_portrait";

/// Восемь виджетов ЛЕВОЙ колонки листа персонажа в порядке индексов менеджера повышения. {ДИЗ} `sub_58AD60` (`0x58AD60`) читает у слота 3 менеджера восемь чисел в поля `a2[6]`..`a2[12]` и `a2[18]`, `sub_46D580` (`0x46D580`) раздаёт их виджетам по именам: индекс `0` → `strength`, …, `6` → `sight`, `7` → `health`.
/// Уточняет прежнюю разведку: она оставила индексы `2` и `7` как «реакция или зрение — не установлено», а `6` назвала здоровьем с пометкой {ВЫВ}. Порядок присваиваний в `sub_58AD60` снимает вопрос: `2` = реакция, `6` = зрение, `7` = здоровье. Косвенно: у индекса `6` единственный float-геттер (`sub_5164C0`), а дробная колонка в `people.txt` — `sight_radius`.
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

/// Виджеты НАЗВАНИЙ характеристик на листе персонажа (`InventoryScreen.txt`, тип `static`): подпись
/// нарисована в фоне, виджет несёт только область. Пара «виджет → `sys_name` строки
/// `traits_desc.txt`»: у `wisdom` строка называется `intelligence` (так её строит `sub_58AB80`:
/// индекс `4` → `"intelligence"`, и только по ней `sub_58A6B0` находит
/// `traits_desc.<имя>.desc` в `locale2.txt`).
pub(in crate::level::scene) const HERO_TRAIT_PLACES: [(&str, &str); 8] = [
    ("strength_place", "strength"),
    ("dexterity_place", "dexterity"),
    ("reaction_place", "reaction"),
    ("accuracy_place", "accuracy"),
    ("wisdom_place", "intelligence"),
    ("mechanics_place", "mechanics"),
    ("sight_place", "sight"),
    ("health_place", "health"),
];

/// Виджеты ПРАВОЙ колонки листа (`max` + имя левой) — блок B плюс временная прибавка (`sub_589BE0`); имена из шипнутого `InventoryScreen.txt` {ДАН}. Кнопки leveluper'а — `<имя левой колонки>_flash_plus`/`_flash_minus`, разбираются в `Self::handle_screen_widget` по [`HERO_TRAIT_WIDGETS`], чтобы порядок индексов жил в одном списке.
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

/// Значения под `HERO_TRAIT_WIDGETS` в том же порядке; `None` там, где у порта числа нет вовсе (машина, торговец, нерасшифрованный ряд): виджет остаётся с авторским плейсхолдером, а не получает выдуманный ноль. Правая колонка (`maxstrength`…`maxhealth`) — блок `B` данных персонажа (`sub_515D10`): `people.txt` колонок максимума не несёт, она восстанавливается как «база + применённая прокачка» в [`hero_max_trait_values`].
/// Каждый канал — действующий канал `A` оригинала, то есть БАЗА ПЛЮС БОНУС снаряжения (`sub_516C50` ≙ интеллект, `sub_516760` ≙ сила, реакция/точность той же формы; зрение — `A[14] + A.float[26]`). Функция публична ради parity-теста писателя имплантов (`sub_516F50`/`sub_516CD0`): лист обязан читать ТЕ ЖЕ каналы, что выстрел и взлом, сравнение идёт через настоящий читатель, не пересчётом в тесте.
#[must_use]
pub fn hero_trait_values(placement: &PopulationPlacement) -> [Option<i32>; 8] {
    [
        // Сила: канал `A[11] + A[21]` (`sub_516760`) — база плюс бонус имплантов.
        placement
            .strength
            .map(|value| value + placement.strength_bonus),
        // Ловкость: канал `A[13]` (`sub_581860`) БЕЗ пары-бонуса, поэтому применённая прокачка ([`PopulationPlacement::levelup`]) — единственная живая добавка.
        placement
            .dexterity
            .map(|value| value + placement.levelup[crate::logic::levelup::DEXTERITY]),
        // Реакция: канал `A[9] + A[22]` — та же пара база+бонус.
        placement
            .reaction
            .map(|value| value + placement.reaction_bonus),
        // Точность: канал `A[10] + A[20]`; колонка `people.txt` целая, снимок хранится как `f32` ради формулы точности ([`Self::effective_accuracy`]), на экран уходит целая часть, как печатает `itoa`. Минус долг за бег `H[68]`: лист читает ТЕМ ЖЕ каналом, что выстрел, — штраф виден в обоих.
        placement.accuracy.map(|value| {
            (value + placement.accuracy_bonus as f32
                - placement.run_accuracy_debt as f32
                - placement.stun.accuracy_loss as f32) as i32
        }),
        // Интеллект: `sub_516C50` = `A[8] + A[18]`, база ПЛЮС модификатор снаряжения — ровно та пара, что порт держит двумя полями.
        Some(placement.wisdom + placement.wisdom_bonus),
        // Механика: канал `A[14]` (`sub_5165A0`) без пары-бонуса, прокачка живёт в [`PopulationPlacement::levelup`].
        placement
            .mechanics
            .map(|value| value + placement.levelup[crate::logic::levelup::MECHANICS]),
        // Зрение: `A[14] + A.float[26]` — единственный float-канал писателя; на экран уходит целая часть радиуса.
        placement
            .sight
            .map(|(radius, _angle)| (radius + placement.sight_bonus) as i32),
        placement.health.map(|health| health.current),
    ]
}

/// Значения ПРАВОЙ колонки листа персонажа (`maxstrength..maxhealth`) в порядке `HERO_TRAIT_WIDGETS` — блок B оригинала плюс временная прибавка менеджера повышения (`sub_589BE0`), которую при показе добавляет кадровый синк (`Self::sync_in_game_screens`), как у левой колонки. Блок B — «максимум»: база `people.txt` плюс применённая прокачка ([`PopulationPlacement::levelup`]), БЕЗ бонусов снаряжения (пары `X[n]+X[n+10]` есть только у блока A) и БЕЗ долга бега. HP — исключение: применение растит `health.max` напрямую (`sub_589840` → B-сеттер `sub_51FC30`), поэтому B(HP) = `health.max`, а не база + [`PopulationPlacement::levelup`].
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

/// `"%0.2d"` — два знакоместа с ведущим нулём, как печатает `sub_46C4E0` в `sub_46D580`. Родственник `%0.3d` [`crate::level::hud::hero_move_text`]; повторяется именно printf, а не `{:02}`, чтобы правка формата не поехала молча.
#[must_use]
pub(in crate::level::scene) fn printf_0_2d(value: i32) -> String {
    let sign = if value < 0 { "-" } else { "" };
    format!("{sign}{:02}", value.unsigned_abs())
}

/// Превращает одну [`crate::logic::trade::StockEntry`] в [`carried::Carried`], который экран торговли оценивает и для которого показывает иконку — «отдельный шаг», оставленный в доке `crate::logic::trade::assortment` вызывающему, у которого ЕСТЬ [`ItemTables`] (путь спавна, роллящий запись, их не имеет). Повторяет приватный `build_direct` из [`loadout`], не переиспользует: тот ключится по [`crate::logic::items::ItemKind`] (пять случаев), этот по [`crate::logic::trade::TradeCategory`] (десять: секции `traders.txt` делят `equipment.txt` на пять, колонке спавна это не нужно).
/// Каждый предмет строится ПУСТЫМ ([`crate::logic::trade::assortment`]): запись боеприпасов — ПОЛНАЯ пачка (`count = Some(basic_quality)`, а не `entry.count` — число ОТДЕЛЬНЫХ пачек на продажу), оружие без магазина (`ammo: None`). `None`, только когда `sys_name` записи не называет строку таблицы своей категории — на шипнутом корпусе не встречалось, но промах поиска не превращается в выдуманный предмет.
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
        // Ключ не опирается на таблицу ([`carried::Carried::sys_name`]): имя — это всё, что есть, поэтому промаха нет.
        TradeCategory::Keys => Some(carried::Carried::Key(name.to_owned())),
    }
}

/// Собственный `min_rank` предмета — вратная половина первого аргумента [`crate::logic::trade::rank_allows`] (`ThingInfo+4`). У `ammunition.txt` такой колонки нет вовсе (`ItemCommon`: «`weight` и `min_rank` НЕ общие»), патрон отвечает `0` — гейта нет; два варианта [`Carried`](crate::logic::carried::Carried), которых [`carried_for_stock`] не производит ([`carried::Carried::Money`]/[`carried::Carried::Key`]), — тоже, по той же причине.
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

/// `name`/`description`, которые показывают виджеты `commodity`/`description` `TradeScreen` для одного предмета: ТОТ ЖЕ пер-записный диспетч, что у [`crate::logic::slot_view::icon_path`] (собственная запись оружия побеждает загруженный в него патрон и так далее), но читается `common` из ответившей записи, а не `common.item_shader`.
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

/// Две многострочные колонки карточки предмета из пар «метка — значение». Обе строки склеиваются `"\n"` за один проход, чтобы число строк было структурно одинаково: раздельная сборка могла бы тихо рассинхронизироваться.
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

/// Блит `sub_47AB80`: картинка курсора последним квадом кадра. Прямоугольник уже обрезан [`crate::level::cursor_draw::cursor_blit`] по правилу оригинала (`min(screen - mouse, size)`) и подаётся как `clip`: [`crate::level::ui::UiBuilder::picture`] кладёт картинку НАТУРАЛЬНЫМ размером, обрезка возможна только через `clip`.
/// И четыре строки подсказки ПОВЕРХ картинки — тот же `sub_47AB80`: сперва блит (`0x47ADE4`), потом цикл по четырём текстовым виджетам (`0x47AE20`); порядок его. Каждая строка — своё место (`text_xy_i` текущей строки `Cursors.txt`) и свой цвет (`0x47AD1F push [ecx+eax+0x18]` → слот 160 вместе с именем шрифта); шрифт один на все четыре и на все картинки — `MenuMgr+796`, колонка `font`. Что в строках — [`GameScene::cursor_hint_lines`].
/// ⚠️ Обрезающий прямоугольник строк — весь кадр, а не прямоугольник картинки: подсказка намеренно вылезает за 32×32 стрелки (у `CT_NORMAL` первая строка на `0,-10`, ВЫШЕ курсора).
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

/// ≙ `sub_4618F0` (`0x4618F0`): один виджет иконки — картинка, поверх неё номер. {ДИЗ} `0x461A70–0x461B83`: у иконки ровно ДВА ребёнка: картинка — рект `(0, 0, W, H)` с двумя текстурами, индекс кадра равен `selected` (`sub_4BC060`); текст — шрифт `"oskar"`, высота 12, цвет `0xFFFF00`, `sprintf("%d", n + 1)`. Полосок здоровья, портрета и прочего нет.
/// ⚠️ Hex-Rays напечатал у `SetRect` два аргумента вместо пяти; раскладка считана по `push`, а не по псевдокоду. Подсказка ([`crate::level::enemy_icons::Icon::tip`]) НЕ рисуется: слоя всплывающих подсказок у порта нет (`Hud::tip_at` существует и тоже никем не вызван); пустая рамка была бы шумом, а строка построена и покрыта тестом.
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

/// Два слоя `InventoryScreen` поверх собственной подложки, каждый кадр, пока экран поднят: `selected_image` наведённой группы (со СВОИМИ `si_x, si_y`, не прямоугольник группы: [`crate::logic::slots::SlotDef`] несёт их отдельными колонками, потому что картинка подсветки оригинала не того же размера, что слот), затем иконка каждого размещённого предмета. Третий слой — предмет на курсоре ([`crate::logic::slot_drag::Held`]), рисуется ПОСЛЕДНИМ, выше иконок всех групп (курсор у оригинала всегда самое верхнее над открытым инвентарём); его бокс — формула [`crate::logic::slot_view::item_rect`], но от `cursor - held.grab`, а не от угла ячейки (поэтому [`Held::grab`](crate::logic::slot_drag::Held::grab) и существует: бокс следует за СОБСТВЕННЫМ левым верхним углом предмета, а не за сырым указателем).
/// Иконки идут через [`crate::level::ui::UiBuilder::picture_centered`], а не [`crate::level::ui::UiBuilder::picture`]: единственная дизассемблированная точка данных — `weapon_icon` [`crate::level::hud`], `sub_466B30` (см. док метода).
/// `variants` — ответ `sub_486360` (`0x486360`) на каждый предмет, нумерация `[группа][предмет]`: выбирает ИНДЕКС растра, а не тонирование в кадре — у объекта вида оригинала четыре готовые текстуры, подсветка — `[view+0x5C + 4*idx]`. Пустой срез — всё на базовом растре.
/// `origin` — угол, в котором стоит сам экран ([`crate::logic::screens::center_child_screen`]). Раскладка ячеек приходит из СВОЕЙ таблицы (`InventorySlots.txt` / `TradeSlots.txt`) в авторских координатах листа, её сдвигают здесь; у оригинала за это отвечает матрица переноса родителя (слот 23, `sub_4BABC0`), через которую рисуются все его дети. Курсор для попадания переводится в ту же авторскую систему; перетаскиваемый предмет — нет: он висит НА КУРСОРЕ в координатах устройства.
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
        // Полка земли обрезает предметы своей рамкой: `sub_485260` включает Clipper виджету
        // предмета у неограниченной сетки ({ДИЗ 0x485341}), иначе выросшая вправо полка
        // рисовалась поверх HUD.
        let clip = if group.strategy.kind == crate::logic::slots::StrategyKind::Ground {
            crate::level::ui::intersect(clip, shifted(group.def.region()))
        } else {
            clip
        };
        for (item_index, item) in group.items.iter().enumerate() {
            let variant = variants
                .get(group_index)
                .and_then(|group_variants| group_variants.get(item_index))
                .copied()
                .unwrap_or_default();
            let icon = crate::logic::slot_view::variant_path(&item.icon, variant);
            builder.picture_centered(&icon, shifted(item.rect), clip);
            // Полоса подписи — низ ИКОНКИ (своего размера), а не ячейки: у оригинала `text`-виджет — ребёнок `SEItemView` с боксом `(0, H-20, W, H)` в координатах самой картинки.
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
        // Цифра едет на курсоре вместе с иконкой: у оригинала это тот же объект вида (`SEItemView` с `text`-виджетом), что у лежащего предмета.
        let icon_rect = builder.centered_rect(&held.icon, rect).unwrap_or(rect);
        draw_item_count(
            builder,
            &crate::logic::slot_view::count_label(&held.item),
            icon_rect,
            clip,
        );
    }
}

/// Цифра-подпись количества на иконке предмета ≙ дочерний `text`-виджет `SEItemView::ctor sub_4834C0`: шрифт `"oskar"`, цвет `56576`, бокс — НИЖНИЕ 20 пикселей иконки, `align = 3` = `BOTTOM|RIGHT`. Содержимое — [`crate::logic::slot_view::count_label`] (≙ `sub_52C1F0`); пустая строка ничего не рисует, как пустой текст виджета.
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
