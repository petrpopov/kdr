//! Ход среды сценариев: вход и выход с уровня, ходы, смерть тел, разговор.

use super::*;

impl PolRuntime {
    /// Вход на уровень: объявить его `context(...)`, отряд — `hero(...)`. ⚠️ **Порядок внутри
    /// вызова несущий.** Герои СНАЧАЛА, контекст ПОСЛЕДНИМ: `context(h_house,0) & hero(player)`
    /// берёт восходящий фронт от контекста — факта, который реально изменился; для скрипта,
    /// называющего только контекст, обратный порядок не работал бы (узел станет истинным и
    /// уведомит, пока `hero`-сторона ещё ложна). Смена уровня всегда фронт — это и значит «вход на
    /// уровень».
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn enter_level(&mut self, level: &str, phase: i32, heroes: &[String]) {
        self.enter_level_in_episode(level, None, phase, heroes);
    }

    /// [`Self::enter_level`] с эпизодом кампании: эпизод ставится ПЕРВЫМ (`episode(N)`,
    /// [`crate::logic::pol::registry::Registry::set_episode`]), затем герои и контекст. `None` —
    /// эпизод не трогать (тесты, стенды без кампании).
    pub fn enter_level_in_episode(
        &mut self,
        level: &str,
        episode: Option<i32>,
        phase: i32,
        heroes: &[String],
    ) {
        if let Some(episode) = episode {
            self.registry.set_episode(episode);
        }
        for hero in heroes {
            self.registry.set_hero(hero, true);
        }
        self.registry.set_context(level, phase);
        self.level = Some(level.to_ascii_lowercase());
        self.pump();
        // ≙ `62CBF0/62CED0`: eliminate-задачи живут только на своём уровне.
        self.registry.eliminate_level(level);
        // Номера тел прошлого визита не значат ничего на новой расстановке; спавн-проход сцены
        // сразу после входа привяжет записи к живым телам по имени.
        self.registry.eliminate_unbind();
    }

    /// Отряд покидает `level` ради `destination`. ≙ `ONLEAVELEVEL_SIGNAL`, `kind=11` шины.
    ///
    /// Второй аргумент — НАЗНАЧЕНИЕ: `a_system.act:137` пишет `on_leave_level(pd_5floor,plaza) |
    /// …`, читается как «уходим с pd_5floor к plaza»;
    /// одноаргументный узел его игнорирует ([`super::signal::SignalSpec::matches`](crate::logic::pol::signal::SignalSpec::matches)).
    pub fn leave_level(&mut self, level: &str, destination: Option<&str>) {
        self.registry
            .signal_about(SignalKind::LeaveLevel, level, destination);
        self.pump();
        // ≙ `sub_62EAA0`: те же kind 11 роняют все `context(...)`.
        self.registry.leave_context();
        self.pump();
    }

