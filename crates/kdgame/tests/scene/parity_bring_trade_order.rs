//! Тракт: вопрос `sub_629330` модален ВНУТРИ обхода `on_talk`, шаг 2 `sub_572110` (`sub_5C2060`)
//! видит его исход; реплика `on success` играется до прилавка (владелец: вопрос → «да» → реплика →
//! торговля). Synthetic campaign on the REAL `china_town`; NOT an original capture. Helpers adapted
//! from crates/kdgame/tests/logic_trade_screen.rs and parity_bring_isolation.rs.
use crate::common::{corpus_available, game_dir};
use kdgame::data::Assets;
use kdgame::level::scene::GameScene;
use kdgame::logic::pol::quest::QuestState;
use kdgame::logic::pol::runtime::{self, PolRuntime};
use skin_ui::audio::SilentPlayer;
use skin_ui::scene::{GpuScene, SceneCtx, UiElementState, UiEvent};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use std::rc::Rc;
use std::time::Duration;
use winit::keyboard::KeyCode;

/// Живая структура сдачи из `_samlee.act`: `samlee___0` (500 кредитов) — с `end_task :
/// talk(samlee)` и полным `on success` (реплика приёмки, стирание записи, награда), стартовый
/// `strigger` с `(camfocus | wait(2))`/`addrec`/`reset`, remind-триггер на счётчике `on_start_turn`
/// — и параллельный `samlee_notebook` (второй bring на том же получателе, с `on pre_success`),
/// выданный тем же триггером (`inc(samlee_notebook_started)`). Объявлена В ФАЙЛЕ ПЕРЕД
/// `samlee_notebook`: обход `on_talk` паркуется на первой незавершённой bring в ОБРАТНОМ порядке
/// подписки, поэтому `start_task` формы Б доигрывается хвостом приостановленного обхода
/// (`bring_resume_walk` через `settle_bring_claims`) — как в живой кампании. «Форма Б» — живая
/// форма `samlee___1` того же файла: `task` на другом получателе + `start_task : talk(samlee)` +
/// `on start` с репликой и `addrec`, выдана `passed(samlee___0)` после сдачи денег.
const SAMLEE_LIVE_CAMPAIGN: &str = "\
counter samlee___0_started;
counter samlee_notebook_started;
counter samlee___remind_counter;
counter follow_up_cnt;
trigger inc_samlee_remind = context(china_town) & on_start_turn : inc(samlee___remind_counter);
strigger samlee___0_start_trigger = on_talk(samlee) : (camfocus(samlee) | wait(2)) & say(samlee,samlee___0_start) & addrec(samlee___0q,samlee___0_header,samlee___0_entry) & inc(samlee___0_started) & reset(samlee___remind_counter) & inc(samlee_notebook_started).
trigger samlee___0_remind_trigger = on_talk(samlee) & samlee___0_started = 1 & samlee___remind_counter > 5 : say(samlee,samlee___0_remind) & reset(samlee___remind_counter).
quest samlee___0 =
\tdepends_on\t:\tsamlee___0_started = 1;
\ttask\t\t:\tbring(money500,samlee);
\tend_task\t:\ttalk(samlee);
\tholder\t\t:\tsamlee;
\ton success\t:\tsay(samlee,samlee___0_success) & eraserec(samlee___0q) & inc(samlee___0_started) & exp(100) & give(mac15c_normal) & give(add_04_normal) & give(standart_medikit);
.
quest follow_up =
\tdepends_on\t:\tpassed(samlee___0);
\ttask\t\t:\ttalk(doshi);
\tstart_task\t:\ttalk(samlee);
\tholder\t\t:\tsamlee;
\ton start\t:\t(camfocus(samlee) | wait(2)) & say(samlee,follow_up_start) & addrec(follow_up_h,follow_up_t,follow_up_e) & inc(follow_up_cnt);
.
quest samlee_notebook =
\tdepends_on\t:\tsamlee_notebook_started = 1;
\ttask\t\t:\tbring(notebook,samlee);
\tend_task\t:\ttalk(samlee);
\tholder\t\t:\tsamlee;
\ton pre_success\t:\tsay(samlee,samlee_notebook_start);
\ton success\t:\texp(1500);
.
";

