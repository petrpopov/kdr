//! Рисование тел заселения: облик, анимации, предмет в руке, скорости походок (BodyDrawing).

use super::*;

/// Накопитель цикла разрешения видов: списки видов и персонажей, кеши клипов и счётчики пропусков.
pub(super) struct BodyDrawing<'a> {
    pub(super) assets: &'a Assets,
    pub(super) tables: &'a PopulationTables,
    pub(super) anispeed: f32,
    pub(super) kinds: Vec<CharacterKindInput>,
    /// Номер первого вида, который заведёт этот проход: виды уровня уже лежат в [`crate::level::gpu::PreparedLevel::character_kinds`], новые встают за ними. `0` при загрузке.
    pub(super) kind_base: usize,
    /// Ключ `.SKIN` → номер вида в общей нумерации уровня. Скриптовый проход начинает с видов, уже известных уровню ([`ScriptedSpawn::kind_keys`]), и знакомую модель не разбирает второй раз.
    pub(super) kind_cache: BTreeMap<String, usize>,
    /// ПРОП-половина `kind_cache`: только модели, которые называет предмет, чтобы [`GameScene::prop_kind_of`] не ответил скином ТЕЛА с тем же путём.
    pub(super) prop_kinds: BTreeMap<String, usize>,
    pub(super) person_skin_kinds: BTreeMap<String, [Option<usize>; 6]>,
    pub(super) clip_caches: ClipCaches,
    /// Параллельно местам; `None` у тел без разрешённого вида (техника, торговец, провал скина).
    pub(super) stance_pools: Vec<Option<BodyPools>>,
    pub(super) characters: Vec<PlacedCharacterInstance>,
    /// ⛔ `placements[i]` и `characters[i]` — НЕ одно тело: торговцы и сбои резолва пропускают `characters.push`, нумерации расходятся с первого пропуска (`PopulationAssembly::drawn`).
    pub(super) drawn: Vec<Option<usize>>,
    pub(super) tech_skipped: usize,
    pub(super) trader_skipped: usize,
    pub(super) people_skipped: usize,
    /// В какую колонку матрицы видов попало каждое тело — для сводки загрузки.
    pub(super) class_counts: BTreeMap<WeaponClass, usize>,
    pub(super) tech_drawn: usize,
}

impl<'a> BodyDrawing<'a> {
    pub(super) fn new(
        assets: &'a Assets,
        tables: &'a PopulationTables,
        anispeed: f32,
        bodies: usize,
    ) -> Self {
        Self {
            assets,
            tables,
            anispeed,
            kinds: Vec::new(),
            kind_base: 0,
            kind_cache: BTreeMap::new(),
            prop_kinds: BTreeMap::new(),
            person_skin_kinds: BTreeMap::new(),
            clip_caches: ClipCaches {
                pools: BTreeMap::new(),
                clips: BTreeMap::new(),
                species: BTreeMap::new(),
            },
            stance_pools: (0..bodies).map(|_| None).collect(),
            characters: Vec::new(),
            drawn: vec![None; bodies],
            tech_skipped: 0,
            trader_skipped: 0,
            people_skipped: 0,
            class_counts: BTreeMap::new(),
            tech_drawn: 0,
        }
    }

