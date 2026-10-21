//! Квесты, ведомые так, как ведёт игра: РАЗГОВОРАМИ, СМЕРТЯМИ и КАДРАМИ. ⚠️ Ни один тест не зовёт
//! конечный автомат: каждый шлёт сигнал или крутит кадры и читает исход (единственное исключение —
//! [`Campaign::fail_end_task`], публичный ШОВ, до которого пока не доходит ни одно событие игры).
//! Защищено: автомат идёт к НЕПОДВИЖНОЙ ТОЧКЕ — один разговор может провести квест через два
//! перехода; квест с замыканием оплачивается раз; ОТСУТСТВУЮЩИЙ слот задачи считается `Completed`
//! (на этом держится квест из одного поля); `start_task == end_task` нужны ДВА разговора
//! (выключенная задача игнорирует завершение), а выключенная всё равно КОПИТ провал и публикует его
//! при включении; `passed` не `completed` — на всех трёх терминальных исходах.

use crate::common::shipped_corpus;
use kdgame::logic::pol::act::ActResolver;
use kdgame::logic::pol::ast::{ActExpr, ActVerbKind};
use kdgame::logic::pol::parse::{parse, parse_str};
use kdgame::logic::pol::quest::{QuestState, QuestTaskSlot};
use kdgame::logic::pol::registry::{Registry, RegistryBuilder};
use kdgame::logic::pol::sched::ActQueue;
use kdgame::logic::pol::signal::SignalKind;
use kdgame::logic::pol::task::{TaskKind, TaskState};
use kdgame::logic::pol::world::NoWorld;
use shipped_corpus::game_dir;
use std::path::PathBuf;

/// Seconds per frame. Bigger than the game's, so that a `wait(3)` inside a shipped scene does not
/// need three hundred iterations to run out.
const DT: f32 = 0.5;

/// How many frames one event is given to play out. The longest shipped quest act in this file is
/// `bartolomiu_1`'s opening scene: about thirty acts one after another with roughly six seconds of
/// waiting between them, so 200 frames of half a second is an order of magnitude of headroom.
const SETTLE: usize = 200;

/// `REF_ACT` resolution over the registry — the same shape [`kdgame::logic::pol::runtime`] uses.
struct Acts<'a>(&'a Registry);

impl ActResolver for Acts<'_> {
    fn resolve(&self, name: &str) -> Option<&ActExpr> {
        self.0.act_by_name(name).map(|id| &self.0.act(id).body)
    }
}

/// A loaded campaign plus the scheduler that runs what it fires — the port's two singletons, wired
/// together the way the runtime wires them, so that a test can drive whole EVENTS.
struct Campaign {
    registry: Registry,
    queue: ActQueue,
    applied: usize,
    fired: Vec<String>,
}

impl Campaign {
    /// Build a campaign out of sources, then let the load settle.
    fn new(files: &[(&str, &str)]) -> Self {
        let mut builder = RegistryBuilder::new();
        for (name, source) in files {
            builder.add_file(*name, parse_str(source));
        }
        Campaign::around(builder.build())
    }

    fn around(registry: Registry) -> Self {
        let mut campaign = Campaign {
            registry,
            queue: ActQueue::new(),
            applied: 0,
            fired: Vec::new(),
        };
        campaign.settle();
        campaign
    }

    /// Drain the acts that triggers and quest handlers have queued into the scheduler.
    fn pump(&mut self) {
        loop {
            let fired = self.registry.take_fired();
            if fired.is_empty() {
                return;
            }
            for entry in fired {
                if let Some(id) = entry.act {
                    let body = self.registry.act(id).body.clone();
                    let resolver = Acts(&self.registry);
                    self.queue.push_expr(&body, &resolver);
                }
                self.fired.push(entry.name);
            }
        }
    }

    /// One logic frame: queue what fired, run the head act, feed its `qsend` calls back into the
    /// quests, queue whatever THAT fired.
    fn tick(&mut self) {
        self.pump();
        self.queue.tick(DT, &mut NoWorld);
        let Campaign {
            registry,
            queue,
            applied,
            ..
        } = self;
        *applied += registry.quest_apply_act_log(queue.log(), *applied);
        self.pump();
    }

    /// Run frames until nothing is left to run.
    fn settle(&mut self) {
        for _ in 0..SETTLE {
            self.tick();
            if self.queue.is_empty() {
                // One more, so an act that finished this frame gets its successor started.
                self.tick();
                if self.queue.is_empty() {
                    return;
                }
            }
        }
    }

    // -- events -------------------------------------------------------------

