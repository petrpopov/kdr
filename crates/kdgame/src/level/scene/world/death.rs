//! Мир: гибель тел, трупы, взрыв техники.

use crate::level::scene::*;

impl GameScene {
    /// `killer` — номер сущности нанёсшего смертельный урон; `None` — смерть без владельца
    /// (скриптовый `die(X)`). Нужен для `on_kill` — «сторона ИГРОКА убила X» — `{ДИЗ}`
    /// `sub_5D0020`, `0x5d0197 call 0x516670` читает `*(byte*)(entity+8)`, `0x5d019c cmp eax, 4` —
    /// сторона игрока; `sub_516670` — тот же байт, что [`turn::side_of_team`]
    /// ([`crate::logic::turn_ring`], `PLAYER_SIDE_CODE = 4`). Ранние гейты `0x5d0172` (`sys_id`
    /// убийцы пуст) и `0x5d0191` (убийцы нет в таблице) — два `None`-подобных случая.
    ///
    /// # Это `sub_518BC0`, и кончается оно СНЯТИЕМ ЗАПИСИ
    ///
    /// `{ДИЗ 0x518C04..0x518C63}` — «сущность выбывает»: спрашивает стратегию гибели
    /// ([`crate::logic::death::DeathStrategy`]) и при ненулевом ответе зовёт `sub_51F590` (слот
    /// обнуляется, объект уничтожается), ПОСЛЕДНИМ — после обоих оповещений и стратегии. ⛔ Проверки
    /// «мёртвое ли тело» нет — границу проводит ТРАКТ УРОНА: `{ДИЗ 0x584FB9..0x584FC7}`
    /// `sub_584D60` читает запас здоровья (`call 0x516680; call 0x516340`) и при нуле идёт к `call
    /// 0x518bc0`; так же оба вызывающих порта ([`Self::apply_bullet_arrival`],
    /// [`Self::throw_between`] считают `died` сами). Один из семи вызывающих `sub_518BC0` —
    /// `sub_631170` («убить по системному имени») — заходит БЕЗУСЛОВНО с полным здоровьем: гейт
    /// сломал бы его. ОТСТУПЛЕНИЕ: скриптовой двери нет — `ActVerbKind::Kill` только разбирается
    /// (`logic::pol::parse`, `logic::pol::act::verb_keyword`), `sub_631170` не перенесён; вместо
    /// него [`Self::debug_kill_body`] (здоровье не трогает, как `sub_631170`), живого вызывающего
    /// нет.
    ///
    /// # Что становится видно игроку
    ///
    /// Снятие записи наблюдаемо (читатели — обходы [`Self::bodies`]/[`Self::body_numbers`]): ход,
    /// стрельба, выделение, панель отряда, счёт живых, занятость клетки, видимость, боевой режим,
    /// `on_talk` — труп отсеивал каждый читатель ([`Self::is_gone`]), теперь его в списке нет, как
    /// у оригинала (`{ДИЗ 0x51F5C2}`, обход `sub_513AF0` пропускает пустой слот); выбор мышью и
    /// подсказка ([`Self::update_cursor_pick`]) — труп был кандидатом и заслонял землю, теперь
    /// прозрачен (трассировка `sub_5208F0` — ОБХОДОМ РЕЕСТРА, маска `0x10000`); три разовых пуша
    /// пересборки ([`Self::all_body_transforms`] и двое соседей): труп едет из своего дома —
    /// [`Self::orphaned_corpses`] (у оригинала модель — часть сущности). ⚠️ Панель отряда погибшего
    /// не теряет — не показывала и так ([`Self::squad_panel_order`] отсеивает по
    /// [`Self::is_gone`]); состояние портрета `_dead` (`off_6F2104`) недостижимо; как оригинал
    /// показывает портрет погибшего — не установлено.
    ///
    /// Стратегия смерти (`retire_dead_body`, `HumanDeathStrategy` слот 3 = `sub_582180`): гейты
    /// [`Self::is_dead`] отказывают действиям трупа, здесь снимается то, что на него указывало:
    /// выбор (иначе клик посылал труп ходить), остаток очков хода, идущая ходьба. Порядок
    /// оригинала: `sub_582180` гонит два прохода по инвентарю ([`crate::logic::death`]), потом
    /// ветвление: группа 6 (импланты) уничтожается, группа 8 (слот 1, содержит 6) выпадает в
    /// [`WorldObjects::drops`] ([`crate::logic::death::die_over_hex`] — оба прохода + разброс из
    /// четырёх бросков на предмет).
    /// `torn_apart` — бит `0x200000` (ставит конвейер урона,
    /// [`crate::logic::damage::tears_the_body_apart`]) решает только
    /// [`crate::logic::death::corpse_fate`]: `0x582180` ставит `sub_53DD60` ДО ветвления — лут
    /// выпадает, ветка убирает лишь ТЕЛО (док `death` «ни трупа, ни лута» неточен). ОТСТУПЛЕНИЕ:
    /// [`crate::logic::death::CorpseFate::RemovedFromScene`] записывается, но не рисуется (в
    /// `level/skin_pass.rs` нет скрытия): модель и тень остаются, логика считает тело ушедшим
    /// ([`Self::is_dead`], [`Self::occupancy_by_hex`]) — долг рендера. Номер сущности не убирается
    /// ([`PopulationPlacement::corpse`](crate::logic::placement::PopulationPlacement::corpse)).
    pub(in crate::level::scene) fn retire_dead_body(
        &mut self,
        index: usize,
        torn_apart: bool,
        killer: Option<usize>,
    ) {
        // Смерть — событие `3` шины игры и событие `6` сущности: обёртки `DamageTake` и наблюдатель смерти `EntityTake` (`sub_52FE20`, `sub_52FF50`) смотрят её, пока тело ещё нарисовано на месте.
        if !self.inflight.brawl_presentation_hidden || self.in_squad_word(index) {
            self.note_body_death_for_camera(index);
        }
        self.announce_death(index, killer, torn_apart);
        self.stop_walk_on_death(index);
        // Для строки журнала о гибели техники: имя, слот и число инстансов ДО снятия (после записи уже нет).
        let log_name = self
            .try_body(index)
            .map(|placement| placement.sys_name.clone())
            .unwrap_or_default();
        let log_drawn = self.drawn_body(index);
        let log_figures = self.world.prepared.characters.len();
        let log_position = self.try_body(index).map(|placement| placement.position);
        // {РЕШ YOLO} Номер в памяти машин и строка — до снятия записи.
        let kept_car = self
            .try_body(index)
            .and_then(|placement| placement.kept_car.map(|id| (id, placement.record)));
        // Заимствование по частям: `die_over_hex` нужны инвентарь тела, реестр сцены и генератор,
        // методом на весь `self` их не получить. Кампании блок не касается — ей сказали ВЫШЕ
        // оповещением `3` шины менеджера, где его шлёт `sub_518BC0` (`{ДИЗ 0x518BF9}`). Судьба
        // трупа снимается внутри блока и разбирается СНАРУЖИ (`Self::drawn_body`,
        // `Self::body_pools`, `Self::active_prop_kind` держат `&self` целиком). Вид предмета в руке
        // — ДО блока раздевания: последний момент, когда [`Self::active_prop_kind`] отвечает по
        // складу (у оригинала модель — часть узла показа, `sub_582180` её не трогает — вызова
        // `sub_548020` в диапазоне стратегии нет: труп остаётся с оружием; у порта склад
        // раздевается первым делом, `die_over_hex`).
        let held_kind = self.active_prop_kind(index);
        // Облик — тоже ДО раздевания: по пустому складу он вернулся бы к базовому ([`CorpseDisplay::body_kind`]).
        let body_kind = self.active_body_kind(index);
        // Сейвовая половина трупа — тем же моментом и по той же причине ([`CorpseRemains`]).
        let remains = self.try_body(index).map(CorpseRemains::capture);
        let stripped = self.strip_dead_body(index, torn_apart, held_kind);
        let StrippedBody {
            laid_to_rest,
            entry_erased_by_the_strategy,
            ran_vehicle_strategy,
            keeps_a_figure,
        } = stripped;
        if let Some((fate, position, facing_degrees, crouching, held_kind)) = laid_to_rest {
            self.lay_corpse(
                index,
                fate,
                position,
                facing_degrees,
                crouching,
                held_kind,
                body_kind,
                entry_erased_by_the_strategy,
                remains,
            );
        }
        if ran_vehicle_strategy {
            self.play_vehicle_death(index, killer);
            if let Some((id, record)) = kept_car {
                self.note_kept_car_destroyed(id, record);
            }
        }
        // Оповещение `5` — «выбывание завершено», `{ДИЗ 0x518C1D: push 5}`: ПОСЛЕ стратегии и ПЕРЕД снятием записи (между ними у оригинала ровно `test bl,bl`).
        self.dispatch_entity_event(index, EntityEvent::RETIRED, EventArg::None);
        self.remove_dead_entry(index, entry_erased_by_the_strategy, keeps_a_figure);
        if let (true, Some(position)) = (ran_vehicle_strategy, log_position) {
            self.log_vehicle_removed(index, &log_name, log_drawn, log_figures, position);
        }
        self.overlay.invalidate();
    }

