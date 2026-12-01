//! Тактика: насос кампании и опрос журнала.

use crate::level::scene::*;

impl GameScene {
    /// Один кадр драйвера ходов (`sub_557150` через [`crate::logic::turn_ring::TurnRing::frame`]) плюс собственная реакция сцены на его результат. Зовётся из [`GpuScene::tick`] каждый кадр и один раз в [`Self::load`]/[`Self::open`] для часового кадра драйвера. [`CombatMode::current`] пересчитывается ПЕРВЫМ: его читает внебоевая ветка драйвера (`sub_5C3800`), и кольцо берёт его инвертированным — «вне боя игрок держит ход».
    /// ОТСТУПЛЕНИЕ: пересчёт идёт КАЖДЫЙ КАДР (раньше раз на смену хода) и это полный проход по каждой паре игрок-враг. Оригинал так не делает: `sub_5C3800` читает КЭШИРОВАННЫЙ байт, который `sub_5C3D60`/`sub_5C3A80` обновляют по событию видимости; чтобы совпасть, нужно событие видимости, которого порт ещё не поднимает, поэтому каденция — осознанное временное расхождение, и первое место, куда смотреть, если на людной карте просядет время кадра.
    /// [`TurnEvent::Started`] несёт шаг 1 `sub_530710`: телам новой стороны возвращаются очки хода ([`Self::begin_side_turn`]). [`TurnEvent::Message`] — вызов скрипта `game_new_*_turn` оригинала; скриптовой VM, которой его слать, у порта нет, он логируется и отбрасывается.
    /// Ниже — док `announce_level_to_campaign`: сообщить кампании, на каком уровне она и кто в отряде. ≙ то, на что подписаны `PoL::ContextCondition` и `PoL::HeroCondition`; зовётся раз на вход в уровень из конструктора, ВЫШЕ часового кадра хода (порядок несущий, см. комментарий на месте вызова). Фаза — КАМПАНИИ ([`crate::logic::campaign::Campaign::phase`]), решается при загрузке `Campaign::enter_level`: переживает смену карты внутри эпизода и обнуляется сменой эпизода (раньше была [`LevelData::campaign_phase`] — один флаг `-phase`, и `phase(N)` двигал число, которого никто не читал). [`LevelData::campaign_phase`] остаётся флагом и запасным вариантом для сцены без кампании; оба стартуют с 0, против чего написан `context(h_house,0)` — самый первый триггер игры. Имена отряда — [`crate::logic::squad::SquadMember::person`], то есть `sys_name` из `people.txt` — тот же алфавит, в котором написан `hero(player)`.
    pub(in crate::level::scene) fn announce_level_to_campaign(&mut self) {
        let heroes: Vec<String> = self
            .world
            .squad
            .members
            .iter()
            .map(|member| member.person.clone())
            .collect();
        let phase = crate::logic::campaign::peek(crate::logic::campaign::Campaign::phase)
            .unwrap_or_else(|| i32::try_from(self.level.campaign_phase.unwrap_or(0)).unwrap_or(0));
        // Эпизод для `episode(N)` (перевод 1.8: ролики `FinalVideo`, проводы эпизода).
        let episode = crate::logic::campaign::peek(crate::logic::campaign::Campaign::episode);
        let level = self.level.name.clone();
        eprintln!(
            "kdrport pol: entering level {level} episode {episode:?} phase {phase} with {} hero(es): {heroes:?}",
            heroes.len(),
        );
        // YOLO «финал миссии по разговору»: подписи эффективных файлов проверяются ДО объявления
        // уровня — первый передний фронт условия обязан уже видеть, можно ли его откладывать.
        let assets = std::rc::Rc::clone(&self.level.assets);
        crate::logic::pol::runtime::with(&assets, |campaign| {
            campaign.prepare_story_exits(&assets);
            campaign.enter_level_in_episode(&level, episode, phase, &heroes);
        });
        // ≙ событие 1 наблюдателя спавнера (`UsualLevelEnter` `sub_5107C0`, `{ДИЗ 0x54E267}`): пул новостей перечитывается из news.txt по (episode, phase) кампании (`sub_52E960`→`sub_52EC30`). Без этого J на старте уровня показывал пустой лист — порт наполнял пул только актами add_news, которых в стартовых скриптах нет.
        crate::logic::pol::runtime::refresh_news_if_loaded();
        // Спавн-событие расстановки: каждое живое тело НЕигрока со своей группой (`subteam`, эквивалент `554120`) наблюдается всеми eliminate-задачами этой группы. Сторона игрока отфильтрована (`62CEA0`: player не добавляется никогда).
        let spawns: Vec<(usize, String, String)> = self
            .bodies()
            .filter(|(_, placement)| watched_by_eliminate(placement))
            .map(|(index, placement)| {
                (index, placement.sys_name.clone(), placement.subteam.clone())
            })
            .collect();
        // Тела стороны игрока — после спавн-прохода, когда своё имя уже привязали тела-НЕигроки: оставшаяся непривязанной запись того же имени — взломанный до сейва робот.
        let joined: Vec<String> = self
            .bodies()
            .filter(|(_, placement)| placement.team == crate::logic::squad::PLAYER_TEAM)
            .map(|(_, placement)| placement.sys_name.clone())
            .collect();
        crate::logic::pol::runtime::with(&self.level.assets, |campaign| {
            for (index, name, group) in spawns {
                campaign.eliminate_spawn(&name, index, &group);
            }
            for name in joined {
                campaign.eliminate_drop_joined(&name);
            }
        });
    }

