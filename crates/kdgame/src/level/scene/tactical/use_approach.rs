//! Тактика: подход к используемому объекту.

use crate::level::scene::*;

impl GameScene {
    /// [`Self::start_use_approach_at_cursor`] против названной цели, без камеры и луча пикинга — тот же раскол, что у [`Self::hack_body`] против [`Self::hack_at_cursor`], по той же причине: гейты и есть механика, и их надо уметь проверять без окна.
    pub(in crate::level::scene) fn start_use_approach(&mut self, target: usize) -> bool {
        if self.player_input_locked() {
            return false;
        }
        // Гейт 1 стоит у селектора курсора; здесь повторён, потому что метод зовут и не через курсор (тестовый шов ниже).
        let Some(actor) = self.world.selected else {
            return false;
        };
        if actor == target {
            return false;
        }
        let (Some(actor_hex), Some(target_hex)) = (
            self.try_body(actor).map(|body| body.hex),
            self.try_body(target).map(|body| body.hex),
        ) else {
            return false;
        };
        // Гейт 3 (правило оригинала прочитано по инструкциям). Курсорный тест `sub_566C20` зовёт `sub_52CBC0` (`AccessibilityCalcer`), она — волну от бойца: «достижимо» = «волна оставила о цели блокировщик-запись» (`sub_55CC20`: запись не `-1`; вне боя `sub_5C3800` других ограничений не добавляет), отказ — красный `gf_out_of_rng`. Порт задаёт тот же вопрос той же волне с занятостью: [`crate::logic::path::PassField`] с [`Self::occupancy_by_hex`], отказ (цели нет ни в `path_to`, ни в `blocker`) — тот же `gf_out_of_rng`. МАРШРУТ же у оригинала ведёт не на клетку цели: `sub_5683A0` берёт из блокировщик-записи цели (`sub_55CAA0`) координаты `from` и строит путь в НИХ (`[ДИЗ 0x5683FF: push [eax+8] / 0x568402: push [eax+4] / 0x568406: call 0x55C2E0]`) — на соседнюю с целью свободную клетку. У торговца и обычного NPC теперь ОДИН ответ, совпадающий с оригиналом: раньше клетка торговца считалась свободной, и маршрут вёл буквально НА прилавок; теперь его клетка занята им самим, волна её не размечает, и цель подхода — `blocker.from`, прочитанная семантика `sub_5683A0`. Развилку держит [`Self::use_approach_goal`].
        let goal = self.use_approach_goal(actor_hex, target, target_hex);
        let Some(goal_hex) = goal else {
            eprintln!(
                "kdrport level {}: body #{target} at hex {target_hex} is unreachable from hex \
                 {actor_hex} -- sub_52CBC0 refuses, gf_out_of_rng",
                self.level.name
            );
            self.post_str_res("gf_out_of_rng");
            return true;
        };
        let route = self.world.sealed_grid.as_ref().and_then(|sealed| {
            let occupancy = self.occupancy_by_hex();
            let field = PassField::compute(sealed, actor_hex, occupant_lookup(&occupancy));
            field.path_to(sealed, goal_hex)
        });
        let Some(route) = route else {
            self.post_str_res("gf_out_of_rng");
            return true;
        };
        let pending = PendingUse {
            actor,
            target,
            goal_hex,
        };
        if route.is_empty() {
            // Боец уже стоит там, куда надо: подхода нет, `MoveActivity` не строится, слот 6 `sub_56FD70` срабатывает сразу.
            self.finish_use_approach(pending);
            return true;
        }
        // Подход строит `sub_5683A0` — общая слот-1 реализация `EntityUseManager` и компании, и она передаёт ТОТ ЖЕ `0x8FBB` @ `0x5686D6` {ДИЗ}: серый маршрут горит и на подходе к собеседнику, как на обычном приказе идти.
        if !self.start_move_along(actor, &route, activity::MASK_MOVE_PLAYER) {
            // Мувер отказался (нет снимка движения, нечем платить первый шаг — собственные диагностики `start_move_along`). Разговора не будет, но клик съеден этой веткой: под курсором тело, а не объект.
            return true;
        }
        eprintln!(
            "kdrport level {}: body #{actor} walks {} hexes to body #{target} (hex {target_hex}) -- \
             on_talk fires on arrival (sub_56AE20 -> sub_56FD70 -> Accept)",
            self.level.name,
            route.len()
        );
        self.approaches.use_ = Some(pending);
        true
    }

