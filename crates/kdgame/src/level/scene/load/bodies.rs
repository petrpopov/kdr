//! Загрузка уровня: посадка тел, выбор клипов и пулов анимаций для людей и техники.

use crate::level::scene::*;

/// **`R8`: сносы ЗАХОДА НА КАРТУ** — обработчик события 1 спавна, `UsualLevelEnter`
/// `sub_5107C0` (vtable-слот 1; payload: `+0` смена эпизода, `+4/+8` список точек входа).
/// Зовётся конструктором сцены ПЕРЕД расстановкой: у оригинала рассылка события стоит на
/// `[ДИЗ 0x54E267]`, а расстановка населения `[ДИЗ 0x54E294]` — ПОСЛЕ неё, порядок «снос →
/// расстановка» несущий.
///
/// # Проходы в порядке оригинала
///
/// 1. **Список точек входа пуст → новая игра** — `sub_50E530(0)`: сброс кампании и **снос ВСЕХ**
///    `(0x700, 0xFF, 0x3B0000)`; отряд потом создаст обычная расстановка. У порта «список пуст»
///    — это `arrive == false` (первая загрузка запуска идёт без `Incoming`); сброс кампании здесь
///    не повторяется — порт делает его своим путём новой игры, реестру важна только стёрка.
///    ⚠️ Ветка «карта без сетки» тоже получает полную стёрку — это смягчение порта, у оригинала
///    слот 8 при не найденной клетке бросает исключение (`[ДИЗ 0x510AE0 int3]`); порт такую карту
///    терпит и тел на ней не сажает вовсе, поэтому и в живом реестре им делать нечего.
/// 2. **Смена эпизода → снос №1** `(0x700, 0xFFFFFFFB, 0x3B0000)` — у порта НЕ повторяется
///    отдельно: шаг 5 ниже зовёт ту же тройку масок БЕЗУСЛОВНО, и результат одинаков.
/// 3. **Выгрузка визуальных представителей старой карты** (канал 128) — у порта это умирает
///    вместе со сценой; записи реестра, как и у оригинала, не трогаются.
/// 4. **Высадка отряда из техники** — итератор `(0x100, 4, 0x3B0000)`; каждой записи с носителем
///    — отцепить пассажира: слот 5 стратегии экипажа + оповещение `7`. Здесь это
///    [`alight_the_squad_from_carriers`].
/// 5. **Снос роботов** — `sub_50BA00`: широкий обход с предикатом `tech.txt::type == "robot"`.
///    Здесь [`erase_robots`]; данные предиката — колонка `type` строки `tech` тела
///    ([`PopulationPlacement::is_robot`], `[ПСК 0x517300: cmp dword [ecx+0x34], 1]`). Взломанный
///    робот на новую карту не едет — и это сказано об ОРИГИНАЛЕ, не о порте.
/// 6. **Снос №2** `(0x700, 0xFFFFFFFB, 0x3B0000)` — все чужие: выживают записи, у которых в
///    младшем байте есть бит `0x04` и только он ([`crate::logic::registry::selects`] режет маску
///    БАЙТОМ). Трупов в реестре нет — их снимает стратегия гибели.
/// 7. **Снос №3** `(0xFFFFFEFF, 0xFF, 0x3B0000)` — вся техника и торговцы ЛЮБЫХ сторон, включая
///    свою: пассажиры уже высажены шагом 4.
/// 8. **Пересадка оставшихся** (отряд: люди стороны `4`) — клетка из точек входа + случайный
///    угол. Порт делает это тем же жребием в [`crate::logic::squad::land`] (слоты 8 и 11,
///    `[ДИЗ 0x51096F…0x5109F6]`), а посадку в слоты — [`seat_bodies`].
///
/// # Порядок половин стёрки новой игры
///
/// У оригинала шаг 1 идёт ПЕРЕД шагами 4–7, и на пустом реестре те — вхолостую. Здесь полная
/// стёрка делается вместо всех шагов: результат тот же, лишнего обхода нет.
pub(in crate::level::scene) fn level_enter_sweep(
    entities: &mut registry::Registry<Body>,
    arrive: bool,
    kills: &mut crate::logic::kills::Kills,
) {
    if !arrive {
        let erased =
            entities.erase_matching(registry::ANY_KIND, registry::ANY_TEAM, registry::ANY_PLACE);
        // Новая игра опустошает и список убитых ЦЕЛИКОМ — счётчики (`sub_579DA0`),
        // поимённые торговцы и герои (`sub_579D50`: чистка при пустом списке аргумента). Дверь
        // стоит ЗДЕСЬ, в ветке стёрки, — та же ветка, что стирает реестр.
        kills.reset_for_new_game();
        // И память дверей — `levels.dat` пересоздаётся пустым на новой игре
        // (`sub_5106E0`, событие 1), так что ни одна «открытая» дверь новой игры не переживает.
        crate::logic::door_memory::reset_for_new_game();
        // §A6(п.19): и память разрушений — той же стёркой: новая игра строит карты
        // целиком, ни одно разрушение прошлой партии не переживает.
        crate::logic::destroyed_memory::reset_for_new_game();
        eprintln!("kdr level enter: new game sweep -- {erased} body(ies) wiped");
        return;
    }
    let dismounted = alight_the_squad_from_carriers(entities);
    let robots = erase_robots(entities);
    // Снос №2: «у кого в младшем байте есть любой бит, кроме 0x04» — переживает ровно отряд.
    let strangers = entities.erase_matching(registry::ANY_KIND, 0xFFFF_FFFB, registry::ANY_PLACE);
    // Снос №3: всё, что не человек (`0x100`), любой стороны — техника и торговцы, своя в том
    // числе.
    let non_people = entities.erase_matching(0xFFFF_FEFF, registry::ANY_TEAM, registry::ANY_PLACE);
    eprintln!(
        "kdr level enter: arrival sweep -- dismounted {dismounted}, robots {robots}, \
         strangers {strangers}, non-people {non_people}"
    );
}

