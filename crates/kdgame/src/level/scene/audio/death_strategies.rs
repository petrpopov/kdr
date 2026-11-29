//! Звук: реакции на гибель (стратегии смерти) и получатели опыта.

use crate::level::scene::*;

impl GameScene {
    /// `RespawnerDeadList` слышит оповещение `3` шины менеджера, как и кампания выше: `{ДИЗ 0x518BF9: push 3}` стоит ДО стратегии гибели (`{ДИЗ 0x518C14}`), тело ещё в реестре, вещи целы.
    /// Три приёмника одной смерти у оригинала (`sub_579DF0` — обёртка с гейтом suppress, `[ДИЗ 0x579DF6: cmp dword ptr [edx+8], 0]`; единственный рассыльщик шлёт suppress = 0, `{ДИЗ 0x518BF9: push 0}`):
    /// * счётчик рядовых — `sub_57A1A0`: поиск записи по `(people, label, zone)` и поколению (событие 4 спит **{ВЕЩ}**); при совпадении `++` (`{ДИЗ 0x57A35C}`), при промахе ничего. У приехавшего отряда строки таблицы нет ([`crate::logic::squad::land`]), так свои отсекаются; гейт по стороне игрока — вторая половина того же отсечения;
    /// * поимённый торговец — `sub_579670`: слот 6 сущности ≠ 0 (секция `Traders`) → имя в множество;
    /// * поимённый герой — `sub_5795E0`: слот 5 ≠ 0 (секция `People`) и сторона ∈ {1, 4, 5}; свои (4) здесь ловятся, как у оригинала — [`crate::logic::kills::DeadHeroes`].
    pub(in crate::level::scene) fn respawner_hears_a_death(&mut self, arg: EventArg) {
        let EventArg::Death { victim, .. } = arg else {
            return;
        };
        // Тело ещё живо в реестре: стратегия гибели идёт следом (`{ДИЗ 0x518C14}`).
        let Some(placement) = self.try_body(victim) else {
            return;
        };
        let from_a_table_row = placement.record != 0;
        let player_side = turn::side_of_team(&placement.team) == Some(turn::Side::Player);
        let section = placement.section;
        let people = placement.sys_name.clone();
        let label = placement.label.clone();
        let zone = placement.spawn_zone.clone();
        let hero_side = crate::logic::kills::DeadHeroes::is_hero_side(section, &placement.team);
        let level = self.level.name.clone();
        // Диагностика: ключ поиска записи счётчика и результат; разрыв звена видно в run.log.
        let counted = crate::logic::kills::with(|kills| {
            // 1) Счётчик рядовых. Запись рождается по ЗАПРОСУ РАССТАНОВКИ, не смертью: нет записи — OnDeath ничего не делает.
            let counted = if from_a_table_row && !player_side {
                let found = kills.counters.on_death(&people, &label, &zone);
                if !found {
                    eprintln!(
                        "kdrport level {level}: kill counter MISS -- {}.{}/{} \
                         (записи нет: строка не ставилась в этой партии)",
                        people, label, zone
                    );
                }
                found
            } else {
                false
            };
            // 2) Поимённый торговец (`sub_579670`).
            if section == Section::Traders {
                kills.dead_traders.record_death(&people);
            }
            // 3) Поимённый герой (`sub_5795E0`): сторона {1, 4, 5}.
            if hero_side {
                kills.dead_heroes.record_death(&people);
            }
            counted
        });
        if counted {
            eprintln!(
                "kdrport level {level}: kill counter on_death -- {}.{}/{} учтён",
                people, label, zone
            );
        }
    }

