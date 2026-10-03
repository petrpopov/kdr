//! Звук: голоса бойцов и командные реплики.

use crate::level::scene::*;

/// **п.31 аудита (§A8): живая память `StrategyDetail::VisSndPlayer`** — два поля
/// наблюдателя `sub_57F3B0`/`sub_583BF0`, по записи на тело-наблюдателя.
///
/// `[ПСК sub_583BF0]`: карта «уже отреагированных» — единственный гейт повтора: тело
/// говорит «enemy sighted»/«pretty girl» ТОЛЬКО при первой встрече с номером; максимум
/// опасности отличает эскалацию (`treatment low/med/high`) от простой строки.
#[derive(Default)]
pub(in crate::level::scene) struct VisVoiceMemory {
    /// Номера тел, на которые этот наблюдатель УЖЕ реагировал (карта `+16`).
    pub(in crate::level::scene) seen: std::collections::BTreeSet<usize>,
    /// Максимум суммы `danger_points` видимых врагов (`+8`); растёт только вверх.
    pub(in crate::level::scene) max_danger: i32,
}

/// **п.31 аудита (§A8): состояние `StrategyDetail::ShootSndPlayer`** — флаги `+8`,
/// записанная цель `+16` и счётчик `+12` автомата `sub_583B20` (три промаха подряд).
///
/// Биты флагов: `SAME_TARGET` ≙ бит `3` («стреляю повторно по записанной цели», ставит
/// `sub_5833B0` на событии выстрела), `HIT_TARGET` ≙ бит `2` («взрыв моего выстрела лёг
/// на записанную цель», ставит `sub_583240` на событии взрыва). Промах = завершённый
/// выстрел с `SAME_TARGET ∧ ¬HIT_TARGET` (`sub_583B20`: `++counter`; иначе `counter = 0`);
/// третий подряд — реплика «critical miss» и сброс.
#[derive(Default)]
pub(in crate::level::scene) struct ShootVoiceState {
    pub(in crate::level::scene) same_target: bool,
    pub(in crate::level::scene) hit_target: bool,
    pub(in crate::level::scene) miss_streak: u32,
    pub(in crate::level::scene) target: Option<usize>,
}

/// Плоская реплика банка одной строкой — локальный брат `sound::` приватных `two_d`
/// (у crates-границы конструктор непубличен, а реплика нужна без подключа).
pub(in crate::level::scene) const fn two_d_voice(row: &'static str) -> sound::VoiceLine {
    sound::VoiceLine {
        row,
        subkey: "",
        flat: true,
    }
}

impl GameScene {
    /// Plays one row of a body's `Scripts/species/sounds.txt` scheme at that body — through the
    /// PRIORITY arbitration of `sub_444510` ([`sound::SoundBridge::play_body_cue`]).
    ///
    /// The scheme is looked up by the body's `sys_name`. **вывод:** `sub_448F40` keys the table by
    /// its column headers and `sub_447440` takes a scheme name as its argument, but the call that
    /// supplies that argument was not read; `sys_name` is the link because 97 of the 112 column
    /// headers are `people.txt` `sys_name` values verbatim. A body whose `sys_name` names no
    /// column simply has no voice, which is also what the original does with a miss.
    ///
    /// The sole caller is the death path ([`sound::EVENT_DEATH`], bank key `8`): строка `death`
    /// в образе помечена `+0x45 = 0`, то есть реплика ПОЗИЦИОННАЯ (`sub_448930`, группа
    /// `character`), — поэтому `flat == false` литералом. Приоритет берётся колонкой
    /// `Priority` (у `death` — `100`), и смерть МОЖЕТ перебить текущую реплику, но не наоборот.
    pub(in crate::level::scene) fn play_voice(&mut self, body: usize, event: &str) {
        let Some((scheme, position)) = self
            .try_body(body)
            .map(|placement| (placement.sys_name.clone(), placement.position))
        else {
            return;
        };
        let Some(cue) = self.sound_schemes.cue(&scheme, event) else {
            return;
        };
        let priority = self.sound_schemes.priority(event);
        self.sound
            .play_body_cue(&scheme, &cue, priority, position, false, false);
    }

