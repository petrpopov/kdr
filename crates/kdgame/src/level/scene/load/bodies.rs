//! Загрузка уровня: посадка тел, выбор клипов и пулов анимаций для людей и техники.

use crate::data::normalize_logical;
use crate::level::assets::{decode_textures_quiet, LevelAssets};
use crate::level::scene::*;
use crate::logic::placement::PopulationPlacement;

/// Сносы ЗАХОДА НА КАРТУ — событие 1 спавна, `UsualLevelEnter` `sub_5107C0` (vtable-слот 1;
/// payload: `+0` смена эпизода, `+4/+8` точки входа). Зовётся конструктором ПЕРЕД расстановкой:
/// рассылка `{ДИЗ 0x54E267}`, расстановка `{ДИЗ 0x54E294}` после; порядок несущий. Проходы
/// оригинала:
/// 1. Список точек входа пуст → новая игра: `sub_50E530(0)` — сброс кампании и снос ВСЕХ `(0x700,
///    0xFF, 0x3B0000)`; «пуст» = `arrive == false`, сброс кампании порт делает путём новой игры.
///    ОТСТУПЛЕНИЕ: «карта без сетки» тоже получает полную стёрку (у оригинала слот 8 при
///    ненайденной клетке бросает исключение, `{ДИЗ 0x510AE0 int3}`; порт такую карту терпит и тел
///    не сажает). 2. Смена эпизода → снос №1 `(0x700, 0xFFFFFFFB, 0x3B0000)` — у порта не
///    повторяется: шаг 5 зовёт ту же тройку БЕЗУСЛОВНО. 3. Выгрузка визуальных представителей
///    старой карты (канал 128) — у порта умирает со сценой; записи реестра не трогаются. 4. Высадка
///    отряда из техники — итератор `(0x100, 4, 0x3B0000)`, слот 5 стратегии экипажа + оповещение
///    `7` ([`alight_the_squad_from_carriers`]). 5. Снос роботов — `sub_50BA00`: предикат
///    `tech.txt::type == "robot"` ([`erase_robots`], [`PopulationPlacement::is_robot`], `[ПСК
///    0x517300: cmp dword [ecx+0x34], 1]`); взломанный робот на новую карту не едет (у ОРИГИНАЛА).
/// 6. Снос №2 `(0x700, 0xFFFFFFFB, 0x3B0000)` — все чужие: выживают записи с битом `0x04` в младшем
///    байте ([`crate::logic::registry::selects`] режет маску БАЙТОМ); трупов в реестре нет —
///    снимает стратегия гибели. 7. Снос №3 `(0xFFFFFEFF, 0xFF, 0x3B0000)` — вся техника и торговцы
///    ЛЮБЫХ сторон (пассажиры высажены шагом 4). 8. Пересадка оставшихся (люди стороны `4`): клетка
///    из точек входа + случайный угол тем же жребием ([`crate::logic::squad::land`], слоты 8 и 11,
///    `{ДИЗ 0x51096F…0x5109F6}`), посадка — [`seat_bodies`]. У оригинала шаг 1 идёт ПЕРЕД шагами
///    4–7 (на пустом реестре они вхолостую); порт — полная стёрка вместо всех, результат тот же.
pub(in crate::level::scene) fn level_enter_sweep(
    entities: &mut registry::Registry<Body>,
    arrive: bool,
    kills: &mut crate::logic::kills::Kills,
    carried: &[usize],
) {
    if !arrive {
        let erased =
            entities.erase_matching(registry::ANY_KIND, registry::ANY_TEAM, registry::ANY_PLACE);
        // Новая игра опустошает и список убитых ЦЕЛИКОМ: счётчики (`sub_579DA0`), поимённые торговцы и герои (`sub_579D50`: чистка при пустом списке аргумента). Дверь здесь, в ветке стёрки, той же, что стирает реестр.
        kills.reset_for_new_game();
        // И память дверей: `levels.dat` пересоздаётся пустым на новой игре (`sub_5106E0`, событие 1), ни одна «открытая» дверь новой игры не переживает.
        crate::logic::door_memory::reset_for_new_game();
        crate::logic::container_shelves::reset_for_new_game();
        // И память разрушений — той же стёркой: новая игра строит карты целиком.
        crate::logic::destroyed_memory::reset_for_new_game();
        // И записи героев: разбор игры `sub_510110` чистит их (`sub_57C460`) после сноса всех тел.
        crate::logic::hero_records::reset();
        // YOLO «статистика игры»: счёт партии с нуля (порт; живёт рядом с прочей памятью партии).
        crate::logic::game_stats::reset_for_new_game();
        // {РЕШ YOLO} И память машин отряда: новая партия начинает без уехавших и брошенных.
        crate::logic::vehicle_memory::reset_for_new_game();
        // «Помощник» доремастера: `game.helper = 1` и пересборка подсказок (`sub_4D4000`).
        crate::logic::helper::new_game();
        eprintln!("kdrport level enter: new game sweep -- {erased} body(ies) wiped");
        return;
    }
    // {РЕШ YOLO «Транспорт едет с отрядом»} Кто поедет, решила уходящая карта ([`GameScene::transport_to_carry`]): там видны участок ухода и след машины. Здесь — только живые из списка.
    let kept: Vec<usize> = carried
        .iter()
        .copied()
        .filter(|&slot| {
            entities
                .payload(slot)
                .is_some_and(|body| !body.placement.is_gone())
        })
        .collect();
    // Чужие пассажиры увозимой машины (не отряд) сносятся ниже вместе со всеми чужими; сначала их отцепить, иначе экипаж машины считал бы мёртвые номера.
    let strangers_aboard: Vec<(usize, usize)> = entities
        .walk(
            registry::KIND_PEOPLE,
            0xFFFF_FFFB,
            registry::PLACE_IN_CARRIER,
        )
        .filter_map(|(number, entry)| {
            entry
                .payload()
                .carrier()
                .filter(|carrier| kept.contains(carrier))
                .map(|carrier| (number, carrier))
        })
        .collect();
    for (passenger, carrier) in strangers_aboard {
        unboard_state(entities, carrier, passenger);
    }
    // Экипаж увозимой машины остаётся внутри (у доремастера `sub_55A360` высадки нет вовсе), остальные слезают, как у оригинала.
    let dismounted = alight_the_squad_from_carriers(entities, &kept);
    let robots = erase_robots(entities, &kept);
    // Снос №2: «у кого в младшем байте есть любой бит, кроме 0x04» — переживает ровно отряд.
    // Деструктор каждого снесённого героя (`sub_512CB0`) пишет его запись ([`crate::logic::hero_records`]): герой, оставшийся на прежней карте, вернётся со своим снаряжением, где бы его ни поставили снова.
    for (_, entry) in entities.walk(registry::ANY_KIND, 0xFFFF_FFFB, registry::ANY_PLACE) {
        crate::logic::hero_records::remember(entry.payload().placement());
    }
    let strangers = entities.erase_matching(registry::ANY_KIND, 0xFFFF_FFFB, registry::ANY_PLACE);
    // Снос №3: всё, что не человек (`0x100`), любой стороны — техника и торговцы, своя в том числе.
    let non_people = if kept.is_empty() {
        entities.erase_matching(0xFFFF_FEFF, registry::ANY_TEAM, registry::ANY_PLACE)
    } else {
        erase_non_people_except(entities, &kept)
    };
    eprintln!(
        "kdrport level enter: arrival sweep -- dismounted {dismounted}, robots {robots}, \
         strangers {strangers}, non-people {non_people}"
    );
    // Выход из боя на заходе здесь НЕ пересчитывается. По коду оригинала деструктор каждой снесённой сущности шлёт событие 8 → сигнал 14 → `sub_5C3A80` (`{ДИЗ 0x512CB0}`, `{ДИЗ 0x5562DD}`, `{ДИЗ 0x5C2134}`), и на последнем снесённом враге флаг упал бы `1 → 0` с лечением `sub_5C3AE0` ДО расстановки новой карты, то есть лечение на любом уходе с боевой карты. `{ВЫВ}` факт владельца (`bugs-handwritten.md` п. 73 и живая проверка 2026-10-09: уход china_town → h_house в бою не лечит): отряд лечится, только если МИРНОЙ оказалась новая карта. Где у оригинала рвётся эта цепочка, не найдено; решение о выходе из боя принимает пересчёт после расстановки ([`GameScene::settle_combat_flag_on_arrival`]).
}