    /// Оповещения о смерти: трасса, шина сущности `6`, реплика, мост кампании, шина менеджера `3`.
    fn announce_death(&mut self, index: usize, killer: Option<usize>, torn_apart: bool) {
        // Телеметрия headless-прогона: тело УМЕРЛО (дублирует шину `SOMEBODY_DIED` в одном словаре с выстрелами и ходьбой).
        self.note_trace(
            "death",
            killer,
            Some(index),
            format!(
                "victim={}",
                self.try_body(index)
                    .map_or("?", |placement| placement.sys_name.as_str())
            ),
        );
        // Три оповещения в порядке `sub_518BC0`: `6` по шине СУЩНОСТИ, `3` по шине МЕНЕДЖЕРА,
        // стратегия гибели, `5` по шине сущности, снятие записи:
        // ```text
        // 0x518bd0  push 6                  ; шина сущности, отправитель -- она сама
        // 0x518bf0  call 0x52b9d0           ; синглтон менеджера сущностей
        // 0x518bf9  push 3 / push 0         ; шина менеджера, отправитель 0, груз {жертва,убийца,0}
        // 0x518c14  call eax                ; слот 3 стратегии гибели
        // 0x518c1d  push 5                  ; шина сущности
        // 0x518c2a  test bl,bl -> 0x51f590  ; снятие записи, если стратегия согласилась
        // ```
        self.dispatch_entity_event(index, EntityEvent::DYING, EventArg::None);
        // ⚠️ Реплика смерти играется ЗДЕСЬ, а не из наблюдателя: какой код событий несёт «death» строки `sounds.txt`, разведка НЕ установила — `HumanSoundStrategy` (`sub_57FC30`) на код `6` не подписан вовсе. Придумать код значило бы выдумать устройство; подписка появится, когда разведка назовёт наблюдателя.
        // {ПСК sub_448B40}: звук состояния тела (`sub_444510`) играется только у НАРИСОВАННОГО (`+585`): умершего в тумане не слышно.
        if !self.fog_hides_body(index) {
            self.play_voice(index, sound::EVENT_DEATH);
        }
        // Оповещение `3` — ДО стратегии (раньше кампания узнавала о смерти после раздевания тела). Сторож «ровно один раз» тот же, что у раздевания ниже (`corpse.is_none()`), снят ДО блока, потому что блок его и взводит.
        if let Some(name) = self
            .try_body(index)
            .map(|placement| placement.sys_name.clone())
        {
            // Мост: деструкция сущности — сигнал 14 словаря TaskDatabase, отдельный от on_dead; снимает наблюдаемого у eliminate.
            crate::logic::pol::runtime::with(&self.level.assets, |campaign| {
                campaign.eliminate_destroy(&name, index);
            });
        }
        if self
            .try_body(index)
            .is_some_and(|placement| placement.corpse.is_none())
        {
            // YOLO «статистика игры»: тем же сторожем «ровно раз на тело» и до раздевания (команда и вид ещё на записи).
            self.record_kill_for_stats(index, killer);
            self.dispatch_manager_event(
                ManagerEvent::SOMEBODY_DIED,
                EventArg::Death {
                    victim: index,
                    killer,
                },
            );
            // Тот же груз `{жертва, убийца, 0}` слышит и `ShootSndPlayer` каждого тела (`sub_5832E0`, case `3`): разорванную на части враждебную жертву, которую наблюдатель ВИДИТ, — «enemy died 2d:»; собственное убийство в состоянии стрельбы — «enemy died 3d:».
            self.shoot_snd_player_hears_a_death(index, killer, torn_apart);
        }
    }

