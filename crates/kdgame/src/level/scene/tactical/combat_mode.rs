//! Тактика: боевой режим и его переключение.

use crate::level::scene::*;

impl GameScene {
    /// `sub_5C38F0` -- **does a body hostile to the player's faction exist on this level**, i.e.
    /// is combat mode on ([`Self::combat_mode`]'s own doc for what that gates).
    ///
    /// **There is no visibility, distance or line-of-sight term in this, and that is a
    /// measured fact, not a simplification.** The original walks the global entity table
    /// (`sub_516550` -> `unk_70F648`, 256 slots, emptied by the atexit destructor `sub_67EF10`)
    /// with the widest possible filter (`sub_5205F0(.., 0x700, 0xFF, 0x3B0000)`), and the whole
    /// step function `sub_513AF0` is three bit-masks over `entity+8` -- a TYPE filter. The only
    /// thing that narrows the walk is [`Self::is_hostile_to_player`].
    ///
    /// ⛔ **This is the fix for «комбат мод включается и выключается посреди врагов».** Until
    /// 2026-08-16 this method asked `vision::body_visible` for every player-vs-enemy pair and was
    /// re-run on every step of every walk, so the flag flickered as bodies moved in and out of
    /// sight. The flicker was the port's, not the original's: `PLAN.md`'s warning that «мерцание
    /// может быть ОРИГИНАЛОМ» rested on a [ВЫВ] reading of `sub_5C38F0` that the disassembler now
    /// contradicts.
    ///
    /// ⚠️ It also answers the live-run question «`h_house` грузится сразу В БОЮ — верно ли это?»
    /// with **yes**: 19 of its placements are hostile to `player`
    /// (`oracle/gold/combat_mode_at_load.tsv`), so the original enters that level in combat too.
    ///
    /// *When it is recomputed* is now the cheap part of the question. The original subscribes
    /// `sub_5C3A80` to four signals (`7`, `9`, `14`, `15`; `9` is «relations changed», emitted by
    /// `EnemyDetector`'s own aggression handler `sub_575330`); this port recomputes on a superset
    /// of those moments, and since the predicate no longer depends on anything that changes
    /// between them, recomputing more often can no longer change the answer.
    #[must_use]
    pub(in crate::level::scene) fn recompute_combat_mode(&self) -> bool {
        self.body_numbers()
            .any(|number| self.is_hostile_to_player(number))
    }

    /// Whether combat mode is currently on ([`Self::combat_mode`]'s own doc) -- for a
    /// test/capture that wants to know which side of `sub_5C3800`'s gate this scene is on.
    #[must_use]
    pub fn combat_mode(&self) -> bool {
        self.combat_mode
    }

    /// Подменить суммарную опасность видимых врагов, которую сцена подаёт
    /// плееру музыки. Пишется из [`Self::load_debug`] флагом `-seedanger N`
    /// ([`crate::core::cli::LaunchOptions::seen_danger`]) — порт-аналог того, как
    /// `-sandbox` пишет пин боевого режима; живой замер опасности требует свести бойца
    /// к врагу ходьбой по карте, а снимку/проверке проводки важен сам канал
    /// «сцена → плеер». `None` возвращает живой замер ([`Self::observe_squad_sight`]).
    ///
    /// Взводит пересчёт опасности ([`Self::music`]) — пин для мира неотличим от смены
    /// картины видимости, а changer замечает её только по оповещению (`sub_510340`).
    pub(in crate::level::scene) fn pin_seen_danger(&mut self, danger: Option<i32>) {
        self.squad_seen_danger_override = danger;
        self.music.notice_danger_change();
    }

    /// Действующий вход опасности: пин или живой замер этого кадра.
    #[must_use]
    pub(in crate::level::scene) fn effective_seen_danger(&self) -> i32 {
        self.squad_seen_danger_override
            .unwrap_or(self.squad_seen_danger)
    }