    /// Доиграть мгновенные акты очереди (`Timing::Instant`: сбросы счётчиков, `addrec`, новости).
    /// Сцена зовёт на УХОДЕ с карты, после [`Self::leave_level`] и ДО постройки сцены назначения:
    /// акты сигнала ухода (`clear_nturns_a` = `on_leave_level(china_town) … : reset(nturns)`)
    /// обязаны лечь в счётчики раньше, чем новый уровень объявит `context`, иначе условие
    /// `_doors.act` вида `context(L) & nturns = 1 & c > 0` перевзводится устаревшей единицей и
    /// дверь играет анимацию дважды (оригинал на визит даёт ОДИН `open(door_08)`). Останавливается
    /// на первом акте, которому нужно реальное время (окно реплики, сцена, ожидание) — его
    /// доигрывает [`Self::tick`]; `NoWorld`-мир безопасен. **Только СВОИ акты.** Полный флеш сыграл
    /// бы и чужой префикс очереди, схлопнув транзиент `1 -> 2 -> 0` счётчика `nturns`
    /// (`inc(nturns)` кончившегося хода и сигнальный `reset(nturns)` в одном кадре; `ending_a_turn`
    /// краснел). У оригинала `sub_5C27D0` гоняет только ГОЛОВУ очереди. Сцены зовут
    /// [`Self::leave_level_flushing_signal`], а этот метод (`mark = 0`) — для тестов и заведомо
    /// пустой очереди.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn flush_instant(&mut self, world: &mut dyn ScriptWorld) {
        self.flush_instant_since(world, 0);
    }

    /// [`Self::flush_instant`] с границей: играет только суффикс очереди с позиции `mark` (акты
    /// самого сигнала и каскада); чужой префикс `[0..mark)`
    /// снимается (`ActQueue::split_off_prefix`) и возвращается нетронутым (`ActQueue::prepend`).
    pub fn flush_instant_since(&mut self, world: &mut dyn ScriptWorld, mark: usize) {
        let prefix = self.queue.split_off_prefix(mark);
        let mut guard = 0_usize;
        while !self.queue.is_empty() && guard < 256 {
            guard += 1;
            let before = self.queue.len();
            // Два такта на голову — `start`, затем `update`: мгновенный акт завершается ко второму
            // (`Act::is_done` спрашивается перед `update`).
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
            // Голова суффикса требует реального времени — её доигрывает [`Self::tick`] в общем порядке.
            break;
        }
        self.queue.prepend(prefix);
    }

    /// Сигнал ухода + доигрывание ТОЛЬКО его актов одним вызовом, чтобы границу чужого префикса
    /// нельзя было снять не вовремя. Зовётся на УХОДЕ до постройки сцены назначения: акты сигнала
    /// (`clear_nturns_a`) успевают до context-края новой карты (дверь_08, [`Self::flush_instant`]),
    /// а чужие акты (хвост стартовой сцены, отложенные счётчики кончившегося хода) переживают шов и
    /// доигрывают по кадру на новой карте, как у оригинала.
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

    /// Начался новый ход. ≙ `ONSTURN_SIGNAL`, `kind=6`, эмиттер `sub_5D0400`. Ход — ИГРОКА (фильтр
    /// самого образа): наблюдатель скриптового слоя на шине (`sub_556210`, сообщение `2`, нагрузка
    /// `{код стороны, фаза}`) начинается с `{ДИЗ}` `0x5563ca cmp dword ptr [eax], 4` / `0x5563cd
    /// jne skip` — до скриптов доходит только сторона `4`, ходы врага (`2`) и нейтралов (`8`)
    /// отброшены. Фаза `0` → `sub_5C25D0` → kind 6 (`{ДИЗ}` `0x5563da`), фаза `1` → `sub_5C2150` →
    /// kind 5 ([`Self::end_turn`]). Вне боя сигнал тоже приходит: кольцо ходов `sub_557150` шлёт
    /// `{4,1}` и на `{ДИЗ}` `0x557224 je 0x557386` прыгает сразу к «ход начался» той же стороны, не
    /// вращая кольцо; пара `{4,1}`/`{4,0}` идёт и на мирной карте (`strigger job_join_call =
    /// context(china_town,0) & nturns = 1` и `trigger crazy_mary_remind = context(club_out) &
    /// on_start_turn : inc(...)` считают ходы без врагов). Ключа у сигнала нет: подписка
    /// `sub_5CEE80` (без ключа), рассылка `sub_5CFB20(bus, 6)` (пустой ключ).
    pub fn start_turn(&mut self) {
        self.registry.signal(SignalKind::StartTurn, "");
        self.pump();
    }

    /// Ход игрока кончился. ≙ `ONETURN_SIGNAL`, `kind=5`, эмиттер `sub_5CFBE0`. Зеркало
    /// [`Self::start_turn`] с тем же фильтром: `{ДИЗ}` `0x5563ca cmp dword ptr [eax], 4` пропускает
    /// только игрока, `{ДИЗ}` `0x5563e1 cmp eax, 1` / `0x5563ea call 0x5c2150` превращает фазу `1`
    /// в `sub_5CFB20(bus, 5)` (без ключа). ⚠️ **Ни один `.act` его не слушает**: `on_end_turn` 0
    /// раз во всех 53 файлах (включая 35 закомментированных остатков Power of Law). Проведён всё
    /// равно: движок его шлёт (токен 123 `ONETURN_SIGNAL`, правило `sub_5E6EA0`, фабрика
    /// `sub_620A20`), а рантайм, который разбирает слово, но не поднимает сигнал, молча сломал бы
    /// первый мод.
    pub fn end_turn(&mut self) {
        self.registry.signal(SignalKind::EndTurn, "");
        self.pump();
    }

    /// Тело погибло. ≙ `ONDEAD_SIGNAL` всегда, `ONKILL_SIGNAL` только если убила сторона игрока.
    /// Оба шлёт один эмиттер `sub_5D0020`; развилка `{ДИЗ}`:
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
    /// `killed_by_player_side` — этот предикат, его считает вызывающий, знающий убийцу
    /// ([`crate::level::scene::GameScene`], путь смерти); порядок `Kill`, затем `Dead` — порядок
    /// двух `call 0x5cfa60`. ⚠️ **Ключ ОБОИХ сигналов — `sys_id` ЖЕРТВЫ** (`edi = record+0x20` на
    /// `0x5d01a1` и `0x5d01b7`); убийцу `.act` назвать не умеет: `strigger add_moru_fail =
    /// on_dead(lor) : qsend(add_moru,quest_task_failed)` проваливает квест, кто бы ни стрелял в
    /// `lor`, а `strigger kill_lor = on_kill(lor) : alignment(bar_guard,player,enemy)` озлобляет
    /// охрану, только если стрелял отряд; поднимать оба всегда было ошибкой. **`died_at` — третье,
    /// что делает эмиттер**: до обоих сигналов `sub_5D0020` пишет `{sys_id жертвы → позиция}` в
    /// четвёртую хеш-карту шины (`{ДИЗ}` `0x5D0143 lea ecx, [ebx + 0x3c]`, `0x5D0146 call
    /// 0x5cf8d0`); её читает ВТОРОЙ шаг разрешения `camfocus` для тела, которого реестр сущностей
    /// уже не держит. Пишется отсюда: делить эмиттер на две точки нельзя (`super::death_place`).
    pub fn body_died(&mut self, sys_name: &str, killed_by_player_side: bool, died_at: [f32; 3]) {
        crate::logic::pol::death_place::record(sys_name, died_at);
        self.registry.set_alive(sys_name, false);
        if killed_by_player_side {
            self.registry.signal(SignalKind::Kill, sys_name);
        }
        self.registry.signal(SignalKind::Dead, sys_name);
        self.pump();
    }

    /// Состав отряда сменился мимо глаголов скрипта: повторное вступление по разговору
    /// (`sub_5C6BF0`) или кнопка «выгнать» (`sub_589E10`). У оригинала оба пути идут через
    /// `sub_5287F0` (стороны 4/8), и `hero(X)` следит за этим событием состава, а не за глаголом
    /// `add_hero`/`remove_hero` {ВЫВ по `apply_hero_verb`}. Без этого вернувшийся по разговору
    /// герой не считался в `hero(X)` до следующего входа на карту (длинная концовка ВЗ
    /// `delichi_death_b` требует пятерых героев в отряде).
    pub fn hero_membership(&mut self, sys_name: &str, in_squad: bool) {
        self.registry.set_hero(sys_name, in_squad);
        self.pump();
    }

    /// Объект использован. ≙ `ONUSE_SIGNAL`, `kind=2`.
    /// `what` — имя объекта из документа уровня, `who` — `sys_name` использовавшего тела
    /// (второй аргумент сигнала, [`super::signal::SignalSpec::who`](crate::logic::pol::signal::SignalSpec::who)).
    pub fn object_used(&mut self, what: &str, who: Option<&str>) {
        self.registry.signal_about(SignalKind::Use, what, who);
        self.pump();
    }

    /// Боец заговорил с кем-то. ≙ `QuestServer::onTalk` (`sub_5D04B0`, `0x5D04B0`) — сигнал вида
    /// **3**, ключ — `sys_name` СОБЕСЕДНИКА. `{ДИЗ}` 0x5D0529…0x5D0575, весь стык:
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
    /// ⚠️ **Ключ — цель, а не говорящий**: `on_talk(samlee)` срабатывает, когда к Сэм Ли подошёл
    /// любой боец отряда. Тот же импульс закрывает задачу `talk(X)` квеста (`super::task`) — два
    /// подписчика одного сигнала, как у оригинала. **Момент — по завершении ПОДХОДА**, до всякого
    /// экрана: событие 7 — первый оператор тела обоих визиторов `EntityUseManager` (`sub_5723F0` —
    /// обычный NPC, `sub_572110` — торговец), у торговца прилавок открывается только ПОСЛЕ него.
    ///
    /// ⛔ **Двух вещей, которые оригинал делает следом, здесь нет:**
    /// * **предложение вступить в отряд** (`sub_5C6BF0` + `QuestionBox` `gqs_add_hero`) — разведкой
    ///   не разобрано, кто вербуется; домысливать запрещено (запрет 2), порт не предлагает никому;
    /// * **отметка «этот говорил»** (`sub_5CECF0` → множество `QuestServer+152`) — см.
    ///   [`crate::level::scene::GameScene`] (`finish_say_window`): у оригинала реплики идут в
    ///   ОЧЕРЕДЬ и играются позже, а множество опрашивается здесь же; его роль берёт третье условие
    ///   болтовни, [`Self::script_holds_the_game`].
    ///
    /// Возвращает **разрешена ли болтовня** — третье условие `sub_5D04B0`, единственное проверяемое
    /// портом: «очередь актов пуста»; показывает её вызывающий (`play_random_phrase`). `carried` —
    /// флаг Finder-акта для набора (деньги — «сумма <= кошелёк», вещь — скан хранилищ,
    /// [`crate::logic::bring`]); оригиналу нужен ВНУТРИ обхода: подписчик BringSignal стоит раньше
    /// remind-подписчика, и его импульс (через `sub_625B20`) пишет в `Quest+100` номер ЭТОЙ
    /// рассылки, подавляя remind этого же разговора (`sub_625CF0`). Порт зовёт половину «нашёл»
    /// здесь по позиции подписчика — `Registry::note_bring_finder`.
    pub fn talk(&mut self, target_sys_name: &str, carried: &mut dyn FnMut(&str) -> bool) -> bool {
        self.talk_impl(target_sys_name, carried, false)
    }

    /// Тот же тракт разговора, но начатый НАСТОЯЩИМ подходом игрока к собеседнику и прошедший
    /// штатную проверку соседства (`GameScene::finish_use_approach`). Только такой разговор
    /// отпускает ожидающий финал YOLO «финал миссии по разговору»; программный [`Self::talk`]
    /// (сюжетные акты, `advance_first_phrase`, тесты) финал не запускает.
    pub fn talk_player(
        &mut self,
        target_sys_name: &str,
        carried: &mut dyn FnMut(&str) -> bool,
    ) -> bool {
        self.talk_impl(target_sys_name, carried, true)
    }

    fn talk_impl(
        &mut self,
        target_sys_name: &str,
        carried: &mut dyn FnMut(&str) -> bool,
        by_player: bool,
    ) -> bool {
        self.talks += 1;
        self.talk_partner = Some(target_sys_name.to_owned());
        eprintln!(
            "kdrport pol: on_talk({target_sys_name}) -- разговор #{}",
            self.talks
        );
        // ≙ `sub_5D04B0`: флаг «идёт рассылка» (+144) и счётчик рассылок (+148) живут, пока обход
        // идёт; гейт remind (`sub_625CF0`) читает оба.
        self.registry.talk_context = Some(self.talks);
        // Половина «нашёл» — по позиции подписчика BringSignal: раньше триггера remind.
        self.registry.note_bring_finder(target_sys_name, carried);
        self.registry.signal(SignalKind::Talk, target_sys_name);
        self.pump();
        // YOLO «финал миссии по разговору»: настоящий подход игрока к своему собеседнику отпускает
        // ожидающий проверенный финал. Ставим его акт ПОСЛЕ актов `on_talk`: исходный финал теперь
        // начинается разговором, а не сам по себе. Программный вызов тракта сюда не доходит.
        if by_player && self.registry.release_story_exit_for_talk(target_sys_name) {
            eprintln!(
                "kdrport pol: story exit released by player talk({target_sys_name}) -- the original act runs"
            );
            self.pump();
        }
        // Обход выдач доливается ДО конца разговора: непронесённые и неживые заявки снимаются
        // здесь, внутри импульса (≙ гейтам Finder/`sub_629330`), и в очереди выдач остаются только
        // реальные вопросы. Иначе гейт прилавка и болтовни видит голову «не несём», разрешает
        // торговлю/фразу, а вопрос следующей bring встаёт поверх открытого прилавка
        // ([`super::task::Registry::settle_bring_claims`]).
        self.registry.settle_bring_claims(carried);
        // Хвост settle — [`super::task::Registry::bring_resume_walk`] — ЗАВЕРШАЕТ задачи: переход
        // квеста `NotStarted -> Started` гонит хук `on start` в [`super::quest`] (`push_fired`), а
        // `pump()` выше уже отработал. Без этого pump акты выдачи остаются вне очереди до
        // следующего кадра, гейты читаются пустыми, прилавок открывается этим же кликом, а реплика
        // выдачи приходит кадром позже ПОВЕРХ него. У оригинала акты хвоста стоят в очереди к
        // возврату `sub_5D04B0` (`sub_625B20` качает изнутри обхода) — здесь та же модальность
        // одним pump.
        self.pump();
        self.registry.talk_context = None;
        // Вторая половина тракта разговора. Подписки `bring` висят на том же сигнале
        // `on_talk(<who>)` (`sub_628740` → `sub_5CED20(…, who, 3)`), а их обработчик `sub_629330`
        // спрашивает игрока модально ПРЯМО В обходе подписчиков. Заявку снимает
        // [`Self::pump_bring_deliveries`] — когда очередь разговора опустела: прокачка `sub_625B20`
        // играет акты ранних подписчиков (стартовая сцена с `inc`) ДО гейтов `sub_629330`. Болтовня
        // молчит и когда разговор заводит реплику выдачи/вопрос (заявка есть, предмет несём) — ≙
        // множеству «уже говорил» `QuestServer+152` (`sub_62FCD0` → `sub_5CECF0` вставляет say-акт,
        // `sub_5CF9F0` читает, `sub_473D30` чистит в конце `sub_5D04B0`); иначе фраза pre_success
        // упиралась в занятое окно.
        !self.script_holds_the_game() && !self.registry.bring_claim_carried(carried)
    }

    /// ≙ `sub_5C2060()` — «в очереди планировщика есть хоть один акт», т.е. **скрипт сейчас ведёт
    /// игру**. Потребителей у оригинала шесть, у порта два: `TradeScreen` не открывается
    /// (`sub_572110`, шаг 2) и болтовня `random_phrases.txt` молчит (`sub_5D04B0`). ⚠️ НЕ путать с
    /// `sub_5C1FF0` — тот отдаёт байт `+8`, реентрантный замок тика
    /// ([`super::sched::ActQueue::is_held`](crate::logic::pol::sched::ActQueue::is_held)).
    #[must_use]
    pub fn script_holds_the_game(&self) -> bool {
        !self.queue.is_empty()
    }

    /// Сколько разговоров начато с загрузки ≙ `QuestServer+148`, который `sub_5D04B0` увеличивает
    /// на каждом входе (выход тракта для тестов).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn talks(&self) -> u64 {
        self.talks
    }

    /// Проверить подписи эффективных файлов проверенных финалов (YOLO «финал миссии по разговору»).
    /// Зовёт сцена ДО объявления уровня: иначе первый передний фронт условия ушёл бы в исходный
    /// запуск.
    pub fn prepare_story_exits(&mut self, assets: &crate::data::Assets) {
        self.registry.prepare_story_exits(assets);
    }

    /// Снимок ожидающих финалов; заодно восстанавливает их после загрузки сейва (условия легли
    /// тихо, фронта не было) и раздаёт номер сверки — подход перепроверяется не каждый кадр.
    pub fn story_exit_waits(&mut self) -> Vec<crate::logic::pol::story_exit::Wait> {
        self.registry.story_exit_waits()
    }

    /// Запустить исходный финал из ожидания (`fire`) или снять ожидание. `true` — акт поставлен в
    /// очередь.
    pub fn story_exit_resolve(
        &mut self,
        trigger: crate::logic::pol::registry::TriggerId,
        fire: bool,
    ) -> bool {
        let fired = self.registry.resolve_story_exit(trigger, fire);
        if fired {
            self.pump();
        }
        fired
    }

    /// Текст «поговорите с …» по этому ожиданию уже показан.
    pub fn mark_story_exit_notified(&mut self, trigger: crate::logic::pol::registry::TriggerId) {
        self.registry.mark_story_exit_notified(trigger);
    }
}

