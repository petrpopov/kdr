//! Доставки и тик среды сценариев: заявки, насос доставок, новые эффекты.

use super::*;

impl PolRuntime {
    /// Есть ли среди заявок ЭТОГО разговора живая bring-задача, по которой стоит задать вопрос «Вы
    /// желаете отдать предметы?»: задача включена и не решена
    /// (`super::task::Registry::bring_claim_alive`) и флаг Finder-акта находит предмет (`carried`,
    /// [`crate::logic::bring`]). Оригинал отыгрывает вопрос ВНУТРИ обхода подписчиков `on_talk`
    /// (`sub_629330` → модальный `sub_550A90`), поэтому гейт прилавка `sub_5C2060` (шаг 2
    /// `sub_572110`) видит его ИСХОД: на «да» очередь уже несёт акты `on success`, и экран в этот
    /// клик не открывается. Порт поднимает вопрос кадрами позже (`Self::pump_bring_deliveries`),
    /// на шаге 2 исход неизвестен — гейт спрашивает предсказание. Читает
    /// [`crate::level::scene::GameScene`] (`finish_use_approach`).
    #[must_use]
    pub fn bring_claim_will_ask(&self, carried: &mut dyn FnMut(&str) -> bool) -> bool {
        self.registry.bring_claim_will_ask(carried)
    }

    /// Очередь выдач `Self::pump_bring_deliveries` пуста: ни вопроса «отдать?», ни отложенного ответа.
    /// Вторая половина условия «разговор доигран» для отложенного открытия прилавка.
    #[must_use]
    pub fn bring_deliveries_settled(&self) -> bool {
        self.bring_pending.is_empty()
    }

    /// Висит ли вопрос «отдать?» (голова выдач на стадии ответа): очередь актов стоит.
    fn bring_question_is_up(&self) -> bool {
        self.bring_pending
            .first()
            .is_some_and(|head| head.stage == BringStage::Ask)
    }

    /// Один логический кадр; `dt` — секунды с прошлого. Шесть шагов, порядок важен: поставить в
    /// очередь сработавшее с прошлого кадра; прогнать кадр головного акта; применить записи этого
    /// кадра (могут запустить новые триггеры и сдвинуть квесты) и поставить и их; выдержать квест,
    /// ждущий `on pre_success`; пройти выдачи bring (их продолжение тоже может запустить хуки) и
    /// поставить И ИХ — до того, как читатели кадра спросят гейты. `world` — уровень, которого
    /// могут касаться акты; он пробрасывается в тела актов и здесь не читается: `apply_new_effects`
    /// применяет глаголы счётчиков, журнала и `qsend`, адресованные реестру, а не уровню.
    pub fn tick(&mut self, dt: f32, world: &mut dyn ScriptWorld) {
        self.pump();
        // Вопрос «отдать?» модален внутри обхода `on_talk` (`sub_629330` → `sub_550A90`): акты
        // хвоста (реплика-напоминание) играют ПОСЛЕ ответа, не поверх окна вопроса.
        if !self.bring_question_is_up() {
            self.queue.tick(dt, world);
        }
        self.apply_new_effects();
        self.pump();
        self.drain_pre_success(dt, world);
        self.pump_bring_deliveries(world);
        // Разговор кончился, когда от него не осталось ни актов, ни выдач: дальше акты не его.
        if self.queue.is_empty() && self.bring_pending.is_empty() {
            self.talk_partner = None;
        }
        // Выдачи «предмета нет» / «задача вне игры» / «мертва» / «нечем спросить» доигрывает
        // [`super::task::Registry::bring_resume_walk`] БЕЗ своего pump (он стоит только в ветке
        // ответа «да/нет»), и хук `on start` выданного квеста остаётся в `registry.fired`. Гейт
        // отложенного прилавка читается тем же кадром после tick: пустая очередь отвечала
        // «торговать можно», и прилавок открывался раньше реплики выдачи (≙ `sub_5C2060`: вопрос и
        // реплика модальны ВНУТРИ обхода, к возврату очередь уже несёт акты хвоста).
        self.pump();
    }

