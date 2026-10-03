//! Доставки и тик среды сценариев: заявки, насос доставок, новые эффекты.

use super::*;

impl PolRuntime {
    /// **/баг26.** Есть ли среди заявок ЭТОГО разговора живая bring-задача, по которой
    /// вопрос «Вы желаете отдать предметы?» стоит задать: задача включена и не решена
    /// (`super::task::Registry::bring_claim_alive`) и флаг Finder-акта предмет находит
    /// (`carried` — [`crate::logic::bring`]).
    ///
    /// Зачем: у оригинала вопрос отыгрывается ВНУТРИ обхода подписчиков `on_talk`
    /// (`sub_629330` → модальный `sub_550A90`), поэтому гейт прилавка `sub_5C2060` (шаг 2
    /// `sub_572110`) видит его ИСХОД — на «да» очередь уже несёт акты `on success`, и экран
    /// в этот клик не открывается вовсе. Порт поднимает вопрос кадрами позже
    /// ([`Self::pump_bring_deliveries`]), так что на шаге 2 его исход ещё неизвестен — гейт
    /// спрашивает предсказание. Кто читает: [`crate::level::scene::GameScene`]'s
    /// `finish_use_approach`.
    #[must_use]
    pub fn bring_claim_will_ask(&self, carried: &mut dyn FnMut(&str) -> bool) -> bool {
        self.registry.bring_claim_will_ask(carried)
    }

    /// **/баг26.** Очередь выдач [`Self::pump_bring_deliveries`] пуста: ни вопроса
    /// «отдать?», ни отложенного ответа мир сейчас не ждёт. Вторая половина условия «разговор
    /// доигран», на которую опирается отложенное открытие прилавка.
    #[must_use]
    pub fn bring_deliveries_settled(&self) -> bool {
        self.bring_pending.is_empty()
    }

    // -- the frame ----------------------------------------------------------

    /// One logic frame. `dt` is seconds since the previous one.
    ///
    /// Six steps, in an order that matters: queue whatever fired since the last frame, run one
    /// frame of the head act, apply the writes that frame produced — which can fire further
    /// triggers and move quests, inside this call — queue those too, honour a quest that is
    /// waiting on `on pre_success`, walk the bring deliveries — whose resume walks can fire
    /// further quest hooks — and queue THOSE as well, before the frame's readers ask the gates.
    ///
    /// `world` is the level the acts may touch ([`ScriptWorld`], task C0). It is threaded straight
    /// down to the act bodies and read nowhere in this module: `apply_new_effects` below stays the
    /// applier of the counter, journal and `qsend` verbs, whose addressee is the registry rather
    /// than the level (`docs/superpowers/specs/2026-08-19-script-engine-session-c-seam.md` §1).
    pub fn tick(&mut self, dt: f32, world: &mut dyn ScriptWorld) {
        self.pump();
        self.queue.tick(dt, world);
        self.apply_new_effects();
        self.pump();
        self.drain_pre_success(dt, world);
        self.pump_bring_deliveries(world);
        // KDR-136/137-хвост, волна 2 (живой прогон 21.09): выдачи «предмета нет» /
        // «задача вне игры» / «мертва» / «нечем спросить» доигрывают
        // [`super::task::Registry::bring_resume_walk`] БЕЗ своего pump (он стоит только
        // в ветке ответа «да/нет»), и хук `on start` квеста, выданного этим хвостом,
        // остаётся в `registry.fired`. Гейт отложенного прилавка читается сценой ТЕМ ЖЕ
        // кадром после tick — пустая очередь отвечала «торговля можно», и прилавок
        // открывался на кадр раньше реплики выдачи (≙ `sub_5C2060` у оригинала: вопрос и
        // реплика модальны ВНУТРИ обхода, к возврату очередь уже несёт акты хвоста).
        self.pump();
    }

    /// Очередь выдач пополняется заявками реестра — и из [`Self::talk`] (заявка этого импульса),
    /// и после каждого [`Registry::bring_resume_walk`] (следующие bring того же разговора):
    /// у оригинала вопросы модальны и встают друг за другом В ОДНОМ разговоре, поэтому обход,
    /// продолженный после ответа, имеет право поставить следующий вопрос немедленно.
    pub(super) fn enqueue_bring_claims(
        &mut self,
        claims: Vec<crate::logic::pol::task::BringClaim>,
    ) {
        for claim in claims {
            eprintln!(
                "kdr pol: bring {} -> {} -- разговор дошёл до задачи «принести»",
                claim.item, claim.who
            );
            self.bring_pending.push(BringDelivery {
                task: claim.task,
                item: claim.item,
                who: claim.who,
                stage: BringStage::Found,
            });
        }
    }