    /// Прогрев кеша запуска параллельно ДО цикла рисования: `.SKIN` (меш и текстуры) всех видов, которые назовут тела, и клипы их видов анимаций. Только заполняет [`Assets::memo`]: нумерация видов, порядок диагностики и броски генератора остаются за [`Self::draw_body`] в главном потоке. Список снят по тем же таблицам, что и сам цикл; лишнее в нём — холостой разбор, недостающее — обычный ленивый разбор позже.
    pub(super) fn prewarm(
        &self,
        placed_bodies: &[PlacedCharacter],
        placements: &[PopulationPlacement],
        trader_table: Option<&crate::logic::trade::TraderTable>,
    ) {
        use rayon::prelude::*;
        let people = &self.tables.people;
        let item_tables = &self.tables.item_tables;
        let mut skins: BTreeSet<String> = BTreeSet::new();
        let mut species: BTreeSet<(String, WeaponClass)> = BTreeSet::new();
        let mut vehicles: BTreeMap<String, (String, &VehicleAnim)> = BTreeMap::new();
        for (index, placed) in placed_bodies.iter().enumerate() {
            let entry = placements.get(index);
            let held = entry.and_then(|entry| GameScene::active_held_item(entry, item_tables));
            let class = held
                .as_ref()
                .and_then(|item| item.class)
                .unwrap_or(hold::EMPTY_HANDS_CLASS);
            if let Some(skin) = held.as_ref().and_then(|item| item.skin_logical.clone()) {
                skins.insert(skin);
            }
            if let Some(entry) = entry {
                for (_slot, item) in entry
                    .inventory
                    .iter_group(crate::logic::death::Group::Everything)
                    .filter(|(_slot, item)| carried::fits_in_hands(item))
                {
                    let (Some(name), Some(kind)) = (item.sys_name(), item.table()) else {
                        continue;
                    };
                    if let Some(skin) =
                        hold::resolve_as(item_tables, name, kind).and_then(|r| r.skin_logical)
                    {
                        skins.insert(skin);
                    }
                }
            }
            match placed.section {
                Section::People => {
                    if let Some(person) = people.people.get(&placed.person) {
                        for row in [
                            &person.skin,
                            &person.suits[0],
                            &person.suits[1],
                            &person.suits[2],
                            &person.suits[3],
                            person.scuba.as_deref().unwrap_or(""),
                        ] {
                            if !row.is_empty() {
                                skins.insert(skin_logical_path(row));
                            }
                        }
                        species.insert((person.animations.clone(), class));
                    }
                }
                Section::Traders => {
                    let info = trader_table
                        .and_then(|table| table.get(&placed.person))
                        .filter(|info| !info.skin.is_empty() && !info.animations.is_empty());
                    if let Some(info) = info {
                        skins.insert(skin_logical_path(&info.skin));
                        species.insert((info.animations.clone(), class));
                    }
                }
                Section::Vehicles => {
                    if let Some(tech) = people.tech.get(&placed.person) {
                        if let Some(vehicle) = people.vehicle_of(tech) {
                            skins.insert(vehicle_skin_logical_path(&vehicle.skin));
                            vehicles
                                .insert(vehicle.name.to_lowercase(), (tech.skin.clone(), vehicle));
                        }
                    }
                }
            }
        }
        let assets = self.assets;
        let units_shader = &self.tables.units_shader;
        let species: Vec<_> = species.into_iter().collect();
        let vehicles: Vec<_> = vehicles.into_values().collect();
        rayon::join(
            || prewarm_character_kinds(assets, units_shader, skins),
            || {
                species.par_iter().for_each(|(path, class)| {
                    // Холостой прогон с пустыми кешами: клипы и файл вида оседают в `Assets::memo`, диагностика выбрасывается.
                    let _ = resolve_idle_pools(
                        assets,
                        path,
                        *class,
                        &mut ClipCaches::default(),
                        &mut BTreeSet::new(),
                    );
                });
                vehicles.par_iter().for_each(|(tech_skin, vehicle)| {
                    let _ = resolve_vehicle_idle_pools(
                        assets,
                        tech_skin,
                        vehicle,
                        &mut ClipCaches::default(),
                        &mut BTreeSet::new(),
                    );
                });
            },
        );
    }

    /// Разрешает вид одного тела и, если всё сошлось, дописывает персонажа; тело, не дошедшее до рисования, пропускается с диагностикой.
    pub(super) fn draw_body(
        &mut self,
        placement_index: usize,
        placed: &PlacedCharacter,
        placements: &mut [PopulationPlacement],
        trader_table: Option<&crate::logic::trade::TraderTable>,
        rng: &mut Lehmer,
        diagnostics: &mut BTreeSet<String>,
    ) {
        let assets = self.assets;
        let units_shader = &self.tables.units_shader;
        match placed.section {
            Section::Vehicles => {
                self.draw_vehicle(placement_index, placed, placements, rng, diagnostics);
                return;
            }
            // Торговец рисуется тем же путём, что и человек: {ДАН} `Scripts/Logic/traders.txt` несёт `skin` и `animations` на каждую из пятнадцати колонок.
            Section::Traders | Section::People => {}
        }
        let Some((body_skin, body_animations)) = self.body_skin_and_animations(
            placement_index,
            placed,
            placements,
            trader_table,
            diagnostics,
        ) else {
            return;
        };
        let Some(kind) = resolve_character_kind(
            assets,
            units_shader,
            &skin_logical_path(&body_skin),
            &mut self.kinds,
            self.kind_base,
            &mut self.kind_cache,
            diagnostics,
        ) else {
            if placed.section == Section::Traders {
                self.trader_skipped += 1;
            } else {
                self.people_skipped += 1;
            }
            return;
        };
        let (held_item, class) = self.resolve_held_item(placement_index, placements, diagnostics);
        let held_kind =
            self.resolve_prop_kinds(placement_index, placements, &held_item, diagnostics);
        let Some(idle_pools) = resolve_idle_pools(
            assets,
            &body_animations,
            class,
            &mut self.clip_caches,
            diagnostics,
        ) else {
            if placed.section == Section::Traders {
                self.trader_skipped += 1;
            } else {
                self.people_skipped += 1;
            }
            return;
        };
        self.record_gait_speeds(
            placement_index,
            placed,
            placements,
            &idle_pools,
            &body_animations,
            class,
            diagnostics,
        );
        self.push_character(
            placement_index,
            placed,
            placements,
            idle_pools,
            kind,
            held_kind,
            rng,
        );
    }