    /// Опыт за убийство и штраф морали при смерти — третий приёмник оповещения `3`, тело `sub_50F7F0` (обработчик типа `3` в `sub_5106A0`):
    /// 1. штраф моралью всем одноимённым: `sub_5274C0`, величина `trunc((1 − fibre) × (−40))` (`{ДАН 0x703F10 = 40}`), зажим `[0, morale_max]` (`sub_514480`). Жертва ещё в реестре (`{ДИЗ 0x518BF9}` против `{ДИЗ 0x518C14}`) и штрафуется тоже; `слот 7 != 0` отсекает технику;
    /// 2. опыт за жертву, если убийца есть и его сторона 4 (хвост `sub_50F7F0`), правило `sub_526770` — [`experience::share_kill_exp`](crate::logic::experience::share_kill_exp).
    ///    ⛔ Нет двух хвостов оригинала: сигнал `team_got_exp` (`{ДИЗ 0x5267A3..0x526807}`) и `lgc_death` — в шипнутых `Scripts/` на них нет ни одного триггера, эмит без потребителя был бы мёртвым кодом.
    pub(in crate::level::scene) fn experience_hears_a_death(&mut self, arg: EventArg) {
        let EventArg::Death { victim, killer } = arg else {
            return;
        };
        // Цена жертвы: `sub_50F7F0` берёт колонку опыта слотом 5 (человек) или 7 (техника) — снимок [`PopulationPlacement::exp_for_kill`].
        let Some(victim_placement) = self.try_body(victim) else {
            return;
        };
        let victim_name = victim_placement.sys_name.clone();
        let victim_display = victim_placement.display_name.clone();
        let victim_exp = victim_placement.exp_for_kill;
        let victim_hex = victim_placement.hex;

        // `lgc_death` — первый шаг `sub_50F7F0`: «%s: Смерть.» собирается `sub_492000` с именем из `sub_52B5B0` (`{ДИЗ 0x50F84F: push 'lgc_death'}` → `sub_5230E0` → `sub_492000` → `0x50F8B7: call 0x56E350`) и уходит в ленту (`sub_56E350` ≙ [`Self::post_message`]). Имя — [`PopulationPlacement::display_name`]. Гейтов нет: печатается сама смерть, один отправитель (оповещение `3`).
        self.post_message(str_res::format1(
            self.level.strings.get("lgc_death"),
            &victim_display,
        ));

        // 1) Штраф морали одноимённым живым людям, включая жертву.
        let same_named: Vec<usize> = self
            .bodies()
            .filter(|(_, placement)| {
                placement.section == Section::People
                    && placement.corpse.is_none()
                    && placement.sys_name == victim_name
            })
            .map(|(number, _)| number)
            .collect();
        let factor = self.level.unit_inv_extra().friendly_death_morale_factor;
        for body in same_named {
            let fibre = self.try_body(body).map_or(0.0, |placement| placement.fibre);
            let penalty = crate::logic::experience::morale_penalty(fibre, factor);
            let applied = self
                .try_body_mut(body)
                .and_then(|placement| placement.experience.as_mut())
                .map(|experience| {
                    experience.apply_morale_delta(penalty);
                    experience.morale
                });
            if let Some(morale) = applied {
                self.note_trace(
                    "morale",
                    None,
                    Some(body),
                    format!("delta={penalty} morale={morale}"),
                );
            }
        }

        // 2) Опыт: только если убийца есть и его сторона — игрок (`sub_516670(убийца) == 4`).
        let Some(killer) = killer else {
            return;
        };
        let killer_is_player_side = self.try_body(killer).is_some_and(|placement| {
            turn::side_of_team(&placement.team) == Some(turn::Side::Player)
        });
        if !killer_is_player_side {
            return;
        }

        // `team_got_exp` печатается ВНУТРИ раздачи `sub_526770` ДО распределения (текст собирает `sub_492000`; `{ДИЗ 0x5267A3..0x526807}`, `0x526807: call 0x56E350` раньше цикла начисления). Гейты: величина ≠ 0 (`{ДИЗ 0x526798: test esi,esi; je 0x52690A}` — при нуле не делается ничего; порт даёт пустой [`share_kill_exp`]) и сторона убийцы 4 (`{ДИЗ 0x5267AD: cmp eax, 4}`).
        if victim_exp != 0 {
            self.post_message(str_res::format1(
                self.level.strings.get("team_got_exp"),
                &victim_exp.to_string(),
            ));
        }

        // «Персона» убийцы (`edi` в `sub_526770`): у человека слот 5 непуст; у техники берётся из экипажа (`sub_516360` — «кто за рулём»).
        let killer_has_person = self.try_body(killer).is_some_and(|placement| {
            placement.section == Section::People || self.driver_of(killer).is_some()
        });
        // Члены стороны убийцы — живые люди той же стороны (фильтр `sub_5205F0`: kind 0x100, состояние 0x3B0000). Умирающий от своих в момент оповещения `3` ещё числится живым и получает долю.
        let members: Vec<usize> = self
            .bodies()
            .filter(|(_, placement)| {
                placement.section == Section::People
                    && placement.corpse.is_none()
                    && turn::side_of_team(&placement.team)
                        == self
                            .try_body(killer)
                            .and_then(|k| turn::side_of_team(&k.team))
            })
            .map(|(number, _)| number)
            .collect();

        let shares = crate::logic::experience::share_kill_exp(
            victim_exp,
            killer,
            killer_has_person,
            &members,
        );
        // Клон порогов, чтобы `give` не держал `&self` вместе с `try_body_mut`.
        let thresholds = self.level.level_thresholds.clone();
        for share in shares {
            let rise = self
                .try_body(share.body)
                .map_or(0, |placement| placement.levelup_rise);
            let level = self
                .try_body_mut(share.body)
                .and_then(|placement| placement.experience.as_mut())
                .and_then(|experience| experience.give(&thresholds, share.delta, rise));
            if let Some((old_level, new_level)) = level {
                // ≙ [0x5141EA]: раздача подняла уровень — cue 25.
                self.play_levelup_if_raised(share.body, level);
                self.note_trace(
                    "levelup",
                    Some(share.body),
                    Some(victim_hex),
                    format!("level {old_level} -> {new_level}"),
                );
            }
            self.note_trace(
                "experience",
                Some(killer),
                Some(share.body),
                format!("delta={} victim={victim_name}", share.delta),
            );
        }
    }