    /// **N5.** Довести выдачи «принеси предмет» до конца. ≙ два обработчика одного импульса
    /// `on_talk(<who>)`:
    ///
    /// * половина «нашёл» (`sub_629260`): предмет разрешён по `item_sets.txt` — импульс
    ///   `BringSignal`, и `on pre_success` квеста обязан ДОИГРАТЬ до вопроса
    ///   (`sub_625B20` качает очередь изнутри обработчика); в порту это [`Self::drain_pre_success`]
    ///   шагом выше, поэтому стадия [`BringStage::Found`] просто ждёт его опустошения;
    /// * половина «отдай» (`sub_629330`): вопрос `qqs_want_give_item` (та же модальная форма, что
    ///   «выйти на уровень?»), «да» — изъятие предмета из хранилищ стороны игрока и завершение
    ///   задачи; после ответа продолжается ПРИОСТАНОВЛЕННЫЙ обход задач
    ///   ([`Registry::bring_resume_walk`]) — у оригинала он и не останавливался, вопрос блокировал
    ///   его изнутри.
    ///
    /// Выдачи разбираются строго по одной, головой очереди: у оригинала вопросы модальны и
    /// встают друг за другом.
    pub(super) fn pump_bring_deliveries(&mut self, world: &mut dyn ScriptWorld) {
        loop {
            if self.bring_pending.is_empty() {
                let claims = self.registry.take_bring_claims();
                if claims.is_empty() {
                    return;
                }
                self.enqueue_bring_claims(claims);
            }
            // Вопрос не ждёт ОЧЕРЕДИ целиком: у оригинала он задаётся на позиции
            // обхода, а её хвост (условия после парковой bring — при обратном обходе это
            // стартовые сцены) играет уже ПОСЛЕ модального ответа. Ждать остаётся только
            // открытое окно реплики — двух модальных окон друг на друге не бывает.
            if self.queue.is_held() {
                return;
            }
            let Some(head) = self.bring_pending.first().cloned() else {
                return;
            };
            match head.stage {
                BringStage::Found => {
                    // ≙ `sub_629260` (половина «нашёл»): импульс конкретного `BringSignal`
                    // задачи. Гейт — флаг Finder-акта (`[ДИЗ 0x6292fb]`): не несём — ни
                    // импульса (реплики `on pre_success` нет), ни вопроса.
                    if !world.squad_carries(&head.item) {
                        eprintln!(
                            "kdr pol: bring {} -> {} -- предмета у отряда нет, импульса и \
                             вопроса нет",
                            head.item, head.who
                        );
                        self.registry.bring_resume_walk(false);
                        self.bring_pending.remove(0);
                        self.take_resumed_claims();
                        continue;
                    }
                    self.registry.quest_pre_success(head.task);
                    self.bring_pending[0].stage = BringStage::FoundWait;
                    if !self.registry.quest_pre_success_pending().is_empty() {
                        return;
                    }
                }
                BringStage::FoundWait => {
                    if !self.registry.quest_pre_success_pending().is_empty() {
                        return;
                    }
                }
                BringStage::Ask => {
                    // Гейты `sub_629330`, перечитанные на позиции обхода: enabled && не решена
                    // и флаг Finder-акта ещё раз (`[ДИЗ 0x6293e8]` — свой скан своей половины).
                    if !self.registry.bring_claim_alive(head.task)
                        || !world.squad_carries(&head.item)
                    {
                        eprintln!(
                            "kdr pol: bring {} -> {} -- задача вне игры, вопроса нет",
                            head.item, head.who
                        );
                        self.registry.bring_resume_walk(false);
                        self.bring_pending.remove(0);
                        self.take_resumed_claims();
                        continue;
                    }
                    let Some(answer) = world.bring_answer() else {
                        return; // игрок ещё думает -- очередь и мир ждут
                    };
                    let (item, who) = (head.item.clone(), head.who.clone());
                    if answer {
                        // ≙ `ThingsTaker` (`sub_628FA0`): один экземпляр уходит из хранилищ
                        // стороны игрока. Оригинал завершает задачу и когда изымать нечего —
                        // [`ScriptWorld::take_from_squad`] поэтому и не гейтит завершение.
                        if world.take_from_squad(&item) {
                            eprintln!("kdr pol: bring {item} -> {who} -- предмет взят");
                        } else {
                            eprintln!(
                                "kdr pol: bring {item} -> {who} -- изымать нечего (как в оригинале)"
                            );
                        }
                        // (`629330` меняет поля ТОЛЬКО СВОЕГО this): завершается
                        // одна задача — та, чья заявка подняла вопрос. Прежний массовый
                        // `task_bring_taken(item, who)` закрывал ВСЕ задачи пары: второй
                        // независимый bring с теми же item/who умирал чужим «да»
                        // (воспроизведено 13.09: обе задачи Completed после одного изъятия).
                        // Завершение нужной задачи делает `bring_resume_walk(true)` ниже —
                        // по своему suspended.task.
                    } else {
                        eprintln!("kdr pol: bring {item} -> {who} -- отказ игрока");
                    }
                    self.registry.bring_resume_walk(answer);
                    self.bring_pending.remove(0);
                    self.take_resumed_claims();
                    self.pump();
                    continue;
                }
            }
            // Сюда попадаем только из `Found`/`FoundWait` с опустевшим pre_success: пора спросить.
            // /баг27. Открывающий гейт `sub_629330` перечитан НА МОМЕНТ ВОПРОСА
            // (`if (байт 24 == 0 || dword 16 != 0) return;` — выключенная или решённая задача
            // молча пропускается, обход идёт дальше). Позиция обхода паркуется независимо от
            // enabled, а гейт туда просто не доходит: прокачка акта выдачи квеста
            // (`inc`) играет РАНЬШЕ pump_bring_deliveries, поэтому «мёртвая на обходе» задача
            // к моменту вопроса могла и не ожить — спрашивать по ней нельзя, иначе окно
            // «отдать?» всплывает по квесту, которого нет (баг27: Тору, деньги в кошельке).
            if !self.registry.bring_claim_alive(head.task) {
                eprintln!(
                    "kdr pol: bring {} -> {} -- задача мертва на момент вопроса, вопроса нет",
                    head.item, head.who
                );
                self.registry.bring_resume_walk(false);
                self.bring_pending.remove(0);
                self.take_resumed_claims();
                continue;
            }
            if !world.bring_ask(&head.item, &head.who) {
                // Спросить не на чем: ≙ ответ «нет», выдача снимается, а приостановленный
                // обход продолжается мимо незавершённой задачи.
                eprintln!(
                    "kdr pol: bring {} -> {} -- нечем спросить, выдача снята",
                    head.item, head.who
                );
                self.registry.bring_resume_walk(false);
                self.bring_pending.remove(0);
                self.take_resumed_claims();
                continue;
            }
            self.bring_pending[0].stage = BringStage::Ask;
        }
    }