/// **Общая машина «след размещения»** — клетки сетки, которые накрывает габарит записи
/// `.mllev`: AABB из `box_size` (или центр + кольцо, когда `box_size` нет), с допуском
/// полшага по горизонтали. Её ведут двое: script-destruct (снятие запечатки, когда реестр
/// по имени молчит) и проход алиасинга имён размещения (баг #6b,
/// [`alias_placement_names`]). Одна копия — чтобы следы не разъехались.
///
/// Без `box_size` — центр размещения плюс кольцо: решётка/калитка тонкие, след не шире
/// клетки, а центр может попасть в СОСЕДНЮЮ клетку (между центром `depot01a` (3.66, 22.23)
/// и клеткой решётки (4,26) — почти целый гекс). Тонкий след (решётка depot01a:
/// полутолщина по y = 0.031) не накрывает ни одного центра гекса — потому допуск
/// [`TRACE_SLACK`].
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
        // Фиктивный AABB «центр ± 1.5» покрывает центр и его кольцо целиком
        // (гекс дистанции 1 отстоит центром не дальше ~1.5).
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

/// **Баг владельца #6b: проход алиасинга имён размещения по реестру дверей.**
/// У оригинала реестр проходимости ключеван ИМЕНЕМ РАЗМЕЩЕНИЯ (`sub_532750` сортирует блок
/// по `ManObjName`, употребление ищет сущность по имени размещения — `sub_42D340`), поэтому
/// у `depot01a` (`use=uo_backdoor, usekey=picklock`, клетки решётки несут
/// `ManObjName:griddoor`) дверь вскрыта отмычкой ВСЕГДА. Реестр порта собран из grid-имён —
/// клика по имени размещения не находил клеток, и решётка «не вскрывалась» (run.log:4983).
///
/// Для каждого размещения с полем `use` трассируется его след
/// ([`placement_trace_cells`], та же машина, что у destruct), и найденное множество —
/// ПЕРЕСЕЧЁННОЕ с клетками, уже состоящими в реестре, — регистрируется ДОПОЛНИТЕЛЬНО под
/// именем размещения ([`doors::Doors::alias_cells`]):
///
/// * **пересечение, а не весь след** — алиас только СУЩЕСТВУЮЩИХ клеток: корпус реестра
///   (2060 имён / 8497 клеток волны 4) и запечатка не меняются, новых допусков нет
///   (нефлагированные юбки двойных имён — например (3,26) той же решётки — остаются
///   проходимыми, как их оставило правило волны 4-хвост);
/// * **mllev-имя == grid-имя** (двери `door_02`/`door_08`, ящики) — холостой no-op:
///   пересечение и так лежит под этим именем;
/// * размещение без следа в реестре (банкомат `BMachine`) — тоже no-op: его клеток в
///   реестре нет, алиасить нечего (KDR-76 ветка «флипать нечего» не меняется).
pub(in crate::level::scene) fn alias_placement_names(
    level_doors: &mut doors::Doors,
    grid: &SealedGrid,
    placements: &[crate::level::document::ObjectPlacement],
) {
    let registered: std::collections::BTreeSet<(usize, usize)> = level_doors
        .cells()
        .names()
        .flat_map(|name| level_doors.cells().cells(name).to_vec())
        .collect();
    // Все `use`-размещения уровня, сгруппированные по имени (детали одного имени делят
    // габарит — union следов).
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
            "kdr: {aliased} placement name(s) aliased onto registry cells \
             (sub_532750/42D340, баг 6b)"
        );
    }
}

/// **Шаг 4 захода: высадить отряд из техники** — обход `(0x100, 4, 0x3B0000)`, каждой записи с
/// носителем — слот 5 стратегии экипажа (`sub_5814D0`) и оповещение `7` по шине носителя.
///
/// Состояние отцепления — [`unboard_state`], одна функция с живой высадкой ([`GameScene::
/// unboard_slot5`]). Рассылка оповещения `7` ЗДЕСЬ НЕ ПОВТОРЯЕТСЯ, и это названо: подписчики шины
/// сущности у порта — только озвучка ([`observers::ObserverId::HUMAN_SOUND_STRATEGY`]), а она
/// отвечает на четыре своих кода и код `7` молча пропускает (`GameScene::human_sound_strategy`,
/// `_ => return`); подписка каждого на коды 27/31 наблюдателя-валидатора — долг `N1f`
/// (`docs/backlog.md`), её у порта нет. Журнал рассылок ([`BusDispatch`]) — поле СЦЕНЫ, а сцены
/// на заходе ещё нет.
///
/// Возвращает, сколько бойцов слезло.
pub(in crate::level::scene) fn alight_the_squad_from_carriers(
    entities: &mut registry::Registry<Body>,
) -> usize {
    // Список собирается ДО правок: обход с одновременной правкой чужих полей реестра законен
    // (слоты не сдвигаются), но пары «пассажир → носитель» надёжнее зафиксировать.
    let passengers: Vec<(usize, usize)> = entities
        .walk(
            registry::KIND_PEOPLE,
            u32::from(registry::TEAM_PLAYER_SQUAD),
            registry::ANY_PLACE,
        )
        .filter_map(|(number, entry)| entry.payload().carrier().map(|carrier| (number, carrier)))
        .collect();
    for (passenger, carrier) in &passengers {
        unboard_state(entities, *carrier, *passenger);
    }
    passengers.len()
}

/// **Шаг 5 захода: снос роботов** ≙ `sub_50BA00` — обход ШИРОКИМИ масками `(0x700, 0xFF,
/// 0x3B0000)`, у каждой записи предикат «тех-прототип — робот» (`[ПСК 0x517300: cmp dword ptr
/// [ecx + 0x34], 1]` — колонка `type` строки `tech.txt`), снесённым — шаг итератора. У порта
/// предикат уже снят в строку таблицы при посадке ([`PopulationPlacement::is_robot`]).
///
/// Удаление идёт ВО ВРЕМЯ обхода — тем же механизмом, что и у [`Registry::erase_matching`]: слот
/// обнуляется, соседние не сдвигаются, шаг делается после. Возвращает, сколько снесено.
pub(in crate::level::scene) fn erase_robots(entities: &mut registry::Registry<Body>) -> usize {
    let mut cursor = entities.begin(registry::ANY_KIND, registry::ANY_TEAM, registry::ANY_PLACE);
    let mut erased = 0;
    while let Some(slot) = cursor.slot() {
        let is_robot = entities
            .payload(slot)
            .is_some_and(|body| body.placement.is_robot);
        if is_robot {
            entities.erase(slot);
            erased += 1;
        }
        cursor.step(entities);
    }
    erased
}