/// Общая машина «след размещения» — клетки сетки, которые накрывает габарит записи `.mllev`: AABB из `box_size` (или центр + кольцо, когда `box_size` нет), с допуском полшага по горизонтали.
/// Ведут двое: script-destruct (снятие запечатки, когда реестр по имени молчит) и проход алиасинга имён ([`alias_placement_names`]); одна копия, чтобы следы не разъехались.
/// Без `box_size` — центр плюс кольцо: решётка/калитка тонкие, след не шире клетки, а центр может попасть в СОСЕДНЮЮ (между центром `depot01a` (3.66, 22.23) и клеткой решётки (4,26) почти целый гекс).
/// Тонкий след (решётка depot01a: полутолщина по y = 0.031) не накрывает ни одного центра гекса — отсюда допуск `TRACE_SLACK`.
pub(in crate::level::scene) fn placement_trace_cells(
    grid: &SealedGrid,
    object: &objects::LevelObject,
) -> Vec<(usize, usize)> {
    /// Допуск трассировки по горизонтали: полшага сетки в каждую сторону.
    const TRACE_SLACK: f32 = 0.5;
    let low_high = object.box_aabb().or_else(|| {
        let centre = [object.world.0[12], object.world.0[13]];
        let (cx, cy) = crate::logic::hex::world_to_hex_coords(centre[0], centre[1]);
        let (Ok(cx), Ok(cy)) = (usize::try_from(cx), usize::try_from(cy)) else {
            return None;
        };
        grid.hex(cx, cy)?;
        // Фиктивный AABB «центр ± 1.5» покрывает центр и его кольцо целиком (гекс дистанции 1 отстоит центром не дальше ~1.5).
        Some((
            [centre[0] - 1.5, centre[1] - 1.5, f32::MIN],
            [centre[0] + 1.5, centre[1] + 1.5, f32::MAX],
        ))
    });
    let Some((low, high)) = low_high else {
        return Vec::new();
    };
    let mut traced = Vec::new();
    for x in 0..grid.width {
        for y in 0..grid.height {
            let Some([cx, cy, _]) = grid.hex(x, y).map(|hex| hex.center) else {
                continue;
            };
            if cx >= low[0] - TRACE_SLACK
                && cx <= high[0] + TRACE_SLACK
                && cy >= low[1] - TRACE_SLACK
                && cy <= high[1] + TRACE_SLACK
            {
                traced.push((x, y));
            }
        }
    }
    traced
}

/// Проход алиасинга имён размещения по реестру дверей. Реестр проходимости оригинала ключуется
/// ИМЕНЕМ РАЗМЕЩЕНИЯ (`sub_532750` сортирует блок по `ManObjName`, употребление ищет сущность по
/// имени размещения — `sub_42D340`), поэтому `depot01a` (`use=uo_backdoor, usekey=picklock`, клетки
/// несут `ManObjName:griddoor`) вскрывается отмычкой ВСЕГДА; реестр порта собран из grid-имён, клик
/// по имени размещения клеток не находил. Для каждого размещения с `use` трассируется след
/// ([`placement_trace_cells`]), множество, ПЕРЕСЕЧЁННОЕ с клетками реестра, регистрируется
/// ДОПОЛНИТЕЛЬНО под именем размещения ([`doors::Doors::alias_cells`]) — только СУЩЕСТВУЮЩИЕ
/// клетки, новых допусков нет (юбки двойных имён, напр. (3,26), остаются проходимыми). Совпадение
/// mllev- и grid-имён (`door_02`/`door_08`, ящики) и размещение без следа (банкомат `BMachine`) —
/// no-op.
pub(in crate::level::scene) fn alias_placement_names(
    level_doors: &mut doors::Doors,
    grid: &SealedGrid,
    placements: &[crate::data::level::document::ObjectPlacement],
) {
    let registered: std::collections::BTreeSet<(usize, usize)> = level_doors
        .cells()
        .names()
        .flat_map(|name| level_doors.cells().cells(name).to_vec())
        .collect();
    // Все `use`-размещения уровня по имени (детали одного имени делят габарит — union следов).
    let mut uses: std::collections::BTreeMap<String, Vec<objects::LevelObject>> =
        std::collections::BTreeMap::new();
    for placement in placements {
        let object = objects::LevelObject::from_placement(placement);
        if object.use_label.is_some() && !object.name.is_empty() {
            uses.entry(object.name.clone()).or_default().push(object);
        }
    }
    let mut aliased = 0usize;
    for (name, objects) in &uses {
        let mut traced: Vec<(usize, usize)> = objects
            .iter()
            .flat_map(|object| placement_trace_cells(grid, object))
            .collect();
        traced.retain(|cell| registered.contains(cell));
        traced.sort_unstable();
        traced.dedup();
        if level_doors.alias_cells(name, &traced) {
            aliased += 1;
        }
    }
    if aliased > 0 {
        eprintln!(
            "kdrport: {aliased} placement name(s) aliased onto registry cells \
             (sub_532750/42D340, баг 6b)"
        );
    }
}

/// Шаг 4 захода: высадить отряд из техники — обход `(0x100, 4, 0x3B0000)`, каждой записи с носителем: слот 5 стратегии экипажа (`sub_5814D0`) и оповещение `7` по шине носителя.
/// Состояние отцепления — [`unboard_state`], одна функция с живой высадкой ([`GameScene::unboard_slot5`]). Рассылка оповещения `7` ЗДЕСЬ НЕ ПОВТОРЯЕТСЯ: подписчики шины сущности у порта — только озвучка ([`observers::ObserverId::HUMAN_SOUND_STRATEGY`]),
/// она отвечает на четыре своих кода и код `7` молча пропускает (`GameScene::human_sound_strategy`, `_ => return`); подписка каждого на коды 27/31 наблюдателя-валидатора — долг `N1f`. Журнал рассылок ([`BusDispatch`]) — поле СЦЕНЫ, а её на заходе ещё нет.
/// {РЕШ YOLO} Пассажиры носителей из `riding_on` (машины, которые едут с отрядом) остаются внутри. Возвращает, сколько бойцов слезло.
pub(in crate::level::scene) fn alight_the_squad_from_carriers(
    entities: &mut registry::Registry<Body>,
    riding_on: &[usize],
) -> usize {
    // Список собирается ДО правок: обход с правкой чужих полей реестра законен (слоты не сдвигаются), но пары «пассажир → носитель» надёжнее зафиксировать.
    let passengers: Vec<(usize, usize)> = entities
        .walk(
            registry::KIND_PEOPLE,
            u32::from(registry::TEAM_PLAYER_SQUAD),
            registry::ANY_PLACE,
        )
        .filter_map(|(number, entry)| entry.payload().carrier().map(|carrier| (number, carrier)))
        .filter(|(_, carrier)| !riding_on.contains(carrier))
        .collect();
    for (passenger, carrier) in &passengers {
        unboard_state(entities, *carrier, *passenger);
    }
    passengers.len()
}

/// Шаг 5 захода: снос роботов ≙ `sub_50BA00` — обход ШИРОКИМИ масками `(0x700, 0xFF, 0x3B0000)`, у каждой записи предикат «тех-прототип — робот» (`[ПСК 0x517300: cmp dword ptr [ecx + 0x34], 1]` — колонка `type` строки `tech.txt`), снесённым — шаг итератора.
/// У порта предикат уже снят в строку таблицы при посадке ([`PopulationPlacement::is_robot`]). Удаление ВО ВРЕМЯ обхода, механизмом [`Registry::erase_matching`](crate::logic::registry::Registry::erase_matching): слот обнуляется, соседние не сдвигаются, шаг после. Возвращает, сколько снесено.
pub(in crate::level::scene) fn erase_robots(
    entities: &mut registry::Registry<Body>,
    kept: &[usize],
) -> usize {
    let mut cursor = entities.begin(registry::ANY_KIND, registry::ANY_TEAM, registry::ANY_PLACE);
    let mut erased = 0;
    while let Some(slot) = cursor.slot() {
        let is_robot = entities
            .payload(slot)
            .is_some_and(|body| body.placement.is_robot);
        if is_robot && !kept.contains(&slot) {
            entities.erase(slot);
            erased += 1;
        }
        cursor.step(entities);
    }
    erased
}