    /// До какой клетки идти, чтобы «использовать» цель, и достижима ли она вообще. Свободная клетка цели (торговец) — идём на неё; занятая (любое живое тело) — на ту, с которой волна её достала: [`crate::logic::path::Blocker::from`]. `None` — волна цели не достала вовсе, то есть `AccessibilityCalcer` отказал.
    /// Ветка «занятая клетка» подтверждена инструкциями оригинала — это его семантика, не приём порта: волна `sub_55A080` о каждой занятой другим телом клетке пишет запись `{дистанция, from.x, from.y}` (`{ДИЗ 0x55AD02..0x55AD12}`), а путь подхода `sub_5683A0` строит именно в `from` этой записи (`{ДИЗ 0x5683FF..0x568406}`) — на соседнюю с целью свободную клетку.
    /// ⚠️ Бюджет очков хода здесь НЕ спрашивается — не забывчивость: [`crate::logic::path::PassField::accessible`] коротит по `sub_5C3800()` вне боя, а в бою правило другое и стоит в другом месте — `movepoints_for_use = 3` плюс длина пути (`sub_561280`). Это известный долг, а не тихо подставленное число.
    #[must_use]
    pub(in crate::level::scene) fn use_approach_goal(
        &self,
        actor_hex: usize,
        target: usize,
        target_hex: usize,
    ) -> Option<usize> {
        let sealed = self.world.sealed_grid.as_ref()?;
        let occupancy = self.occupancy_by_hex();
        let field = PassField::compute(sealed, actor_hex, occupant_lookup(&occupancy));
        if field.path_to(sealed, target_hex).is_some() {
            return Some(target_hex);
        }
        let blocker = field.blocker(u32::try_from(target).ok()?)?;
        Some(blocker.from)
    }

    /// ≙ `sub_56DA70` (`EntityUseManager` слот 4) на вопрос «цель ВПЛОТНУЮ?»: волна от бойца ([`Self::occupancy_by_hex`], та же механика, что в [`Self::use_approach_goal`]) и дистанция блокировщик-записи ЦЕЛИ. У оригинала `sub_55C270(actor,0,0,3)` + `*sub_55CAA0(target) != 1`: запись `{дистанция, from}` пишется волной о каждой занятой клетке, `1` = фронт волны дошёл до цели шагом от бойца. Порт: [`crate::logic::path::Blocker::cost`] — стоимость входа в занятую клетку (фронт + шаг), `== 1` ⟺ цель в соседней клетке. `false` и тогда, когда волна цель не достала вовсе (записи нет; у оригинала она осталась бы `-1`, см. `sub_55CC20`).
    #[must_use]
    pub(in crate::level::scene) fn use_target_adjacent(&self, actor: usize, target: usize) -> bool {
        let Some(actor_hex) = self.try_body(actor).map(|body| body.hex) else {
            return false;
        };
        let Some(sealed) = self.world.sealed_grid.as_ref() else {
            return false;
        };
        let occupancy = self.occupancy_by_hex();
        let field = PassField::compute(sealed, actor_hex, occupant_lookup(&occupancy));
        let Ok(target) = u32::try_from(target) else {
            return false;
        };
        field
            .blocker(target)
            .is_some_and(|blocker| blocker.cost == 1)
    }