    /// A conversation with `who` ended. ≙ `ONTALK_SIGNAL`, which the dialogue tract will emit.
    fn talk(&mut self, who: &str) {
        self.emit_talk(who);
        self.settle();
    }

    /// The same, without giving the scheduler a single frame — for a test that has to look at the
    /// machine before anything has had a chance to run.
    fn emit_talk(&mut self, who: &str) {
        self.registry.signal(SignalKind::Talk, who);
    }

    /// `who` died at the squad's hand. ≙ what `GameScene`'s death path emits.
    fn died(&mut self, who: &str) {
        self.registry.set_alive(who, false);
        self.registry.signal(SignalKind::Kill, who);
        self.registry.signal(SignalKind::Dead, who);
        self.settle();
    }

    /// Something was used. ≙ `ONUSE_SIGNAL` — the cheapest event a test can hang a `qsend` trigger
    /// off, which is how these tests deliver a message without calling `qsend` themselves.
    fn used(&mut self, what: &str) {
        self.registry.signal_about(SignalKind::Use, what, None);
        self.settle();
    }

    /// ⚠️ **The one seam, not an event.** A task can be FAILED by the world (a body the quest needed
    /// is gone), and nothing in the port emits that yet. `task_mark_failed` is the public seam the
    /// session that adds it will call; the test below needs it to reach the banked-failure half of
    /// `Task::setEnabled`.
    fn fail_end_task(&mut self, quest: &str) {
        let id = self.registry.quest_by_name(quest).expect("quest declared");
        let task = self.registry.quest(id).tasks[QuestTaskSlot::End.index()]
            .expect("the quest has an end_task");
        self.registry.task_mark_failed(task);
        self.settle();
    }

    // -- reading ------------------------------------------------------------

    fn state(&self, quest: &str) -> QuestState {
        self.registry
            .quest_state(quest)
            .unwrap_or_else(|| panic!("quest {quest} is not declared"))
    }

    fn task_state(&self, quest: &str, slot: QuestTaskSlot) -> TaskState {
        let id = self.registry.quest_by_name(quest).expect("quest declared");
        self.registry.quest(id).task_state(slot)
    }

    fn enabled(&self, quest: &str) -> bool {
        let id = self.registry.quest_by_name(quest).expect("quest declared");
        self.registry.quest(id).enabled
    }

    /// A bookmark in the act log, so a test can talk about "what happened since".
    fn mark(&self) -> usize {
        self.queue.log().len()
    }

    /// The acts that ran after `mark`, spelled the way the script spells them.
    fn acts_since(&self, mark: usize) -> Vec<&str> {
        self.queue.log().events()[mark..]
            .iter()
            .map(|event| event.text.as_str())
            .collect()
    }

    /// How many times one call was made since `mark`.
    fn count_since(&self, mark: usize, text: &str) -> usize {
        self.acts_since(mark)
            .iter()
            .filter(|line| **line == text)
            .count()
    }

    /// Every `exp(...)` since `mark`, in order — the payout trail.
    fn payouts_since(&self, mark: usize) -> Vec<&str> {
        self.queue.log().events()[mark..]
            .iter()
            .filter(|event| event.verb == ActVerbKind::Exp)
            .map(|event| event.text.as_str())
            .collect()
    }

    fn fired_names(&self) -> &[String] {
        &self.fired
    }
}

// the shipped `_bartolomiu.act`

fn acts_dir() -> PathBuf {
    game_dir().join("Data_unpacked/kdr_scripts/Scripts/acts")
}

/// `_bartolomiu.act` verbatim, plus three triggers that deliver the three `qsend` messages
/// `bartolomiu_1` needs.
///
/// Loading one more shipped file would drag half the campaign in with it, so the three messages are
/// delivered the same way the campaign delivers them: from a `strigger`.
fn bartolomiu() -> Option<Campaign> {
    let path = acts_dir().join("_bartolomiu.act");
    let Ok(bytes) = std::fs::read(&path) else {
        eprintln!("skip: KDR act corpus unavailable ({})", path.display());
        return None;
    };

    let mut builder = RegistryBuilder::new();
    builder.add_file("_bartolomiu.act", parse(&bytes));
    builder.add_file(
        "_harness.act",
        parse_str(
            "strigger b1_hand_out = on_use(b1_hand_out) :
                 qsend(bartolomiu_1,quest_start_task_completed).
             strigger b1_objective = on_use(b1_objective) :
                 qsend(bartolomiu_1,quest_task_completed).
             strigger b1_hand_in = on_use(b1_hand_in) :
                 qsend(bartolomiu_1,quest_end_task_completed).",
        ),
    );
    Some(Campaign::around(builder.build()))
}