#[cfg(test)]
mod story_exit_tests {
    use super::*;
    use crate::core::game_dir::GameKind;
    use crate::logic::pol::registry::TriggerId;
    use crate::logic::pol::story_exit::{self, FileSignature, StoryExit};

    const PROBE: &str = "probe.act";
    const PROBE_SOURCE: &str = "strigger fin = context(here) & alive(npc) : final_act.\n\
                               final_act = exp(5000).\n";
    static TEST_RECORDS: &[StoryExit] = &[StoryExit {
        game: GameKind::PowerOfLaw,
        file: PROBE,
        signature: FileSignature { len: 0, crc32: 0 },
        trigger: "fin",
        act: "final_act",
        speaker: "npc",
    }];

    fn runtime() -> (PolRuntime, TriggerId) {
        let mut runtime =
            PolRuntime::from_sources(vec![(PROBE.to_owned(), PROBE_SOURCE.as_bytes().to_vec())]);
        runtime.registry.story_exit_records = TEST_RECORDS;
        runtime.registry.story_exit_verified_files = vec![PROBE];
        let id = runtime
            .registry
            .trigger_by_name("fin")
            .expect("триггер fin");
        (runtime, id)
    }

    fn option(forced: bool) {
        crate::core::yolo::set_thread_override(Some(forced));
        crate::core::yolo::set_thread_flag(story_exit::KEY, Some(forced));
    }