    /// Снимает выбор и финализирует место тела, погибшего посреди ходьбы (тем же хвостом пользуется консольное `unstick` для зависшей ходьбы).
    pub(in crate::level::scene) fn stop_walk_on_death(&mut self, index: usize) {
        if self.world.selected == Some(index) {
            self.world.selected = None;
        }
        if self
            .movement
            .active
            .iter()
            .any(|active| active.index == index)
        {
            // Смерть ПОСРЕДИ ХОДЬБЫ финализирует место ходока тем же хвостом, что прибытие (`advance_active_movement`) и прерывание (`interrupt_walk_at_hex`). Иначе труп и лут едут на протухшую позицию/гекс СТАРТА маршрута:
            // у оригинала узел показа смерть не переносит (`{ДИЗ 0x582210..0x58229E}` — `sub_546990` только читает текущую позицию для пятна крови), а гекс лута считается из той же текущей позиции узла (`{ДИЗ 0x58236F}` — `sub_546900` → `sub_40E9F0`);
            // аналог позиции узла — `active.body.position()`, `sub_40E9F0` — `Grid::world_to_hex`. На многоуровневой карте протухший z кладёт фигуру под приподнятую плиту соседнего уровня — «провалился под землю». Гибнет СВОЯ ходьба тела, не «слот сцены».
            let slot = self
                .movement
                .active
                .iter()
                .position(|active| active.index == index)
                .expect("checked above");
            let active = self.movement.active.remove(slot);
            let final_position = active.body.position();
            let final_facing = active.body.facing();
            let final_hex = self
                .world
                .grid
                .as_ref()
                .and_then(|grid| grid.world_to_hex(final_position.x, final_position.y))
                .or(active.body.reached_hex())
                .or_else(|| self.try_body(index).map(|placement| placement.hex));
            if let Some(placement) = self.try_body_mut(index) {
                placement.position = final_position.to_array();
                if let Some(hex) = final_hex {
                    placement.hex = hex;
                }
            }
            self.set_body_facing(index, final_facing);
            self.outbox.stopped.push(index);
        }
    }

    /// Раздевает тело ровно один раз: лут, судьба трупа, ответ стратегии гибели.
    fn strip_dead_body(
        &mut self,
        index: usize,
        torn_apart: bool,
        held_kind: Option<usize>,
    ) -> StrippedBody {
        let mut laid_to_rest: Option<LaidToRest> = None;
        // Ответ стратегии гибели снимается ВНУТРИ сторожа «раздевается ровно один раз» и разбирается в конце — `{ДИЗ 0x518C16: mov bl, al}`, `{ДИЗ 0x518C28: test bl,bl}`. Второе замечание той же смерти сюда не доходит: у соглашающейся стратегии записи уже нет, у отказавшей сторож закрыт.
        let mut entry_erased_by_the_strategy = false;
        // `N2.4`: отработала ли стратегия гибели ТЕХНИКИ — обход ниже.
        let mut ran_vehicle_strategy = false;
        // Остаётся ли у тела ФИГУРА («мёртвые дроны остаются на карте»): труп-останок (`CorpseState`, человеческая/торговая стратегия) её хранит; уходящее целиком — техника (`sub_5824F0` → `sub_546430`) и разорванные тела (бит `0x200000` → `sub_546430`) — освобождает и слот показа (ветка снятия записи ниже).
        let mut keeps_a_figure = false;
        let Self {
            bus: EventBus {
                death_strategies_run,
                ..
            },
            objects: WorldObjects {
                drops: world_drops, ..
            },
            level: LevelData {
                name: level_name, ..
            },
            world:
                World {
                    entities,
                    rng,
                    grid,
                    ..
                },
            ..
        } = self;
        // `[ДИЗ 0x518C04: mov ecx, [esi + 0x2c]]` — стратегия лежит на самой сущности, берётся из записи, а не из размещения ([`Body::death_strategy`]).
        let strategy = entities.payload(index).map(|body| body.death_strategy);
        if let Some(placement) = Self::body_of_mut(entities, index) {
            if placement.current_mp.is_some() {
                placement.current_mp = Some(0);
            }
            // Раздевается ровно один раз, сколько бы раз что-то ни заметило смерть. ⛔ Тот же сторож взвешивает и оповещение `3` выше: одно условие, прочитанное дважды — A5 (`on_kill`/`on_dead` и `dead(X)`) обязан случиться ровно раз на тело, иначе `strigger` просыпается дважды там, где тракт выстрела замечает смерть повторно.
            if placement.corpse.is_none() {
                // Куда ляжет лут: ЦЕНТР гекса падения (`sub_546900`/`sub_546160` ищут его перед разбросом). Позиция тела — тот же центр у не двигавшегося, а у ходока там, где остановился; оригинал выводит гекс заново в любом случае.
                let hex_centre = grid
                    .as_ref()
                    .and_then(|grid| grid.hexes.get(placement.hex))
                    .map_or(placement.position, |hex| hex.center);
                let (destroyed, dropped) = crate::logic::death::die_over_hex(
                    &mut placement.inventory,
                    world_drops,
                    hex_centre,
                    rng,
                );
                let fate = crate::logic::death::corpse_fate(if torn_apart {
                    crate::logic::death::VANISH_BIT
                } else {
                    0
                });
                placement.corpse = Some(fate);
                // `N1f` тестовый шов: стратегия отработала — независимый признак, по которому проверка отличает «оповещение 3 ушло ДО слота 3» от «после». Считается ЗДЕСЬ, а не у сторожа рассылки: у сторожа то же выражение, и отметка на нём была бы тавтологией.
                *death_strategies_run += 1;
                // `N2.4`: слот 3 `VehicleDeathStrategy` — не только раздевание, но и выбывание ЭКИПАЖА (`sub_5824F0`). Отметка снимается здесь, внутри сторожа, а обход идёт ниже: он зовёт `Self::retire_dead_body` рекурсивно, а сцена сейчас разобрана на поля.
                ran_vehicle_strategy =
                    strategy == Some(crate::logic::death::DeathStrategy::Vehicle);
                // Ответ слота 3 — `mov bl, al` `{ДИЗ 0x518C16}`; слот 3 и есть эта работа: `sub_582180` роняет вещи, ставит трупу позу и последней инструкцией отвечает `1` `{ДИЗ 0x5823BB}`.
                entry_erased_by_the_strategy = strategy
                    .is_some_and(crate::logic::death::DeathStrategy::erases_the_registry_entry);
                // Остаётся ли ФИГУРА: только у трупа-останка — судьба `CorpseState` без техники. Разорванные тела (`RemovedFromScene`) дома не получают и показ не хранят (`{ДИЗ 0x582399..0x5823B9}` зовёт `sub_546430`), техника — тем более.
                keeps_a_figure =
                    !ran_vehicle_strategy && fate == crate::logic::death::CorpseFate::CorpseState;
                // Техника в дом трупов НЕ кладётся: `VehicleDeathStrategy` (`sub_5824F0`) освобождает слот показа (`sub_546430`) — «тело исчезает полностью, останков НЕТ»; труп-останок оставляет только человеческая стратегия (`sub_582180`, её «вторая половина» — [`Self::lay_corpse`]).
                // Иначе [`Self::orphaned_corpses`] вечно кормила бы рендер фигурой машины («уничтоженные дроны остаются на карте»). Судьба на размещении (`placement.corpse`) и сторож «раздевается ровно один раз» не тронуты: стратегия отработала, вещи выпали.
                if !ran_vehicle_strategy {
                    laid_to_rest = Some((
                        fate,
                        placement.position,
                        placement.facing_degrees,
                        placement.stance.is_crouching(),
                        held_kind,
                    ));
                }
                eprintln!(
                    "kdrport level {level_name}: body {index} ({}) died on hex {}: {} implants \
                     destroyed, {} items dropped, fate {fate:?}",
                    placement.sys_name,
                    placement.hex,
                    destroyed.len(),
                    dropped.len(),
                );
            }
        }
        StrippedBody {
            laid_to_rest,
            entry_erased_by_the_strategy,
            ran_vehicle_strategy,
            keeps_a_figure,
        }
    }

