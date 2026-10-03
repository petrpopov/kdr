//! Тактика: насос кампании и опрос журнала.

use crate::level::scene::*;

/// How often the level form polls the diary for changes, in seconds. ≙
/// `GameFormImp+85`, written by the form's own constructor as `1051931443` = `0x3EB33333` =
/// `0.35f32` (`[ДИЗ 0x55DE70]`); the poll itself is the head of `GameFormImp::Do` (`sub_569F30`),
/// gated on the level clock (`dword_70D960`) passing the next due moment (`this+84`).
pub(in crate::level::scene) const JOURNAL_POLL_PERIOD: f32 = 0.35;

impl GameScene {
    /// **One frame of the turn driver** (`sub_557150` via
    /// [`crate::logic::turn_ring::TurnRing::frame`]), plus this scene's own reaction to whatever it
    /// produced. Called from [`GpuScene::tick`] every frame, and once during
    /// [`Self::load`]/[`Self::load_arriving`] for the driver's sentinel frame.
    ///
    /// [`Self::combat_mode`] is recomputed FIRST -- the driver's out-of-combat branch (`sub_5C3800`)
    /// reads it, and the ring takes it inverted, as "out of combat the player keeps the turn".
    ///
    /// ⚠️ **That recompute now runs EVERY FRAME**, where before M7.1 it ran once per turn change,
    /// and it is a full pass over every player-versus-hostile pair. The original does not do this:
    /// `sub_5C3800` reads a CACHED byte that `sub_5C3D60`/`sub_5C3A80` refresh on a visibility
    /// event. Matching that needs a visibility event this port does not raise yet, so the cadence
    /// is a deliberate, temporary divergence rather than an oversight -- and the first place to
    /// look if frame time regresses on a crowded map.
    ///
    /// A [`TurnEvent::Started`] is what carries `sub_530710`'s step 1: the new side's bodies get
    /// their movement points restored ([`Self::begin_side_turn`]). [`TurnEvent::Message`] is the
    /// original's `game_new_*_turn` script call, and this port has no script VM to send it to, so it
    /// is logged and dropped.
    /// A5: tell the campaign which level it is on and who is in the squad.
    ///
    /// ≙ what `PoL::ContextCondition` and `PoL::HeroCondition` are subscribed to. Called once per
    /// level entry, from the constructor, ABOVE the sentinel turn frame — see the call site's own
    /// comment for why that order is not cosmetic.
    ///
    /// **C4: the phase is the CAMPAIGN's** ([`crate::logic::campaign::Campaign::phase`]), settled
    /// at load time by `Campaign::enter_level` — it survives a map change inside one episode and is
    /// zeroed by a change of episode. Before C4 it was [`Self::campaign_phase`], i.e. the `-phase`
    /// flag alone, which meant `phase(N)` moved a number nothing ever read back.
    /// [`Self::campaign_phase`] is still the flag and is still the fallback for a scene built with no
    /// campaign at all; both start at 0, which is what `context(h_house,0)` — the very first trigger
    /// of the game — is written against.
    ///
    /// The squad names are [`crate::logic::squad::SquadMember::person`], i.e. the `sys_name` of
    /// `people.txt`, which is the same alphabet `hero(player)` is written in.
    pub(in crate::level::scene) fn announce_level_to_campaign(&mut self) {
        let heroes: Vec<String> = self
            .squad
            .members
            .iter()
            .map(|member| member.person.clone())
            .collect();
        let phase = crate::logic::campaign::peek(crate::logic::campaign::Campaign::phase)
            .unwrap_or_else(|| i32::try_from(self.campaign_phase.unwrap_or(0)).unwrap_or(0));
        let level = self.level_name.clone();
        eprintln!(
            "kdr pol: entering level {level} phase {phase} with {} hero(es): {heroes:?}",
            heroes.len(),
        );
        crate::logic::pol::runtime::with(&self.assets, |campaign| {
            campaign.enter_level(&level, phase, &heroes);
        });
        // ≙ событие 1 наблюдателя спавнера (`UsualLevelEnter` `sub_5107C0` —
        // `[ДИЗ 0x54E267]`): пул новостей перечитывается из news.txt по (episode, phase)
        // кампании (`sub_52E960`→`sub_52EC30`). Без этого J на старте уровня показывал
        // пустой лист — порт наполнял пул только актами add_news, которых в стартовых
        // скриптах нет (разведдок docs/audit/2026-09-19-journal-full-recon.md §2).
        crate::logic::pol::runtime::refresh_news_if_loaded();
        // (мост TD-F03): спавн-событие расстановки — каждое живое тело
        // НЕигрока со своей группой (`subteam`, `554120`-эквивалент) наблюдается всеми
        // eliminate-задачами этой группы. Сторона игрока отфильтрована (`62CEA0`:
        // player не добавляется никогда).
        let spawns: Vec<(String, String)> = self
            .bodies()
            .filter(|(_, placement)| {
                !placement.subteam.trim().is_empty()
                    && !placement.subteam.eq_ignore_ascii_case("none")
                    && placement.team != crate::logic::squad::PLAYER_TEAM
            })
            .map(|(_, placement)| (placement.sys_name.clone(), placement.subteam.clone()))
            .collect();
        if !spawns.is_empty() {
            crate::logic::pol::runtime::with(&self.assets, |campaign| {
                for (name, group) in spawns {
                    campaign.eliminate_spawn(&name, &group);
                }
            });
        }
    }