    /// Продолжение приостановленного обхода ставит следующие bring-заявки В ОЧЕРЕДЬ выдач сразу
    /// (≙ обход, продолженный сразу после модального ответа).
    pub(super) fn take_resumed_claims(&mut self) {
        let claims = self.registry.take_bring_claims();
        self.enqueue_bring_claims(claims);
    }

    /// Drain [`Registry::take_fired`] into the scheduler, resolving `REF_ACT` names as it goes.
    ///
    /// A trigger whose act is missing is still recorded as fired: the trigger DID go off, and
    /// hiding that would make an empty `.act` right-hand side look like a wiring failure.
    pub(super) fn pump(&mut self) {
        loop {
            let fired = self.registry.take_fired();
            if fired.is_empty() {
                return;
            }
            for entry in fired {
                let name = entry.name.clone();
                let token = entry.token.clone();
                match entry.act {
                    Some(id) => {
                        let body = self.registry.act(id).body.clone();
                        let resolver = RegistryActs(&self.registry);
                        // Хук-акт квеста (`trigger: None` — таких в `pending`
                        // только `quest_queue_act`) ставится в очередь ВНУТРИ репортёра
                        // награды: `[ДИЗ 0x625870]` все семь обработчиков переходов квеста
                        // (`0x625A10`/`AC0`/`B20`/`C00`/`C40`/`CF0`/`D40`) гоняют хвост через
                        // `QuestReportAct` (ctor `0x61C7C0`), и на его закрытии накопленные
                        // `exp`/`money`/`give` выходят одной строкой в ленту (`0x624080` ->
                        // `0x56E350`). Триггерные акты оригинал не оборачивает — их путь в
                        // очередь не проходит через `sub_625870`.
                        if entry.trigger.is_none() {
                            let act = crate::logic::pol::act::build(&body, &resolver);
                            let reported: Box<dyn crate::logic::pol::act::Act> =
                                Box::new(crate::logic::pol::act::ReportAct::new(act));
                            // У pre_success-акта — свой жетон
                            // завершения: `sub_625B20` ждёт `isFinished()` КОНКРЕТНОГО
                            // обёрнутого акта, поэтому обёртка с жетоном ставится СНАРУЖИ
                            // репортёра (у оригинала ждут акт, возвращённый `sub_625870`,
                            // т.е. уже обёрнутый в репортёр).
                            let act: Box<dyn crate::logic::pol::act::Act> = match token {
                                Some(done) => Box::new(
                                    crate::logic::pol::act::PreSuccessMark::new(reported, done),
                                ),
                                None => reported,
                            };
                            self.queue.push(act);
                        } else {
                            self.queue.push_expr(&body, &resolver);
                        }
                        eprintln!("kdr pol: trigger {name} fired -> act queued");
                    }
                    None => eprintln!("kdr pol: trigger {name} fired -> no act"),
                }
                self.fired.push(name);
            }
        }
    }

