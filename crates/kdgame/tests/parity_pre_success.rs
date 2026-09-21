//! ⭐ TD-Q02 (KDR-147): ожидание `on pre_success` привязано к КОНКРЕТНОМУ акту, а не к очереди.
//!
//! Контракт: `docs/audit/2026-09-12-top-down-parity.md` §4 TD-Q02. У оригинала `sub_625B20` ждёт
//! `isDone` СВОЕГО обёрнутого pre_success-акта, рекурсивно прокачивая планировщик (`for (s =
//! act->isFinished(); !s; …) sub_5C2750();`) — корутина на стеке. Порт (`drain_pre_success`)
//! раньше ждал ПОЛНОСТЬЮ пустую очередь: независимый долгий акт, вставший ЗА pre_success-актом
//! (здесь — `on start : wait(30)` квеста, поднятого `qsend`ом ИЗ pre_success-акта), отодвигал
//! вопрос выдачи «Вы желаете отдать предметы?» с ~2с до ~32с.
//!
//! ⚠️ Каждый тест водит НАСТОЯЩИЙ тракт выдачи: `PolRuntime::talk` (половина «нашёл» —
//! `sub_629260`), кадры [`PolRuntime::tick`] (drain pre_success — `sub_625B20`, вопрос —
//! `sub_629330`), ответ мира. Внутренние функции (`quest_pre_success`, `drain_pre_success`)
//! не зовутся: реестр повторяющихся ошибок, №9.
//!
//! Время — кадры кампании (`dt` = [`DT`] за кадр, часы [`ActQueue::time`]), не стенные часы.

use kdgame::logic::alignment::Relation;
use kdgame::logic::pol::quest::QuestState;
use kdgame::logic::pol::runtime::PolRuntime;
use kdgame::logic::pol::world::{MoveGait, MoveTarget, ScriptMove, ScriptWorld};

/// Секунды на кадр. 0.5 — как в `logic_pol_quest.rs`: `wait(2)` — четыре кадра,
/// `wait(30)` — шестьдесят.
const DT: f32 = 0.5;

/// Сколько кадров даём разговору доиграть до чистой очереди.
const SETTLE: usize = 12;

/// Мир-двойник: несёт предмет, отвечает «да», запоминает, КОГДА задан вопрос выдачи.
///
/// Всё вне тракта выдачи — как у [`kdgame::logic::pol::world::NoWorld`]: уровня нет, и любой
/// акт, спрашивающий уровень, получает исходное «не найдено».
#[derive(Debug, Default)]
struct ProbeWorld {
    carries: bool,
    /// Каждое открытие вопроса `qqs_want_give_item`: (item, who). Порядок = порядок вопросов.
    asks: Vec<(String, String)>,
    /// Что `ThingsTaker` изъял.
    taken: Vec<String>,
    /// ⭐ Волна 2: каждая показанная реплика `say(<кто>,<ключ>)` — окно открылось по-настоящему.
    shown: Vec<(String, String)>,
}

impl ScriptWorld for ProbeWorld {
    fn spawn_by_sys_id(&mut self, _sys_id: &str) -> usize {
        0
    }

    fn disappear(&mut self, _sys_id: &str) -> usize {
        0
    }

    fn destruct(&mut self, _name: &str) {}

    fn door(&mut self, _name: &str, _open: bool) -> f32 {
        0.0
    }

    fn squad_size(&self) -> usize {
        0
    }

    fn grant_experience(&mut self, _per_member: &[i32]) {}

    fn give(&mut self, _item: &str, _to: Option<&str>) {}

    fn give_money(&mut self, _amount: i32) {}

    fn set_alignment(&mut self, _a: &str, _b: &str, _relation: Relation) {}

    fn roster_set(&mut self, _sys_id: &str, _allowed: bool) {}

    fn squad_add(&mut self, _sys_id: &str) -> bool {
        false
    }

    fn squad_remove(&mut self, _sys_id: &str) -> bool {
        false
    }