    /// `sub_5C3AC0` -- **the SILENT resync**, the second writer of the flag the original has and
    /// this port did not (`PLAN.md` К2, closed by `docs/audit/recon-combat-mode-k1-k3.md` §3).
    ///
    /// It stores the freshly computed flag and does nothing else: no MP handout, no event. Its one
    /// caller is `sub_5C2970`, the game-logic RESET, reached from `sub_5C2A50` (entering a level) --
    /// so the shape is «reset the logic quietly, build the level, then run the loud version
    /// (`sub_5C3D60(1)`) once it stands». The `PLAN.md` guess that it exists to swallow surplus MP
    /// handouts during flicker did NOT hold up.
    ///
    /// ⛔ Its third statement, `[esi+0x12] = 0`, is deliberately NOT reproduced: that byte is
    /// «a script act is forcing the turn engine on», written only by `PoL` acts
    /// ([ДИЗ] `0x630BCB`, `0x63331C`) and read only by the logic tick (`sub_46B900`). This port has
    /// no act interpreter, so a field for it would be a field nothing ever raises.
    pub fn resync_combat_mode_silently(&mut self) {
        self.combat_mode = self
            .combat_mode_override
            .unwrap_or_else(|| self.recompute_combat_mode());
    }

    /// re-derives [`Self::combat_mode`] -- from [`Self::combat_mode_override`] when a
    /// test/capture pinned one, from the population ([`Self::recompute_combat_mode`]) otherwise.
    /// Called at the start of every turn and at the end of every walk this scene drives.
    ///
    /// A flag that actually CHANGED value drops the cached move-range overlay: this port's own
    /// out-of-combat range is unbounded (`Self::overlay_anchor_budget_hexes`), so the highlight's
    /// width depends on the flag even when the anchor has not moved. See
    /// [`Self::grid_overlay_layers`]'s "when `front` is rebuilt" section for the events the ORIGINAL
    /// rebuilds on -- this is the one addition to that list, and it exists because of a port
    /// decision (unbounded out-of-combat range), not because the original does it.
    ///
    /// # A flag that CHANGED also refills every body's move points (P1, 2026-08-16)
    ///
    /// `sub_5C3A80` does not merely store the new byte: entering combat it calls `sub_5C39D0` and
    /// leaving it `sub_5C3AE0`, and BOTH walk every entity and assign the full turn's worth
    /// (`sub_51FCC0(stats, sub_5165F0(person))`). [`Self::restore_mp_on_combat_flip`] is that half.
    /// It had never been wired, which is the whole of the live-run report «очки действий не
    /// списывались, а потом мгновенно кончились» -- see that method's own doc for the measurement.
    pub(in crate::level::scene) fn refresh_combat_mode(&mut self) {
        let before = self.combat_mode;
        self.combat_mode = self
            .combat_mode_override
            .unwrap_or_else(|| self.recompute_combat_mode());
        if self.combat_mode != before {
            // `sub_5C3A80`: the refill comes with the flag, in the same handler, on both edges.
            self.restore_mp_on_combat_flip();
            self.anchored_overlay = None;
            self.grid_overlay_dirty = true;
            // ≙ события 0x17/0x18 смены боевого режима (`sub_5102B0` слушает 0x17
            // и взводит пересчёт опасности; вход 0x18 оригиналом не обрабатывается — см.
            // доку `crate::logic::music` о намеренной симметрии): пересчитать опасность
            // на следующем опросе плеера.
            self.music.notice_danger_change();
        }
    }

