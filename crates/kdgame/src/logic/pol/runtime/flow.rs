//! Ход среды сценариев: вход и выход с уровня, ходы, смерть тел, разговор.

use super::*;

impl PolRuntime {
    // -- world facts --------------------------------------------------------

    /// A level was entered: announce it to `context(...)` and the squad to `hero(...)`.
    ///
    /// ⚠️ **Order inside this call is load-bearing.** The heroes go in FIRST and the context LAST,
    /// so that `context(h_house,0) & hero(player)` gets its rising edge from the context — the fact
    /// that actually changed. Announcing the context first and the squad second would work just as
    /// well for this particular `&`, but not for a script that only names a context: that node
    /// would go true, notify, and the `hero` side would still be false. Putting the level last
    /// means the level change is always the edge, which is what "entering a level" means.
    pub fn enter_level(&mut self, level: &str, phase: i32, heroes: &[String]) {
        for hero in heroes {
            self.registry.set_hero(hero, true);
        }
        self.registry.set_context(level, phase);
        self.level = Some(level.to_ascii_lowercase());
        self.pump();
        // ≙ `62CBF0/62CED0`: eliminate-задачи живут только на своём уровне.
        self.registry.eliminate_level(level);
    }

    /// The squad is leaving `level` for `destination`. ≙ `ONLEAVELEVEL_SIGNAL`, the bus's `kind=11`.
    ///
    /// The second argument is the DESTINATION: `a_system.act:137` writes
    /// `on_leave_level(pd_5floor,plaza) | on_leave_level(pd_5floor,…)`, which only reads as
    /// "leaving pd_5floor towards plaza". A one-argument node ignores it
    /// ([`super::signal::SignalSpec::matches`]).
    pub fn leave_level(&mut self, level: &str, destination: Option<&str>) {
        self.registry
            .signal_about(SignalKind::LeaveLevel, level, destination);
        self.pump();
    }

    /// Доиграть мгновенные акты очереди — те, что завершаются при нулевом
    /// времени (`Timing::Instant`: сбросы счётчиков, `addrec`, новости). Сцена зовёт это
    /// на УХОДЕ с карты, сразу после [`Self::leave_level`] и ДО постройки сцены
    /// назначения: акты сигнала ухода (`clear_nturns_a` = `on_leave_level(china_town) … :
    /// reset(nturns)`) обязаны лечь в счётчики раньше, чем новый уровень объявит свой
    /// `context` — иначе составное условие `_doors.act` вида `context(L) & nturns = 1 &
    /// c > 0` перевзводится на входе устаревшей единицей (счётчик ещё держит `1`
    /// прошлого визита) и дверь переигрывает анимацию: по два акта `open(door_08)` на
    /// каждый вход (живой прогон; у оригинала `nturns = 1` даёт ОДИН акт на
    /// визит).
    ///
    /// Останавливается на первом акте, которому нужно реальное время (окно реплики, сцена,
    /// ожидание) — его доигрывает обычный [`Self::tick`]; `NoWorld`-мир здесь безопасен,
    /// потому что мгновенные акты мир не трогают.
    ///
    /// **Только СВОИ акты.** Флеш играет весь мгновенный префикс очереди,
    /// включая чужие — так он схлопывал транзиент `1 -> 2 -> 0` счётчика `nturns` в один
    /// синхронный вызов: ставший позади стартовой сцены `inc(nturns)` закончившегося хода
    /// и сигналный `reset(nturns)` уходили в счётчик в ОДНОМ кадре, и ни один наблюдатель
    /// между кадрами двойки не видел (`ending_a_turn` красный, регресс c0cb1009). У
    /// оригинала `sub_5C27D0` гоняет только ГОЛОВУ очереди: чужие акты — по кадру и уже
    /// после смены уровня. Поэтому сцены зовут [`Self::leave_level_flushing_signal`], где
    /// граница чужого префикса снята до сигнала, а этот метод остаётся целиком (`mark = 0`)
    /// для тестов и вызовов с заведомо пустой очередью.
    pub fn flush_instant(&mut self, world: &mut dyn ScriptWorld) {
        self.flush_instant_since(world, 0);
    }