    fn clear_option() {
        crate::core::yolo::set_thread_override(None);
        crate::core::yolo::set_thread_flag(story_exit::KEY, None);
    }

    #[test]
    fn option_off_keeps_the_original_order() {
        clear_option();
        option(false);
        let (mut runtime, id) = runtime();
        runtime.registry.trigger_notify(id, true);
        let fired = runtime.registry.take_fired();
        assert_eq!(fired.len(), 1, "исходный запуск ровно один");
        assert_eq!(fired[0].name, "fin");
        assert!(runtime.registry.triggers[id.index()].fired);
        assert!(runtime.registry.story_exit_holds.is_empty());
        clear_option();
    }

    #[test]
    fn option_on_holds_until_a_player_talk_releases_it_once() {
        option(true);
        let (mut runtime, id) = runtime();
        let condition = runtime.registry.triggers[id.index()]
            .condition
            .expect("условие fin");
        runtime.registry.conditions[condition.index()].state = true;
        runtime.registry.conditions[condition.index()].internal = true;
        runtime.registry.trigger_notify(id, true);
        assert!(
            !runtime.registry.triggers[id.index()].fired,
            "fired не ставится до разговора"
        );
        assert!(runtime.registry.take_fired().is_empty());
        assert_eq!(runtime.registry.story_exit_holds.len(), 1);

        // Программный тракт (сюжетный акт/тест) ожидание НЕ отпускает.
        runtime.talk("npc", &mut |_| false);
        assert!(!runtime.registry.triggers[id.index()].fired);
        assert_eq!(runtime.registry.story_exit_holds.len(), 1);

        // Настоящий разговор игрока после подхода — отпускает и ставит исходный акт.
        runtime.talk_player("npc", &mut |_| false);
        assert!(runtime.registry.triggers[id.index()].fired);
        assert!(runtime.registry.story_exit_holds.is_empty());
        assert!(runtime.fired().iter().any(|name| name == "fin"));
        assert!(!runtime.queue().is_empty(), "исходный финал в очереди");

        // Повторный разговор ничего не повторяет.
        runtime.talk_player("npc", &mut |_| false);
        assert_eq!(
            runtime.fired().iter().filter(|name| *name == "fin").count(),
            1
        );
        clear_option();
    }