    fn refresh_exit_mask(&mut self) {}

    fn request_level(&mut self, _destination: &str) {}

    fn play_movie(&mut self, _name: &str) {}

    fn end_game(&mut self, _win: bool) {}

    fn entity_position(&self, _sys_id: &str) -> Option<[f32; 3]> {
        None
    }

    fn object_position(&self, _name: &str) -> Option<[f32; 3]> {
        None
    }

    fn camera_move_to(&mut self, _point: [f32; 3], _seconds: f32) {}

    fn script_move(
        &mut self,
        _sys_id: &str,
        _target: MoveTarget<'_>,
        _gait: MoveGait,
    ) -> Option<ScriptMove> {
        None
    }

    fn script_move_running(&self, _body: usize) -> bool {
        false
    }

    fn script_move_finish(&mut self, _handle: ScriptMove) {}

    fn scene_gate_open(&self) -> bool {
        true
    }

    fn enter_scene_mode(&mut self) {}

    fn leave_scene_mode(&mut self) {}

    fn say_show(&mut self, who: &str, phrase_key: &str) -> bool {
        self.shown.push((who.to_owned(), phrase_key.to_owned()));
        true
    }

    fn say_window_open(&self) -> bool {
        false
    }

    fn say_finish(&mut self) {}

    fn squad_carries(&self, _item: &str) -> bool {
        self.carries
    }

    fn take_from_squad(&mut self, item: &str) -> bool {
        self.taken.push(item.to_owned());
        true
    }

    fn bring_ask(&mut self, item: &str, who: &str) -> bool {
        self.asks.push((item.to_owned(), who.to_owned()));
        true
    }

    fn bring_answer(&mut self) -> Option<bool> {
        Some(true)
    }
}

/// Один логический кадр тракта.
fn frame(rt: &mut PolRuntime, world: &mut ProbeWorld) {
    rt.tick(DT, world);
}

fn frames(rt: &mut PolRuntime, world: &mut ProbeWorld, count: usize) {
    for _ in 0..count {
        frame(rt, world);
    }
}

/// Крутить по кадру, пока вопрос выдачи не поднят; `None`, если за `cap` кадров не поднялся.
/// Возвращает номер кадра (с единицы) — вопрос задаётся ИЗ тика, так что это и есть мера времени.
fn frames_until_ask(rt: &mut PolRuntime, world: &mut ProbeWorld, cap: usize) -> Option<usize> {
    for step in 1..=cap {
        frame(rt, world);
        if !world.asks.is_empty() {
            return Some(step);
        }
    }
    None
}

fn quest_state(rt: &PolRuntime, name: &str) -> Option<QuestState> {
    rt.registry().quest_state(name)
}

/// ⭐ Живой пример: `bring(k52_normal, bartolomiu)` (форма `_mary.act`, перенос на talk-шов).
/// `on pre_success` ДОЛГИЙ на ~2с и несёт внутри себя `inc`+`qsend`, поднимающие второй квест,
/// чей `on start` — НЕЗАВИСИМЫЙ долгий акт `wait(30)`. Ровно так чужой акт встаёт в очередь
/// ЗА pre_success-актом (вложенные inc/qsend из pre_success — приёмка п.3). Гейт `depends_on`
/// у помощника обязателен: без него квест без start-задачи стартует при загрузке, и его
/// `wait(30)` попадает в очередь РАНЬШЕ pre_success-акта — а перед долгим актом ждут и порт,
/// и оригинал.
const Q02_CAMPAIGN: &str = "\
counter bring_started = 0.
counter long_gate = 0.
strigger hand_out = on_talk(bartolomiu) & bring_started = 0 : inc(bring_started).
quest bring_me =
\tdepends_on\t:\tbring_started = 1;
\ttask\t\t:\tbring(k52_normal,bartolomiu);
\tend_task\t:\ttalk(bartolomiu);
\tholder\t\t:\tbartolomiu;
\ton pre_success\t:\twait(2) & inc(long_gate) & qsend(long_waiter, quest_start_task_completed);
\ton success\t:\texp(100);
.
quest long_waiter =
\tdepends_on\t:\tlong_gate = 1;
\ton start\t:\twait(30);
.
";