    /// Одна из четырёх реплик о составе отряда — событие строки `teammate`
    /// ([`sound::EVENT_TEAMMATE`]), `key` — подключ (`come:`, `new:`, `leave:`, `dismiss:`).
    ///
    /// Кубик и выбор файла делает [`sound::SoundBridge::enqueue_teammate_cue`]; здесь только
    /// «кому» и «какой подключ». Схема ищется по `sys_name` тела — тем же путём, что и у
    /// [`Self::play_voice`], и по той же причине.
    ///
    /// ⛔ Реплика НЕ играется сразу: она встаёт в очередь, и насос
    /// ([`sound::SoundBridge::pump_voice_queue`]) начинает следующую, только когда предыдущая
    /// доиграла. Это единственная последовательная очередь звука в игре.
    pub(in crate::level::scene) fn play_teammate_voice(&mut self, body: usize, key: &str) {
        let Some(scheme) = self
            .try_body(body)
            .map(|placement| placement.sys_name.clone())
        else {
            return;
        };
        let Some(cue) = self
            .sound_schemes
            .cue_with_key(&scheme, sound::EVENT_TEAMMATE, key)
        else {
            return;
        };
        self.sound.enqueue_teammate_cue(&cue);
    }

    /// **«Джоб один раз говорит фразу, когда даёшь ему дробовик»** ≙ `sub_583630` + `sub_5805B0`.
    ///
    /// `[ПСК]` `sub_583630` (`0x583630`), слот наблюдателя озвучки тела:
    ///
    /// ```c
    /// if ( sub_516670(сущность) != 4 ) return;      // ТОЛЬКО сторона игрока
    /// item = sub_516A10(инвентарь, 2047);           // АКТИВНЫЙ предмет
    /// if ( item == 0 ) return;
    /// if ( ThingInfo(item)+20 == 1 ) sub_5805B0(this, item);   // класс «оружие» -> калибр
    /// ```
    ///
    /// ⇒ реплика привязана не к «дали предмет», а к тому, что ствол нужного калибра ОКАЗАЛСЯ
    /// активным. Развилку по калибру и биты держит [`crate::logic::sound::weapon_voice`], там же
    /// дизассемблер.
    ///
    /// **Откуда зовётся:** каждый кадр из [`Self::tick`], рядом с насосом очереди реплик. У
    /// оригинала это слот наблюдателя, и в каком vtable он сидит — не установлено (прямых
    /// вызывающих ноль, `recon-voice-on-weapon-and-highlight.md` §1.4); порту это и не нужно, у
    /// него «активный предмет» считается тем же [`Self::active_item_slot_of`], которым живёт рука.
    ///
    /// Гейт «тело ещё в игре» — не выдумка порта: `sub_445B40` (`0x445B40`) пропускает событие
    /// банка дальше только при `entity+585 != 0` (единственное исключение — событие `27`).
    /// [`PopulationPlacement::is_gone`] — ближайшее, что у порта под это есть.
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
            let Some(weapon) = item.weapon(&self.item_tables) else {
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
            // Бит взводится ПЕРЕД тем, как сказать (`0x5805DF` и три его близнеца), иначе молчащий
            // кубик оставил бы фразу «ещё не сказанной» и она полезла бы каждый кадр.
            if let Some(placement) = self.try_body_mut(index) {
                placement.said_weapon_voices |= mask;
            }
            let Some(scheme) = self
                .try_body(index)
                .map(|placement| placement.sys_name.clone())
            else {
                continue;
            };
            let Some(cue) = self.sound_schemes.cue(&scheme, event) else {
                continue;
            };
            // «взял оружие» ходит через ОБЩУЮ ветку приоритета `sub_444510`
            // (ключи 29–32 — не из набора «сразу» 3/4/35/37), поэтому и здесь арбитраж:
            // строка плоская (`+0x45 = 1`), приоритет — колонка `Priority` (у всех четырёх — 30).
            let priority = self.sound_schemes.priority(event);
            self.sound
                .play_body_cue(&scheme, &cue, priority, [0.0; 3], true, false);
        }
    }

    /// ≙ `sub_5287F0` (`0x5287F0`), смена команды: сигнал `key_self` виновнику события и
    /// `key_others` КАЖДОМУ остальному члену отряда игрока.
    ///
    /// ```text
    /// 0x528BF0  push 0x2E        ; событие 46 -- новичку
    /// 0x528C09..0x528C65         ; обход всей команды 4 маской 256
    /// 0x528C45/0x528C4E          ; сравнение с самим собой -- его пропустить
    /// 0x528C5E  push 0x2F        ; событие 47 -- каждому остальному
    /// ```
    ///
    /// **Отвечающих никто не выбирает.** Сигнал получают ВСЕ, и каждый сам бросает свой кубик
    /// на вероятность из данных (`new: …=70%` у всех, кроме Ойрилла — у него `1%`). При отряде из
    /// пяти это в среднем 3.5 отозвавшихся — ровно то, что слышал владелец.
    ///
    /// ⚠️ Соответствие `46 → come` / `47 → new` снято разведкой с таблицы переходов Hex-Rays, а не
    /// побайтово (`§UNRESOLVED-1` того же отчёта). Ошибка меняет реплики местами и слышна за одну
    /// вербовку: новичок скажет приветствие вместо «я в деле».
    ///
    /// # `R5.1`: получателей выбирает МАСКА ОБХОДА, а не строка команды
    ///
    /// `[ДИЗ 0x528BF9..0x528C08]` — тройка масок у `sub_5287F0` уложена прямо перед `call
    /// 0x5205F0`:
    ///
    /// ```text
    /// 0x528bf9  push 0x3b0000      ; где -- не сужать
    /// 0x528bfe  push 4             ; чей -- отряд игрока, младшим БАЙТОМ
    /// 0x528c00  push 0x100         ; вид -- ЛЮДИ, а не «все живые»
    /// 0x528c08  call 0x5205f0
    /// ```
    ///
    /// а виновника оригинал пропускает СРАВНЕНИЕМ НОМЕРОВ, а не отсутствием в выдаче
    /// `[ДИЗ 0x528C45: mov eax,[edi+4]; 0x528C4E: cmp eax,[esi+4]]` — то есть поле `+4` записи, то
    /// самое, которое здесь и есть номер слота ([`registry::Registry`] — «номер сущности = индекс
    /// слота»). Отсюда порядок: сначала обход, потом сравнение номеров.
    ///
    /// Разбор трёх снятых предикатов порта — [`Self::player_squad_people`]. Слышимое следствие
    /// ровно одно: реплику пополнения перестаёт получать машина или торговец с командой `player`.
    ///
    /// # `N1`: реплика не играется отсюда, а РАССЫЛАЕТСЯ по шине сущности
    ///
    /// `[ДИЗ 0x528BF4: call 0x518ba0]` и `[ДИЗ 0x528C60: call 0x518ba0]` — `sub_5287F0` не знает
    /// ни про звук, ни про подключи `sounds.txt`: он шлёт КОД, а переводит код в реплику
    /// наблюдатель `HumanSoundStrategy` каждого тела (`sub_583800`, слот 1 таблицы `0x694A38`).
    /// До этой задачи порт звал получателей напрямую, то есть держал у себя чужую развилку.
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
        // `R5f`: снимок получателей для наблюдения — [`Self::teammate_broadcast`], там же и
        // причина, по которой без него точечный откат этого обхода был бы невидим.
        self.teammate_broadcast.clear();
        self.teammate_broadcast.extend(others.iter().copied());
        for other in others {
            self.dispatch_entity_event(other, code_others, EventArg::None);
        }
    }
}