    /// Машина: полная скиновая модель с теми же семью действиями, что у человека, но джойн через `species/vehicle.txt`.
    pub(super) fn draw_vehicle(
        &mut self,
        placement_index: usize,
        placed: &PlacedCharacter,
        placements: &mut [PopulationPlacement],
        rng: &mut Lehmer,
        diagnostics: &mut BTreeSet<String>,
    ) {
        let assets = self.assets;
        let people = &self.tables.people;
        let units_shader = &self.tables.units_shader;
        let anispeed = self.anispeed;
        // Скорость ходьбы техники возвращается отсюда, замеренная по её `Walk` ([`resolve_vehicle_idle_pools`]).
        let mut vehicle_walk_speed = None;
        // Слот, в который ляжет тело при успехе: `resolve_vehicle_body` делает РОВНО один `characters.push`, только на пути `true`.
        let drawn_slot = self.characters.len();
        if resolve_vehicle_body(
            assets,
            units_shader,
            people,
            placed,
            &mut self.kinds,
            self.kind_base,
            &mut self.kind_cache,
            &mut self.clip_caches,
            rng,
            &mut self.characters,
            &mut vehicle_walk_speed,
            anispeed,
            diagnostics,
        ) {
            self.tech_drawn += 1;
            if let Some(slot) = self.drawn.get_mut(placement_index) {
                *slot = Some(drawn_slot);
            }
            if let Some(entry) = placements.get_mut(placement_index) {
                entry.walk_speed = vehicle_walk_speed;
            }
        } else {
            self.tech_skipped += 1;
        }
    }