    /// Смерть техники: эффект, выбывание экипажа, урон по площади.
    fn play_vehicle_death(&mut self, index: usize, killer: Option<usize>) {
        // §5: `VehicleDeathStrategy` (`sub_5824F0`) после экипажа играет эффект смерти и — отдельным путём (`sub_585100`, бит `0x20`) — проводит урон по площади. Данные снимаются ДО [`Self::retire_crew_of`]: он зовёт [`Self::retire_dead_body`] рекурсивно, и пассажир-техника может тронуть поля носителя раньше нас.
        let vehicle_death = self.try_body(index).map(|placement| {
            (
                placement.tech_death_effect.clone(),
                placement.tech_death_damage,
                placement.tech_death_radius,
                placement.position,
            )
        });
        self.retire_crew_of(index, killer);
        if let Some((death_effect, death_damage, death_radius, position)) = vehicle_death {
            // 1. Эффект: `sub_546990(entity, &pos)` + `sub_546EA0(v22, pos, pos)` — «посадка на землю» ([`Self::play_explosion_effect`]), масштаб `1071225242 = 1.8f` ([`effects::VEHICLE_DEATH_PLAY_ARG`], как и `1.7` наземной перегрузки, порт не воспроизводит — назначение числа не установлено).
            //    Тело уже исчезает: `sub_546430` освобождает слот показа, останков НЕТ.
            let hidden = self.inflight.brawl_presentation_hidden
                && !self.brawl_blast_reaches_squad(position, death_radius);
            self.with_brawl_presentation(hidden, |scene| {
                if effects::playable(&death_effect) {
                    scene.play_explosion_effect(&death_effect, position);
                }
                // 2. Урон по площади — настоящий взрыв (`sub_585100` → `ParadiseExpMan` → `sub_430BD0`) через blast-механику порта; убийца тот же. Цепь конечна: взрыв смерти соседа-техники проходит через тот же сторож «раздевается ровно один раз», раздетое тело повторный взрыв не играет.
                scene.deliver_vehicle_death_blast(death_damage, death_radius, position, killer);
            });
        }
    }

