//! Мир: лифты и их пассажиры.

use crate::level::scene::*;

impl GameScene {
    /// Слот 2 `ObjectUseManager` (`sub_567E20`) целиком: гейт (`sub_566F50`), ветка
    /// контейнера (`sub_56CD00` -> событие 7 -> окно `sub_5729A0`), дверь (`Entity::
    /// Toggle`), опыт, звук, `on_use`. Объект резолвится ПО ИМЕНИ: за время подхода
    /// курсор мог уехать, а менеджер оригинала держит имя в `+92`.
    ///
    /// Ответ: (клик состоялся, открылось ли окно-хранилище). Экран ставит вызывающий,
    /// у которого есть `&mut self` целиком (заимствования разбора полей здесь живут
    /// до конца). «Клик состоялся» -- прежняя семантика ответа: гейт отказа даёт
    /// `false`, всё прочее -- `true`.
    /// Юз ЛИФТА — `Entity::Toggle` → `ElevatorProperty::Toggle` (`sub_437920`,
    /// слот 3 того же интерфейса, что у двери) + слот 6 (`sub_4379C0` → `sub_437A10`,
    /// «перестановка клеток между этажами»). Ветка [`Self::apply_object_use`] для имени из
    /// [`Self::lifts`]; двери, контейнеры и терминалы идут мимо.
    ///
    /// Перенесено:
    /// * **флип состояния + фаза KDR-97** — `Toggle` лифта инвертирует свой байт и ведёт
    ///   фазу тем же `SetAnim` (`sub_426BD0`): цель `1 − round(фаза)`, окно
    ///   `|Δ|·клип + 0.2` — та же арифметика KDR-90, что у [`Doors::toggle`], одна формула
    ///   ([`doors::Door::start_move`]);
    /// * **перестановка клеток** — платформа ([`doors::LiftGroup::platform`]) получает
    ///   высоту целевого этажа, рёбра переписываются правилом 0.6
    ///   ([`doors::write_lift_edges`]): соединены с соседями разницы высот не больше
    ///   [`doors::LIFT_STEP_TOLERANCE`]. Высоты этажей берутся из дорожек ключей
    ///   размещения (`t=0` — нижний, `t=длительность` — верхний; `sub_440100`), надбавка
    ///   к авторской высоте клетки = `верх − низ`;
    /// * **визуальная половина** — платформа едет дорожкой ([`Self::door_part_pushes`]
    ///   пушит её матрицу на фазе, как у створок дверей).
    ///
    /// ⚠️ **«Зажатие» — UNRESOLVED.** Повторный юз, пока окно движения не истекло,
    /// ПРОДОЛЖАЕТ текущее движение, а не инвертирует его (ранний возврат): так ответит и
    /// `UseActivity` оригинала, занятый до дедлайна. Подтверждения дизассемблером у ветки
    /// нет — помечено для глаза (`docs/pending-eyes.md`).
    pub(in crate::level::scene) fn use_lift(
        &mut self,
        name: &str,
        actor_number: usize,
    ) -> (bool, bool) {
        let key = name.to_ascii_lowercase();
        let now = self.clock_seconds;
        // «Зажатие»: движение ещё идёт — юз продолжается, состояние не трогает.
        if self
            .lifts
            .get(&key)
            .is_some_and(|lift| now < lift.moving_until)
        {
            eprintln!(
                "kdr level {}: used lift {key:?} while it is moving -- the ride continues \
                 (UseActivity busy, UNRESOLVED hold)",
                self.level_name
            );
            return (true, false);
        }
        let (ride, platform, phase_from) = match self.lifts.get_mut(&key) {
            Some(lift) => {
                // ≙ sub_437920: флип флага, затем фаза к цели (1 − round(фаза)).
                lift.open = !lift.open;
                // Фаза ДО старта: от неё считается подъём пассажиров (см. `LiftRide`).
                let phase_from = lift.phase_at(now);
                let target = 1.0 - lift.phase_at(now).round();
                let ride = lift.start_move(target, now);
                let platform = self
                    .lift_cells
                    .group(&key)
                    .map(|group| group.platform.clone())
                    .unwrap_or_default();
                (ride, platform, phase_from)
            }
            None => return (false, false),
        };
        // Высоты этажей — из дорожек размещения; нет дорожек — лифт без второго этажа,
        // перестановка вырождается в «остался внизу» (надбавка 0).
        let full_offset =
            self.anim_parts
                .iter()
                .find(|part| part.name == key)
                .map_or(0.0, |part| {
                    let low = part.tracks.sample_translation(0.0)[2];
                    let high = part.tracks.sample_translation(part.tracks.duration())[2];
                    high - low
                });
        let moving_up = self
            .lifts
            .get(&key)
            .is_some_and(|lift| lift.phase_at(now + ride) > 0.5);
        // Перестановка клеток НА целевой этаж (`sub_437A10`) — высота
        // клетки платформы меняется СРАЗУ и в ОБЕИХ сетках: sealed (рёбра/волны пути)
        // и сырой (пики курсора, гекс размещения). Прежде код сдвигал только «пол»
        // при сравнении рёбер, клетки оставались на нижнем этаже — замкнутая платформа
        // рассыпалась на изолированные клетки, путь наверх закрывался, и пик сверху
        // не находил лифт (живые баги «хакера не передвинуть» и «лифт не спустить»).
        let delta = if moving_up { full_offset } else { -full_offset };
        if delta.abs() > f32::EPSILON {
            if let Some(sealed) = self.sealed_grid.as_mut() {
                doors::move_lift_cells(sealed.door_edges_mut(), &platform, delta);
            }
            if let Some(grid) = self.grid.as_mut() {
                doors::move_lift_cells(grid, &platform, delta);
            }
        }
        if let Some(sealed) = self.sealed_grid.as_mut() {
            doors::write_lift_edges(sealed.door_edges_mut(), &platform);
            self.grid_overlay_dirty = true;
        }
        // 2026-09-23, живой баг «гексы по центру площадки появились только потом»:
        // якорный кеш оверлея ([`Self::anchored_overlay`]) держит волну и слой гексов
        // от СТАРОЙ геометрии — после перестановки клеток платформы на другой этаж он
        // обязан умереть немедленно, а не при следующей смене якоря (позиции курсора
        // или выделенного). До сброса игрок видел поверх платформы пустоту и кликал в
        // клетки за её краем.
        self.anchored_overlay = None;
        // 2026-09-23, «платформа проехала сквозь хакера»: тела, стоящие на клетках
        // платформы, ЕДУТ С НЕЙ — их Z ведёт фаза тем же ходом, что и матрицу
        // платформы ([`Self::carry_lift_riders`], каждый кадр окна движения). Ушедшие
        // с платформы за время поездки и исчезнувшие тела вычёркиваются по факту.
        if full_offset.abs() > f32::EPSILON && !platform.is_empty() {
            let platform_set: std::collections::HashSet<(usize, usize)> =
                platform.iter().copied().collect();
            let riders: Vec<(usize, f32)> = self
                .bodies()
                .filter(|(_, placement)| {
                    self.sealed_grid
                        .as_ref()
                        .and_then(|grid| grid.coords(placement.hex))
                        .is_some_and(|(x, y)| platform_set.contains(&(x, y)))
                })
                .map(|(number, placement)| (number, placement.position[2]))
                .collect();
            if !riders.is_empty() {
                eprintln!(
                    "kdr level {}: lift {key:?} carries {} rider(s) (z follows the platform)",
                    self.level_name,
                    riders.len()
                );
                self.lift_riders.push(LiftRide {
                    lift: key.clone(),
                    offset: full_offset,
                    phase_from,
                    riders,
                });
            }
        }
        let actor = Self::body_of(&self.entities, actor_number)
            .map(|body| body.sys_name.clone())
            .unwrap_or_default();
        eprintln!(
            "kdr level {}: used lift {key:?} -- platform {} (ride {ride:.3}s, {} platform \
             cell(s), sub_437920/sub_437A10)",
            self.level_name,
            if moving_up { "up" } else { "down" },
            platform.len(),
        );
        // A5: `on_use(<объект>[, <кто>])` — тот же сигнал, что у дверей (`kind = 2`).
        crate::logic::pol::runtime::with(&self.assets, |campaign| {
            campaign.object_used(name, Some(&actor));
        });
        self.note_trace(
            "lift",
            Some(actor_number),
            None,
            format!(
                "name={key} up={moving_up} ride={ride:.3} cells={}",
                platform.len()
            ),
        );
        (true, false)
    }