/// Take `bartolomiu_1` all the way to `Completed`, which is what unlocks `bartolomiu_2`.
fn close_bartolomiu_1(campaign: &mut Campaign) {
    campaign.used("b1_hand_out");
    campaign.used("b1_objective");
    campaign.used("b1_hand_in");
    assert_eq!(
        campaign.state("bartolomiu_1"),
        QuestState::Completed,
        "the harness has to close bartolomiu_1 before bartolomiu_2 means anything"
    );
}

/// **The whole of `bartolomiu_2`, played the normal way, on the shipped file.**
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn bartolomiu_2_runs_from_the_first_conversation_to_exp_200() {
    let Some(mut campaign) = bartolomiu() else {
        return;
    };

    // 0. Dormant: `depends_on : passed(bartolomiu_1)`.
    assert_eq!(campaign.state("bartolomiu_2"), QuestState::NotStarted);
    assert!(
        !campaign.enabled("bartolomiu_2"),
        "a quest whose dependency is open must be switched off, not merely NotStarted"
    );

    close_bartolomiu_1(&mut campaign);
    assert!(
        campaign.enabled("bartolomiu_2"),
        "closing bartolomiu_1 has to reach `passed(bartolomiu_1)` and switch bartolomiu_2 on"
    );

    // 1. The player talks to Bartolomiu.
    let handed_out = campaign.mark();
    campaign.talk("bartolomiu");
    assert_eq!(campaign.state("bartolomiu_2"), QuestState::Started);

    let opening = campaign.acts_since(handed_out);
    assert!(
        opening.contains(&"say(bartolomiu,bartolomiu_2_start)"),
        "`on start` did not play: {opening:?}"
    );
    assert!(
        opening
            .iter()
            .any(|line| line.starts_with("addrec(bartolomiu_2q")),
        "`on start` has to reach the journal: {opening:?}"
    );
    assert!(
        campaign.payouts_since(handed_out).is_empty(),
        "nothing is paid for being handed a quest"
    );

    // 2. Moru. The objective resolves, the hand-in opens, and nothing is paid yet.
    let objective = campaign.mark();
    campaign.talk("moru");
    assert_eq!(campaign.state("bartolomiu_2"), QuestState::TaskDone);
    assert_eq!(
        campaign.task_state("bartolomiu_2", QuestTaskSlot::Main),
        TaskState::Completed
    );
    assert!(
        campaign.payouts_since(objective).is_empty(),
        "the reward belongs to the hand-in, not to the objective"
    );

    // 3. Back to Bartolomiu.
    let hand_in = campaign.mark();
    campaign.talk("bartolomiu");
    assert_eq!(campaign.state("bartolomiu_2"), QuestState::Completed);

    let closing = campaign.acts_since(hand_in);
    assert!(
        closing.contains(&"say(bartolomiu,bartolomiu_2_success)"),
        "`on success` did not play: {closing:?}"
    );
    assert!(
        closing.contains(&"eraserec(bartolomiu_2q)"),
        "the journal entry has to be taken back: {closing:?}"
    );
    assert_eq!(
        campaign.count_since(hand_in, "exp(200)"),
        1,
        "exp(200) exactly once: {closing:?}"
    );
    assert!(
        !closing.contains(&"say(bartolomiu,bartolomiu_2_passed)"),
        "`on complons` belongs to the other branch and must stay silent here"
    );

    // And the predicates say what the next quest of the chain reads.
    assert!(campaign.enabled("bartolomiu_3"));
}

/// **The short-circuited branch pays 200, not 400.**
///
/// `on complons` runs and sets `Quest+96`; `on success` sees the flag and stays silent.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn complons_replaces_on_success_and_is_paid_once() {
    let Some(mut campaign) = bartolomiu() else {
        return;
    };
    close_bartolomiu_1(&mut campaign);

    // Moru first.
    campaign.talk("moru");
    assert_eq!(
        campaign.state("bartolomiu_2"),
        QuestState::ReadyToPass,
        "an objective met before the quest was handed out is what ReadyToPass MEANS"
    );

    let mark = campaign.mark();
    campaign.talk("bartolomiu");
    assert_eq!(campaign.state("bartolomiu_2"), QuestState::Completed);

    let closing = campaign.acts_since(mark);
    assert!(
        closing.contains(&"say(bartolomiu,bartolomiu_2_passed)"),
        "`on complons` did not play: {closing:?}"
    );
    assert!(
        !closing.contains(&"say(bartolomiu,bartolomiu_2_success)"),
        "`on success` must be suppressed by the short-circuit flag: {closing:?}"
    );
    assert_eq!(
        campaign.count_since(mark, "exp(200)"),
        1,
        "200 experience, not 400: {:?}",
        campaign.payouts_since(mark)
    );
    assert!(
        !closing.contains(&"say(bartolomiu,bartolomiu_2_start)"),
        "the quest was never handed out the normal way, so `on start` never ran"
    );
}