    /// `sub_5C39D0` (and the MP half of `sub_5C3AE0`): on EVERY change of the combat flag, every
    /// body on the level gets its move points assigned back to a full turn's worth
    /// ([`crate::logic::movepoints::CharacterMovement::turn_start_mp`], `sub_5165F0`) through
    /// `sub_51FCC0` -- the assignment itself is [`turn::mp_restore`].
    ///
    /// # `R5f`: разбор `sub_5C39D0` переехал сюда, к отбору
    ///
    /// `sub_5C3A80` (наблюдатель видимости) сравнивает свежий `sub_5C38F0()` с сохранённым байтом
    /// `+16` и, если тот изменился, зовёт `sub_5C39D0` (бой ВКЛючился) либо `sub_5C3AE0` (бой
    /// ВЫКлючился). Обе ветки обходят все тела (`sub_5205F0(entities, 0x700, 0xFF, 0x3B0000)`) и
    /// делают одно и то же с очками хода:
    ///
    /// ```text
    /// sub_51FCC0(stats, sub_5165F0(person))     // stats[+12] = max(0, полный запас на ход)
    /// ```
    ///
    /// — то есть ПРИСВАИВАНИЕ полного запаса, ровно то же, что [`Self::begin_side_turn`] делает на
    /// старте хода, только без сужения по стороне: пополняются ВСЕ тела сразу. `sub_5C3AE0` вдобавок
    /// восстанавливает здоровье/выносливость и чистит слоты — это не очки хода, и сюда не входит.
    ///
    /// **Зачем это существенно.** Вне боя `sub_518DF0` не списывает ничего
    /// ([`movepoints::spend_mp`]), а ход у игрока не меняется (`sub_557150` отдаёт ход обратно),
    /// значит пополнение начала хода вне боя не срабатывает НИ РАЗУ. Единственное, что возвращает
    /// бойцу очки после боя, — этот вызов; числа замера — ниже.
    ///
    /// **Стоп на мёртвом теле — досрочный `return` из ВСЕЙ функции, воспроизведён (`R9`).**
    /// В оригинале оба обхода прерываются ЦЕЛИКОМ на первом же ЧЕЛОВЕКЕ с нулевым HP:
    /// вход — `[ДИЗ 0x5C3A3B call 0x516340; 0x5C3A40 test eax,eax; 0x5C3A42 je 0x5C3A6B]`,
    /// выход — `[ДИЗ 0x5C3B73; 0x5C3B78 test; 0x5C3B7A je 0x5C3D4E]`, и в обоих случаях прыжок
    /// идёт на эпилог (`pop esi/pop edi/ret`), а не на следующую итерацию — шаг итератора
    /// (`0x5C3A61` / `jmp 0x5C3B30`) и всё после него не выполняются. Порядок внутри итерации
    /// снят дизассемблером и он НЕСУЩИЙ: проверка HP стоит ДО заливки MP текущего тела
    /// (`0x5C3A5C` / `0x5C3B98`), то есть тело-труп своих очков не получает вовсе, а все
    /// ПОСЛЕДУЮЩИЕ тела (по возрастанию номера слота) не обрабатываются. Записи о «долге `R9`»
    /// в `crates/kdgame/oracle/KNOWN_DIVERGENCES.md` и в прежней редакции этого дока сняты
    /// как исполненные.
    ///
    /// # Why this is what the live run was reporting, in numbers
    ///
    /// Measured on `h_house`, one player body (`sys_name="player"`, placement `#14`), `59` MP,
    /// `4` MP/hex walking and `3` running:
    ///
    /// * the level loads with combat mode ON (that body really does see one of the map's 21
    ///   enemies), so the first run costs: `59 -> 56 -> ... -> 2` over 19 hexes of a 76-hex route,
    ///   and the walk stops there, out of budget;
    /// * the walk ends, [`Self::refresh_combat_mode`] runs, nobody is in sight any more and the flag
    ///   goes OFF. From here [`movepoints::spend_mp`] deducts nothing at all (`sub_518DF0`'s own
    ///   gate) and the range overlay is unbounded -- **this is the "ran the whole map on foot and
    ///   the points never moved" half, and it is faithful**;
    /// * out of combat the turn never changes hands either (`sub_557150` hands the player its own
    ///   turn straight back), so [`Self::begin_side_turn`] never fires and NOTHING refills the
    ///   balance. It stays at `2`;
    /// * an enemy comes back into view, the flag goes ON, and the body is left holding `2` MP
    ///   against a `3` MP hex: [`movepoints::hex_budget`] answers `0`, `MovingBody::start` refuses
    ///   the route outright and the body cannot take a single step -- **the "and then the points
    ///   instantly ran out" half**.
    ///
    /// One missing call, both halves. With it, the body leaves combat on a full `59` (which is what
    /// the player sees while running around out of combat) and enters the next fight on a full `59`.
    ///
    /// ⛔ **Устаревшая формулировка «мёртвые пропускаются» снята (`R9`).** Раньше здесь стояло
    /// «пропуск мёртвых держится тем, что отбор строковый», а после `R5f` — просто «правило
    /// ещё живо». Оба текста описывали поведение, ПРОТИВОПОЛОЖНОЕ оригиналу: оригинал на трупе
    /// ОБРЫВАЕТ весь обход (см. абзац «Стоп на мёртвом теле» выше), а не пропускает тело.
    /// Формально «пропуск» у порта возникал из фильтра `!placement.is_gone()`, где
    /// [`PopulationPlacement::is_gone`] — это «здоровье равно нулю», то есть мёртвое тело.
    /// Исчезнувшие (`disappear`) тела в обходе и так не приходят: глагол стирает запись
    /// реестра целиком (его собственный док, `[ПСК 0x51F590]`). Фильтр снят; ветка
    /// техники/торговца — «не человек», а не «мёртв», и в ней досрочного возврата нет
    /// ([`Self::is_not_a_person_of_the_flip`]).
    pub(in crate::level::scene) fn restore_mp_on_combat_flip(&mut self) {
        let walk = if self.combat_mode {
            self.combat_enter_handout()
        } else {
            self.combat_exit_recalc()
        };
        eprintln!(
            "kdr level {}: COMBAT MODE {} -- {} ({} bodies on the level)",
            self.level_name,
            if self.combat_mode { "ON" } else { "OFF" },
            match walk {
                CombatFlipWalk::Completed => {
                    "the flip walk ran to the end"
                }
                CombatFlipWalk::AbortedAtCorpse => {
                    "the flip walk ABORTED at a zero-HP body -- the rest of the roster is untouched, as sub_5C39D0/sub_5C3AE0 do"
                }
            },
            self.bodies().count(),
        );
    }