/// Кампания, у которой bring-задача ВЫКЛЮЧЕНА всегда (форма `samlee___5a` из того же файла:
/// `bring(money1500,samlee)`, выдать её нечем): `depends_on` не выполняется — квест не выдан,
/// задача выключена (не решена), а кошелёк ≥ суммы.
const SAMLEE_QUEUED_CAMPAIGN: &str = "\
counter q_started = 0.
quest samlee___5a_queued =
\tdepends_on\t:\tq_started = 2;
\ttask\t\t:\tbring(money1500,samlee);
\tend_task\t:\ttalk(samlee);
\tholder\t\t:\tsamlee;
.
";

/// Реальный `china_town` (три торговца, среди них `samlee`) с подставленной кампанией.
fn level(source: &str) -> Option<GameScene> {
    let base = game_dir();
    if !corpus_available(&base) {
        panic!("required corpus unavailable");
    }
    runtime::reset();
    runtime::install(PolRuntime::from_sources(vec![(
        "samlee.act".to_owned(),
        source.as_bytes().to_vec(),
    )]));
    let assets = Rc::new(Assets::new(base));
    let options = kdgame::level::scene::DebugOptions {
        possess_any: true,
        sandbox: true,
        ..kdgame::level::scene::DebugOptions::default()
    };
    GameScene::load_debug(
        assets,
        "china_town",
        &options,
        &kdgame::core::config::SystemConfig::default(),
    )
    .ok()
}

fn quest_state(name: &str) -> Option<QuestState> {
    runtime::peek(|campaign| campaign.registry().quest_state(name)).flatten()
}

/// Ближайшее к торговцу ходячее тело — кем игрок и пошёл бы к прилавку
/// (приём `logic_trade_screen::nearest_walker`).
fn nearest_walker(scene: &GameScene, trader: usize) -> Option<usize> {
    let centre = scene.body(trader).position;
    scene
        .bodies()
        .filter(|(index, body)| {
            *index != trader
                && body.section == kdgame::logic::spawn::Section::People
                && body.movement.is_some()
        })
        .min_by(|a, b| {
            let da: f32 = (0..3)
                .map(|axis| (a.1.position[axis] - centre[axis]).powi(2))
                .sum();
            let db: f32 = (0..3)
                .map(|axis| (b.1.position[axis] - centre[axis]).powi(2))
                .sum();
            da.total_cmp(&db).then(a.0.cmp(&b.0))
        })
        .map(|(index, _)| index)
}

/// Настоящий кадр уровня: очередь, применение эффектов, выдачи.
fn frames(scene: &mut GameScene, count: usize) {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    for _ in 0..count {
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
            present: None,
        };
        scene.tick(Duration::from_millis(50), &mut ctx);
    }
}

/// Дать скрипту доиграть: реплики закрываются, очередь опустевает (приём trade-теста).
fn settle_script(scene: &mut GameScene) {
    for _ in 0..2000 {
        if !scene.script_leads_the_game() {
            return;
        }
        scene.debug_dismiss_line();
        scene.debug_pump_campaign(Duration::from_millis(50));
    }
}

/// Нажать клавишу настоящим событием ввода.
fn press(scene: &mut GameScene, code: KeyCode) {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    scene.on_event(
        UiEvent::Key {
            code,
            state: UiElementState::Pressed,
            repeat: false,
        },
        &mut ctx,
    );
}

/// Сам порядок — наблюдаемая последовательность событий разговора. Кадры крутятся по одному;
/// каждое НОВОЕ состояние пишется в ленту один раз.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Event {
    /// Вопрос «Вы желаете отдать предметы?» поднялся.
    Question,
    /// Окно реплики открылось.
    SayOpen,
    /// Окно реплики закрылось.
    SayClosed,
    /// Экран торговли открылся.
    TradeOpen,
}