// the machine itself

/// **One conversation, two transitions, no frame in between.**
///
/// `job_join` in `__sys.act` is this shape: no `start_task`, no `end_task`, one objective.
#[test]
fn one_fact_carries_a_quest_through_two_transitions_in_one_call() {
    let mut campaign = Campaign::new(&[(
        "test.act",
        "quest job_join = task : talk(job); holder : job; on success : exp(5); .",
    )]);

    assert_eq!(
        campaign.state("job_join"),
        QuestState::Started,
        "two absent slots count as Completed, which starts the quest at load"
    );

    let mark = campaign.mark();
    campaign.emit_talk("job");
    assert_eq!(
        campaign.state("job_join"),
        QuestState::Completed,
        "the machine has to run to a fixed point inside the emitting call"
    );

    campaign.settle();
    assert_eq!(
        campaign.acts_since(mark),
        ["exp(5)"],
        "`on success` is queued by the transition and run by the scheduler"
    );
}

/// **An ABSENT task slot resets to `Completed`, not to "not done".**
///
/// `{ПСК}` `sub_625F40`: `*(this+11) = task ? task->published : 1`.
#[test]
fn reset_gives_an_absent_task_slot_completed() {
    let campaign = Campaign::new(&[(
        "test.act",
        "quest only_objective = task : talk(x); holder : h; .
         quest all_three = start_task : stub; task : talk(x); end_task : stub; holder : h; .",
    )]);

    assert_eq!(
        campaign.task_state("only_objective", QuestTaskSlot::Start),
        TaskState::Completed,
        "an absent start_task"
    );
    assert_eq!(
        campaign.task_state("only_objective", QuestTaskSlot::End),
        TaskState::Completed,
        "an absent end_task"
    );
    assert_eq!(
        campaign.task_state("only_objective", QuestTaskSlot::Main),
        TaskState::NotCompleted,
        "a task that IS there starts at not-completed"
    );
    assert_eq!(
        campaign.state("only_objective"),
        QuestState::Started,
        "which is why a one-field quest is handed out by the load itself"
    );

    // The contrast: a slot that is present, even as `stub`, is not-completed and holds the quest.
    assert_eq!(
        campaign.task_state("all_three", QuestTaskSlot::Start),
        TaskState::NotCompleted
    );
    assert_eq!(campaign.state("all_three"), QuestState::NotStarted);
}

/// **`start_task == end_task` takes TWO conversations.**
///
/// `{ПСК}` `0x628340` gates the whole completion callback on `enabled`, so the conversation that
/// hands the quest out is not banked by the `end_task` half and cannot close the quest behind the
/// player's back.
#[test]
fn a_quest_whose_start_and_end_are_the_same_conversation_needs_two_of_them() {
    let mut campaign = Campaign::new(&[(
        "test.act",
        "quest errand = task : talk(moru); start_task : talk(bart); end_task : talk(bart);
             holder : bart; on start : say(bart,errand_start); on success : exp(7); .",
    )]);

    assert_eq!(campaign.state("errand"), QuestState::NotStarted);

    let mark = campaign.mark();
    campaign.talk("bart");
    assert_eq!(
        campaign.state("errand"),
        QuestState::Started,
        "the first conversation hands the quest out"
    );
    assert_eq!(campaign.acts_since(mark), ["say(bart,errand_start)"]);

    campaign.talk("moru");
    assert_eq!(
        campaign.state("errand"),
        QuestState::TaskDone,
        "the objective is done, the hand-in is open, and the quest is NOT closed"
    );
    assert!(
        campaign.payouts_since(mark).is_empty(),
        "the earlier conversation with the holder must not have been banked by end_task"
    );

    let hand_in = campaign.mark();
    campaign.talk("bart");
    assert_eq!(campaign.state("errand"), QuestState::Completed);
    assert_eq!(campaign.acts_since(hand_in), ["exp(7)"]);
}