/// Разговор 1: квест выдан (start-задача пуста => Completed), очередь опустела.
fn hand_out(rt: &mut PolRuntime, world: &mut ProbeWorld, quest: &str) {
    rt.talk("bartolomiu", &mut |_| false);
    frames(rt, world, SETTLE);
    assert_eq!(
        quest_state(rt, quest),
        Some(QuestState::Started),
        "разговор 1 обязан выдать квест"
    );
}

/// ⭐ **Главный тест TD-Q02.** Вопрос выдачи приходит, когда доиграл СВОЙ pre_success-акт
/// (`wait(2)`), и НЕ ждёт чужой `wait(30)`, вставший в очередь следом.
///
/// На старом порте (`drain_pre_success` ждал пустой очереди) вопрос отодвигался на ~60 кадров:
/// `pending` чистился только при `queue.is_empty()`. У оригинала такого требования нет —
/// `sub_625B20` спрашивает `isDone` у конкретного акта.
#[test]
fn the_give_question_waits_for_its_own_pre_success_act_not_for_the_queue() {
    let mut rt = PolRuntime::from_sources(vec![(
        "q02.act".to_owned(),
        Q02_CAMPAIGN.as_bytes().to_vec(),
    )]);
    let mut world = ProbeWorld::default();

    hand_out(&mut rt, &mut world, "bring_me");
    assert!(
        rt.queue().is_empty(),
        "к разговору 2 очередь обязана опустеть"
    );

    // Разговор 2: несём предмет — половина «нашёл» поднята, pre_success-акт ждёт.
    world.carries = true;
    rt.talk("bartolomiu", &mut |_| true);
    let asked_at = frames_until_ask(&mut rt, &mut world, 200)
        .expect("вопрос выдачи обязан подняться, пока играет даже чужой wait(30)");

    // wait(2) при dt = 0.5 — четыре кадра плюс кадры на старт акта и qsend; всё, что больше
    // ~6с, — уже чужой wait(30) в ожидании. Мера — кадры кампании, не стенные часы.
    assert!(
        asked_at <= 12,
        "вопрос пришёл на кадре {asked_at} (~{:.1}с) — выдача ждала ЧУЖОЙ wait(30), \
         а не свой wait(2) (TD-Q02)",
        asked_at as f32 * DT
    );
    // Вопрос задан, пока независимый акт ещё играет: очередь не пуста, часы не дошли до 30с.
    assert!(
        !rt.queue().is_empty() && rt.queue().time() < 30.0,
        "в момент вопроса чужой wait(30) обязан ещё стоять в очереди \
         (время сценария {:.1}с, актов {})",
        rt.queue().time(),
        rt.queue().len()
    );

    // Мир ответил «да» (стаб) — изъятие и завершение тем же разговором (KDR-104); `end_task :
    // talk(bartolomiu)` стоит в обходе ПОСЛЕ bring'а (подписка Start→End→Main, обратный
    // обход KDR-123) и доигрывается хвостом `sub_629330` после ответа —
    // публикует его включением от решённой главной — квест Completed БЕЗ повторного разговора.
    frames(&mut rt, &mut world, 8);
    assert_eq!(
        quest_state(&rt, "bring_me"),
        Some(QuestState::Completed),
        "«да» решает задачу и квест тем же разговором"
    );
    assert_eq!(world.taken, vec!["k52_normal".to_owned()], "изъят предмет");

    // Чужой акт обязан ДОиграть, ничего не уронив: ещё 30с сценарного времени.
    frames(&mut rt, &mut world, 70);
    assert!(rt.queue().is_empty(), "wait(30) обязан доиграть и уйти");
    assert_eq!(
        quest_state(&rt, "bring_me"),
        Some(QuestState::Completed),
        "доигрывание чужого акта не двигает решённый квест"
    );
}