    /// `StrategyDetail::HumanSoundStrategy` ≙ `sub_583800` — `switch` по коду события, каждая ветка переводит код в номер реплики `sounds.txt`.
    /// `{ПСК}` разбор ветвей `sub_583800`: коды `0x2C`/`0x2D`/`0x2E`/`0x2F` дают подключи `dismiss:`/`leave:`/`come:`/`new:` строки `teammate` независимо `{ДИЗ 0x528BF0…0x528C65}`.
    /// Ветки `sub_583800` для шестнадцати кодов сведены к данным ([`sound::event_voice`], дамп таблицы `0x683E68`), реплика идёт через арбитраж `sub_444510` ([`sound::SoundBridge::play_body_cue`]). Играется только при живом отправителе кода: `44`–`47` (смена отряда), `51` (машина без водителя), `39`/`38` ([`Self::apply_bullet_arrival`]), `40` (приказ идти). Остальные коды порт не шлёт — вслух, без фиктивных рассылок.
    /// Два гейта обработчика перенесены сюда: `case 19` — только сторона игрока (`{ПСК} sub_583800: sub_516670(..) == 4`); `case 38` — только если payload враждебен стрелку (`{ПСК} sub_583800: sub_5767A0(отношения, я, payload)` ≙ [`Self::hostile_between`]), без груза реплики нет, как у оригинала.
    pub(in crate::level::scene) fn human_sound_strategy(
        &mut self,
        body: usize,
        code: EntityEvent,
        arg: EventArg,
    ) {
        // Четыре реплики отряда — единственная ПОСЛЕДОВАТЕЛЬНАЯ очередь звука: `sub_444510` для ключей 19–22 зовёт `sub_449DA0`, не общую ветку приоритета.
        match code {
            EntityEvent::TEAMMATE_DISMISS => {
                return self.play_teammate_voice(body, sound::TEAMMATE_DISMISS);
            }
            EntityEvent::TEAMMATE_LEAVE => {
                return self.play_teammate_voice(body, sound::TEAMMATE_LEAVE);
            }
            EntityEvent::TEAMMATE_COME => {
                return self.play_teammate_voice(body, sound::TEAMMATE_COME);
            }
            EntityEvent::TEAMMATE_NEW => {
                return self.play_teammate_voice(body, sound::TEAMMATE_NEW);
            }
            _ => {}
        }
        let line = match code.raw() {
            19 => {
                let player_side = self.try_body(body).is_some_and(|placement| {
                    turn::side_of_team(&placement.team) == Some(turn::Side::Player)
                });
                if !player_side {
                    return;
                }
                sound::event_voice(19)
            }
            38 => {
                let EventArg::Target { body: target } = arg else {
                    return;
                };
                if !self.hostile_between(body, target) {
                    return;
                }
                sound::event_voice(38)
            }
            raw => sound::event_voice(raw),
        };
        let Some(line) = line else {
            return;
        };
        self.play_bank_voice(body, line);
    }

    /// Реплика банка тела через арбитраж приоритета `sub_444510`; «кому», «какая строка» и «плоская ли» приходят готовыми ([`sound::VoiceLine`], [`sound::event_voice`]). Схема ищется по `sys_name` тела, как в [`Self::play_voice`]; приоритет — колонка `Priority` ([`sound::SoundSchemes::priority`]), откуда его берёт `sub_447440`.
    pub(in crate::level::scene) fn play_bank_voice(&mut self, body: usize, line: sound::VoiceLine) {
        if self.inflight.brawl_presentation_hidden {
            return;
        }
        let Some((scheme, position)) = self
            .try_body(body)
            .map(|placement| (placement.sys_name.clone(), placement.position))
        else {
            return;
        };
        let Some(cue) = self
            .voices
            .schemes
            .cue_with_key(&scheme, line.row, line.subkey)
        else {
            return;
        };
        let Some(cue) = self.yolo_background_cue(body, &line, cue) else {
            return;
        };
        let priority = self.voices.schemes.priority(line.row);
        self.audio.sound.note_voice_event(line.row);
        self.audio
            .sound
            .play_body_cue(body, &scheme, &cue, priority, position, line.flat, false);
    }