/// **Состояние отцепления пассажира от носителя** — общая половина живой высадки
/// ([`GameScene::unboard_slot5`]) и высадки захода ([`alight_the_squad_from_carriers`]).
/// `[ДИЗ 0x5814D0..0x58160D]` слот 5 целиком; каждая половина разобрана у своего вызывающего.
///
/// Шаги: вычесть из экипажа; вернуть опустевшему носителю «ничьё» парой снятия/установки битов
/// (`[ДИЗ 0x5814E6..0x5814FA]`); погасить пассажиру поле «носитель» и вернуть ему бит «сама на
/// карте» (`[ДИЗ 0x581520..0x58152C]` ≙ [`Registry::set_place_in_carrier`]); найти нового
/// водителя обходом, если руль опустел (`[ДИЗ 0x581531..0x58153F]`); снять счётчик бойцов игрока
/// с узла носителя (`[ДИЗ 0x5815DC..0x58160D]`).
///
/// Оповещение `7` — у живого пути, не здесь: см. док [`alight_the_squad_from_carriers`].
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
        // ⛔ Стратегии экипажа нет — слот 5 ПРОПУСКАЕТСЯ ЦЕЛИКОМ: `[ДИЗ 0x515926: mov ecx, [esi +
        // 0x48]; 0x51592b: je 0x515938]`, и за меткой стоит только оповещение `7`. Пассажир
        // «слезает» только рукой слота 5; отцепление от носителя БЕЗ экипажа (носитель уже
        // снесён) у оригинала не происходит вовсе — этим держится и порядок захода: высадка ДО
        // сносов, пока экипаж жив.
        return false;
    };
    let passenger_team = entities
        .entry(passenger)
        .map_or(0, |entry| entry.word().team());
    // `[ДИЗ 0x5814E6..0x5814FA]` — наследование стороны снимается под условием «экипаж опустел».
    if done.carrier_loses_side {
        entities.clear_word_bits(carrier, u32::from(passenger_team));
        entities.set_word_bits(carrier, u32::from(registry::TEAM_CREATED));
    }
    // `[ДИЗ 0x581520..0x58152C]` — пассажир возвращается на карту, поле «носитель» гаснет.
    let Some(body) = entities.payload_mut(passenger) else {
        return false;
    };
    body.carrier = None;
    let word_changed = entities.set_place_in_carrier(passenger, false);
    // `[ДИЗ 0x581531..0x58153F]` — оба условия, и только потом обход за новым водителем.
    let needs_driver = entities
        .payload(carrier)
        .and_then(|body| body.crew.as_ref())
        .is_some_and(crate::logic::carrier::CrewStrategy::needs_a_new_driver);
    if needs_driver {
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
        if let Some(number) = replacement {
            if let Some(crew) = entities
                .payload_mut(carrier)
                .and_then(|body| body.crew.as_mut())
            {
                crew.seat_driver(number);
            }
        }
    }
    // `[ДИЗ 0x5815DC..0x58160D]` — счётчик бойцов игрока на узле носителя, зеркально посадке.
    if passenger_team == registry::TEAM_PLAYER_SQUAD {
        if let Some(body) = entities.payload_mut(carrier) {
            body.player_aboard = body.player_aboard.saturating_sub(1);
        }
    }
    word_changed
}