    /// A5: one frame of the campaign's act scheduler. ≙ `sub_5C27D0`, which the original's own
    /// per-frame update drives; `dt` is the same real-time delta every other activity on this frame
    /// already took.
    pub(in crate::level::scene) fn pump_campaign(&mut self, dt: f32) {
        // `self.assets` is an `Rc`, and the closure below needs `self` free: clone the handle so the
        // borrow of `self` ends before `with` takes one.
        let assets = std::rc::Rc::clone(&self.assets);
        crate::logic::pol::runtime::with(&assets, |campaign| {
            // C4: the acts are handed THIS SCENE. Everything `spawnz`/`disappear`/`open`/`exp`/
            // `alignment`/`level` do, they do to the level the player is looking at — see
            // `impl ScriptWorld for GameScene`. Before this line every one of the sixteen verbs went
            // into `NoWorld`, i.e. nowhere.
            campaign.tick(dt, self);
            // п.28: зазор «разговор -> окно реплики» кончился — очередь пуста, ввод
            // разморожен (защёлка [`Self::talk_hold`]).
            if !campaign.script_holds_the_game() {
                self.talk_hold = false;
            }
            // /баг26: отложенный прилавок — открывается, когда разговор доигран:
            // очередь актов пуста И выдача bring resolved (ни вопроса, ни отложенного ответа).
            // Так реплика «рад, что принёс» играется ДО прилавка, а не поверх него, и вопрос
            // «Вы желаете отдать предметы?» не встаёт над открытым экраном торговли.
            if let Some(trader) = self.trade_pending {
                let quiet =
                    !campaign.script_holds_the_game() && campaign.bring_deliveries_settled();
                if quiet {
                    self.trade_pending = None;
                    if self.try_body(trader).is_some_and(|body| !body.is_gone()) {
                        self.open_trade_with(trader);
                    }
                }
            }
            // The diary poll lives in the same frame — in the original it is the head of
            // `GameFormImp::Do` (`sub_569F30`), the form whose per-frame update also drives the act
            // scheduler (`sub_46B900`). The borrow this needs is `&PolRuntime` only, so it sits
            // inside the same `with`.
            self.poll_journal(campaign);
        });
        // Сценарные смерти, отложенные актами этого кадра (внутри `with`
        // гибель реентрантна). Полный путь `sub_518BC0`: оповещение `3` с виновником,
        // реплика смерти, стратегия гибели, снятие записи.
        let pending_kills = std::mem::take(&mut self.script_kill_queue);
        for (target, perpetrator) in pending_kills {
            let Some(index) = self.body_by_sys_name(&target) else {
                eprintln!("kdr pol: kill/die({target}): тела с таким именем нет");
                continue;
            };
            let killer = perpetrator
                .as_deref()
                .and_then(|name| self.body_by_sys_name(name));
            self.debug_kill_body(index, killer);
        }
        // Прогон скриптовой очереди кончился, а чей-то экипаж так и НЕ был подобран
        // новым корпусом (носитель исчез без `spawnz`-продолжения — финал маршрута трамвая
        // `china_train_01_move_3`). Выбрасываем остаток видимо на клетки вокруг СТАРОГО места
        // носителя — путь гибели `sub_5824F0` (`[ДИЗ 0x582666]` показать фигуру + `sub_598770`
        // на свободные клетки), тот же, что и до заведения [`Self::respawn_crew`].
        self.drop_stranded_respawn_crews();
    }