    /// ≙ слот 6 `EntityUseManager` (`sub_56FD70`) → `Entity::Accept`: подход кончился — визитор,
    /// событие и (для торговца) экран; порядок и есть механика:
    ///
    /// ```text
    /// 1. sub_50F660(session, 0, 7, {hero, entity})   // событие 7 => on_talk(entity). ВСЕГДА, ПЕРВЫМ
    /// 2. если sub_5C2060() != 0 → выход              // очередь актов не пуста: экрана НЕТ
    /// 3. если враг → str_res:gf_cant_trade в DialogScreen
    /// 4. иначе sub_550E90(...)                       // TradeScreen
    /// ```
    ///
    /// Шаг 1 делают ОБА визитора (`sub_5723F0` обычный NPC — там функция и кончается; `sub_572110`
    /// торговец): «поговорить» и «торговать» — последовательность одного действия. Разговор — по
    /// ВПЛОТНОСТИ СЕЙЧАС, не по запланированной клетке: `{ДИЗ 0x570460}` завершение состояния 2
    /// (`sub_56EBC0`) переспрашивает волну — слот 4 менеджера (`{ДИЗ 0x56DA70}`):
    /// `sub_55C270(actor,0,0,3)` и `*sub_55CAA0(target) != 1`; вплотную (`== 1`) — 2→3→1 к слоту 6
    /// (`{ДИЗ 0x56EBC0}`, ветка состояния 1); иначе `sub_570460` возвращает 0 и Accept не зовётся.
    /// Клетка `blocker.from` не участвует: подход, оборванный не вплотную (враг, ОД), разговора не
    /// даёт, вплотную — даёт («stopped short» владельца). Порт — [`Self::use_target_adjacent`].
    /// Гейт 6 — отношения (`sub_5767A0`) через [`crate::logic::squad::side_of`] на команде
    /// торговца: ⚠️ никогда не возвращает [`TargetSide::Enemy`] (таблицы «команда → сторона» нет),
    /// гейт не отказывает, `gf_cant_trade` («Ты мой враг! Я с тобой не торгую!») не показывается;
    /// заработает с таблицей сторон.
    pub(in crate::level::scene) fn finish_use_approach(&mut self, pending: PendingUse) {
        let Some(reached) = self.try_body(pending.actor).map(|body| body.hex) else {
            return;
        };
        if !self.use_target_adjacent(pending.actor, pending.target) {
            eprintln!(
                "kdrport level {}: body #{} stopped at hex {reached}, not adjacent to body #{} -- \
                 no talk, no TradeScreen (sub_570460: the wave distance to the target is not 1)",
                self.level.name, pending.actor, pending.target
            );
            return;
        }
        // Шаг 1: событие 7. ВСЕГДА и ПЕРВЫМ, торговец это или нет.
        let Some(target_name) = self
            .try_body(pending.target)
            .map(|body| body.sys_name.clone())
        else {
            return;
        };
        self.talk_to_player(pending.target, &target_name);
        // Дальше — только ветка торговца (`sub_572110`); у обычного NPC тело визитора кончилось.
        if self.body_stock(pending.target).is_none() {
            return;
        }
        // Шаг 2, гейт 5.
        if self.script_leads_the_game() {
            // У оригинала реплика модальна: `SayAct` крутит вложенный цикл (`sub_550FB0`/`sub_4AF750`), к этому шагу очередь актов УЖЕ пуста, и прилавок открывается ТЕМ ЖЕ кликом (`sub_550E90`). Порт качает очередь кадрами (`pump_campaign`), и ветка просто съедала открытие — «поговорил, а торговать не с кем». Отложенное открытие (`trade_pending`) — тот же механизм, что у bring-вопроса: разговор доиграл — прилавок открылся без второго клика. Гейт 6 (враждебность) при этом не переспрашивается: на шипнутых данных он не отказывает никогда (см. док выше), а у оригинала выполняется тем же Accept сразу после опустевшей очереди.
            eprintln!(
                "kdrport level {}: TradeScreen отложен до конца разговора -- очередь скриптовых \
                 актов не пуста (sub_5C2060, шаг 2 sub_572110, п.27)",
                self.level.name
            );
            self.trade.pending = Some(pending.target);
            return;
        }
        // Шаг 3, гейт 6.
        let hostile = self
            .try_body(pending.target)
            .is_some_and(|body| squad::side_of(&body.team) == TargetSide::Enemy);
        if hostile {
            self.post_str_res("gf_cant_trade");
            return;
        }
        // Предсказание исхода вопроса выдачи: у оригинала он модален внутри обхода `on_talk`, и шаг 2 (`sub_5C2060`) уже видит его в очереди — на «да» прилавок в этот клик не открывается вовсе, реплика успеха играется ДО торговли. Порт спросит кадрами позже, поэтому исход здесь неизвестен: гейт спрашивает предсказание ([`crate::logic::pol::runtime::PolRuntime::bring_claim_will_ask`]) и откладывает экран до конца разговора вместо немедленного открытия.
        let assets = std::rc::Rc::clone(&self.level.assets);
        let will_ask = crate::logic::pol::runtime::with(&assets, |campaign| {
            use crate::logic::pol::world::ScriptWorld as _;
            campaign.bring_claim_will_ask(&mut |item| self.squad_carries(item))
        });
        if will_ask {
            eprintln!(
                "kdrport level {}: TradeScreen отложен до конца разговора -- bring-заявка этого \
                 разговора задаст вопрос (шаг 2 sub_572110)",
                self.level.name
            );
            self.trade.pending = Some(pending.target);
            return;
        }
        self.open_trade_with(pending.target);
    }