    /// Откуда модель и виды движений: секция решает ТАБЛИЦУ, дальше путь один; `None` — тело пропущено.
    pub(super) fn body_skin_and_animations(
        &mut self,
        placement_index: usize,
        placed: &PlacedCharacter,
        placements: &[PopulationPlacement],
        trader_table: Option<&crate::logic::trade::TraderTable>,
        diagnostics: &mut BTreeSet<String>,
    ) -> Option<(String, String)> {
        let people = &self.tables.people;
        let item_tables = &self.tables.item_tables;
        Some(match placed.section {
            Section::People => {
                let Some(person) = people.people.get(&placed.person) else {
                    // Защитно: `populate` уже проверил имя по `people.people`, на реальных данных недостижимо; диагностируемый пропуск вместо panic/`.expect` (данные без паник).
                    self.people_skipped += 1;
                    diagnostics.insert(format!(
                        "population: record {}: {:?} vanished from people.txt after placement",
                        placed.record, placed.person
                    ));
                    return None;
                };
                // Скин тела по надетой броне — `{ДИЗ sub_548020}` бит 2 (+0x1C): `sub_520630(&it, 2, 0x10)` = первый предмет ГРУППЫ 2 (Body) класса 16; нет брони → код 1 (`norm`, базовый `skin`),
                // есть → `sub_4714C0(info)` = колонка `suit` брони (`ArmorInfo+0x64`, коды `sub_535750`: norm/suit1..4/scuba). Код → одна из шести строк `HumanInfo` (`sub_5193A0`: skin, Suit1..4, Scuba; порт — `SuitCode::body_skin`).
                // Оригинал пересчитывает при каждой смене брони (`sub_5479D0` → `sub_449430`): порт делает это в рантайме ([`GameScene::take_body_kind_changes`]), поэтому здесь грузятся ВСЕ шесть видов человека, а не только надетый — вид после сборки добавить нельзя.
                let worn_suit = placements.get(placement_index).map_or(
                    crate::logic::people::SuitCode::Norm,
                    |placement| {
                        crate::level::scene::tactical::worn_suit(&placement.inventory, item_tables)
                    },
                );
                let skin =
                    worn_suit.body_skin(&person.skin, &person.suits, person.scuba.as_deref());
                let skin = skin.to_owned();
                let animations = person.animations.clone();
                let rows: [&str; 6] = [
                    &person.skin,
                    &person.suits[0],
                    &person.suits[1],
                    &person.suits[2],
                    &person.suits[3],
                    person.scuba.as_deref().unwrap_or(""),
                ];
                if !self.person_skin_kinds.contains_key(&placed.person) {
                    let assets = self.assets;
                    let units_shader = &self.tables.units_shader;
                    let mut kinds = [None; 6];
                    for (slot, row) in kinds.iter_mut().zip(rows) {
                        // Пустая строка `Suit`/`Scuba` — «модели нет»: {ПСК sub_449430} такой слот текущую модель не заменяет.
                        if row.is_empty() {
                            continue;
                        }
                        *slot = resolve_character_kind(
                            assets,
                            units_shader,
                            &skin_logical_path(row),
                            &mut self.kinds,
                            self.kind_base,
                            &mut self.kind_cache,
                            diagnostics,
                        );
                    }
                    self.person_skin_kinds.insert(placed.person.clone(), kinds);
                }
                (skin, animations)
            }
            Section::Traders => {
                let info = trader_table
                    .as_ref()
                    .and_then(|table| table.get(&placed.person))
                    .filter(|info| !info.skin.is_empty() && !info.animations.is_empty());
                let Some(info) = info else {
                    self.trader_skipped += 1;
                    diagnostics.insert(format!(
                        "population: trader {:?}: traders.txt gives no skin/animations pair",
                        placed.person
                    ));
                    return None;
                };
                (info.skin.clone(), info.animations.clone())
            }
            // Отсечено `match` выше: машина уходит своим путём.
            Section::Vehicles => return None,
        })
    }

    /// `-give` и активный предмет: колонка матрицы видов тела (`class`) и подмена в инвентаре.
    pub(super) fn resolve_held_item(
        &mut self,
        placement_index: usize,
        placements: &mut [PopulationPlacement],
        _diagnostics: &mut BTreeSet<String>,
    ) -> (Option<hold::HeldItem>, WeaponClass) {
        let item_tables = &self.tables.item_tables;
        let give_override = &self.tables.give_override;
        let give_carried = &self.tables.give_carried;
        // `sub_548020`: АКТИВНЫЙ предмет выбирает колонку матрицы видов И проп в руке — оба из
        // ОДНОГО разбора живого инвентаря ([`Self::active_held_item`]; {ДИЗ 0x548098..0x548105}:
        // `sub_516A10(inv, 0x305)`, `sub_449850` ставит класс + имя модели, слот 3 не читается).
        // Колонки спавна не годятся: нанятый на другой карте боец приезжает с пустым
        // `SquadMember::items`, проп шёл бы за инвентарём, а колонка оставалась `Freehands`. Пустые
        // руки (или `hold_type` ничего не выбирает) — `Freehands` (`hold::weapon_class_of`).
        let held_item = placements
            .get(placement_index)
            .and_then(|entry| GameScene::active_held_item(entry, item_tables));
        // `-give`: подменяет разрешённое переопределение тем, что назвали `hands` ЭТОГО тела, но только если тело и так что-то держит (`give_override` побеждает через `.or`, неразрешённое имя — уже диагностировано — откатывается к своему).
        // Тело с пустыми руками остаётся `None`: гражданские/техника/торговцы вне досягаемости флага.
        let substituted = held_item.is_some() && give_override.is_some();
        let held_item = if held_item.is_some() {
            give_override.clone().or(held_item)
        } else {
            held_item
        };
        // Та же подмена в половине, которую читают бои (док функции, «Подмена доходит и до ИНВЕНТАРЯ»): те же тела и условие (`substituted`), охват не шире.
        if substituted {
            if let (Some(item), Some(entry)) =
                (give_carried.as_ref(), placements.get_mut(placement_index))
            {
                // `Group::Hands` — ОДИН слот (`death::GROUP_STARTS`), `insert` сообщает о полной группе, а не растёт: положенное таблицей спавна выносится первым — «подмена» значит ВМЕСТО своего оружия, не рядом.
                entry
                    .inventory
                    .drain_group(crate::logic::death::Group::Hands);
                if let Err(full) = entry
                    .inventory
                    .insert(crate::logic::death::Group::Hands, item.clone())
                {
                    _diagnostics.insert(format!("-give: {full}"));
                }
            }
        }
        let class = held_item
            .as_ref()
            .and_then(|item| item.class)
            .unwrap_or(hold::EMPTY_HANDS_CLASS);
        *self.class_counts.entry(class).or_default() += 1;
        (held_item, class)
    }