/// Снос №3 захода (всё, что не человек, любой стороны) без слотов `kept` — для YOLO «Транспорт едет с отрядом». Механика сноса та же, что [`erase_robots`]: курсор, слот обнуляется, соседние не сдвигаются.
fn erase_non_people_except(entities: &mut registry::Registry<Body>, kept: &[usize]) -> usize {
    let mut cursor = entities.begin(0xFFFF_FEFF, registry::ANY_TEAM, registry::ANY_PLACE);
    let mut erased = 0;
    while let Some(slot) = cursor.slot() {
        if !kept.contains(&slot) {
            entities.erase(slot);
            erased += 1;
        }
        cursor.step(entities);
    }
    erased
}

/// Состояние отцепления пассажира от носителя — общая половина живой высадки ([`GameScene::unboard_slot5`]) и высадки захода ([`alight_the_squad_from_carriers`]). `{ДИЗ 0x5814D0..0x58160D}` слот 5 целиком.
/// Шаги: вычесть из экипажа; вернуть опустевшему носителю «ничьё» парой снятия/установки битов (`{ДИЗ 0x5814E6..0x5814FA}`); погасить пассажиру поле «носитель» и вернуть бит «сама на карте» (`{ДИЗ 0x581520..0x58152C}` ≙ [`Registry::set_place_in_carrier`](crate::logic::registry::Registry::set_place_in_carrier));
/// найти нового водителя обходом, если руль опустел (`{ДИЗ 0x581531..0x58153F}`); снять счётчик бойцов игрока с узла носителя (`{ДИЗ 0x5815DC..0x58160D}`). Оповещение `7` — у живого пути ([`alight_the_squad_from_carriers`]).
pub(in crate::level::scene) fn unboard_state(
    entities: &mut registry::Registry<Body>,
    carrier: usize,
    passenger: usize,
) -> bool {
    let Some(done) = entities
        .payload_mut(carrier)
        .and_then(|body| body.crew.as_mut())
        .map(|crew| crew.unboard(passenger))
    else {
        // ⛔ Стратегии экипажа нет — слот 5 ПРОПУСКАЕТСЯ ЦЕЛИКОМ: `[ДИЗ 0x515926: mov ecx, [esi + 0x48]; 0x51592b: je 0x515938]`, за меткой только оповещение `7`. Пассажир «слезает» только рукой слота 5; отцепление БЕЗ экипажа (носитель уже снесён) у оригинала не происходит —
        // этим держится и порядок захода: высадка ДО сносов, пока экипаж жив.
        return false;
    };
    let passenger_team = entities
        .entry(passenger)
        .map_or(0, |entry| entry.word().team());
    // `{ДИЗ 0x5814E6..0x5814FA}` — наследование стороны снимается под условием «экипаж опустел».
    if done.carrier_loses_side {
        entities.clear_word_bits(carrier, u32::from(passenger_team));
        entities.set_word_bits(carrier, u32::from(registry::TEAM_CREATED));
    }
    // `{ДИЗ 0x581520..0x58152C}` — пассажир возвращается на карту, поле «носитель» гаснет.
    let Some(body) = entities.payload_mut(passenger) else {
        return false;
    };
    body.carrier = None;
    let word_changed = entities.set_place_in_carrier(passenger, false);
    // `{ДИЗ 0x581531..0x58153F}` — оба условия, и только потом обход за новым водителем.
    let needs_driver = entities
        .payload(carrier)
        .and_then(|body| body.crew.as_ref())
        .is_some_and(crate::logic::carrier::CrewStrategy::needs_a_new_driver);
    if needs_driver {
        seat_a_new_driver(entities, carrier);
    }
    // `{ДИЗ 0x5815DC..0x58160D}` — счётчик бойцов игрока на узле носителя, зеркально посадке.
    if passenger_team == registry::TEAM_PLAYER_SQUAD {
        if let Some(body) = entities.payload_mut(carrier) {
            body.player_aboard = body.player_aboard.saturating_sub(1);
        }
    }
    word_changed
}

/// Хвост слота 5 `sub_5814D0`: обход `{ДИЗ 0x581545}` `(0x100, 0xFF, 0x3B0000)` ищет среди сидящих в `carrier` первого, чей навык проходит порог
/// машины (`прототип+0x60`), и сажает его за руль (`[ДИЗ 0x5815D9: mov dword ptr [eax + 4], edi]`). `false` — подходящего нет, место осталось пустым.
pub(in crate::level::scene) fn seat_a_new_driver(
    entities: &mut registry::Registry<Body>,
    carrier: usize,
) -> bool {
    let threshold = entities
        .payload(carrier)
        .map_or(0, |body| body.placement.driver_skill_required);
    let replacement = entities
        .walk(
            registry::KIND_PEOPLE,
            registry::ANY_TEAM,
            registry::ANY_PLACE,
        )
        .find(|(_, entry)| {
            entry.payload().carrier() == Some(carrier)
                && crate::logic::carrier::takes_the_wheel(
                    threshold,
                    GameScene::driver_skill_of(Some(entry.payload().placement())),
                )
        })
        .map(|(number, _)| number);
    let Some(number) = replacement else {
        return false;
    };
    let Some(crew) = entities
        .payload_mut(carrier)
        .and_then(|body| body.crew.as_mut())
    else {
        return false;
    };
    crew.seat_driver(number);
    true
}