    /// Один кадр жизни пассажиров едущих лифтов ([`LiftRide`]). Z каждого
    /// тела следует за фазой платформы: `z = z_старта + (фаза − phase_from) × ход`.
    /// Запись живёт до конца окна движения; ушедшие с карты тела вычёркиваются, а тело,
    /// СОШЕДШЕЕ с платформы по ходу поездки, довозит свой последний Z до конца — так же
    /// повела бы себя привязанная к клетке высота оригинала: пока клетка едет, едет и
    /// стоящий на ней.
    pub(in crate::level::scene) fn carry_lift_riders(&mut self) {
        let now = self.clock_seconds;
        let mut keep = Vec::with_capacity(self.lift_riders.len());
        for ride in std::mem::take(&mut self.lift_riders) {
            let Some(lift) = self.lifts.get(&ride.lift) else {
                continue;
            };
            let phase = lift.phase_at(now);
            let done = now >= lift.moving_until;
            let dz = (phase - ride.phase_from) * ride.offset;
            let mut riders = ride.riders;
            riders.retain(|&(number, z)| {
                self.try_body_mut(number).map_or(false, |body| {
                    body.position[2] = z + dz;
                    true
                })
            });
            // Визуальная половина: фигурка обязана ехать вместе с телом. Тот же
            // разовый пуш трансформа, каким поворот на месте доезжает до рендера
            // ([`Self::facing_pushes`] → [`Self::take_facing_changes`] →
            // `GpuLevel::set_character_transform_override`): до этой строки Z тела
            // писался только в расстановку, и фигурка оставалась внизу, пока «светящиеся
            // точки» (которые читают позицию расстановки) уезжали наверх.
            if !done {
                for &(number, _) in &riders {
                    self.facing_pushes.insert(number);
                }
            }
            if !done && !riders.is_empty() {
                keep.push(LiftRide { riders, ..ride });
            }
        }
        self.lift_riders = keep;
    }
}

/// Пассажиры одного едущего лифта — тела на клетках платформы в момент
/// юза. Живёт ровно окно движения ([`GameScene::carry_lift_riders`]).
pub(in crate::level::scene) struct LiftRide {
    /// Имя лифта — ключ [`GameScene::lifts`], у него читается фаза.
    pub(in crate::level::scene) lift: String,
    /// Полный ход платформы (верх − низ, из дорожек ключей): им же переписываются рёбра.
    pub(in crate::level::scene) offset: f32,
    /// Фаза в момент юза: `Δz = (фаза − phase_from) × offset`.
    pub(in crate::level::scene) phase_from: f32,
    /// Пассажиры: номер тела и его Z в момент старта.
    pub(in crate::level::scene) riders: Vec<(usize, f32)>,
}