    /// Вид предмета в руке и виды всех носимых рукодержимых предметов (проп следует за активным предметом в рантайме).
    pub(super) fn resolve_prop_kinds(
        &mut self,
        placement_index: usize,
        placements: &mut [PopulationPlacement],
        held_item: &Option<hold::HeldItem>,
        diagnostics: &mut BTreeSet<String>,
    ) -> Option<usize> {
        let assets = self.assets;
        let item_tables = &self.tables.item_tables;
        let units_shader = &self.tables.units_shader;
        // Проп — обычный вид персонажа (тот же `.SKIN`-читатель, материалы `units.shader`, дедуп по нормализованному пути): 20 тел с одним оружием делят ОДИН меш/текстуру/индекс-буфер.
        // Проп без разрешившегося скина диагностируется `resolve_character_kind`, тело остаётся безоружным на экране, а не проваливается.
        let held_kind = held_item
            .as_ref()
            .and_then(|item| item.skin_logical.as_deref())
            .and_then(|skin_logical| {
                resolve_character_kind(
                    assets,
                    units_shader,
                    skin_logical,
                    &mut self.kinds,
                    self.kind_base,
                    &mut self.kind_cache,
                    diagnostics,
                )
            });
        // То же разрешение по каждому носимому предмету: проп следует за АКТИВНЫМ предметом в рантайме (`GraphHuman` слот 9 читает `sub_516A10(inv, 0x305)`, не слот 3 — [`LevelData::prop_kinds`]).
        // `.SKIN` стоит держать только для рукодержимых классов: whitelist группы 3 `sub_52D0E0` — ровно то, из чего предмет может быть активным и нарисованным.
        // Карта ключуется МОДЕЛЬЮ на весь уровень: что тело несёт, решает лишь, какие модели загрузятся, а не кто их рисует; ключ по слоту протухал, как только предмет переезжал.
        let carried_props: Vec<(String, crate::logic::items::ItemKind)> = placements
            .get(placement_index)
            .map(|entry| {
                entry
                    .inventory
                    // `Group::Everything` — слот 1 до конца, ВКЛЮЧАЯ руки (слот 3): кольцо их исключает, эта карта не должна (на руки откатывается активный предмет).
                    .iter_group(crate::logic::death::Group::Everything)
                    .filter(|(_slot, item)| carried::fits_in_hands(item))
                    .filter_map(|(_slot, item)| Some((item.sys_name()?.to_owned(), item.table()?)))
                    .collect()
            })
            .unwrap_or_default();
        for (sys_name, kind) in carried_props {
            // `resolve_as`, а не `resolve`: ТАБЛИЦА известна из варианта `Carried`, ничего не угадывается (`hold::resolve` ошибается на `fiery_grenade`); `GameScene::prop_kind_of` делает те же два шага при отрисовке.
            let Some(resolved) = hold::resolve_as(item_tables, &sys_name, kind) else {
                continue;
            };
            let Some(skin_logical) = resolved.skin_logical.as_deref() else {
                continue;
            };
            if let Some(prop_kind) = resolve_character_kind(
                assets,
                units_shader,
                skin_logical,
                &mut self.kinds,
                self.kind_base,
                &mut self.kind_cache,
                diagnostics,
            ) {
                self.prop_kinds
                    .insert(skin_logical.to_lowercase(), prop_kind);
            }
        }
        if let Some(entry) = placements.get_mut(placement_index) {
            // С чем будет построен рендерер: разница в `GameScene::render` меряется от этого, поэтому тело, чей активный предмет — тот, с которым оно появилось, оверрайд не пушит.
            entry.drawn_prop_kind = held_kind;
        }
        held_kind
    }

