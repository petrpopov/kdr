//! Звук: голоса бойцов и командные реплики.

use crate::level::scene::*;

impl GameScene {
    /// Играет одну строку схемы тела из `Scripts/species/sounds.txt` на этом теле — через ПРИОРИТЕТНЫЙ арбитраж `sub_444510` ([`sound::SoundBridge::play_body_cue`]). Схема ищется по `sys_name` тела. {вывод} `sub_448F40` ключует таблицу по заголовкам колонок, `sub_447440` берёт имя схемы аргументом, но вызов, дающий этот аргумент, не прочитан; `sys_name` — связь, потому что 97 из 112 заголовков колонок — значения `people.txt` `sys_name` дословно. Тело, чей `sys_name` не называет колонку, просто безголосо — как у оригинала при промахе.
    /// Единственный вызывающий — путь смерти ([`sound::EVENT_DEATH`], ключ банка `8`): строка `death` в образе помечена `+0x45 = 0`, то есть реплика ПОЗИЦИОННАЯ (`sub_448930`, группа `character`), поэтому `flat == false` литералом. Приоритет — колонка `Priority` (у `death` — `100`): смерть МОЖЕТ перебить текущую реплику, но не наоборот.
    pub(in crate::level::scene) fn play_voice(&mut self, body: usize, event: &str) {
        let Some((scheme, position)) = self
            .try_body(body)
            .map(|placement| (placement.sys_name.clone(), placement.position))
        else {
            return;
        };
        let Some(cue) = self.voices.schemes.cue(&scheme, event) else {
            return;
        };
        let priority = self.voices.schemes.priority(event);
        self.audio.sound.note_voice_event(event);
        self.audio
            .sound
            .play_body_cue(body, &scheme, &cue, priority, position, false, false);
    }

    /// Реплика «скучает»: тело, чей рендер-инстанс перешёл `Stay -> Lazy`, играет строку `lazy` схемы (ключ банка `2`, {ПСК sub_448B40} бит `1`). `drawn` — номера РИСУЕМЫХ тел ([`GpuLevel::take_lazy_entries`](crate::level::gpu::GpuLevel::take_lazy_entries)). Драйвер зовёт `sub_444510` только при `+585 != 0` (тело нарисовано): спрятанное туманом и убранное молчат, свои и чужие, мирные и враги — без разбора, процент и арбитраж ведёт клетка строки.
    /// Частота — закон КАЖДОГО тела, общего кубика на сцену у оригинала нет (проверено 2026-10-09): `{ДИЗ 0x443898}` `sub_443880` на конце клипа `Stay` бросает `rand() < 2000` (6,1 %) → `Lazy`; `{ДИЗ 0x4445D2..0x4445E2}` `sub_444510` сравнивает приоритет только с текущей репликой СВОЕГО банка (`bank+0x1C`, банк создаёт `sub_447440` на каждое тело); `{ДИЗ 0x445ADC..0x445B0E}` `sub_445AD0` — процент клетки и `rand() % n` без запрета повтора. Разные тела звучат одновременно; в `muffle.dll` у группы `speech` предела голосов нет (единственный отказ — 3D из стерео, `0x10013710`). Итог: при `Stay` 4,9 с / `anispeed` 1,5 одно видимое тело входит в `Lazy` раз в ~57 с и говорит с вероятностью процента клетки (`guard` 30 % — раз в ~190 с, `prostitute` 70 % — раз в ~81 с).
    pub(in crate::level::scene) fn play_lazy_voices(&mut self, drawn: &[usize]) {
        for &drawn_index in drawn {
            let Some(body) = self
                .body_numbers()
                .find(|&number| self.drawn_body(number) == Some(drawn_index))
            else {
                continue;
            };
            // Гейт оригинала — только `+0x249` (нарисовано, `sub_448B40`); `+0x248` («в кадре») не читается.
            if self.try_body(body).is_none_or(|p| p.is_gone()) || self.fog_hides_body(body) {
                continue;
            }
            self.play_bank_voice(
                body,
                sound::VoiceLine {
                    row: sound::EVENT_LAZY,
                    subkey: "",
                    flat: false,
                },
            );
        }
    }