    /// Снятие записи, если стратегия гибели согласилась; слот показа и номер освобождаются.
    fn remove_dead_entry(
        &mut self,
        index: usize,
        entry_erased_by_the_strategy: bool,
        keeps_a_figure: bool,
    ) {
        // Здесь запись УХОДИТ. `{ДИЗ 0x518C28..0x518C63}` `test bl,bl; je выход`, иначе `mov ecx, 0x70F648; call 0x51F590` — обнуление слота плюс удаляющий деструктор. Стоит ПОСЛЕДНИМ: оба оповещения (коды 3 и 5) и стратегия отработали раньше.
        // ⛔ Хвост снятия наглядную часть НЕ снимает — отличие пути смерти от прочих удалений: `{ДИЗ 0x518C5B..0x518C63}` между `push dword [esi+0x1c]` и `call 0x51f590` нет ни одной инструкции, тогда как `sub_50B960` и `sub_5C6960` зовут там `sub_546430`.
        // Кто освобождает слот показа, решает КАЖДАЯ СТРАТЕГИЯ: `sub_582180` — только при бите `0x200000` (`{ДИЗ 0x582399..0x5823B9}`), `sub_5824F0` — всегда; труп-останок человека узел хранит. Поэтому [`Self::undraw_bodies`] зовётся ровно для «показа не остаётся».
        if entry_erased_by_the_strategy {
            // `N2`: сначала слезть с носителя: после `erase` спросить сторону уходящего не у кого, а носитель остался бы с мёртвым водителем и завышенным экипажем.
            self.leave_any_carrier(index);
            if !keeps_a_figure {
                // ≙ `sub_546430`: слот показа освобождается ДО стирания записи — рисуемый индекс лежит в записи.
                self.undraw_bodies(&[index]);
            }
            // Удаляющий деструктор `HumanEntity` (`sub_512CB0`) пишет запись героя и на этом пути ([`crate::logic::hero_records`]).
            if let Some(placement) = self.try_body(index) {
                crate::logic::hero_records::remember(placement);
            }
            self.world.entities.erase(index);
            // ⛔ Через ту же дверь, что исчезновение: всё, что сцена держит С КЛЮЧОМ-НОМЕРОМ, снимается вместе со слотом. Номер выдаётся заново ПЕРВЫМ СВОБОДНЫМ (`{ДИЗ 0x516EB7..0x516ECC}`), без этого мёртвый номер утащил бы новому жильцу память ИИ, бойца отряда и открытую торговлю ([`Self::forget_body_number`]).
            self.forget_body_number(index);
        }
    }
    /// ≙ `sub_5824F0`: погибла машина — выбывает весь экипаж:
    /// ```text
    /// 0x5825c3  push 0x20000 / push 0xff / push 0x100  ; ⚠️ третья маска РОВНО 0x20000
    /// 0x582614  call 0x515ee0            ; чей носитель...
    /// 0x58262d  call 0x59c750            ; ...по НОМЕРУ (с обеих сторон)
    /// 0x58263b  cmp  esi, eax / jne
    /// 0x58264c  call 0x518bc0            ; ...тот и уходит путём выбывания
    /// ```
    /// ⛔ `sub_518BC0` — это [`Self::retire_dead_body`] целиком (оповещения `6`, `3`, стратегия
    /// гибели, `5`, снятие записи); пассажир — человек, стратегия соглашается всегда. ⚠️ Список
    /// собирается ДО обхода: `retire_dead_body` снимает записи, обход оригинала это переживает
    /// (итератор — указатель в массив с дырами, [`registry::Registry`]), у порта заимствующий
    /// адаптер снятие из-под себя не выразит; отбор тот же и в том же порядке.
    pub(in crate::level::scene) fn retire_crew_of(
        &mut self,
        carrier: usize,
        killer: Option<usize>,
    ) {
        let crew: Vec<usize> = self
            .world
            .entities
            .walk(
                registry::KIND_PEOPLE,
                registry::ANY_TEAM,
                registry::PLACE_IN_CARRIER,
            )
            .filter(|(_, entry)| entry.payload().carrier() == Some(carrier))
            .map(|(number, _)| number)
            .collect();
        for passenger in crew {
            self.retire_dead_body(passenger, false, killer);
        }
    }

    /// §5.4 ≙ `sub_585100` (слот 1 `EntityDamagerImp`) при бите `0x20`: урон по площади при гибели техники — «настоящий взрыв» `sub_430BD0`, проведённый blast-механикой порта ([`crate::logic::blast::deliver`], как у гранаты в [`Self::throw_between`]).
    /// Пара `(death_damage, death_radius)` — из снапшотов `tech.txt` ([`PopulationPlacement::tech_death_damage`](crate::logic::placement::PopulationPlacement::tech_death_damage)/[`PopulationPlacement::tech_death_radius`](crate::logic::placement::PopulationPlacement::tech_death_radius)); нулевой урон или радиус — нечего проводить. Убийца — тот же, кто убил машину.
    pub(in crate::level::scene) fn deliver_vehicle_death_blast(
        &mut self,
        damage: TechDamage,
        radius: f32,
        point: [f32; 3],
        killer: Option<usize>,
    ) {
        let code = damage.damage_type.code().unwrap_or(0);
        if damage.amount <= 0 || radius <= 0.0 || code == 0 {
            return;
        }
        let blast = crate::logic::explosion::Blast {
            point,
            radius,
            damage: [(code, damage.amount as f32), (0, 0.0), (0, 0.0)],
        };
        let Some(inv) = self.level.unit_inv else {
            eprintln!(
                "kdrport level {}: no unit_inv.txt, vehicle death blast is silent",
                self.level.name
            );
            return;
        };
        // Те же кандидаты, что у гранаты: каждое живое тело с пулом ОЗ.
        let targets: Vec<crate::logic::blast::BlastTarget> = self
            .bodies()
            .filter(|&(index, placement)| !self.is_gone(index) && placement.health.is_some())
            .map(|(index, placement)| crate::logic::blast::BlastTarget {
                id: index as u32,
                position: placement.position,
                resistances: placement.resistances,
                health: placement.health.unwrap_or_else(|| health::Health::full(0)),
                vehicle: placement.is_vehicle,
                // Ящик позы, как у взрыва гранаты/снаряда ([`Self::detonate_blast`]).
                volume: self.bullet_posed_box(index),
            })
            .collect();
        let mut hits = crate::logic::blast::deliver(&blast, &inv, &targets);
        // Режим «бога» ([`Self::god_floor`]): взрыв погибшей машины защищённых не убивает.
        for hit in &mut hits {
            if self.god_floor(hit.id as usize, &mut hit.health_after) {
                hit.died = false;
                hit.torn_apart = false;
            }
        }
        eprintln!(
            "kdrport level {}: vehicle death blast at {point:?}: r {radius}, dmg {damage:?}, \
             {} bodies caught",
            self.level.name,
            hits.len(),
        );
        for hit in hits {
            let index = hit.id as usize;
            let before = self
                .try_body(index)
                .and_then(|body| body.health)
                .map_or(0, |health| health.current);
            if let Some(body) = self.try_body_mut(index) {
                let delta = hit.health_after.current - before;
                body.stat_penalties
                    .after_health_change(delta, hit.health_after);
                body.health = Some(hit.health_after);
            }
            // Живые каналы той же парой (`sub_526BE0`).
            let delta = hit.health_after.current - before;
            self.wound_channels_after_health_change(index, delta, hit.health_after);
            eprintln!(
                "kdrport level {}:   death blast hit body {index}: {:.2} units out, falloff {:.4}, \
                 hp {before} -> {}{}",
                self.level.name,
                hit.distance,
                hit.falloff,
                hit.health_after.current,
                if hit.died { ", DEAD" } else { "" },
            );
            self.apply_stun(index, hit.shock, hit.electric, hit.died);
            self.announce_damage_pairs(index, &hit.reported);
            if hit.died {
                // Та же проводка, что у гранатного взрыва: убитый уходит полным путём смерти, его `death_effect`/`death_damage` (если он техника) сработают из его `retire_dead_body`.
                // Взрыв погибшей машины ни в кого не целил: каждый, кого он убил, — случайная жертва (YOLO, [`CombatInFlight::strike_aim`]).
                let outer_aim = self.inflight.strike_aim.replace(None);
                self.retire_dead_body(index, hit.torn_apart, killer);
                self.inflight.strike_aim = outer_aim;
            }
        }
        self.overlay.invalidate();
    }