    /// Скорости четырёх ячеек походки, счётчики клипов бега и `can_run` — обратно в место тела.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn record_gait_speeds(
        &self,
        placement_index: usize,
        placed: &PlacedCharacter,
        placements: &mut [PopulationPlacement],
        idle_pools: &BodyPools,
        body_animations: &str,
        class: WeaponClass,
        diagnostics: &mut BTreeSet<String>,
    ) {
        let anispeed = self.anispeed;
        let item_tables = &self.tables.item_tables;
        let item_sets = &self.tables.item_sets;
        // Замер корневого движения `logic::movement::walking_speed` по ПЕРВОМУ клипу пула `Walk` (`PopulationPlacement::walk_speed`: любой клип пула равноценен, нужно ОДНО детерминированное число).
        // `None` при пустом пуле — диагностируется: тело без замеряемой скорости нельзя отправить по маршруту.
        let walk_speed = match idle_pools.stand.walk.first() {
            Some(clip) => Some(movement::walking_speed(clip, anispeed)),
            None => {
                diagnostics.insert(format!(
                    "population: species {:?}: SimpleStand/{class:?}/Walk cell resolved no clip -- \
                     this body has no measurable walking speed and cannot be sent on a route",
                    body_animations
                ));
                None
            }
        };
        // Скорости трёх других ячеек — так же: `Run` стоя и обе строки в блоке `Sit`. Пустой пул тут НЕ диагностируется: у большинства поставочных ячеек клипа бега нет (166 из 272 ячеек `Sit`/`Run` пусты,
        // у целых видов блок `Sit` пуст — замер), и `can_run`/откат `Stay` приседа превращают это в вето и откат рендера, а не в сбой.
        let measure = |pool: &Arc<[Arc<Clip>]>| {
            pool.first()
                .map(|clip| movement::walking_speed(clip, anispeed))
        };
        let run_speed = measure(&idle_pools.stand.run);
        let crouch_walk_speed = measure(&idle_pools.crouch.walk);
        let crouch_run_speed = measure(&idle_pools.crouch.run);
        // Клип-слагаемое `can_run` — свойство ячейки `(стойка, класс, Run)`: хранятся счётчики обоих блоков стоек, вердикт пересчитывается при смене стойки (`PopulationPlacement::run_clips_by_stance`).
        let run_clips_by_stance = [idle_pools.stand.run.len(), idle_pools.crouch.run.len()];
        // `sub_514A70` по надетой броне, колонке матрицы видов и тому, нашёл ли `Run` СТОЯЧЕГО блока хоть что-то (стоя — потому что с неё тело стартует; `movepoints::can_run`).
        let can_run = movepoints::can_run(
            movepoints::wears_scuba(placed, item_tables, item_sets),
            class,
            run_clips_by_stance[0],
        );
        if let Some(entry) = placements.get_mut(placement_index) {
            entry.walk_speed = walk_speed;
            entry.run_speed = run_speed;
            entry.crouch_walk_speed = crouch_walk_speed;
            entry.crouch_run_speed = crouch_run_speed;
            entry.run_clips_by_stance = run_clips_by_stance;
            entry.can_run = can_run;
            entry.weapon_class = Some(class);
            // Снимок пути `species/*.txt`; единственный читатель — [`GameScene::reread_weapon_class`].
            entry.animations = body_animations.to_owned();
        }
    }

    /// Дописывает персонажа: блок клипов той стойки, в которой тело реально стоит; единственный бросок генератора на тело.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn push_character(
        &mut self,
        placement_index: usize,
        placed: &PlacedCharacter,
        placements: &[PopulationPlacement],
        idle_pools: BodyPools,
        kind: usize,
        held_kind: Option<usize>,
        rng: &mut Lehmer,
    ) {
        if let Some(slot) = self.stance_pools.get_mut(placement_index) {
            *slot = Some(idle_pools.clone());
        }
        let rng_seed = rng.next_below(SEED_DRAW_RANGE);
        if let Some(slot) = self.drawn.get_mut(placement_index) {
            *slot = Some(self.characters.len());
        }
        // Блок клипов той стойки, в которой тело РЕАЛЬНО стоит (выбор `GameScene::set_stance`, `sub_449800`, на загрузке): значимо для приехавшего присевшим бойца, у остальных всё `SimpleStand`.
        // `crouch.stay` непуст гарантированно (`BodyPools::crouch`: пустой блок `Sit` откатывается к стоячему `Stay`).
        let block = if placements
            .get(placement_index)
            .is_some_and(|entry| entry.stance.is_crouching())
        {
            idle_pools.crouch
        } else {
            idle_pools.stand
        };
        self.characters.push(PlacedCharacterInstance {
            kind,
            clip_pool: block.stay,
            lazy_clip_pool: block.lazy,
            walk_clip_pool: block.walk,
            run_clip_pool: block.run,
            turn_clip_pool: block.turn,
            shoot_clip_pool: block.shoot,
            shoot_recoil_clip_pool: block.shoot_recoil,
            hurt_clip_pool: block.hurt,
            fall_clip_pool: block.fall,
            death_clip_pool: block.death,
            position: placed.position,
            facing_degrees: placed.facing_degrees,
            rng_seed,
            held_kind,
        });
    }

    /// Строка сводки загрузки по населению.
    pub(super) fn summary(&self, squad: &Squad, squad_landed: usize) -> String {
        let (tech_drawn, tech_skipped) = (self.tech_drawn, self.tech_skipped);
        let (trader_skipped, people_skipped) = (self.trader_skipped, self.people_skipped);
        // Сколько тел получили проп в руку — единственный видимый без кадра след; считается по ПРИНЯТЫМ телам: тело, чей пул клипов не разрешился после пропа, пропущено целиком и не считается.
        let held_drawn = self
            .characters
            .iter()
            .filter(|character| character.held_kind.is_some())
            .count();

        // В порядке `WeaponClass::ALL` (колонки поставки), потому что `WeaponClass: Ord` следует ему.
        let classes: Vec<String> = self
            .class_counts
            .iter()
            .map(|(class, count)| format!("{class:?}={count}"))
            .collect();
        let summary = format!(
            "{} bodies ({} kinds), {held_drawn} armed, {tech_drawn} tech drawn, \
         {tech_skipped} tech skipped, {trader_skipped} traders skipped, \
         {people_skipped} people skipped, squad={} ({squad_landed} landed), classes[{}]",
            self.characters.len(),
            self.kinds.len(),
            squad.len(),
            classes.join(" "),
        );
        summary
    }
}

