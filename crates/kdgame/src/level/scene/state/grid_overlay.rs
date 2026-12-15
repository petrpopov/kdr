use crate::level::scene::*;
use crate::logic::placement::PopulationPlacement;

/// Слои сетки: флаги пометок, предпросмотр пути, кэш слоёв и якорный слой.
pub(in crate::level::scene) struct GridOverlay {
    /// `game.mark_path` (`sub_522910` index 0): маршрут ИДУЩЕГО тела, `path_grid`.
    /// Слой принадлежит одному `PathShowDrv`: включается при создании `MoveActivity` и гаснет вместе с ним.
    /// Дефолт ключа `1` ({ДИЗ} `0x490AC4`: `push 1` / `push 0x6826F8` («game.mark_path») / `call 0x48FC80`).
    pub(in crate::level::scene) marks_path: bool,
    /// `game.mark_wave_front` (index 1): зона досягаемости выбранного тела, `front_grid`.
    /// У `game.mark_exit_zone` и `game.mark_lands` (индексы `2`, `3`) полей нет: `sub_522910` отвечает `1`, не глядя в конфиг.
    pub(in crate::level::scene) marks_wave_front: bool,
    /// ОТЛАДОЧНАЯ ОПЦИЯ ПОРТА, выключена (`-path-preview`, [`GameScene::set_path_preview`]): маршрут до гекса под КУРСОРОМ в `path_grid`.
    /// Оригинал так не делает: слой 0 наполняется из двух мест ({ДИЗ} `0x5C01F8`, `0x5C032D`) и включается/гасится из четырёх
    /// ({ДИЗ} `0x5C0208`, `0x5C0271`, `0x5C033D`, `0x5C0379`), все внутри `PathShowDrv`; обработчика движения мыши в цепочке нет.
    /// Оставлено по решению владельца как полезное при отладке путей. Не ключ [`crate::core::config::SystemConfig`]:
    /// там ровно 56 ключей, что пишет `sub_4908A0`.
    pub(in crate::level::scene) path_preview: bool,
    /// Четыре слоя оверлея, кэш по [`GridOverlayKey`]: без изменений не пересчитывается волна и не перезаливается GPU.
    pub(in crate::level::scene) cache: Option<(GridOverlayKey, GridOverlayLayers)>,
    /// `true`, пока [`GameScene::render`] не отправил текущее содержимое оверлея в [`GpuLevel::set_grid_overlay`].
    /// Явный сигнал «есть новое» на границе сцена ↔ GPU вместо безусловной отправки каждый кадр.
    pub(in crate::level::scene) dirty: bool,
    /// Часть работы [`GameScene::grid_overlay_layers`], зависящая только от якоря ([`AnchoredOverlay`]); `None` до первого вызова или без [`GameScene::overlay_anchor_hex`].
    pub(in crate::level::scene) anchored: Option<AnchoredOverlay>,
}

impl GridOverlay {
    /// Кэш слоёв устарел: сбросить якорный слой и потребовать пересборку (пара `anchored = None; dirty = true`).
    pub(in crate::level::scene) fn invalidate(&mut self) {
        self.anchored = None;
        self.dirty = true;
    }