/// Один разговор вплотную: клик настоящим путём, затем покадровая лента событий. Вопрос
/// отвечается «да» настоящей клавишей; реплики закрываются настоящей `Space` — но только когда
/// вопроса нет (вопрос — отдельное модальное окно, реплика его не подменяет).
fn talk_recording(scene: &mut GameScene, trader: usize, budget: usize) -> Vec<Event> {
    assert!(scene.debug_use_body(trader), "подход обязан начаться");
    let mut events = Vec::new();
    let mut question_seen = false;
    let mut answered = false;
    let mut say_open = false;
    let mut trade_seen = false;
    for _ in 0..budget {
        // Прилавок открывается СИНХРОННО в завершении подхода (finish_use_approach), вопрос и
        // реплики — кадрами позже (pump): их порядок внутри кадра различаем.
        scene.debug_advance_movement(Duration::from_millis(50));
        if !trade_seen && scene.current_screen() == Some("TradeScreen") {
            trade_seen = true;
            events.push(Event::TradeOpen);
        }
        scene.debug_pump_campaign(Duration::from_millis(50));
        let pending = scene.debug_bring_question_pending();
        let line_open = scene.debug_say_line().is_some();
        if !question_seen && pending {
            question_seen = true;
            events.push(Event::Question);
        }
        if line_open && !say_open {
            say_open = true;
            events.push(Event::SayOpen);
        } else if !line_open && say_open {
            say_open = false;
            events.push(Event::SayClosed);
        }
        if !trade_seen && scene.current_screen() == Some("TradeScreen") {
            trade_seen = true;
            events.push(Event::TradeOpen);
        }
        if pending && !answered {
            press(scene, KeyCode::KeyY);
            answered = true;
        } else if line_open && !pending {
            press(scene, KeyCode::Space);
        }
        if trade_seen && !pending && !line_open && !scene.script_leads_the_game() {
            break;
        }
    }
    events
}

/// Сценарий выдачи «формой Б» на живой структуре. Возвращает ленты РАЗГОВОРА-ВЫДАЧИ и СЛЕДУЮЩЕГО
/// разговора: у выдачи реплика `on start` обязана играть ДО всякого прилавка, прилавок — только
/// следующим кликом (у торговца очередь из хвоста обхода держит гейт `sub_5C2060` этого же клика).
/// Сценарий: выдача samlee___0 → сдача 500 кредитов (квест закрыт, `passed(samlee___0)` включил
/// follow_up, тот же разговор его выдаёт). Лента `handout` — РАЗГОВОР СДАЧИ целиком.
fn form_b_handout_scenario() -> Option<(Vec<Event>, Vec<Event>)> {
    let mut scene = level(SAMLEE_LIVE_CAMPAIGN)?;
    let Some(trader) = scene
        .bodies()
        .find(|(_, body)| body.sys_name == "samlee")
        .map(|(index, _)| index)
    else {
        panic!("china_town обязан сажать samlee");
    };
    let Some(walker) = nearest_walker(&scene, trader) else {
        panic!("ходячее тело рядом с samlee обязано быть");
    };
    assert!(scene.debug_select(walker), "-possess-any ведёт всех");
    assert!(
        scene.debug_teleport_body(walker, 5010),
        "5010 — свободный гекс двора samlee на закреплённом зерне"
    );

    // Разговор 1: выдача samlee___0 + samlee_notebook (реплика старта; прилавок -- п.27 --
    // тем же кликом после реплики, закрываем руками перед сдачей).
    settle_script(&mut scene);
    let _handout = talk_recording(&mut scene, trader, 400);
    settle_script(&mut scene);
    if scene.current_screen() == Some("TradeScreen") {
        press(&mut scene, KeyCode::Escape);
        frames(&mut scene, 2);
    }
    assert_eq!(quest_state("samlee___0"), Some(QuestState::Started));

    // Кошелёк — к моменту сдачи (приём главного теста выше).
    scene.debug_set_money(500);

    // Разговор 2: сдача — «да» закрывает samlee___0 тем же разговором, `passed` включает
    // и выдаёт follow_up (start_task : talk(samlee) — вторым проходом обхода шины).
    let delivery = talk_recording(&mut scene, trader, 600);
    frames(&mut scene, 8);
    assert_eq!(
        quest_state("samlee___0"),
        Some(QuestState::Completed),
        "сдача обязана закрыть samlee___0 тем же разговором"
    );
    assert!(
        delivery.contains(&Event::Question),
        "санитария сценария: вопрос выдачи обязан подняться: {delivery:?}"
    );
    settle_script(&mut scene);
    // {ПСК sub_5CF170} обход шины идёт проходами: `start_task : talk(samlee)` следующего квеста
    // выключен в первом проходе, сдача его включает, и второй проход зовёт его на тот же
    // разговор — следующая реплика играет сразу за репликой сдачи, прилавок после обеих.
    assert_eq!(
        quest_state("follow_up"),
        Some(QuestState::Started),
        "сдача включила follow_up, и тот же разговор решил его start_task"
    );
    assert_eq!(
        runtime::peek(|campaign| campaign.counter("follow_up_cnt")).flatten(),
        Some(1),
        "хвост `on start` (inc) обязан доиграть — реплика не проглочена, тело акта цело"
    );

    // Прилавок сдачи закрыт РУКАМИ (Esc, приём parity_trade_instances).
    press(&mut scene, KeyCode::Escape);
    frames(&mut scene, 2);
    let handout = delivery;

    // Разговор 4: прилавок — только СЛЕДУЮЩИМ кликом.
    let next = talk_recording(&mut scene, trader, 400);
    settle_script(&mut scene);
    Some((handout, next))
}

