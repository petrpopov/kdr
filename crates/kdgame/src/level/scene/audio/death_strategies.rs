//! Звук: реакции на гибель (стратегии смерти) и получатели опыта.

use crate::level::scene::*;

impl GameScene {
    /// **`RespawnerDeadList` слышит оповещение `3` шины менеджера** — тот же момент,
    /// что и кампания выше: `[ДИЗ 0x518BF9: push 3]` стоит ДО вызова стратегии гибели
    /// (`[ДИЗ 0x518C14]`), то есть тело ещё в реестре и вещи на нём целы.
    ///
    /// Три приёмника одной смерти у оригинала (`sub_579DF0` — обёртка с гейтом suppress,
    /// `[ДИЗ 0x579DF6: cmp dword ptr [edx+8], 0]`; груз `{victim, killer, suppress}`, единственный
    /// рассыльщик шлёт suppress = 0 — `[ДИЗ 0x518BF9: push 0]`):
    ///
    /// * **счётчик рядовых** — `sub_57A1A0` (слот 2): поиск записи по `(people, label, zone)` и
    ///   поколению (константа — событие 4 спит **[ВЕЩ]**, разбор 2026-09-24; имени карты в ключе
    ///   нет — список глобальный на процесс), при совпадении `++` (`[ДИЗ 0x57A35C]`), при промахе
    ///   — НИЧЕГО. Свои (отряд) отсечены отсутствием записи: у приехавшего отряда строки таблицы
    ///   нет ([`crate::logic::squad::land`], `record == 0`); гейт по стороне игрока стоит рядом
    ///   как вторая половина того же отсечения (задача KDR-44).
    /// * **поимённый торговец** — `sub_579670`: фильтр «слот 6 сущности ≠ 0» (торговые данные;
    ///   у порта — секция `Traders`) → имя в множество.
    /// * **поимённый герой** — `sub_5795E0`: фильтр «слот 5 ≠ 0» (человеческая структура; у порта
    ///   — секция `People`) и сторона ∈ {1, 4, 5} → имя в множество; свои (сторона 4) здесь
    ///   ЛОВЯТСЯ, и это так у оригинала — [`crate::logic::kills::DeadHeroes`].
    pub(in crate::level::scene) fn respawner_hears_a_death(&mut self, arg: EventArg) {
        let EventArg::Death { victim, .. } = arg else {
            return;
        };
        // В момент оповещения 3 тело ещё живо в реестре — стратегия гибели идёт следом
        // (`[ДИЗ 0x518C14]`). Кампания берёт sys_name и позицию здесь же, см. выше.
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
        let level = self.level_name.clone();
        // Диагностика живого дефекта «Лор снова жив» (2026-09): ключ, по которому смерть
        // ищет запись счётчика, и результат поиска. Разрыв звена видно в run.log сверкой с
        // `kdr level …: kill counter` расстановки — тем же кортежем.
        let counted = crate::logic::kills::with(|kills| {
            // 1) счётчик рядовых. Рождение записи — ЗАПРОС РАССТАНОВКИ, не смерть: если записи
            // нет, OnDeath не делает ничего.
            let counted = if from_a_table_row && !player_side {
                let found = kills.counters.on_death(&people, &label, &zone);
                if !found {
                    eprintln!(
                        "kdr level {level}: kill counter MISS -- {}.{}/{} \
                         (записи нет: строка не ставилась в этой партии)",
                        people, label, zone
                    );
                }
                found
            } else {
                false
            };
            // 2) поимённый торговец (`sub_579670`): слот 6 сущности — торговые данные.
            if section == Section::Traders {
                kills.dead_traders.record_death(&people);
            }
            // 3) поимённый герой (`sub_5795E0`): человеческая структура со стороной {1, 4, 5}.
            if hero_side {
                kills.dead_heroes.record_death(&people);
            }
            counted
        });
        if counted {
            eprintln!(
                "kdr level {level}: kill counter on_death -- {}.{}/{} учтён",
                people, label, zone
            );
        }
    }

