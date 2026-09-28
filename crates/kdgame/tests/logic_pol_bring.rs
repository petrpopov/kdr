//! ⭐ KDR-10 / N5: квест «принеси предмет» — приёмка НА НАСТОЯЩЕЙ КАРТЕ, событиями.
//!
//! Разведка: `docs/audit/recon-bring-tract.md`. Живой пример из данных — `quest crazy_mary_1`
//! (`_mary.act`, клуб `club_out`): `task : bring(k52_normal,mary); end_task : talk(mary)` —
//! форма здесь та же, а предмет взят из `weapons.txt` (`k52`): все 28 предметов живых
//! `task : bring(...)` — строки `item_sets.txt`, которых в пяти таблицах предметов порта нет,
//! и раздача такого предмета — долг C4 (`act_world.rs`, сцена `give`).
//!
//! ⚠️ Ни один тест здесь не зовёт `task_bring_taken` напрямую: каждый ставит настоящую кампанию,
//! грузит настоящий уровень, водит бойца настоящим подходом (`debug_use_body` — тот же путь, что
//! у клика) и отвечает на вопрос выдачи настоящей клавишей `Y`/`N`. Реестр повторяющихся ошибок,
//! №9: тест, зовущий внутреннюю функцию, покрывает формулу, а не путь к ней.
//!
//! Что здесь сторожится:
//!
//! * разговор с получателем выдаёт квест, второй разговор с предметом в отряде поднимает вопрос
//!   «Вы желаете отдать предметы?» (`qqs_want_give_item`, живая строка `str_res.txt`);
//! * «да»: предмет уходит из инвентаря отряда, квест доходит до `Completed` ТЕМ ЖЕ разговором
//!   (у оригинала вопрос блокирует обход подписчиков сигнала изнутри — `end_task` завершается в
//!   том же импульсе), `on success` играет;
//! * «нет»: предмет остаётся, квест стоит;
//! * без предмета вопроса не бывает вовсе (порт-решение из §5 разведки).

use kdgame::level::scene::GameScene;
use kdgame::logic::death::Group;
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