/// Посадить продукт ОДНОГО прохода расстановки, выдав каждому телу номер сущности.
///
/// `[ДИЗ 0x516E90..0x516F38]` номер выдаёт сам реестр — первый свободный слот начиная с единицы,
/// и освободившийся номер выдаётся заново. Отсюда два следствия, оба несущие: на чистой карте
/// номера идут подряд с единицы (то есть номер тела ровно на один больше его прежнего места в
/// списке), а скриптовая расстановка занимает номера, освобождённые `disappear`, и подряд они уже
/// не идут.
///
/// Проход обходится РЕЕСТРОМ прохода, а не своим списком: у оригинала обе расстановки
/// (`sub_549BC0` и `sub_54B490`) кончаются фабрикой `EntityBuilder`, а та — регистрацией, так что
/// порядок выдачи номеров задаёт именно реестр.
///
/// **`R8`: приехавший отряд НЕ получает новых номеров.** [`PopulationAssembly::preassigned`]
/// называет слоты, которые его тела уже носят в живом реестре запуска; посадка ОБНОВЛЯЕТ запись в
/// её собственном слоте — тело то же, номер тот же, а перепекается ровно то, что принадлежит
/// этой карте: место ([`Body::placement`]) и рендер-кэш ([`Body::drawn`], [`Body::stance_pools`],
/// [`Body::playing`] — часы уровня). У оригинала пересадка тела и вовсе не трогает запись, только
/// место; порт пересобирает кэш потому, что он про ЭТУ карту ([`super::entities`] — почему реестр
/// переживает сцену, а кэш нет). `carrier`/`crew`/[`Body::player_aboard`] обновления не касаются:
/// их у отряда уже нет — высадка из техники идёт ДО сносов ([`level_enter_sweep`], шаг 4).
///
/// Возвращает карту «индекс прохода → окончательный номер слота», по которой конструктор
/// связывает бойцов с телами (`PopulationAssembly::squad_member_bodies`).
///
/// # ⛔ `R4a2b`: рассинхрон индексов прохода — ОТКАЗ, а не тихая потеря
///
/// Четыре входа ниже нумерованы ОДНИМ и тем же индексом прохода, и до `R4a2b` его сверял ровно
/// один из них: размещение бралось через `expect`, а рисуемый индекс, наборы поз и товар при
/// индексе за границей своего списка тихо отвечали `None`. Тело садилось бы невидимым и без
/// наборов поз — тот самый класс «фигурка стоит, а логика идёт», который гейт не видит.
///
/// Поэтому граница проверяется у всех четырёх, а `None` ВНУТРИ списка остаётся законным ответом:
/// у тела действительно может не быть ни фигуры (торговец, несобравшийся скин), ни наборов поз
/// (не человек), ни товара (не торговец). Разница между «в списке лежит `None`» и «списка на этот
/// индекс не хватило» и есть то, что здесь разделяется.
///
/// # Паника
///
/// Индекс прохода за границей любого из четырёх списков, либо размещение уже забрали.
pub(in crate::level::scene) fn seat_bodies(
    entities: &mut registry::Registry<Body>,
    pass: &registry::Registry<usize>,
    mut placements: Vec<Option<PopulationPlacement>>,
    mut stance_pools: Vec<Option<BodyPools>>,
    drawn: &[Option<usize>],
    trader_stock: &mut BTreeMap<usize, Vec<carried::Carried>>,
    preassigned: &BTreeMap<usize, usize>,
) -> BTreeMap<usize, usize> {
    // ⛔ Пустой реестр СЦЕНЫ к моменту посадки — это ЧИСТЫЙ ЗАПУСК или новая игра: тогда `add`
    // отдаёт `1, 2, 3, …`, а проход сложил свой реестр тем же `add` из пустого, так что его
    // слоты — те же `1, 2, 3, …`. Совпадение держит весь блок `R4a1` («номер тела ровно на один
    // больше прежнего места в списке»). На карте, куда приехал отряд, реестр НЕ пуст — отряд уже
    // сидит в своих слотах, — и население занимает первые свободные дырки, как у оригинала;
    // скриптовая расстановка на живой карте — тот же случай.
    let onto_empty_scene = entities.occupied() == 0;
    // Окончательные номера: и пересаженным в свой слот, и newly добавленным.
    let mut seated: BTreeMap<usize, usize> = BTreeMap::new();
    for (slot, entry) in pass.walk(registry::ANY_KIND, registry::ANY_TEAM, registry::ANY_PLACE) {
        let index = *entry.payload();
        // `R4a2`: тело собирается ЦЕЛИКОМ и кладётся в слот одним `add`. Прежние четыре
        // присваивания по номеру исчезли вместе со вторым хозяином, а с ними и оговорка «товар
        // присваивается безусловно, иначе новый жилец донашивал бы прилавок прежнего»: донашивать
        // теперь нечего — слот освобождается вместе со всей нагрузкой.
        // ⛔ `R4a2b`: граница сверяется у ВСЕХ ЧЕТЫРЁХ списков, а не у одного. Тихий `None` от
        // короткого списка дал бы невидимое тело без наборов поз вместо отказа.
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
        // **`R8`: приехавшее тело ОБНОВЛЯЕТ свою запись** — см. док функции. Слово вида и шина
        // ([`Body::bus`], подписки живут с рождения) не трогаются: вид не меняется и у оригинала,
        // а подписчики переживают карту вместе с записью.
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
            body.stance_pools = stance_pools[index].take();
            // Часы уровня у новой карты свои: заказанное движение той карты не играет.
            body.playing = None;
            body.stock = trader_stock.remove(&index);
            seated.insert(index, live_slot);
            continue;
        }
        let mut body = Body {
            // `R4c`: стратегия гибели ставится ТУТ ЖЕ, где вид, — у оригинала обе записи делает
            // одна фабрика (`[ДИЗ 0x514F08]` рядом с регистрацией в реестре).
            death_strategy: spawn_runtime::death_strategy_for(placement.section),
            placement,
            drawn: drawn[index],
            drawn_parked: None,
            stance_pools: stance_pools[index].take(),
            stock: trader_stock.remove(&index),
            // `R4d`: свежепосаженное тело ещё ничего не играет по заказу — его инстанс стоит на
            // строке слепка ([`SNAPSHOT_ACTION`]), и это ровно то, что значит `None`.
            playing: None,
            bus: observers::ObserverBus::new(),
            // `N2`: свежепосаженное тело ни в ком не сидит — `[ДИЗ 0x511710]` конструктор
            // сущности ставит слову бит `0x10000` («сама на карте»), а поле `контекст+0x118`
            // остаётся нулевым до первого `sub_51FAD0`.
            carrier: None,
            // `N2`: стратегия экипажа заводится ЛЕНИВО, первой посадкой — [`Body::crew`].
            crew: None,
            player_aboard: 0,
        };
        // **`N1`: озвучка тела подписывается на шину СВОЕЙ сущности** — `sub_57FC30`,
        // шестнадцать кодов ([`observers::HUMAN_SOUND_STRATEGY_CODES`], там же адрес каждой
        // подписки). Здесь, а не в рассылке: у оригинала это конструктор
        // `StrategyDetail::HumanSoundStrategy`, и подписка случается один раз за жизнь сущности.
        //
        // ⚠️ Только ЛЮДИ. У техники и торговцев этой стратегии нет: `sub_57FC30` заводится в
        // ветке человека, а торговцу разведка нашла отдельный `TraderSoundStrategy`
        // его подписки не разобраны, и
        // придумывать их здесь нельзя.
        //
        // ⛔ `R8`: ветка стоит в ПУТИ ДОБАВЛЕНИЯ. Пересаженное тело шину уже несёт — перевведение
        // подписок означало бы вторую подписку того же наблюдателя на ту же шину.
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
    // `R4a2b`: товар, за которым не пришло тело, — тот же рассинхрон, и проверяется он ЗДЕСЬ, а
    // не у одного из двух вызывающих. До задачи `debug_assert` стоял только на пути загрузки
    // (`GameScene::load`), а скриптовая расстановка (`GameScene::script_spawn`) молча теряла бы
    // прилавок.
    debug_assert!(
        trader_stock.is_empty(),
        "товар остался у тела, которого нет в реестре прохода: {:?}",
        trader_stock.keys().collect::<Vec<_>>()
    );
    seated
}

