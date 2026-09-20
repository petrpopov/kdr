//! TD (KDR-136, баг26): порядок «фраза ↔ вопрос „отдать?“ ↔ прилавок» у торговца с bring-квестом.
//! Снято с владельческой цепочки «клик → фраза → скип → торговля» (живой прогон 17.09) и тракта
//! `docs/audit/recon-bring-tract.md` §3: вопрос `sub_629330` модален ВНУТРИ обхода `on_talk`,
//! поэтому шаг 2 `sub_572110` (`sub_5C2060`) видит его исход в очереди актов. Synthetic campaign
//! shaped like `samlee___0` on the REAL `china_town`; NOT an original capture. `end_task` нет —
//! `on success` встаёт в очередь ТЕМ ЖЕ разговором, как это выглядело в живом прогоне владельца.
//! Helpers adapted from crates/kdgame/tests/logic_trade_screen.rs and parity_bring_isolation.rs.
use kdgame::level::scene::GameScene;
use kdgame::logic::pol::quest::QuestState;
use kdgame::logic::pol::runtime::{self, PolRuntime};
use kdgame::shell::Assets;
use skin_ui::audio::SilentPlayer;
use skin_ui::scene::{GpuScene, SceneCtx, UiElementState, UiEvent};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;
use winit::keyboard::KeyCode;

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster"))
}

fn corpus_available(base: &Path) -> bool {
    base.join("Data_unpacked/kdr_scripts/Scripts/acts/__sys.act")
        .is_file()
}

/// Кампания формы `samlee___0` (`_samlee.act`): выдача с репликой, `bring(money500,samlee)`,
/// `on success` с репликой «рад, что принёс».
const SAMLEE_CAMPAIGN: &str = "\
counter q_started = 0.
strigger hand_out = on_talk(samlee) & q_started = 0 : (camfocus(samlee) | wait(2)) & say(samlee,q_start) & inc(q_started).
quest bring_money =
\tdepends_on\t:\tq_started = 1;
\ttask\t\t:\tbring(money500,samlee);
\tholder\t\t:\tsamlee;
\ton success\t:\tsay(samlee,q_success) & exp(100);
.
";

/// Кампания, у которой bring-задача ВЫКЛЮЧЕНА всегда: `q_started` ни разу не инкрементируется,
/// `depends_on` не выполняется — квест не выдан, задача выключена (не решена), а кошелёк ≥ суммы.
const SAMLEE_QUEUED_CAMPAIGN: &str = "\
counter q_started = 0.
quest bring_money_queued =
\tdepends_on\t:\tq_started = 2;
\ttask\t\t:\tbring(money1500,samlee);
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

/// ⭐ Сам порядок — наблюдаемая последовательность событий разговора. Кадры крутятся по одному;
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

/// ⭐ KDR-137/баг27: разговор НЕ поднимает вопрос «Вы желаете отдать предметы?» по МЁРТВОЙ
/// bring-задаче. Заявка паркуется на позиции обхода независимо от enabled (KDR-104), но вопрос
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
        quest_state("bring_money_queued"),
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