    /// Один кадр планировщика актов кампании ≙ `sub_5C27D0`, который ведёт покадровый апдейт оригинала; `dt` — та же реальная дельта, что взяли остальные активности кадра.
    pub(in crate::level::scene) fn pump_campaign(&mut self, dt: f32) {
        // YOLO «финал миссии по разговору»: сверить ожидание с живым миром ДО тика очереди —
        // исходный запуск и снятие ожидания должны попасть в этот же кадр. Вне `with` ниже:
        // сверка берёт кампанию своим заёмом.
        self.reconcile_story_exits();
        // `self.level.assets` — `Rc`, а замыканию ниже нужен свободный `self`: клонируем ручку, чтобы заём `self` кончился до того, как `with` возьмёт свой.
        let assets = std::rc::Rc::clone(&self.level.assets);
        crate::logic::pol::runtime::with(&assets, |campaign| {
            // Акты получают ЭТУ СЦЕНУ: всё, что делают `spawnz`/`disappear`/`open`/`exp`/`alignment`/`level`, они делают с уровнем, на который смотрит игрок (`impl ScriptWorld for GameScene`); до этой строки каждый из шестнадцати глаголов уходил в `NoWorld`, то есть в никуда.
            campaign.tick(dt, self);
            // Зазор «разговор → окно реплики» кончился — очередь пуста, ввод разморожен (защёлка [`World::talk_hold`]).
            if !campaign.script_holds_the_game() {
                self.world.talk_hold = false;
            }
            // Отложенный прилавок открывается, когда разговор доигран: очередь актов пуста И выдача bring разрешена (ни вопроса, ни отложенного ответа). Так реплика «рад, что принёс» играется ДО прилавка, а не поверх него, и вопрос «Вы желаете отдать предметы?» не встаёт над открытым экраном торговли.
            if let Some(trader) = self.trade.pending {
                let quiet =
                    !campaign.script_holds_the_game() && campaign.bring_deliveries_settled();
                if quiet {
                    self.trade.pending = None;
                    if self.try_body(trader).is_some_and(|body| !body.is_gone()) {
                        self.open_trade_with(trader);
                    }
                }
            }
            // Опрос дневника — в том же кадре: у оригинала это голова `GameFormImp::Do` (`sub_569F30`), форма, чей покадровый апдейт ведёт и планировщик актов (`sub_46B900`). Нужен только `&PolRuntime`, поэтому сидит внутри того же `with`.
            self.poll_journal(campaign);
        });
        self.settle_rejoin_offer();
        // Спавны и уничтожения от актов этого кадра — ДО сценарных смертей: в очереди они стояли раньше.
        self.flush_script_eliminate_events();
        // Сценарные смерти, отложенные актами этого кадра (внутри `with` гибель реентрантна). Полный путь `sub_518BC0`: оповещение `3` с виновником, реплика смерти, стратегия гибели, снятие записи.
        let pending_kills = std::mem::take(&mut self.world.script_kill_queue);
        for (target, perpetrator) in pending_kills {
            let Some(index) = self.body_by_sys_name(&target) else {
                eprintln!("kdrport pol: kill/die({target}): тела с таким именем нет");
                continue;
            };
            let killer = perpetrator
                .as_deref()
                .and_then(|name| self.body_by_sys_name(name));
            self.debug_kill_body(index, killer);
        }
        // Прогон скриптовой очереди кончился, а чей-то экипаж так и НЕ был подобран новым корпусом (носитель исчез без `spawnz`-продолжения — финал маршрута трамвая `china_train_01_move_3`). Остаток выбрасывается видимо на клетки вокруг СТАРОГО места носителя — путь гибели `sub_5824F0` (`{ДИЗ 0x582666}` показать фигуру + `sub_598770` на свободные клетки), тот же, что до заведения [`World::respawn_crew`].
        self.drop_stranded_respawn_crews();
    }