    /// Одна из четырёх реплик о составе отряда — событие строки `teammate` ([`sound::EVENT_TEAMMATE`]), `key` — подключ (`come:`, `new:`, `leave:`, `dismiss:`). Кубик и выбор файла — [`sound::SoundBridge::enqueue_teammate_cue`]; здесь только «кому» и «какой подключ». Схема ищется по `sys_name` тела, как у [`Self::play_voice`]. Реплика НЕ играется сразу: встаёт в очередь, и насос ([`sound::SoundBridge::pump_voice_queue`]) начинает следующую, когда предыдущая доиграла — единственная последовательная очередь звука в игре.
    pub(in crate::level::scene) fn play_teammate_voice(&mut self, body: usize, key: &str) {
        let Some(scheme) = self
            .try_body(body)
            .map(|placement| placement.sys_name.clone())
        else {
            return;
        };
        let Some(cue) = self
            .voices
            .schemes
            .cue_with_key(&scheme, sound::EVENT_TEAMMATE, key)
        else {
            return;
        };
        self.audio.sound.enqueue_teammate_cue(&cue);
    }

    /// Болтовня `random sound` — тик записи банка (`sub_44A570`) каждый кадр для каждой схемы с нарисованным телом ([`sound::SoundBridge::tick_scheme_chatter`]). Пул схемы — ячейка `random sound` с подключом `2d:` (плоская запись, ключ `0`), период — число после `=`. Запись `3d:` (ключ `1`) в данных ни у одной схемы не заполнена, поэтому позиционная ветка не заводится. Нарисованность тела — `entity+585` ≙ тело есть на карте ([`PopulationPlacement::is_gone`](crate::logic::placement::PopulationPlacement::is_gone)).
    pub(in crate::level::scene) fn pump_scheme_chatter(&mut self) {
        let now = self.world.clock_seconds;
        // {ВЫВ} замер владельца: болтают только герои отряда игрока; не вошедшие в отряд не говорят вовсе. Окно реплики и сценка скрипта болтовню откладывают.
        let hold = self.say.window.is_some() || self.ui.scene_mode.is_active();
        let mut schemes: Vec<(usize, String, [f32; 3])> = Vec::new();
        for (body, placement) in self.player_squad_people() {
            if placement.is_gone() || placement.sys_name.is_empty() {
                continue;
            }
            let key = placement.sys_name.to_ascii_lowercase();
            schemes.push((body, key, placement.position));
        }
        for (body, scheme, position) in schemes {
            if !self.voices.chatter_pools.contains_key(&scheme) {
                let pool = self
                    .voices
                    .schemes
                    .cue_with_key(&scheme, sound::EVENT_RANDOM_SOUND, "2d:")
                    .filter(|cue| !cue.names.is_empty() && cue.percent > 0)
                    .map(|cue| (cue.names, cue.percent as f32));
                self.voices.chatter_pools.insert(scheme.clone(), pool);
            }
            let Some(Some((names, period))) = self.voices.chatter_pools.get(&scheme).cloned()
            else {
                continue;
            };
            let priority = self.voices.schemes.priority(sound::EVENT_RANDOM_SOUND);
            let state = &mut self.voices.chatter_rng;
            let mut roll = || {
                *state = state.wrapping_mul(214_013).wrapping_add(2_531_011);
                ((*state >> 16) & 0x7FFF) as f32 * 0.000_030_517_578
            };
            let pool = sound::ChatterPool {
                body,
                scheme: &scheme,
                names: &names,
                period,
                flat: true,
                position,
                priority,
                hold,
            };
            self.audio
                .sound
                .tick_scheme_chatter(&pool, true, now, &mut roll);
        }
    }