/// Фоновый прогрев кеша запуска на время загрузки карты: таблицы заселения и облики людей, торговцев и техники из спавн-таблицы `level_name` (по всем фазам: лишнее — холостой разбор в фоне). Зовётся из рабочего потока параллельно с главным; пишет только в [`Assets::memo`] и кеши текстур, поэтому порядок диагностики и ход генератора не затрагивает. Предметы в руках здесь не угадываются — их прогревает [`BodyDrawing::prewarm`], когда тела уже расставлены.
pub(in crate::level::scene) fn prewarm_level_bodies(assets: &Assets, level_name: &str) {
    let shared = shared_population(assets);
    let (Ok(people), Ok(units_shader)) = (&shared.people, &shared.units_shader) else {
        return;
    };
    let Ok(table) = load_spawn_table(assets, level_name) else {
        return;
    };
    let mut skins: BTreeSet<String> = BTreeSet::new();
    for entry in &table.entries {
        match entry.section {
            Section::People => {
                if let Some(person) = people.people.get(&entry.people) {
                    for row in [
                        &person.skin,
                        &person.suits[0],
                        &person.suits[1],
                        &person.suits[2],
                        &person.suits[3],
                        person.scuba.as_deref().unwrap_or(""),
                    ] {
                        if !row.is_empty() {
                            skins.insert(skin_logical_path(row));
                        }
                    }
                }
            }
            Section::Traders => {
                if let Some(info) = people.traders.get(&entry.people) {
                    if !info.skin.is_empty() {
                        skins.insert(skin_logical_path(&info.skin));
                    }
                }
            }
            Section::Vehicles => {
                if let Some(vehicle) = people
                    .tech
                    .get(&entry.people)
                    .and_then(|tech| people.vehicle_of(tech))
                {
                    skins.insert(vehicle_skin_logical_path(&vehicle.skin));
                }
            }
        }
    }
    prewarm_character_kinds(assets, units_shader, skins);
}
