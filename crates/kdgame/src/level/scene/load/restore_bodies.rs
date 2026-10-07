//! Загрузка сейва: тела карты — логика из файла, фигура — своего тела.
//!
//! Сейв несёт только логику тел (`SaveBody`: номер слота, слово вида, `PopulationPlacement`),
//! рендер и шина пересобираются построением уровня. Номера свежей расстановки и номера сейва
//! совпадают только на нетронутой карте: скриптовые `spawnz`/`disappear`, смерти и переезды
//! отряда раздают первые свободные слоты, и тот же номер в сейве — уже другое тело. Поэтому
//! фигура (и стойки, и шина, и играемое движение) ищется не по номеру, а по ТОМУ ЖЕ телу свежей
//! расстановки (`sys_name`, строка расстановки), а слово вида целиком берётся из файла: оставленный
//! от свежего тела вид (`KIND_VEHICLE` у дрона на месте Джоба) выбрасывал героя из обхода отряда
//! (`KIND_PEOPLE` + сторона 4) и из HUD. Свежие фигуры, не доставшиеся никому (тела, убитые или
//! снятые до сохранения), снимаются со списка рисуемых — иначе они стояли «пустыми» телами без
//! записи и подписи.

use crate::level::scene::*;

/// Рендер-половина свежей записи: всё, чего в файле нет.
struct FreshRender {
    slot: usize,
    sys_name: String,
    record: usize,
    drawn: Option<usize>,
    drawn_parked: Option<(usize, crate::level::gpu::PlacedCharacterInstance)>,
    stance_pools: Option<BodyPools>,
    playing: Option<PlayingAction>,
    bus: observers::ObserverBus<EntityEvent>,
}

impl GameScene {
    /// Полная реставрация раскладки 256 слотов из куска `logic_entities`: каждый слот сейва получает
    /// свою запись (слово вида и логику — из файла), фигуру — от того же тела свежей расстановки;
    /// пустые в сейве слоты свободны. Тело, которого свежая расстановка не знает (скриптовый
    /// `spawnz`), получает фигуру проходом той же скриптовой расстановки по его строке.
    pub(in crate::level::scene) fn restore_saved_bodies(
        &mut self,
        saved: &[crate::logic::saves::SaveBody],
    ) {
        // Свежие записи — целиком из реестра: их номера больше ничего не значат.
        let mut fresh: Vec<FreshRender> = Vec::new();
        for slot in 0..registry::SLOTS {
            if !self.world.entities.is_occupied(slot) {
                continue;
            }
            let body = self.world.entities.erase(slot);
            fresh.push(FreshRender {
                slot,
                sys_name: body.placement.sys_name.clone(),
                record: body.placement.record,
                drawn: body.drawn,
                drawn_parked: body.drawn_parked,
                stance_pools: body.stance_pools,
                playing: body.playing,
                bus: body.bus,
            });
        }
        let mut claimed = vec![false; fresh.len()];
        let mut unmatched: Vec<usize> = Vec::new();
        for body in saved {
            let name = &body.placement.sys_name;
            let pick = |predicate: &dyn Fn(&FreshRender) -> bool| {
                fresh.iter().enumerate().position(|(index, candidate)| {
                    !claimed[index] && candidate.sys_name == *name && predicate(candidate)
                })
            };
            // Сначала то же тело на том же номере, затем та же строка расстановки, затем то же имя.
            let found = pick(&|candidate| candidate.slot == body.number)
                .or_else(|| pick(&|candidate| candidate.record == body.placement.record))
                .or_else(|| pick(&|_| true));
            let word = registry::EntityWord::from_raw(body.word);
            let crew = (body.crew_count > 0)
                .then(|| crate::logic::carrier::CrewStrategy::restore(body.crew_count));
            let (drawn, drawn_parked, stance_pools, playing, bus) = match found {
                Some(index) => {
                    claimed[index] = true;
                    let render = &mut fresh[index];
                    (
                        render.drawn.take(),
                        render.drawn_parked.take(),
                        render.stance_pools.take(),
                        render.playing.take(),
                        std::mem::replace(&mut render.bus, observers::ObserverBus::new()),
                    )
                }
                None => {
                    unmatched.push(body.number);
                    let mut bus = observers::ObserverBus::new();
                    if word.kind() == registry::KIND_PEOPLE {
                        for event in observers::HUMAN_SOUND_STRATEGY_CODES {
                            bus.subscribe(ObserverId::HUMAN_SOUND_STRATEGY, event);
                        }
                    }
                    (None, None, None, None, bus)
                }
            };
            let restored = Body {
                placement: body.placement.clone(),
                drawn,
                drawn_parked,
                stance_pools,
                stock: body.stock.clone(),
                death_strategy: body.death_strategy,
                playing,
                bus,
                carrier: body.carrier,
                crew,
                player_aboard: body.player_aboard,
            };
            self.world
                .entities
                .restore_slot(body.number, word, restored);
        }
        // Фигуры тел, которых в сейве нет (убиты, сняты до сохранения), — со списка рисуемых.
        let orphans: Vec<usize> = fresh
            .iter()
            .zip(&claimed)
            .filter(|(_, &taken)| !taken)
            .filter_map(|(render, _)| render.drawn)
            .collect();
        let orphan_count = orphans.len();
        self.drop_figure_instances(orphans);
        let figured = self.figure_restored_bodies(&unmatched);
        eprintln!(
            "kdr level {}: save restore -- {} body(ies), {} matched to their fresh figure, \
             {} without a fresh counterpart ({} figured by their spawn row), {} orphan figure(s) dropped",
            self.level.name,
            saved.len(),
            saved.len() - unmatched.len(),
            unmatched.len(),
            figured,
            orphan_count,
        );
        self.world.gpu = None;
    }