/// **A task switched OFF still banks a failure, and publishes it the moment it is switched on.**
///
/// The other half of `Task::setEnabled` (`sub_624610`), and the half the completion gate does not
/// cover: `{ПСК}` `0x628310` writes `internal` outside the `enabled` test, so the state survives
/// until `sub_624610` finds `internal != published` and notifies.
#[test]
fn a_disabled_task_banks_a_failure_and_publishes_it_on_enable() {
    let source = "quest report_back = task : stub; end_task : talk(bart); holder : bart;
             on failure : say(bart,report_back_failed); .
         strigger lose_it = on_use(lose_it) : qsend(report_back,quest_task_failed).";

    // Control: nothing was banked, so the quest waits for the hand-in.
    let mut control = Campaign::new(&[("test.act", source)]);
    assert_eq!(control.state("report_back"), QuestState::Started);
    control.used("lose_it");
    assert_eq!(
        control.state("report_back"),
        QuestState::ReadyToFail,
        "an objective lost with the hand-in still open leaves the quest waiting"
    );

    // The same campaign, with the end_task failed while it was still switched off.
    let mut banked = Campaign::new(&[("test.act", source)]);
    assert_eq!(
        banked.task_state("report_back", QuestTaskSlot::End),
        TaskState::NotCompleted,
        "the quest's mirror must not move while the task is switched off"
    );
    banked.fail_end_task("report_back");
    assert_eq!(
        banked.task_state("report_back", QuestTaskSlot::End),
        TaskState::NotCompleted,
        "...and it still must not: the failure is banked, not published"
    );

    banked.used("lose_it");
    assert_eq!(
        banked.task_state("report_back", QuestTaskSlot::End),
        TaskState::Failed,
        "switching the task on has to publish what it banked"
    );
    assert_eq!(
        banked.state("report_back"),
        QuestState::Failed,
        "and that is what carries the quest past ReadyToFail"
    );
}

// the predicates

/// **`passed` — не `completed`, и ни то ни другое — состояние `Passed`.** Три квеста доходят до
/// трёх терминальных состояний, про каждое сигналом спрашиваются пять триггеров — меряется, какие
/// триггеры граф РЕАЛЬНО стреляет, не что вернёт помощник:
///
/// | outcome | `completed` | `passed` | `failed` | `started` | `not_started` |
/// |---|---|---|---|---|---|
/// | `Completed` | ✓ | ✓ | — | ✓ | — |
/// | `Failed` | — | ✓ | ✓ | ✓ | — |
/// | `Passed` | — | ✓ | ✓ | ✓ | — |
/// | never touched | — | — | — | — | ✓ |
#[test]
fn passed_is_not_completed_on_any_of_the_three_outcomes() {
    let mut campaign = Campaign::new(&[(
        "test.act",
        // `won` closes normally; `lost` is failed after being handed out; `bypassed` loses its
        // start_task and closes without ever having been handed out.
        "quest won = task : talk(a); holder : h; .
         quest lost = task : stub; holder : h; .
         quest bypassed = start_task : stub; task : stub; holder : h; .
         quest untouched = start_task : stub; task : stub; holder : h; .
         strigger fail_lost = on_use(fail_lost) : qsend(lost,quest_task_failed).
         strigger fail_bypassed = on_use(fail_bypassed) :
             qsend(bypassed,quest_start_task_failed).
         trigger p_won_completed = completed(won) & on_use(ask) : wait(1);
         trigger p_won_passed = passed(won) & on_use(ask) : wait(1);
         trigger p_won_failed = failed(won) & on_use(ask) : wait(1);
         trigger p_won_started = started(won) & on_use(ask) : wait(1);
         trigger p_won_notstarted = not_started(won) & on_use(ask) : wait(1);
         trigger p_lost_completed = completed(lost) & on_use(ask) : wait(1);
         trigger p_lost_passed = passed(lost) & on_use(ask) : wait(1);
         trigger p_lost_failed = failed(lost) & on_use(ask) : wait(1);
         trigger p_bypassed_completed = completed(bypassed) & on_use(ask) : wait(1);
         trigger p_bypassed_passed = passed(bypassed) & on_use(ask) : wait(1);
         trigger p_bypassed_failed = failed(bypassed) & on_use(ask) : wait(1);
         trigger p_untouched_passed = passed(untouched) & on_use(ask) : wait(1);
         trigger p_untouched_notstarted = not_started(untouched) & on_use(ask) : wait(1);
         trigger p_missing_notstarted = not_started(no_such_quest) & on_use(ask) : wait(1);",
    )]);

    campaign.talk("a");
    campaign.used("fail_lost");
    campaign.used("fail_bypassed");

    assert_eq!(campaign.state("won"), QuestState::Completed);
    assert_eq!(campaign.state("lost"), QuestState::Failed);
    assert_eq!(campaign.state("bypassed"), QuestState::Passed);
    assert_eq!(campaign.state("untouched"), QuestState::NotStarted);

    let before = campaign.fired_names().len();
    campaign.used("ask");
    let mut asked: Vec<&str> = campaign.fired_names()[before..]
        .iter()
        .map(String::as_str)
        .filter(|name| name.starts_with("p_"))
        .collect();
    asked.sort_unstable();

    assert_eq!(
        asked,
        [
            "p_bypassed_failed",
            "p_bypassed_passed",
            "p_lost_failed",
            "p_lost_passed",
            "p_missing_notstarted",
            "p_untouched_notstarted",
            "p_won_completed",
            "p_won_passed",
            "p_won_started",
        ],
        "the five predicates over four outcomes"
    );
}