    /// Фолбэк ожидания пересадки — см. [`GameScene::pump_campaign`] и [`RespawnCrew`].
    /// Выбрасывает только ПРОСРОЧЕННЫЕ записи (дедлайн 2 с): межкадровые разрывы листьев не
    /// должны превращать переезд в высадку на месте посадки.
    pub(in crate::level::scene) fn drop_stranded_respawn_crews(&mut self) {
        if self.respawn_crew.is_empty() {
            return;
        }
        let now = self.trace_tick;
        let stranded: Vec<RespawnCrew> = self
            .respawn_crew
            .iter()
            .filter(|crew| now >= crew.due_tick)
            .cloned()
            .collect();
        self.respawn_crew
            .retain(|crew| now < crew.due_tick && !crew.passengers.is_empty());
        for crew in stranded {
            let occupied: Vec<bool> = self
                .occupancy_by_hex()
                .iter()
                .map(Option::is_some)
                .collect();
            let mut cells = self
                .grid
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
                    "kdr level {}: passenger #{passenger} of a vanished carrier dropped visible \
                     beside hex {} -- no respawned hull picked them up",
                    self.level_name, crew.hex
                );
            }
        }
    }

    /// ≙ the head of `GameFormImp::Do` (`sub_569F30`, vtable `0x693868` slot 2): every
    /// [`JOURNAL_POLL_PERIOD`] seconds of level clock, ask whether any `addrec` has actually added
    /// diary records since our last snapshot, and if so post `gf_journal_updated`
    /// («В журнал добавлена запись», `[ДАН str_res.txt:104]`) to the message pane through
    /// [`Self::post_message`] (≙ `sub_5230E0` + `sub_56E350`). Recon:
    ///
    /// * `eraserec` never reads as a change (`Diary::Remove` carries no increment), so erasing a
    ///   quest stays silent — the original's own behaviour.
    /// * The original's second gate — `sub_54F5D0` → `sub_54F640` → slot 5, "the game form is the
    ///   active one" — holds structurally here: this poll runs inside the level scene, so it cannot
    ///   fire while another screen owns the frame. When KDR-82's `JournalScreen` lands, its own
    ///   "don't post while the journal is open" question must be re-checked against that gate.
    /// * ⚠️ The poll's ORDER against the act scheduler's tick WITHIN one frame is NOT proven: the
    ///   original polls in the form branch (`sub_569F30`), the acts tick from elsewhere
    ///   (`sub_510260`), and which of the two runs first in a frame is unestablished. The port
    ///   ticks first, polls second; a divergence can only move the line by one poll (≤ 0.35 s),
    ///   never lose it.
    /// * W1: звук той же головы `sub_569F30` — cue 27 (`journal_was_updated`), играется
    ///   вместе с постом сообщения (`logic_sounds::CUE_JOURNAL_WAS_UPDATED`).
    pub(in crate::level::scene) fn poll_journal(
        &mut self,
        campaign: &crate::logic::pol::runtime::PolRuntime,
    ) {
        if self.clock_seconds < self.journal_poll_due {
            return;
        }
        self.journal_poll_due = self.clock_seconds + JOURNAL_POLL_PERIOD;
        // Полный журнал: счётчик один на обе половины (`sub_57CBF0` = `++dword_710F24`
        // зовётся и из `Diary::Add`, и из `Archive::Add`), поэтому «В журнал добавлена
        // запись» честно отвечает и на info-записи реестра знаний.
        if !campaign.journal_changed_since(self.journal_stamp)
            && self.handbook_stamp == self.handbook_seen
        {
            return;
        }
        // ≙ `sub_57CC60`: take the snapshot, then tell the player.
        self.journal_stamp = campaign.journal_stamp();
        self.handbook_seen = self.handbook_stamp;
        // W1 ≙ cue 27 из той же головы `sub_569F30` (звук до/после сообщения не различим:
        // оба в одном кадре).
        self.play_logic_cue(crate::logic::logic_sounds::CUE_JOURNAL_WAS_UPDATED);
        self.post_message(self.strings.get("gf_journal_updated").to_owned());
    }
}