/// /баг27: разговор НЕ поднимает вопрос «Вы желаете отдать предметы?» по МЁРТВОЙ
/// bring-задаче. Заявка паркуется на позиции обхода независимо от enabled, но вопрос
/// гейтится открывающим гейтом `sub_629330` (`байт 24 == 0 || dword 16 != 0 → выйти молча`)
/// НА МОМЕНТ ВОПРОСА: квест не выдан (задача выключена) — разговора-выдачи нет, и кошелёк
/// ≥ суммы вопроса не поднимает; окно не остаётся висеть.
#[test]
fn a_disabled_bring_quest_does_not_raise_the_give_question() {
    let Some(mut scene) = level(SAMLEE_QUEUED_CAMPAIGN) else {
        return;
    };
    let Some(trader) = scene
        .bodies()
        .find(|(_, body)| body.sys_name == "samlee")
        .map(|(index, _)| index)
    else {
        panic!("china_town обязан сажать samlee");
    };
    let Some(walker) = nearest_walker(&scene, trader) else {
        panic!("ходячее тело рядом с samlee обязано быть");
    };
    assert!(scene.debug_select(walker), "-possess-any ведёт всех");
    assert!(
        scene.debug_teleport_body(walker, 5010),
        "5010 — свободный гекс двора samlee на закреплённом зерне"
    );

    // Кошелёк ≥ суммы ДО разговора: при мёртвой задаче деньгами вопрос не оправдать.
    scene.debug_set_money(1500);
    settle_script(&mut scene);

    let talk = talk_recording(&mut scene, trader, 400);
    settle_script(&mut scene);
    assert_eq!(
        quest_state("samlee___5a_queued"),
        Some(QuestState::NotStarted),
        "квест не выдан и разговором не выдаётся"
    );
    assert!(
        !talk.contains(&Event::Question),
        "выключенная bring-задача молча пропускается обходом — вопроса нет: {talk:?}"
    );
    assert!(
        !scene.debug_bring_question_pending(),
        "окно вопроса не остаётся висеть после разговора"
    );
    assert_eq!(scene.debug_money(), 1500, "деньги у игрока");
}