    /// **`sub_5C39D0`, вход в бой: раздать очки хода — и ОБОРВАТЬСЯ на трупе.** Разбор узла и
    /// адреса — в доке [`Self::restore_mp_on_combat_flip`] и [`CombatFlipWalk`].
    ///
    /// ```text
    /// 0x5C3A22  call [eax+0x14]   ; слот +20 -- «это человек?»
    /// 0x5C3A27  je 0x5C3A61       ; не человек -- шаг итератора (continue), БЕЗ заливки
    /// 0x5C3A3B  call 0x516340     ; живое HP пула
    /// 0x5C3A42  je 0x5C3A6B       ; ноль -- ЭПИЛОГ ВСЕЙ ФУНКЦИИ (pop esi/edi; ret)
    /// 0x5C3A5C  call 0x51FCC0     ; только здесь -- заливка MP текущего тела
    /// ```
    ///
    /// Присваивание — [`turn::mp_restore`] (`sub_51FCC0`: СТОРА, `max(0, …)`), отбор — маска
    /// [`Self::bodies`]; тело без снимка движения (`None`) своего баланса не получает и баланса
    /// не заводит, как и раньше.
    pub(in crate::level::scene) fn combat_enter_handout(&mut self) -> CombatFlipWalk {
        let numbers: Vec<usize> = self.bodies().map(|(number, _)| number).collect();
        for number in numbers {
            let Some(placement) = self.try_body(number) else {
                continue;
            };
            // Слот +20 у техники и торговца отвечает NULL: «не человек» — шаг итератора,
            // у них ни проверки HP, ни человеческой заливки (`0x5C3A27`).
            if Self::is_not_a_person_of_the_flip(placement) {
                continue;
            }
            let Some(health) = placement.health else {
                // Человек с нечитаемым пулом у оригинала невыразим (у всякой записи-человека
                // есть цепочка `sub_516680`); у порта это тело с неразрешённым `sys_name`.
                // Прочесть HP нечем — значит и обрываться не на чем; пропуск.
                continue;
            };
            // `[ДИЗ 0x5C3A42]` — ДО заливки MP (0x5C3A5C): труп своих очков не получает,
            // все последующие тела не обрабатываются.
            if health.current == 0 {
                return CombatFlipWalk::AbortedAtCorpse;
            }
            if let Some(snapshot) = placement.movement.as_ref().map(|m| m.turn_start_mp) {
                if placement.current_mp.is_some() {
                    let restored = turn::mp_restore([(number, Some(snapshot))]);
                    if let Some(&(_, mp)) = restored.first() {
                        let placement = self.try_body_mut(number).expect("номер из того же обхода");
                        // `None` остаётся `None` — см. док [`Self::restore_mp_on_combat_flip`].
                        placement.current_mp = Some(mp);
                    }
                }
            }
        }
        CombatFlipWalk::Completed
    }