    /// **Опыт за убийство и штраф морали при смерти** — третий приёмник оповещения
    /// `3` шины менеджера. У оригинала это тело обработчика смерти `sub_50F7F0`
    /// (обработчик типа `3` в `sub_5106A0`), который:
    ///
    /// 1. **штрафует моралью всех одноимённых** — обход реестра, и каждой записи, чьё имя
    ///    совпало с именем жертвы, зовётся `sub_5274C0`: величина
    ///    `trunc((1 − fibre) × (−40))` (`[ДАН 0x703F10 = 40]`), зажим `[0, morale_max]`
    ///    (`sub_514480`). Сама жертва ещё в реестре на этом моменте — оповещение `3` стоит
    ///    ДО стратегии гибели (`[ДИЗ 0x518BF9]` против `[ДИЗ 0x518C14]`), — и её мораль
    ///    штрафуется так же. Гейт `слот 7 != 0` отсекает технику: штраф — только людям;
    /// 2. **раздаёт опыт за жертву**, если убийца есть и его сторона равна 4 (хвост
    ///    `sub_50F7F0`), — правило `sub_526770`, здесь
    ///    [`experience::share_kill_exp`](crate::logic::experience::share_kill_exp).
    ///
    /// ⛔ **Двух хвостов оригинала здесь нет, и оба названы** (§7 спеки
    /// `docs/audit/recon-experience-for-kill.md`): скриптовый сигнал `team_got_exp`
    /// (`[ДИЗ 0x5267A3..0x526807]`) и `lgc_death` — на них в шипнутых `Scripts/` нет ни
    /// одного триггера, эмит без потребителя был бы «написано, доказано, не вызывается».
    pub(in crate::level::scene) fn experience_hears_a_death(&mut self, arg: EventArg) {
        let EventArg::Death { victim, killer } = arg else {
            return;
        };
        // Имя жертвы и её цена: `sub_50F7F0` берёт её КОЛОНКУ опыта слотом 5 (человек) или
        // слотом 7 (техника) — в порту это снимок [`PopulationPlacement::exp_for_kill`].
        let Some(victim_placement) = self.try_body(victim) else {
            return;
        };
        let victim_name = victim_placement.sys_name.clone();
        let victim_display = victim_placement.display_name.clone();
        let victim_exp = victim_placement.exp_for_kill;
        let victim_hex = victim_placement.hex;

        // `lgc_death` — ПЕРВЫЙ же шаг обработчика смерти
        // `sub_50F7F0`: «%s: Смерть.» собирается `sub_492000` с именем жертвы из
        // `sub_52B5B0` (`[ДИЗ 0x50F84F: push 'lgc_death']` → `sub_5230E0` → `sub_492000`
        // → `0x50F8B7: call 0x56E350`) и уходит В ЛЕНТУ (`sub_56E350` ≙
        // [`Self::post_message`]). Отображаемое имя — снимок
        // [`PopulationPlacement::display_name`] (тот же геттер `+0x10`, что у подписей
        // и реплик). Гейтов у печати нет — ни по убийце, ни по цене: СМЕРТЬ КАК ТАКОВАЯ,
        // один отправитель (оповещение `3` шины менеджера), а не каждое удаление тела.
        self.post_message(str_res::format1(
            self.strings.get("lgc_death"),
            &victim_display,
        ));

        // 1) Штраф морали всем одноимённым живым людям — включая саму жертву (см. доку).
        let same_named: Vec<usize> = self
            .bodies()
            .filter(|(_, placement)| {
                placement.section == Section::People
                    && placement.corpse.is_none()
                    && placement.sys_name == victim_name
            })
            .map(|(number, _)| number)
            .collect();
        for body in same_named {
            let fibre = self.try_body(body).map_or(0.0, |placement| placement.fibre);
            let penalty = crate::logic::experience::morale_penalty(fibre);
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

        // 2) Опыт: только когда убийца есть и его сторона — игрок (`sub_516670(убийца) == 4`).
        let Some(killer) = killer else {
            return;
        };
        let killer_is_player_side = self.try_body(killer).is_some_and(|placement| {
            turn::side_of_team(&placement.team) == Some(turn::Side::Player)
        });
        if !killer_is_player_side {
            return;
        }

        // `team_got_exp` печатается ВНУТРИ раздачи
        // `sub_526770` ДО распределения: «команда получила %i опыта» собирается
        // `sub_492000` с величиной и уходит в ленту (`[ДИЗ 0x5267A3..0x526807]`,
        // `0x526807: call 0x56E350` стоит раньше цикла начисления). Два гейта печати:
        // величина не нулевая (`[ДИЗ 0x526798: test esi,esi; je 0x52690A]` — при нуле
        // не выполняется ничего, включая раздачу; в порту то же даёт пустой результат
        // [`share_kill_exp`]) и сторона убийцы 4 (`[ДИЗ 0x5267AD: cmp eax, 4]`) —
        // у порта оба уже стоят здесь, поэтому строка появляется ровно перед живой
        // раздачей.
        if victim_exp != 0 {
            self.post_message(str_res::format1(
                self.strings.get("team_got_exp"),
                &victim_exp.to_string(),
            ));
        }

        // «Персона» убийцы (`edi` в sub_526770): у человека слот 5 непуст; у техники он
        // пуст, и персона берётся из экипажа (`sub_516360` — «кто за рулём»).
        let killer_has_person = self.try_body(killer).is_some_and(|placement| {
            placement.section == Section::People || self.driver_of(killer).is_some()
        });
        // Члены стороны убийцы — живые ЛЮДИ той же стороны (фильтр `sub_5205F0`:
        // kind 0x100, сторона убийцы, состояние 0x3B0000). В момент оповещения `3` умирающий
        // от смерти от рук своих ещё числится живым — и получает долю так же, как у оригинала.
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
        // Клон порогов — чтобы `give` не держал `&self` вместе с `try_body_mut`.
        let thresholds = self.level_thresholds.clone();
        for share in shares {
            let rise = self
                .try_body(share.body)
                .map_or(0, |placement| placement.levelup_rise);
            let level = self
                .try_body_mut(share.body)
                .and_then(|placement| placement.experience.as_mut())
                .and_then(|experience| experience.give(&thresholds, share.delta, rise));
            if let Some((old_level, new_level)) = level {
                // W1 ≙ [0x5141EA]: раздача за убийство подняла уровень — cue 25.
                self.play_levelup_if_raised(level);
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

    /// `StrategyDetail::HumanSoundStrategy` ≙ `sub_583800` — `switch` по коду события, каждая
    /// ветка переводит код в НОМЕР РЕПЛИКИ таблицы `sounds.txt`.
    ///
    /// `[ПСК]` разбор ветвей — `docs/audit/2026-08-24-registry-06-observer-bus.md` §2.1: коды
    /// `0x2C`/`0x2D`/`0x2E`/`0x2F` дают подключи `dismiss:`/`leave:`/`come:`/`new:` строки
    /// `teammate`, и это привязано независимо `[ДИЗ 0x528BF0…0x528C65]`
    /// (`docs/audit/recon-recruit-phrases.md:96-99`).
    ///
    /// **Ветки всех шестнадцати подписанных кодов теперь сведены к данным**
    /// ([`sound::event_voice`] — таблица снята с веток `sub_583800` и дампа таблицы `0x683E68`
    /// из образа), а реплика идёт через арбитраж приоритета `sub_444510`
    /// ([`sound::SoundBridge::play_body_cue`]). Реплика играется, только если у порта есть
    /// живой ОТПРАВИТЕЛЬ кода: `44`–`47` (смена отряда), `51` (машина без водителя), `39`/`38`
    /// (тяжёлое ранение/удачный выстрел — [`Self::apply_bullet_arrival`]) и `40` (приказ идти —
    /// ветка `CursorManager::Move`). Остальные коды в таблице есть, но порт их не шлёт — это
    /// названо вслух и не скрыто за фиктивными рассылками.
    ///
    /// Два гейта, которые `sub_583800` держит В САМОМ обработчике, перенесены туда же, где они
    /// прочитаны:
    /// * `case 19` — реплика только при стороне игрока (`[ПСК] sub_583800: sub_516670(..) == 4`);
    /// * `case 38` — реплика только если payload (цель) враждебен стрелку
    ///   (`[ПСК] sub_583800: sub_5767A0(отношения, я, payload)` ≙ [`Self::hostile_between`]);
    ///   у кода `38` груза нет — реплики нет, ровно как у оригинала с нулевым `a4`.
    pub(in crate::level::scene) fn human_sound_strategy(
        &mut self,
        body: usize,
        code: EntityEvent,
        arg: EventArg,
    ) {
        // Четыре реплики отряда — единственная ПОСЛЕДОВАТЕЛЬНАЯ очередь звука в игре:
        // `sub_444510` для ключей 19–22 зовёт `sub_449DA0`, а не общую ветку приоритета.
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

    /// Одна реплика банка тела через ПРИОРИТЕТНЫЙ арбитраж `sub_444510` —
    /// «кому», «какая строка» и «плоская ли» приходят готовыми
    /// ([`sound::VoiceLine`], [`sound::event_voice`]); схему ищет по `sys_name` тела — тем же
    /// путём, что и [`Self::play_voice`], и по той же причине. Приоритет берётся колонкой
    /// `Priority` таблицы звуков ([`sound::SoundSchemes::priority`]) — тем же местом, откуда
    /// его достаёт `sub_447440`.
    pub(in crate::level::scene) fn play_bank_voice(&mut self, body: usize, line: sound::VoiceLine) {
        let Some((scheme, position)) = self
            .try_body(body)
            .map(|placement| (placement.sys_name.clone(), placement.position))
        else {
            return;
        };
        let Some(cue) = self
            .sound_schemes
            .cue_with_key(&scheme, line.row, line.subkey)
        else {
            return;
        };
        let priority = self.sound_schemes.priority(line.row);
        self.sound
            .play_body_cue(&scheme, &cue, priority, position, line.flat, false);
    }

    /// **п.31 аудита (§A8): `StrategyDetail::VisSndPlayer`** — слот 1 SpectatorObserver'а
    /// (`sub_583BF0`, подписка `sub_57FE40`): тело впервые ВИДИТ другую сущность.
    ///
    /// `[ПСК sub_583BF0]`, по веткам:
    ///
    /// * номер сущности ищется в карте «уже отреагированных» (`+16`); НОВЫЙ номер
    ///   вставляется в неё ДО всего остального — повторная видимость молчит;
    /// * если цель враждебна НАБЛЮДАТЕЛЮ (`sub_5767A0(я, цель)` ≙ [`Self::hostile_between`]):
    ///   считается сумма `danger_points` видимых врагов ([`Self::visible_danger_points`] ≙
    ///   `sub_57FF60`); если она НЕ ВЫРОСЛА против сохранённой (`+8`) — реплика «enemy
    ///   sighted» (ключ `4`), если выросла — запись обновляется и идёт эскалация
    ///   `treatment low/med/high` по порогам `sub_5816F0` (30/80);
    /// * если схема цели `stripper`/`high_stripper` (`sub_581FA0`, глобалы `0x7071A4`/`A8`) —
    ///   реплика «pretty girl» (ключ `5`), БЕЗ гейта враждебности.
    ///
    /// ⚠️ **Пометка расхождения (провода нет — событие не происходит):** у оригинала
    /// SpectatorObserver висит на КАЖДОМ теле и слышит переходы ячеек видимости непрерывно;
    /// в порте этот обработчик кормится двумя СУЩЕСТВУЮЩИМИ событиями обнаружения — кадровой
    /// видимостью отряда ([`Self::observe_squad_sight`], только тела команды игрока) и
    /// «ходок увидел нового врага» ([`Self::interrupt_walk_on_new_enemy`], любой ходок).
    /// Стоящий на месте враг, в чьё поле зрения вошёл игрок, реплику НЕ говорит —
    /// по-кадровой видимости всех тел у порта нет; записано в `oracle/KNOWN_DIVERGENCES.md`.
    ///
    /// `newly` — номера, ставшие видимыми НАБЛЮДАТЕЛЮ в этом событии; `visible` — всё, что
    /// наблюдатель видит сейчас (для суммы опасности; `sub_57FF60` ходит по ней же).
    pub(in crate::level::scene) fn vis_snd_player_notices(
        &mut self,
        observer: usize,
        newly: &[usize],
        visible: &[usize],
    ) {
        let mut events: Vec<(usize, sound::VoiceLine)> = Vec::new();
        for entity in newly {
            let memory = self.vis_voice_memory.entry(observer).or_default();
            if memory.seen.contains(entity) {
                continue;
            }
            memory.seen.insert(*entity);
            if self.hostile_between(observer, *entity) {
                let danger = self.visible_danger_points(observer, visible);
                let memory = self
                    .vis_voice_memory
                    .get_mut(&observer)
                    .expect("entry inserted above");
                if danger <= memory.max_danger {
                    events.push((observer, two_d_voice(sound::EVENT_ENEMY_SIGHTED)));
                } else {
                    memory.max_danger = danger;
                    let subkey = sound::treatment_subkey(danger);
                    events.push((
                        observer,
                        sound::VoiceLine {
                            row: sound::EVENT_TREATMENT,
                            subkey,
                            flat: true,
                        },
                    ));
                }
            }
            let is_pretty_girl = self.try_body(*entity).is_some_and(|placement| {
                sound::PRETTY_GIRL_SCHEMES.contains(&placement.sys_name.as_str())
            });
            if is_pretty_girl {
                events.push((observer, two_d_voice(sound::EVENT_PRETTY_GIRL)));
            }
        }
        for (body, line) in events {
            self.play_bank_voice(body, line);
        }
    }

    /// `sub_57FF60` ≙: сумма `danger_points` ВИДИМЫХ врагов наблюдателя — та, что кормит
    /// эскалацию «enemy sighted» → «treatment».
    ///
    /// `[ПСК sub_57FF60]`: первая же строка — `if (sub_516670(я) != 4) return 0` — сумма
    /// считается ТОЛЬКО для стороны игрока, у всех прочих она ноль (и эскалация недостижима:
    /// ноль не может превысить сохранённый ноль). Обход — по собственным видимым строкам
    /// матрицы (`sub_554EF0`/`sub_555370`/`sub_5556A0`), у порта — готовый список
    /// `visible` от события, тем же вопросом видимости.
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

    /// **п.31 аудита (§A8): `StrategyDetail::ShootSndPlayer`, case `6` шины игры**
    /// (`sub_5833B0`, рассылка — хвост `sub_5BA080`/`sub_5BE9C0` через `sub_5BAF80`):
    /// выстрел произведён, груз `{стрелявший, цель}`.
    ///
    /// `[ПСК sub_5833B0]`: ЦЕЛЬ говорит «under fire» (ключ `10`, реплика про себя — и в
    /// промахе тоже: груз несёт ЦЕЛЬ менеджера, а не результат); стрелявший ведёт свою
    /// запись — та же цель, что записанная, ставит бит «снова та же» (`+8 |= 8`), иная цель
    /// чистит биты «снова»/«попал» и перезаписывает цель (`&= ~12`, `+16 = цель`).
    pub(in crate::level::scene) fn shoot_snd_player_under_fire(
        &mut self,
        shooter: usize,
        target: usize,
    ) {
        self.play_bank_voice(target, two_d_voice(sound::EVENT_UNDER_FIRE));
        // Первая записанная цель — та же ветка «иная цель»: биты чисты, цель записана.
        let state = self.shoot_voice_state.entry(shooter).or_default();
        if state.target == Some(target) {
            state.same_target = true;
        } else {
            state.same_target = false;
            state.hit_target = false;
            state.target = Some(target);
        }
    }

    /// **п.31 аудита (§A8): `StrategyDetail::ShootSndPlayer`, case `1` шины игры**
    /// (`sub_583240`): взрыв выстрела, груз `{стрелявший, кого догнал, точка, имя эффекта}`.
    ///
    /// `[ПСК sub_583240]`: для СОБСТВЕННОГО взрыва (`груз[0] == я`, гейт «стреляю» — у
    /// порта прилёт всегда внутри живой активности) — если взрыв лёг на записанную цель,
    /// ставится бит «попал» (`+8 |= 4`); если имя эффекта равно
    /// `"hit_large_plasma_explosion"` (глобал `0x7071AC`, [`sound::TERMOPLASMA_EXPLOSION_EFFECT`]),
    /// стрелявший говорит «saw termoplasma exlosion» (ключ `29`) — проверка видимости точки
    /// своим взрывом у порта не моделируется: взрыв собственный и в той же клетке, что и цель.
    pub(in crate::level::scene) fn shoot_snd_player_explosion(
        &mut self,
        shooter: usize,
        hit_target: Option<usize>,
        effect: &str,
    ) {
        let termoplasma = effect == sound::TERMOPLASMA_EXPLOSION_EFFECT;
        let mark_hit = hit_target.is_some_and(|target| {
            self.shoot_voice_state
                .get(&shooter)
                .is_some_and(|state| state.target == Some(target))
        });
        if let Some(state) = self.shoot_voice_state.get_mut(&shooter) {
            if mark_hit {
                state.hit_target = true;
            }
        }
        if termoplasma {
            self.play_bank_voice(shooter, two_d_voice(sound::EVENT_SAW_TERMOPLASMA));
        }
    }

    /// **п.31 аудита (§A8): `StrategyDetail::ShootSndPlayer`, case `3` шины игры**
    /// (`sub_5832E0`): кто-то умер, груз `{жертва, убийца, 0}` (рассылка `sub_518BC0`).
    ///
    /// `[ПСК sub_5832E0]`, порядок веток важен:
    ///
    /// * ПЛоская (ключ `19` → «enemy died 2d:»): жертва разорвана на части (бит сущности
    ///   `0x200000`, ставит повреждатель `sub_584D60` — у порта `torn_apart`) ∧ враждебна
    ///   наблюдателю ∧ наблюдатель ВИДИТ жертву (`sub_554F60` по матрице) — «увидел, как
    ///   врага разнесло»;
    /// * позиционная (ключ `18` → «enemy died 3d:», только если плоская не сыграла):
    ///   убийца — сам наблюдатель (`груз[1] == я`) ∧ он в состоянии стрельбы
    ///   (`sub_633800(entity+48)` — у порта «активный выстрел жив», [`Self::active_shot`]) ∧
    ///   жертва враждебна.
    ///
    /// Слушает КАЖДОЕ тело со схемой — обход всех живых, в порядке номеров (у оригинала
    /// порядок задаёт обход шины; реплики независимых банков друг друга не глушат).
    pub(in crate::level::scene) fn shoot_snd_player_hears_a_death(
        &mut self,
        victim: usize,
        killer: Option<usize>,
        torn_apart: bool,
    ) {
        // Гейт «стреляю» — `sub_633800(entity+48)`: убийство засчитывается стрелку только
        // пока его активность жива (у порта — окно обработки прилётов). Убийство гранатой
        // (`detonate_grenade`) сюда НЕ попадает: у детонации своя активность, а держит ли
        // её флаг `+48` — корпусом не снято; молчание честнее выдумки.
        let shooting_now = self.shot_arrivals_live == killer;
        let observers: Vec<usize> = self
            .bodies()
            .filter(|&(_index, placement)| !placement.is_gone())
            .map(|(index, _)| index)
            .collect();
        let mut events: Vec<(usize, sound::VoiceLine)> = Vec::new();
        for observer in observers {
            // Враждебность — БЕЗ гейта «жив» ([`Self::hostile_between_alive_or_dead`]):
            // оповещение `3` уходит по жертве с нулевыми ОЗ, `sub_5767A0` это не волнует.
            if torn_apart
                && self.hostile_between_alive_or_dead(observer, victim)
                && self.sees_any_matching(observer, |other| other == victim)
            {
                events.push((
                    observer,
                    sound::VoiceLine {
                        row: sound::EVENT_ENEMY_DIED,
                        subkey: sound::ENEMY_DIED_2D,
                        flat: true,
                    },
                ));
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

    /// **п.31 аудита (§A8): `ActivityStatusSender`** (`sub_5C1130`/`sub_5C11D0`) — код
    /// сущности `43` с грузом `{1}`: активность СТРЕЛЬБЫ закончилась (у оригинала — любая
    /// активность; здесь звонит только выстрел, прочие уходят в
    /// [`Self::shoot_voice_other_activity`]).
    ///
    /// `[ПСК sub_583B20]`: если стои́т бит «снова та же цель» и НЕ стоит бит «попал» —
    /// счётчик промахов растёт, иначе сбрасывается; третий подряд — реплика «critical
    /// miss» (ключ `9`) и сброс счётчика.
    pub(in crate::level::scene) fn shoot_snd_player_activity_finished(&mut self, shooter: usize) {
        let Some(state) = self.shoot_voice_state.get_mut(&shooter) else {
            return;
        };
        if state.same_target && !state.hit_target {
            state.miss_streak += 1;
        } else {
            state.miss_streak = 0;
        }
        if state.miss_streak == 3 {
            state.miss_streak = 0;
            self.play_bank_voice(shooter, two_d_voice(sound::EVENT_CRITICAL_MISS));
        }
    }

    /// Хвост того же `sub_583B20` для НЕ-стрелковых активностей: старт ходьбы у
    /// оригинала кладёт в флаги слово `1` (`*(this+1) = 1` — затирает биты «снова»/«попал»),
    /// а завершение любой активности без этих битов сбрасывает счётчик промахов. Между
    /// стартом и завершением ходьбы стрелковых событий не бывает, поэтому у порта обе
    /// правки сходятся в одну — на старте ходьбы (и броска гранаты) состояние чистится.
    pub(in crate::level::scene) fn shoot_voice_other_activity(&mut self, body: usize) {
        if let Some(state) = self.shoot_voice_state.get_mut(&body) {
            state.same_target = false;
            state.hit_target = false;
            state.miss_streak = 0;
        }
    }

    /// Наблюдатель `ObserverId::CAMPAIGN_DEATHS` — кампании сообщают о смерти ПО ШИНЕ, и в тот
    /// же момент, что и оригинал.
    ///
    /// `[ДИЗ 0x518BF9: push 3]` стоит МЕЖДУ оповещением `6` и вызовом стратегии гибели
    /// (`[ДИЗ 0x518C14: call eax]`), то есть до того, как с тела снимут вещи. До этой задачи порт
    /// звал кампанию ПОСЛЕ раздевания — долг, отданный задачей `R4c`, и он этим закрыт.
    ///
    /// `killer` есть только у смерти, у которой есть хозяин: `on_kill` — не «кого-то убили», а
    /// «убила СТОРОНА ИГРОКА» `[ДИЗ 0x5D0197: call 0x516670; 0x5D019C: cmp eax, 4]`. Оба
    /// «`None`-подобных» сторожа оригинала (`0x5D0172` пустое системное имя убийцы, `0x5D0191`
    /// убийцы уже нет в реестре) выпадают из поиска ниже сами.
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
        // D2: кампании нужно ещё и ГДЕ он упал — `sub_5D0020` берёт место самой жертвы
        // (`sub_546990`), а не центр её клетки: погибший на ходу стоит между клетками.
        let Some((sys_name, died_at)) = self
            .try_body(victim)
            .map(|placement| (placement.sys_name.clone(), placement.position))
        else {
            return;
        };
        // Шов наблюдения ПОРЯДКА. У оригинала оповещение `3` стоит МЕЖДУ кодом `6` и вызовом
        // стратегии гибели (`[ДИЗ 0x518BF9]` против `[ДИЗ 0x518C14]`), то есть в этот миг слот 3
        // ещё НЕ отработал.
        //
        // ⛔ Порядок двух рассылок по журналу этого НЕ ловит: журнал знает только относительный
        // порядок рассылок, а где между ними стоит вызов стратегии — не знает вовсе. Отметка
        // отвечает именно на это, и признак у неё НЕЗАВИСИМЫЙ — счётчик отработавших стратегий, а
        // не `corpse.is_none()`. На `corpse.is_none()` отметка была бы вечным `true`: это то же
        // самое выражение, которым взведён сторож самой рассылки, то есть проверка тавтологии.
        self.death_notice_after_strategies = Some(self.death_strategies_run);
        crate::logic::pol::runtime::with(&self.assets, |campaign| {
            campaign.body_died(&sys_name, killed_by_player_side, died_at);
        });
    }

    /// **Фракции-движок: `EnemyDetector` слышит оповещение `3` шины менеджера** — слот 1
    /// `sub_575330`, тот же момент, что и у трёх приёмников выше: `[ДИЗ 0x518BF9: push 3]`
    /// стоит ДО стратегии гибели (`[ДИЗ 0x518C14]`). Контракт снят с бинаря целиком:
    /// синглтон `dword_710E5C`, ctor `sub_573B50` подписан ключом `3`, груз
    /// `{жертва, убийца, 0}`; таблица отношений — `scripts/logic/alignment.txt`.
    ///
    /// Резолв сторон — [`Self::engine_kill_side`] (типы `sub_516670` + ИМЕНА ФРАКЦИЙ со слота 3
    /// контекста подкоманды), случаи:
    ///
    /// * **жертва — игрок → выход** (первая проверка обработчика);
    /// * **B1 (главный)** — обе стороны резолвятся в имена фракций (герой, рядовой и торговец
    ///   несут одно и то же имя: «syndicate» у Лора и у боевика, «trade_coalition» у Тору):
    ///   враждебность ПАРЫ тем же писателем, каким пишет скриптовый акт
    ///   ([`Self::set_alignment`] ≙ `sub_577D30` ×2): та же строка ленты («X — Y — враги»,
    ///   слушатель `sub_510CB0`), тот же хвост (`0x23` + событие 9), та же таблица —
    ///   ПОСТОЯННАЯ запись, переживающая уровни и сейвы (`campaign::push_alignment`) и
    ///   снимаемая только актом `neutral` (выкуп у Сам Ли, Бейкер-полиция, …). Имя вне
    ///   `alignment.txt` писатель молча отказывает — гейт `id != 0` оригинала;
    /// * **B2/B3** (сторона без контекста фракции — рантайм-пары `+68`/`+80` со стиркой
    ///   `sub_575CD0`) — после переснятия контракта НЕДОСТИЖИМЫ для шипнутых данных
    ///   (`civ → none` резолвится в `None`); ветки оставлены как носители контракта и
    ///   сейв-кусочка `logic_enemy_detector`, который оригинал пишет и читает.
    ///
    /// Все случаи пишут только на ФАКТИЧЕСКОЙ смене — гейт стоит в
    /// [`crate::logic::alignment::RuntimeEnemies::note_kill`] (ретели B1 — в самом
    /// [`Alignment::writer_relation`]), повторное убийство уже враждебной фракции молчит
    /// (полицию убивал — строки нет: она и так враг с `alignment.txt`).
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
        // Жертва player → выход; прочее — спросить контейнеры (B2/B3 пишут здесь же).
        let outcome = crate::logic::campaign::with(|campaign| {
            campaign
                .enemy_detector_mut()
                .note_kill(&victim_side, &killer_side)
        });
        match outcome {
            Some(alignment::KillOutcome::PlayerVsSubteam { subteam }) => {
                // Подкомандная ветка `sub_575330`: рантайм-пара уже стоит (`note_kill`),
                // хвост — `0x23` + событие 9, БЕЗ строки ленты — печать сидит только на
                // рассылке писателя (`sub_577840`), которую эта ветка не зовёт
                // (обход `sub_577800` — другие слушатели). После переснятия контракта
                // ветка недостижима на шипнутых данных — фракционные тела
                // резолвятся в имена и идут B1.
                self.notify_player_relation_changed(&subteam);
                self.dispatch_manager_event(ManagerEvent::FORCE_RELATION_CHANGED, EventArg::None);
            }
            Some(alignment::KillOutcome::NamedPair { victim, killer }) => {
                // B1: только когда ОБА имени писатель резолвит — гейт `id != 0`
                // ([ДИЗ 0x577D5B/0x577D63]); иначе никакой записи, строки и события.
                if self.alignment.get(&victim).is_some() && self.alignment.get(&killer).is_some() {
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

    /// Резолв стороны смерти для [`Self::enemy_detector_hears_a_death`] — типы `sub_516670`
    /// (`*(e+8)`), имя — ИМЯ ФРАКЦИИ, каким его отдаёт слот 3 контекста подкоманды:
    ///
    /// * сторона `4` ([`registry::TEAM_PLAYER_SQUAD`]) — литерал [`alignment::PLAYER_FACTION`];
    /// * стороны `2`/`8` — контекст фракции есть (`label → ai.txt → subteam ≠ none`) →
    ///   `Named(subteam)`; фракции нет (`civ → none`, гражданские и без-контекстные) → `None`.
    ///
    /// 2026-09-23 (дока `docs/audit/recon-faction-relations-model.md`): переснято с бинаря —
    /// слот 3 возвращает ИМЯ ФРАКЦИИ, а не имя героя ([ПСК] к `sub_5767A0`: «2 → имя фракции у
    /// самой сущности»; мапа `this+28` наполняется только именами из `alignment.txt` — «lor»
    /// там нет, иначе механизм мёртв). Прежний резолв — `Named(sys_name)` для hero/antihero и
    /// отсечение всех секций кроме `People` — молчал для героев («lor» вне таблицы) и для
    /// торговцев вовсе (Тору — `Section::Traders`, хотя его сторона `8` и контекст
    /// `trade_coalition` у оригинала полноценны: `[ДИЗ 0x54DAE1: push 8]`). Роль
    /// hero/antihero и секция в резолве не участвуют: контекст фракции создают расстановки
    /// «без ворот» — рядовой боевик и герой несут одно и то же имя фракции.
    pub(in crate::level::scene) fn engine_kill_side(
        &self,
        index: usize,
    ) -> Option<alignment::KillSide> {
        let placement = self.try_body(index)?;
        let side = self.entities.entry(index)?.word().team();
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

    // C4: what the acts of the campaign need from the level

    /// The bodies `exp(N)` divides its reward over, in squad order — the ONE list
    /// [`ScriptWorld::squad_size`] counts and [`ScriptWorld::grant_experience`] then walks, so the
    /// divisor and the recipients can never disagree.
    ///
    /// **`R9` (`sub_526A20`): оба цикла узла — обход `(0x100, сторона, 0x3B0000)`** (первый
    /// считает, второй раздаёт; `[ПСК]` подтверждена чтением: `sub_5205F0(v4, v15, 256, a2,
    /// 3866624)` дважды), поэтому и делитель, и получатели — [`Self::player_squad_people`].
    /// Прежний отбор (`section == People && team == "player"` через [`Self::squad_body_indices`])
    /// заменён маской; для получателей опыта это одна и та же населённость: маска вида `0x100`
    /// отсекает технику и торговцев, как и секция.
    ///
    /// ⚠️ **`is_gone`-фильтр — страховка порта, у оригинала этого условия НЕТ.** В реестре
    /// оригинала мёртвого человека не бывает: смерть снимает запись (`[ДИЗ 0x518C28]`,
    /// [`Self::retire_dead_body`]), а `FeralCarDeathStrategy` оставляет только ТЕХНИКУ, которая
    /// маской вида `0x100` отсечена и без фильтра. Фильтр держит окно между ранением насмерть и
    /// уборкой записи у порта и снят будет той задачей, которая разведает момент снятия.
    pub(in crate::level::scene) fn experience_recipients(&self) -> Vec<usize> {
        self.player_squad_people()
            .map(|(index, _)| index)
            .filter(|&index| !self.is_gone(index))
            .collect()
    }
}