/// Живая структура `_samlee.act`: сдача 500 кредитов Сам-Ли — «вопрос „отдать?“ → „да“ → реплика
/// `on success` → закрытие реплики → прилавок» ОДНИМ разговором, как у владельца в оригинале.
/// **Реплика приёмки при ПОВТОРНОМ разговоре** (живой симптом 21.09): `end_task : talk(samlee)`
/// ходил в обходе раньше bring'а и был выключен — завершение отбрасывалось, квест висел в
/// `TaskDone` до следующего разговора; после подписки Start→End→Main (`quest.rs`) end_task ходит
/// ПОСЛЕ bring'а и доигрывается хвостом `sub_629330` после ответа — `samlee___0` завершается тем же
/// разговором.
#[test]
fn the_delivery_talk_plays_question_then_phrase_then_the_trade_screen() {
    let Some(mut scene) = level(SAMLEE_LIVE_CAMPAIGN) else {
        return;
    };
    let Some(trader) = scene
        .bodies()
        .find(|(_, body)| body.sys_name == "samlee")
        .map(|(index, _)| index)
    else {
        panic!("china_town обязан сажать samlee");
    };
    // Двор samlee — шипнутая геометрия: свободный гекс, из которого прилавок достижим волной.
    let Some(walker) = nearest_walker(&scene, trader) else {
        panic!("ходячее тело рядом с samlee обязано быть");
    };
    assert!(scene.debug_select(walker), "-possess-any ведёт всех");
    assert!(
        scene.debug_teleport_body(walker, 5010),
        "5010 — свободный гекс двора samlee на закреплённом зерне"
    );

    // -- разговор 1: выдача квеста с репликой; прилавок — тем же кликом, ПОСЛЕ реплики ---------
    // У оригинала реплика модальна (вложенный цикл SayAct), к гейту
    // `sub_5C2060` очередь УЖЕ пуста — прилавок открывается тем же кликом после фразы.
    settle_script(&mut scene);
    let handout = talk_recording(&mut scene, trader, 400);
    settle_script(&mut scene);
    assert_eq!(quest_state("samlee___0"), Some(QuestState::Started));
    assert_eq!(
        quest_state("samlee_notebook"),
        Some(QuestState::Started),
        "стартовый триггер выдаёт ОБОИХ: и денежный квест, и блокнот — второй bring на \
         том же получателе, живая структура _samlee.act"
    );
    if let Some(trade) = handout.iter().position(|event| *event == Event::TradeOpen) {
        let last_phrase_closed = handout
            .iter()
            .rposition(|event| *event == Event::SayClosed)
            .expect("прилавок после реплики -- реплика в ленте обязана быть");
        assert!(
            last_phrase_closed < trade,
            "реплика выдачи доигрывает ДО прилавка (п.27): {handout:?}"
        );
    }

    // Без этого лента сдачи видит TradeOpen первым кадром -- ещё ДО своего вопроса.
    if scene.current_screen() == Some("TradeScreen") {
        press(&mut scene, KeyCode::Escape);
        assert_eq!(scene.current_screen(), None, "прилавок выдачи закрыт Esc");
        frames(&mut scene, 2);
    }

    // Кошелёк отряда — переносимые деньги набора money500 (скан Finder: сумма <= наличных).
    // Задаётся ПОСЛЕ выдачи: у сдающего игрока деньги уже есть к моменту СДАЧИ.
    scene.debug_set_money(500);

    // -- разговор 2: сдача 500 кредитов --------------------------------------------------------
    let delivery = talk_recording(&mut scene, trader, 600);
    eprintln!("AUDIT_ORDER handout={handout:?} delivery={delivery:?}");
    frames(&mut scene, 8);
    assert_eq!(
        quest_state("samlee___0"),
        Some(QuestState::Completed),
        "«да» решает и главную задачу, и `end_task : talk(samlee)` ТЕМ ЖЕ разговором: \
         реплика приёмки и прилавок — без повторного разговора"
    );
    assert_eq!(
        quest_state("samlee_notebook"),
        Some(QuestState::Started),
        "блокнотный квест сдачей денег не задевается (своя заявка живёт)"
    );
    assert!(
        !scene.debug_bring_question_pending(),
        "разговор доигран: вопрос закрыт"
    );

    // Инварианты порядка по ленте СДАЧИ: вопрос → реплика → прилавок, без наложений.
    assert!(
        delivery.contains(&Event::Question),
        "вопрос «Вы желаете отдать предметы?» обязан подняться: {delivery:?}"
    );
    let question = delivery
        .iter()
        .position(|e| *e == Event::Question)
        .expect("вопрос есть");
    let trade = delivery.iter().position(|e| *e == Event::TradeOpen);
    assert!(
        trade.is_none_or(|trade| question < trade),
        "прилавок не открывается раньше вопроса: {delivery:?}"
    );
    // Реплика приёмки играется между «да» и прилавком и закрыта ДО открытия торговли.
    let mut trade_open = false;
    let mut phrase_opened_at: Option<usize> = None;
    for (index, event) in delivery.iter().enumerate() {
        match event {
            Event::TradeOpen => {
                assert!(!trade_open, "прилавок открылся дважды: {delivery:?}");
                trade_open = true;
            }
            Event::SayOpen => {
                assert!(
                    !trade_open,
                    "реплика играется ПОВЕРХ открытого прилавка — владелец: фраза до \
                     торговли: {delivery:?}"
                );
                assert!(
                    index > question,
                    "реплика приёмки не может выйти раньше вопроса: {delivery:?}"
                );
                phrase_opened_at = Some(index);
            }
            Event::SayClosed => {
                assert!(
                    phrase_opened_at.take().is_some(),
                    "закрытие реплики без открытия: {delivery:?}"
                );
            }
            Event::Question => {}
        }
    }
    assert!(
        phrase_opened_at.is_none() || !trade_open,
        "реплика осталась открытой к концу: {delivery:?}"
    );
    assert!(
        delivery.contains(&Event::SayOpen),
        "реплика `on success` («рад, что принёс») обязана заиграть в разговоре сдачи: \
         {delivery:?}"
    );
    assert_eq!(
        scene.debug_trade_partner(),
        Some(trader),
        "прилавок открыт на том, с кем говорили"
    );
    assert_eq!(scene.debug_money(), 0, "500 кредитов изъяты Taker'ом");

    // /баг27, нога «сдан»: квест доведён до Completed — следующий разговор вопроса
    // больше не поднимает (решённая задача молча пропускается обходом, `dword 16 != 0`),
    // а блокнотная заявка своего вопроса по-прежнему не оправдывает.
    let after = talk_recording(&mut scene, trader, 400);
    settle_script(&mut scene);
    assert_eq!(quest_state("samlee___0"), Some(QuestState::Completed));
    assert_eq!(quest_state("samlee_notebook"), Some(QuestState::Started));
    assert!(
        !after.contains(&Event::Question),
        "сданный квест вопроса не поднимает: {after:?}"
    );
    assert!(
        !scene.debug_bring_question_pending(),
        "окно вопроса не остаётся висеть"
    );
}