/// ⭐ KDR-136/баг26: разговор с торговцем, несущим долг квеста, отыгрывается в порядке
/// «вопрос „отдать?“ → ответ „да“ → реплика успеха → закрытие реплики → прилавок». Прилавок не
/// открывается раньше вопроса и не висит ПОД репликой: у оригинала вопрос блокирует обход
/// `on_talk` изнутри, а шаг 2 `sub_572110` выходит по непустой очереди `sub_5C2060`.
#[test]
fn the_delivery_talk_plays_question_then_phrase_then_the_trade_screen() {
    let Some(mut scene) = level(SAMLEE_CAMPAIGN) else {
        return;
    };
    let Some(trader) = scene
        .bodies()
        .find(|(_, body)| body.sys_name == "samlee")
        .map(|(index, _)| index)
    else {
        panic!("china_town обязан сажать samlee");
    };
    // Двор samlee — шипнутая геометрия (разведка 2026-09-04, hex 5010): свободный гекс, из
    // которого прилавок достижим волной.
    let Some(walker) = nearest_walker(&scene, trader) else {
        panic!("ходячее тело рядом с samlee обязано быть");
    };
    assert!(scene.debug_select(walker), "-possess-any ведёт всех");
    assert!(
        scene.debug_teleport_body(walker, 5010),
        "5010 — свободный гекс двора samlee на закреплённом зерне"
    );

    // -- разговор 1: выдача квеста с репликой; прилавка в этот клик НЕТ -----------------------
    settle_script(&mut scene);
    let handout = talk_recording(&mut scene, trader, 400);
    settle_script(&mut scene);
    assert_eq!(quest_state("bring_money"), Some(QuestState::Started));
    assert!(
        !handout.contains(&Event::TradeOpen),
        "реплика выдачи держит очередь — прилавок в этот клик не открывается \
         (sub_5C2060, шаг 2 sub_572110): {handout:?}"
    );

    // Кошелёк отряда — переносимые деньги набора money500 (скан Finder: сумма <= наличных).
    // Задаётся ПОСЛЕ выдачи: у сдающего игрока деньги уже есть к моменту СДАЧИ.
    scene.debug_set_money(500);

    // -- разговор 2: сдача 500 кредитов --------------------------------------------------------
    let delivery = talk_recording(&mut scene, trader, 600);
    eprintln!("AUDIT_ORDER handout={handout:?} delivery={delivery:?}");
    frames(&mut scene, 8);
    assert_eq!(
        quest_state("bring_money"),
        Some(QuestState::Completed),
        "«да» на вопрос выдачи решает задачу и закрывает квест тем же разговором"
    );
    assert!(
        !scene.debug_bring_question_pending(),
        "разговор доигран: вопрос закрыт"
    );

    // Инварианты порядка по ОБЕИМ лентам.
    let all: Vec<Event> = handout
        .iter()
        .copied()
        .chain(delivery.iter().copied())
        .collect();
    assert!(
        all.contains(&Event::Question),
        "вопрос «Вы желаете отдать предметы?» обязан подняться: {all:?}"
    );
    let question = all
        .iter()
        .position(|e| *e == Event::Question)
        .expect("вопрос есть");
    let trade = all.iter().position(|e| *e == Event::TradeOpen);
    assert!(
        trade.is_none_or(|trade| question < trade),
        "прилавок не открывается раньше вопроса: {all:?}"
    );
    // Реплика никогда не показывается ПОВЕРХ прилавка — она играется до него и закрыта.
    let mut trade_open = false;
    let mut phrase_opened_at: Option<usize> = None;
    for (index, event) in all.iter().enumerate() {
        match event {
            Event::TradeOpen => {
                assert!(!trade_open, "прилавок открылся дважды: {all:?}");
                trade_open = true;
            }
            Event::SayOpen => {
                assert!(
                    !trade_open,
                    "реплика играется ПОВЕРХ открытого прилавка — владелец: фраза до торговли: \
                     {all:?}"
                );
                phrase_opened_at = Some(index);
            }
            Event::SayClosed => {
                assert!(
                    phrase_opened_at.take().is_some(),
                    "закрытие реплики без открытия: {all:?}"
                );
            }
            Event::Question => {}
        }
    }
    assert!(
        phrase_opened_at.is_none() || !trade_open,
        "реплика осталась открытой к концу: {all:?}"
    );
    assert_eq!(
        scene.debug_trade_partner(),
        Some(trader),
        "прилавок открыт на том, с кем говорили"
    );
    assert_eq!(scene.debug_money(), 0, "500 кредитов изъяты Taker'ом");

    // ⭐ KDR-137/баг27, нога «сдан»: квест доведён до Completed — следующий разговор вопроса
    // больше не поднимает (решённая задача молча пропускается обходом, `dword 16 != 0`).
    let after = talk_recording(&mut scene, trader, 400);
    settle_script(&mut scene);
    assert_eq!(quest_state("bring_money"), Some(QuestState::Completed));
    assert!(
        !after.contains(&Event::Question),
        "сданный квест вопроса не поднимает: {after:?}"
    );
    assert!(
        !scene.debug_bring_question_pending(),
        "окно вопроса не остаётся висеть"
    );
}