/// Уровень `h_house` с подставленной кампанией и `-possess-any`. `None`, когда файлов игры нет.
fn level(source: &str) -> Option<GameScene> {
    let base = game_dir();
    if !corpus_available(&base) {
        return None;
    }
    runtime::reset();
    runtime::install(PolRuntime::from_sources(vec![(
        "n5.act".to_owned(),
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
        "h_house",
        &options,
        &kdgame::core::config::SystemConfig::default(),
    )
    .ok()
}

/// Тело с этим `sys_name` и ближайшее к нему тело игрока — пара «кто к кому идёт».
fn pair(scene: &GameScene, target_sys: &str) -> Option<(usize, usize)> {
    let target = scene
        .bodies()
        .find(|(_, body)| body.sys_name == target_sys)
        .map(|(number, _)| number)?;
    let target_hex = scene.body(target).hex;
    let walker = scene
        .bodies()
        .filter(|(index, body)| {
            *index != target
                && body.section == kdgame::logic::spawn::Section::People
                && !body.is_gone()
        })
        .min_by_key(|(_, body)| body.hex.abs_diff(target_hex))
        .map(|(index, _)| index)?;
    Some((walker, target))
}

/// Довести подход до конца, крутя И движение, И кампанию: вопрос выдачи поднимается кадрами.
fn walk_and_pump(scene: &mut GameScene) {
    for _ in 0..4000 {
        scene.debug_advance_movement(Duration::from_millis(50));
        scene.debug_pump_campaign(Duration::from_millis(50));
        if !scene.is_moving() {
            break;
        }
    }
    for _ in 0..20 {
        scene.debug_pump_campaign(Duration::from_millis(50));
    }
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

fn quest_state(name: &str) -> Option<QuestState> {
    runtime::peek(|campaign| campaign.registry().quest_state(name)).flatten()
}

/// Сколько `name` в инвентарях отряда.
fn carried_count(scene: &GameScene, name: &str) -> usize {
    scene
        .bodies()
        .flat_map(|(_, body)| body.inventory.iter_items().map(|(_, thing)| thing))
        .filter(|thing| thing.sys_name() == Some(name))
        .count()
}

/// Суммарный опыт отряда.
fn squad_experience(scene: &GameScene) -> i32 {
    scene
        .bodies()
        .filter_map(|(_, body)| body.experience.map(|e| e.exp))
        .sum()
}

/// Закрыть случайную болтовню получателя, если та выпала: `rand()` общий с библиотекой
/// ([`GameScene::play_random_phrase`]'s own doc), поэтому реплика — жребий, а не данность.
fn dismiss_chatter(scene: &mut GameScene) {
    press(scene, KeyCode::Space);
    frames(scene, 2);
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

/// Один разговор с получателем: подход + прокачка.
fn talk_to(scene: &mut GameScene, target: usize) {
    assert!(scene.debug_use_body(target), "подход обязан начаться");
    walk_and_pump(scene);
}

/// Кампания живого примера (`crazy_mary_1` из `_mary.act`), перенос на `h_house`:
/// `bring(k52_normal, bartolomiu)`. Раздача предмета — тем же триггером, что выдаёт квест: в данных
/// герой добывает предмет отдельным путём, а суть тракта «второй разговор» не меняет.
/// ⭐ KDR-103: `give` зовётся именем НАБОРА `k52_normal` (`weapon (k52,standart_army_shell,10)`,
/// `item_sets.txt:34`) — все give-имена живых актов суть имена наборов, одиночного имени таблицы
/// оригинальный `give` не понимает ([ДИЗ 0x5C6E70 → 0x537C60: читатель один — item_sets.txt]).
const CAMPAIGN: &str = "\
counter bring_started = 0.
strigger hand_out = on_talk(bartolomiu) & bring_started = 0 : inc(bring_started) & give(k52_normal).
quest bring_me =
\tdepends_on\t:\tbring_started = 1;
\ttask\t\t:\tbring(k52_normal,bartolomiu);
\tend_task\t:\ttalk(bartolomiu);
\tholder\t\t:\tbartolomiu;
\ton success\t:\texp(1000);
.
";

/// Главный тест: «да» на вопрос выдачи закрывает квест ТЕМ ЖЕ разговором — `end_task` ходит в
/// обходе раньше bring'а (обратный порядок подписки, KDR-123), будучи выключенным БАНКУЕТ факт
/// в хвосте обхода `sub_629330` (подписка Start→End→Main, обратный обход KDR-123) и доигрывается
/// после ответа; включается решённой главной задачей и
/// решённой главной задачи; предмет уходит.
#[test]
fn a_yes_solves_the_objective_and_closes_the_quest_same_talk() {
    let Some(mut scene) = level(CAMPAIGN) else {
        return;
    };
    let Some((walker, target)) = pair(&scene, "bartolomiu") else {
        return;
    };
    assert!(scene.debug_select(walker), "-possess-any ведёт всех");
    let experience_before = squad_experience(&scene);

    // -- разговор 1: квест выдан, предмет в отряде -----------------------------------------
    talk_to(&mut scene, target);
    dismiss_chatter(&mut scene);
    frames(&mut scene, 4);
    assert_eq!(
        quest_state("bring_me"),
        Some(QuestState::Started),
        "выдача: `bring_started = 1` включил квест, `start_task` нет => Started"
    );
    assert_eq!(
        carried_count(&scene, "k52"),
        1,
        "`give(k52_normal)` триггера выдачи обязан был положить предмет в инвентарь"
    );

    // -- разговор 2: несём предмет, вопрос поднят, отвечаем «да» ---------------------------
    talk_to(&mut scene, target);
    dismiss_chatter(&mut scene);
    frames(&mut scene, 4);
    assert!(
        scene.debug_bring_question_pending(),
        "второй разговор с предметом обязан поднять «Вы желаете отдать предметы?»"
    );
    press(&mut scene, KeyCode::KeyY);

    // -- кадр с ответом: изъятие, завершение задачи --------------------------------------
    frames(&mut scene, 8);
    assert!(!scene.debug_bring_question_pending(), "ответ закрыл вопрос");
    assert_eq!(
        quest_state("bring_me"),
        Some(QuestState::Completed),
        "«да» решает и задачу, и квест тем же разговором: выключенный `end_task` \
         стоит в обходе ПОСЛЕ bring'а и завершается его хвостом после ответа \
         включением от решённой главной (`sub_624610`)"
    );

    // -- разговор 3: сдача уже сыграла -- повторный разговор ничего не меняет --------------
    talk_to(&mut scene, target);
    dismiss_chatter(&mut scene);
    frames(&mut scene, 8);
    assert_eq!(
        quest_state("bring_me"),
        Some(QuestState::Completed),
        "повторный разговор решённый квест не двигает"
    );

    // -- предмет ушёл из отряда, награда раздала ------------------------------------------
    frames(&mut scene, 8);
    assert_eq!(
        carried_count(&scene, "k52"),
        0,
        "`ThingsTaker` изымает экземпляр: `k52` в отряде остаться не должен"
    );
    assert!(
        squad_experience(&scene) > experience_before,
        "`on success : exp(1000)` обязан поднять суммарный опыт отряда"
    );
}

/// «Нет» на вопрос: предмет остаётся, квест не двигается.
#[test]
fn a_no_keeps_the_item_and_the_quest_open() {
    let Some(mut scene) = level(CAMPAIGN) else {
        return;
    };
    let Some((walker, target)) = pair(&scene, "bartolomiu") else {
        return;
    };
    assert!(scene.debug_select(walker));
    talk_to(&mut scene, target);
    dismiss_chatter(&mut scene);
    frames(&mut scene, 4);
    assert_eq!(carried_count(&scene, "k52"), 1);

    talk_to(&mut scene, target);
    dismiss_chatter(&mut scene);
    frames(&mut scene, 4);
    assert!(scene.debug_bring_question_pending());
    press(&mut scene, KeyCode::KeyN);
    frames(&mut scene, 8);

    assert!(
        !scene.debug_bring_question_pending(),
        "«нет» закрыло вопрос"
    );
    assert_eq!(
        quest_state("bring_me"),
        Some(QuestState::Started),
        "отказ не решает задачу"
    );
    assert_eq!(
        carried_count(&scene, "k52"),
        1,
        "отказ не трогает инвентарь"
    );
}

/// ⭐ KDR-99: вопрос «Вы желаете отдать предметы?» обязан быть ВИДИМ, пока ждёт ответ.
///
/// У оригинала форма `qqs_want_give_item` (`sub_550A90` внутри `sub_629330`) — модальное окно
/// поверх всего: игрок видит его, отвечает, и только потом игра идёт дальше. Порт держит вопрос
/// состоянием ([`GameScene::bring_question`]) и кормит его вводом ПЕРВЫМ
/// ([`Self::pump_bring_question`]) — но не раскладывал и не рисовал его: форма получалась
/// НЕВИДИМЫМ модальным окном, съедавшим Esc и клики. Живой регресс владельца 2026-09-06:
/// «повторный разговор с Троллем — окно не закрывается ни мышью, ни клавиатурой» — второе
/// разговорное окно открывается вместе с вопросом выдачи (задача `bring(money72,troll)`,
/// кошелёк ≥ 72), и всё нажатое уходит в невидимую форму.
///
/// Урок KDR-93: зелёное СОСТОЯНИЕ (`debug_bring_question_pending`) не значит «видно» — мерим
/// НАРИСОВАННЫЙ кадр: фон вопроса `MessageBox/ask.tga` обязан лежать в ключах картинки.
#[test]
fn the_give_question_is_drawn_while_it_waits_for_the_answer() {
    let Some(mut scene) = level(CAMPAIGN) else {
        return;
    };
    scene.debug_set_frame_size(1280, 720);
    let Some((walker, target)) = pair(&scene, "bartolomiu") else {
        return;
    };
    assert!(scene.debug_select(walker));

    // Разговор 1: квест выдан, предмет в отряде.
    talk_to(&mut scene, target);
    dismiss_chatter(&mut scene);
    frames(&mut scene, 4);
    assert_eq!(carried_count(&scene, "k52"), 1);

    // Разговор 2: вопрос поднят и ДОЛЖЕН быть в кадре.
    talk_to(&mut scene, target);
    dismiss_chatter(&mut scene);
    frames(&mut scene, 4);
    assert!(scene.debug_bring_question_pending());
    let keys = scene.debug_interface_picture_keys();
    assert!(
        keys.iter().any(|key| key.contains("MessageBox/ask")),
        "вопрос «отдать предметы?» поднят, но не нарисован: ввод ест невидимая форма \
         (регресс KDR-99); в кадре только {keys:?}"
    );
}

/// Без предмета вопроса не бывает вовсе (порт-решение, `docs/audit/recon-bring-tract.md` §5):
/// кампания без `give` -- разговор не поднимает вопрос и квест не двигает.
#[test]
fn without_the_item_there_is_no_question() {
    let source = "\
counter bring_started = 0.
strigger hand_out = on_talk(bartolomiu) & bring_started = 0 : inc(bring_started).
quest bring_me =
\tdepends_on\t:\tbring_started = 1;
\ttask\t\t:\tbring(k52_normal,bartolomiu);
\tend_task\t:\ttalk(bartolomiu);
\tholder\t\t:\tbartolomiu;
\ton success\t:\texp(1000);
.
";
    let Some(mut scene) = level(source) else {
        return;
    };
    let Some((walker, target)) = pair(&scene, "bartolomiu") else {
        return;
    };
    assert!(scene.debug_select(walker));
    talk_to(&mut scene, target);
    dismiss_chatter(&mut scene);
    frames(&mut scene, 4);
    assert_eq!(quest_state("bring_me"), Some(QuestState::Started));

    talk_to(&mut scene, target);
    dismiss_chatter(&mut scene);
    frames(&mut scene, 8);
    assert!(
        !scene.debug_bring_question_pending(),
        "отряд не несёт `k52` -- вопроса быть не должно"
    );
    assert_eq!(quest_state("bring_me"), Some(QuestState::Started));
}

/// Случай samlee: ДВА bring-квеста на одном получателе. Обход сигнала обязан каждый разговор
/// останавливаться на первой ЖИВОЙ bring-задаче: решённая (`sub_629330` возвращает молча) не
/// останавливает, а следующая живая -- останавливает и спрашивает. Регрессия: мёртвая первая
/// bring «пролетала» обход дальше и ПРИБИРАЛА вторую задачу как решённую -- квест закрывался без
/// предмета и раздавал `on success` (обнаружено ревьюа KDR-10, разговор 3).
#[test]
fn a_resolved_bring_does_not_sweep_the_next_one_done() {
    let source = "\
counter bring_c1 = 0.
counter bring_c2 = 0.
strigger t1 = on_talk(bartolomiu) & bring_c1 = 0 : inc(bring_c1) & give(k52_normal).
strigger t2 = on_talk(bartolomiu) & bring_c2 = 0 : inc(bring_c2).
quest q1 =
\tdepends_on\t:\tbring_c1 = 1;
\ttask\t\t:\tbring(k52_normal,bartolomiu);
\tend_task\t:\ttalk(bartolomiu);
\tholder\t\t:\tbartolomiu;
\ton success\t:\texp(100);
.
quest q2 =
\tdepends_on\t:\tbring_c2 = 1;
\ttask\t\t:\tbring(k16_normal,bartolomiu);
\tend_task\t:\ttalk(bartolomiu);
\tholder\t\t:\tbartolomiu;
\ton success\t:\texp(100);
.
";
    let Some(mut scene) = level(source) else {
        return;
    };
    let Some((walker, target)) = pair(&scene, "bartolomiu") else {
        return;
    };
    assert!(scene.debug_select(walker));

    // Разговор 1: оба квеста выданы.
    talk_to(&mut scene, target);
    dismiss_chatter(&mut scene);
    frames(&mut scene, 4);
    assert_eq!(quest_state("q1"), Some(QuestState::Started), "разговор 1");
    assert_eq!(quest_state("q2"), Some(QuestState::Started), "разговор 1");

    // Разговор 2: вопрос по `k52`, «да» -- задача q1 решена тем же разговором.
    talk_to(&mut scene, target);
    dismiss_chatter(&mut scene);
    frames(&mut scene, 4);
    assert!(
        scene.debug_bring_question_pending(),
        "разговор 2: вопрос по `k52` обязан подняться"
    );
    press(&mut scene, KeyCode::KeyY);
    frames(&mut scene, 8);
    assert_eq!(
        quest_state("q1"),
        Some(QuestState::Completed),
        "разговор 2: задача q1 и её `end_task` решены тем же разговором \
         end — в хвосте обхода), квест закрыт и заплатил здесь же"
    );

    // Разговор 3: `k16` у отряда НЕТ -- обход останавливается на живой bring `q2`, вопроса нет,
    // и q2 ОБЯЗАНА остаться открытой: её задача не решена.
    let experience_before = squad_experience(&scene);
    talk_to(&mut scene, target);
    dismiss_chatter(&mut scene);
    frames(&mut scene, 8);
    assert!(
        !scene.debug_bring_question_pending(),
        "разговор 3: `k16` не несём, вопроса быть не должно"
    );
    assert_eq!(
        quest_state("q2"),
        Some(QuestState::Started),
        "разговор 3: q2 не решена -- предмет не отдавали, \
         решённая q1 не должна была «пролететь» обход мимо неё"
    );
    // ...а q1, закрытая разговором 2 (заплата там же), разговор 3 не двигает: у незакрытого
    // q2 `on success` молчит, повторной выплаты нет.
    talk_to(&mut scene, target);
    dismiss_chatter(&mut scene);
    frames(&mut scene, 8);
    assert_eq!(quest_state("q1"), Some(QuestState::Completed), "q1 закрыта");
    assert_eq!(
        squad_experience(&scene),
        experience_before,
        "разговор 3 не платит никому: q1 заплатила разговором 2, у незакрытого q2 \
         `on success` молчит"
    );
}

// =====================================================================================
// ⭐ KDR-77: имя в bring() — имя НАБОРА item_sets.txt. Разведка:
// docs/superpowers/specs/2026-09-04-kdr77-bring-item-set-carry-and-take.md —
// money(N) — КОШЕЛЁК отряда (сравнение суммы, изъятие частичное, sub_628CB0/sub_628CE0),
// key(name) — ключ с ИМЕНЕМ-ИЗ-ВЫЗОВА (toshi_case ищет ключ `case`), вопрос гейтится
// флагом Finder-акта ([ДИЗ 0x6293e8]).
// =====================================================================================

/// Кампания живого квеста `samlee___0` (`_samlee.act:22`: `task : bring(money500,samlee)`,
/// перенос на `h_house`): выдача квеста тем же разговором кладёт в кошелёк 500 триггером
/// `money(500)` — настоящим актом кошелька (`sub_52C360`, порт — [`ScriptWorld::give_money`]).
const SAMLEE_MONEY: &str = "\
counter bring_started = 0.
strigger hand_out = on_talk(bartolomiu) & bring_started = 0 : inc(bring_started) & money(500).
quest bring_money =
\tdepends_on\t:\tbring_started = 1;
\ttask\t\t:\tbring(money500,bartolomiu);
\tend_task\t:\ttalk(bartolomiu);
\tholder\t\t:\tbartolomiu;
\ton success\t:\texp(100);
.
";

/// «Да» на вопрос сдаёт РОВНО сумму набора: кошелёк 600 -> 100; Completed — этим же
/// разговором (`end_task` доигрывается в хвосте обхода). Изъятие частичное
/// (`sub_628CE0: sub_52BCE0() - N`).
#[test]
fn bring_money500_says_yes_and_the_purse_loses_exactly_the_set_amount() {
    let Some(mut scene) = level(SAMLEE_MONEY) else {
        return;
    };
    let Some((walker, target)) = pair(&scene, "bartolomiu") else {
        return;
    };
    assert!(scene.debug_select(walker));

    // Разговор 1: квест выдан, кошелёк = 100 (старт) + 500 (триггер) = 600.
    talk_to(&mut scene, target);
    dismiss_chatter(&mut scene);
    frames(&mut scene, 4);
    assert_eq!(quest_state("bring_money"), Some(QuestState::Started));
    assert_eq!(scene.debug_money(), 600, "старт 100 + money(500) триггера");

    // Разговор 2: кошелёк >= суммы набора -- вопрос, «да».
    talk_to(&mut scene, target);
    dismiss_chatter(&mut scene);
    frames(&mut scene, 4);
    assert!(
        scene.debug_bring_question_pending(),
        "несём money500 (кошелёк 600 >= 500) -- вопрос обязан подняться"
    );
    press(&mut scene, KeyCode::KeyY);
    frames(&mut scene, 8);

    assert!(!scene.debug_bring_question_pending(), "ответ закрыл вопрос");
    assert_eq!(
        quest_state("bring_money"),
        Some(QuestState::Completed),
        "«да» решает задачу и `end_task` тем же разговором (end в хвосте обхода)"
    );
    assert_eq!(
        scene.debug_money(),
        100,
        "изъятие money-набора ЧАСТИЧНОЕ: с кошелька снята ровно сумма набора (500)"
    );

    talk_to(&mut scene, target);
    dismiss_chatter(&mut scene);
    frames(&mut scene, 8);
    assert_eq!(
        quest_state("bring_money"),
        Some(QuestState::Completed),
        "повторный разговор решённый квест не двигает"
    );
}

/// Кошелёк меньше суммы набора -- несчит: вопроса нет, квест стоит
/// (`sub_628CB0`: `ok = сумма <= наличные`, знаковое сравнение).
#[test]
fn bring_money_without_enough_in_the_purse_does_not_ask() {
    let source = "\
counter bring_started = 0.
strigger hand_out = on_talk(bartolomiu) & bring_started = 0 : inc(bring_started) & money(300).
quest bring_money =
\tdepends_on\t:\tbring_started = 1;
\ttask\t\t:\tbring(money500,bartolomiu);
\tend_task\t:\ttalk(bartolomiu);
\tholder\t\t:\tbartolomiu;
\ton success\t:\texp(100);
.
";
    let Some(mut scene) = level(source) else {
        return;
    };
    let Some((walker, target)) = pair(&scene, "bartolomiu") else {
        return;
    };
    assert!(scene.debug_select(walker));

    talk_to(&mut scene, target);
    dismiss_chatter(&mut scene);
    frames(&mut scene, 4);
    assert_eq!(quest_state("bring_money"), Some(QuestState::Started));
    assert_eq!(scene.debug_money(), 400, "старт 100 + money(300)");

    talk_to(&mut scene, target);
    dismiss_chatter(&mut scene);
    frames(&mut scene, 8);
    assert!(
        !scene.debug_bring_question_pending(),
        "400 < 500 -- Finder отвечает «не несём», вопроса быть не должно"
    );
    assert_eq!(quest_state("bring_money"), Some(QuestState::Started));
}

/// `bring(notebook,…)` при `item_sets.txt: notebook key(notebook)`: ключ в отряде -- вопрос,
/// «да» -- ключ уходит из инвентаря, квест закрывается. До KDR-77 этот путь не работал вовсе:
/// у ключей нет `sys_name`, и старый скан их не видел.
#[test]
fn bring_notebook_closes_when_the_squad_carries_the_key() {
    let source = "\
counter bring_started = 0.
strigger hand_out = on_talk(bartolomiu) & bring_started = 0 : inc(bring_started).
quest bring_notebook =
\tdepends_on\t:\tbring_started = 1;
\ttask\t\t:\tbring(notebook,bartolomiu);
\tend_task\t:\ttalk(bartolomiu);
\tholder\t\t:\tbartolomiu;
\ton success\t:\texp(100);
.
";
    let Some(mut scene) = level(source) else {
        return;
    };
    let Some((walker, target)) = pair(&scene, "bartolomiu") else {
        return;
    };
    assert!(scene.debug_select(walker));

    talk_to(&mut scene, target);
    dismiss_chatter(&mut scene);
    frames(&mut scene, 4);
    assert_eq!(quest_state("bring_notebook"), Some(QuestState::Started));
    assert_eq!(
        scene.debug_set_carried_count("notebook"),
        0,
        "ключ ещё не выдан"
    );

    // Выдача ключа швом `debug_give_set`: набор `notebook` = `key(notebook)`.
    assert!(
        scene.debug_give_set("notebook"),
        "набор notebook обязан выдать ключ"
    );
    assert_eq!(
        scene.debug_set_carried_count("notebook"),
        1,
        "ключ в отряде -- считчик sees key(notebook)"
    );

    talk_to(&mut scene, target);
    dismiss_chatter(&mut scene);
    frames(&mut scene, 4);
    assert!(
        scene.debug_bring_question_pending(),
        "несём ключ notebook -- вопрос обязан подняться"
    );
    press(&mut scene, KeyCode::KeyY);
    frames(&mut scene, 8);

    assert!(!scene.debug_bring_question_pending(), "ответ закрыл вопрос");
    assert_eq!(
        scene.debug_set_carried_count("notebook"),
        0,
        "ThingsTaker изымает ключ: в отряде его остаться не должно"
    );
    assert_eq!(
        quest_state("bring_notebook"),
        Some(QuestState::Completed),
        "«да» решает задачу и `end_task` тем же разговором (end в хвосте обхода)"
    );

    talk_to(&mut scene, target);
    dismiss_chatter(&mut scene);
    frames(&mut scene, 8);
    assert_eq!(
        quest_state("bring_notebook"),
        Some(QuestState::Completed),
        "ключ -- предмет: квест закрыт тем же разговором и остаётся закрытым"
    );
}

/// Имя ключа — из ВЫЗОВА скрипта, не из имени набора: [ДАН] `item_sets.txt:216`
/// `item_sets.txt:216`: `toshi_case` -> `key(case)`. Квест `bring(toshi_case,…)` обязан
/// закрыться ключом `case`.
#[test]
fn bring_toshi_case_matches_the_key_the_set_calls_case() {
    let source = "\
counter bring_started = 0.
strigger hand_out = on_talk(bartolomiu) & bring_started = 0 : inc(bring_started).
quest bring_case =
\tdepends_on\t:\tbring_started = 1;
\ttask\t\t:\tbring(toshi_case,bartolomiu);
\tend_task\t:\ttalk(bartolomiu);
\tholder\t\t:\tbartolomiu;
\ton success\t:\texp(100);
.
";
    let Some(mut scene) = level(source) else {
        return;
    };
    let Some((walker, target)) = pair(&scene, "bartolomiu") else {
        return;
    };
    assert!(scene.debug_select(walker));

    talk_to(&mut scene, target);
    dismiss_chatter(&mut scene);
    frames(&mut scene, 4);
    assert_eq!(quest_state("bring_case"), Some(QuestState::Started));

    // Набор toshi_case кладёт ключ `case` (это видно и счётчику набора).
    assert!(scene.debug_give_set("toshi_case"));
    assert_eq!(scene.debug_set_carried_count("toshi_case"), 1);

    talk_to(&mut scene, target);
    dismiss_chatter(&mut scene);
    frames(&mut scene, 4);
    assert!(
        scene.debug_bring_question_pending(),
        "ключ `case` (имя из вызова key(case)) обязан считаться носимым за toshi_case"
    );
    press(&mut scene, KeyCode::KeyY);
    frames(&mut scene, 8);
    assert_eq!(
        quest_state("bring_case"),
        Some(QuestState::Completed),
        "ключ `case` решает задачу и `end_task` тем же разговором"
    );

    talk_to(&mut scene, target);
    dismiss_chatter(&mut scene);
    frames(&mut scene, 8);
    assert_eq!(
        quest_state("bring_case"),
        Some(QuestState::Completed),
        "сдача уже сыграла: квест остаётся закрытым"
    );
}

/// ⭐ Живая проверка: настоящая кампания (все `Scripts/acts/*.act`) и настоящая карта
/// `club_out`, где стоит mary (`Scripts/Spawn/club_out.txt:37`). Настоящий квест
/// `crazy_mary_1 = bring(k52_normal,mary)` (`_mary.act`): «да» закрывает квест тем же
/// разговором (`end_task` доигрывается в хвосте обхода, Completed — без повторного
/// разговора), предмет-набор уходит, `on success` раздаёт 1000 опыта.
#[test]
fn live_mary_quest_closes_with_a_set_item_on_club_out() {
    let base = game_dir();
    if !corpus_available(&base) {
        return;
    }
    runtime::reset();
    let assets = Rc::new(Assets::new(base));
    // Настоящие .act-файлы игры, а не подставленный источник: квест crazy_mary_1 живёт
    // в _mary.act.
    runtime::install(PolRuntime::load(&assets));
    let options = kdgame::level::scene::DebugOptions {
        possess_any: true,
        sandbox: true,
        ..kdgame::level::scene::DebugOptions::default()
    };
    let Ok(mut scene) = GameScene::load_debug(
        assets,
        "club_out",
        &options,
        &kdgame::core::config::SystemConfig::default(),
    ) else {
        return;
    };
    let Some(target) = scene
        .bodies()
        .find(|(_, body)| body.sys_name == "mary")
        .map(|(number, _)| number)
    else {
        return;
    };
    // Стартовые акты china_town (`_job.act`: join_call и `run(player,…)`) держат ввод: движение
    // в headless само не доигрывает, реплики ждут игрока -- добиваем и то, и другое, иначе
    // разговор с samlee не начнётся вовсе.
    walk_and_pump(&mut scene);
    settle_script(&mut scene);

    // Ходок: любое живое тело с балансом хода, от которого samlee достижим волной; ставим его
    // вплотную (`debug_stand_beside` -- волна `sub_56DA70`) и зовём: маршрут пустой, визитор
    // срабатывает сразу (приём trade-теста и сценария KDR-72).
    let candidates: Vec<usize> = scene
        .bodies()
        .filter(|(index, body)| {
            *index != target
                && body.section == kdgame::logic::spawn::Section::People
                && !body.is_gone()
                && body.movement.is_some()
        })
        .map(|(index, _)| index)
        .collect();
    let mut walker = None;
    for index in candidates {
        if scene.debug_select(index) && scene.debug_stand_beside(index, target) {
            walker = Some(index);
            break;
        }
    }
    let Some(walker) = walker else {
        panic!("ни от одного тела samlee не достижим волной -- не с кем ходить на разговор");
    };

    // Разговор 1: samlee выдаёт ОБА квеста (один триггер inc'ает оба счётчика). Первое
    // использование торговца может отдать случайную реплику вместо квеста --
    // зовём, пока квест не выдан (приём trade-теста: досмотреть и кликнуть ещё раз).
    // ⭐ п.28: между кликами очередь актов обязана ОПУСТЕТЬ (settle_script) -- тактический
    // Use-клик заперт, пока скрипт ведёт игру (у оригинала реплика/катсцена модальны,
    // вложенный цикл SayAct второго клика не допускает; «докликаться» можно только после).
    for _ in 0..3 {
        if !scene.debug_use_body(target) {
            break;
        }
        walk_and_pump(&mut scene);
        dismiss_chatter(&mut scene);
        settle_script(&mut scene);
        if quest_state("samlee___0") == Some(QuestState::Started) {
            break;
        }
    }
    assert_eq!(
        quest_state("crazy_mary_1"),
        Some(QuestState::Started),
        "[ДАН] _mary.act: crazy_mary_1 выдан первым разговором с mary"
    );
    let experience_before = squad_experience(&scene);

    // Выдаём предмет набором k52_normal (item_sets.txt: weapon(k52,...) -> оружие `k52`)
    // ходоку -- на club_out отряда нет, носит местный.
    let carrier = scene.body(walker).sys_name.clone();
    // Скан оригинала идёт по сущностям СТОРОНЫ ИГРОКА (фильтр [акт+4] = 4, [ДИЗ 0x535305]),
    // поэтому носитель обязан быть в отряде -- вербуем тем же швом, каким вербует оригинал
    // ([ДИЗ 0x528A3C], приём сценария kdr8_exit).
    assert!(
        scene.debug_set_body_team(walker, kdgame::logic::registry::TEAM_PLAYER_SQUAD),
        "ходок обязан вербоваться в отряд"
    );
    assert!(
        scene.debug_give_set_to("k52_normal", Some(&carrier)),
        "набор k52_normal обязан выдать оружие k52"
    );
    assert_eq!(scene.debug_set_carried_count("k52_normal"), 1);

    // Разговор 2: вопрос по k52_normal, «да» -- задача crazy_mary_1 решена тем же разговором.
    assert!(scene.debug_use_body(target));
    walk_and_pump(&mut scene);
    dismiss_chatter(&mut scene);
    frames(&mut scene, 6);
    assert!(
        scene.debug_bring_question_pending(),
        "несём weapon(k52) -- вопрос по crazy_mary_1 обязан подняться"
    );
    press(&mut scene, KeyCode::KeyY);
    frames(&mut scene, 10);
    assert_eq!(
        quest_state("crazy_mary_1"),
        Some(QuestState::Completed),
        "«да» решает задачу и `end_task` тем же разговором (end в хвосте обхода); \
         реплика `on success` уже играет"
    );
    // Реплика успеха (`say`) открывается здесь же — закрываем, чтобы разговор 3 шёл с чистым
    // экраном.
    dismiss_chatter(&mut scene);
    frames(&mut scene, 10);
    assert_eq!(
        scene.debug_set_carried_count("k52_normal"),
        0,
        "ThingsTaker изымает оружие: в отряде его остаться не должно"
    );

    // Разговор 3: сдача -- `end_task` включён решённой задачей, `on success` платит.
    assert!(scene.debug_use_body(target));
    walk_and_pump(&mut scene);
    dismiss_chatter(&mut scene);
    frames(&mut scene, 10);
    // `on success` начинается с say -- реплика успеха ждёт игрока и держит хвост актов
    // (exp(1000) и give) в очереди; закрываем и даём доиграть.
    dismiss_chatter(&mut scene);
    frames(&mut scene, 30);
    assert_eq!(
        quest_state("crazy_mary_1"),
        Some(QuestState::Completed),
        "живой квест crazy_mary_1 закрыт сдачей k52_normal"
    );
    assert_eq!(
        scene.debug_set_carried_count("k52_normal"),
        0,
        "ThingsTaker изымает оружие: в отряде его остаться не должно"
    );
    assert!(
        squad_experience(&scene) > experience_before,
        "[ДАН] _mary.act: `on success : exp(1000)` обязан сработать"
    );
}

// ⭐ KDR-147, баг 1: установленный имплант — НЕ переносимый предмет -------------------------
//
// [ДАН] `Spawn/h_house.txt:2` — колонка `implants` строки `player` несёт `database`: база
// знаний ВСТАВЛЕНА в хакера на старте, а вынимать импланты игра не даёт. Первый квест Тору
// (`_samlee.act`, задание Тору) — `bring(database,toru)`: живой прогон 17.09 показал, что порт
// предлагал «Вы желаете отдать предметы?» и по «да» ВЫНИМАЛ имплант из тела. Скан Finder/Taker
// обязан видеть только переносимые слоты — в переносимом смысле имплант в гнезде — часть тела,
// как она ни есть предмет хранилища ([`Group::Implants`] — «destroyed with the body rather than
// dropped», модуль death).
const IMPLANT_CAMPAIGN: &str = "\
counter bring_started = 0.
strigger hand_out = on_talk(bartolomiu) & bring_started = 0 : inc(bring_started).
quest bring_implant =
\tdepends_on\t:\tbring_started = 1;
\ttask\t\t:\tbring(database,bartolomiu);
\tend_task\t:\ttalk(bartolomiu);
\tholder\t\t:\tbartolomiu;
\ton success\t:\texp(1000);
.
";

/// То же с `give(database)` в выдаче: переносимый экземпляр в рюкзаке рядом со вставленным.
const IMPLANT_GIVE_CAMPAIGN: &str = "\
counter bring_started = 0.
strigger hand_out = on_talk(bartolomiu) & bring_started = 0 : inc(bring_started) & give(database).
quest bring_implant =
\tdepends_on\t:\tbring_started = 1;
\ttask\t\t:\tbring(database,bartolomiu);
\tend_task\t:\ttalk(bartolomiu);
\tholder\t\t:\tbartolomiu;
\ton success\t:\texp(1000);
.
";

/// Сколько предметов с этим `sys_name` лежит в КОНКРЕТНОЙ группе инвентарей отряда.
fn carried_in_group(scene: &GameScene, group: Group, name: &str) -> usize {
    scene
        .bodies()
        .flat_map(|(_, body)| body.inventory.iter_group(group).map(|(_, thing)| thing))
        .filter(|thing| thing.sys_name() == Some(name))
        .count()
}

/// Установленных (группа [`Group::Implants`]) `database` у отряда — [ДАН] `h_house`: одна.
fn implanted_count(scene: &GameScene, name: &str) -> usize {
    carried_in_group(scene, Group::Implants, name)
}

/// Установленный имплант не считается носимым: вопроса «отдать?» нет, изъять его нельзя.
#[test]
fn an_installed_implant_is_never_offered_to_a_bring_quest() {
    let Some(mut scene) = level(IMPLANT_CAMPAIGN) else {
        return;
    };
    let Some((walker, target)) = pair(&scene, "bartolomiu") else {
        return;
    };
    assert_eq!(
        implanted_count(&scene, "database"),
        1,
        "[ДАН] h_house.txt:2: база знаний вставлена в хакера колонкой implants спавна"
    );
    assert!(scene.debug_select(walker), "-possess-any ведёт всех");

    // Разговор 1: квест выдан. Заявка bring уходит в выдачу, но скан Finder по ПЕРЕНОСИМЫМ
    // слотам базы знаний не находит — ни импульса, ни вопроса.
    talk_to(&mut scene, target);
    dismiss_chatter(&mut scene);
    frames(&mut scene, 4);
    assert_eq!(
        quest_state("bring_implant"),
        Some(QuestState::Started),
        "выдача включила квест"
    );
    assert!(
        !scene.debug_bring_question_pending(),
        "имплант ВСТАВЛЕН: переносимого экземпляра нет — вопроса «Вы желаете отдать \
         предметы?» не бывает"
    );

    // Разговор 2: то же самое — вопрос не поднимается, квест ждёт, имплант в теле.
    talk_to(&mut scene, target);
    dismiss_chatter(&mut scene);
    frames(&mut scene, 4);
    assert!(
        !scene.debug_bring_question_pending(),
        "и второй разговор установленный имплант за предмет не считает"
    );
    assert_eq!(
        quest_state("bring_implant"),
        Some(QuestState::Started),
        "несести нечего — сдавать нечего: квест ждёт"
    );
    assert_eq!(
        implanted_count(&scene, "database"),
        1,
        "изъятие установленного не срабатывает никогда"
    );
}

/// Переносимый экземпляр в рюкзаке вопрос ПОДНИМАЕТ, и «да» изымает ЕГО, а не вставленный.
#[test]
fn a_loose_implant_is_offered_and_only_it_is_taken() {
    let Some(mut scene) = level(IMPLANT_GIVE_CAMPAIGN) else {
        return;
    };
    let Some((walker, target)) = pair(&scene, "bartolomiu") else {
        return;
    };
    assert!(scene.debug_select(walker), "-possess-any ведёт всех");

    // Разговор 1: квест выдан, `give(database)` кладёт ПЕРЕНОСИМЫЙ экземпляр в рюкзак —
    // рядом со вставленным в хакера спавном.
    talk_to(&mut scene, target);
    dismiss_chatter(&mut scene);
    frames(&mut scene, 4);
    assert_eq!(
        quest_state("bring_implant"),
        Some(QuestState::Started),
        "выдача включила квест"
    );
    assert_eq!(
        carried_in_group(&scene, Group::Backpack, "database"),
        1,
        "`give(database)` обязан положить переносимый экземпляр в рюкзак"
    );
    assert_eq!(
        implanted_count(&scene, "database"),
        1,
        "вставленный на месте"
    );

    // Разговор 2: рюкзачный экземпляр есть — вопрос поднят; «да» изымает ЕГО.
    talk_to(&mut scene, target);
    dismiss_chatter(&mut scene);
    frames(&mut scene, 4);
    assert!(
        scene.debug_bring_question_pending(),
        "переносимый экземпляр в рюкзаке — вопрос «Вы желаете отдать предметы?» поднят"
    );
    press(&mut scene, KeyCode::KeyY);
    frames(&mut scene, 8);
    assert!(!scene.debug_bring_question_pending(), "ответ закрыл вопрос");
    assert_eq!(
        quest_state("bring_implant"),
        Some(QuestState::Completed),
        "«да» решает задачу выдачи и `end_task` тем же разговором"
    );
    assert_eq!(
        carried_in_group(&scene, Group::Backpack, "database"),
        0,
        "ThingsTaker изъял рюкзачный экземпляр"
    );
    assert_eq!(
        implanted_count(&scene, "database"),
        1,
        "изъятие установленного не срабатывает никогда"
    );
}