    /// {ОТСТ решение владельца} Опции порта (вкладка «Звук», выключателя YOLO не спрашивают): ползунки шанса фоновых реплик (lazy, приказ, промах) и «одна фоновая за раз». Множитель стоит на проценте клетки, перед броском `sub_445AD0`; остальной путь `sub_444510` не тронут. Умолчания (100 %, галка снята) — как у оригинала. Строка не фоновая — `cue` возвращается как был; `None` — реплику не начинать (кто-то уже говорит).
    fn yolo_background_cue(
        &self,
        body: usize,
        line: &sound::VoiceLine,
        mut cue: sound::SoundCue,
    ) -> Option<sound::SoundCue> {
        let player_side = self.try_body(body).is_some_and(|placement| {
            turn::side_of_team(&placement.team) == Some(turn::Side::Player)
        });
        let Some(key) = sound::background_voice_key(line.row, player_side) else {
            return Some(cue);
        };
        if crate::core::config::registry_flag(crate::core::config::VOICE_ONE_AT_A_TIME_KEY)
            && self.audio.sound.voice_busy()
        {
            return None;
        }
        cue.percent = sound::scale_percent(cue.percent, crate::core::config::registry_int(key));
        Some(cue)
    }

    /// `StrategyDetail::VisSndPlayer` — слот 1 SpectatorObserver'а (`sub_583BF0`, подписка `sub_57FE40`):
    /// тело впервые ВИДИТ сущность. `{ПСК sub_583BF0}`: номер ищется в карте «уже отреагированных» (`+16`),
    /// новый вставляется ДО остального (повтор молчит); цель враждебна (`sub_5767A0` ≙ [`Self::hostile_between`])
    /// и сумма `danger_points` видимых врагов (`sub_57FF60` ≙ [`Self::visible_danger_points`]; `sub_57FF60`
    /// ходит по `visible`) не выросла против `+8` — «enemy sighted» (ключ `4`), иначе `treatment low/med/high`
    /// по порогам `sub_5816F0` (30/80); схема цели `stripper`/`high_stripper` (`sub_581FA0`, `0x7071A4`/`A8`) — ключ `5`.
    /// ОТСТУПЛЕНИЕ: оригинал слушает переходы ячеек видимости на каждом теле; порт — два события
    /// ([`Self::observe_squad_sight`] отряд, [`Self::interrupt_walk_on_new_enemy`] любой ходок). `newly` — ставшие видимыми.
    pub(in crate::level::scene) fn vis_snd_player_notices(
        &mut self,
        observer: usize,
        newly: &[usize],
        visible: &[usize],
    ) {
        let mut events: Vec<(usize, sound::VoiceLine)> = Vec::new();
        for entity in newly {
            if !self.voices.first_sighting(observer, *entity) {
                continue;
            }
            if self.hostile_between(observer, *entity) {
                let danger = self.visible_danger_points(observer, visible);
                events.push((observer, self.voices.enemy_sighted_voice(observer, danger)));
            }
            let is_pretty_girl = self
                .try_body(*entity)
                .is_some_and(|placement| sound::is_pretty_girl_scheme(&placement.sys_name));
            if is_pretty_girl {
                events.push((observer, two_d_voice(sound::EVENT_PRETTY_GIRL)));
            }
        }
        // Реплики разных героев не звучат разом: в очередь, играет по одной ([`Self::pump_sighting_voices`]).
        for (body, line) in events {
            self.queue_sighting_voice(body, line);
        }
    }

    /// Поставить реплику видимости в очередь: у ОДНОГО тела в очереди не больше одной реплики. {ДИЗ sub_444510} у оригинала реакции на всех ставших видимыми звучат сразу через арбитраж приоритета: пока тело говорит, следующая его реплика не начинается и пропадает, а не ждёт. Очередь порта нужна только разным героям ({ВЫВ} факт владельца «по очереди»); без этого правила волна из 35 боевиков (`plaza_1` ВЗ) копила у Бика-22 десятки «замечен враг» подряд, по одной каждые 2–3 с. Новая реплика тела вытесняет ждущую, только если её приоритет (`Priority` схемы, как у `sub_447440`) выше: «treatment» сильнее «enemy sighted».
    pub(in crate::level::scene) fn queue_sighting_voice(
        &mut self,
        body: usize,
        line: sound::VoiceLine,
    ) {
        let priority = self.voices.schemes.priority(line.row);
        let schemes = &self.voices.schemes;
        match self
            .voices
            .pending_sightings
            .iter_mut()
            .find(|(waiting, _)| *waiting == body)
        {
            Some(slot) => {
                if priority > schemes.priority(slot.1.row) {
                    slot.1 = line;
                }
            }
            None => self.voices.pending_sightings.push_back((body, line)),
        }
    }

