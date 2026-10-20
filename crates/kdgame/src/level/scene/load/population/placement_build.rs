//! Сборка размещений тел (PopulationPlacement) из расстановки и таблиц.

use super::*;

/// Строка расстановки, из которой рисуется тело сейва: имя, раздел, место и курс — его, предметы
/// берутся не из колонок, а из живого склада ([`BodyDrawing::draw_body`] читает склад места).
pub(super) fn placed_from_placement(placement: &PopulationPlacement) -> PlacedCharacter {
    PlacedCharacter {
        person: placement.sys_name.clone(),
        section: placement.section,
        hex: placement.hex,
        position: placement.position,
        facing_degrees: placement.facing_degrees,
        team: placement.team.clone(),
        label: placement.label.clone(),
        zone: placement.spawn_zone.clone(),
        record: placement.record,
        items: Vec::new(),
    }
}

/// Места тел для сцены: `hex`/`team`/`section` и всё, что нужно после закрытия таблиц.
pub(super) fn build_placements(
    placed_bodies: &[PlacedCharacter],
    tables: &PopulationTables,
) -> Vec<PopulationPlacement> {
    // `hex`/`team`/`section` каждого тела снимаются здесь, ДО цикла, потребляющего `placed_bodies`: тело с неразрешившимися skin/species/clip всё равно занимает гекс
    // и годится в кандидаты `GameScene::squad_anchor_hex`, хотя не станет рисуемым [`PlacedCharacterInstance`] (у того нет ни `hex`, ни `team`).
    placed_bodies
        .iter()
        .map(|body| build_placement(body, tables))
        .collect()
}

/// Место одного тела, снятое с его строк таблиц людей и техники, инвентаря и ИИ, плюс запись героя ([`crate::logic::hero_records`]).
/// ≙ ветка `sub_57C2B0(имя) != 0` спавнера `sub_54C000`: герой, чьё прежнее тело ушло из реестра, получает в ПУСТЫЕ группы свои предметы, недостающие импланты, прокачку, опыт и полное здоровье.
/// Порядок оригинала: колонки спавна → предметы записи → очки хода по итоговому снаряжению (`sub_51FCC0(A, sub_5165F0(B))` после вставки), поэтому вес и стартовые очки хода считаются по восстановленному телу.
pub(super) fn build_placement(
    body: &PlacedCharacter,
    tables: &PopulationTables,
) -> PopulationPlacement {
    let role = tables
        .people
        .people
        .get(&body.person)
        .map(|person| person.role);
    let record = crate::logic::hero_records::keeps_record(body.section, role)
        .then(|| crate::logic::hero_records::lookup(&body.person))
        .flatten();
    let Some(record) = record else {
        return build_fresh_placement(body, tables, None);
    };
    let mut inventory = carried::carry(&loadout::equip(
        &tables.item_sets,
        &tables.item_tables,
        body,
    ));
    let placed = record.restore_inventory(&mut inventory);
    // Колонки предметов тела переписываются по итоговому снаряжению: из них считаются вес, очки хода и скафандр.
    let mut restored = body.clone();
    restored.items = crate::logic::death::GROUPS
        .iter()
        .map(|&(group, column)| {
            let names = inventory
                .iter_group(group)
                .filter_map(|(_, item)| item.sys_name().map(str::to_owned))
                .collect();
            (column, names)
        })
        .collect();
    let mut placement = build_fresh_placement(&restored, tables, Some(inventory));
    record.restore_stats(&mut placement);
    eprintln!(
        "kdrport hero record: {} -- restored {placed} item(s), level {:?}",
        body.person,
        placement.experience.map(|experience| experience.level)
    );
    placement
}