    /// Apply the effects of every act event logged since the last pass. See this module's own doc
    /// for why a stub's log is where the effects come from, and for how long.
    ///
    /// Three appliers, and the third one is a function of the registry rather than of this module
    /// because a `qsend` addresses a QUEST: [`Registry::quest_apply_act_log`] walks the same slice
    /// and delivers `SendQuestMessageAct`'s six messages (≙ `0x634770` → `Quest::onMessage`,
    /// `sub_626060`). It is called once over the whole slice instead of per event so that its own
    /// `from`/count contract — which `tests/logic_pol_quest.rs` drives the same way — is used as
    /// written.
    pub(super) fn apply_new_effects(&mut self) {
        let from = self.applied;
        let events: Vec<ActEvent> = self.queue.log().events()[from..].to_vec();
        self.applied += events.len();
        for event in &events {
            eprintln!("kdr pol: act {}", event.text);
            apply_counter_verb(&mut self.registry, event.verb, &event.args);
            // Сцена спасения Томаса: hero-состояние следует за глаголами отряда.
            // Идёт ПЕРЕД хвостовым pump() в [`Self::tick`], так что пересчитанные
            // hero-листья взводят `moru_disappear`/`tomas_disappear` тем же кадром.
            apply_hero_verb(&mut self.registry, event.verb, &event.args);
            if apply_journal_verb(
                &mut self.journal,
                &mut self.news,
                &self.data,
                event.verb,
                &event.args,
            ) {
                // ≙ `Diary::Add`'s own `sub_57CBF0()`: two Adds, two increments. The duplicate
                // case adds nothing and `eraserec` adds nothing — the applier returns whether
                // the log actually grew.
                self.journal_stamp += 2;
            }
        }
        self.registry.quest_apply_act_log(self.queue.log(), from);
    }

    /// Honour `on pre_success`: a quest that is waiting for its handler act BLOCKS until that act
    /// has finished. ≙ `sub_625B20`, whose whole body after queueing the act is
    ///
    /// ```text
    /// for (state = act->isFinished(); !state; state = act->isFinished())
    ///     sub_5C2750();          // tick the act manager, same thread, same stack
    /// ```
    ///
    /// (recon `docs/audit/recon-script-03-quests.md` §2.2, §3 — the ONE place in the whole quest
    /// layer where control does not come straight back). [`Registry::quest_pre_success`] cannot do
    /// this itself: the registry does not own a scheduler, so it records the waiting quests in
    /// [`Registry::quest_pre_success_pending`] and this — the only object that owns both — is what
    /// drains them.
    ///
    /// «Дождаться» значит «жетон МОЕГО акта взведён», а не «очередь
    /// пуста»: у оригинала ожидание спрашивает `isFinished()` у конкретного акта, и независимый
    /// долгий акт, вставший в очередь ПОСЛЕ pre_success-акта (здесь — поднятый вложенными
    /// `inc`/`qsend` из самого pre_success-акта), выдачу не отодвигает. Взводит жетон обёртка
    /// [`super::act::PreSuccessMark`] из тика очереди; здесь жетоны только читаются.
    ///
    /// The original's pump has NO cap: the say act of a `pre_success` field runs
    /// its own modal loop (`sub_45D720`) and finishes when the player closes the phrase window —
    /// the walk waits as long as the reader needs. The port has no modal loop, so the wait spreads
    /// over frames: one act-manager step per frame (≙ the frame's own step, `[ДИЗ sub_46B900]:
    /// if (sub_5C2060()) sub_5C2750();`) and the pending list stands until the жетон взведён.
    /// The previous shape — 100 000 ticks inside one frame, then give up and clear —
    /// lifted the block while the phrase window was still open: the give-question piled up on top
    /// of it, and the pre_success line played only after «да» (живой лог владельца, nnn.log
    /// 456–472).
    pub(super) fn drain_pre_success(&mut self, dt: f32, world: &mut dyn ScriptWorld) {
        if self.registry.quest_pre_success_pending().is_empty() {
            return;
        }
        if !self.queue.is_empty() {
            self.queue.tick(dt, world);
            self.apply_new_effects();
            self.pump();
        }
        // Мои акты, что завершились, ожидание снимают — каждый кадр, пока хоть один ждёт.
        self.registry.quest_pre_success_retain_undone();
        if self.queue.is_empty() && !self.registry.quest_pre_success_pending().is_empty() {
            // Страховка, не контракт: очередь пуста, а жетон не взведён — акт потерян по пути
            // (например, очередь снята сменой уровня). Оригинал в этой ситуации ждать не может
            // по построению; выдаче лучше идти, чем стоять навсегда.
            self.registry.quest_pre_success_clear();
        }
    }
}