/// Turns one placed [`Section::Vehicles`] body into a drawable [`PlacedCharacterInstance`],
/// pushing it onto `characters`. `true` when the body was placed, `false` when any step of the
/// join failed (every failure is diagnosed; none is fatal to the level).
///
/// The chain is the original's, from `sub_444980` (see `crate::logic::people`'s module doc for the
/// disassembly this reads off):
///
/// ```text
/// spawn row -> tech.txt[sys_name] -> .skin cell -> species/vehicle.txt["vehicle name"]
///                                              -> ["Skin"]      -> animations/skins/vehicles/*.skin
///                                              -> Stay / Lazy   -> animations/anims/vehicles/*.skel
/// ```
///
/// The `.skin` cell is a KEY, never a filename -- resolving it as a filename picks a real but
/// WRONG model for three shipped identities (`mini_bus`, `armored_vechicle`,
/// `armored_vechicle_2`). What holds that down is
/// `tests/level_character.rs::a_placed_tech_body_draws_the_model_its_species_row_names`, which
/// compares the MESH a placed body was given against both candidate files;
/// `tests/logic_people.rs::tech_skin_is_a_species_key_not_a_skin_basename` only measures the trap
/// in the data (it re-derives the join itself, so it cannot see this function at all -- it stayed
/// green under a mutation that resolved the basename here).
#[allow(clippy::too_many_arguments)]
pub(in crate::level::scene) fn resolve_vehicle_body(
    assets: &Assets,
    units_shader: &ShaderFile,
    people: &PeopleTables,
    placed: &PlacedCharacter,
    kinds: &mut Vec<CharacterKindInput>,
    kind_cache: &mut BTreeMap<String, usize>,
    clip_caches: &mut ClipCaches,
    rng: &mut Lehmer,
    characters: &mut Vec<PlacedCharacterInstance>,
    walk_speed_out: &mut Option<f32>,
    // A3: the live `game.anispeed`, so a vehicle's root-motion speed is measured against the
    // same number a person's is (`load_population`'s own read).
    anispeed: f32,
    diagnostics: &mut BTreeSet<String>,
) -> bool {
    let Some(tech) = people.tech.get(&placed.person) else {
        // Defensive, same reasoning as [`load_population`]'s own `people.people` lookup:
        // `populate` already checked this name against `people.tech` before placing the body.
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
    // M4-review correction: a vehicle drawing no prop is a decision of THIS function, not a shape
    // guaranteed by the data. Every `PlacedCharacter` carries all seven `ITEM_SLOTS` regardless of
    // its section (`logic::spawn_runtime::ITEM_SLOTS`), so a spawn row CAN put an item in a tech
    // body's `hands` -- no shipped one does (measured: all 194 tech bodies across the 31 shipped
    // tables have every slot empty at phase 0), and `tech.txt` has no `hold_type`/`hold_model`
    // wiring for one to be drawn with. So the answer stays `None`, but a modded table that arms a
    // vehicle is now told its items are being ignored instead of being dropped in silence.
    for slot in ignored_vehicle_item_slots(placed) {
        diagnostics.insert(format!(
            "population: tech {:?} (record {}): item slot {slot:?} is not drawn -- a tech.txt body \
             has no prop path (no hold_type/hold_model columns exist for it)",
            tech.sys_name, placed.record
        ));
    }
    // The same root-motion measurement a person's `walk_speed` gets, off this vehicle's own
    // `Walk` pool. `None` when the row's cell resolved nothing -- `armored_bus` and friends still
    // have one, but a row whose `Walk` clip was never shipped simply cannot be routed, which is
    // reported at the move site rather than guessed at here.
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

/// The equipment slots a [`Section::Vehicles`] body carries something in -- i.e. exactly what
/// [`resolve_vehicle_body`]'s `held_kind: None` throws away. Empty on every one of the 194 tech
/// bodies the 31 shipped spawn tables place (measured at phase 0, both passes), which is why this
/// costs nothing on real data and exists only so that a modded table arming a vehicle produces a
/// diagnostic rather than silence.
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

/// Resolves (and caches, by normalized skin path) one [`CharacterKindInput`] for an already-built
/// logical `.SKIN` path. Callers pick the prefix: [`skin_logical_path`] for a `people.txt` body,
/// [`vehicle_skin_logical_path`] for a `tech.txt` one -- the engine keeps those two trees strictly
/// apart (see [`vehicle_skin_logical_path`]'s own doc for the four prefix globals and which
/// loader uses which). Several bodies sharing a skin resolve to the SAME kind index -- see
/// `oracle/KNOWN_DIVERGENCES.md`'s M4.6 entry for why this dedup matters. `None` on any unresolved
/// step (skin bytes missing, `.SKIN` parse/mesh-build failure); every step is diagnosed.
pub(in crate::level::scene) fn resolve_character_kind(
    assets: &Assets,
    units_shader: &ShaderFile,
    skin_logical: &str,
    kinds: &mut Vec<CharacterKindInput>,
    cache: &mut BTreeMap<String, usize>,
    diagnostics: &mut BTreeSet<String>,
) -> Option<usize> {
    let cache_key = skin_logical.to_lowercase();
    if let Some(&index) = cache.get(&cache_key) {
        return Some(index);
    }
    let skin_bytes = match assets.asset_bytes(skin_logical) {
        Ok(bytes) => bytes,
        Err(error) => {
            diagnostics.insert(format!("population: skin {skin_logical:?}: {error}"));
            return None;
        }
    };
    let skin = match Skin::parse(skin_logical, &skin_bytes) {
        Ok(skin) => skin,
        Err(error) => {
            diagnostics.insert(format!("population: skin {skin_logical:?}: {error}"));
            return None;
        }
    };
    let mesh = match SkinMesh::build(&skin) {
        Ok(mesh) => mesh,
        Err(error) => {
            diagnostics.insert(format!("population: skin mesh {skin_logical:?}: {error}"));
            return None;
        }
    };

    let mut materials = Vec::with_capacity(mesh.pieces().len());
    for piece in mesh.pieces() {
        let definition = units_shader.definition(&piece.material);
        let material_state =
            definition.map_or_else(MaterialState::default, ShaderDef::material_state);
        let base = definition.and_then(ShaderDef::base_material);
        let (texture_key, texture) = match base {
            Some(base) => match assets.texture_rgba(&base.texture) {
                Ok(texture) => (base.texture.clone(), texture),
                Err(error) => {
                    diagnostics.insert(format!(
                        "character material {:?}: texture {:?}: {error}",
                        piece.material, base.texture
                    ));
                    (
                        "__kdr_checkerboard__".to_owned(),
                        DecodedTexture::checkerboard(),
                    )
                }
            },
            None => {
                diagnostics.insert(format!(
                    "character material {:?}: no usable base stage in {UNITS_SHADER_PATH}",
                    piece.material
                ));
                (
                    "__kdr_checkerboard__".to_owned(),
                    DecodedTexture::checkerboard(),
                )
            }
        };
        materials.push(CharacterKindMaterialInput {
            texture_key,
            texture,
            blend: material_state.blend,
            alpha_test: material_state.alpha_test,
        });
    }

    let index = kinds.len();
    kinds.push(CharacterKindInput {
        mesh: Arc::new(mesh),
        materials,
    });
    cache.insert(cache_key, index);
    Some(index)
}

/// Every clip pool one placed body needs: the default `Action::Stay` pool and the occasional
/// `Action::Lazy` fidget `crate::logic::idle::dispatch`'s `Stay -> Lazy` roll switches into (
/// `crate::level::skin_pass`'s module doc's "Idle dispatch" section), plus the three a MOVING body
/// plays -- `Walk`/`Turn` (M5.5c) and `Run`.
/// The two caches [`resolve_idle_pools`] and [`resolve_action_pool`] thread through the whole
/// population loop: resolved clip POOLS keyed by `"<species path>\0<class>\0<action>"`, and the
/// individual `Clip`s those pools are made of keyed by normalized clip path (a clip named by
/// several species files, or by two cells of the SAME file, loads once). Bundled into one struct
/// rather than passed as two parameters purely to keep the call sites' arity readable.
///
/// The assembly hands the scene its own caches at the end of a pass
/// ([`GameScene::clip_caches`]), so a live weapon-class change re-resolves the affected pools out
/// of what the load already parsed instead of re-reading the `.SKEL`s from disk.
#[derive(Default)]
pub(in crate::level::scene) struct ClipCaches {
    pub(in crate::level::scene) pools: BTreeMap<String, Arc<[Arc<Clip>]>>,
    pub(in crate::level::scene) clips: BTreeMap<String, Arc<Clip>>,
    /// Parsed `species/*.txt` files, keyed by normalized path. Added when the crouch block
    /// became a second reader of the same file: before this, `resolve_idle_pools` re-read and
    /// re-parsed the whole species file once per PLACED BODY (a 60-body level with 4 species parsed
    /// it 60 times), and asking for a second stance block would simply have doubled that.
    /// `None` records a file that failed to read or parse, so a broken species is diagnosed once
    /// rather than once per body.
    pub(in crate::level::scene) species: BTreeMap<String, Option<Arc<Species>>>,
}

/// Both stance blocks' resolved pools for ONE placed body -- what
/// [`resolve_idle_pools`] hands back now that a body can crouch. `stand` is the
/// `Simple Stand` block (every pool this loader has resolved since M4.9); `crouch` is the `Sit`
/// block, resolved by the identical machinery one stance index over.
///
/// Kept for the whole level (`R4a2`: полем `Body::stance_pools` внутри записи реестра, а не
/// отдельным хранилищем сцены), not consumed at load: a live stance change
/// (`sub_449800`) is exactly "hand the renderer the OTHER one of these two", and re-resolving a
/// species file mid-frame is not something this scene is set up to do.
#[derive(Clone)]
pub(in crate::level::scene) struct BodyPools {
    pub(in crate::level::scene) stand: StancePools,
    /// **`R7`: блок `Guard Stand`** — вторая стоячая поза, которую тело принимает, когда видит
    /// враждебного ([`PopulationPlacement::alert`], `GraphHuman+52`).
    ///
    /// До `R7` этот блок не резолвился вовсе: подрежим никто не писал, и всякое стоящее тело
    /// играло `Simple Stand`. Откат тот же, что у приседа, и по той же причине — блок бывает
    /// пустым у отдельных видов.
    pub(in crate::level::scene) guard: StancePools,
    /// The `Sit` block. Its `stay` is guaranteed non-empty the same way `stand`'s is -- see
    /// [`resolve_stance_pools`]'s own fallback chain, which ends at `stand.stay` for a species whose
    /// whole `Sit` block is blank (`civilian.txt`; measured).
    pub(in crate::level::scene) crouch: StancePools,
}

impl BodyPools {
    /// `R7`: какой из трёх блоков играет тело в этой стойке.
    ///
    /// `[ДИЗ 0x546024..0x546032]` у оригинала выбор такой же трёхсторонний: присед — своя ветка
    /// `sub_545FC0`, а между двумя стоячими решает подрежим `GraphHuman+52`
    /// (`cmp [edi+0x34], 2; setne al; inc eax`).
    pub(in crate::level::scene) fn for_stance(&self, stance: movepoints::Stance) -> &StancePools {
        match stance {
            movepoints::Stance::Crouch => &self.crouch,
            movepoints::Stance::GuardStand => &self.guard,
            movepoints::Stance::SimpleStand => &self.stand,
        }
    }
}

/// Resolves (and caches, by normalized species path + weapon class + action) both stance blocks'
/// five clip pools each for `species_path` (`people.txt`'s `animations` column):
/// `Species::clips(stance, class, Stay)` and `..Lazy)`/`..Walk)`/`..Run)`/`..Turn)` for
/// `Stance::SimpleStand` and for `Stance::Sit`, individually cached by normalized clip path
/// too (a clip referenced by several species files, by two cells of the same file, or by BOTH
/// stance blocks -- which the `Sit` block does constantly -- loads once).
///
/// `class` is the column [`crate::logic::hold::weapon_class_of`] derived from what the body is
/// holding (M4 phase A) -- it used to be hardcoded to [`WeaponClass::Freehands`] here.
///
/// A species whose `Stay` cell is blank in the data (`Species::clips` returns empty -- the module
/// doc's `-` marker) falls back to its OWN `Lazy` pool for `Stay` too (diagnosed, not silent) --
/// see `oracle/KNOWN_DIVERGENCES.md`'s M4.9 entry for why: a body's default action always needs
/// SOMETHING to play, and `Lazy` is the only other pool this cell resolution ever has on hand.
/// `None` only when the species file itself does not resolve, or BOTH of the STANDING block's
/// cells resolve to nothing playable; a clip within either cell that individually fails to load is
/// skipped (diagnosed) rather than discarding the whole pool. A blank `Sit` block is never fatal --
/// it falls back to the standing `Stay` pool ([`resolve_stance_pools`]).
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
    // `R7`: те же пять ячеек, на один блок вбок -- `Guard Stand`. Откат к стоячему `Stay` тот
    // же, что у приседа: блок бывает пустым, и тогда тело в боевой стойке продолжает играть
    // обычный покой, а не молчит.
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
    // The SAME five cells, one stance index over. `stand.stay` is the last-resort fallback
    // for the crouch block's own `stay`, which is why it is resolved first and passed in here.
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

/// Reads (and caches) one `species/*.txt`. Split out of [`resolve_idle_pools`] when a second stance
/// block became a second reader of the same file -- see [`ClipCaches::species`] for what this saves.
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
    let parsed = assets
        .asset_bytes(species_path)
        .map_err(|error| error.to_string())
        .and_then(|bytes| Species::parse(species_path, &bytes).map_err(|error| error.to_string()));
    let parsed = match parsed {
        Ok(species) => Some(Arc::new(species)),
        Err(error) => {
            diagnostics.insert(format!("population: species {species_path:?}: {error}"));
            None
        }
    };
    caches.species.insert(key, parsed.clone());
    parsed
}

/// ONE stance block's five pools ([`StancePools`]), resolved by [`resolve_action_pool`] cell by
/// cell.
///
/// `stay_fallback` is the pool to use when this block's own `Stay` AND `Lazy` cells both resolve
/// nothing -- `None` for the standing block (there is nothing further to fall back to, and an empty
/// result there fails the body outright, M4.9's own rule), `Some(&standing stay)` for the crouch
/// block. **That fallback is a port necessity, not a reproduced behaviour**: `StancePools::stay` is
/// every other action's own fallback and must never be empty, and whole shipped species leave the
/// entire `Sit` block blank (`civilian.txt`, measured) while still being perfectly able to crouch
/// tactically -- the original charges its 7 MP with no clip lookup anywhere in the path
/// (`crate::logic::movepoints::can_crouch`'s own doc). A crouched civilian in this port therefore
/// keeps standing IDLE clips; it does not fail to crouch, and it is not refused the posture.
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
            // Both blank. The standing block has nothing further to try (the caller turns that into
            // a skipped body); the crouch block borrows the standing `stay` -- see this function's
            // own doc for why that is a render fallback and not a tactical one.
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
        // M13 (P1-16): the two rows `ShootActivity` plays. Resolved exactly like the other five and
        // allowed to be empty -- a `Shoot Recoil` cell reading `-` is the shipped data's own answer
        // (`army.txt`'s `Special` column is one), and an empty pool falls back to `Stay` rather than
        // being invented.
        shoot: pool(Action::Shoot, caches, diagnostics),
        shoot_recoil: pool(Action::ShootRecoil, caches, diagnostics),
        // The `Death` row -- action index 7 of the matrix, one of the 17 positional rows
        // the cell tokenizer walks (`sub_446FC0`). Resolved exactly like the other seven and
        // allowed to be EMPTY (the shipped `Suit` block carries a blank `Death` string; nothing
        // ever passes that block's stance mask 8, but the blank cell is the data's own answer).
        // An empty pool is the death body's fallback to `Stay` -- a recorded degradation
        // the original's own `sub_44A000` exits an empty cell
        // playing nothing at all.
        death: pool(Action::Death, caches, diagnostics),
        // Ранения: строки `Hurt` (ст_hurt_f/r/a_01..06) и `Fall` (f_st_fall) — те же 17
        // позиционных строк матрицы. Их заказывает повреждатель (`sub_584D60`: код 4 обычного
        // ранения, 7 — при сумме физ. слотов урона более 40, `damage::hit_reaction`), и именно
        // они делают «фигурку качается» при попадании. Разрешены пустыми — приседные блоки
        // шипнутых видов несут `-`; пустая ячейка fallback'ится в `Stay`, как у Death выше.
        hurt: pool(Action::Hurt, caches, diagnostics),
        fall: pool(Action::Fall, caches, diagnostics),
    }
}