    /// Разговор с NPC — событие 7 визитора (`sub_5723F0`/`sub_572110`, шаг 1) без подхода и без
    /// прилавка: «помощник», обход `on_talk`, ответ самого NPC, защёлка разговора. Зовут конец
    /// подхода ([`Self::finish_use_approach`]) и разговор по первой фразе 1.8
    /// ([`Self::advance_first_phrase`], `sub_57EEE0` — тот же обход, вид 2).
    ///
    /// Это ПРОГРАММНЫЙ тракт: YOLO «финал миссии по разговору» его не засчитывает. Настоящий
    /// разговор игрока идёт через [`Self::talk_to_player`] после проверки соседства.
    pub(in crate::level::scene) fn talk_to(&mut self, target: usize, target_name: &str) {
        self.talk_to_impl(target, target_name, false);
    }

    /// Настоящий разговор игрока: подход завершён [`Self::finish_use_approach`] и цель вплотную
    /// проверена [`Self::use_target_adjacent`]. Только этот путь отпускает ожидающий проверенный
    /// финал — программные вызовы [`Self::talk_to`] и сюжетные акты его не трогают.
    pub(in crate::level::scene) fn talk_to_player(&mut self, target: usize, target_name: &str) {
        self.talk_to_impl(target, target_name, true);
    }

    fn talk_to_impl(&mut self, target: usize, target_name: &str, by_player: bool) {
        // «Помощник»: событие 6 шины игры («начался разговор с партнёром», `sub_57EC00`).
        crate::logic::helper::event(&crate::logic::helper::HelperEvent::Talked(
            target_name.to_owned(),
        ));
        // «Первая встреча» 1.8 (`sub_579EB0` + `sub_579C10`): спрашивается и отмечается ДО заданий, чем бы
        // разговор ни кончился. `None` — механизма нет (данные ремастера).
        let first_meeting = self.first_phrase_meet(target_name);
        let assets = std::rc::Rc::clone(&self.level.assets);
        // Флаг Finder-акта уходит в разговор (образ подписчика BringSignal, который в обходе `on_talk` стоит раньше remind-подписчика: `sub_629260` → `sub_625B20`).
        let chatter_allowed = crate::logic::pol::runtime::with(&assets, |campaign| {
            let mut carried = |item: &str| {
                use crate::logic::pol::world::ScriptWorld as _;
                self.squad_carries(item)
            };
            if by_player {
                campaign.talk_player(target_name, &mut carried)
            } else {
                campaign.talk(target_name, &mut carried)
            }
        });
        // ≙ вторая половина `sub_5D04B0`: скрипт промолчал — отвечает сам NPC. Стоит ЗДЕСЬ, внутри события 7 и ДО гейтов торговли, как у оригинала. Первое условие оригинала («не предложили вступить в отряд», `sub_5C6BF0`) — [`Self::rejoin_offer`]. Второе («этот уже сказал сюжетную фразу в этом событии», `sub_5CF9F0`) у оригинала проверяется до того, как хоть одна поставленная реплика успела показаться, — работу делает третье, и оно здесь есть.
        // Первое условие оригинала (`sub_5C6BF0`): вернувшемуся в ростр предлагают вступить, и тогда болтовни нет.
        let offered = chatter_allowed && self.rejoin_offer(target_name);
        if chatter_allowed && !offered {
            self.answer_talk(target, target_name, first_meeting);
        }
        // Разговор поставил акты — зазор до окна реплики заперт. У оригинала здесь модальность вложенного цикла `SayAct`; порт держит защёлку [`World::talk_hold`], которую [`Self::pump_campaign`] снимет на опустевшей очереди.
        if crate::logic::pol::runtime::peek(
            crate::logic::pol::runtime::PolRuntime::script_holds_the_game,
        )
        .unwrap_or(false)
        {
            self.world.talk_hold = true;
        }
    }
}

/// Отложенное «использовать» — кто к кому идёт, см. [`PendingApproaches::use_`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::level::scene) struct PendingUse {
    /// Индекс идущего бойца в [`GameScene::bodies`] (как [`ActiveMovement::index`]), пока идёт подход.
    pub(in crate::level::scene) actor: usize,
    /// Индекс цели там же. Торговец это или обычный NPC, решается по прибытии, как у оригинала решает `Accept` ([`GameScene::finish_use_approach`]).
    pub(in crate::level::scene) target: usize,
    /// Клетка, на которую строился маршрут подхода: сама клетка цели, если свободна (торговец), иначе соседняя, с которой волна цель достала ([`GameScene::use_approach_goal`]). В завершении подхода НЕ участвует: `sub_570460` переспрашивает волну ([`GameScene::use_target_adjacent`]), а не сверяет клетку; пишется, но не читается — в отличие от [`PendingHack`] (взлом свою клетку гейтит честно, `finish_hack_approach`).
    pub(in crate::level::scene) goal_hex: usize,
}