    /// Труп в его дом — вторая половина `sub_582180`, следом за выпадением вещей. ⛔ Судьба «ни
    /// трупа, ни показа» дома НЕ получает: `{ДИЗ 0x582399..0x5823B9}` при бите `0x200000` смерть
    /// зовёт `sub_546430(наглядная)` и освобождает место (класть нечего); вещи выпадают всё равно —
    /// оба обхода склада ДО проверки бита (`{ДИЗ 0x5822C6..0x58238B}` против `0x582399`). Техника
    /// не доходит: `VehicleDeathStrategy` (`sub_5824F0`) освобождает слот сама (`sub_546430`).
    /// Состав показа — [`CorpseDisplay`]. `held_kind` приезжает СНАРУЖИ, захваченный ДО раздевания
    /// (у оригинала модель в руке — часть узла, `sub_548020` в `sub_582180..0x5823CE` не зовётся; у
    /// порта склад к этому месту пуст, [`Self::active_prop_kind`] не ответит): вид снимается в
    /// [`Self::retire_dead_body`]. Труп получает ещё и ДВИЖЕНИЕ: `{ДИЗ 0x5823B0..0x5823B9}`
    /// стратегия последним делом играет движение №3 — `Death`; без этого погибший НА ХОДУ продолжал
    /// перебирать ногами (пуш `Action::Stay` от [`Self::take_stopped_movement_action`] терялся —
    /// запись снята, номер → рисуемое тело даёт `None`); рендеру говорится ЗДЕСЬ ЖЕ. Клип смерти —
    /// ОДИН раз: `{ДИЗ 0x44A000}` `sub_44A000` берёт `rand() % счёт` по клипам
    /// `[стойка][Death][класс оружия]`, вариант на сущности `+0x160` (`{ДИЗ 0x44A107..0x44A10E}`),
    /// пересборки позу не трогают; у порта вариант катает инстанс, поэтому номер выбирает ЛОГИКА
    /// (генератор сцены) и хранит дом ([`CorpseDisplay::death_clip`]) — пуш и пересборки едут с
    /// ОДНИМ номером. Колонка ячейки — класс оружия В РУКАХ УБИТОГО (`hold_type` → маска → младший
    /// бит, `sub_547A50`/`0x449850`), лежит в пулах ([`Self::body_pools`]); пустая ячейка — `None`
    /// (`sub_44A000` ничего не играет; у порта «Stay и застыть»).
    #[allow(clippy::too_many_arguments)] // восемь — это состав показа трупа, по одному на пуш
    pub(in crate::level::scene) fn lay_corpse(
        &mut self,
        index: usize,
        fate: crate::logic::death::CorpseFate,
        position: [f32; 3],
        facing_degrees: f32,
        crouching: bool,
        held_kind: Option<usize>,
        body_kind: Option<usize>,
        orphaned: bool,
        remains: Option<CorpseRemains>,
    ) {
        if fate == crate::logic::death::CorpseFate::RemovedFromScene {
            return;
        }
        // Декаль смерти ≙ `sub_546CC0`: обе ЧЕЛОВЕЧЕСКИЕ стратегии гибели (`sub_582180` и торговая `sub_5823E0`) играют систему `hit_blood_spot` ([`effects::HIT_BLOOD_SPOT`], «большое пятно крови») в позиции тела — «посадкой на землю» `sub_49CE60`, декаль-слой (31) на посадочной z + 0.1.
        // Гейт — ключ `blood` из `unit_inv.txt` ([`crate::logic::unit_inv::UnitInv::blood`], поставочный `1`): выключенный флаг — пятна не играются. `RemovedFromScene` (бит `0x200000`, тело разорвано) сюда не доходит; порядок «пятно vs слот показа» у оригинала не дочитан — ОТСТУПЛЕНИЕ.
        let hidden = self.inflight.brawl_presentation_hidden;
        if !hidden
            && self.level.unit_inv.is_some_and(|inv| inv.blood > 0.0)
            && effects::playable(effects::HIT_BLOOD_SPOT)
        {
            let ground = self.ground_z_at(position);
            let clock = self.world.clock_seconds;
            self.audio.effects.play_ground(
                &self.audio.effect_table,
                effects::HIT_BLOOD_SPOT,
                position,
                position,
                ground,
                clock,
            );
        }
        // ⚠️ Труп берёт стоячий блок, а не боевой — не упущение: подрежим (`GraphHuman+52`) про живое тело, готовое стрелять; лежащему смысла не несёт, выбор блока решает лишь, из какой строки `Death` и какой позы покоя труп играет.
        let stance_pools = self.body_pools(index).map(|pools| {
            if crouching {
                pools.crouch.clone()
            } else {
                pools.stand.clone()
            }
        });
        // `rand() % счёт` по клипам death-ячейки — тот же жребий, что крутит `sub_44A000`, но брошенный генератором сцены и записанный в дом. Пустая ячейка — `None`.
        let death_clip = stance_pools.as_ref().and_then(|pools| {
            let count = u32::try_from(pools.death.len()).unwrap_or(u32::MAX);
            (count > 0).then(|| self.world.rng.next_below(count) as usize)
        });
        let drawn = self.drawn_body(index);
        // Код движения переводится в строку единственным переводчиком всех кодов деятельности (`sub_545CF0`).
        let playing = drawn.and(shoot_activity::anim_action(shoot_activity::ANIM_DEATH).map(
            |action| PlayingAction {
                action,
                // Как при загрузке сохранённого трупа: сразу итоговая поза, без клипа падения.
                since_clock: if hidden {
                    let duration = stance_pools
                        .as_ref()
                        .and_then(|pools| pools.death.get(death_clip.unwrap_or(0)))
                        .map_or(0.0, |clip| clip.duration() / self.world.anispeed);
                    self.world.clock_seconds - duration
                } else {
                    self.world.clock_seconds
                },
                clip: death_clip,
                hidden_brawl: false,
            },
        ));
        if let (Some(drawn), Some(playing), Some(gpu)) = (drawn, playing, self.world.gpu.as_mut()) {
            if hidden {
                gpu.restore_character_action_override(
                    drawn,
                    playing.action(),
                    playing.since_clock(),
                    death_clip,
                );
            } else {
                gpu.set_character_action_clip_override(drawn, playing.action(), death_clip);
            }
        }
        self.log_death_floor(index, position);
        let display = CorpseDisplay {
            drawn,
            position,
            facing_degrees,
            stance_pools,
            playing,
            death_clip,
            held_kind,
            body_kind,
            orphaned,
            remains: remains.map(|remains| CorpseRemains {
                crouching,
                ..remains
            }),
        };
        self.objects.corpses.lay(index, display);
    }
}