/// Посадить продукт ОДНОГО прохода расстановки, выдав каждому телу номер сущности. `[ДИЗ
/// 0x516E90..0x516F38]` номер выдаёт реестр — первый свободный слот от единицы, освободившийся
/// выдаётся заново: на чистой карте подряд с единицы, скриптовая расстановка занимает номера,
/// освобождённые `disappear`. Проход обходится РЕЕСТРОМ: обе расстановки (`sub_549BC0`,
/// `sub_54B490`) кончаются фабрикой `EntityBuilder` с регистрацией. Приехавший отряд НЕ получает
/// новых номеров: [`PopulationAssembly::preassigned`] называет слоты, которые его тела уже носят;
/// посадка ОБНОВЛЯЕТ запись в своём слоте — перепекается принадлежащее этой карте:
/// [`Body::placement`], рендер-кэш ([`Body::drawn`], [`Body::stance_pools`], [`Body::playing`];
/// оригинал при пересадке трогает только место). `carrier`/`crew`/[`Body::player_aboard`] не
/// обновляются: высадка идёт ДО сносов ([`level_enter_sweep`], шаг 4). Возвращает «индекс прохода →
/// номер слота» для `PopulationAssembly::squad_member_bodies`.
/// ⛔ Рассинхрон индексов прохода — ОТКАЗ, не тихая потеря: четыре входа нумерованы ОДНИМ индексом,
/// а сверял один (размещение через `expect`, остальные за границей тихо давали `None`) — тело
/// садилось бы невидимым и без наборов поз (класс «фигурка стоит, а логика идёт»). Граница
/// проверяется у всех четырёх; `None` ВНУТРИ списка законен (нет фигуры — торговец, несобравшийся
/// скин; наборов поз — не человек; товара — не торговец).
/// # Паника
/// Индекс прохода за границей любого из четырёх списков либо размещение уже забрали.
pub(in crate::level::scene) fn seat_bodies(
    entities: &mut registry::Registry<Body>,
    pass: &registry::Registry<usize>,
    mut placements: Vec<Option<PopulationPlacement>>,
    mut stance_pools: Vec<Option<BodyPools>>,
    drawn: &[Option<usize>],
    trader_stock: &mut BTreeMap<usize, Vec<carried::Carried>>,
    preassigned: &BTreeMap<usize, usize>,
) -> BTreeMap<usize, usize> {
    // ⛔ Пустой реестр СЦЕНЫ к моменту посадки — ЧИСТЫЙ ЗАПУСК или новая игра: `add` отдаёт `1, 2, 3, …`, проход сложил свой реестр тем же `add` из пустого, слоты те же. Совпадение держит весь блок регистрации номеров.
    // На карте с приехавшим отрядом реестр НЕ пуст (отряд в своих слотах), население занимает первые свободные дырки, как у оригинала; скриптовая расстановка на живой карте — тот же случай.
    let onto_empty_scene = entities.occupied() == 0;
    // Окончательные номера: и пересаженным в свой слот, и newly добавленным.
    let mut seated: BTreeMap<usize, usize> = BTreeMap::new();
    for (slot, entry) in pass.walk(registry::ANY_KIND, registry::ANY_TEAM, registry::ANY_PLACE) {
        let index = *entry.payload();
        // Тело собирается ЦЕЛИКОМ и кладётся в слот одним `add`; четыре присваивания по номеру исчезли вместе со вторым хозяином, донашивать прилавок прежнего жильца нечему — слот освобождается вместе со всей нагрузкой.
        // ⛔ Граница сверяется у ВСЕХ ЧЕТЫРЁХ списков: тихий `None` от короткого списка дал бы невидимое тело без наборов поз вместо отказа.
        assert!(
            index < placements.len() && index < stance_pools.len() && index < drawn.len(),
            "запись прохода (слот {slot}) указывает на тело №{index}, а списки прохода короче: \
             размещений {}, наборов поз {}, рисуемых {}",
            placements.len(),
            stance_pools.len(),
            drawn.len()
        );
        let placement = placements[index].take().unwrap_or_else(|| {
            panic!("тело №{index} уже забрали: реестр прохода выдал его дважды")
        });
        // Приехавшее тело ОБНОВЛЯЕТ свою запись (док функции). Слово вида и шина ([`Body::bus`], подписки с рождения) не трогаются: вид не меняется и у оригинала, подписчики переживают карту с записью.
        if let Some(&live_slot) = preassigned.get(&index) {
            let body = entities.payload_mut(live_slot).unwrap_or_else(|| {
                panic!(
                    "отрядное тело №{index} обязано лежать в своём слоте {live_slot}: держатель \
                     отдал реестр той самой карты, где ему выдавали номер"
                )
            });
            body.placement = placement;
            body.drawn = drawn[index];
            body.drawn_parked = None;
            body.off_map = false;
            body.stance_pools = stance_pools[index].take();
            // Часы уровня у новой карты свои: заказанное движение той карты не играет.
            body.playing = None;
            body.stock = trader_stock.remove(&index);
            seated.insert(index, live_slot);
            continue;
        }
        let mut body = Body {
            // Стратегия гибели ставится ТУТ ЖЕ, где вид: у оригинала обе записи делает одна фабрика (`{ДИЗ 0x514F08}` рядом с регистрацией в реестре).
            death_strategy: spawn_runtime::death_strategy_for(placement.section),
            placement,
            drawn: drawn[index],
            drawn_parked: None,
            off_map: false,
            stance_pools: stance_pools[index].take(),
            stock: trader_stock.remove(&index),
            // Свежепосаженное тело ничего не играет по заказу — инстанс стоит на строке слепка ([`SNAPSHOT_ACTION`]), это и значит `None`.
            playing: None,
            bus: observers::ObserverBus::new(),
            // `N2`: свежепосаженное тело ни в ком не сидит: конструктор сущности `{ДИЗ 0x511710}` ставит слову бит `0x10000` («сама на карте»), поле `контекст+0x118` нулевое до первого `sub_51FAD0`.
            carrier: None,
            // `N2`: стратегия экипажа заводится ЛЕНИВО, первой посадкой — [`Body::crew`].
            crew: None,
            player_aboard: 0,
        };
        // `N1`: озвучка тела подписывается на шину СВОЕЙ сущности — `sub_57FC30`, шестнадцать кодов ([`observers::HUMAN_SOUND_STRATEGY_CODES`], там же адрес каждой подписки). Здесь, не в рассылке: у оригинала это конструктор `StrategyDetail::HumanSoundStrategy`, подписка раз за жизнь сущности.
        // ⚠️ Только ЛЮДИ: `sub_57FC30` заводится в ветке человека, у торговца разведка нашла отдельный `TraderSoundStrategy`, его подписки не разобраны — придумывать нельзя.
        // ⛔ Ветка в ПУТИ ДОБАВЛЕНИЯ: пересаженное тело шину уже несёт, перевведение дало бы вторую подписку того же наблюдателя.
        if entry.word().kind() == registry::KIND_PEOPLE {
            for event in observers::HUMAN_SOUND_STRATEGY_CODES {
                body.bus.subscribe(ObserverId::HUMAN_SOUND_STRATEGY, event);
            }
        }
        let number = entities.add(entry.word(), body);
        debug_assert!(
            !onto_empty_scene || number == slot,
            "загрузка карты выдала телу номер {number}, а в реестре прохода оно лежит в слоте \
             {slot}: два края одной нумерации разошлись"
        );
        seated.insert(index, number);
    }
    // Товар, за которым не пришло тело, — тот же рассинхрон, проверяется ЗДЕСЬ, а не у одного из двух вызывающих (иначе скриптовая расстановка `GameScene::script_spawn` молча теряла бы прилавок).
    debug_assert!(
        trader_stock.is_empty(),
        "товар остался у тела, которого нет в реестре прохода: {:?}",
        trader_stock.keys().collect::<Vec<_>>()
    );
    seated
}

/// Превращает расставленное тело [`Section::Vehicles`] в рисуемый [`PlacedCharacterInstance`] в
/// `characters`. `true` — поставлено, `false` — шаг джойна не удался (диагностируется, не фатален).
/// Цепочка оригинала от `sub_444980` (`crate::logic::people`):
/// ```text
/// spawn row -> tech.txt[sys_name] -> .skin cell -> species/vehicle.txt["vehicle name"]
///                                              -> ["Skin"]      -> animations/skins/vehicles/*.skin
///                                              -> Stay / Lazy   -> animations/anims/vehicles/*.skel
/// ```
/// Ячейка `.skin` — КЛЮЧ, не имя файла: как имя файла она даёт настоящую, но НЕ ту модель у трёх
/// личностей (`mini_bus`, `armored_vechicle`, `armored_vechicle_2`). Держит
/// `tests/level_character.rs::a_placed_tech_body_draws_the_model_its_species_row_names` (сравнивает
/// МЕШ); `tests/logic_people.rs::tech_skin_is_a_species_key_not_a_skin_basename` ловушку лишь
/// меряет в данных (под мутацией, резолвившей basename здесь, остался бы зелёным).
#[allow(clippy::too_many_arguments)]
pub(in crate::level::scene) fn resolve_vehicle_body(
    assets: &Assets,
    units_shader: &ShaderFile,
    people: &PeopleTables,
    placed: &PlacedCharacter,
    kinds: &mut Vec<CharacterKindInput>,
    kind_base: usize,
    kind_cache: &mut BTreeMap<String, usize>,
    clip_caches: &mut ClipCaches,
    rng: &mut Lehmer,
    characters: &mut Vec<PlacedCharacterInstance>,
    walk_speed_out: &mut Option<f32>,
    // Живой `game.world.anispeed`: скорость корневого движения машины меряется тем же числом, что у человека (чтение в `load_population`).
    anispeed: f32,
    diagnostics: &mut BTreeSet<String>,
) -> bool {
    let Some(tech) = people.tech.get(&placed.person) else {
        // Защитно, как `people.people` в [`load_population`]: `populate` уже проверил имя по `people.tech`.
        diagnostics.insert(format!(
            "population: record {}: {:?} vanished from tech.txt after placement",
            placed.record, placed.person
        ));
        return false;
    };
    let Some(vehicle) = people.vehicle_of(tech) else {
        diagnostics.insert(format!(
            "population: tech {:?}: skin key {:?} is no `vehicle name` in \
             Scripts/species/vehicle.txt or small_rat.txt",
            tech.sys_name, tech.skin
        ));
        return false;
    };
    let Some(kind) = resolve_character_kind(
        assets,
        units_shader,
        &vehicle_skin_logical_path(&vehicle.skin),
        kinds,
        kind_base,
        kind_cache,
        diagnostics,
    ) else {
        return false;
    };
    let Some(idle_pools) =
        resolve_vehicle_idle_pools(assets, &tech.skin, vehicle, clip_caches, diagnostics)
    else {
        return false;
    };
    let rng_seed = rng.next_below(SEED_DRAW_RANGE);
    // Машина без пропа — решение ЭТОЙ функции, а не форма данных: каждый `PlacedCharacter` несёт все семь `ITEM_SLOTS` (`logic::spawn_runtime::ITEM_SLOTS`), строка спавна МОЖЕТ положить предмет в `hands` тела `tech` —
    // поставочных нет (замер: у всех 194 тел `tech` по 31 поставочной таблице все слоты пусты на фазе 0), а в `tech.txt` нет `hold_type`/`hold_model`, чем бы его рисовать. Ответ `None`, но модифицированная таблица, вооружающая машину, узнаёт, что предметы игнорируются, а не теряются молча.
    for slot in ignored_vehicle_item_slots(placed) {
        diagnostics.insert(format!(
            "population: tech {:?} (record {}): item slot {slot:?} is not drawn -- a tech.txt body \
             has no prop path (no hold_type/hold_model columns exist for it)",
            tech.sys_name, placed.record
        ));
    }
    // Тот же замер корневого движения, что у `walk_speed` человека, по `Walk` пулу машины. `None`, если ячейка не дала ничего — без поставленного клипа `Walk` маршрут не построить, сообщается в месте хода, а не угадывается здесь.
    *walk_speed_out = idle_pools
        .walk
        .first()
        .map(|clip| movement::walking_speed(clip, anispeed));
    if walk_speed_out.is_none() {
        diagnostics.insert(format!(
            "population: vehicle {:?}: Walk cell resolved no clip -- this body has no measurable              speed and cannot be sent on a route",
            tech.skin
        ));
    }
    characters.push(PlacedCharacterInstance {
        kind,
        clip_pool: idle_pools.stay,
        lazy_clip_pool: idle_pools.lazy,
        walk_clip_pool: idle_pools.walk,
        run_clip_pool: idle_pools.run,
        turn_clip_pool: idle_pools.turn,
        shoot_clip_pool: idle_pools.shoot,
        shoot_recoil_clip_pool: idle_pools.shoot_recoil,
        hurt_clip_pool: idle_pools.hurt,
        fall_clip_pool: idle_pools.fall,
        death_clip_pool: idle_pools.death,
        position: placed.position,
        facing_degrees: placed.facing_degrees,
        rng_seed,
        held_kind: None,
    });
    true
}