/// ⭐ Приёмка п.2: обычный bring-флоу (без поля `on pre_success`) не сломался — вопрос приходит
/// сразу же, в первых кадрах после разговора: ждать нечего, и это не должно зависеть ни от
/// какой очереди.
#[test]
fn a_bring_without_pre_success_field_asks_right_away() {
    const PLAIN: &str = "\
counter bring_started = 0.
strigger hand_out = on_talk(bartolomiu) & bring_started = 0 : inc(bring_started).
quest bring_plain =
\tdepends_on\t:\tbring_started = 1;
\ttask\t\t:\tbring(k52_normal,bartolomiu);
\tend_task\t:\ttalk(bartolomiu);
\tholder\t\t:\tbartolomiu;
\ton success\t:\texp(100);
.
";
    let mut rt = PolRuntime::from_sources(vec![("q02b.act".to_owned(), PLAIN.as_bytes().to_vec())]);
    let mut world = ProbeWorld::default();

    hand_out(&mut rt, &mut world, "bring_plain");

    world.carries = true;
    rt.talk("bartolomiu", &mut |_| true);
    let asked_at = frames_until_ask(&mut rt, &mut world, 8)
        .expect("без pre_success вопрос приходит в первых кадрах разговора");
    assert!(
        asked_at <= 4,
        "ждать нечего: вопрос обязан прийти немедленно, а не на кадре {asked_at}"
    );

    frames(&mut rt, &mut world, 8);
    assert_eq!(
        quest_state(&rt, "bring_plain"),
        Some(QuestState::Completed),
        "«да» решает задачу и `end_task` тем же разговором (end — в хвосте обхода)"
    );
}

/// ⭐ Приёмка п.3, негативная половина: вложенный `qsend` из pre_success-акта не теряется —
/// подня им квест обязан остаться `Started` (его `on start` при этом играет).
#[test]
fn qsend_nested_in_pre_success_still_reaches_its_quest() {
    let mut rt = PolRuntime::from_sources(vec![(
        "q02.act".to_owned(),
        Q02_CAMPAIGN.as_bytes().to_vec(),
    )]);
    let mut world = ProbeWorld::default();

    hand_out(&mut rt, &mut world, "bring_me");
    assert_eq!(
        quest_state(&rt, "long_waiter"),
        Some(QuestState::NotStarted),
        "второй квест ещё не поднят"
    );

    world.carries = true;
    rt.talk("bartolomiu", &mut |_| true);
    frames_until_ask(&mut rt, &mut world, 200).expect("вопрос выдачи обязан подняться");
    assert_eq!(
        quest_state(&rt, "long_waiter"),
        // Квест без task-полей (все слоты Completed) машина проводит до Completed за один
        // recalc — важно здесь то, что он ДВИНУЛСЯ, то есть вложенные inc/qsend из
        // pre_success-акта дошли до реестра, а его on start уже в очереди.
        Some(QuestState::Completed),
        "qsend из pre_success-акта обязан поднять long_waiter (NotStarted -> … -> Completed)"
    );

    frames(&mut rt, &mut world, 70);
    assert!(
        rt.queue().is_empty(),
        "поднятый qsend'ом wait(30) обязан доиграть"
    );
    assert_eq!(
        quest_state(&rt, "bring_me"),
        Some(QuestState::Completed),
        "выдача при этом завершается как обычно — тем же разговором"
    );
}

// =====================================================================================
// ⭐ KDR-136/137-хвост, волна 2 (живой прогон 21.09): выдача «формой Б» —
// `start_task : talk(holder)` + `on start` (живые samlee___1/2/3/9, bartolomiu_2-5).
// start_task решается ХВОСТОМ приостановленного bring-обхода
// ([`PolRuntime::talk`]'s `settle_bring_claims` → `bring_resume_walk`), и его хук обязан
// стоять в очереди уже к возврату talk() — иначе гейты возврата (`sub_5C2060`, болтовня)
// читают пустую очередь: прилавок открывается этим же кликом, реплика приезжает кадром
// позже ПОВЕРХ него, а болтовня глотает say-акт целиком.
//
// Порядок объявлений — как в живых данных: talker ПЕРЕД bring_me. Обход сигнала идёт в
// обратном порядке подписки (KDR-123), паркуется на bring-заявке bring_me, и talker'ов
// start_task достаётся хвосту обхода.
// =====================================================================================