    /// **`sub_5C3AE0`, выход из боя: очки хода + вторая половина узла — лечение HP до полного
    /// и сброс пяти слотов ранений.** Адреса — в доке [`Self::restore_mp_on_combat_flip`] и
    /// [`CombatFlipWalk`]; что НЕ перенесено — в `crates/kdgame/oracle/KNOWN_DIVERGENCES.md`
    /// (запись `sub_5C3AE0`).
    ///
    /// Порядок на тело — оригинальный, снят дизассемблером:
    ///
    /// ```text
    /// 0x5C3B53  call [eax+0x14]   ; «это человек?»; NULL -> ветка машины (0x5C3D08)
    /// 0x5C3B73  call 0x516340     ; живое HP
    /// 0x5C3B7A  je 0x5C3D4E       ; ноль -- эпилог, МИМО хвоста 0x5C3D42 (sub_52BBF0)
    /// 0x5C3B98  call 0x51FCC0     ; MP := полный запас
    /// 0x5C3BE9  call 0x514480     ; пул+9 к базе        -- НЕ перенесено: живого пула статов нет
    /// 0x5C3C22  call 0x5140D0     ; пул+10 к базе       -- НЕ перенесено: там же
    /// 0x5C3C51  call 0x514140     ; ловкость (пул+13) к базе -- НЕ перенесено: там же
    /// 0x5C3C58  call 0x514BC0     ; обнуление блока накопителей пула -- НЕ перенесено: там же
    /// 0x5C3C60  loop i=0..4: call 0x51FAA0(this=C, i, 0)   ; ПЯТЬ слотов ранений := 0
    /// 0x5C3CAA  call 0x5142C0(пул, max-текущее)            ; лечение ДО ПОЛНОГО
    /// 0x5C3CC5  je 0x5C3CDA       ; HP не изменилось -- оповещения пропускаются
    /// 0x5C3CC9  call 0x529C10     ; «aiu_got_health» -- НЕ перенесено: шины подписчиков нет
    /// 0x5C3CD2  call 0x5C3770     ; синхронизация статов -- НЕ перенесено: там же
    /// 0x5C3CE5  call 0x51FD80(C, 0)  ; курсор быстрого доступа := 0 -- НЕ перенесено
    /// 0x5C3CF3  call 0x547770     ; сброс боевого состояния оружия -- НЕ перенесено
    /// ```
    ///
    /// # Про «лечение до полного» — почему это HP, а не выносливость
    ///
    /// Проверено по использующим: `sub_516340` на пуле — живое HP (единственный писатель —
    /// `sub_5142C0`, заметка корпуса `0x5142C0`); цель лечения `sub_516500(параметры)` —
    /// `*(параметры+0)` — та же величина, которой `sub_5697A0` делит HP в полоске здоровья
    /// (`hp / sub_516500 < 0.5`), а `sub_526B50` сравнивает с ней «здоров полностью». Оба
    /// использования дают «максимум здоровья»; у порта это пара
    /// [`crate::logic::health::Health::current`]/`.max`, и лечение — тот же кламп
    /// [`crate::logic::health::Health::apply_delta`], что у подмосковья и аптечки
    /// (`max − current > 0` вне полного здоровья; при полном — `0`, no-op).
    ///
    /// # Пять слотов
    ///
    /// `sub_51FAA0(C, i, 0)` для `i = 0..5` — это `pool+23..+27`, пять слотов ранений; у порта
    /// они уже есть — [`PopulationPlacement::stat_penalties`] (его док: «`sub_526B50`'s
    /// `pool+23..+27`»). Сброс — ДО лечения, как у оригинала; лечение идёт мимо
    /// [`crate::logic::treatment::StatPenalties::after_health_change`] (прямой
    /// [`crate::logic::health::Health::apply_delta`]), чтобы водитель шрамов не сработал второй
    /// раз поверх явного сброса.
    pub(in crate::level::scene) fn combat_exit_recalc(&mut self) -> CombatFlipWalk {
        let numbers: Vec<usize> = self.bodies().map(|(number, _)| number).collect();
        for number in numbers {
            let Some(placement) = self.try_body(number) else {
                continue;
            };
            // Слот +20 отвечает NULL -> ветка техники `[ДИЗ 0x5C3D08]`: у машины свой пул очков
            // (`sub_51FD00`, портом не моделируется — `KNOWN_DIVERGENCES`, «Vehicles have no
            // MP»), а проверки HP на этой ветке НЕТ. Торговец «не человек» в обеих ветках.
            if Self::is_not_a_person_of_the_flip(placement) {
                continue;
            }
            let Some(mut health) = placement.health else {
                continue; // см. ту же ветку в [`Self::combat_enter_handout`]
            };
            // `[ДИЗ 0x5C3B7A]` — эпилог МИМО хвоста: обрыв всего обхода.
            if health.current == 0 {
                return CombatFlipWalk::AbortedAtCorpse;
            }
            // 1. `[ДИЗ 0x5C3B98]` — MP := полный запас; та же форма, что на входе в бой.
            if let Some(snapshot) = placement.movement.as_ref().map(|m| m.turn_start_mp) {
                if placement.current_mp.is_some() {
                    let restored = turn::mp_restore([(number, Some(snapshot))]);
                    if let Some(&(_, mp)) = restored.first() {
                        let placement = self.try_body_mut(number).expect("номер из того же обхода");
                        placement.current_mp = Some(mp);
                    }
                }
            }
            // 2. `[ДИЗ 0x5C3C60..0x5C3C6E]` — пять слотов ранений := 0.
            let placement = self.try_body_mut(number).expect("номер из того же обхода");
            placement.stat_penalties = crate::logic::treatment::StatPenalties::default();
            // 3. `[ДИЗ 0x5C3CAA]` — лечение ДО ПОЛНОГО: `sub_5142C0(пул, max − текущее)`.
            let before = health.current;
            health.apply_delta(health.max - health.current);
            let healed = health.current != before;
            let placement = self.try_body_mut(number).expect("номер из того же обхода");
            placement.health = Some(health);
            // 4. `[ДИЗ 0x5C3CC5]` — при изменившемся HP идут оповещения; у порта подписчиков
            // нет, поэтому здесь пусто — и это НЕ молчаливое
            // расхождение, а перечисленное выше.
            let _ = healed;
        }
        CombatFlipWalk::Completed
    }