    /// Очередь выдач пополняется заявками реестра — из [`Self::talk`] и после каждого
    /// [`Registry::bring_resume_walk`] (следующие bring того же разговора):
    /// у оригинала вопросы модальны и встают друг за другом в ОДНОМ разговоре.
    pub(super) fn enqueue_bring_claims(
        &mut self,
        claims: Vec<crate::logic::pol::task::BringClaim>,
    ) {
        for claim in claims {
            eprintln!(
                "kdrport pol: bring {} -> {} -- разговор дошёл до задачи «принести»",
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

    /// Довести выдачи «принеси предмет» до конца. ≙ два обработчика одного импульса
    /// `on_talk(<who>)`:
    /// * «нашёл» (`sub_629260`): предмет разрешён по `item_sets.txt` — импульс `BringSignal`, и `on
    ///   pre_success` квеста обязан ДОИГРАТЬ до вопроса (`sub_625B20` качает очередь изнутри
    ///   обработчика); в порту [`Self::drain_pre_success`], стадия [`BringStage::Found`] ждёт его
    ///   опустошения;
    /// * «отдай» (`sub_629330`): вопрос `qqs_want_give_item` (та же модальная форма, что «выйти на
    ///   уровень?»); «да» — изъять предмет из хранилищ игрока и завершить задачу; затем
    ///   продолжается ПРИОСТАНОВЛЕННЫЙ обход ([`Registry::bring_resume_walk`]; у оригинала он не
    ///   останавливался, вопрос блокировал его изнутри). Выдачи разбираются строго по одной,
    ///   головой очереди.
    pub(super) fn pump_bring_deliveries(&mut self, world: &mut dyn ScriptWorld) {
        loop {
            if self.bring_pending.is_empty() {
                let claims = self.registry.take_bring_claims();
                if claims.is_empty() {
                    return;
                }
                self.enqueue_bring_claims(claims);
            }
            // Вопрос не ждёт очереди целиком: у оригинала он задаётся на позиции обхода, а хвост
            // (условия после bring — при обратном обходе стартовые сцены) играет ПОСЛЕ ответа.
            // Ждать надо только открытое окно реплики: два модальных окна друг на друге не бывают.
            // Исключение — стадия ответа: вопрос уже поднят, а ответ читается всегда (иначе окно
            // реплики, открывшееся над вопросом, навсегда запирало бы ответ).
            let head_asking = self.bring_question_is_up();
            if self.queue.is_held() && !head_asking {
                return;
            }
            let Some(head) = self.bring_pending.first().cloned() else {
                return;
            };
            match head.stage {
                BringStage::Found => {
                    // ≙ `sub_629260` («нашёл»): импульс конкретного `BringSignal`. Гейт — флаг
                    // Finder-акта (`{ДИЗ 0x6292fb}`): не несём — ни импульса, ни вопроса.
                    if !world.squad_carries(&head.item) {
                        eprintln!(
                            "kdrport pol: bring {} -> {} -- предмета у отряда нет, импульса и \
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
                    // Гейты `sub_629330` на позиции обхода: enabled && не решена и флаг Finder-акта
                    // ещё раз (`{ДИЗ 0x6293e8}` — свой скан своей половины).
                    if !self.registry.bring_claim_alive(head.task)
                        || !world.squad_carries(&head.item)
                    {
                        eprintln!(
                            "kdrport pol: bring {} -> {} -- задача вне игры, вопроса нет",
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
                        // ≙ `ThingsTaker` (`sub_628FA0`): один экземпляр уходит из хранилищ игрока.
                        // Оригинал завершает задачу и когда изымать нечего,
                        // поэтому [`ScriptWorld::take_from_squad`] завершение не гейтит.
                        if world.take_from_squad(&item) {
                            eprintln!("kdrport pol: bring {item} -> {who} -- предмет взят");
                        } else {
                            eprintln!(
                                "kdrport pol: bring {item} -> {who} -- изымать нечего (как в оригинале)"
                            );
                        }
                        // `629330` меняет поля ТОЛЬКО СВОЕГО this: завершается одна задача — та,
                        // чья заявка подняла вопрос (массовое закрытие всех задач пары убивало
                        // второй независимый bring с теми же item/who чужим «да»). Завершение
                        // делает `bring_resume_walk(true)` ниже по своему suspended.task.
                    } else {
                        eprintln!("kdrport pol: bring {item} -> {who} -- отказ игрока");
                    }
                    self.registry.bring_resume_walk(answer);
                    self.bring_pending.remove(0);
                    self.take_resumed_claims();
                    self.pump();
                    continue;
                }
            }
            // Сюда только из `Found`/`FoundWait` с опустевшим pre_success: пора спрашивать.
            // Открывающий гейт `sub_629330` перечитан НА МОМЕНТ ВОПРОСА (`if (байт 24 == 0 || dword
            // 16 != 0) return;` — выключенная или решённая задача молча пропускается). Позиция
            // обхода паркуется независимо от enabled, а прокачка акта выдачи квеста (`inc`) идёт
            // РАНЬШЕ `pump_bring_deliveries`: «мёртвая» задача к вопросу могла не ожить —
            // спрашивать нельзя, иначе окно «отдать?» всплывёт по несуществующему квесту.
            if !self.registry.bring_claim_alive(head.task) {
                eprintln!(
                    "kdrport pol: bring {} -> {} -- задача мертва на момент вопроса, вопроса нет",
                    head.item, head.who
                );
                self.registry.bring_resume_walk(false);
                self.bring_pending.remove(0);
                self.take_resumed_claims();
                continue;
            }
            if !world.bring_ask(&head.item, &head.who) {
                // Спросить не на чем: ≙ ответ «нет», выдача снимается, приостановленный обход идёт
                // мимо незавершённой задачи.
                eprintln!(
                    "kdrport pol: bring {} -> {} -- нечем спросить, выдача снята",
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

    /// Продолжение приостановленного обхода сразу ставит следующие bring-заявки в очередь выдач (≙
    /// обход, продолженный сразу после модального ответа).
    /// Акт, поставленный во время разговора, — в рамку тихого разговора, если цепочка про квест ([`crate::logic::pol::quiet_talk::chain_kind`]). Включена ли функция, решает мир в момент реплики, так что рамка ставится всегда.
    fn quiet_talk_frame(
        &self,
        act: Box<dyn crate::logic::pol::act::Act>,
        hook: Option<crate::logic::pol::ast::QuestHook>,
        name: &str,
        body: &crate::logic::pol::ast::ActExpr,
    ) -> Box<dyn crate::logic::pol::act::Act> {
        let Some(partner) = self.talk_partner.as_ref() else {
            return act;
        };
        let scan = self.registry.scan_chain(body);
        match crate::logic::pol::quiet_talk::chain_kind(hook, name, scan) {
            Some(kind) => Box::new(crate::logic::pol::act::QuietTalkAct::new(
                act,
                partner.clone(),
                kind,
            )),
            None => act,
        }
    }

    pub(super) fn take_resumed_claims(&mut self) {
        let claims = self.registry.take_bring_claims();
        self.enqueue_bring_claims(claims);
    }

    /// Переложить [`Registry::take_fired`] в планировщик, разрешая `REF_ACT`-имена.
    /// Триггер без акта всё равно записывается как сработавший:
    /// скрыв это, пустую правую часть `.act` приняли бы за поломку проводки.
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
                        // Хук-акт квеста (`trigger: None`, таких в `pending` только
                        // `quest_queue_act`) ставится ВНУТРИ репортёра награды: `{ДИЗ 0x625870}`
                        // все семь обработчиков переходов
                        // (`0x625A10`/`AC0`/`B20`/`C00`/`C40`/`CF0`/`D40`) гонят хвост через
                        // `QuestReportAct` (ctor `0x61C7C0`), и на закрытии накопленные
                        // `exp`/`money`/`give` выходят одной строкой в ленту (`0x624080` ->
                        // `0x56E350`). Триггерные акты оригинал не оборачивает (мимо `sub_625870`).
                        if entry.trigger.is_none() {
                            let act = crate::logic::pol::act::build(&body, &resolver);
                            let reported: Box<dyn crate::logic::pol::act::Act> =
                                Box::new(crate::logic::pol::act::ReportAct::new(act));
                            // У pre_success-акта свой жетон завершения: `sub_625B20` ждёт
                            // `isFinished()` КОНКРЕТНОГО акта, поэтому обёртка с жетоном ставится
                            // СНАРУЖИ репортёра (оригинал ждёт акт, возвращённый `sub_625870`, т.е.
                            // уже обёрнутый).
                            let act: Box<dyn crate::logic::pol::act::Act> = match token {
                                Some(done) => Box::new(
                                    crate::logic::pol::act::PreSuccessMark::new(reported, done),
                                ),
                                None => reported,
                            };
                            let act = self.quiet_talk_frame(act, entry.hook, &name, &body);
                            self.queue.push(act);
                        } else {
                            let act = crate::logic::pol::act::build(&body, &resolver);
                            let act = self.quiet_talk_frame(act, None, &name, &body);
                            self.queue.push(act);
                        }
                        eprintln!("kdrport pol: trigger {name} fired -> act queued");
                    }
                    None => eprintln!("kdrport pol: trigger {name} fired -> no act"),
                }
                self.fired.push(name);
            }
        }
    }

    /// Применить эффекты всех событий журнала актов с прошлого прохода (заглушка пишет журнал,
    /// эффекты берутся отсюда — док модуля). Третий применитель живёт в реестре: `qsend` адресует
    /// КВЕСТ, и [`Registry::quest_apply_act_log`] проходит тот же срез и доставляет шесть сообщений
    /// `SendQuestMessageAct` (≙ `0x634770` → `Quest::onMessage`, `sub_626060`) — один раз по всему
    /// срезу, чтобы работал его контракт `from`/count (им пользуется `tests/logic_pol_quest.rs`).
    pub(super) fn apply_new_effects(&mut self) {
        let from = self.applied;
        let events: Vec<ActEvent> = self.queue.log().events()[from..].to_vec();
        self.applied += events.len();
        for event in &events {
            eprintln!("kdrport pol: act {}", event.text);
            apply_counter_verb(&mut self.registry, event.verb, &event.args);
            // Сцена спасения Томаса: hero-состояние следует за глаголами отряда; идёт ПЕРЕД
            // хвостовым `pump()` в [`Self::tick`], чтобы пересчитанные листья взвели
            // `moru_disappear`/`tomas_disappear` тем же кадром.
            apply_hero_verb(&mut self.registry, event.verb, &event.args);
            apply_phase_verb(&mut self.registry, event.verb, &event.args);
            if apply_journal_verb(
                &mut self.journal,
                &mut self.news,
                &self.data,
                event.verb,
                &event.args,
            ) {
                // ≙ `sub_57CBF0()` из `Diary::Add`: два Add — два приращения; дубликат и `eraserec`
                // ничего не добавляют (применитель возвращает, выросло ли что-то).
                self.journal_stamp += 2;
            }
        }
        self.registry.quest_apply_act_log(self.queue.log(), from);
    }

    /// Выдержать `on pre_success`: квест, ждущий акт-обработчик, БЛОКИРУЕТ, пока тот не закончится.
    /// ≙ `sub_625B20`, чьё тело после постановки акта —
    ///
    /// ```text
    /// for (state = act->isFinished(); !state; state = act->isFinished())
    ///     sub_5C2750();          // tick the act manager, same thread, same stack
    /// ```
    ///
    /// — единственное место квестового слоя, где управление не возвращается сразу.
    /// [`Registry::quest_pre_success`] этого сделать не может (реестр не владеет планировщиком) и
    /// записывает ждущие квесты в [`Registry::quest_pre_success_pending`]; снимает их этот метод.
    /// «Дождаться» = «жетон МОЕГО акта взведён», а не «очередь пуста»: оригинал спрашивает
    /// `isFinished()` конкретного акта, а независимый долгий акт после pre_success-акта выдачу не
    /// отодвигает. Жетон взводит `super::act::PreSuccessMark` из тика очереди; здесь жетоны
    /// только читаются. У оригинала насос БЕЗ лимита: say-акт поля `pre_success` крутит свой
    /// модальный цикл (`sub_45D720`) до закрытия окна. У порта цикла нет, ожидание размазано по
    /// кадрам: один шаг менеджера актов за кадр (≙ `{ДИЗ sub_46B900}: if (sub_5C2060())
    /// sub_5C2750();`), список ждущих стоит, пока жетон не взведён; 100000 тиков в одном кадре с
    /// очисткой снимали блок при открытом окне реплики, и вопрос «отдать?» ложился поверх него.
    pub(super) fn drain_pre_success(&mut self, dt: f32, world: &mut dyn ScriptWorld) {
        if self.registry.quest_pre_success_pending().is_empty() {
            return;
        }
        if !self.queue.is_empty() {
            self.queue.tick(dt, world);
            self.apply_new_effects();
            self.pump();
        }
        // Завершившиеся акты снимают ожидание каждый кадр, пока хоть один ждёт.
        self.registry.quest_pre_success_retain_undone();
        if self.queue.is_empty() && !self.registry.quest_pre_success_pending().is_empty() {
            // Страховка, не контракт: очередь пуста, а жетон не взведён — акт потерян (например,
            // очередь снята сменой уровня); лучше выдать, чем стоять вечно.
            self.registry.quest_pre_success_clear();
        }
    }
}