/// Слоты снаряжения, в которых тело [`Section::Vehicles`] что-то несёт — ровно то, что выбрасывает `held_kind: None` в [`resolve_vehicle_body`]. На 194 телах `tech` поставочных 31 таблиц пусто (замер, фаза 0, оба прохода): на данных не стоит ничего, нужна лишь диагностика для модифицированной таблицы, вооружающей машину.
pub(in crate::level::scene) fn ignored_vehicle_item_slots(
    placed: &PlacedCharacter,
) -> Vec<&'static str> {
    placed
        .items
        .iter()
        .filter(|(_, items)| !items.is_empty())
        .map(|(slot, _)| *slot)
        .collect()
}

/// Разрешает (с кэшем по нормализованному пути скина) один [`CharacterKindInput`] для уже собранного логического пути `.SKIN`. Префикс выбирает вызывающий: [`skin_logical_path`] для `people.txt`, [`vehicle_skin_logical_path`] для `tech.txt` — движок держит два дерева строго раздельно (четыре глобала префиксов — в доке [`vehicle_skin_logical_path`]).
/// Несколько тел с одним скином получают ОДИН индекс вида. `None` на любом неразрешённом шаге (нет байтов скина, провал разбора `.SKIN`/сборки меша); каждый шаг диагностируется.
pub(in crate::level::scene) fn resolve_character_kind(
    assets: &Assets,
    units_shader: &ShaderFile,
    skin_logical: &str,
    kinds: &mut Vec<CharacterKindInput>,
    // Номер, который получит первый вид `kinds` в общей нумерации уровня (`0` при загрузке).
    kind_base: usize,
    cache: &mut BTreeMap<String, usize>,
    diagnostics: &mut BTreeSet<String>,
) -> Option<usize> {
    let cache_key = skin_logical.to_lowercase();
    if let Some(&index) = cache.get(&cache_key) {
        return Some(index);
    }
    // Разобранный вид — из кеша запуска: меш и текстуры одного `.SKIN` одинаковы на всех уровнях, пересобирать их на каждом заходе незачем.
    let data = skin_kind_data(assets, units_shader, skin_logical, &cache_key);
    // Диагностика проигрывается при КАЖДОМ первом разрешении вида за загрузку, как и при настоящем разборе.
    diagnostics.extend(data.diagnostics.iter().cloned());
    // Вид мог собрать молчаливый прогрев: текстуры отмечаются использованными здесь, когда уровень вид действительно взял.
    for texture in &data.textures {
        assets.note_texture_use(texture);
    }
    let built = data.built.as_ref()?;
    let index = kind_base + kinds.len();
    kinds.push(CharacterKindInput {
        mesh: Arc::clone(&built.mesh),
        materials: built.materials.clone(),
    });
    cache.insert(cache_key, index);
    Some(index)
}

/// Собранный вид персонажа в кеше запуска ([`skin_kind_data`]).
struct SkinKindData {
    /// `None` — вид не собрался (причина в `diagnostics`).
    built: Option<BuiltKind>,
    /// Строки диагностики в порядке появления, их повторяет каждая загрузка, разрешающая вид.
    diagnostics: Vec<String>,
    /// Нормализованные пути текстур материалов вида: [`resolve_character_kind`] отмечает их использованными.
    textures: Vec<String>,
}

struct BuiltKind {
    mesh: Arc<SkinMesh>,
    materials: Vec<CharacterKindMaterialInput>,
}

/// Вид по `.SKIN` из кеша запуска ([`Assets::memo`]) либо собранный и запомненный. Потокобезопасно: зовётся и из рабочих потоков ([`prewarm_character_kinds`]); состояния потока не читает.
fn skin_kind_data(
    assets: &Assets,
    units_shader: &ShaderFile,
    skin_logical: &str,
    cache_key: &str,
) -> Arc<SkinKindData> {
    assets
        .memo()
        .get_or_make(&format!("skin-kind\0{cache_key}"), || {
            build_skin_kind(assets, units_shader, skin_logical)
        })
}