    /// Тело якоря, если [`Self::anchored`] построен для гекса `hex`: `Some(anchor_index)` (внутри `None`, когда на гексе тела нет), иначе `None` — кэш для другого якоря или пуст, спрашивать занятость придётся заново.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub(in crate::level::scene) fn cached_anchor_index(&self, hex: usize) -> Option<Option<usize>> {
        self.anchored
            .as_ref()
            .filter(|anchored| anchored.anchor == hex)
            .map(|anchored| anchored.anchor_index)
    }

    /// Лимит хода В ГЕКСАХ того, кто стоит на якоре оверлея: `sub_581A90` `MP / mp_per_hex` по ЖИВОМУ балансу ([`crate::logic::movepoints::hex_budget`], он же даёт `0` перегруженному).
    /// Проверка боя — ПЕРВАЯ, до всего про якорь: короткое замыкание `sub_530530` (`sub_5C3800() || cost <= budget + 1`, дизассемблер `0x530550`): вне боя доступны все достижимые гексы — какое бы тело ни было якорем и мог ли порт посчитать настоящий лимит.
    /// Раньше снимок движения спрашивался первым, и вне боя тело со снимком получало `u32::MAX`, а машина/торговец без него — 6-гексовый отладочный фолбэк: два правила там, где у оригинала одно. [`GRID_OVERLAY_DEBUG_MOVE_LIMIT_HEXES`] — фолбэк «настоящее число недоступно», достижим только в бою.
    /// `anchor` — тело якоря ([`GameScene::try_body`] от якорного индекса), `None`, когда якоря нет.
    #[must_use]
    pub(in crate::level::scene) fn budget_hexes(
        anchor: Option<&PopulationPlacement>,
        combat: bool,
    ) -> u32 {
        if !combat {
            return u32::MAX;
        }
        let Some(movement) = anchor.and_then(|placement| placement.movement.as_ref()) else {
            return GRID_OVERLAY_DEBUG_MOVE_LIMIT_HEXES;
        };
        movepoints::hex_budget(
            anchor
                .and_then(|placement| placement.current_mp)
                .unwrap_or(0),
            movement.mp_per_hex,
            movement.overloaded,
        )
    }

    /// [`Self::budget_hexes`] по УЖЕ закэшированному якорю ([`AnchoredOverlay::anchor_index`]) — быстрый путь `GameScene::overlay_anchor_budget_hexes`, когда кэш свежий.
    #[must_use]
    fn anchored_budget_hexes(&self, entities: &registry::Registry<Body>, combat: bool) -> u32 {
        let anchor = self
            .anchored
            .as_ref()
            .and_then(|anchored| anchored.anchor_index)
            .and_then(|index| GameScene::body_of(entities, index));
        Self::budget_hexes(anchor, combat)
    }

    /// Число гексов от якоря до `target` по закэшированному [`PassField`], `None` — кэша нет или поле не достаёт.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub(in crate::level::scene) fn route_hexes(&self, target: usize) -> Option<u32> {
        self.anchored.as_ref()?.field.distance(target)
    }

    /// Четыре слоя оверлея гексов для сетки/отряда/выбора/курсора. `&mut self`: ведёт
    /// [`GridOverlay::anchored`] ([`AnchoredOverlay`]); зовётся без [`GameScene::render`]/`KeyG`. Молча
    /// возвращает пусто, когда показать нечего (нет сетки; никто из отряда не расставлен) —
    /// загрузка уже сообщила (`no population: ...`).
    /// * `path` — МАРШРУТ ИДУЩЕГО ТЕЛА ([`GameScene::moving_route_hexes`]), слой `PathShowDrv`:
    ///   зажигается, когда приказ строит активность ({ДИЗ} `0x5C01F8` заполняет, `0x5C0208`
    ///   включает, оба в `PathShowDrv::ctor` `0x5C0190`), теряет гекс на шаг ({ДИЗ} слот 2
    ///   `0x5C0300`: `0x5C032D` перезаполняет, `0x5C033D` включает), гаснет с концом ходьбы ({ДИЗ}
    ///   dtor `0x5C0271`, слот 1 `0x5C0379`). ⛔ Маршрута до гекса под КУРСОРОМ движок не строит
    ///   вовсе (класс из одного места, `sub_5AD870` под `test bl,0x10`, фабрика кончается
    ///   `MoveActivity::ctor`, обработчика мыши нет). Предпросмотр по наведению — отладочная опция
    ///   [`GridOverlay::path_preview`] (по умолчанию ВЫКЛ): маршрут до [`GameScene::cursor_target_hex`] в зоне,
    ///   иначе до ДАЛЬНЕЙШЕГО достижимого гекса (ничьи — к наименьшему индексу); идущая ходьба
    ///   побеждает;
    /// * `front`/`joint` — [`AnchoredOverlay::front`]/[`AnchoredOverlay::joint`] (цепочка
    ///   `sub_5C1E80` → `sub_55C270` → `sub_55D3B0` → `sub_55A080`, почему кэш по якорю — в доке
    ///   [`AnchoredOverlay`]); `land` — круг высадки выделенного сидящего (`sub_526FB0`), иначе пуст. Волновые запросы получают
    ///   [`World::occupancy_by_hex`]: поставленное тело блокирует флуд.
    ///   Когда `front` перестраивается: подсветка дальности — слой `1` оригинала (`sub_5478C0(1,
    /// …)`), публикуют его ровно две функции: `sub_527060(entity)` (флуд `sub_55C270(…, 0, 3)`,
    ///   `push 1` в `0x5270ee` по байтам; Hex-Rays приписывает его `sub_546870` — артефакт, см.
    ///   [`crate::logic::path::PassField::border`]) — вызывающие `sub_572720`/`sub_572760` (выбор),
    ///   `sub_5731D0`/`sub_573240`/`sub_5732F0` (`Switch2Run`/`Sit`/`Stand`); и `sub_5C1E80` — из
    ///   одного места `sub_5C27D0`, на ветке, отцепившей ЗАВЕРШЁННУЮ активность при пустом списке
    ///   (`if (**this == *this) sub_5C1E80();`). То есть при выборе, смене походки/стойки и когда
    ///   очередь ОПУСТЕЛА (конец ходьбы), не на каждый гекс; во время ходьбы сжимается слой `0` —
    ///   линия ПУТИ (`PathShowDrv` `sub_5C0300` снимает точку на шаг).
    ///   Порт так же: кэш по гексу якоря, сброс — `GameScene::try_select`, `GameScene::set_gait`,
    ///   `GameScene::advance_active_movement` по прибытии, плюс [`GameScene::refresh_combat_mode`] (вне боя
    ///   дальность неограничена); закреплено `tests/logic_movement.rs`
    ///   `the_move_range_zone_is_not_rebuilt_while_the_body_is_still_walking`. Слой `1` публикуют
    ///   ровно две функции — ИЗМЕРЕНО: слот — первый стековый аргумент `sub_5478C0`, все шесть мест
    ///   вызова дизассемблированы (`push <slot>` перед `call sub_546870`):
    /// ```text
    /// sub_5C0190  slot 0 (path)     sub_527060  slot 1 (FRONT)
    /// sub_5C0300  slot 0 (path)     sub_5C1E80  slot 1 (FRONT)
    /// sub_526E50  slot 2 (joint)    sub_526FB0  slot 3 (land)
    /// ```
    /// Это подтверждает, что `PathShowDrv` (`sub_5C0300`) трогает слой `0`, и нумерацию
    /// `SLOT_PATH`/`SLOT_FRONT`/`SLOT_JOINT`/`SLOT_LAND` в `grid_pass`; остальное (КТО зовёт
    /// `sub_527060`, ветка `sub_5C27D0`, снятие точки за шаг) — только Hex-Rays.
    #[must_use]
    pub(in crate::level::scene) fn layers(
        &mut self,
        world: &World,
        inputs: &OverlayInputs,
    ) -> GridOverlayLayers {
        let Some(grid) = world.grid.as_ref() else {
            return GridOverlayLayers::default();
        };
        // ⛔ `path` и `front` — функции курсора и выбора ИГРОКА, а во время хода компьютера текущая форма не игровая, а `HMForm`: `HMForm::on_enter` (`sub_5502B0`) открывает экран `8` тем же открывателем, что отбирает ввод камеры (`sub_522510(0)`), и механизм этих слоёв выключается у источника.
        // Следствие видел живой прогон: когда мир стал просвечивать сквозь наблюдаемый ход врага, предпросмотр маршрута игрока всё ещё гонялся за мышью поверх него.
        // ⚠️ `joint` с ними НЕ гейтится — измерено: слой 2 включается на входе в уровень (`sub_50E610`/`sub_50EC10`) и ни одно из десяти мест вызова `sub_547BB0` его не выключает, зоны выхода горят и на ходу компьютера.
        if !inputs.game_form {
            return GridOverlayLayers {
                joint: GameScene::joint_hexes(grid, &inputs.open_exits),
                ..GridOverlayLayers::default()
            };
        }
        // Слой `PathShowDrv`, построенный ДО гейта якоря намеренно: у оригинала серый маршрут принадлежит АКТИВНОСТИ, а не выбору ({ДИЗ} `recon-path-preview.md` §3 — от выбора зависят только `front` (`sub_527060`/`sub_52C620`) и `land` (`sub_526FB0`/`sub_52C600`)).
        // Тело, идущее дальше со сброшенным выбором, сохраняет маршрут зажжённым, как там, а не теряет его из-за раннего возврата.
        let walking_path: Vec<[f32; 3]> = inputs
            .walking_route
            .iter()
            .filter_map(|&index| grid.hexes.get(index).map(|hex| hex.center))
            .collect();
        let Some(sealed) = world.sealed_grid.as_ref() else {
            return GridOverlayLayers::default();
        };
        // У ВЫДЕЛЕННОГО СИДЯЩЕГО волны нет: `sub_572720` спрашивает носителя (`sub_515EE0`) и вместо волны `sub_527060` зовёт `sub_526FB0` — круг клеток высадки вокруг НОСИТЕЛЯ ([`crate::logic::carrier::drop_cells`], те же клетки, только по которым и проходит клик [`GameScene::alight_at_cursor`]) в слой `3` (`land`).
        let carrier_of = |number: usize| world.entities.payload(number).and_then(Body::carrier);
        if let Some(selected) = world.selected.filter(|&index| carrier_of(index).is_some()) {
            return self.seated_drop_layers(
                world,
                grid,
                sealed,
                selected,
                walking_path,
                &inputs.open_exits,
            );
        }
        let Some(anchor_hex) = inputs.anchor_hex else {
            return GridOverlayLayers {
                // Тот же гейт `sub_522910` index-0, что у полного пути ниже.
                path: if self.marks_path {
                    walking_path
                } else {
                    Vec::new()
                },
                joint: GameScene::joint_hexes(grid, &inputs.open_exits),
                ..GridOverlayLayers::default()
            };
        };

        self.refresh_anchored(world, grid, sealed, anchor_hex, &inputs.open_exits);
        // Без `unwrap` по построению: ветка выше только что поставила значение, если его не было или оно устарело, — здесь всегда `Some`.
        let Some(anchored) = self.anchored.as_ref() else {
            debug_assert!(false, "anchored_overlay must be Some right after being set");
            return GridOverlayLayers::default();
        };

        let path = self.route_preview(anchored, grid, sealed, inputs, walking_path);

        // ≙ `sub_522910` индексы 0 и 1: единственные два слоя, которые конфиг может заглушить; `joint` (2) и `land` (3) форсируются включёнными до чтения конфига.
        // ≙ `sub_585D60` {ПСК 0x585D60}: фронт-слой (зелёная зона досягаемости) оригинал рисует ТОЛЬКО в бою — четвёртая, последняя отрисовка стоит за `v3 = sub_5C3800(); if (v3 == 0 && *(this+2028) != 0)`, то есть «в бою И слой включён». `sub_5C3800() != 0` = ВНЕ боя (`cmp byte [ecx+0x10], al; sete al`, [`CombatMode::current`]);
        // прежний «порт рисует front всегда» расходился с оригиналом именно здесь (флаг считали непрочитанным, он прочитан). Гейт на содержимом, не в пассе: [`GridPass`] остаётся чистым растеризатором, вызывающий просто не отдаёт ему гексы — тот же шов, которым `sub_547BB0` гасит слой у оригинала.
        GridOverlayLayers {
            path: if self.marks_path { path } else { Vec::new() },
            front: if self.marks_wave_front && world.combat.current {
                anchored.front.clone()
            } else {
                Vec::new()
            },
            joint: anchored.joint.clone(),
            land: Vec::new(),
        }
    }

    /// Слои для выделенного СИДЯЩЕГО: `land` — круг клеток высадки вокруг носителя (`sub_526FB0`: `sub_55C0D0`, затем `sub_546870(3, клетки)`).
    fn seated_drop_layers(
        &self,
        world: &World,
        grid: &Grid,
        sealed: &SealedGrid,
        selected: usize,
        walking_path: Vec<[f32; 3]>,
        open_exits: &[u8],
    ) -> GridOverlayLayers {
        let carrier_of = |number: usize| world.entities.payload(number).and_then(Body::carrier);
        let Some(carrier) = carrier_of(selected) else {
            return GridOverlayLayers::default();
        };
        let Some(placement) = GameScene::body_of(&world.entities, carrier) else {
            return GridOverlayLayers::default();
        };
        let occupied: Vec<bool> = world
            .occupancy_by_hex()
            .iter()
            .map(Option::is_some)
            .collect();
        // ≙ `sub_585D60` {ПСК 0x585D60}: слой `3` (`this+6084`) рисуется при своём флаге без проверки боя — в отличие от `front` (`this+2028`, только в бою). Флаг `land` форсирован включённым (`sub_522910` индекс 3), поэтому круг высадки виден и вне боя.
        let land = carrier::drop_cells(sealed, &occupied, placement.hex, placement.footprint_rings)
            .into_iter()
            .filter_map(|index| grid.hexes.get(index).map(|hex| hex.center))
            .collect();
        GridOverlayLayers {
            path: if self.marks_path {
                walking_path
            } else {
                Vec::new()
            },
            front: Vec::new(),
            joint: GameScene::joint_hexes(grid, open_exits),
            land,
        }
    }

    /// Перестраивает кэш подсветки по якорю, когда якорь сдвинулся (или кэша нет).
    fn refresh_anchored(
        &mut self,
        world: &World,
        grid: &Grid,
        sealed: &SealedGrid,
        anchor_hex: usize,
        open_exits: &[u8],
    ) {
        // Кэш устарел, когда якорь СДВИНУЛСЯ, и иначе только когда его явно сбросили — полный набор событий, на которых оригинал перестраивает подсветку, и какие `self.overlay.anchored = None` их воспроизводят, в доке метода. Намеренно НЕ ключуется живым лимитом: так было, и это гоняло весь флуд `PassField::compute` на каждый пройденный гекс
        // ПЛЮС рисовало каждый флуд от УСТАРЕВШЕГО гекса тела (`placement.hex` пишется лишь по прибытии). Замер на `radar`, одна ходьба в 643 тика с вызовом метода на тик: 87.2 мс при ключе по лимиту против 15.1 мс при ключе по одному якорю.
        let stale = match self.anchored.as_ref() {
            None => true,
            Some(cached) => cached.anchor != anchor_hex,
        };
        if stale {
            let occupancy = world.occupancy_by_hex();
            // Машина-якорь: волна по полосе корпуса, свой габарит не блокирует (`sub_55C270` → слот визитора машины `sub_55D4C0`, проверка «жилец — не сам ходящий» 0x55C489).
            let anchor_rings = occupancy
                .get(anchor_hex)
                .copied()
                .flatten()
                .and_then(|index| usize::try_from(index).ok())
                .and_then(|number| GameScene::body_of(&world.entities, number))
                .map_or(0, |placement| placement.footprint_rings);
            let anchor_owner = occupancy.get(anchor_hex).copied().flatten();
            let wave_occupancy: Vec<Option<u32>> = if anchor_rings > 0 {
                occupancy
                    .iter()
                    .map(|&slot| slot.filter(|&id| Some(id) != anchor_owner))
                    .collect()
            } else {
                occupancy.clone()
            };
            let field = PassField::compute_hull(
                sealed,
                anchor_hex,
                anchor_rings,
                occupant_lookup(&wave_occupancy),
            );
            // Какое тело занимает гекс якоря — решается ОДИН раз здесь (переиспользуя `occupancy`, уже построенный для `occupant_lookup`) и кэшируется в `AnchoredOverlay`: настоящий лимит `MP / mp_per_hex` ниже И быстрый путь `GameScene::overlay_anchor_movement` читают одно разрешение, промах кэша платит одно выделение `occupancy_by_hex`, не два-три (`AnchoredOverlay::anchor_index`).
            let anchor_index = occupancy
                .get(anchor_hex)
                .copied()
                .flatten()
                .and_then(|index| usize::try_from(index).ok())
                // Границей номера была длина списка, а у списка с дырами её нет — спрашивается наличие записи.
                .filter(|&number| GameScene::body_of(&world.entities, number).is_some());
            self.anchored = Some(AnchoredOverlay {
                anchor: anchor_hex,
                field,
                front: Vec::new(),
                joint: Vec::new(),
                anchor_index,
            });
            // Читается ПОСЛЕ того, как запись кэша с индексом на месте, чтобы ответил быстрый путь.
            let budget_hexes = self.anchored_budget_hexes(&world.entities, world.combat.current);
            let front = self
                .anchored
                .as_ref()
                .map(|anchored| {
                    anchored
                        .field
                        .border(sealed, budget_hexes, occupant_lookup(&wave_occupancy))
                })
                .unwrap_or_default()
                .into_iter()
                .map(|index| grid.hexes[index].center)
                .collect();
            let joint = GameScene::joint_hexes(grid, open_exits);
            if let Some(anchored) = self.anchored.as_mut() {
                anchored.front = front;
                anchored.joint = joint;
            }
        }
    }

    /// Слой 0: идущая ходьба владеет им целиком; иначе собственный предпросмотр порта по наведению,
    /// когда опция просит.
    fn route_preview(
        &self,
        anchored: &AnchoredOverlay,
        grid: &Grid,
        sealed: &SealedGrid,
        inputs: &OverlayInputs,
        walking_path: Vec<[f32; 3]>,
    ) -> Vec<[f32; 3]> {
        // Идущая ходьба владеет слоем 0 целиком; собственный предпросмотр порта по наведению заполняет его, лишь когда нечего показывать и опция просит ([`GridOverlay::path_preview`]).
        if !walking_path.is_empty() || !self.path_preview {
            walking_path
        } else {
            let cursor_target = inputs
                .cursor_hex
                .filter(|&hex| anchored.field.distance(hex).is_some());
            let target = cursor_target.or_else(|| {
                // Обходится, только если курсор на вопрос ещё не ответил: раньше за это платили безусловно.
                (0..grid.hexes.len())
                    .filter_map(|index| {
                        anchored
                            .field
                            .distance(index)
                            .map(|distance| (distance, index))
                    })
                    .max_by_key(|&(distance, index)| (distance, Reverse(index)))
                    .map(|(_, index)| index)
            });
            target
                .and_then(|target| anchored.field.path_to(sealed, target))
                .unwrap_or_default()
                .into_iter()
                .map(|index| grid.hexes[index].center)
                .collect()
        }
    }
}