/// У оригинала реплика модальна (вложенный цикл SayAct), к гейту прилавка `sub_5C2060` очередь уже
/// пуста — торговля открывается тем же действием.
#[test]
fn the_form_b_handout_plays_its_line_before_any_trade_screen() {
    let Some((handout, next)) = form_b_handout_scenario() else {
        return;
    };
    if let Some(trade) = handout.iter().position(|event| *event == Event::TradeOpen) {
        let say_open = handout
            .iter()
            .position(|event| *event == Event::SayOpen)
            .expect("реплика `on start` обязана показаться в разговоре-выдаче");
        let last_phrase_closed = handout
            .iter()
            .rposition(|event| *event == Event::SayClosed)
            .expect("прилавок после реплики -- реплика в ленте обязана быть");
        assert!(
            say_open < last_phrase_closed && last_phrase_closed < trade,
            "реплика выдачи открывается и доигрывает ДО прилавка (п.27): {handout:?}"
        );
    } else {
        assert!(
            handout.contains(&Event::SayOpen),
            "реплика `on start` обязана показаться в разговоре-выдаче: {handout:?}"
        );
    }
    assert!(
        next.contains(&Event::TradeOpen),
        "прилавок открывается и следующим разговором (торговец без невысказанных реплик): \
         {next:?}"
    );
}

/// И второе лицо того же дефекта: реплика `on start` НЕ проглатывается болтовней.
#[test]
fn the_form_b_handout_line_is_not_swallowed_by_the_chatter() {
    let Some((handout, _next)) = form_b_handout_scenario() else {
        return;
    };
    let say_open = handout
        .iter()
        .position(|event| *event == Event::SayOpen)
        .expect("реплика `on start` обязана показаться в разговоре-выдаче");
    assert_eq!(
        handout
            .iter()
            .filter(|event| **event == Event::SayOpen)
            .count(),
        2,
        "ровно два окна: реплика сдачи и реплика выдачи следующего квеста — болтовня молчит, \
         когда скрипт говорит: {handout:?}"
    );
    assert!(
        handout
            .iter()
            .position(|event| *event == Event::TradeOpen)
            .is_none_or(|trade| say_open < trade),
        "реплика открывается ДО всякого прилавка: {handout:?}"
    );
    assert!(
        handout.contains(&Event::SayClosed),
        "показанная реплика закрыта игроком — акт доиграл, а не отказал: {handout:?}"
    );
}

/// Живая структура, но remind срабатывает на КАЖДЫЙ разговор (счётчик ходов в тесте не накрутить):
/// в одном разговоре встают и вопрос сдачи, и реплика-напоминание.
fn remind_every_talk() -> String {
    SAMLEE_LIVE_CAMPAIGN.replace(" & samlee___remind_counter > 5", "")
}