// how much of the shipped campaign is actually carried

/// What the port really drives, counted off the shipped campaign rather than claimed. `kill(X)` is
/// not inert: its argument is a named victim and the task is driven by signals (kill → Completed,
/// dead → Failed). [`TaskKind::Eliminate`] stays inert (its arguments are faction and map and its
/// TaskDatabase signals are not wired); `bring` is inert for another reason: the port has no
/// carryable items to hang it on.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_shipped_campaign_task_coverage_is_what_the_report_claims() {
    let directory = acts_dir();
    if !directory.is_dir() {
        panic!("KDR act corpus unavailable ({})", directory.display());
    }
    let mut builder = RegistryBuilder::new();
    for path in shipped_corpus::shipped_files(&directory, "act") {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default()
            .to_owned();
        builder.add_file(name, parse(&std::fs::read(&path).expect("read act")));
    }
    let registry = builder.build();

    let count = |wanted: fn(&TaskKind) -> bool| {
        registry
            .task_nodes()
            .iter()
            // Объекты, построенные УСЛОВИЯМИ (`completed/notcompleted(...)`),
            // — не поля `task :`: у них другой владелец (их строит и включает само
            // условие), и исторические числа покрытия полей их не считают.
            .filter(|node| !node.condition_owned())
            .filter(|node| wanted(&node.kind))
            .count()
    };

    // Carried by a real event: 229 leaves plus the 2 lists over them, out of 266 objects.
    assert_eq!(count(|kind| matches!(kind, TaskKind::Talk { .. })), 181);
    assert_eq!(count(|kind| matches!(kind, TaskKind::Dead { .. })), 48);
    assert_eq!(count(|kind| matches!(kind, TaskKind::List(_))), 2);

    // Inert, on purpose, and this is the whole of it.
    assert_eq!(
        count(|kind| matches!(kind, TaskKind::Bring { .. })),
        28,
        "understood, but the port has no carried items to hang it on"
    );
    assert_eq!(count(|kind| matches!(kind, TaskKind::Stub)), 6);
    assert_eq!(
        count(|kind| matches!(kind, TaskKind::Kill { .. })),
        1,
        "the one live `task : kill(<victim>)`, in quest syndicate_1"
    );

    // Not a typo. The four real `task : eliminate(...)` fields are all in `beyker.act`, and that
    // whole file is one `/* … */` block — one of the 35 dead Power of Law leftovers.
    assert_eq!(count(|kind| matches!(kind, TaskKind::Eliminate { .. })), 0);
    assert_eq!(
        count(|kind| matches!(kind, TaskKind::Unmapped { .. })),
        0,
        "`talk2`/`bring2`/`alive` never occur in a task field of a live file"
    );
    assert_eq!(
        count(|kind| matches!(kind, TaskKind::Missing(_))),
        0,
        "no quest names a task nobody declared"
    );
    let quest_owned = registry
        .task_nodes()
        .iter()
        .filter(|node| !node.condition_owned())
        .count();
    assert_eq!(
        quest_owned, 266,
        "поля `task :` без объектов-условий TD-Q05a"
    );
    // Условия тоже строят объекты (15 живых eliminate-выражений и прочие) —
    // их счёт отдельный и только растёт над 266.
    assert!(
        registry
            .task_nodes()
            .iter()
            .filter(|node| node.condition_owned())
            .count()
            >= 15,
        "живые eliminate/notcompleted-условия кампании строят настоящие объекты задач"
    );
}

// Один сигнал — обход подписчиков в ОБРАТНОМ порядке подписки