    /// Раз в кадр: пока кто-то из тел говорит, реплики видимости ждут; освободилось — из очереди берётся СЛУЧАЙНАЯ (бросок общего `rand()`, как у оригинала; одна реплика не бросает) и играется через [`Self::play_bank_voice`]. {ВЫВ} факт владельца: «замечен враг» нескольких героев звучит по очереди в случайном порядке; шансы и выбор фраз внутри `play_body_cue` не тронуты.
    pub(in crate::level::scene) fn pump_sighting_voices(&mut self) {
        while !self.voices.pending_sightings.is_empty() && !self.audio.sound.voice_busy() {
            let len = self.voices.pending_sightings.len();
            let pick = if len > 1 {
                crate::logic::rng::crt_rand() as usize % len
            } else {
                0
            };
            let Some((body, line)) = self.voices.pending_sightings.remove(pick) else {
                return;
            };
            let before = self.audio.sound.voice_log().len();
            self.play_bank_voice(body, line);
            // Не заиграло (кубик, нет файла) — очередь идёт дальше в том же кадре; заиграло — ждём конца.
            if self.audio.sound.voice_log().len() != before {
                return;
            }
        }
    }

    /// `sub_57FF60` ≙: сумма `danger_points` ВИДИМЫХ врагов наблюдателя (питает «enemy sighted» →
    /// «treatment»). `{ПСК sub_57FF60}`: `if (sub_516670(я) != 4) return 0` — считается ТОЛЬКО для
    /// стороны игрока, у прочих ноль (эскалация недостижима). Оригинал обходит видимые строки
    /// матрицы (`sub_554EF0`/`sub_555370`/`sub_5556A0`), порт берёт готовый `visible` события.
    pub(in crate::level::scene) fn visible_danger_points(
        &self,
        observer: usize,
        visible: &[usize],
    ) -> i32 {
        let player_side = self.try_body(observer).is_some_and(|placement| {
            turn::side_of_team(&placement.team) == Some(turn::Side::Player)
        });
        if !player_side {
            return 0;
        }
        visible
            .iter()
            .copied()
            .filter(|&entity| self.hostile_between(observer, entity))
            .map(|entity| self.try_body(entity).map_or(0, |body| body.danger_points))
            .sum()
    }

    /// `StrategyDetail::ShootSndPlayer`, case `6` шины игры (`sub_5833B0`, рассылка — хвост `sub_5BA080`/`sub_5BE9C0` через `sub_5BAF80`): выстрел произведён, груз `{стрелявший, цель}`.
    /// `{ПСК sub_5833B0}`: ЦЕЛЬ говорит «under fire» (ключ `10`) — и при промахе тоже, груз несёт цель менеджера, не результат. Стрелявший ведёт запись: та же цель ставит бит «снова та же» (`+8 |= 8`), иная чистит биты «снова»/«попал» и перезаписывает цель (`&= ~12`, `+16 = цель`).
    pub(in crate::level::scene) fn shoot_snd_player_under_fire(
        &mut self,
        shooter: usize,
        target: usize,
    ) {
        self.play_bank_voice(target, two_d_voice(sound::EVENT_UNDER_FIRE));
        self.voices.record_shot_target(shooter, target);
    }

    /// `StrategyDetail::ShootSndPlayer`, case `1` шины игры (`sub_583240`): взрыв выстрела, груз `{стрелявший, кого догнал, точка, имя эффекта}`.
    /// `{ПСК sub_583240}`: для СОБСТВЕННОГО взрыва (`груз[0] == я`; у порта прилёт всегда внутри живой активности) — взрыв на записанной цели ставит бит «попал» (`+8 |= 4`); имя эффекта `"hit_large_plasma_explosion"` (глобал `0x7071AC`, [`sound::TERMOPLASMA_EXPLOSION_EFFECT`]) — стрелявший говорит «saw termoplasma exlosion» (ключ `29`). Видимость точки не моделируется: взрыв собственный и в клетке цели.
    pub(in crate::level::scene) fn shoot_snd_player_explosion(
        &mut self,
        shooter: usize,
        hit_target: Option<usize>,
        effect: &str,
    ) {
        let termoplasma = effect == sound::TERMOPLASMA_EXPLOSION_EFFECT;
        self.voices.record_explosion_hit(shooter, hit_target);
        if termoplasma {
            self.play_bank_voice(shooter, two_d_voice(sound::EVENT_SAW_TERMOPLASMA));
        }
    }