/// Настоящая сборка вида: байты `.SKIN` → разбор → меш → текстуры материалов `units.shader`.
fn build_skin_kind(assets: &Assets, units_shader: &ShaderFile, skin_logical: &str) -> SkinKindData {
    let mut diagnostics = Vec::new();
    let fail = |mut diagnostics: Vec<String>, message: String| {
        diagnostics.push(message);
        SkinKindData {
            built: None,
            diagnostics,
            textures: Vec::new(),
        }
    };
    let skin_bytes = match assets.asset_bytes(skin_logical) {
        Ok(bytes) => bytes,
        Err(error) => {
            return fail(
                diagnostics,
                format!("population: skin {skin_logical:?}: {error}"),
            )
        }
    };
    let skin = match Skin::parse(skin_logical, &skin_bytes) {
        Ok(skin) => skin,
        Err(error) => {
            return fail(
                diagnostics,
                format!("population: skin {skin_logical:?}: {error}"),
            )
        }
    };
    let mesh = match SkinMesh::build(&skin) {
        Ok(mesh) => mesh,
        Err(error) => {
            return fail(
                diagnostics,
                format!("population: skin mesh {skin_logical:?}: {error}"),
            )
        }
    };

    // Текстуры материалов тела декодируются разом: каждая уникальная — один раз и параллельно (куски одного скина часто делят текстуру).
    let bases: Vec<_> = mesh
        .pieces()
        .iter()
        .map(|piece| {
            units_shader
                .definition(&piece.material)
                .and_then(ShaderDef::base_material)
        })
        .collect();
    let decoded = decode_textures_quiet(assets, bases.iter().flatten().map(|base| &base.texture));
    let textures: Vec<String> = bases
        .iter()
        .flatten()
        .map(|base| normalize_logical(&base.texture))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    // Текстуры тел одним уровнем — на видеокарту фоновым потоком ([`crate::level::gpu::EarlyUploader`]).
    crate::level::gpu::offer_early_upload(
        decoded.iter().filter_map(|(key, texture)| {
            texture.as_ref().ok().map(|texture| (key.as_str(), texture))
        }),
        true,
    );
    let checkerboard = Arc::new(DecodedTexture::checkerboard());
    let mut materials = Vec::with_capacity(mesh.pieces().len());
    for (piece, base) in mesh.pieces().iter().zip(bases) {
        let definition = units_shader.definition(&piece.material);
        let material_state =
            definition.map_or_else(MaterialState::default, ShaderDef::material_state);
        let (texture_key, texture) = match base {
            Some(base) => match &decoded[&normalize_logical(&base.texture)] {
                Ok(texture) => (base.texture.clone(), Arc::clone(texture)),
                Err(error) => {
                    diagnostics.push(format!(
                        "character material {:?}: texture {:?}: {error}",
                        piece.material, base.texture
                    ));
                    ("__kdr_checkerboard__".to_owned(), Arc::clone(&checkerboard))
                }
            },
            None => {
                diagnostics.push(format!(
                    "character material {:?}: no usable base stage in {UNITS_SHADER_PATH}",
                    piece.material
                ));
                ("__kdr_checkerboard__".to_owned(), Arc::clone(&checkerboard))
            }
        };
        materials.push(CharacterKindMaterialInput {
            texture_key,
            texture,
            blend: material_state.blend,
            alpha_test: material_state.alpha_test,
        });
    }
    SkinKindData {
        built: Some(BuiltKind {
            mesh: Arc::new(mesh),
            materials,
        }),
        diagnostics,
        textures,
    }
}

/// Заранее собирает виды по списку `.SKIN` параллельно (rayon): по одному на файл, результат ложится в кеш запуска, а настоящее разрешение видов в главном потоке ([`resolve_character_kind`]) потом берёт готовое. Нумерация видов и порядок диагностики не меняются — тут только прогрев. Главный поток зовёт её из `load_population` до цикла рисования тел.
pub(in crate::level::scene) fn prewarm_character_kinds(
    assets: &Assets,
    units_shader: &ShaderFile,
    skins: impl IntoIterator<Item = String>,
) {
    use rayon::prelude::*;
    let unique: BTreeSet<String> = skins.into_iter().collect();
    let unique: Vec<String> = unique.into_iter().collect();
    unique.par_iter().for_each(|skin_logical| {
        skin_kind_data(
            assets,
            units_shader,
            skin_logical,
            &skin_logical.to_lowercase(),
        );
    });
}

/// Кеши, которые [`resolve_idle_pools`] и [`resolve_action_pool`] протягивают через весь цикл населения: разрешённые ПУЛЫ клипов по ключу `"<путь вида>\0<класс>\0<действие>"` и отдельные `Clip` по нормализованному пути клипа (клип, названный несколькими видами или двумя ячейками одного файла, грузится раз).
/// Одной структурой, а не двумя параметрами — ради читаемости арности вызовов. В конце прохода сборка отдаёт сцене свои кеши ([`LevelData::clip_caches`]), и живая смена класса оружия переразрешает пулы из уже разобранного, не перечитывая `.SKEL`.
#[derive(Clone, Default)]
pub(in crate::level::scene) struct ClipCaches {
    pub(in crate::level::scene) pools: BTreeMap<String, Arc<[Arc<Clip>]>>,
    pub(in crate::level::scene) clips: BTreeMap<String, Arc<Clip>>,
    /// Разобранные `species/*.txt` по нормализованному пути. Появилось, когда блок приседа стал вторым читателем того же файла: раньше `resolve_idle_pools` перечитывал файл на каждое РАССТАВЛЕННОЕ тело (60 тел, 4 вида — 60 разборов).
    /// `None` — файл не прочитался/не разобрался: сломанный вид диагностируется один раз, а не на каждое тело.
    pub(in crate::level::scene) species: BTreeMap<String, Option<Arc<Species>>>,
}

/// Пулы обоих блоков стоек ОДНОГО тела — что возвращает [`resolve_idle_pools`], раз тело может присесть. `stand` — блок `Simple Stand`, `crouch` — блок `Sit`, разрешаемый тем же механизмом на индекс стойки дальше.
/// Хранится весь уровень (полем `Body::stance_pools` внутри записи реестра, не отдельным хранилищем сцены), не потребляется при загрузке: живая смена стойки (`sub_449800`) = «отдать рендеру ДРУГОЙ из этих двух», переразрешать файл вида посреди кадра сцена не умеет.
#[derive(Clone)]
pub(in crate::level::scene) struct BodyPools {
    pub(in crate::level::scene) stand: StancePools,
    /// Блок `Guard Stand` — вторая стоячая поза, которую тело принимает, увидев враждебного ([`PopulationPlacement::alert`], `GraphHuman+52`). Раньше не резолвился: подрежим никто не писал, всякое стоящее тело играло `Simple Stand`.
    /// Откат тот же, что у приседа, по той же причине: блок бывает пустым у отдельных видов.
    pub(in crate::level::scene) guard: StancePools,
    /// Блок `Sit`. Его `stay` непуст так же, как у `stand` — цепочка отката [`resolve_stance_pools`] кончается на `stand.stay` для вида с пустым блоком `Sit` целиком (`civilian.txt`; замер).
    pub(in crate::level::scene) crouch: StancePools,
}

impl BodyPools {
    /// Какой из трёх блоков играет тело в этой стойке. `{ДИЗ 0x546024..0x546032}`: выбор у оригинала тоже трёхсторонний — присед в своей ветке `sub_545FC0`, между двумя стоячими решает подрежим `GraphHuman+52` (`cmp [edi+0x34], 2; setne al; inc eax`).
    pub(in crate::level::scene) fn for_stance(&self, stance: movepoints::Stance) -> &StancePools {
        match stance {
            movepoints::Stance::Crouch => &self.crouch,
            movepoints::Stance::GuardStand => &self.guard,
            movepoints::Stance::SimpleStand => &self.stand,
        }
    }
}

/// Разрешает (с кэшем по нормализованному пути вида + класс оружия + действие) пять пулов клипов обоих блоков стоек для `species_path` (колонка `animations` `people.txt`): `Species::clips(stance, class, Stay)` и `..Lazy)`/`..Walk)`/`..Run)`/`..Turn)` для `Stance::SimpleStand` и `Stance::Sit`;
/// клипы кэшируются и по нормализованному пути (клип нескольких видов, двух ячеек файла или ОБОИХ блоков стоек — блок `Sit` это делает постоянно — грузится раз).
/// `class` — колонка из [`crate::logic::hold::weapon_class_of`] по тому, что тело держит. Вид с пустой ячейкой `Stay` (`Species::clips` пусто — маркер `-`) откатывается на СВОЙ пул `Lazy` (диагностируется): телу всегда нужно, что играть, а `Lazy` — единственный другой пул под рукой.
/// `None` только когда сам файл вида не разрешился или ОБЕ ячейки СТОЯЧЕГО блока ничего не дали; клип, не загрузившийся в отдельности, пропускается (диагностика), а не губит пул. Пустой блок `Sit` никогда не фатален: откат на стоячий `Stay` ([`resolve_stance_pools`]).
pub(in crate::level::scene) fn resolve_idle_pools(
    assets: &Assets,
    species_path: &str,
    class: WeaponClass,
    caches: &mut ClipCaches,
    diagnostics: &mut BTreeSet<String>,
) -> Option<BodyPools> {
    let species = cached_species(assets, species_path, caches, diagnostics)?;
    let stand = resolve_stance_pools(
        assets,
        species_path,
        &species,
        class,
        Stance::SimpleStand,
        None,
        caches,
        diagnostics,
    );
    if stand.stay.is_empty() {
        diagnostics.insert(format!(
            "population: species {species_path:?}: neither its SimpleStand/{class:?}/Stay nor \
             Lazy cell resolved any clip"
        ));
        return None;
    }
    // Те же пять ячеек блоком вбок — `Guard Stand`. Откат к стоячему `Stay`, как у приседа: блок бывает пустым, и тело в боевой стойке продолжает играть обычный покой, а не молчит.
    let guard = resolve_stance_pools(
        assets,
        species_path,
        &species,
        class,
        Stance::GuardStand,
        Some(&stand.stay),
        caches,
        diagnostics,
    );
    // Те же пять ячеек, индекс стойки дальше. `stand.stay` — последний откат для `stay` блока приседа, поэтому разрешается первым и передаётся сюда.
    let crouch = resolve_stance_pools(
        assets,
        species_path,
        &species,
        class,
        Stance::Sit,
        Some(&stand.stay),
        caches,
        diagnostics,
    );
    Some(BodyPools {
        stand,
        guard,
        crouch,
    })
}