    /// Отдать кампании спавны и уничтожения, накопленные скриптовыми актами ([`World::script_eliminate_queue`]). Звать только вне `runtime::with`.
    /// Без этого тела из `spawnz` не попадали в `eliminate`: на plaza ВЗ однажды выполненная `eliminate(syndicate,plaza)` не переоткрывалась
    /// девятью бойцами `mayor_under_attack`, и «Синдикат зачищен» (`mayor_was_defended`) звучал сразу после ухода Сильвио.
    pub(in crate::level::scene) fn flush_script_eliminate_events(&mut self) {
        if self.world.script_eliminate_queue.is_empty() {
            return;
        }
        let events = std::mem::take(&mut self.world.script_eliminate_queue);
        crate::logic::pol::runtime::with(&self.level.assets, |campaign| {
            for event in events {
                match event {
                    EliminateEvent::Spawn {
                        entity,
                        name,
                        group,
                    } => campaign.eliminate_spawn(&name, entity, &group),
                    EliminateEvent::Destroy { entity, name }
                    | EliminateEvent::JoinedPlayer { entity, name } => {
                        campaign.eliminate_destroy(&name, entity);
                    }
                }
            }
        });
    }

    /// Фолбэк ожидания пересадки — см. [`GameScene::pump_campaign`] и [`RespawnCrew`]. Выбрасывает только ПРОСРОЧЕННЫЕ записи (дедлайн 2 с): межкадровые разрывы листьев не должны превращать переезд в высадку на месте посадки.
    pub(in crate::level::scene) fn drop_stranded_respawn_crews(&mut self) {
        if self.world.respawn_crew.is_empty() {
            return;
        }
        let now = self.bus.trace_tick;
        let stranded: Vec<RespawnCrew> = self
            .world
            .respawn_crew
            .iter()
            .filter(|crew| now >= crew.due_tick)
            .cloned()
            .collect();
        self.world
            .respawn_crew
            .retain(|crew| now < crew.due_tick && !crew.passengers.is_empty());
        for crew in stranded {
            let occupied: Vec<bool> = self
                .occupancy_by_hex()
                .iter()
                .map(Option::is_some)
                .collect();
            let mut cells = self
                .world
                .sealed_grid
                .as_ref()
                .map(|grid| carrier::drop_cells(grid, &occupied, crew.hex, crew.rings))
                .unwrap_or_default();
            for passenger in crew.passengers {
                self.unpark_figure(passenger);
                if let Some(&cell) = cells.first() {
                    self.place_body_on_hex(passenger, cell);
                    cells.remove(0);
                }
                eprintln!(
                    "kdrport level {}: passenger #{passenger} of a vanished carrier dropped visible \
                     beside hex {} -- no respawned hull picked them up",
                    self.level.name, crew.hex
                );
            }
        }
    }