    /// `StrategyDetail::ShootSndPlayer`, case `3` шины игры (`sub_5832E0`): кто-то умер, груз `{жертва, убийца, 0}` (рассылка `sub_518BC0`).
    /// `{ПСК sub_5832E0}`, порядок веток важен:
    /// * разрыв (`sub_547660(.., 19)` → `sub_546540` даёт ключ банка `24` = «enemy exploded», не «enemy died»): жертва разорвана (бит `0x200000` от `sub_584D60`, у порта `torn_apart`) ∧ враждебна наблюдателю ∧ он её видит (`sub_554F60`);
    /// * позиционная (`sub_547660(.., 18)` → ключ `23`, «enemy died 3d:», только если разрыв не сыграл): убийца — сам наблюдатель ∧ в состоянии стрельбы (`sub_633800(entity+48)`, у порта [`CombatInFlight::shot`]) ∧ жертва враждебна.
    ///   Слушает каждое тело со схемой, в порядке номеров; реплики независимых банков друг друга не глушат.
    pub(in crate::level::scene) fn shoot_snd_player_hears_a_death(
        &mut self,
        victim: usize,
        killer: Option<usize>,
        torn_apart: bool,
    ) {
        // Гейт «стреляю» — `sub_633800(entity+48)`: убийство засчитывается стрелку, пока его активность жива (у порта — окно прилётов). Гранатой (`detonate_grenade`) сюда не попадает: держит ли её активность флаг `+48`, корпус не снял — молчание честнее выдумки.
        let shooting_now = self.inflight.arrivals_live == killer;
        let observers: Vec<usize> = self
            .bodies()
            .filter(|&(_index, placement)| !placement.is_gone())
            .map(|(index, _)| index)
            .collect();
        let mut events: Vec<(usize, sound::VoiceLine)> = Vec::new();
        for observer in observers {
            // Враждебность БЕЗ гейта «жив» ([`Self::hostile_between_alive_or_dead`]): оповещение `3` уходит по жертве с нулевыми ОЗ, `sub_5767A0` это не волнует.
            if torn_apart
                && self.hostile_between_alive_or_dead(observer, victim)
                && self.sees_any_matching(observer, |other| other == victim)
            {
                events.push((observer, sound::enemy_exploded_voice()));
                continue;
            }
            if killer == Some(observer)
                && shooting_now
                && self.hostile_between_alive_or_dead(observer, victim)
            {
                events.push((
                    observer,
                    sound::VoiceLine {
                        row: sound::EVENT_ENEMY_DIED,
                        subkey: sound::ENEMY_DIED_3D,
                        flat: false,
                    },
                ));
            }
        }
        for (body, line) in events {
            self.play_bank_voice(body, line);
        }
    }

    /// `ActivityStatusSender` (`sub_5C1130`/`sub_5C11D0`) — код сущности `43` с грузом `{1}`: активность СТРЕЛЬБЫ закончилась. У оригинала это любая активность; здесь звонит только выстрел, прочие идут в [`Self::shoot_voice_other_activity`].
    /// `{ПСК sub_583B20}`: при бите «снова та же цель» и без бита «попал» счётчик промахов растёт, иначе сбрасывается; третий подряд — «critical miss» (ключ `9`) и сброс.
    pub(in crate::level::scene) fn shoot_snd_player_activity_finished(&mut self, shooter: usize) {
        if self.voices.finish_shot(shooter) {
            self.play_bank_voice(shooter, two_d_voice(sound::EVENT_CRITICAL_MISS));
        }
    }

    /// Хвост того же `sub_583B20` для не-стрелковых активностей: старт ходьбы кладёт в флаги слово `1` (`*(this+1) = 1` затирает биты «снова»/«попал»), завершение без этих битов сбрасывает счётчик промахов. Между стартом и завершением ходьбы стрелковых событий нет, поэтому порт делает обе правки разом — на старте ходьбы (и броска гранаты).
    pub(in crate::level::scene) fn shoot_voice_other_activity(&mut self, body: usize) {
        self.voices.reset_shoot_flags(body);
    }