/// Свежее место тела по строкам таблиц; `inventory` — уже собранный склад (запись героя), иначе колонки спавна.
pub(super) fn build_fresh_placement(
    body: &PlacedCharacter,
    tables: &PopulationTables,
    inventory: Option<crate::logic::death::Inventory<carried::Carried>>,
) -> PopulationPlacement {
    let PopulationTables {
        people,
        unit_inv,
        item_tables,
        item_sets,
        locale2,
        level_thresholds,
        ai_table,
        ..
    } = tables;
    // Строки тела в обеих таблицах: у человека есть только первая, у техники только вторая, у торговца ни одной.
    let person_row = people.people.get(&body.person);
    let tech_row = people.tech.get(&body.person);
    // `None`, когда `unit_inv.txt` не загрузился или `body.person` — имя из `tech.txt`/торговца, а не `people.txt` (`character_movement`, `PopulationPlacement::movement`).
    // Тело из `tech.txt` получает свой снимок: очки хода прямо из колонки `movepoints` и цена гекса `VehicleMoveStrategy`; путь людей техника обслужить не может.
    let movement = movepoints::vehicle_movement(&body.person, people).or_else(|| {
        unit_inv.as_ref().and_then(|inv| {
            movepoints::character_movement(
                body,
                people,
                item_tables,
                item_sets,
                inv,
                // Живого состояния стойки/походки за ход пока нет — родной дефолт покоя (`PopulationPlacement::movement`).
                movepoints::Stance::SimpleStand,
                movepoints::Gait::Walk,
                // TODO: бонус силы от имплантов/черт не смоделирован (`movepoints::turn_start_mp`: остаётся видимым `0` в точке вызова).
                0,
            )
        })
    });
    // Разрешается ЗДЕСЬ, до литерала структуры: нужно двум полям (`inventory` берёт целиком, `resistances` читает надетое). Таблицы (`item_sets`, `item_tables`) функцию не переживают.
    let inventory =
        inventory.unwrap_or_else(|| carried::carry(&loadout::equip(item_sets, item_tables, body)));
    // Второе слагаемое каждого сопротивления: три геттера складывают два поля (`sub_5166E0`
    // шок, `sub_516480` пламя, `sub_516410` электро — `crate::logic::implants`). ⚠️ ПСК:
    // какие карманы вносят вклад — чтение порта (писатель поля бонусов не найден):
    // `Group::Implants` (колонка `implants`; `anna` на `club_out` несёт `(+ auto_medikit
    // antishocker antishocker antishocker brain_accelarator)`, `oilrill` на `science` три
    // `thermoregulator`) и `Group::Body` (`item_sets.txt` может вложить `implant(...)` в
    // `body`); голова, колени, рюкзак НЕ читаются; `Bonuses::from_worn` отбрасывает всё с
    // `status` не `always`.
    let worn = implants::Bonuses::from_worn(
        inventory
            .iter_group(crate::logic::death::Group::Body)
            .chain(inventory.iter_group(crate::logic::death::Group::Implants))
            .filter_map(|(_slot, item)| item.equipment(item_tables)),
    );
    PopulationPlacement {
        hex: body.hex,
        // `view_bone` из `people.txt`: `PeopleTables` функцию не переживает, а камера «из глаз» нуждается в имени каждый кадр. Пустое имя у `tech.txt` (`TechInfo::view_bone` — `Option`) = «нет кости, остаться на свободной камере»:
        // `sub_4B7C10` отказывает, когда `sub_444E70(mesh, name)` ничего не находит.
        view_bone: person_row
            .map(|person| person.view_bone.clone())
            .or_else(|| tech_row.and_then(|tech| tech.view_bone.clone()))
            .unwrap_or_default(),
        // Кости прицеливания — с той же строки, что `view_bone`; дуло машины — первая кость её строки `vehicle.txt` (`PeopleTables::vehicle_of`: соединение по `skin`).
        shot_bones: person_row
            .map(|person| person.shot_bones.clone())
            .or_else(|| tech_row.map(|tech| tech.shot_bones.clone()))
            .unwrap_or_default(),
        muzzle_bone: tech_row
            .and_then(|tech| people.vehicle_of(tech))
            .map(|vehicle| vehicle.bone_one.clone())
            .unwrap_or_default(),
        is_vehicle: people.tech.contains_key(&body.person),
        tech_weapon: tech_row
            .filter(|tech| tech.is_armed())
            .map(TechInfo::as_weapon),
        // Читается с той же строки `tech.txt`, что `tech_weapon`: `as_weapon` его роняет (`PopulationPlacement::tech_hit_effect`). Не фильтруется `is_armed`: ячейка безоружной строки пуста (замер: все 47).
        tech_hit_effect: tech_row.map_or_else(String::new, |tech| tech.hit_effect.clone()),
        tech_trace_effect: tech_row.map_or_else(String::new, |tech| tech.trace_effect.clone()),
        // Три колонки смерти техники с той же строки `tech.txt`, что `tech_hit_effect` (§5.3/§5.4): таблицы закрываются.
        tech_death_effect: tech_row.map_or_else(String::new, |tech| tech.death_effect.clone()),
        tech_death_damage: tech_row.map_or_else(TechDamage::default, |tech| tech.death_damage),
        tech_death_radius: tech_row.map_or(0.0, |tech| tech.death_radius),
        // Колонка `size` из `tech.txt`, переведённая через собственные несортированные коды размера движка (`PopulationPlacement::footprint_rings`). Человека в `people.tech` нет — остаётся `0`, как у оригинала.
        footprint_rings: tech_row.map_or(0, |tech| tech.size.occupied_rings()),
        // Где тело НАЧАЛО: `hex` двигается при ходьбе, а `CircleCheckPoints` гражданского рисуется вокруг клетки расстановки (`sub_5221F0` снимает позицию при построении один раз).
        spawn_hex: body.hex,
        spawn_facing_degrees: body.facing_degrees,
        team: body.team.clone(),
        section: body.section,
        position: body.position,
        facing_degrees: body.facing_degrees,
        sys_name: body.person.clone(),
        record: body.record,
        // Столбцы `label`/`zone` той же строки расстановки — снимок при загрузке (`PopulationPlacement::label`).
        label: body.label.clone(),
        spawn_zone: body.zone.clone(),
        // Читается здесь, из ещё открытых таблиц: гейт использования нужен после их закрытия (`PopulationPlacement::wisdom`).
        wisdom: person_row.map_or(0, |person| person.wisdom),
        // Второе слагаемое `sub_516C50` — из тех же `worn`-бонусов, что и сопротивления ниже (`PopulationPlacement::wisdom_bonus`).
        wisdom_bonus: worn.wisdom,
        // Остальные каналы `A` оригинала — тот же одноразовый пересчёт при построении тела. СТАРТОВОЕ заполнение живых каналов: писатель установки (`sub_516F50` / `sub_516CD0`, [`GameScene::click_inventory_slot`]) добавляет дельты, повторного чтения инвентаря поверх живых каналов нет.
        accuracy_bonus: worn.accuracy,
        // Долг точности за бег (`H[68]`) при построении всегда пуст: оригинал строит человека с нулевыми очередями восстановления.
        run_accuracy_debt: 0,
        strength_bonus: worn.strength,
        reaction_bonus: worn.reaction,
        regeneration: worn.health,
        sight_bonus: worn.sight as f32,
        // Свежее тело без применённой прокачки: блоки A и B совпадают, восемь сумм [`Self::levelup`] пусты.
        levelup: [0; crate::logic::levelup::TRAIT_COUNT],
        // Колонка `rank` из `people.txt` — читается с выбранного тела: сущности `"player"` у порта нет (`PopulationPlacement::rank`).
        rank: person_row.map_or(0, |person| person.rank),
        // Вес «опасности» боевой темы (`danger_points`): человек и техника читают свою колонку, торговцу (нет ни в people, ни в tech) — 0.
        danger_points: if let Some(person) = person_row {
            person.danger_points
        } else {
            tech_row.map_or(0, |tech| tech.danger_points)
        },
        // Колонка `type`: снимок, потому что таблицы закрываются, а `recompute_alert_stances` спрашивает роль на каждом пересчёте.
        role: person_row.map(|person| person.role),
        // См. `PopulationPlacement::cannot_dismiss`. Тело не из `people.txt` (техника, торговец) остаётся `false` («выгнать можно»), в отряд всё равно не вступает.
        cannot_dismiss: person_row.is_some_and(|person| person.cannot_dismiss),
        // Три колонки `tech.txt`, которые читает взлом. Человека в `people.tech` нет — `false`/`0`/`0`, как нашли бы геттеры оригинала.
        is_robot: tech_row.is_some_and(|tech| hack::is_robot(tech.kind)),
        // Та же колонка, второе её значение — `sub_517340`.
        is_tech: tech_row.is_some_and(|tech| hack::is_tech(tech.kind)),
        intelligence: tech_row.map_or(0, |tech| tech.intelligence),
        experience_for_hack: tech_row.map_or(0, |tech| tech.experience_for_hack),
        // Две колонки носителя (`прототип+0x5C` и `прототип+0x60`), снятые по той же причине. Человек и торговец в `people.tech` не лежат — нули: посадить в них нельзя, вместимость обязана быть СТРОГО больше экипажа.
        carrier_capacity: tech_row.map_or(0, |tech| tech.capacity),
        driver_skill_required: tech_row.map_or(0, |tech| tech.drive),
        // Живой баланс начинает ход полным (`PopulationPlacement::current_mp`); `None` ровно у тел, у которых `movement` — `None`.
        current_mp: movement.as_ref().map(|movement| movement.turn_start_mp),
        // Поля шагов начала хода: `mp_correction` пишет шок (`take_shock`, `sub_514350`), `periodic_damage` писателя не имеет (UNRESOLVED) — оба 0 при загрузке.
        mp_correction: 0,
        stun: Default::default(),
        implant_shock: false,
        implant_fades: Vec::new(),
        periodic_damage: 0,
        movement,
        // Заполняется ниже, когда для тела разрешён `class` (запись `placements[placement_index].walk_speed = ...`). Тело, не дошедшее до неё (техника, торговец, провал skin/species), остаётся без замеренных скоростей,
        // ячеек `Run` и с `can_run = false` — верный ответ для тела без системы походок.
        walk_speed: None,
        run_speed: None,
        crouch_walk_speed: None,
        crouch_run_speed: None,
        run_clips_by_stance: [0, 0],
        gait: movepoints::Gait::Walk,
        // Как ведёт себя свежий `GraphHuman`: walk / stand / Simple (`movepoints::Stance`: `sub_545720` пишет 0/0/2, читатели проверяют `== 1`).
        stance: movepoints::Stance::SimpleStand,
        // Подрежим свежего `GraphHuman` — литеральная `2` из `sub_545720`, «никого не вижу». Настоящее значение придёт последним шагом загрузки, из `GameScene::recompute_alert_stances`.
        alert: false,
        // Читается здесь, из открытых таблиц: `can_crouch`/`can_run` нужны после их закрытия (`PopulationPlacement::wears_scuba`). Техника/торговец брони, которую порт моделирует, не носят.
        wears_scuba: movepoints::wears_scuba(body, item_tables, item_sets),
        // Семь колонок спавна становятся живым инвентарём по слотам здесь и больше нигде — последнее место, где существует `PlacedCharacter::items`.
        inventory,
        // Объект хранилища оригинала обнулён: `+72` = `0` (источник предметов — руки), курсора у стратегии ещё нет.
        fast_access: false,
        fast_access_slot: None,
        fast_access_item: None,
        // Заполняется ниже, в том же цикле людей, что разрешает вид тела: списка видов здесь ещё нет. Тело, не дошедшее до записи (техника, торговец, провал skin), остаётся без пропа — его оно и рисует.
        drawn_prop_kind: None,
        drawn_body_kind: None,
        said_weapon_voices: 0,
        // `label` → `ai.txt` → `subteam` — ЕДИНСТВЕННЫЙ писатель имени подкоманды ≙ `[ПСК
        // 0x5526E0:130..143, ДИЗ 0x5527D4/0x5527DC]`: контекст создаётся из колонки
        // `subteam` `Scripts/Spawn/ai.txt`, `none` и пустая строка контекста НЕ создают,
        // ворот по стороне нет (ветка «стороне игрока — `"player"`» — изобретение порта;
        // ключ стороны `4` во враждебности — литерал `"player"` со стека `sub_5767A0`).
        // {ДАН} у восьми строк `team=player` (`h_house`, `cybercenter` ×3, `prison` ×3,
        // `h_sandbox`) label `some_label` → `ai.txt none`.
        subteam: ai_table
            .get(&body.label)
            .map(|row| row.subteam.as_str())
            .filter(|subteam| *subteam != "none")
            .map_or(String::new(), str::to_owned),
        behaviour: ai_table
            .get(&body.label)
            .map_or(ai_table::Behaviour::None, |row| row.behaviour.clone()),
        morale: match body.section {
            Section::People => person_row.map(|person| person.morale),
            Section::Vehicles | Section::Traders => None,
        },
        panic: panic::PanicSelector::new(),
        // Оба пусты: до первого хода никто не обстрелян и ничего не сказано (нулевые поля узла).
        shot_at_from: None,
        reported_enemy_at: None,
        reported_enemy_reporter: None,
        // У гражданского нет точки маршрута, пока узел её не запросит; никто ещё не обстрелян.
        civilian_point: None,
        civilian_hit: None,
        accuracy: match body.section {
            Section::People => person_row.map(|person| person.accuracy as f32),
            Section::Vehicles | Section::Traders => None,
        },
        // Записанные базы для пересчёта ран (`sub_526BE0` читает запись, не канал) — снимок тем же местом, что сами каналы.
        record_accuracy: person_row.map_or(0, |person| person.accuracy),
        record_dexterity: person_row.map_or(0, |person| person.dexterity),
        // Две метательные характеристики с той же строки и тем же матчем секции (`PopulationPlacement::strength`: что оригинал прибавляет к силе, чего порт не может).
        strength: match body.section {
            Section::People => person_row.map(|person| person.strength),
            Section::Vehicles | Section::Traders => None,
        },
        dexterity: match body.section {
            Section::People => person_row.map(|person| person.dexterity),
            Section::Vehicles | Section::Traders => None,
        },
        reaction: match body.section {
            Section::People => person_row.map(|person| person.reaction),
            Section::Vehicles | Section::Traders => None,
        },
        mechanics: match body.section {
            Section::People => person_row.map(|person| person.mechanics),
            Section::Vehicles | Section::Traders => None,
        },
        // База `people.txt` ПЛЮС бонус надетого: именно это возвращают все три геттера оригинала. Без зажима: у `damage::resisted` его тоже нет, итог выше `100` превращает удар в лечение,
        // и достичь этого могут только импланты (`implants`; `oilrill` даёт `10 + 3*45 = 145` пламени по строке `science.txt`).
        resistances: match body.section {
            Section::People => worn.resistances(
                person_row.map_or(0, |person| person.shock_res),
                person_row.map_or(0, |person| person.electric_res),
                person_row.map_or(0, |person| person.flame_res),
            ),
            // У техники/торговца в `tech.txt` колонок сопротивления нет (замер: заголовка `*_res` нет), надетого порт не моделирует: оба слагаемых нули, сумма `Resistances::default()`.
            Section::Vehicles | Section::Traders => damage::Resistances::default(),
        },
        can_run: false,
        weapon_class: None,
        // Наполняется циклом разовых тел ниже: колонка известна только там, где разрешаются пулы.
        animations: String::new(),
        // Читается с той же строки `people`/`tech`, что `movement`/`character_movement`; `Section::Traders` и неразрешённый `sys_name` дают `None`, как `crate::logic::vision::spectator_for`.
        sight: match body.section {
            Section::People => {
                person_row.map(|person| (person.sight_radius as f32, person.sight_angle as f32))
            }
            Section::Vehicles => {
                tech_row.map(|tech| (tech.sight_radius as f32, tech.sight_angle as f32))
            }
            Section::Traders => None,
        },
        // Тот же матч секции, что у `sight`, по колонке `health` (`PopulationPlacement::health`); свежее тело цело (`Health::full`).
        // Торговец получает [`TRADER_HEALTH`] (решение порта: величины в данных движка нет). Без пула все три пути урона молча отказывали торговцу (гейт `fire_between`, `apply_bullet_arrival`, фильтр жертв `detonate_grenade`): Ctrl-огонь не делал ничего.
        health: match body.section {
            Section::People => person_row.map(|person| health::Health::full(person.health)),
            Section::Vehicles => tech_row.map(|tech| health::Health::full(tech.health)),
            Section::Traders => Some(health::Health::full(TRADER_HEALTH)),
        },
        // Номер в памяти машин ставит посадка бойца или возвращение брошенной машины, не таблица.
        kept_car: None,
        // Опыт/уровень/очки/мораль — только людям; `Experience::at_spawn` повторяет `sub_511DF0` + `{ДИЗ 0x511EF3..0x511F07}` (базовые уровни `base_levelup`, нулевые очки, полная мораль).
        experience: match body.section {
            Section::People => person_row.map(|person| {
                crate::logic::experience::Experience::at_spawn(person, level_thresholds)
            }),
            Section::Vehicles | Section::Traders => None,
        },
        // Цена смерти — колонка `experience` человека либо `expirience_for_kill` техники (`sub_50F7F0` берёт слотом 5/7).
        exp_for_kill: match body.section {
            Section::People => person_row.map_or(0, |person| person.experience),
            Section::Vehicles => tech_row.map_or(0, |tech| tech.experience_for_kill),
            Section::Traders => 0,
        },
        // `fibre` и `levelup_rise` — только людям: штраф морали (`sub_5274C0`) и очки за уровень (`sub_527530`).
        fibre: person_row.map_or(0.0, |person| person.fibre),
        levelup_rise: person_row.map_or(0, |person| person.levelup_rise),
        // Пороги ИИ-позиции — колонки `ai_min_damage`/`ai_min_accuracy` строки человека (`sub_5B23E0(я)`); у не-людей строки нет — умолчания `sub_5193A0`.
        ai_min_damage: person_row.map_or(
            crate::logic::people::AI_MIN_DAMAGE_PERCENT_DEFAULT * 0.01_f32,
            |person| person.ai_min_damage,
        ),
        ai_min_accuracy: person_row
            .map_or(crate::logic::people::AI_MIN_ACCURACY_DEFAULT, |person| {
                person.ai_min_accuracy
            }),
        // Режим, с которого стартует каждое тело (`PopulationPlacement::fire_mode`: поле тела, не сцены).
        fire_mode: accuracy::FireMode::Aimed,
        // Свежее тело цело, `sub_526B50` и так сбрасывает пять слотов при полном здоровье: штраф нулевой по обоим путям.
        stat_penalties: crate::logic::treatment::StatPenalties::default(),
        // Ни одного шага сквозь огонь — счётчик `strategy[+88]` тела.
        fire_steps: 0,
        // Жив.
        corpse: None,
        // На уровне; `disappear(X)` — единственное, что это меняет.
        description: placement_description(people, locale2, body),
        display_name: placement_display_name(people, body),
    }
}