/// Читает (и кэширует) один `species/*.txt`; выделено, когда второй блок стоек стал вторым читателем файла ([`ClipCaches::species`]).
pub(in crate::level::scene) fn cached_species(
    assets: &Assets,
    species_path: &str,
    caches: &mut ClipCaches,
    diagnostics: &mut BTreeSet<String>,
) -> Option<Arc<Species>> {
    let key = species_path.to_lowercase();
    if let Some(cached) = caches.species.get(&key) {
        return cached.clone();
    }
    // Файл вида разбирается один раз за запуск (кеш `Assets`); ошибка тоже запоминается и диагностируется при каждой загрузке.
    let parsed = assets.memo().get_or_make(&format!("species\0{key}"), || {
        assets
            .asset_bytes(species_path)
            .map_err(|error| error.to_string())
            .and_then(|bytes| {
                Species::parse(species_path, &bytes)
                    .map(Arc::new)
                    .map_err(|error| error.to_string())
            })
    });
    let parsed = match parsed.as_ref() {
        Ok(species) => Some(Arc::clone(species)),
        Err(error) => {
            diagnostics.insert(format!("population: species {species_path:?}: {error}"));
            None
        }
    };
    caches.species.insert(key, parsed.clone());
    parsed
}

/// Пять пулов ОДНОГО блока стойки ([`StancePools`]), разрешённых [`resolve_action_pool`] ячейка за ячейкой. `stay_fallback` — пул, когда `Stay` И `Lazy` блока ничего не дали: `None` у стоячего блока (дальше откатываться некуда, пустой итог проваливает тело),
/// `Some(&standing stay)` у блока приседа. ОТСТУПЛЕНИЕ: откат — необходимость порта, не воспроизведённое поведение: `StancePools::stay` — откат всех остальных действий и не может быть пуст, а целые поставочные виды оставляют `Sit` пустым (`civilian.txt`, замер),
/// оставаясь способными приседать тактически — оригинал берёт свои 7 ОД без поиска клипа ([`crate::logic::movepoints::can_crouch`]). Присевший гражданский порта играет стоячий IDLE, но приседать не отказывается.
#[allow(clippy::too_many_arguments)] // one per real input; grouping would move the count, not cut it
pub(in crate::level::scene) fn resolve_stance_pools(
    assets: &Assets,
    species_path: &str,
    species: &Species,
    class: WeaponClass,
    stance: Stance,
    stay_fallback: Option<&Arc<[Arc<Clip>]>>,
    caches: &mut ClipCaches,
    diagnostics: &mut BTreeSet<String>,
) -> StancePools {
    let pool = |action: Action, caches: &mut ClipCaches, diagnostics: &mut BTreeSet<String>| {
        resolve_action_pool(
            assets,
            species_path,
            species,
            class,
            stance,
            action,
            caches,
            diagnostics,
        )
    };
    let lazy = pool(Action::Lazy, caches, diagnostics);
    let stay_own = pool(Action::Stay, caches, diagnostics);
    let stay = if stay_own.is_empty() {
        if !lazy.is_empty() {
            diagnostics.insert(format!(
                "population: species {species_path:?}: {stance:?}/{class:?}/Stay cell is empty, \
                 falling back to its Lazy pool as the default idle action too"
            ));
            Arc::clone(&lazy)
        } else {
            // Обе пусты. У стоячего блока пробовать больше нечего (вызывающий пропустит тело), блок приседа берёт стоячий `stay` — откат рендера, не тактический (док функции).
            match stay_fallback {
                Some(fallback) => {
                    diagnostics.insert(format!(
                        "population: species {species_path:?}: {stance:?}/{class:?} has neither a \
                         Stay nor a Lazy clip -- a body in this stance keeps its standing idle"
                    ));
                    Arc::clone(fallback)
                }
                None => stay_own,
            }
        }
    } else {
        stay_own
    };
    StancePools {
        stay,
        lazy,
        walk: pool(Action::Walk, caches, diagnostics),
        run: pool(Action::Run, caches, diagnostics),
        turn: pool(Action::Turn, caches, diagnostics),
        // Две строки, которые играет `ShootActivity`: разрешаются как остальные пять и могут быть пустыми — `Shoot Recoil` = `-` есть ответ поставочных данных (`army.txt`, колонка `Special`), пустой пул откатывается на `Stay`, а не выдумывается.
        shoot: pool(Action::Shoot, caches, diagnostics),
        shoot_recoil: pool(Action::ShootRecoil, caches, diagnostics),
        // Строка `Death` — индекс действия 7 матрицы, одна из 17 позиционных строк токенизатора ячеек (`sub_446FC0`). Может быть ПУСТОЙ (поставочный блок `Suit` несёт пустую строку `Death`; маску стойки 8 он не получает, но пустая ячейка — ответ данных).
        // Пустой пул — откат тела смерти на `Stay`: записанная деградация, `sub_44A000` оригинала на пустой ячейке не играет ничего.
        death: pool(Action::Death, caches, diagnostics),
        // Ранения: строки `Hurt` (ст_hurt_f/r/a_01..06) и `Fall` (f_st_fall) — те же 17 позиционных строк. Заказывает повреждатель (`sub_584D60`: код 4 обычного ранения, 7 при сумме физ. слотов урона более 40, `damage::hit_reaction`) — они дают «фигурка качается» при попадании.
        // Могут быть пустыми (приседные блоки поставочных видов несут `-`); пустая ячейка откатывается в `Stay`, как у Death.
        hurt: pool(Action::Hurt, caches, diagnostics),
        fall: pool(Action::Fall, caches, diagnostics),
    }
}

/// Разрешает (с кэшем по пути вида + `stance` + `class` + `action`) пул клипов одной ячейки `(stance, class, action)` — общий для пяти выборок [`resolve_stance_pools`] (`Stay`, `Lazy`, `Walk`, `Run`, `Turn`) обоих блоков стоек. Может вернуть пустой пул (ячейка `-`/пуста или каждый названный клип не загрузился);
/// что пустой итог значит для действия — решает вызывающий. И `class`, и `stance` — часть КЛЮЧА кэша: один файл вида питает вооружённое и безоружное тело на одном уровне, стоящее и присевшее, и эти пары не должны делить пул.
#[allow(clippy::too_many_arguments)] // one per real input; grouping would move the count, not cut it
pub(in crate::level::scene) fn resolve_action_pool(
    assets: &Assets,
    species_path: &str,
    species: &Species,
    class: WeaponClass,
    stance: Stance,
    action: Action,
    caches: &mut ClipCaches,
    diagnostics: &mut BTreeSet<String>,
) -> Arc<[Arc<Clip>]> {
    resolve_clip_pool(
        assets,
        format!(
            "{}\0{stance:?}\0{class:?}\0{action:?}",
            species_path.to_lowercase()
        ),
        species.clips(stance, class, action),
        clip_logical_path,
        caches,
        diagnostics,
    )
}