    /// [`Self::flush_instant`] с границей: играет только суффикс очереди с позиции `mark` —
    /// акты, поставленные самим сигналом (и каскадом за ним), — и не двигает чужой префикс
    /// `[0..mark)`: тот снимается с головы ([`ActQueue::split_off_prefix`]), переживает
    /// флеш нетронутым и возвращается на место ([`ActQueue::prepend`]).
    pub fn flush_instant_since(&mut self, world: &mut dyn ScriptWorld, mark: usize) {
        let prefix = self.queue.split_off_prefix(mark);
        let mut guard = 0_usize;
        while !self.queue.is_empty() && guard < 256 {
            guard += 1;
            let before = self.queue.len();
            // Два такта на голову — `start`, затем `update`: мгновенный акт (`Timing::Instant`)
            // завершается ко второму (`Act::is_done` спрашивается перед `update`, never merged).
            self.queue.tick(0.0, world);
            if self.queue.len() < before {
                self.pump();
                self.apply_new_effects();
                continue;
            }
            self.queue.tick(0.0, world);
            if self.queue.len() < before {
                self.pump();
                self.apply_new_effects();
                continue;
            }
            // Голова суффикса требует реального времени (окно реплики, сцена, ожидание) —
            // её доигрывает обычный [`Self::tick`] кадрового насоса, в общем порядке.
            break;
        }
        self.queue.prepend(prefix);
    }

    /// Сигнал ухода и доигрывание ТОЛЬКО его собственных актов — один
    /// вызов, чтобы границу чужого префикса нельзя было снять не вовремя. Сцена зовёт это
    /// на УХОДЕ с карты, ДО постройки сцены назначения: актам сигнала (`clear_nturns_a` =
    /// `on_leave_level(china_town) … : reset(nturns)`) флеш ещё доступен до context-края
    /// новой карты (дверь_08, разбор у [`Self::flush_instant`]), а чужие акты — хвост
    /// стартовой сцены, отложенные счётчики закончившегося хода — переживают шов нетронутыми
    /// и доигрывают по кадру уже на новой карте, как у оригинала.
    pub fn leave_level_flushing_signal(
        &mut self,
        level: &str,
        destination: Option<&str>,
        world: &mut dyn ScriptWorld,
    ) {
        let mark = self.queue.len();
        self.leave_level(level, destination);
        self.flush_instant_since(world, mark);
    }

    /// A new turn began. ≙ `ONSTURN_SIGNAL`, the bus's `kind=6`, emitter `sub_5D0400`.
    ///
    /// The turn is the PLAYER's, and that is the image's own filter rather than a reading of the
    /// campaign. The script layer's observer on the game message bus (`sub_556210`, branch of
    /// message `2`, payload `{side code, phase}`) opens with `[ДИЗ]` `0x5563ca cmp dword ptr
    /// [eax], 4` / `0x5563cd jne skip`: only side `4` — the player — reaches the script layer at
    /// all, and the enemy (`2`) and neutral (`8`) turns are dropped before any signal exists.
    /// Phase `0` then goes to `sub_5C25D0` → kind 6 (`[ДИЗ]` `0x5563da`), phase `1` to
    /// `sub_5C2150` → kind 5 ([`Self::end_turn`]). Recon: `docs/audit/
    /// recon-script-08-death-and-turn-signals.md` §2.5.
    ///
    /// Out of combat the signal still arrives, and that too is disassembled rather than inferred:
    /// the turn ring `sub_557150` sends `{4,1}` and then, at `[ДИЗ]` `0x557224 je 0x557386`,
    /// jumps straight to the "turn began" send for the SAME side instead of rotating the ring, so
    /// the pair `{4,1}`/`{4,0}` goes out on a peaceful map exactly as it does in a firefight.
    /// The shipped campaign agrees: `strigger job_join_call = context(china_town,0) & nturns = 1`
    /// and `trigger crazy_mary_remind = context(club_out) & on_start_turn : inc(...)` both count
    /// turns on maps with nothing hostile on them.
    ///
    /// The signal carries no key — the original subscribes through `sub_5CEE80` (no key) and
    /// broadcasts through `sub_5CFB20(bus, 6)` (empty key), so an empty string here is exact.
    pub fn start_turn(&mut self) {
        self.registry.signal(SignalKind::StartTurn, "");
        self.pump();
    }