    /// «Это человек?» для обоих обходов смены боевого режима — слот +20 записи
    /// (`[ДИЗ 0x5C3A22]` / `[ДИЗ 0x5C3B53]`, `call [eax+0x14]`): техника и торговец отвечают
    /// NULL. У порта ответ даёт секция: [`Section::Vehicles`] — машина (у неё в оригинале СВОЯ
    /// ветка выхода с собственным пулом очков, портом не моделируемая), [`Section::Traders`] —
    /// прилавок (не `GraphHuman`/`GraphTech` вовсе — док [`PopulationPlacement::health`]).
    pub(in crate::level::scene) fn is_not_a_person_of_the_flip(
        placement: &PopulationPlacement,
    ) -> bool {
        placement.is_vehicle || placement.section == Section::Traders
    }

    /// Seats the three sides every shipped level registers, in `sub_557150`'s own order --
    /// [`turn::REGISTERED_SIDES`]. The player's own side gets a `turn_ring::HumanPlayer` (it holds
    /// the turn until `Enter` asks), the other two get `turn_ring::ComputerPlayer` stubs.
    pub(in crate::level::scene) fn seat_registered_sides() -> TurnRing {
        let mut ring = TurnRing::new();
        for (slot, side) in turn::REGISTERED_SIDES.into_iter().enumerate() {
            let code = i32::try_from(side.code()).unwrap_or(0);
            if side == turn::Side::Player {
                ring.seat(slot, Box::new(turn_ring::HumanPlayer::new(code)));
            } else {
                ring.seat(slot, Box::new(turn_ring::ComputerPlayer::new(code)));
            }
        }
        ring
    }
}