    /// Наблюдатель `ObserverId::CAMPAIGN_DEATHS`: кампании узнают о смерти по шине в тот же момент, что у оригинала.
    /// `{ДИЗ 0x518BF9: push 3}` стоит между оповещением `6` и стратегией гибели (`{ДИЗ 0x518C14: call eax}`), то есть до снятия вещей с тела.
    /// `killer` есть только у смерти с хозяином: `on_kill` значит «убила СТОРОНА ИГРОКА» `{ДИЗ 0x5D0197: call 0x516670; 0x5D019C: cmp eax, 4}`. Оба «пустых» сторожа оригинала (`0x5D0172` пустое имя убийцы, `0x5D0191` убийцы нет в реестре) выпадают из поиска ниже сами.
    pub(in crate::level::scene) fn campaign_hears_a_death(&mut self, arg: EventArg) {
        let EventArg::Death { victim, killer } = arg else {
            return;
        };
        let killed_by_player_side =
            killer
                .and_then(|killer| self.try_body(killer))
                .is_some_and(|killer| {
                    !killer.sys_name.is_empty()
                        && turn::side_of_team(&killer.team) == Some(turn::Side::Player)
                });
        // Кампании нужно ещё и ГДЕ он упал: `sub_5D0020` берёт место самой жертвы (`sub_546990`), не центр клетки — погибший на ходу стоит между клетками.
        let Some((sys_name, died_at)) = self
            .try_body(victim)
            .map(|placement| (placement.sys_name.clone(), placement.position))
        else {
            return;
        };
        // Шов наблюдения порядка: оповещение `3` стоит МЕЖДУ кодом `6` и стратегией гибели (`{ДИЗ 0x518BF9}` против `{ДИЗ 0x518C14}`), слот 3 ещё не отработал.
        // Журнал рассылок знает лишь их относительный порядок, не место вызова стратегии, поэтому отметка берёт независимый признак — счётчик отработавших стратегий. `corpse.is_none()` был бы вечным `true` (тем же выражением взведён сторож рассылки) — проверка тавтологии.
        self.bus.death_notice_after_strategies = Some(self.bus.death_strategies_run);
        crate::logic::pol::runtime::with(&self.level.assets, |campaign| {
            campaign.body_died(&sys_name, killed_by_player_side, died_at);
        });
    }

    /// `EnemyDetector` слышит оповещение `3` шины менеджера — слот 1 `sub_575330` (`[ДИЗ 0x518BF9:
    /// push 3]` ДО стратегии гибели `{ДИЗ 0x518C14}`); синглтон `dword_710E5C`, ctor `sub_573B50`,
    /// груз `{жертва, убийца, 0}`, отношения — `scripts/logic/alignment.txt`. Стороны —
    /// [`Self::engine_kill_side`] (`sub_516670` + имена фракций); жертва — игрок → выход.
    /// B1: обе стороны — фракции; враждебность пишет `Self::set_alignment` ≙ `sub_577D30` ×2
    /// (лента, слушатель `sub_510CB0`; хвост `0x23` + событие 9; ПОСТОЯННАЯ запись — переживает
    /// уровни и сейвы, `campaign::push_alignment`, снимается актом `neutral`); имя вне
    /// `alignment.txt` отвергается (`id != 0`). Пишется только при ФАКТИЧЕСКОЙ смене
    /// ([`crate::logic::alignment::RuntimeEnemies::note_kill`], [`Alignment::writer_relation`](crate::logic::alignment::Alignment::writer_relation)).
    /// B2/B3 (рантайм-пары `+68`/`+80`, стирка `sub_575CD0`) на поставленных данных недостижимы
    /// (`civ → none`); оставлены под сейв-кусочек `logic_enemy_detector`.
    pub(in crate::level::scene) fn enemy_detector_hears_a_death(&mut self, arg: EventArg) {
        let EventArg::Death { victim, killer } = arg else {
            return;
        };
        let Some(killer_side) = killer.and_then(|killer| self.engine_kill_side(killer)) else {
            return;
        };
        let Some(victim_side) = self.engine_kill_side(victim) else {
            return;
        };
        // {РЕШ YOLO «Случайные жертвы не ссорят с фракцией»} Отряд убил не того, в кого целил (осколки, взрыв погибшей техники, пуля в прохожего на линии огня) — отношения не трогаются. Убийство цели ссорит, как в оригинале; сигналы кампании (`on_kill`/`on_dead`) идут своим путём и не затронуты.
        if killer_side == alignment::KillSide::Player
            && self.accidental_victim(victim)
            && yolo_on(crate::core::config::YOLO_STRAY_KILLS_NO_GRUDGE_KEY)
        {
            eprintln!(
                "kdrport level {}: body {victim} died as a stray victim of the squad -- \
                 faction relations untouched (YOLO)",
                self.level.name
            );
            return;
        }
        // Жертва player → выход; прочее — спросить контейнеры (B2/B3 пишут здесь же).
        let outcome = crate::logic::campaign::with(|campaign| {
            campaign
                .enemy_detector_mut()
                .note_kill(&victim_side, &killer_side)
        });
        match outcome {
            Some(alignment::KillOutcome::PlayerVsSubteam { subteam }) => {
                // Подкомандная ветка `sub_575330`: рантайм-пара уже стоит (`note_kill`), хвост — `0x23` + событие 9, БЕЗ строки ленты: печать сидит только на рассылке писателя (`sub_577840`), которую ветка не зовёт (обход `sub_577800` — другие слушатели). На шипнутых данных недостижима: фракционные тела идут B1.
                self.notify_player_relation_changed(&subteam);
                self.dispatch_manager_event(ManagerEvent::FORCE_RELATION_CHANGED, EventArg::None);
            }
            Some(alignment::KillOutcome::NamedPair { victim, killer }) => {
                // B1: только когда ОБА имени писатель резолвит — гейт `id != 0` ({ДИЗ 0x577D5B/0x577D63}); иначе ни записи, ни строки, ни события.
                if self.world.alignment.get(&victim).is_some()
                    && self.world.alignment.get(&killer).is_some()
                {
                    crate::logic::pol::world::ScriptWorld::set_alignment(
                        self,
                        &victim,
                        &killer,
                        alignment::Relation::Enemy,
                    );
                }
            }
            // B3 — только контейнеры; молчание остальных случаев — контракт.
            Some(alignment::KillOutcome::SubteamVsNamed { .. }) => {}
            None => {}
        }
    }