/// Биография тела: оверлей, не таблица.
pub(super) fn placement_description(
    people: &PeopleTables,
    locale2: &crate::data::locale2::Locale2,
    body: &PlacedCharacter,
) -> String {
    // Оверлей, не таблица
    // (см. `locale2`): сначала `people`, затем `tech`; нет ключа — пустая биография
    // (`Locale2::field` без запасного значения). Третьим — торговцы, по тем же {ДИЗ},
    // что у `display_name` ниже: `sub_57D900` кладёт «traders.»+sys+«.description» в те
    // же +28 записи вида ({ДИЗ} 0x57dad1: `push 0x694404` («traders.»), `push 0x6905a4`
    // (».description") → `operator=` на `[esi+0x1c]`).
    let from_people = locale2.field("people", &body.person, "description");
    let from_people = if from_people.is_empty() {
        locale2.field("tech", &body.person, "description")
    } else {
        from_people
    };
    if from_people.is_empty() {
        people
            .traders
            .traders
            .get(&body.person)
            .map(|trader| trader.description.clone())
            .unwrap_or_default()
    } else {
        from_people.to_owned()
    }
}

/// Имя для строки реплики — из локализованных таблиц: `people`, `tech`, торговцы.
pub(super) fn placement_display_name(people: &PeopleTables, body: &PlacedCharacter) -> String {
    // Имя для строки реплики — из локализованных таблиц: `people`, `tech`, торговцы. У
    // оригинала запись вида одна на все три вида тел (`EntityInfo`: +4 sys_name / +16
    // имя / +28 описание; `HumanInfo`/`TraderInfo` — наследники [RTTI]); каждый
    // загрузчик кладёт локализованное имя в +16: people `sub_5193A0` ({ДИЗ} 0x519625:
    // `call 0x5c31a0` → `lea ecx,[ebx+0x10]`), tech `sub_51A610`, traders `sub_57D900`
    // ({ДИЗ} 0x57da97). `sub_52B5B0` = `this+16`; реплика всегда «имя + ": " + текст»
    // ({ДИЗ} 0x550FFD…0x55102A, разделитель 0x692BCC), и для Traders. Без
    // traders-поиска имя пусто у samlee, toru, doshi, toshi, tom, mila, chris, mary,
    // rob (с people/tech не пересекаются).
    people
        .people
        .get(&body.person)
        .map(|person| person.name.clone())
        .or_else(|| people.tech.get(&body.person).map(|tech| tech.name.clone()))
        .or_else(|| {
            people
                .traders
                .traders
                .get(&body.person)
                .map(|trader| trader.name.clone())
        })
        .unwrap_or_default()
}