/// **`R9`: как кончился обход на смене боевого режима** — [`GameScene::
/// restore_mp_on_combat_flip`].
///
/// У оригинала штатное исчерпание итератора и досрочный возврат по трупу уходят в РАЗНЫЕ точки
/// эпилога — но только на ВЫХОДЕ из боя (`sub_5C3AE0`): исчерпание — на хвост функции
/// (`[ДИЗ 0x5C3B49: je 0x5C3D42]` → `sub_52BBF0()->слот 1`), труп — мимо него
/// (`[ДИЗ 0x5C3B7A: je 0x5C3D4E]` → сразу `pop edi/esi/ebx; ret`). У ВХОДА (`sub_5C39D0`)
/// хвоста нет вовсе, и обе ветки уходят в ОДИН эпилог (`[ДИЗ 0x5C3A1C: je 0x5C3A6B]` и
/// `[ДИЗ 0x5C3A42: je 0x5C3A6B]` — адрес назначения общий), так что наблюдаемо `return` там
/// от `break` не отличается. То есть `return` отличается от `break` ровно тем, что хвост не
/// выполняется, — это несущее различие ВЫХОДА, перенесённое СТРУКТУРОЙ в общее перечисление
/// (вход сообщает его тоже — ради одной формы на оба узла, наблюдаемо это только в логе).
/// Сам хвост (`sub_52BBF0` = ленивый синглтон `AIUtilsDetail::RiskAreaImp`,
/// слот 1 = `sub_52F740`, рассылка «сброситься» списку зарегистрированных risk-site'ов и
/// очистка вектора) портом не воспроизводится: ни risk-area подсистемы, ни подписчиков у
/// порта нет (подробно — `crates/kdgame/oracle/KNOWN_DIVERGENCES.md`, запись `sub_5C3AE0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::level::scene) enum CombatFlipWalk {
    /// Обошёл все записи до конца — хвост функции выполняется.
    Completed,
    /// Уперся в тело с нулевым HP — досрочный возврат МИМО хвоста; всё после этого тела
    /// (включая его собственную заливку MP — проверка стоит раньше, `[ДИЗ 0x5C3A42]` перед
    /// `[ДИЗ 0x5C3A5C]`) не выполняется.
    AbortedAtCorpse,
}