    /// The player's turn ended. ≙ `ONETURN_SIGNAL`, the bus's `kind=5`, emitter `sub_5CFBE0`.
    ///
    /// The mirror of [`Self::start_turn`] and gated by the same instruction: `[ДИЗ]` `0x5563ca
    /// cmp dword ptr [eax], 4` admits only the player's side, and `[ДИЗ]` `0x5563e1 cmp eax, 1` /
    /// `0x5563ea call 0x5c2150` turns phase `1` into `sub_5CFB20(bus, 5)` — keyless, like kind 6.
    ///
    /// ⚠️ **No shipped `.act` listens to it**: `on_end_turn` occurs 0 times across all 53 files,
    /// including the 35 commented-out Power of Law leftovers. It is wired anyway because the
    /// engine really does send it — token 123 `ONETURN_SIGNAL`, rule `sub_5E6EA0`, factory
    /// `sub_620A20` — and a runtime that parses the keyword but never raises it would fail the
    /// first mod silently. Recon: same report, §2.7.
    pub fn end_turn(&mut self) {
        self.registry.signal(SignalKind::EndTurn, "");
        self.pump();
    }

    /// A body died. ≙ `ONDEAD_SIGNAL` always, `ONKILL_SIGNAL` only when the player's side did it.
    ///
    /// Both signals live in one emitter, `sub_5D0020`, and the branch between them is `[ДИЗ]`:
    ///
    /// ```text
    /// 0x5d0172  killer sys_id -> basic_string::empty      ; no killer      -> only on_dead
    /// 0x5d0191  entity lookup 0x516550 / 0x515c40, je     ; killer is gone -> only on_dead
    /// 0x5d0197  call 0x516670                             ; *(byte*)(entity+8) = SIDE CODE
    /// 0x5d019c  cmp eax, 4                                ; 4 = the player's side
    /// 0x5d019f  jne …                                     ; anybody else   -> only on_dead
    /// 0x5d01b1  call 0x5cfa60                             ; kind 0 = on_kill(VICTIM)
    /// 0x5d01bb  call 0x5cfa60                             ; kind 1 = on_dead(VICTIM), always
    /// ```
    ///
    /// So `killed_by_player_side` is that three-part predicate, computed by the caller that knows
    /// the killer ([`crate::level::scene::GameScene`]'s death path), and the order here — `Kill`
    /// first, `Dead` second — is the order of those two `call 0x5cfa60` sites.
    ///
    /// ⚠️ **The key of BOTH emissions is the VICTIM's `sys_id`** (`edi = record+0x20` at both
    /// `0x5d01a1` and `0x5d01b7`); the killer never reaches the key, and the `.act` language has
    /// no way to name him.
    ///
    /// The shipped campaign confirms it on a single name: `strigger add_moru_fail = on_dead(lor) :
    /// qsend(add_moru,quest_task_failed)` fails the quest whoever shot `lor`, while `strigger
    /// kill_lor = on_kill(lor) : alignment(bar_guard,player,enemy)` only turns the bar guards
    /// hostile when the squad did. Raising both — this port's behaviour until 2026-08-18 — hung
    /// other people's kills on the player. Recon: `docs/audit/
    /// recon-script-08-death-and-turn-signals.md` §1, §2.2, §2.4.
    ///
    /// **`died_at` is not decoration — it is a third thing this one emitter does.** Before either
    /// signal goes out, `sub_5D0020` writes `{victim sys_id → the victim's position}` into the bus's
    /// fourth hash map (`[ДИЗ]` `0x5D0143 lea ecx, [ebx + 0x3c]`, `0x5D0146 call 0x5cf8d0`), and
    /// that map is what `camfocus`'s SECOND resolution step reads for a body the entity registry no
    /// longer holds. It is written from here rather than beside the caller because splitting one
    /// emitter of the original into two port entry points is defect №6 of `docs/REGLAMENT.md` §6.
    /// See [`super::death_place`] for the disassembly of both ends of that field.
    pub fn body_died(&mut self, sys_name: &str, killed_by_player_side: bool, died_at: [f32; 3]) {
        crate::logic::pol::death_place::record(sys_name, died_at);
        self.registry.set_alive(sys_name, false);
        if killed_by_player_side {
            self.registry.signal(SignalKind::Kill, sys_name);
        }
        self.registry.signal(SignalKind::Dead, sys_name);
        self.pump();
    }