    /// Погиб ли `victim` от удара, который целил не в него ([`CombatInFlight::strike_aim`]): `false` вне удара (давка, кровотечение, скрипт).
    pub(in crate::level::scene) fn accidental_victim(&self, victim: usize) -> bool {
        matches!(self.inflight.strike_aim, Some(aim) if aim != Some(victim))
    }

    /// Резолв стороны смерти для [`Self::enemy_detector_hears_a_death`]: типы `sub_516670` (`*(e+8)`), имя — ИМЯ ФРАКЦИИ из слота 3 контекста подкоманды.
    /// * сторона `4` ([`registry::TEAM_PLAYER_SQUAD`]) — литерал [`alignment::PLAYER_FACTION`];
    /// * стороны `2`/`8` — есть контекст фракции (`label → ai.txt → subteam ≠ none`) → `Named(subteam)`; нет (`civ → none`) → `None`.
    ///   Слот 3 возвращает имя ФРАКЦИИ, не героя ({ПСК} к `sub_5767A0`: «2 → имя фракции у самой сущности»; мапа `this+28` наполняется только именами из `alignment.txt`, «lor» там нет). Резолв через `Named(sys_name)` молчал бы для героев и торговцев (Тору — `Section::Traders`, сторона `8` и контекст `trade_coalition` полноценны: `{ДИЗ 0x54DAE1: push 8}`). Роль и секция не участвуют: контекст фракции создают расстановки «без ворот».
    pub(in crate::level::scene) fn engine_kill_side(
        &self,
        index: usize,
    ) -> Option<alignment::KillSide> {
        let placement = self.try_body(index)?;
        let side = self.world.entities.entry(index)?.word().team();
        match side {
            registry::TEAM_PLAYER_SQUAD => Some(alignment::KillSide::Player),
            registry::TEAM_ENEMY | registry::TEAM_CIVILIAN => {
                if !placement.subteam.is_empty() {
                    Some(alignment::KillSide::Named(placement.subteam.clone()))
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    // Нужды актов кампании от уровня.

    /// Тела, между которыми `exp(N)` делит награду, в порядке отряда — ОДИН список, который считает [`ScriptWorld::squad_size`](crate::logic::pol::world::ScriptWorld::squad_size) и обходит [`ScriptWorld::grant_experience`](crate::logic::pol::world::ScriptWorld::grant_experience), поэтому делитель и получатели не расходятся.
    /// `sub_526A20`: оба цикла узла — обход `(0x100, сторона, 0x3B0000)` (`{ПСК}`: `sub_5205F0(v4, v15, 256, a2, 3866624)` дважды), поэтому и делитель, и получатели — [`Self::player_squad_people`]; маска вида `0x100` отсекает технику и торговцев, как секция.
    /// ОТСТУПЛЕНИЕ: фильтр `is_gone` — страховка порта; в реестре оригинала мёртвого человека не бывает (смерть снимает запись, `{ДИЗ 0x518C28}`, [`Self::retire_dead_body`]), а `FeralCarDeathStrategy` оставляет только технику, отсечённую маской. Фильтр держит окно между смертельным ранением и уборкой записи.
    pub(in crate::level::scene) fn experience_recipients(&self) -> Vec<usize> {
        self.player_squad_people()
            .map(|(index, _)| index)
            .filter(|&index| !self.is_gone(index))
            .collect()
    }
}