    /// ≙ голова `GameFormImp::Do` (`sub_569F30`, vtable `0x693868` слот 2): каждые [`JOURNAL_POLL_PERIOD`] секунд часов уровня спросить, добавил ли какой-нибудь `addrec` записи дневника с последнего снимка, и если да — поставить `gf_journal_updated` («В журнал добавлена запись», {ДАН `str_res.txt:104`}) в панель сообщений через [`Self::post_message`] (≙ `sub_5230E0` + `sub_56E350`). Разведка:
    /// * `eraserec` изменением не читается (`Diary::Remove` инкремента не несёт), стирание квеста молчит — как у оригинала;
    /// * второй гейт оригинала — `sub_54F5D0` → `sub_54F640` → слот 5, «форма игры активна» — держится структурно: опрос идёт внутри сцены уровня, пока другой экран владеет кадром, он не сработает; когда поднимется `JournalScreen`, его вопрос «не постить при открытом журнале» надо перепроверить против этого гейта;
    /// * ⚠️ ПОРЯДОК опроса против тика планировщика актов В ОДНОМ кадре не доказан: оригинал опрашивает в ветке формы (`sub_569F30`), акты тикают из другого места (`sub_510260`), что из них первое в кадре — не установлено. Порт тикает первым, опрашивает вторым; расхождение сдвинет строку максимум на один опрос (≤ 0.35 с), потерять её не может;
    /// * звук той же головы `sub_569F30` — cue 27 (`journal_was_updated`), играется вместе с постом сообщения (`logic_sounds::CUE_JOURNAL_WAS_UPDATED`).
    pub(in crate::level::scene) fn poll_journal(
        &mut self,
        campaign: &crate::logic::pol::runtime::PolRuntime,
    ) {
        if self.world.clock_seconds < self.journal.poll_due {
            return;
        }
        self.journal.poll_due = self.world.clock_seconds + JOURNAL_POLL_PERIOD;
        // Счётчик один на обе половины (`sub_57CBF0` = `++dword_710F24` зовётся и из `Diary::Add`, и из `Archive::Add`), поэтому «В журнал добавлена запись» честно отвечает и на info-записи реестра знаний.
        if !campaign.journal_changed_since(self.journal.stamp)
            && self.database.stamp == self.database.seen
        {
            return;
        }
        // ≙ `sub_57CC60`: снять снимок, затем сказать игроку.
        self.journal.stamp = campaign.journal_stamp();
        self.database.seen = self.database.stamp;
        // ≙ cue 27 из той же головы `sub_569F30` (звук до/после сообщения не различим: оба в одном кадре).
        self.play_logic_cue(crate::logic::logic_sounds::CUE_JOURNAL_WAS_UPDATED);
        self.post_message(self.level.strings.get("gf_journal_updated").to_owned());
    }
}

/// Как часто форма уровня опрашивает дневник на изменения, секунды. ≙ `GameFormImp+85`, конструктор формы пишет `1051931443` = `0x3EB33333` = `0.35f32` (`{ДИЗ 0x55DE70}`); сам опрос — голова `GameFormImp::Do` (`sub_569F30`), гейтится прохождением часов уровня (`dword_70D960`) мимо следующего срока (`this+84`).
pub(in crate::level::scene) const JOURNAL_POLL_PERIOD: f32 = 0.35;

/// Наблюдает ли тело задача `eliminate`: НЕигрок со своей группой (`subteam`, эквивалент `554120`); сторону игрока `62CEA0` не добавляет никогда.
pub(in crate::level::scene) fn watched_by_eliminate(
    placement: &crate::logic::placement::PopulationPlacement,
) -> bool {
    !placement.subteam.trim().is_empty()
        && !placement.subteam.eq_ignore_ascii_case("none")
        && placement.team != crate::logic::squad::PLAYER_TEAM
}