    /// An object was used. ≙ `ONUSE_SIGNAL`, the bus's `kind=2`.
    ///
    /// `what` is the object's own name as the level document spells it; `who` is the `sys_name` of
    /// the body that used it, which is what the signal's second argument is read as
    /// ([`super::signal::SignalSpec::who`]).
    pub fn object_used(&mut self, what: &str, who: Option<&str>) {
        self.registry.signal_about(SignalKind::Use, what, who);
        self.pump();
    }

    /// **E2.** Боец заговорил с кем-то. ≙ `QuestServer::onTalk` (`sub_5D04B0`, `0x5D04B0`) —
    /// вид сигнала **3**, ключ — `sys_name` СОБЕСЕДНИКА.
    ///
    /// `[ДИЗ]` 0x5D0529…0x5D0575, весь стык:
    ///
    /// ```text
    /// 0x005d0529  mov  eax, [ebp+8]          ; запись события
    /// 0x005d052c  add  eax, 0x20             ; +32 = STL-строка sys_name ЦЕЛИ
    /// 0x005d0551  inc  dword ptr [ebx+0x94]  ; ++счётчик разговоров (+148)
    /// 0x005d056e  push 3                     ; <<< ВИД СИГНАЛА = 3
    /// 0x005d0570  push dword ptr [ebp-0x10]  ; ключ = sys_name цели
    /// 0x005d0575  call 0x5cfa60              ; QuestServer::raise(key, kind)
    /// ```
    ///
    /// ⚠️ **Ключ — цель, а не говорящий.** `on_talk(samlee)` срабатывает, когда игрок подошёл к
    /// Сэм Ли, кто бы из отряда к нему ни подошёл; чей боец это был, язык `.act` назвать не умеет.
    /// Тот же импульс закрывает и задачу `talk(X)` квеста ([`super::task`]) — у оригинала это два
    /// подписчика одного сигнала, и здесь тоже.
    ///
    /// **Момент — по завершении ПОДХОДА**, до всякого экрана: событие 7 — первый оператор тела
    /// обоих визиторов `EntityUseManager` (`sub_5723F0` для обычного NPC, `sub_572110` для
    /// торговца), и у торговца прилавок открывается только ПОСЛЕ него
    ///
    /// ⛔ **Двух вещей, которые оригинал делает следом, здесь нет, и обе названы:**
    ///
    /// * **предложение вступить в отряд** (`sub_5C6BF0` + `QuestionBox` `gqs_add_hero`) — функция
    ///   разведкой не разбиралась, кто именно вербуется, не установлено. Домысливать запрещено
    ///   (`docs/REGLAMENT.md`, запрет 2), поэтому порт не предлагает никому;
    /// * **отметка «этот говорил»** (`sub_5CECF0` → множество `QuestServer+152`) — см.
    ///   [`crate::level::scene::GameScene`]'s `finish_say_window`: у оригинала реплики уходят в
    ///   ОЧЕРЕДЬ и играются позже, а множество опрашивается здесь же, поэтому его роль целиком
    ///   берёт на себя третье условие болтовни, [`Self::script_holds_the_game`].
    ///
    /// Возвращает **разрешена ли болтовня** — третье условие `sub_5D04B0` и единственное, которое
    /// порт может проверить: «очередь актов пуста», то есть скрипт на этот разговор промолчал.
    /// Показывает её вызывающий, потому что показ — это уровень
    /// ([`crate::level::scene::GameScene`]'s `play_random_phrase`).
    ///
    /// `carried` — флаг Finder-акта для набора (деньги — «сумма <= кошелёк»,
    /// вещь — скан хранилищ, [`crate::logic::bring`]). Оригиналу он нужен ВНУТРИ обхода:
    /// подписчик BringSignal стоит в списке раньше remind-подписчика, и его импульс (через
    /// `sub_625B20`) записывает в `Quest+100` номер ЭТОЙ рассылки, чем подавляет remind этого же
    /// разговора (`sub_625CF0`). Порт зовёт половину «нашёл» здесь же, по позиции подписчика —
    /// [`Registry::note_bring_finder`].
    pub fn talk(&mut self, target_sys_name: &str, carried: &mut dyn FnMut(&str) -> bool) -> bool {
        self.talks += 1;
        eprintln!(
            "kdr pol: on_talk({target_sys_name}) -- разговор #{}",
            self.talks
        );
        // ≙ `sub_5D04B0`: флаг «идёт рассылка» (+144) и счётчик рассылок (+148) живут, пока
        // обходит подписчиков; гейт remind (`sub_625CF0`) читает оба.
        self.registry.talk_context = Some(self.talks);
        // Половина «нашёл» — по позиции подписчика BringSignal: раньше триггера remind.
        self.registry.note_bring_finder(target_sys_name, carried);
        self.registry.signal(SignalKind::Talk, target_sys_name);
        self.pump();
        // KDR-136/137-хвост (живой прогон 21.09): обход выдач доливается ДО конца
        // разговора — непронесённые и неживые заявки снимаются здесь, внутри импульса
        // (≙ гейтам Finder/`sub_629330` у оригинала), и в очереди выдач остаются только
        // вопросы, которые действительно встанут. Без этого гейт прилавка и болтовни видит
        // голову-«не несём» и разрешает торговлю/фразу, а вопрос следующей bring встаёт
        // поверх открытого прилавка. См. [`super::task::Registry::settle_bring_claims`].
        self.registry.settle_bring_claims(carried);
        // KDR-136/137-хвост, волна 2 (живой прогон 21.09, выдача «формой Б» —
        // `start_task : talk(holder)` + `on start` квестов samlee___1/2/3/9, bartolomiu_2-5):
        // хвост settle — это [`super::task::Registry::bring_resume_walk`], и он ЗАВЕРШАЕТ
        // задачи — переход квеста `NotStarted -> Started` гонит хук `on start` в
        // [`super::quest`]'s `push_fired`, а pump() выше уже отработал. Без этого pump акты
        // выдачи остаются вне очереди до следующего кадра, и гейты возврата читаются
        // пустыми: болтовня успевает открыть окно, прилавок открывается ЭТИМ же кликом, а
        // реплика выдачи приезжает кадром позже ПОВЕРХ прилавка. У оригинала акты хвоста
        // обхода стоят в очереди уже к моменту возврата `sub_5D04B0` (`sub_625B20` качает
        // изнутри обхода) — здесь ровно та же модальность, одним pump.
        self.pump();
        self.registry.talk_context = None;
        // N5: вторая половина тракта разговора. У оригинала подписки `bring` висят на том же
        // сигнале `on_talk(<who>)` (`sub_628740` → `sub_5CED20(…, who, 3)`), и их обработчик
        // `sub_629330` спрашивает игрока модально ПРЯМО ВНУТРИ обхода подписчиков. Заявка не
        // снимается здесь: прокачка `sub_625B20` играет акты ранних подписчиков (начальная сцена
        // с её `inc`) ДО гейтов `sub_629330`, поэтому заявки снимает
        // [`Self::pump_bring_deliveries`] — когда очередь разговора опустела.
        // Болтовня молчит и когда этот разговор заведёт реплику выдачи/вопрос
        // (заявка есть, предмет несем) — ≙ множеству «уже говорил» `QuestServer+152`
        // (`sub_62FCD0` → `sub_5CECF0` вставляет say-акт, `sub_5CF9F0` читает, `sub_473D30`
        // чистит в конце `sub_5D04B0`): без этого болтовня открывала окно реплики, и фраза
        // pre_success упиралась в занятое окно.
        !self.script_holds_the_game() && !self.registry.bring_claim_carried(carried)
    }

    /// ≙ `sub_5C2060()` — «в очереди планировщика есть хотя бы один акт», прикладной смысл:
    /// **скрипт сейчас ведёт игру**.
    ///
    /// Шесть потребителей у оригинала; в
    /// порту первыми появились два: `TradeScreen` не открывается, пока это истинно
    /// (`sub_572110`, шаг 2), и болтовня `random_phrases.txt` не звучит (`sub_5D04B0`).
    ///
    /// ⚠️ НЕ путать с соседним `sub_5C1FF0` — тот отдаёт байт `+8`, реентрантный замок тика
    /// ([`super::sched::ActQueue::is_held`]).
    #[must_use]
    pub fn script_holds_the_game(&self) -> bool {
        !self.queue.is_empty()
    }

    /// Сколько разговоров начато с загрузки — ≙ счётчику `QuestServer+148`, который `sub_5D04B0`
    /// увеличивает на каждом входе. Наблюдаемый выход тракта для тестов.
    #[must_use]
    pub fn talks(&self) -> u64 {
        self.talks
    }
}