    /// Снять экземпляры с плотного списка рисуемых и пересчитать номера у всех тел и трупов (тот же
    /// сдвиг, что [`Self::undraw_bodies`], но без записи-владельца).
    fn drop_figure_instances(&mut self, mut instances: Vec<usize>) {
        if instances.is_empty() {
            return;
        }
        instances.sort_unstable();
        instances.dedup();
        let mut characters: Vec<crate::level::gpu::PlacedCharacterInstance> =
            self.world.prepared.characters.to_vec();
        for &instance in instances.iter().rev() {
            if instance < characters.len() {
                characters.remove(instance);
            }
        }
        self.world.prepared.characters = std::sync::Arc::from(characters);
        let shift = |instance: usize| -> Option<usize> {
            if instances.binary_search(&instance).is_ok() {
                None
            } else {
                Some(instance - instances.iter().filter(|&&gone| gone < instance).count())
            }
        };
        let numbers: Vec<usize> = self.body_numbers().collect();
        for number in numbers {
            if let Some(body) = self.world.entities.payload_mut(number) {
                body.drawn = body.drawn.and_then(shift);
            }
        }
        for corpse in self.objects.corpses.iter_mut() {
            let display = corpse.display_mut();
            display.drawn = display.drawn.and_then(shift);
        }
        self.world.gpu = None;
    }

    /// Тела сейва, которых свежая расстановка не знает (поставлены скриптовым `spawnz`): фигуры
    /// строятся тем же проходом скриптовой расстановки по их строке (`sys_name` — ключ `spawnz`,
    /// иначе `label`), временные тела прохода снимаются. Один проход на имя: тела одной строки
    /// делят вид, как при настоящем `spawnz`. Генератор, отряд и ждущий экипаж после проходов — как
    /// до них: это сборка картинки, не событие мира. Возвращает, сколько тел получили фигуру.
    fn figure_restored_bodies(&mut self, numbers: &[usize]) -> usize {
        let rng = self.world.rng;
        let squad_len = self.world.squad.members.len();
        let respawn_crew = std::mem::take(&mut self.world.respawn_crew);
        let mut waiting: Vec<usize> = numbers.to_vec();
        let mut figured = 0usize;
        while let Some(&first) = waiting.first() {
            let Some(placement) = self.try_body(first) else {
                waiting.remove(0);
                continue;
            };
            let name = placement.sys_name.clone();
            let rows: Vec<String> = [name.clone(), placement.label.clone()]
                .into_iter()
                .filter(|row| !row.is_empty())
                .collect();
            let mut progress = false;
            for row in rows {
                let before: BTreeSet<usize> = self.body_numbers().collect();
                if self.script_spawn(&row) == 0 {
                    continue;
                }
                let added: Vec<usize> = self
                    .body_numbers()
                    .filter(|slot| !before.contains(slot))
                    .collect();
                let mut drop: Vec<usize> = Vec::new();
                for slot in added {
                    let donor = self.world.entities.erase(slot);
                    let target = (donor.placement.sys_name == name)
                        .then(|| {
                            waiting
                                .iter()
                                .position(|&number| self.body(number).sys_name == name)
                        })
                        .flatten();
                    match target {
                        Some(position) => {
                            let number = waiting.remove(position);
                            progress = true;
                            if donor.drawn.is_some() {
                                figured += 1;
                            }
                            if let Some(body) = self.world.entities.payload_mut(number) {
                                body.drawn = donor.drawn;
                                body.stance_pools = donor.stance_pools;
                                body.playing = donor.playing;
                                body.bus = donor.bus;
                            }
                        }
                        None => drop.extend(donor.drawn),
                    }
                }
                self.drop_figure_instances(drop);
                if progress {
                    break;
                }
            }
            if !progress {
                // Строки нет (или она ничего не ставит): тело остаётся без фигуры, как раньше.
                eprintln!(
                    "kdr level {}: save restore -- #{first} {name:?} has no spawn row to draw it from",
                    self.level.name
                );
                waiting.retain(|&number| self.body(number).sys_name != name);
            }
        }
        self.world.rng = rng;
        self.world.squad.members.truncate(squad_len);
        self.world.respawn_crew = respawn_crew;
        figured
    }
}