/// Синтетическая пара файлов — сценарий Мору на минимуме: `0_sys.act` разбирается РАНЬШЕ
/// `a_samlee.act` (та же сортировка, что ставит `__sys.act` перед `_samlee.act`), поэтому
/// `add_moru` подписан на `on_talk(moru)` первым. {ДИЗ} `sub_5CF650` + `sub_5CE9A0`: новый равный
/// ключ встаёт в дерево ПЕРЕД lower_bound ⇒ обход `sub_5CF170` идёт в обратном порядке подписки.
#[test]
fn on_one_talk_the_earlier_subscribed_quest_completes_last() {
    let mut campaign = Campaign::new(&[
        (
            "0_sys.act",
            "quest add_moru =\n\
             \ttask : talk(moru);\n\
             \tholder : moru;\n\
             \ton success : say(moru,join_line) & add_hero(moru);\n\
             .\n",
        ),
        (
            "a_samlee.act",
            "quest rescue =\n\
             \tstart_task : talk(moru);\n\
             \ttask : stub;\n\
             \tholder : moru;\n\
             \ton start : say(moru,son_line);\n\
             .\n",
        ),
    ]);
    let mark = campaign.mark();
    campaign.talk("moru");

    let acts = campaign.acts_since(mark);
    let son = acts
        .iter()
        .position(|line| *line == "say(moru,son_line)")
        .unwrap_or_else(|| panic!("`on start` не прозвучал: {acts:?}"));
    let join = acts
        .iter()
        .position(|line| *line == "say(moru,join_line)")
        .unwrap_or_else(|| panic!("`on success` не прозвучал: {acts:?}"));
    assert!(
        son < join,
        "реплика «спасите сына» (подписана позже) обязана играть раньше \
         «add_hero» (подписана первым): {acts:?}"
    );
}

/// {ПСК sub_5CF170} обход шины — снимок подписчиков, потом ПРОХОДЫ: проход зовёт подписчиков,
/// чей байт «включён» (`elem+12`, его пишет слот 11 `TalkTask`, `sub_6282F0`) поднят В НАЧАЛЕ
/// прохода; остальные ждут следующего прохода, где флаг читается заново. Следующий квест цепочки
/// (`depends_on: passed(prev)`, `start_task: talk(npc)`) подписан позже и в проходе 1 выключен;
/// сдача предыдущего включает его, и проход 2 зовёт его на тот же разговор.
#[test]
fn the_next_quest_of_a_chain_starts_in_the_conversation_that_hands_in_the_previous_one() {
    let mut campaign = Campaign::new(&[(
        "test.act",
        "quest first =
             task : talk(moru); start_task : talk(npc); end_task : talk(npc);
             holder : npc; on start : say(npc,first_start);
             on success : say(npc,first_success); .
         quest second =
             depends_on : passed(first);
             task : talk(motty); start_task : talk(npc);
             holder : npc; on start : say(npc,second_start); .",
    )]);
    campaign.talk("npc");
    assert_eq!(campaign.state("first"), QuestState::Started);
    campaign.talk("moru");
    assert_eq!(campaign.state("first"), QuestState::TaskDone);

    let mark = campaign.mark();
    campaign.talk("npc");
    assert_eq!(campaign.state("first"), QuestState::Completed);
    assert_eq!(
        campaign.acts_since(mark),
        ["say(npc,first_success)", "say(npc,second_start)"],
        "сдача и старт следующего квеста — в ОДНОМ разговоре, по порядку"
    );
    assert_eq!(campaign.state("second"), QuestState::Started);
}

/// {ПСК sub_5F5430 -> sub_627DA0} задача `talk(X)` подписана и на смерть X (узел `sub_628310`): у
/// квеста, выдавшего поручение, погиб держатель — `end_task: talk(holder)` проваливается, квест
/// идёт в `Failed`, и следующие квесты цепочки (`passed(..)`) открываются.
#[test]
fn the_death_of_the_holder_fails_a_quest_waiting_to_be_handed_in_to_him() {
    let mut campaign = Campaign::new(&[(
        "test.act",
        "quest job =
             task : talk(lil); start_task : talk(gill); end_task : talk(gill);
             holder : gill; on start : say(gill,job_start); .
         quest next = depends_on : passed(job); task : stub; start_task : talk(bob); .",
    )]);
    campaign.talk("gill");
    assert_eq!(campaign.state("job"), QuestState::Started);
    assert!(!campaign.enabled("next"));

    campaign.died("gill");
    assert_eq!(
        campaign.task_state("job", QuestTaskSlot::End),
        TaskState::NotCompleted,
        "выключенная end_task молчит: провал только запомнен"
    );
    // Цель решена — сдача открывается, и запомненный провал публикуется.
    campaign.talk("lil");
    assert_eq!(campaign.state("job"), QuestState::Failed);
    assert!(
        campaign.enabled("next"),
        "провалом закончился: passed(job) истинно"
    );
}