const FORM_B_CAMPAIGN: &str = "\
counter bring_started = 0.
strigger hand_out = on_talk(bartolomiu) & bring_started = 0 : inc(bring_started).
quest talker =
\tdepends_on\t:\tbring_started = 1;
\ttask\t\t:\ttalk(moru);
\tstart_task\t:\ttalk(bartolomiu);
\tholder\t\t:\tbartolomiu;
\ton start\t:\tsay(bartolomiu,talker_start);
.
quest bring_me =
\tdepends_on\t:\tbring_started = 1;
\ttask\t\t:\tbring(k52_normal,bartolomiu);
\tend_task\t:\ttalk(bartolomiu);
\tholder\t\t:\tbartolomiu;
\ton success\t:\texp(100);
.
";

/// ⭐ **Главный тест волны 2.** Разговор «предмета нет»: хвост обхода решает start_task
/// формы Б, и `on start` (say) встаёт в очередь ДО возврата `talk` — `script_holds_the_game`
/// истинен СРАЗУ после возврата (≙ `sub_5C2060` видит акты хвоста обхода), болтовне отказано,
/// и следующий кадр показывает реплику.
#[test]
fn the_talk_return_sees_the_form_b_handout_acts_of_the_suspended_walk_tail() {
    let mut rt = PolRuntime::from_sources(vec![(
        "form_b.act".to_owned(),
        FORM_B_CAMPAIGN.as_bytes().to_vec(),
    )]);
    let mut world = ProbeWorld::default();

    // Разговор 1: выдача bring_me (start-задачи нет => Started), talker включён, но ждёт.
    rt.talk("bartolomiu", &mut |_| false);
    frames(&mut rt, &mut world, SETTLE);
    assert_eq!(
        quest_state(&rt, "bring_me"),
        Some(QuestState::Started),
        "разговор 1 обязан выдать bring-квест"
    );
    assert_eq!(
        quest_state(&rt, "talker"),
        Some(QuestState::NotStarted),
        "форма Б включена, но start_task ещё не решён: выдача — ВТОРОЙ разговор"
    );

    // Разговор 2 — выдача формы Б: bring-заявка снята («предмета нет»), хвост обхода
    // завершает start_task, хук `on start` обязан УЖЕ стоять в очереди.
    let chatter_allowed = rt.talk("bartolomiu", &mut |_| false);
    assert!(
        rt.script_holds_the_game(),
        "акты `on start` хвоста обхода обязаны стоять в очереди к возврату talk \
         (sub_5C2060): иначе гейты возврата видят пустую очередь"
    );
    assert!(
        !chatter_allowed,
        "болтовня молчит, когда скрипт завёл реплику выдачи (sub_5D04B0)"
    );
    assert_eq!(
        quest_state(&rt, "talker"),
        Some(QuestState::Started),
        "start_task решён хвостом обхода — квест запущен тем же разговором"
    );
    assert!(
        world.shown.is_empty(),
        "реплика ещё не показана: она в очереди, а не сыграна мимо гейтов"
    );

    // Следующий кадр: реплика `on start` показывается — один раз, тем актом из очереди.
    frames(&mut rt, &mut world, SETTLE);
    assert_eq!(
        world.shown,
        vec![("bartolomiu".to_owned(), "talker_start".to_owned())],
        "реплика выдачи обязана показаться следующим кадром"
    );
    assert_eq!(
        quest_state(&rt, "bring_me"),
        Some(QuestState::Started),
        "выдача формы Б bring-квест не задевает"
    );
}