/// Resolves (and caches, by normalized species path + `stance` + `class` + `action`) one
/// `(stance, class, action)` cell's clip pool -- shared by all five of [`resolve_stance_pools`]'s
/// fetches (`Stay`, `Lazy`, `Walk`, `Run`, `Turn`), for both stance blocks. May return an empty
/// pool (the cell reads `-`/blank in the data, or every named clip individually failed to load);
/// the caller decides what an empty result means for that action.
///
/// `class` AND `stance` are both part of the cache key, not just the lookup: the same species file
/// feeds a rifle-carrying body and a bare-handed one on the same level, and a standing body and a
/// crouched one, and none of those pairs may share a pool.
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

/// Both idle pools one placed VEHICLE needs, from its `species/vehicle.txt` row: `Stay`, with the
/// same `Stay`-empty -> `Lazy` fallback [`resolve_idle_pools`] applies to people. A vehicle
/// row has no weapon-class dimension at all (`VehicleAnim`'s own doc), so unlike the bipedal
/// resolver this one takes no [`WeaponClass`] and reads the action columns directly.
///
/// `None` only when neither cell resolves a single playable clip. A clip that individually fails
/// to load is dropped and diagnosed, never fatal to the row -- that is what `sub_447200` does:
/// it splits the cell on `", .;\t"` ([`crate::model::species`]'s `CLIP_CELL_DELIMITERS`, where the
/// splitting half of this now lives), skips any token whose first byte is `-`, loads each
/// remaining one, and increments its clip counter ONLY when the resource handle came back non-null
/// -- stopping at nine loaded clips ([`MAX_CLIPS_PER_CELL`]). So a `.SKEL` the data names but the
/// tree never shipped simply leaves the vehicle with one clip fewer.
///
/// **Corrected in the M4 review:** this paragraph used to describe the original's tokenizer while
/// the port split on `,` alone, ignored the `-` prefix rule (it dropped only a token that WAS `-`)
/// and had no bound at all. All three now match, and the first of them was not cosmetic -- see
/// [`crate::model::species::parse_cell`] for the four shipped cells it was silently mangling.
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
    // A vehicle's `Walk` and `Turn` cells are now resolved. They were deliberately left
    // empty until M9 gave vehicles move points -- with none, nothing could ever route one. A live
    // `r5` run then showed the next link missing: every drone reported "no measurable
    // SimpleStand/Walk root-motion speed" and stood still, because its speed comes from THIS pool.
    //
    // The speed itself is root motion out of the clip, exactly as for a person (recon note
    // `0x44E1C0`: `speed = |p1 - p0| / (endTime - startTime)`, no speed constant exists anywhere in
    // the data) -- so a vehicle needs no new formula, only its own clip. `drone`'s `Walk` cell is
    // `drone_move`; its `Turn` cell is `-`, which resolves to nothing, and that is authored, not a
    // failure: a drone has no turning animation.
    let walk = pool(Action::Walk, &vehicle.walk, caches, diagnostics);
    let turn = pool(Action::Turn, &vehicle.turn, caches, diagnostics);
    // A `vehicle.txt` row has no `Run` column at all -- there is no such cell to resolve.
    let run: Arc<[Arc<Clip>]> = Arc::from(Vec::new());
    // M13 (P1-16): a `vehicle.txt` row DOES carry its own `Shoot`/`Shoot Recoil` columns
    // (`crate::model::species::VehicleAnim`), and `sub_5BBFA0` -- the vehicle half of the shoot
    // visitor -- plays exactly those two rows. Same "may be blank, falls back to Stay" contract as
    // everything else here.
    let shoot = pool(Action::Shoot, &vehicle.shoot, caches, diagnostics);
    let shoot_recoil = pool(
        Action::ShootRecoil,
        &vehicle.shoot_recoil,
        caches,
        diagnostics,
    );
    // A `vehicle.txt` row carries NO `Death` column at all (`VehicleAnim`'s own field
    // list; the bipedal matrix's `Death` row belongs to `GraphHuman`, the only graph whose slot-6
    // death order the death strategy issues). So a vehicle's death pool is empty by construction,
    // and the recorded empty-cell degradation is what a dying vehicle keeps: the renderer resolves
    // the Death order to its standing idle and freezes there.
    let death: Arc<[Arc<Clip>]> = Arc::from(Vec::new());
    // Ранения: `vehicle.txt` колонку `Hurt` НЕСЁТ ([`VehicleAnim`]), но заказ клипа ранения
    // делает повреждатель ЧЕЛОВЕКА (`sub_584D60`), у техники своего пути ранения нет —
    // пулы пусты по построению, как `death` выше.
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