    /// «Джоб один раз говорит фразу, когда даёшь ему дробовик» ≙ `sub_583630` + `sub_5805B0`.
    /// `{ПСК}` `sub_583630` (`0x583630`), слот наблюдателя озвучки тела:
    ///
    /// ```c
    /// if ( sub_516670(сущность) != 4 ) return;      // ТОЛЬКО сторона игрока
    /// item = sub_516A10(инвентарь, 2047);           // АКТИВНЫЙ предмет
    /// if ( item == 0 ) return;
    /// if ( ThingInfo(item)+20 == 1 ) sub_5805B0(this, item);   // класс «оружие» -> калибр
    /// ```
    ///
    /// Реплика привязана к тому, что ствол нужного калибра ОКАЗАЛСЯ активным, а не к «дали
    /// предмет»; развилка по калибру — [`crate::logic::sound::weapon_voice`]. Зовётся каждый кадр
    /// из [`Self::tick`] (в каком vtable сидит слот у оригинала, не установлено — прямых вызывающих
    /// ноль). Гейт «тело в игре»: `sub_445B40` (`0x445B40`) пропускает событие банка при
    /// `entity+585 != 0` (кроме события `27`); у порта — [`PopulationPlacement::is_gone`](crate::logic::placement::PopulationPlacement::is_gone).
    pub(in crate::level::scene) fn check_weapon_voices(&mut self) {
        let mut events: Vec<(usize, u8, &'static str)> = Vec::new();
        for (index, placement) in self.bodies() {
            if placement.is_gone() {
                continue;
            }
            if turn::side_of_team(&placement.team) != Some(turn::Side::Player) {
                continue;
            }
            let Some(slot) = Self::active_item_slot_of(placement, carried::class::ANY) else {
                continue;
            };
            let Some(item) = placement.inventory.slot(slot) else {
                continue;
            };
            // `ThingInfo+20 == 1`: ровно класс «оружие», а не «всё, что стреляет».
            if !item.matches_class(carried::class::WEAPON) {
                continue;
            }
            let Some(weapon) = item.weapon(&self.level.item_tables) else {
                continue;
            };
            let Some(voice) = sound::weapon_voice(weapon.caliber) else {
                continue;
            };
            let mask = 1u8 << voice.bit;
            if placement.said_weapon_voices & mask != 0 {
                continue;
            }
            events.push((index, mask, voice.event));
        }
        for (index, mask, event) in events {
            // Бит взводится ПЕРЕД тем, как сказать (`0x5805DF` и три его близнеца): иначе молчащий кубик оставил бы фразу «ещё не сказанной», и она лезла бы каждый кадр.
            if let Some(placement) = self.try_body_mut(index) {
                placement.said_weapon_voices |= mask;
            }
            let Some(scheme) = self
                .try_body(index)
                .map(|placement| placement.sys_name.clone())
            else {
                continue;
            };
            let Some(cue) = self.voices.schemes.cue(&scheme, event) else {
                continue;
            };
            // «Взял оружие» ходит через ОБЩУЮ ветку приоритета `sub_444510` (ключи 29–32 — не из набора «сразу» 3/4/35/37), поэтому здесь тоже арбитраж: строка плоская (`+0x45 = 1`), приоритет — колонка `Priority` (у всех четырёх — 30).
            let priority = self.voices.schemes.priority(event);
            self.audio.sound.note_voice_event(event);
            self.audio
                .sound
                .play_body_cue(index, &scheme, &cue, priority, [0.0; 3], true, false);
        }
    }

    /// ≙ `sub_5287F0` (`0x5287F0`), смена команды: `key_self` — виновнику, `key_others` — КАЖДОМУ
    /// остальному члену отряда игрока.
    ///
    /// ```text
    /// 0x528BF0  push 0x2E        ; событие 46 -- новичку
    /// 0x528C09..0x528C65         ; обход всей команды 4 маской 256
    /// 0x528C45/0x528C4E          ; сравнение с самим собой -- его пропустить
    /// 0x528C5E  push 0x2F        ; событие 47 -- каждому остальному
    /// ```
    ///
    /// Получают ВСЕ, каждый сам бросает кубик на вероятность из данных (`new: …=70%`, у Ойрилла
    /// `1%`). ⚠️ `46 → come` / `47 → new` снято с таблицы переходов Hex-Rays, не побайтово: ошибка
    /// меняет реплики местами.
    /// Получателей выбирает МАСКА ОБХОДА, не строка команды: `{ДИЗ 0x528BF9..0x528C08}` — тройка
    /// масок у `sub_5287F0` перед `call 0x5205F0`:
    ///
    /// ```text
    /// 0x528bf9  push 0x3b0000      ; где -- не сужать
    /// 0x528bfe  push 4             ; чей -- отряд игрока, младшим БАЙТОМ
    /// 0x528c00  push 0x100         ; вид -- ЛЮДИ, а не «все живые»
    /// 0x528c08  call 0x5205f0
    /// ```
    ///
    /// Виновника оригинал пропускает СРАВНЕНИЕМ НОМЕРОВ (`[ДИЗ 0x528C45: mov eax,[edi+4]; 0x528C4E:
    /// cmp eax,[esi+4]]`, `+4` = номер слота, [`registry::Registry`]); отбор порта —
    /// [`Self::player_squad_people`] (реплику не получает машина/торговец с командой `player`).
    /// Реплика РАССЫЛАЕТСЯ по шине (`{ДИЗ 0x528BF4: call 0x518ba0}`, `[ДИЗ 0x528C60: call
    /// 0x518ba0]`): `sub_5287F0` шлёт КОД, в реплику его переводит `HumanSoundStrategy` каждого
    /// тела (`sub_583800`, слот 1 таблицы `0x694A38`).
    pub(in crate::level::scene) fn broadcast_teammate_voices(
        &mut self,
        subject: usize,
        code_self: EntityEvent,
        code_others: EntityEvent,
    ) {
        self.dispatch_entity_event(subject, code_self, EventArg::None);
        let others: Vec<usize> = self
            .player_squad_people()
            .map(|(number, _)| number)
            .filter(|&number| number != subject)
            .collect();
        // Снимок получателей для наблюдения — [`EventBus::teammate_broadcast`]: без него точечный откат этого обхода был бы невидим.
        self.bus.teammate_broadcast.clear();
        self.bus.teammate_broadcast.extend(others.iter().copied());
        for other in others {
            self.dispatch_entity_event(other, code_others, EventArg::None);
        }
    }
}

/// Живая память `StrategyDetail::VisSndPlayer` — два поля наблюдателя `sub_57F3B0`/`sub_583BF0`, по записи на тело-наблюдателя. `{ПСК sub_583BF0}`: карта «уже отреагированных» — единственный гейт повтора: тело говорит «enemy sighted»/«pretty girl» ТОЛЬКО при первой встрече с номером; максимум опасности отличает эскалацию (`treatment low/med/high`) от простой строки.
#[derive(Default)]
pub(in crate::level::scene) struct VisVoiceMemory {
    /// Номера тел, на которые этот наблюдатель УЖЕ реагировал (карта `+16`).
    pub(in crate::level::scene) seen: std::collections::BTreeSet<usize>,
    /// Максимум суммы `danger_points` видимых врагов (`+8`); растёт только вверх.
    pub(in crate::level::scene) max_danger: i32,
}

/// Состояние `StrategyDetail::ShootSndPlayer` — флаги `+8`, записанная цель `+16` и счётчик `+12` автомата `sub_583B20` (три промаха подряд). Биты флагов: `SAME_TARGET` ≙ бит `3` («стреляю повторно по записанной цели», ставит `sub_5833B0` на событии выстрела), `HIT_TARGET` ≙ бит `2` («взрыв моего выстрела лёг на записанную цель», ставит `sub_583240` на событии взрыва). Промах = завершённый выстрел с `SAME_TARGET ∧ ¬HIT_TARGET` (`sub_583B20`: `++counter`; иначе `counter = 0`); третий подряд — реплика «critical miss» и сброс.
#[derive(Default)]
pub(in crate::level::scene) struct ShootVoiceState {
    pub(in crate::level::scene) same_target: bool,
    pub(in crate::level::scene) hit_target: bool,
    pub(in crate::level::scene) miss_streak: u32,
    pub(in crate::level::scene) target: Option<usize>,
}

/// Плоская реплика банка одной строкой — локальный брат приватных `two_d` из `sound::` (конструктор непубличен через границу crate, а реплика нужна без подключа).
pub(in crate::level::scene) const fn two_d_voice(row: &'static str) -> sound::VoiceLine {
    sound::VoiceLine {
        row,
        subkey: "",
        flat: true,
    }
}
