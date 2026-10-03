//! Мир: гибель тел, трупы, взрыв техники.

use crate::level::scene::*;

impl GameScene {
    /// `killer` is the entity number of whoever landed the killing damage, and `None` for a
    /// death nobody owns (a scripted `die(X)`, and every path a later session adds where the
    /// damage has no shooter). It exists for exactly one reason: `on_kill` is not "somebody killed
    /// X" but "the PLAYER's side killed X" — `[ДИЗ]` `sub_5D0020`, `0x5d0197 call 0x516670` reads
    /// `*(byte*)(entity+8)` and `0x5d019c cmp eax, 4` compares it against the player's side code.
    /// `sub_516670` is the same byte this port calls [`turn::side_of_team`]
    /// ([`crate::logic::turn_ring`]'s `PLAYER_SIDE_CODE = 4`), so the predicate is transcribed and
    /// not approximated. The earlier gate at `0x5d0172` (the killer's `sys_id` is empty) and the
    /// one at `0x5d0191` (the killer is no longer in the entity table) are the two `None`-like
    /// cases, and both fall out of the `Option` plus the lookup below.
    ///
    /// # `R4c`: это `sub_518BC0`, и кончается оно СНЯТИЕМ ЗАПИСИ
    ///
    /// `[ДИЗ 0x518C04..0x518C63]` — «сущность выбывает» спрашивает стратегию гибели
    /// ([`crate::logic::death::DeathStrategy`]) и при ненулевом ответе зовёт `sub_51F590`:
    /// слот реестра обнуляется, объект уничтожается. Здесь то же самое, и снятие стоит ПОСЛЕДНИМ —
    /// у оригинала оно идёт после обоих оповещений и после самой стратегии.
    ///
    /// ⛔ **Проверки «а мёртвое ли тело» тут нет, и это не упущение.** Границу «тело умерло»
    /// проводит ТРАКТ УРОНА, а не это место: `[ДИЗ 0x584FB9..0x584FC7]` `sub_584D60` читает запас
    /// здоровья (`call 0x516680; call 0x516340`), и только при `test eax,eax` == 0 переходит к
    /// `call 0x518bc0`. То же у обоих вызывающих порта — [`Self::apply_bullet_arrival`] и
    /// [`Self::throw_between`] считают `died` сами и зовут это отсюда. Больше того, один из семи
    /// вызывающих `sub_518BC0` заходит сюда **безусловно и с полным запасом здоровья**:
    /// `sub_631170`, скриптовое «убить сущность по системному имени»
    /// Поставь здесь гейт по здоровью — и этот
    /// путь перестал бы работать.
    ///
    /// ⚠️ **`R4e`: у порта этой скриптовой двери НЕТ, и раньше здесь стояло обратное.**
    /// `ActVerbKind::Kill` только разбирается (`logic::pol::parse`, `logic::pol::act::verb_keyword`)
    /// и никем не исполняется — исполнителя `sub_631170` порт не переносил. Поэтому
    /// [`Self::debug_kill_body`] не «повторяет скриптовую дверь», а СТОИТ ВМЕСТО неё: запас
    /// здоровья он не трогает по той же причине, по какой его не трогает `sub_631170`, но живого
    /// вызывающего у этого пути в порту пока ни одного.
    ///
    /// # Что становится видно игроку, и чего требует оригинал
    ///
    /// Снятие записи — первое изменение вехи `R` с наблюдаемыми следствиями. Перепись читателей
    /// мёртвого тела (все обходы [`Self::bodies`]/[`Self::body_numbers`]) даёт ровно три группы:
    ///
    /// | что | было | стало | чего требует оригинал |
    /// |---|---|---|---|
    /// | ход, стрельба, выделение, панель отряда, счёт живых, занятость клетки, видимость, боевой режим, `on_talk` | труп в списке был, но каждый читатель отсеивал его сам ([`Self::is_gone`]) | трупа в списке нет вовсе | то же: `[ДИЗ 0x51F5C2]` слот обнуляется, обход `sub_513AF0` пустой слот пропускает |
    /// | выбор мышью и подсказка под курсором ([`Self::update_cursor_pick`]) | труп был кандидатом наведения и заслонял собой землю под собой | труп для курсора прозрачен | то же: трассировка `sub_5208F0` идёт ОБХОДОМ РЕЕСТРА (маска `0x10000`), а трупа в реестре нет — он только узел показа |
    /// | три разовых пуша пересборки ([`Self::all_body_transforms`] и двое соседей) | труп ехал в них обходом списка | труп едет в них из своего дома — [`Self::orphaned_corpses`] | у оригинала расхождения нет вовсе: модель есть часть сущности, пересобирать нечего. Дом заведён `R4b` ровно под это |
    ///
    /// ⚠️ **Панель отряда погибшего бойца не теряет — она его и так не показывала.**
    /// [`Self::squad_panel_order`] отсеивает по [`Self::is_gone`] с M7.6, то есть состояние
    /// портрета `_dead` (`off_6F2104`) в живой игре недостижимо и БЕЗ этой задачи. Как оригинал
    /// показывает портрет погибшего бойца, разведкой не установлено; `R4c` этого не меняет ни в
    /// какую сторону, и запись расхождения остаётся за той задачей, которая это разведает.
    pub(in crate::level::scene) fn retire_dead_body(
        &mut self,
        index: usize,
        torn_apart: bool,
        killer: Option<usize>,
    ) {
        // Телеметрия headless-прогона: тело УМЕРЛО (дублирует шину `SOMEBODY_DIED` в
        // одном словаре с выстрелами и ходьбой).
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
        // **`N1`: три оповещения в том порядке, в каком их шлёт `sub_518BC0`** — `6` по шине
        // СУЩНОСТИ, `3` по шине МЕНЕДЖЕРА, стратегия гибели, `5` по шине сущности, снятие записи:
        //
        // ```text
        // 0x518bd0  push 6                  ; шина сущности, отправитель -- она сама
        // 0x518bf0  call 0x52b9d0           ; синглтон менеджера сущностей
        // 0x518bf9  push 3 / push 0         ; шина менеджера, отправитель 0, груз {жертва,убийца,0}
        // 0x518c14  call eax                ; слот 3 стратегии гибели
        // 0x518c1d  push 5                  ; шина сущности
        // 0x518c2a  test bl,bl -> 0x51f590  ; снятие записи, если стратегия согласилась
        // ```
        self.dispatch_entity_event(index, EntityEvent::DYING, EventArg::None);
        // ⚠️ Реплика смерти играется ЗДЕСЬ, а не из наблюдателя, и это названо вслух: какой код
        // событий несёт «death» строки `sounds.txt`, разведка НЕ установила — `HumanSoundStrategy`
        // (`sub_57FC30`) на код `6` не подписан вовсе. Придумать ему код значило бы выдумать
        // устройство; подписка появится тогда, когда разведка назовёт наблюдателя.
        self.play_voice(index, sound::EVENT_DEATH);
        // Оповещение `3` — ДО стратегии, и в этом весь долг, отданный задачей `R4c`: у порта
        // кампания узнавала о смерти после раздевания тела. Сторож «ровно один раз» тот же самый,
        // что у раздевания ниже (`corpse.is_none()`), и снят он ДО блока, потому что блок его и
        // взводит.
        if let Some(name) = self
            .try_body(index)
            .map(|placement| placement.sys_name.clone())
        {
            // (мост TD-F03): деструкция сущности — сигнал 14 словаря
            // TaskDatabase, отдельный от on_dead. Снимает наблюдаемого у eliminate.
            crate::logic::pol::runtime::with(&self.assets, |campaign| {
                campaign.eliminate_destroy(&name);
            });
        }
        if self
            .try_body(index)
            .is_some_and(|placement| placement.corpse.is_none())
        {
            self.dispatch_manager_event(
                ManagerEvent::SOMEBODY_DIED,
                EventArg::Death {
                    victim: index,
                    killer,
                },
            );
            // п.31 аудита (§A8): тот же груз `{жертва, убийца, 0}` слышит и
            // `ShootSndPlayer` каждого тела (`sub_5832E0`, case `3`): разорванную на части
            // враждебную жертву, которую наблюдатель ВИДИТ, — «enemy died 2d:»; собственное
            // убийство в состоянии стрельбы — «enemy died 3d:».
            self.shoot_snd_player_hears_a_death(index, killer, torn_apart);
        }
        if self.selected == Some(index) {
            self.selected = None;
        }
        if self
            .active_movements
            .iter()
            .any(|active| active.index == index)
        {
            // Смерть ПОСРЕДИ ХОДЬБЫ финализирует место ходока тем же хвостом,
            // каким его финализируют прибытие (`advance_active_movement`) и прерывание
            // (`interrupt_walk_at_hex`). Без этого труп и лут едут на протухшую
            // позицию/гекс СТАРТА маршрута: у оригинала узел показа смерть не переносит
            // (`[ДИЗ 0x582210..0x58229E]` — `sub_546990` только читает текущую позицию для
            // пятна крови), а гекс лута считается из той же текущей позиции узла
            // (`[ДИЗ 0x58236F]` — `sub_546900` -> `sub_40E9F0`); порт-эквивалент позиции
            // узла — `active.body.position()`, эквивалент `sub_40E9F0` —
            // `Grid::world_to_hex`. На многоуровневой карте протухший z кладёт лежащую
            // фигуру под приподнятую плиту соседнего уровня — «провалился под землю»
            // (скриншот владельца 2026-09-07).
            // п.2-бис: гибнет СВОЯ ходьба тела, не «слот сцены».
            let slot = self
                .active_movements
                .iter()
                .position(|active| active.index == index)
                .expect("checked above");
            let active = self.active_movements.remove(slot);
            let final_position = active.body.position();
            let final_facing = active.body.facing();
            let final_hex = self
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
            self.just_stopped_movements.push(index);
        }
        // Split borrows: `die_over_hex` needs the body's own inventory, the scene's registry and
        // the scene's generator at once, and a whole-`self` method borrow cannot give all three.
        // `N1`: кампания к этому блоку отношения больше не имеет — ей сказали ВЫШЕ, оповещением
        // `3` шины менеджера, ровно там, где его шлёт `sub_518BC0` (`[ДИЗ 0x518BF9]`).
        // `R4b`: судьба трупа, снятая внутри блока и разобранная СНАРУЖИ него — сборка показа
        // (`Self::drawn_body`, `Self::body_pools`, `Self::active_prop_kind`) держит `&self`
        // целиком, а здесь сцена разобрана на поля.
        // п. 1: вид предмета в руке снимается ДО блока раздевания — последний момент,
        // когда [`Self::active_prop_kind`] ещё может ответить по складу. У оригинала модель в руке
        // — часть узла показа, и `sub_582180` её не трогает (вызова `sub_548020` во всём
        // диапазоне стратегии нет), так что труп остаётся с оружием; у порта склад раздевается
        // первым же делом блока (`die_over_hex`), и после него ответить «предмет» нечем.
        let held_kind = self.active_prop_kind(index);
        let mut laid_to_rest: Option<LaidToRest> = None;
        // `R4c`: ответ стратегии гибели, снятый ВНУТРИ сторожа «раздевается ровно один раз» и
        // разобранный в самом конце — `[ДИЗ 0x518C16: mov bl, al]`, `[ДИЗ 0x518C28: test bl,bl]`.
        // Второе замечание той же смерти сюда не доходит, и снимать нечего: у стратегии, которая
        // соглашается, записи уже нет, а у отказавшей сторож закрыт.
        let mut entry_erased_by_the_strategy = false;
        // `N2.4`: отработала ли стратегия гибели ТЕХНИКИ — см. её обход ниже.
        let mut ran_vehicle_strategy = false;
        // Живой баг «мёртвые дроны остаются на карте»: остаётся ли у тела ФИГУРА. Труп-останок
        // (`CorpseState`, человеческая/торгашеская стратегия) её хранит; всё, что уходит целиком —
        // техника (`sub_5824F0` → `sub_546430`) и разорванные тела (бит `0x200000` → `sub_546430`),
        // — освобождает и слот показа (ветка снятия записи ниже).
        let mut keeps_a_figure = false;
        let Self {
            entities,
            world_drops,
            rng,
            grid,
            level_name,
            death_strategies_run,
            ..
        } = self;
        // `[ДИЗ 0x518C04: mov ecx, [esi + 0x2c]]` — стратегия лежит на самой сущности, поэтому
        // берётся из записи, а не из размещения ([`Body::death_strategy`]).
        let strategy = entities.payload(index).map(|body| body.death_strategy);
        if let Some(placement) = Self::body_of_mut(entities, index) {
            if placement.current_mp.is_some() {
                placement.current_mp = Some(0);
            }
            // Stripped exactly once, however many times something notices the death.
            //
            // ⛔ **Тот же сторож взвешивает и оповещение `3` выше**, и это не дубликат условия, а
            // одно условие, прочитанное дважды: A5 (`on_kill`/`on_dead` и `dead(X)`) обязано
            // случиться ровно раз на тело, иначе `strigger` просыпается дважды на всякой карте,
            // где тракт выстрела замечает смерть повторно.
            if placement.corpse.is_none() {
                // Where the loot lands: the CENTRE of the hex the body fell on, which is what
                // `sub_546900`/`sub_546160` look up before scattering. The body's own `position` is
                // that same centre for a body that has not moved, but a walker's is wherever it
                // stopped, and the original re-derives the hex either way.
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
                // `N1f` test seam: стратегия гибели отработала — это и есть тот независимый
                // признак, по которому проверка отличает «оповещение 3 ушло ДО слота 3» от «после».
                // Считается ЗДЕСЬ, а не у сторожа рассылки, нарочно: у сторожа выражение то же
                // самое, и отметка на нём была бы тавтологией.
                *death_strategies_run += 1;
                // `N2.4`: слот 3 `VehicleDeathStrategy` — это не только раздевание, но и
                // выбывание ЭКИПАЖА (`sub_5824F0`). Отметка снимается здесь, внутри сторожа
                // «раздевается ровно один раз», а сам обход идёт ниже: он зовёт
                // `Self::retire_dead_body` рекурсивно, а сцена сейчас разобрана на поля.
                ran_vehicle_strategy =
                    strategy == Some(crate::logic::death::DeathStrategy::Vehicle);
                // `R4c`: ответ слота 3 — тот самый `mov bl, al` `[ДИЗ 0x518C16]`. Снимается
                // здесь потому, что слот 3 и есть эта работа: `sub_582180` роняет вещи, ставит
                // трупу позу и последней инструкцией отвечает `1` `[ДИЗ 0x5823BB]`.
                entry_erased_by_the_strategy = strategy
                    .is_some_and(crate::logic::death::DeathStrategy::erases_the_registry_entry);
                // Остаётся ли ФИГУРА: только у трупа-останка — судьба `CorpseState` без техники.
                // Разорванные тела (`RemovedFromScene`) дома не получают и показ не хранят
                // (`[ДИЗ 0x582399..0x5823B9]` зовёт `sub_546430`), техника — тем более.
                keeps_a_figure =
                    !ran_vehicle_strategy && fate == crate::logic::death::CorpseFate::CorpseState;
                // **Техника в дом трупов НЕ кладётся.** `VehicleDeathStrategy` (`sub_5824F0`)
                // освобождает слот показа (`sub_546430`) — «тело исчезает полностью, останков
                // НЕТ»; труп-останок оставляет только человеческая стратегия (`sub_582180`, её
                // «вторая половина» — [`Self::lay_corpse`]). Прежняя редакция клала в дом и
                // технику (`orphaned = true`), и [`Self::orphaned_corpses`] вечно кормила её
                // фигуру рендеру — живой баг «уничтоженные дроны остаются на карте». Судьба на
                // размещении (`placement.corpse`) и весь сторож «раздевается ровно один раз» при
                // этом не тронуты: стратегия отработала, вещи выпали.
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
                    "kdr level {level_name}: body {index} ({}) died on hex {}: {} implants \
                     destroyed, {} items dropped, fate {fate:?}",
                    placement.sys_name,
                    placement.hex,
                    destroyed.len(),
                    dropped.len(),
                );
            }
        }
        if let Some((fate, position, facing_degrees, crouching, held_kind)) = laid_to_rest {
            self.lay_corpse(
                index,
                fate,
                position,
                facing_degrees,
                crouching,
                held_kind,
                entry_erased_by_the_strategy,
            );
        }
        if ran_vehicle_strategy {
            // **§5**: `VehicleDeathStrategy` (`sub_5824F0`) после экипажа играет эффект
            // смерти и — отдельный путь (`sub_585100`, бит `0x20`) — проводит урон по площади.
            // Данные снимаются ДО [`Self::retire_crew_of`]: он зовёт [`Self::retire_dead_body`]
            // рекурсивно, и пассажир-техника может тронуть поля носителя раньше нас.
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
                // 1. Эффект: `sub_546990(entity, &pos)` + `sub_546EA0(v22, pos, pos)` — «посадка
                //    на землю» ([`Self::play_explosion_effect`]), масштаб `1071225242 = 1.8f`
                //    ([`effects::VEHICLE_DEATH_PLAY_ARG`], как и `1.7` наземной перегрузки, порт
                //    не воспроизводит — назначение числа не установлено). Тело уже исчезает:
                //    `sub_546430` освобождает слот показа, останков НЕТ.
                if effects::playable(&death_effect) {
                    self.play_explosion_effect(&death_effect, position);
                }
                // 2. Урон по площади — настоящий взрыв (`sub_585100` → `ParadiseExpMan` →
                //    `sub_430BD0`), переиспользующий blast-механику порта; убийца — тот же.
                //    Цепь конечна: взрыв смерти соседа-техники проходит через тот же сторож
                //    «раздевается ровно один раз», и уже раздетое тело повторный взрыв не играет.
                self.deliver_vehicle_death_blast(death_damage, death_radius, position, killer);
            }
        }
        // **`N1`: оповещение `5` — «выбывание завершено»**, `[ДИЗ 0x518C1D: push 5]`. ПОСЛЕ
        // стратегии и ПЕРЕД снятием записи: у оригинала между ними ровно `test bl,bl`.
        self.dispatch_entity_event(index, EntityEvent::RETIRED, EventArg::None);
        // **`R4c`: и вот здесь запись УХОДИТ.** `[ДИЗ 0x518C28..0x518C63]`
        // `test bl,bl; je выход`, иначе `mov ecx, 0x70F648; call 0x51F590` — обнуление слота плюс
        // удаляющий деструктор. Стоит ПОСЛЕДНИМ, как у оригинала: и оба оповещения (коды 3 и 5), и
        // сама стратегия отработали раньше.
        //
        // ⛔ Сам хвост снятия записи наглядную часть НЕ снимает — это отличие пути смерти от
        // прочих удалений: `[ДИЗ 0x518C5B..0x518C63]` между `push dword [esi+0x1c]` и `call 0x51f590` нет
        // ни одной инструкции, тогда как `sub_50B960` и `sub_5C6960` зовут там `sub_546430`. Кто
        // освобождает слот показа, решает КАЖДАЯ СТРАТЕГИЯ САМА: `sub_582180` — только при бите
        // `0x200000` (`[ДИЗ 0x582399..0x5823B9]`), `sub_5824F0` — всегда; труп-останок человека
        // узел хранит. Отсюда: [`Self::undraw_bodies`] зовётся здесь ровно для «показа не
        // остаётся», обычный труп фигуру сохраняет.
        if entry_erased_by_the_strategy {
            // `N2`: сначала слезть с носителя — после `erase` спрашивать сторону уходящего уже
            // не у кого, а носитель остался бы с мёртвым водителем и завышенным экипажем.
            self.leave_any_carrier(index);
            if !keeps_a_figure {
                // ≙ `sub_546430`: слот показа освобождается ДО стирания записи — рисуемый
                // индекс лежит внутри записи, после `erase` спросить его было бы уже не у кого.
                self.undraw_bodies(&[index]);
            }
            self.entities.erase(index);
            // ⛔ Через ту же дверь, что и исчезновение: всё, что сцена держит С КЛЮЧОМ-НОМЕРОМ,
            // обязано сняться вместе со слотом. Номер выдаётся заново ПЕРВЫМ СВОБОДНЫМ
            // (`[ДИЗ 0x516EB7..0x516ECC]`), и без этого мёртвый номер утащил бы новому жильцу
            // память ИИ, бойца отряда и открытую торговлю ([`Self::forget_body_number`]).
            self.forget_body_number(index);
        }
        self.anchored_overlay = None;
        self.grid_overlay_dirty = true;
    }

    /// **`N2.4` ≙ `sub_5824F0`: погибла машина — выбывает и весь экипаж.**
    ///
    /// ```text
    /// 0x5825c3  push 0x20000 / push 0xff / push 0x100  ; ⚠️ третья маска РОВНО 0x20000
    /// 0x582614  call 0x515ee0            ; чей носитель...
    /// 0x58262d  call 0x59c750            ; ...по НОМЕРУ (с обеих сторон)
    /// 0x58263b  cmp  esi, eax / jne
    /// 0x58264c  call 0x518bc0            ; ...тот и уходит путём выбывания
    /// ```
    ///
    /// ⛔ **`sub_518BC0` — это [`Self::retire_dead_body`] целиком**, тот же путь, которым кончают
    /// выстрел и взрыв: оповещение `6`, оповещение `3` шины менеджера, стратегия гибели,
    /// оповещение `5`, снятие записи. Пассажир — человек, его стратегия соглашается всегда, так что
    /// экипаж действительно уходит из реестра.
    ///
    /// ⚠️ Список собирается ДО обхода нарочно: `retire_dead_body` снимает записи, а обход
    /// оригинала переживает это только потому, что итератор держит указатель в массив с дырами
    /// ([`registry::Registry`], док модуля) — у порта записи выдаёт заимствующий адаптер, и снятие
    /// из-под него не выразить. Отбор при этом тот же и в том же порядке.
    pub(in crate::level::scene) fn retire_crew_of(
        &mut self,
        carrier: usize,
        killer: Option<usize>,
    ) {
        let crew: Vec<usize> = self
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

    /// **§5.4** ≙ `sub_585100` (слот 1 `EntityDamagerImp`) при бите `0x20`:
    /// урон по площади при гибели техники — «настоящий взрыв» `sub_430BD0`, проведённый
    /// blast-механикой порта ([`crate::logic::blast::deliver`], та же, что у гранаты в
    /// [`Self::throw_between`]).
    ///
    /// Пара `(death_damage, death_radius)` берётся из снапшотов `tech.txt`
    /// ([`PopulationPlacement::tech_death_damage`]/[`PopulationPlacement::tech_death_radius`]);
    /// нулевой урон или радиус — нечего проводить. Убийца — тот же, кто убил машину.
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
        let Some(inv) = self.unit_inv else {
            eprintln!(
                "kdr level {}: no unit_inv.txt, vehicle death blast is silent",
                self.level_name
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
            })
            .collect();
        let hits = crate::logic::blast::deliver(&blast, &inv, &targets);
        eprintln!(
            "kdr level {}: vehicle death blast at {point:?}: r {radius}, dmg {damage:?}, \
             {} bodies caught",
            self.level_name,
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
            // п.24 аудита: живые каналы той же парой (`sub_526BE0`).
            let delta = hit.health_after.current - before;
            self.wound_channels_after_health_change(index, delta, hit.health_after);
            eprintln!(
                "kdr level {}:   death blast hit body {index}: {:.2} units out, falloff {:.4}, \
                 hp {before} -> {}{}",
                self.level_name,
                hit.distance,
                hit.falloff,
                hit.health_after.current,
                if hit.died { ", DEAD" } else { "" },
            );
            if hit.died {
                // Та же проводка, что у гранатного взрыва: убитый уходит полным путём смерти,
                // и его собственный `death_effect`/`death_damage` (если он техника) сработают
                // из его `retire_dead_body`.
                self.retire_dead_body(index, hit.torn_apart, killer);
            }
        }
        self.anchored_overlay = None;
        self.grid_overlay_dirty = true;
    }

    /// **`R4b`: положить труп в его дом** — второй половиной того же `sub_582180`, следом за
    /// выпадением вещей.
    ///
    /// ⛔ **Судьба «ни трупа, ни показа» дома НЕ получает.** `[ДИЗ 0x582399..0x5823B9]` при
    /// взведённом бите `0x200000` смерть зовёт `sub_546430(наглядная)`, то есть освобождает место
    /// в складе сцены; узла не остаётся, класть в дом нечего. Вещи при этом всё равно выпадают —
    /// оба обхода склада стоят ДО проверки бита (`[ДИЗ 0x5822C6..0x58238B]` против `0x582399`), и
    /// это правка разведки 2026-08-23 к прежнему отчёту. Техника сюда не доходит вовсе:
    /// `VehicleDeathStrategy` (`sub_5824F0`) освобождает слот показа своим путём (`sub_546430`)
    /// и дома не получает — [`Self::retire_dead_body`] её сюда не приносит.
    ///
    /// Состав показа и почему он именно такой — дока [`CorpseDisplay`].
    ///
    /// **п. 1: `held_kind` приезжает СНАРУЖИ, захваченным ДО раздевания.** У оригинала
    /// модель в руке — часть узла показа, и смерть её не трогает (`sub_548020` в
    /// `sub_582180..0x5823CE` не зовётся ни разу), так что труп остаётся с оружием. У порта
    /// склад к этому месту уже опустошен (`die_over_hex` стоит раньше), и
    /// [`Self::active_prop_kind`] по пустому складу ответить «предмет» не может, — поэтому вид
    /// снимается в [`Self::retire_dead_body`] ДО блока раздевания и передаётся сюда.
    ///
    /// **`R4d`: труп получает ещё и ДВИЖЕНИЕ.** `[ДИЗ 0x5823B0..0x5823B9]` стратегия гибели
    /// последним делом перед ответом `1` играет движение №3, то есть строку `Death`. До этой задачи
    /// порт не заказывал её вовсе, и тело, погибшее НА ХОДУ, продолжало перебирать ногами:
    /// единственный пуш, который его останавливал (`Action::Stay` от
    /// [`Self::take_stopped_movement_action`]), терялся — запись к тому моменту снята, и перевод
    /// номера в рисуемое тело отвечает `None`. Дефект найден проверкой `R4c`.
    ///
    /// Рендеру об этом говорится ЗДЕСЬ ЖЕ, а не только на следующей пересборке, и по той же
    /// причине: обычный пуш этого кадра до трупа уже не доедет.
    ///
    /// **Клип смерти выбирается ЗДЕСЬ, один раз, и едет на трупе.** `[ДИЗ 0x44A000]`
    /// `sub_44A000` берёт `rand() % счёт` по клипам ячейки `[стойка][Death][класс оружия]`, а
    /// выбранный вариант лежит на сущности `+0x160` (`[ДИЗ 0x44A107..0x44A10E]`) — потому у
    /// оригинала пересборки позу смерти не трогают. У порта вариант катает инстанс рендера, так
    /// что номер клипа обязан выбираться на стороне ЛОГИКИ (этой функцией, генератором сцены) и
    /// храниться в доме показа ([`CorpseDisplay::death_clip`]): и мгновенный пуш этого кадра, и
    /// все пересборки доезжают до рендера с ОДНИМ номером. Колонка ячейки — класс оружия В РУКАХ
    /// УБИТОГО (`hold_type` → маска → младший бит, `sub_547A50`/`0x449850`); она уже выбрана при
    /// загрузке — лежит в самих пулах ([`Self::body_pools`]). Пустая ячейка (`счёт == 0`) —
    /// `None`: `sub_44A000` на пустой ячейке выходит и не играет ничего, у порта такое место
    /// занимает записанная деградация «Stay и застыть».
    #[allow(clippy::too_many_arguments)] // восемь — это состав показа трупа, по одному на пуш
    pub(in crate::level::scene) fn lay_corpse(
        &mut self,
        index: usize,
        fate: crate::logic::death::CorpseFate,
        position: [f32; 3],
        facing_degrees: f32,
        crouching: bool,
        held_kind: Option<usize>,
        orphaned: bool,
    ) {
        if fate == crate::logic::death::CorpseFate::RemovedFromScene {
            return;
        }
        // Декаль смерти ≙ `sub_546CC0` (симптом владельца «красные пятна одинаковые» и
        // хвост контракта крови): обе ЧЕЛОВЕЧЕСКИЕ стратегии гибели (`sub_582180` и торгашеская
        // `sub_5823E0`) играют систему `hit_blood_spot` ([`effects::HIT_BLOOD_SPOT`], «большое
        // пятно крови») в позиции тела — «посадкой на землю» `sub_49CE60`, декаль-слой (31)
        // живёт на посадочной z + 0.1. Гейт — ключ `blood` из `unit_inv.txt`
        // ([`crate::logic::unit_inv::UnitInv::blood`], шипнут `1`): с выключенным флагом пятна
        // не играются вовсе. Судьба `RemovedFromScene` (бит `0x200000`, тело разорвано) сюда не
        // доходит: ранний выход выше; порядок «пятно vs слот показа» у оригинала не дочитан —
        // расхождение записано в `oracle/KNOWN_DIVERGENCES.md`.
        if self.unit_inv.is_some_and(|inv| inv.blood > 0.0)
            && effects::playable(effects::HIT_BLOOD_SPOT)
        {
            let ground = self.ground_z_at(position);
            let clock = self.clock_seconds;
            self.effects.play_ground(
                &self.effect_table,
                effects::HIT_BLOOD_SPOT,
                position,
                position,
                ground,
                clock,
            );
        }
        // ⚠️ `R7`: труп берёт стоячий блок, а не боевой, и это НЕ упущение. Подрежим
        // (`GraphHuman+52`) — про живое тело, готовое стрелять; лежащему он смысла не несёт, так
        // что выбор блока здесь решает только то, из какой строки `Death` и какой позы покоя
        // труп играет.
        let stance_pools = self.body_pools(index).map(|pools| {
            if crouching {
                pools.crouch.clone()
            } else {
                pools.stand.clone()
            }
        });
        // `rand() % счёт` по клипам death-ячейки — тот же жребий, что крутит
        // `sub_44A000`, только брошен сценым генератором и записан в дом. Пустая ячейка — `None`.
        let death_clip = stance_pools.as_ref().and_then(|pools| {
            let count = u32::try_from(pools.death.len()).unwrap_or(u32::MAX);
            (count > 0).then(|| self.rng.next_below(count) as usize)
        });
        let drawn = self.drawn_body(index);
        // Код движения переводится в строку тем же единственным переводчиком, что и все прочие
        // коды деятельности (`sub_545CF0`).
        let playing = drawn.and(shoot_activity::anim_action(shoot_activity::ANIM_DEATH).map(
            |action| PlayingAction {
                action,
                since_clock: self.clock_seconds,
                clip: death_clip,
            },
        ));
        let display = CorpseDisplay {
            drawn,
            position,
            facing_degrees,
            stance_pools,
            playing,
            death_clip,
            held_kind,
            orphaned,
        };
        if let (Some(drawn), Some(playing), Some(gpu)) = (drawn, playing, self.gpu.as_mut()) {
            gpu.set_character_action_clip_override(drawn, playing.action(), death_clip);
        }
        self.corpses.lay(index, display);
    }
}