/// How many clips one cell can contribute to a pool. Both of the original's clip-cell loaders
/// (`sub_446FC0` for a bipedal `species/*.txt` cell, `sub_447200` for a `vehicle.txt` action cell)
/// end their tokenizer loop on `while (next != -1 && v4 < 9)`, where `v4` counts only the tokens
/// whose resource handle came back NON-NULL -- so the bound is nine LOADED clips, not nine tokens,
/// and a token that fails to load costs the cell nothing. Read off the decompilation of both
/// functions, not inferred.
///
/// Inert on the shipped corpus (measured: the widest cell anywhere is 8 clips in a bipedal file
/// and 6 in a vehicle row), so this is faithfulness, not behaviour -- but it is the difference
/// between reproducing the original's array bound and hoping no data ever reaches it.
pub(in crate::level::scene) const MAX_CLIPS_PER_CELL: usize = 9;

/// The shared body of [`resolve_action_pool`] and [`resolve_vehicle_idle_pools`]: load every clip
/// `references` names under `logical_path`'s prefix, caching the pool under `cache_key` and each
/// individual clip under its own normalized path (a clip named by two cells, or by a species file
/// and a vehicle row, loads once). A clip that fails to read or parse is diagnosed and skipped --
/// see [`resolve_vehicle_idle_pools`] for the `sub_447200` behaviour this reproduces -- and the
/// pool stops growing at [`MAX_CLIPS_PER_CELL`] successfully loaded clips, exactly where the
/// original's own loop stops.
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
        // `v4 < 9`: the original stops consuming tokens once nine of them have LOADED.
        if clips.len() == MAX_CLIPS_PER_CELL {
            break;
        }
        let clip_logical = logical_path(reference);
        let clip_key = clip_logical.to_lowercase();
        if let Some(existing) = caches.clips.get(&clip_key) {
            clips.push(Arc::clone(existing));
            continue;
        }
        let clip_bytes = match assets.asset_bytes(&clip_logical) {
            Ok(bytes) => bytes,
            Err(error) => {
                diagnostics.insert(format!("population: clip {clip_logical:?}: {error}"));
                continue;
            }
        };
        let skel = match Skel::parse(&clip_logical, &clip_bytes) {
            Ok(skel) => skel,
            Err(error) => {
                diagnostics.insert(format!("population: clip {clip_logical:?}: {error}"));
                continue;
            }
        };
        let clip = Arc::new(Clip::from_skel(skel));
        caches.clips.insert(clip_key, Arc::clone(&clip));
        clips.push(clip);
    }
    let pool: Arc<[Arc<Clip>]> = Arc::from(clips);
    caches.pools.insert(cache_key, Arc::clone(&pool));
    pool
}
