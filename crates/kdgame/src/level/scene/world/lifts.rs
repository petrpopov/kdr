//! Мир: лифты и их пассажиры.

use crate::level::scene::*;

impl GameScene {
    /// Юз ЛИФТА — `Entity::Toggle` → `ElevatorProperty::Toggle` (`sub_437920`, слот 3 того же интерфейса, что у двери) + слот 6 (`sub_4379C0` → `sub_437A10`, «перестановка клеток между этажами»). Ветка [`Self::apply_object_use`] для имени из [`WorldObjects::lifts`]; двери, контейнеры и терминалы идут мимо.
    /// Сама [`Self::apply_object_use`] — слот 2 `ObjectUseManager` (`sub_567E20`) целиком: проверка (`sub_566F50`), ветка контейнера (`sub_56CD00` -> событие 7 -> окно `sub_5729A0`), дверь (`Entity::Toggle`), опыт, звук, `on_use`. Объект резолвится ПО ИМЕНИ: за время подхода курсор мог уехать, а менеджер оригинала держит имя в `+92`. Ответ: (клик состоялся, открылось ли окно-хранилище); отказ проверки даёт `false`, всё прочее `true`. Экран ставит вызывающий, которому нужен весь `&mut self`.
    /// * флип состояния + фаза: `Toggle` лифта инвертирует байт и ведёт фазу тем же `SetAnim` (`sub_426BD0`): цель `1 − round(фаза)`, окно `|Δ|·клип + 0.2` — та же арифметика, что у [`Doors::toggle`] ([`doors::Door::start_move`]);
    /// * перестановка клеток: платформа ([`doors::LiftGroup::platform`]) получает высоту целевого этажа, рёбра переписываются правилом 0.6 ([`doors::write_lift_edges`]): соединены с соседями разницы высот не больше [`doors::LIFT_STEP_TOLERANCE`]. Высоты этажей — из дорожек ключей размещения (`t=0` низ, `t=длительность` верх; `sub_440100`), надбавка = `верх − низ`; визуально платформа едет дорожкой ([`Self::door_part_pushes`] пушит матрицу на фазе, как у створок).
    /// ⚠️ «Зажатие» не подтверждено дизассемблером: повторный юз до конца окна движения ПРОДОЛЖАЕТ текущее движение, а не инвертирует его (так ответил бы и занятый до дедлайна `UseActivity` оригинала).
    pub(in crate::level::scene) fn use_lift(
        &mut self,
        name: &str,
        actor_number: usize,
    ) -> (bool, bool) {
        let key = name.to_ascii_lowercase();
        let now = self.world.clock_seconds;
        // «Зажатие»: движение ещё идёт — юз продолжается, состояние не трогает.
        if self
            .objects
            .lifts
            .get(&key)
            .is_some_and(|lift| now < lift.moving_until)
        {
            eprintln!(
                "kdr level {}: used lift {key:?} while it is moving -- the ride continues \
                 (UseActivity busy, UNRESOLVED hold)",
                self.level.name
            );
            return (true, false);
        }
        let (ride, platform, phase_from) = match self.objects.lifts.get_mut(&key) {
            Some(lift) => {
                // ≙ sub_437920: флип флага, затем фаза к цели (1 − round(фаза)).
                lift.open = !lift.open;
                // Фаза ДО старта: от неё считается подъём пассажиров (см. `LiftRide`).
                let phase_from = lift.phase_at(now);
                let target = 1.0 - lift.phase_at(now).round();
                let ride = lift.start_move(target, now);
                let platform = self
                    .objects
                    .lift_cells
                    .group(&key)
                    .map(|group| group.platform.clone())
                    .unwrap_or_default();
                (ride, platform, phase_from)
            }
            None => return (false, false),
        };
        // Высоты этажей — из дорожек размещения; нет дорожек — лифт без второго этажа, перестановка вырождается в «остался внизу» (надбавка 0).
        let full_offset = self
            .objects
            .anim_parts
            .iter()
            .find(|part| part.name == key)
            .map_or(0.0, |part| {
                let low = part.tracks.sample_translation(0.0)[2];
                let high = part.tracks.sample_translation(part.tracks.duration())[2];
                high - low
            });
        let moving_up = self
            .objects
            .lifts
            .get(&key)
            .is_some_and(|lift| lift.phase_at(now + ride) > 0.5);
        // Перестановка клеток НА целевой этаж (`sub_437A10`): высота клеток платформы меняется СРАЗУ в ОБЕИХ сетках — sealed (рёбра/волны пути) и сырой (пики курсора, гекс размещения). Сдвиг только «пола» при сравнении рёбер оставлял клетки внизу: платформа рассыпалась на изолированные клетки, путь наверх закрывался, пик сверху не находил лифт.
        let delta = if moving_up { full_offset } else { -full_offset };
        if delta.abs() > f32::EPSILON {
            if let Some(sealed) = self.world.sealed_grid.as_mut() {
                doors::move_lift_cells(sealed.door_edges_mut(), &platform, delta);
            }
            if let Some(grid) = self.world.grid.as_mut() {
                doors::move_lift_cells(grid, &platform, delta);
            }
        }
        if let Some(sealed) = self.world.sealed_grid.as_mut() {
            doors::write_lift_edges(sealed.door_edges_mut(), &platform);
            self.overlay.dirty = true;
        }
        // Якорный кеш оверлея ([`GridOverlay::anchored`]) держит волну и слой гексов от СТАРОЙ геометрии: после перестановки клеток он обязан умереть сразу, а не при смене якоря, иначе игрок видит над платформой пустоту и кликает в клетки за её краем.
        self.overlay.anchored = None;
        // Тела на клетках платформы ЕДУТ С НЕЙ: их Z ведёт фаза тем же ходом, что матрицу платформы ([`Self::carry_lift_riders`], каждый кадр окна движения). Сошедшие и исчезнувшие тела вычёркиваются.
        if full_offset.abs() > f32::EPSILON && !platform.is_empty() {
            let platform_set: std::collections::HashSet<(usize, usize)> =
                platform.iter().copied().collect();
            let riders: Vec<(usize, f32)> = self
                .bodies()
                .filter(|(_, placement)| {
                    self.world
                        .sealed_grid
                        .as_ref()
                        .and_then(|grid| grid.coords(placement.hex))
                        .is_some_and(|(x, y)| platform_set.contains(&(x, y)))
                })
                .map(|(number, placement)| (number, placement.position[2]))
                .collect();
            if !riders.is_empty() {
                eprintln!(
                    "kdr level {}: lift {key:?} carries {} rider(s) (z follows the platform)",
                    self.level.name,
                    riders.len()
                );
                self.objects.lift_riders.push(LiftRide {
                    lift: key.clone(),
                    offset: full_offset,
                    phase_from,
                    riders,
                });
            }
        }
        let actor = Self::body_of(&self.world.entities, actor_number)
            .map(|body| body.sys_name.clone())
            .unwrap_or_default();
        eprintln!(
            "kdr level {}: used lift {key:?} -- platform {} (ride {ride:.3}s, {} platform \
             cell(s), sub_437920/sub_437A10)",
            self.level.name,
            if moving_up { "up" } else { "down" },
            platform.len(),
        );
        // `on_use(<объект>[, <кто>])` — тот же сигнал, что у дверей (`kind = 2`).
        crate::logic::pol::runtime::with(&self.level.assets, |campaign| {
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

    /// Один кадр жизни пассажиров едущих лифтов ([`LiftRide`]): Z тела следует за фазой платформы, `z = z_старта + (фаза − phase_from) × ход`. Запись живёт до конца окна движения; тело, СОШЕДШЕЕ с платформы по ходу поездки, довозит свой последний Z до конца — как привязанная к клетке высота оригинала: пока клетка едет, едет и стоящий на ней.
    pub(in crate::level::scene) fn carry_lift_riders(&mut self) {
        let now = self.world.clock_seconds;
        let mut keep = Vec::with_capacity(self.objects.lift_riders.len());
        for ride in std::mem::take(&mut self.objects.lift_riders) {
            let Some(lift) = self.objects.lifts.get(&ride.lift) else {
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
            // Визуально фигурка едет вместе с телом: тот же разовый пуш трансформа, каким поворот на месте доезжает до рендера ([`CharacterOutbox::facing`] → [`Self::take_facing_changes`] → `GpuLevel::set_character_transform_override`). Иначе Z писался бы только в расстановку, и фигурка оставалась бы внизу, пока «светящиеся точки» (читают позицию расстановки) уезжали наверх.
            if !done {
                for &(number, _) in &riders {
                    self.outbox.facing.insert(number);
                }
            }
            if !done && !riders.is_empty() {
                keep.push(LiftRide { riders, ..ride });
            }
        }
        self.objects.lift_riders = keep;
    }
}

/// Пассажиры одного едущего лифта — тела на клетках платформы в момент юза. Живёт ровно окно движения ([`GameScene::carry_lift_riders`]).
pub(in crate::level::scene) struct LiftRide {
    /// Имя лифта — ключ [`WorldObjects::lifts`], у него читается фаза.
    pub(in crate::level::scene) lift: String,
    /// Полный ход платформы (верх − низ, из дорожек ключей): им же переписываются рёбра.
    pub(in crate::level::scene) offset: f32,
    /// Фаза в момент юза: `Δz = (фаза − phase_from) × offset`.
    pub(in crate::level::scene) phase_from: f32,
    /// Пассажиры: номер тела и его Z в момент старта.
    pub(in crate::level::scene) riders: Vec<(usize, f32)>,
}