    #[test]
    fn a_talk_with_another_npc_does_not_release() {
        option(true);
        let (mut runtime, id) = runtime();
        let condition = runtime.registry.triggers[id.index()]
            .condition
            .expect("условие fin");
        runtime.registry.conditions[condition.index()].state = true;
        runtime.registry.trigger_notify(id, true);
        runtime.talk_player("someone_else", &mut |_| false);
        assert!(!runtime.registry.triggers[id.index()].fired);
        assert_eq!(runtime.registry.story_exit_holds.len(), 1);
        clear_option();
    }

    #[test]
    fn a_talk_before_the_condition_does_not_fire_and_a_later_talk_does() {
        option(true);
        let (mut runtime, id) = runtime();
        // Разговор ДО выполнения исходного условия ничего не запускает.
        runtime.talk_player("npc", &mut |_| false);
        assert!(!runtime.registry.triggers[id.index()].fired);
        assert!(runtime.registry.story_exit_holds.is_empty());
        // Условие выполнилось — ждём; повторный разговор запускает исходный финал.
        let condition = runtime.registry.triggers[id.index()]
            .condition
            .expect("условие fin");
        runtime.registry.conditions[condition.index()].state = true;
        runtime.registry.conditions[condition.index()].internal = true;
        runtime.registry.trigger_notify(id, true);
        assert_eq!(runtime.registry.story_exit_holds.len(), 1);
        runtime.talk_player("npc", &mut |_| false);
        assert!(runtime.registry.triggers[id.index()].fired);
        assert_eq!(
            runtime.fired().iter().filter(|name| *name == "fin").count(),
            1
        );
        clear_option();
    }