/// Показ трупа — то, что порт обязан помнить о погибшем после снятия записи; у оригинала один
/// объект — узел показа без хозяина, застывший на движении №3 (`{ДИЗ 0x518C5B..0x518C63}`, `[ДИЗ
/// 0x5823B0..0x5823B9]`); логического состояния у трупа нет (ни стороны, имени, здоровья, очков,
/// склада): читатели порта берут их обходом общего списка, а общий список трупа не содержит.
///
/// # Поля дома = разовые пуши пересборки, плюс смерть и её жребий
///
/// ⛔ Перепись читателей: место, поза и предмет тела хранятся ДВАЖДЫ — логически здесь и в инстансах
/// из `PreparedLevel::characters` (слепок ЗАГРУЗКИ); пересборка (`_bus_turn.act` каждый ход на
/// `china_town`) собирает инстансы заново, и сцена переустанавливает три пуша:
/// [`GameScene::all_body_transforms`], [`GameScene::all_body_stance_pools`],
/// [`GameScene::all_body_held_kinds`]; все ходят обходом общего списка ⇒ со снятием записи труп
/// выпадает, и на следующей пересборке фигура уедет туда, где стояла при загрузке.
///
/// | поле | какой пуш держит |
/// |---|---|
/// | [`Self::drawn`] | приёмник всех трёх — номер РИСУЕМОГО тела ([`GameScene::drawn_body`]) |
/// | [`Self::position`], [`Self::facing_degrees`] | `set_character_transform_override` |
/// | [`Self::stance_pools`] | `set_character_stance_pools_override` (`sub_449800`) |
/// | [`Self::held_kind`] | `set_character_held_kind_override` (`sub_548020`) |
///
/// `held_kind` здесь ЕСТЬ: склад к смерти пуст (`{ДИЗ 0x5822C6..0x58238B}` — оба обхода до развилки
/// по `0x200000`), чтение живьём всегда дало бы `None`; а у оригинала модель в руке — часть узла
/// показа (`sub_548020`), смерть её не трогает ⇒ вид ЗАПОМИНАЕТСЯ до раздевания
/// ([`GameScene::retire_dead_body`]) и едет из дома. Снимается в момент смерти и не меняется (труп
/// не ходит — [`GameScene::start_move_along`] отказывает мёртвому, не поворачивается, не меняет
/// позу); единственная правка после смерти — сдвиг [`Self::drawn`]: список рисуемых плотный,
/// `disappear` вынимает со сдвигом ([`GameScene::undraw_bodies`]).
#[derive(Clone)]
pub(in crate::level::scene) struct CorpseDisplay {
    /// Номер этого трупа в `PreparedLevel::characters`; `None` — тело не рисовалось.
    pub(in crate::level::scene) drawn: Option<usize>,
    /// Где труп лежит. `{ДИЗ 0x582235..0x58229E}` место назначает сама смерть, ДО развилки по биту `0x200000`: пассажира вынимают из носителя и ставят на его клетку (`sub_547930`), прочих доводит `sub_546990`/`sub_546CC0`.
    pub(in crate::level::scene) position: [f32; 3],
    /// Куда смотрит — вторая половина того же пуша трансформа.
    pub(in crate::level::scene) facing_degrees: f32,
    /// Строка матрицы клипов, выбранная по стойке погибшего; `None` — нет вида (техника, торговец, несобравшийся скин).
    pub(in crate::level::scene) stance_pools: Option<StancePools>,
    /// Движение, на котором труп застыл, и с какого показания часов оно идёт — четвёртый пуш пересборки ([`PlayingAction`]). `{ДИЗ 0x5823B0..0x5823B9}` стратегия гибели человека последним делом играет движение №3 — строку `Death` ([`crate::logic::shoot_activity::ANIM_DEATH`]), а не ту, в которой тело застали:
    /// убитое на ходу перестаёт перебирать ногами. `None` — труп не рисуется.
    pub(in crate::level::scene) playing: Option<PlayingAction>,
    /// Клип строки `playing` — `+0x160` оригинала (`{ДИЗ 0x44A107..0x44A10E}`, выбранный вариант на сущности). Выбирается ОДИН РАЗ в [`Self::lay_corpse`](crate::level::scene::world::death::GameScene::lay_corpse) (`rand() % счёт` ячейки смерти, `sub_44A000`) и обязан пережить любое число пересборок:
    /// иначе труп менял бы позу смерти при каждом переезде автобуса (`china_town`, `_bus_turn.act`) — ради этого поле едет В ДОМЕ. `None` — ячейка смерти пуста (записанная деградация) либо труп не рисуется.
    pub(in crate::level::scene) death_clip: Option<usize>,
    /// Вид предмета В РУКЕ, захваченный ДО опустошения склада. У оригинала модель в руке — часть узла показа (`sub_548020`, слот 9 `GraphHuman`, читает активный предмет `sub_516A10`), стратегия гибели её не трогает: в `sub_582180..0x5823CE` вызова `0x548020` нет, труп остаётся С ОРУЖИЕМ.
    /// У порта склад к [`Self::lay_corpse`](crate::level::scene::world::death::GameScene::lay_corpse) пуст (`die_over_hex`), `Self::active_prop_kind` отвечает «ничего»: вид снимается заранее, в [`Self::retire_dead_body`](crate::level::scene::world::death::GameScene::retire_dead_body), и едет из дома, как три пуша выше. `None` — в руке и при жизни не было рисуемого.
    pub(in crate::level::scene) held_kind: Option<usize>,
    /// Вид ОБЛИКА (скин по броне), захваченный ДО раздевания, как [`Self::held_kind`]: пересборка рисует труп в той одежде, в которой он умер ([`GameScene::all_body_kinds`]). `None` — у тела нет сменных обликов.
    pub(in crate::level::scene) body_kind: Option<usize>,
    /// Ушла ли с этой смертью и ЗАПИСЬ из реестра — ответ стратегии гибели (`{ДИЗ 0x518C28}`), снятый в момент, когда он был правдой. ⛔ Позже по номеру вычислять нельзя: номер переиспользуется ([`GameScene::orphaned_corpses`]).
    pub(in crate::level::scene) orphaned: bool,
    /// Чем этот труп был — для сейва (кусок `CPOOL`): номера видов `held_kind`/`body_kind` живут
    /// только в этой сборке уровня, а сейв описывает труп строкой людей и двумя предметами,
    /// решающими картинку. `None` — снять было не с чего (тело без записи).
    pub(in crate::level::scene) remains: Option<CorpseRemains>,
}