#[cfg(test)]
thread_local! {
    static OCCUPANCY_WALKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// На промахе плотная карта и ключ относятся к одной и той же неподвижной сцене.
#[cfg(test)]
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn mover_wave_miss_visits_occupants_once() {
    let mut scene = crate::testkit::load_level("h_house");
    let (body, start) = scene
        .bodies()
        .map(|(i, p)| (i, p.hex))
        .next()
        .expect("тело");
    scene.world.wave_cache = Default::default();
    let sealed = scene.world.sealed_grid.as_ref().unwrap();
    let reference = scene.walker_pass_field(body, sealed, start, &scene.occupancy_for_mover(body));
    OCCUPANCY_WALKS.set(0);
    let wave = scene.mover_wave(body, start).unwrap();
    assert_eq!(*wave, reference);
    assert_eq!(
        OCCUPANCY_WALKS.get(),
        1,
        "повторный обход тел на одном промахе"
    );
    for _ in 0..2 {
        OCCUPANCY_WALKS.set(0);
        let hit = scene.mover_wave(body, start).unwrap();
        assert!(std::sync::Arc::ptr_eq(&wave, &hit));
        assert_eq!(
            OCCUPANCY_WALKS.get(),
            1,
            "проверяем живой ключ, не строим плотную карту"
        );
    }
}

impl World {
    /// Какой номер сущности (если есть) стоит на каждом гексе — источник данных замыкания `occupant` в [`PassField::compute`]/[`PassField::border`]: размещённое тело блокирует волну пути (проведи её в `PassField::compute`, «чтобы тела блокировали путь»). Идентификатор тела у порта — НОМЕР СУЩНОСТИ, приведённый к `u32`: это не «ближайшая замена», а тот номер, что у оригинала лежит внутри сущности (`[ДИЗ 0x516F35: mov [ecx+4], eax]`).
    /// «Вектор не меняется после загрузки» — снятая правда: `disappear` освобождает номер, `spawnz` занимает заново. Уникальность на время ОДНОГО счёта `PassField` уцелела — это всё, чего требует контракт `occupant`: карта строится заново на каждый промах кеша [`GridOverlay::anchored`], мир между постройкой и потреблением не меняется.
    /// Строится раз на промах кеша [`GridOverlay::anchored`] (смена якоря, не каждый вызов — раньше строилась на каждом `grid_overlay_layers`, и каждое движение мыши перевыделяло её; `AnchoredOverlay` описывает ревью-находку): `Vec<Option<u32>>` по сетке — несколько КБ даже на крупнейшей карте (`cybercenter.grid`, 8134 гекса), дорогой была не аллокация, а бесполезный залив `PassField::compute`.
    /// [`Section::Traders`] больше НЕ исключается. Исключение стояло здесь и ещё в двух местах ([`GameScene::update_cursor_pick`], соседний гейт [`GameScene::use_approach_goal`]) и держалось на «торговец не рисуется вовсе»; торговец теперь рисуется как всякое тело (`load_population`), и замер владельца показал, чем исключение было: Сам-Ли стоит на карте, но игрок проходит сквозь него и не может заговорить. Правило, ради которого оно заводилось, уцелело: маршрут, наведение и отрисовка отвечают про одно тело одинаково — раньше их мирило «торговца нет нигде», теперь «он есть везде».
    #[must_use]
    pub(in crate::level::scene) fn occupancy_by_hex(&self) -> Vec<Option<u32>> {
        let Some(grid) = self.grid.as_ref() else {
            return Vec::new();
        };
        let mut occupancy = vec![None; grid.hexes.len()];
        self.for_each_occupied_hex(|hex, index| {
            let Some(slot) = occupancy.get_mut(hex) else {
                return;
            };
            // Первый писатель побеждает на гексе, который как-то делят два тела (инвариант корпуса «не бывает», но паниковать нельзя): любой оккупант всё равно блокирует гекс, а это единственное свойство, которое читает залив `compute`. Два больших транспорта в трёх клетках друг от друга делят кольца клеток — случай обычный, и `sub_55B580` оригинала разрешает его так же, перезаписью.
            if slot.is_none() {
                *slot = Some(index);
            }
        });
        occupancy
    }

    /// Занятые клетки списком пар `(гекс, номер тела)` в порядке обхода — то, из чего [`Self::occupancy_by_hex`] строит карту (первый писатель на гексе побеждает). Короткая (сотни пар на карту в десятки тысяч гексов): кеш волн ИИ сверяет по ней занятость, не строя плотную карту.
    #[must_use]
    pub(in crate::level::scene) fn occupancy_cells(&self) -> Vec<(u32, u32)> {
        let mut cells = Vec::new();
        self.for_each_occupied_hex(|hex, index| {
            if let Ok(hex) = u32::try_from(hex) {
                cells.push((hex, index));
            }
        });
        cells
    }

    /// Обход ВСЕХ пар «клетка — тело», в порядке реестра и габарита; общее для [`Self::occupancy_by_hex`] и [`Self::occupancy_cells`], чтобы карта и сигнатура не разошлись.
    fn for_each_occupied_hex(&self, mut visit: impl FnMut(usize, u32)) {
        #[cfg(test)]
        OCCUPANCY_WALKS.set(OCCUPANCY_WALKS.get() + 1);
        let Some(grid) = self.grid.as_ref() else {
            return;
        };
        // Обход УЗКИЙ — только тела, стоящие на карте сами. `[ДИЗ 0x517367: test byte ptr [esi+0xa], 1]`: покадровая синхронизация (`sub_50FC80` → `sub_517360`) пишет тело в клетку сетки (`sub_547930`) только при бите `0x10000` (`registry::PLACE_ON_MAP`; байт `+0xA` — третий байт слова `+8`, бит 0 = бит 16 слова). Пассажир внутри носителя несёт `0x20000` и клетку НЕ занимает — раньше занимал, потому что обход был широким. Широкий [`GameScene::bodies`] (`ANY_PLACE`) вернул чей-то рефакторинг, и севший в машину боец снова держал прежнюю клетку (`a_passenger_inside_a_carrier_stops_holding_its_own_cell`). Узкий обход — [`GameScene::bodies_on_map`].
        for (index, placement) in self
            .entities
            .walk(
                registry::ANY_KIND,
                registry::ANY_TEAM,
                registry::PLACE_ON_MAP,
            )
            .filter(|(_, entry)| !entry.payload().off_map)
            .map(|(number, entry)| (number, entry.payload().placement()))
        {
            // Труп маршрут не блокирует: оригинал ходит по своим мёртвым, а порт не должен позволить телу, убитому в дверном проёме, запечатать уровень. После обычной смерти запись СНИМАЕТСЯ, вещи роняет [`crate::logic::death::die_over_hex`], труп переезжает в свой дом ([`WorldObjects::corpses`]), так что до обхода мёртвое тело обычно не доходит; проверка не перестраховка: `FeralCarDeathStrategy` отвечает `0` (`{ДИЗ 0x582164: xor al,al}`), и ТАКАЯ сущность после гибели в реестре остаётся — её обход обязан пропустить.
            if placement.is_gone() {
                continue;
            }
            // Самое частое тело — пешее. Не строим одноклеточный Vec на
            // каждого человека даже при попадании в кеш волны.
            if placement.footprint_rings == 0 {
                if grid.coords(placement.hex).is_some() {
                    visit(placement.hex, index as u32);
                }
                continue;
            }
            for hex in GameScene::footprint_hexes(grid, placement) {
                visit(hex, index as u32);
            }
        }
    }
}