/// Цель `talk(X)` проваливается со смертью X (`sub_628310`): квест доходит до `ReadyToFail`,
/// сдача открыта, и разговор с держателем играет `on failure` (у `trade_doshi_5` — «Волк-2»).
#[test]
fn killing_the_person_to_talk_to_makes_the_hand_in_play_on_failure() {
    let mut campaign = Campaign::new(&[(
        "test.act",
        "quest advice =
             task : talk(troy); start_task : talk(doshi); end_task : talk(doshi);
             holder : doshi; on start : say(doshi,advice_start);
             on success : exp(1500); on failure : say(doshi,advice_failed) & exp(100); .",
    )]);
    campaign.talk("doshi");
    assert_eq!(campaign.state("advice"), QuestState::Started);

    campaign.died("troy");
    assert_eq!(campaign.state("advice"), QuestState::ReadyToFail);

    let mark = campaign.mark();
    campaign.talk("doshi");
    assert_eq!(campaign.state("advice"), QuestState::Failed);
    assert_eq!(
        campaign.acts_since(mark),
        ["say(doshi,advice_failed)", "exp(100)"]
    );
}

/// `{ДИЗ}` `talk2(X)` (узел 67 → `sub_621580` → `sub_627FD0` с `push 1`) не подписан на смерть X:
/// цель не проваливается, а `talk(X)` (флаг 0) — проваливается.
#[test]
fn talk2_does_not_fail_when_the_person_dies() {
    let mut campaign = Campaign::new(&[(
        "test.act",
        "quest one = task : talk(troy); start_task : talk(doshi); end_task : talk(doshi);
             holder : doshi; .
         quest two = task : talk2(troy); start_task : talk(gill); end_task : talk(gill);
             holder : gill; .",
    )]);
    campaign.talk("doshi");
    campaign.talk("gill");
    campaign.died("troy");
    assert_eq!(campaign.state("one"), QuestState::ReadyToFail);
    assert_eq!(
        campaign.state("two"),
        QuestState::Started,
        "talk2 смерти не слышит"
    );
}

/// `{ДИЗ}` `bring(item, X)` (ctor `sub_6284D0`, флаг 0) подписан на смерть X (`sub_628310`) и
/// проваливается, как `talk`; `bring2` (ctor `sub_628740`, `push 1` в `sub_61FF40`) — нет.
#[test]
fn bring_fails_when_the_recipient_dies_but_bring2_does_not() {
    let mut campaign = Campaign::new(&[(
        "test.act",
        "quest one = task : bring(k52_normal,troy); start_task : talk(doshi);
             end_task : talk(doshi); holder : doshi; .
         quest two = task : bring2(k52_normal,troy); start_task : talk(gill);
             end_task : talk(gill); holder : gill; .",
    )]);
    campaign.talk("doshi");
    campaign.talk("gill");
    campaign.died("troy");
    assert_eq!(campaign.state("one"), QuestState::ReadyToFail);
    assert_eq!(
        campaign.state("two"),
        QuestState::Started,
        "bring2 смерти не слышит"
    );
}

/// Тот же порядок на ШИПНУТЫХ файлах — сама пара Мору: `__sys.act` разбирается раньше
/// `_samlee.act`, и на первом разговоре `samlee___2a` стартует раньше, чем успех
/// `add_moru` ставит `add_hero` и реплику-remind.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_shipped_moru_talk_plays_the_son_line_before_the_join_offer() {
    let directory = acts_dir();
    if !directory.is_dir() {
        panic!("KDR act corpus unavailable ({})", directory.display());
    }
    let mut builder = RegistryBuilder::new();
    for name in ["__sys.act", "_samlee.act"] {
        let bytes = std::fs::read(directory.join(name)).expect("shipped act exists");
        builder.add_file(name, parse(&bytes));
    }
    let mut campaign = Campaign::around(builder.build());

    assert_eq!(campaign.state("add_moru"), QuestState::Started);
    assert_eq!(campaign.state("samlee___2a"), QuestState::NotStarted);

    let mark = campaign.mark();
    campaign.talk("moru");
    let acts = campaign.acts_since(mark);
    let son = acts
        .iter()
        .position(|line| *line == "say(moru,samlee___2a_start)")
        .unwrap_or_else(|| panic!("реплика о сыне не прозвучала: {acts:?}"));
    let join = acts
        .iter()
        .position(|line| *line == "say(moru,samlee___2a_remind)")
        .unwrap_or_else(|| panic!("реплика remind не прозвучала: {acts:?}"));
    assert!(
        son < join,
        "реплика `samlee___2a_start` обязана играть раньше `samlee___2a_remind`: {acts:?}"
    );
    assert_eq!(
        campaign.state("samlee___2a"),
        QuestState::Started,
        "квест о сыне стартовал этим разговором"
    );
    assert_eq!(
        campaign.state("add_moru"),
        QuestState::Completed,
        "квест вербовки закрылся тем же разговором"
    );
}