/// **`R4b`: показ трупа — ровно то, что порт обязан помнить о погибшем теле после того, как
/// его записи не станет.**
///
/// `[ДИЗ 0x518C5B..0x518C63]` у оригинала это буквально один объект — узел показа, оставшийся в
/// складе сцены без хозяина, застывший на движении №3 (`[ДИЗ 0x5823B0..0x5823B9]`). Логического
/// состояния у трупа там нет вовсе, поэтому его здесь нет тоже: ни стороны, ни имени, ни здоровья,
/// ни очков хода, ни склада — всё это читатели порта берут обходом общего списка, а общий список
/// движка трупа не содержит.
///
/// # Поля дома = разовые пуши пересборки, плюс смерть и её жребий
///
/// ⛔ **Это не выбор «что бы пригодилось», а перепись читателей.** У порта место, поза и предмет
/// тела хранятся ДВАЖДЫ: логически здесь и в инстансах, собранных из `PreparedLevel::characters` —
/// слепка ЗАГРУЗКИ. Пересборка уровня (её гоняет `Scripts/acts/_bus_turn.act` каждый ход на
/// `china_town`) собирает инстансы заново, и сцена обязана переустановить три разовых пуша:
/// [`GameScene::all_body_transforms`], [`GameScene::all_body_stance_pools`],
/// [`GameScene::all_body_held_kinds`]. Все три ходят обходом общего списка ⇒ вместе со снятием
/// записи (`R4c`) труп из них выпадет, и на следующей пересборке его фигура уедет туда, где тело
/// стояло при загрузке.
///
/// | поле | какой пуш держит |
/// |---|---|
/// | [`Self::drawn`] | приёмник всех трёх — номер РИСУЕМОГО тела ([`GameScene::drawn_body`]) |
/// | [`Self::position`], [`Self::facing_degrees`] | `set_character_transform_override` |
/// | [`Self::stance_pools`] | `set_character_stance_pools_override` (`sub_449800`) |
/// | [`Self::held_kind`] | `set_character_held_kind_override` (`sub_548020`) |
///
/// **п. 1: `held_kind` здесь ЕСТЬ, и это та самая правка, которую прежняя редакция
/// этой строки отвергала.** Прежний аргумент был честным при тогдашнем устройстве: пуш трупа
/// вычислялся чтением склада живьём, а склад к моменту смерти пуст (`[ДИЗ 0x5822C6..0x58238B]` —
/// оба обхода стоят до развилки по `0x200000`), значит ответ мог быть только «ничего», и поле,
/// всегда `None`, не значило бы ничего. Упавшее в нём допущение — «вычислять на месте»: у
/// оригинала модель в руке — часть узла показа (`sub_548020` кладёт её ПОКАЗУ), и смерть её не
/// трогает, так что труп остаётся с оружием. Вычислять на месте нечего — значит вид обязан
/// ЗАПОМИНАТЬСЯ, до раздевания ([`GameScene::retire_dead_body`]), и ехать из дома, как место и
/// поза.
///
/// Снимаются они в момент смерти и больше не меняются — труп не ходит
/// ([`GameScene::start_move_along`] отказывает мёртвому), не поворачивается, не меняет позу и
/// ничего не берёт в руки. Единственная правка после смерти — сдвиг [`Self::drawn`], потому что
/// список рисуемых тел ПЛОТНЫЙ и `disappear` вынимает из него элемент со сдвигом
/// ([`GameScene::undraw_bodies`]).
#[derive(Clone)]
pub(in crate::level::scene) struct CorpseDisplay {
    /// Номер этого трупа в `PreparedLevel::characters`, `None` — тело не рисовалось вовсе.
    pub(in crate::level::scene) drawn: Option<usize>,
    /// Где труп лежит. `[ДИЗ 0x582235..0x58229E]` место трупу назначает сама смерть, ДО развилки
    /// по биту `0x200000`: пассажира вынимают из носителя и ставят на его клетку (`sub_547930`),
    /// прочих доводит `sub_546990`/`sub_546CC0`.
    pub(in crate::level::scene) position: [f32; 3],
    /// Куда он смотрит — вторая половина того же пуша трансформа.
    pub(in crate::level::scene) facing_degrees: f32,
    /// Строка матрицы клипов, уже выбранная по стойке погибшего. `None` — тело, за которым не
    /// стоит ни один вид (техника, торговец, несобравшийся скин).
    pub(in crate::level::scene) stance_pools: Option<StancePools>,
    /// `R4d`: движение, на котором труп застыл, и с какого показания часов оно идёт —
    /// четвёртый пуш пересборки ([`PlayingAction`]).
    ///
    /// `[ДИЗ 0x5823B0..0x5823B9]` стратегия гибели человека последним делом играет ДВИЖЕНИЕ №3, то
    /// есть строку `Death` ([`crate::logic::shoot_activity::ANIM_DEATH`]), а не ту, в которой тело
    /// застали. Это и лежит здесь: тело, убитое на ходу, обязано перестать перебирать ногами.
    ///
    /// `None` — труп не рисуется вовсе, играть нечего.
    pub(in crate::level::scene) playing: Option<PlayingAction>,
    /// Какой клип строки `playing` играет труп — тот самый `+0x160` оригинала
    /// (`[ДИЗ 0x44A107..0x44A10E]`, выбранный вариант лежит на сущности). Выбирается ОДИН РАЗ в
    /// [`Self::lay_corpse`] (`rand() % счёт` ячейки смерти, `sub_44A000`) и обязан переживать
    /// любое число пересборок: труп, меняющий позу смерти при каждом переезде автобуса
    /// (`china_town`'s `_bus_turn.act`), — тот класс дефекта, ради которого поле едет В ДОМЕ, а не
    /// вычисляется на месте. `None` — ячейка смерти пуста (играть нечего; записанная деградация)
    /// либо труп не рисуется.
    pub(in crate::level::scene) death_clip: Option<usize>,
    /// п. 1: вид предмета В РУКЕ, захваченный ДО опустошения склада. У оригинала модель
    /// в руке — часть узла показа (`sub_548020`, слот 9 `GraphHuman`, читает активный предмет
    /// `sub_516A10`), и стратегия гибели её не трогает: в `sub_582180..0x5823CE` вызова
    /// `0x548020` нет вовсе, труп остаётся С ОРУЖИЕМ. У порта склад к моменту
    /// [`Self::lay_corpse`] уже пуст (`die_over_hex`), и [`Self::active_prop_kind`] по нему
    /// отвечает только «ничего» — поэтому вид снимается ЗАРАНЕЕ, в [`Self::retire_dead_body`], и
    /// едет из дома, как все три пуша пересборки выше. `None` — в руке и при жизни не было
    /// ничего рисуемого.
    pub(in crate::level::scene) held_kind: Option<usize>,
    /// `R4d`: ушла ли вместе с этой смертью и ЗАПИСЬ из реестра — ответ стратегии гибели
    /// (`[ДИЗ 0x518C28]`), снятый в момент, когда он был правдой.
    ///
    /// ⛔ Вычислять его позже по номеру нельзя: номер переиспользуется — разбор дефекта в доке
    /// [`GameScene::orphaned_corpses`], из-за него это поле и появилось.
    pub(in crate::level::scene) orphaned: bool,
}

/// `R4b`: тот же показ трупа, но без клипов уровня — вид, в котором дом виден СНАРУЖИ
/// ([`GameScene::debug_corpse_display`]): `(номер рисуемого тела, место, поворот, есть ли строка
/// клипов, выбран ли клип смерти, вид предмета в руке)`. Сам [`CorpseDisplay`] наружу не выходит:
/// в нём лежат клипы уровня.
pub type CorpseFacts = (
    Option<usize>,
    [f32; 3],
    f32,
    bool,
    Option<usize>,
    Option<usize>,
);

/// п. 1: судьба трупа, снятая ВНУТРИ блока раздевания ([`GameScene::retire_dead_body`])
/// и разобранная СНАРУЖИ него — сборка показа держит `&self` целиком, а там сцена разобрана на
/// поля (у блока свой коммент). Пятый элемент — вид предмета в руке, захваченный ДО раздевания.
pub(in crate::level::scene) type LaidToRest = (
    crate::logic::death::CorpseFate,
    [f32; 3],
    f32,
    bool,
    Option<usize>,
);