/// Оба idle-пула одной МАШИНЫ по строке `species/vehicle.txt`: `Stay` с тем же откатом пустого `Stay` → `Lazy`, что [`resolve_idle_pools`] у людей. У строки машины нет измерения класса оружия ([`VehicleAnim`]), поэтому класс не берётся — читаются колонки действий напрямую.
/// `None` только когда ни одна ячейка не дала играбельного клипа. Клип, не загрузившийся отдельно, отбрасывается с диагностикой, но строку не губит — так делает `sub_447200`: режет ячейку по `", .;\t"` (`CLIP_CELL_DELIMITERS` в [`crate::model::species`]),
/// пропускает токен с первым байтом `-`, грузит остальные и увеличивает счётчик ТОЛЬКО когда хэндл ресурса не нулевой — до девяти загруженных ([`MAX_CLIPS_PER_CELL`]); `.SKEL`, который данные называют, а дерево не поставило, оставляет машине на клип меньше.
/// Порт резал по одной `,`, игнорировал правило префикса `-` (отбрасывал только токен, РАВНЫЙ `-`) и не имел границы; теперь все три совпадают, и первое не косметика (`crate::model::species::parse_cell`: четыре поставочные ячейки, которые молча коверкались).
pub(in crate::level::scene) fn resolve_vehicle_idle_pools(
    assets: &Assets,
    tech_skin: &str,
    vehicle: &VehicleAnim,
    caches: &mut ClipCaches,
    diagnostics: &mut BTreeSet<String>,
) -> Option<StancePools> {
    let pool = |action: Action, clips: &[String], caches: &mut ClipCaches, diagnostics: &mut _| {
        resolve_clip_pool(
            assets,
            format!("vehicle\0{}\0{action:?}", vehicle.name.to_lowercase()),
            clips,
            vehicle_clip_logical_path,
            caches,
            diagnostics,
        )
    };
    let lazy = pool(Action::Lazy, &vehicle.lazy, caches, diagnostics);
    let stay_own = pool(Action::Stay, &vehicle.stay, caches, diagnostics);
    let stay = if stay_own.is_empty() {
        if !lazy.is_empty() {
            diagnostics.insert(format!(
                "population: vehicle {tech_skin:?}: Stay cell is empty, falling back to its Lazy \
                 pool as the default idle action too"
            ));
        }
        Arc::clone(&lazy)
    } else {
        stay_own
    };
    if stay.is_empty() {
        diagnostics.insert(format!(
            "population: vehicle {tech_skin:?}: neither its Stay nor its Lazy cell resolved any \
             clip"
        ));
        return None;
    }
    // `Walk` и `Turn` машины разрешаются: раньше пустые, пока очков хода у машин не было (нечего маршрутизировать), а живой прогон показал следующее звено — каждый дрон «no measurable SimpleStand/Walk root-motion speed» и стоял: скорость берётся из ЭТОГО пула.
    // Скорость — корневое движение клипа, как у человека (`0x44E1C0`: `speed = |p1 - p0| / (endTime - startTime)`, константы скорости в данных нет): новой формулы не нужно, только свой клип. `Walk` у `drone` — `drone_move`; `Turn` — `-`, не сбой, а авторство: поворотной анимации у дрона нет.
    let walk = pool(Action::Walk, &vehicle.walk, caches, diagnostics);
    let turn = pool(Action::Turn, &vehicle.turn, caches, diagnostics);
    // У строки `vehicle.txt` колонки `Run` нет вовсе — разрешать нечего.
    let run: Arc<[Arc<Clip>]> = Arc::from(Vec::new());
    // Строка `vehicle.txt` несёт свои колонки `Shoot`/`Shoot Recoil` ([`crate::model::species::VehicleAnim`]), и `sub_5BBFA0` — машинная половина визитора выстрела — играет ровно их. Тот же контракт «может быть пуста, откат на Stay».
    let shoot = pool(Action::Shoot, &vehicle.shoot, caches, diagnostics);
    let shoot_recoil = pool(
        Action::ShootRecoil,
        &vehicle.shoot_recoil,
        caches,
        diagnostics,
    );
    // У строки `vehicle.txt` колонки `Death` нет ([`VehicleAnim`]; строка `Death` матрицы людей принадлежит `GraphHuman`, чей слот 6 заказывает стратегия гибели): пул смерти машины пуст по построению, и записанная деградация остаётся — рендер разрешает заказ Death в стоячий idle и замирает.
    let death: Arc<[Arc<Clip>]> = Arc::from(Vec::new());
    // Ранения: `vehicle.txt` колонку `Hurt` НЕСЁТ ([`VehicleAnim`]), но заказ клипа ранения делает повреждатель ЧЕЛОВЕКА (`sub_584D60`), у техники своего пути ранения нет — пулы пусты по построению, как `death` выше.
    let hurt: Arc<[Arc<Clip>]> = Arc::from(Vec::new());
    let fall: Arc<[Arc<Clip>]> = Arc::from(Vec::new());
    Some(StancePools {
        stay,
        lazy,
        walk,
        run,
        turn,
        shoot,
        shoot_recoil,
        death,
        hurt,
        fall,
    })
}

/// Сколько клипов даёт одна ячейка пулу. Оба загрузчика ячеек оригинала (`sub_446FC0` для двуногой ячейки `species/*.txt`, `sub_447200` для действия `vehicle.txt`) кончают цикл токенизатора на `while (next != -1 && v4 < 9)`, где `v4` считает только токены с НЕнулевым хэндлом:
/// граница — девять ЗАГРУЖЕННЫХ клипов, а не токенов (не загрузившийся токен ячейке ничего не стоит). Читано по декомпиляции обеих функций. Инертно на поставке (замер: самая широкая ячейка — 8 клипов у двуногих, 6 у машин): верность, не поведение.
pub(in crate::level::scene) const MAX_CLIPS_PER_CELL: usize = 9;

/// Клип по пути `.SKEL` из кеша запуска либо разобранный и запомненный; `Err` — готовая строка диагностики.
fn cached_clip(
    assets: &Assets,
    clip_logical: &str,
    clip_key: &str,
) -> Arc<Result<Arc<Clip>, String>> {
    assets
        .memo()
        .get_or_make(&format!("skel-clip\0{clip_key}"), || {
            let bytes = assets
                .asset_bytes(clip_logical)
                .map_err(|error| format!("population: clip {clip_logical:?}: {error}"))?;
            let skel = Skel::parse(clip_logical, &bytes)
                .map_err(|error| format!("population: clip {clip_logical:?}: {error}"))?;
            Ok(Arc::new(Clip::from_skel(skel)))
        })
}

/// Общее тело [`resolve_action_pool`] и [`resolve_vehicle_idle_pools`]: загрузить каждый клип из `references` под префиксом `logical_path`, пул кэшируется под `cache_key`, каждый клип — под своим нормализованным путём (клип двух ячеек или файла вида и строки машины грузится раз).
/// Клип, не прочитавшийся/не разобравшийся, диагностируется и пропускается (поведение `sub_447200`, [`resolve_vehicle_idle_pools`]); пул перестаёт расти на [`MAX_CLIPS_PER_CELL`] успешно загруженных — где останавливается и цикл оригинала.
pub(in crate::level::scene) fn resolve_clip_pool(
    assets: &Assets,
    cache_key: String,
    references: &[String],
    logical_path: fn(&str) -> String,
    caches: &mut ClipCaches,
    diagnostics: &mut BTreeSet<String>,
) -> Arc<[Arc<Clip>]> {
    if let Some(pool) = caches.pools.get(&cache_key) {
        return Arc::clone(pool);
    }
    let mut clips = Vec::with_capacity(references.len());
    for reference in references {
        // `v4 < 9`: оригинал перестаёт брать токены, когда загрузились девять.
        if clips.len() == MAX_CLIPS_PER_CELL {
            break;
        }
        let clip_logical = logical_path(reference);
        let clip_key = clip_logical.to_lowercase();
        if let Some(existing) = caches.clips.get(&clip_key) {
            clips.push(Arc::clone(existing));
            continue;
        }
        // Клип — из кеша запуска: разбор `.SKEL` одинаков на всех уровнях; провал (нет файла/не разобрался) тоже запомнен и диагностируется при каждой загрузке, как раньше.
        match cached_clip(assets, &clip_logical, &clip_key).as_ref() {
            Ok(clip) => {
                let clip = Arc::clone(clip);
                caches.clips.insert(clip_key, Arc::clone(&clip));
                clips.push(clip);
            }
            Err(message) => {
                diagnostics.insert(message.clone());
            }
        }
    }
    let pool: Arc<[Arc<Clip>]> = Arc::from(clips);
    caches.pools.insert(cache_key, Arc::clone(&pool));
    pool
}