/// Сейвовая половина трупа: то, из чего его можно нарисовать заново в другой сборке уровня —
/// строка людей, место строки расстановки и два предмета, решающие картинку (в руке и надетая
/// броня), снятые ДО раздевания (у оригинала оба — часть объекта показа: `sub_4463A0` пишет облик и
/// номер предмета в руке).
#[derive(Clone, Debug, PartialEq)]
pub(in crate::level::scene) struct CorpseRemains {
    pub(in crate::level::scene) person: String,
    pub(in crate::level::scene) section: Section,
    pub(in crate::level::scene) team: String,
    pub(in crate::level::scene) label: String,
    pub(in crate::level::scene) zone: String,
    pub(in crate::level::scene) record: usize,
    pub(in crate::level::scene) crouching: bool,
    pub(in crate::level::scene) held: Option<carried::Carried>,
    pub(in crate::level::scene) armor: Option<carried::Carried>,
}

impl CorpseRemains {
    /// Снять с живого ещё тела: активный предмет (если он берётся в руку) и первая броня группы
    /// `Body` — то, по чему рисование выбирает модель в руке и облик.
    pub(in crate::level::scene) fn capture(
        placement: &crate::logic::placement::PopulationPlacement,
    ) -> Self {
        let held = GameScene::active_item_slot_of(placement, carried::class::ANY)
            .and_then(|slot| placement.inventory.slot(slot))
            .filter(|item| carried::fits_in_hands(item))
            .cloned();
        let armor = placement
            .inventory
            .iter_group(crate::logic::death::Group::Body)
            .next()
            .map(|(_, item)| item.clone());
        Self {
            person: placement.sys_name.clone(),
            section: placement.section,
            team: placement.team.clone(),
            label: placement.label.clone(),
            zone: placement.spawn_zone.clone(),
            record: placement.record,
            crouching: false,
            held,
            armor,
        }
    }
}

/// Тот же показ трупа без клипов уровня — вид дома СНАРУЖИ ([`GameScene::debug_corpse_display`]): `(номер рисуемого тела, место, поворот, есть ли строка клипов, выбран ли клип смерти, вид предмета в руке)`. `CorpseDisplay` наружу не выходит: в нём клипы уровня.
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub type CorpseFacts = (
    Option<usize>,
    [f32; 3],
    f32,
    bool,
    Option<usize>,
    Option<usize>,
);

/// Судьба трупа, снятая ВНУТРИ блока раздевания ([`GameScene::retire_dead_body`]) и разобранная СНАРУЖИ: сборка показа держит `&self` целиком, а блок разобран на поля. Пятый элемент — вид предмета в руке, захваченный ДО раздевания.
pub(in crate::level::scene) type LaidToRest = (
    crate::logic::death::CorpseFate,
    [f32; 3],
    f32,
    bool,
    Option<usize>,
);

/// Итог раздевания тела при смерти: что осталось сделать оркестратору [`GameScene::retire_dead_body`].
struct StrippedBody {
    laid_to_rest: Option<LaidToRest>,
    entry_erased_by_the_strategy: bool,
    ran_vehicle_strategy: bool,
    keeps_a_figure: bool,
}