    #[test]
    fn a_trigger_outside_the_verified_list_fires_immediately() {
        option(true);
        let mut runtime = PolRuntime::from_sources(vec![(
            PROBE.to_owned(),
            "strigger other = context(here) : other_act.\nother_act = exp(1).\n"
                .as_bytes()
                .to_vec(),
        )]);
        runtime.registry.story_exit_records = TEST_RECORDS;
        runtime.registry.story_exit_verified_files = vec![PROBE];
        let id = runtime
            .registry
            .trigger_by_name("other")
            .expect("триггер other");
        runtime.registry.trigger_notify(id, true);
        assert!(runtime.registry.triggers[id.index()].fired);
        assert!(runtime.registry.story_exit_holds.is_empty());
        clear_option();
    }

    #[test]
    fn a_falling_condition_cancels_the_hold() {
        option(true);
        let (mut runtime, id) = runtime();
        runtime.registry.trigger_notify(id, true);
        assert_eq!(runtime.registry.story_exit_holds.len(), 1);
        runtime.registry.trigger_notify(id, false);
        assert!(runtime.registry.story_exit_holds.is_empty());
        assert!(!runtime.registry.triggers[id.index()].fired);
        clear_option();
    }

    #[test]
    fn a_ready_trigger_is_restored_after_a_silent_load_and_fires_once() {
        clear_option();
        let (mut runtime, id) = runtime();
        // Загрузка пишет состояние условия тихо: фронта нет, ожидание восстанавливает сверка.
        let condition = runtime.registry.triggers[id.index()]
            .condition
            .expect("условие fin");
        runtime.registry.conditions[condition.index()].state = true;
        runtime.registry.conditions[condition.index()].internal = true;
        let waits = runtime.story_exit_waits();
        assert_eq!(waits.len(), 1);
        assert_eq!(waits[0].trigger, id);
        assert!(
            !waits[0].check,
            "первая сверка после загрузки отложена: тела отряда могут ещё доезжать"
        );
        let mut due = false;
        for _ in 0..=story_exit::RESTORE_SETTLE_CHECKS {
            due |= runtime.story_exit_waits()[0].check;
        }
        assert!(due, "после осадки подход перепроверяется");
        // Опция выключена — исходный финал запускается один раз.
        assert!(runtime.story_exit_resolve(id, true));
        assert!(runtime.registry.triggers[id.index()].fired);
        assert!(runtime.fired().iter().any(|name| name == "fin"));
        assert!(!runtime.story_exit_resolve(id, true), "второго запуска нет");
        assert!(runtime.story_exit_waits().is_empty());
    }
}