/// Подвести игрока к samlee, отыграть выдачу квеста и закрыть прилавок; вернуть сцену и торговца.
fn scene_after_handout(source: &str) -> Option<(GameScene, usize)> {
    let mut scene = level(source)?;
    let trader = scene
        .bodies()
        .find(|(_, body)| body.sys_name == "samlee")
        .map(|(index, _)| index)
        .expect("china_town обязан сажать samlee");
    let walker = nearest_walker(&scene, trader).expect("ходячее тело рядом с samlee");
    assert!(scene.debug_select(walker));
    assert!(scene.debug_teleport_body(walker, 5010));
    settle_script(&mut scene);
    let _ = talk_recording(&mut scene, trader, 400);
    settle_script(&mut scene);
    if scene.current_screen() == Some("TradeScreen") {
        press(&mut scene, KeyCode::Escape);
        frames(&mut scene, 2);
    }
    assert_eq!(quest_state("samlee___0"), Some(QuestState::Started));
    Some((scene, trader))
}

/// Вопрос «отдать?» и реплика-напоминание одного разговора: вопрос модален и идёт ПЕРВЫМ, реплика
/// не открывается поверх него, «да» закрывает вопрос и отдаёт деньги, реплика играет после.
#[test]
fn the_give_question_is_not_covered_by_the_remind_line_and_yes_closes_it() {
    let Some((mut scene, trader)) = scene_after_handout(&remind_every_talk()) else {
        return;
    };
    scene.debug_set_money(500);
    assert!(scene.debug_use_body(trader));
    let (mut asked, mut answered, mut line_after_answer) = (false, false, false);
    for _ in 0..600 {
        scene.debug_advance_movement(Duration::from_millis(50));
        scene.debug_pump_campaign(Duration::from_millis(50));
        let pending = scene.debug_bring_question_pending();
        let line = scene.debug_say_line().is_some();
        assert!(!(pending && line), "два модальных окна друг на друге");
        asked |= pending;
        if pending && !answered {
            press(&mut scene, KeyCode::KeyY);
            answered = true;
        } else if line {
            line_after_answer |= answered;
            press(&mut scene, KeyCode::Space);
        }
        if answered && !pending && !line && !scene.script_leads_the_game() {
            break;
        }
    }
    assert!(asked, "денег хватает -- вопрос обязан подняться");
    assert!(
        !scene.debug_bring_question_pending(),
        "«да» обязано закрыть окно"
    );
    assert!(
        line_after_answer,
        "реплика-напоминание играет после вопроса"
    );
    assert_eq!(quest_state("samlee___0"), Some(QuestState::Completed));
}

/// «Нет» закрывает вопрос, задача остаётся.
#[test]
fn no_closes_the_give_question_and_keeps_the_task() {
    let Some((mut scene, trader)) = scene_after_handout(&remind_every_talk()) else {
        return;
    };
    scene.debug_set_money(500);
    assert!(scene.debug_use_body(trader));
    let mut answered = false;
    for _ in 0..600 {
        scene.debug_advance_movement(Duration::from_millis(50));
        scene.debug_pump_campaign(Duration::from_millis(50));
        let pending = scene.debug_bring_question_pending();
        let line = scene.debug_say_line().is_some();
        if pending && !answered {
            press(&mut scene, KeyCode::KeyN);
            answered = true;
        } else if line {
            press(&mut scene, KeyCode::Space);
        }
        if answered && !pending && !line && !scene.script_leads_the_game() {
            break;
        }
    }
    assert!(answered);
    assert!(!scene.debug_bring_question_pending());
    assert_eq!(quest_state("samlee___0"), Some(QuestState::Started));
}

/// Денег не хватает: вопроса нет, только реплика-напоминание.
#[test]
fn without_enough_money_only_the_remind_line_plays() {
    let Some((mut scene, trader)) = scene_after_handout(&remind_every_talk()) else {
        return;
    };
    scene.debug_set_money(499);
    assert!(scene.debug_use_body(trader));
    let mut line_seen = false;
    for _ in 0..600 {
        scene.debug_advance_movement(Duration::from_millis(50));
        scene.debug_pump_campaign(Duration::from_millis(50));
        assert!(
            !scene.debug_bring_question_pending(),
            "вопроса быть не должно"
        );
        if scene.debug_say_line().is_some() {
            line_seen = true;
            press(&mut scene, KeyCode::Space);
        }
    }
    assert!(line_seen);
}
