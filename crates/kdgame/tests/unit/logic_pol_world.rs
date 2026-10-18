//! Награды, счётчики и отношения доходят до МИРА.
//!
//! ⚠️ **Ни один тест глагола здесь не зовёт `act_world::perform` напрямую.** Каждый разбирает
//! настоящий текст скрипта, подаёт событие игры (`on_dead`, `on_use`, вход на уровень) и крутит
//! КАДРЫ через `PolRuntime`, после чего смотрит, что записал мир-шпион. Реестр повторяющихся
//! ошибок, №9: тест, зовущий внутреннюю функцию, покрывает формулу, а не путь к ней, и дважды
//! подряд пропускал правку зелёной.

use kdgame::logic::alignment::{Alignment, Relation};
use kdgame::logic::pol::runtime::PolRuntime;
use kdgame::logic::pol::world::ScriptWorld;

/// Сколько кадров тест готов ждать, прежде чем признать очередь зависшей.
const FRAME_LIMIT: usize = 400;

// мир-шпион

/// Один вызов мира, со всем, что акт в него передал.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Touch {
    Experience(Vec<i32>),
    Give {
        item: String,
        to: Option<String>,
    },
    Money(i32),
    Alignment(String, String, Relation),
    /// Всё, что ещё не оживлено: имя метода без аргументов.
    Other(&'static str),
}

/// Мир, который ничего не делает и всё записывает. Размер отряда задаётся тестом — это
/// единственное, что `exp(N)` у мира спрашивает.
#[derive(Debug, Default)]
struct SpyWorld {
    squad: usize,
    touches: Vec<Touch>,
    /// Строки, ушедшие в ленту ([`ScriptWorld::post_feed_line`]).
    feed: Vec<String>,
}

impl SpyWorld {
    fn with_squad(squad: usize) -> Self {
        Self {
            squad,
            touches: Vec::new(),
            feed: Vec::new(),
        }
    }
}

impl ScriptWorld for SpyWorld {
    fn spawn_by_sys_id(&mut self, _sys_id: &str) -> usize {
        self.touches.push(Touch::Other("spawn_by_sys_id"));
        0
    }

    fn disappear(&mut self, _sys_id: &str) -> usize {
        self.touches.push(Touch::Other("disappear"));
        0
    }

    fn destruct(&mut self, _name: &str) {
        self.touches.push(Touch::Other("destruct"));
    }

    fn door(&mut self, _name: &str, _open: bool) -> f32 {
        self.touches.push(Touch::Other("door"));
        0.0
    }

    fn squad_size(&self) -> usize {
        self.squad
    }

    fn grant_experience(&mut self, per_member: &[i32]) {
        self.touches.push(Touch::Experience(per_member.to_vec()));
    }

    fn give(&mut self, item: &str, to: Option<&str>) {
        self.touches.push(Touch::Give {
            item: item.to_owned(),
            to: to.map(str::to_owned),
        });
    }

    fn give_money(&mut self, amount: i32) {
        self.touches.push(Touch::Money(amount));
    }

    fn set_alignment(&mut self, a: &str, b: &str, relation: Relation) {
        self.touches
            .push(Touch::Alignment(a.to_owned(), b.to_owned(), relation));
    }

    fn roster_set(&mut self, _sys_id: &str, _allowed: bool) {
        self.touches.push(Touch::Other("roster_set"));
    }

    fn squad_add(&mut self, _sys_id: &str) -> bool {
        self.touches.push(Touch::Other("squad_add"));
        false
    }

    fn squad_remove(&mut self, _sys_id: &str) -> bool {
        self.touches.push(Touch::Other("squad_remove"));
        false
    }

    fn refresh_exit_mask(&mut self) {
        self.touches.push(Touch::Other("refresh_exit_mask"));
    }

    fn request_level(&mut self, _destination: &str) {
        self.touches.push(Touch::Other("request_level"));
    }

    fn play_movie(&mut self, _name: &str) {
        self.touches.push(Touch::Other("play_movie"));
    }

    fn end_game(&mut self, _win: bool) {
        self.touches.push(Touch::Other("end_game"));
    }

    /// Камеру этот файл не проверяет — в мире, где никого и ничего нет, `camfocus` уходит в
    /// ветку промаха. Камера разобрана в `logic_pol_cam.rs`.
    fn entity_position(&self, _sys_id: &str) -> Option<[f32; 3]> {
        None
    }

    fn object_position(&self, _name: &str) -> Option<[f32; 3]> {
        None
    }

    fn camera_move_to(&mut self, _point: [f32; 3], _seconds: f32) {
        self.touches.push(Touch::Other("camera_move_to"));
    }

    /// К миру это не относится: шпион записывает вызов и отвечает «никто не пошёл»,
    /// то есть акт движения кончается на первом же `update` — как у оригинала, когда сущность с
    /// таким `sys_id` не нашлась.
    fn script_move(
        &mut self,
        _sys_id: &str,
        _target: kdgame::logic::pol::world::MoveTarget<'_>,
        _gait: kdgame::logic::pol::world::MoveGait,
    ) -> Option<kdgame::logic::pol::world::ScriptMove> {
        self.touches.push(Touch::Other("script_move"));
        None
    }

    fn script_move_running(&self, _body: usize) -> bool {
        false
    }

    fn script_move_finish(&mut self, _handle: kdgame::logic::pol::world::ScriptMove) {
        self.touches.push(Touch::Other("script_move_finish"));
    }

    fn scene_gate_open(&self) -> bool {
        true
    }

    fn enter_scene_mode(&mut self) {
        self.touches.push(Touch::Other("enter_scene_mode"));
    }

    fn leave_scene_mode(&mut self) {
        self.touches.push(Touch::Other("leave_scene_mode"));
    }

    /// Шпиону говорить нечем — ни экрана, ни сущностей у него нет, и `say` кончается в своём
    /// первом `update`, как у оригинала с ненайденным `sys_name`.
    fn say_show(&mut self, _who: &str, _phrase_key: &str) -> bool {
        false
    }

    fn say_window_open(&self) -> bool {
        false
    }

    fn say_finish(&mut self) {}

    /// Ключи отдаёт как шипнутый `str_res.txt` (`{ДАН}`, cp1251) — составленную
    /// строку тест сверяет с настоящими текстами игры, а не с подставой.
    fn str_res(&self, key: &str) -> String {
        match key {
            "gqs_got_bonus" => "Команда получила:".to_owned(),
            "gqs_got_money" => "%i денег".to_owned(),
            "gqs_got_experience" => "%i опыта".to_owned(),
            "gqs_got_equipment" => "снаряжение".to_owned(),
            _ => String::new(),
        }
    }

    /// Лента у шпиона — вектор строк.
    fn post_feed_line(&mut self, line: &str) {
        self.feed.push(line.to_owned());
    }
}

// вспомогательное

fn campaign(source: &str) -> PolRuntime {
    PolRuntime::from_sources(vec![("test.act".to_owned(), source.as_bytes().to_vec())])
}

/// Крутить настоящие кадры, пока очередь актов не опустеет.
fn run_to_empty(runtime: &mut PolRuntime, world: &mut SpyWorld) {
    for _ in 0..FRAME_LIMIT {
        if runtime.queue().is_empty() {
            return;
        }
        runtime.tick(0.05, world);
    }
    panic!(
        "очередь не опустела за {FRAME_LIMIT} кадров: {:?}",
        runtime.queue().log().texts()
    );
}

/// Кампания из одного `strigger`, событие «кто-то умер» и прогон кадров. Возвращает всё, чего
/// коснулся мир.
fn on_death(source: &str, victim: &str, squad: usize) -> Vec<Touch> {
    let mut runtime = campaign(source);
    let mut world = SpyWorld::with_squad(squad);
    runtime.enter_level("h_house", 0, &[]);
    runtime.body_died(victim, true, [0.0, 0.0, 0.0]);
    run_to_empty(&mut runtime, &mut world);
    world.touches
}

// exp(N)

/// Приёмка `exp`: строка из `_bartolomiu.act` доходит от события до мира, и мир получает
/// РАЗДЕЛЁННУЮ на отряд награду, а не число из скрипта.
#[test]
fn a_reward_reaches_the_world_split_over_the_squad() {
    let touches = on_death("strigger paid = on_dead(samlee) : exp(100);\n", "samlee", 6);
    assert_eq!(
        touches,
        vec![Touch::Experience(vec![17, 17, 17, 17, 16, 16])],
        "`sub_526A20` делит 100 на шестерых: 16 каждому, остаток 4 — первым четверым"
    );
}

/// Размер отряда спрашивается у МИРА, а не берётся из воздуха: тот же скрипт на другом отряде
/// даёт другую раздачу.
#[test]
fn the_squad_size_comes_from_the_world() {
    const SOURCE: &str = "strigger paid = on_dead(samlee) : exp(1500);\n";
    assert_eq!(
        on_death(SOURCE, "samlee", 4),
        vec![Touch::Experience(vec![375, 375, 375, 375])]
    );
    assert_eq!(
        on_death(SOURCE, "samlee", 7),
        vec![Touch::Experience(vec![215, 215, 214, 214, 214, 214, 214])]
    );
}

/// Пустой отряд: акт всё равно доходит до мира и всё равно ничего не раздаёт — цикл оригинала
/// крутится ноль раз.
#[test]
fn an_empty_squad_still_reaches_the_world_and_gets_nothing() {
    assert_eq!(
        on_death(
            "strigger paid = on_dead(samlee) : exp(1500);\n",
            "samlee",
            0
        ),
        vec![Touch::Experience(Vec::new())]
    );
}

/// Штраф из живых данных (`_bartolomiu.act`, `on failure`) уходит в мир отрицательным: знаковый
/// `setl` оригинала (`{ДИЗ}` `0x526B13`) сравнивает с ОТРИЦАТЕЛЬНЫМ остатком, бонус не достаётся
/// никому. Поведение оригинала, не округление порта: `-500 / 6 = -83`, шестеро по -83 — это -498.
#[test]
fn a_penalty_reaches_the_world_negative_and_loses_its_remainder() {
    let touches = on_death(
        "strigger punished = on_dead(samlee) : exp(-500);\n",
        "samlee",
        6,
    );
    assert_eq!(
        touches,
        vec![Touch::Experience(vec![-83, -83, -83, -83, -83, -83])]
    );
    let total: i32 = match &touches[0] {
        Touch::Experience(shares) => shares.iter().sum(),
        other => panic!("не раздача опыта: {other:?}"),
    };
    assert_eq!(total, -498, "остаток -2 испаряется, как в оригинале");
}

/// Шипнутый баг знака, доведённый до мира настоящим путём: штраф меньше отряда становится наградой.
/// Держится намеренно: шипнутый баг знака воспроизведён, а не исправлен.
#[test]
fn a_tiny_penalty_arrives_as_a_reward() {
    assert_eq!(
        on_death(
            "strigger punished = on_dead(samlee) : exp(-5);\n",
            "samlee",
            6
        ),
        vec![Touch::Experience(vec![1, 1, 1, 1, 1, 1])]
    );
}

// give / money

/// `give(item)` без второго аргумента адресуется игроку — у порта это `None`.
#[test]
fn a_gift_without_a_target_goes_to_the_player() {
    assert_eq!(
        on_death(
            "strigger loot = on_dead(samlee) : give(advanced_medikit);\n",
            "samlee",
            1
        ),
        vec![Touch::Give {
            item: "advanced_medikit".to_owned(),
            to: None,
        }]
    );
}

/// Единственный двухаргументный `give` во всей кампании — имя цели доходит как есть.
#[test]
fn an_explicit_target_reaches_the_world_by_name() {
    let mut runtime = campaign("strigger loot = on_use(cache) : give(mutant_key,player);\n");
    let mut world = SpyWorld::with_squad(3);
    runtime.enter_level("h_house", 0, &[]);
    runtime.object_used("cache", Some("player"));
    run_to_empty(&mut runtime, &mut world);
    assert_eq!(
        world.touches,
        vec![Touch::Give {
            item: "mutant_key".to_owned(),
            to: Some("player".to_owned()),
        }]
    );
}

/// `money(N)` доходит до мира со знаком; в файлах игры есть и `money(-50)`, и `money(2000)`.
#[test]
fn money_reaches_the_world_with_its_sign() {
    assert_eq!(
        on_death(
            "strigger payoff = on_dead(samlee) : money(2000) & money(-50);\n",
            "samlee",
            3
        ),
        vec![Touch::Money(2000), Touch::Money(-50)]
    );
}

// alignment(a, b, relation)

/// Приёмка `alignment`: строка из `_bartolomiu.act` доходит до мира, и слово `enemy`
/// превращается в [`Relation::Enemy`] — код `1` конструктора `PoL::AlignmentAct` (`{ДИЗ}`
/// `0x631AB0`).
#[test]
fn alignment_reaches_the_world_with_the_relation_the_original_encodes() {
    assert_eq!(
        on_death(
            "strigger fallout = on_dead(samlee) : alignment(player,samlee,enemy);\n",
            "samlee",
            3
        ),
        vec![Touch::Alignment(
            "player".to_owned(),
            "samlee".to_owned(),
            Relation::Enemy
        )]
    );
}

/// Все три слова, которые встречаются в файлах игры, плюс синоним `friend`.
#[test]
fn every_shipped_relation_word_reaches_the_world() {
    let touches = on_death(
        "strigger words = on_dead(samlee) : \
         alignment(player,police,neutral) & \
         alignment(player,syndicate,friends) & \
         alignment(player,army,friend) & \
         alignment(player,crusader,hostile);\n",
        "samlee",
        3,
    );
    assert_eq!(
        touches,
        vec![
            Touch::Alignment("player".to_owned(), "police".to_owned(), Relation::Neutral),
            Touch::Alignment(
                "player".to_owned(),
                "syndicate".to_owned(),
                Relation::Friend
            ),
            Touch::Alignment("player".to_owned(), "army".to_owned(), Relation::Friend),
            Touch::Alignment("player".to_owned(), "crusader".to_owned(), Relation::Enemy),
        ]
    );
}

/// Слово, которого оригинал не знает, до мира не доходит вовсе.
///
/// В оригинале поле `+12` в этом случае остаётся непроинициализированным (`{ДИЗ}` `0x631AB0`:
/// конструктор пишет его только в трёх ветвях), то есть отношение ставится случайное.
/// Неопределённое поведение портировать нельзя — порт молчит. В файлах игры такого слова нет.
#[test]
fn an_unknown_relation_word_touches_nothing() {
    let mut runtime =
        campaign("strigger nonsense = on_dead(samlee) : alignment(player,samlee,vragi);\n");
    let mut world = SpyWorld::with_squad(3);
    runtime.enter_level("h_house", 0, &[]);
    runtime.body_died("samlee", true, [0.0, 0.0, 0.0]);
    run_to_empty(&mut runtime, &mut world);

    // ⚠️ Без этой половины тест был бы пустым: «мир не тронут» верно и тогда, когда триггер вообще
    // не сработал. Акт ДОЛЖЕН был отработать — и промолчать.
    assert_eq!(
        runtime.queue().log().texts(),
        ["alignment(player,samlee,vragi)"],
        "акт обязан был отработать, иначе тест ничего не меряет"
    );
    assert_eq!(world.touches, Vec::new());
}

// таблица фракций, которую мир будет править

/// Отношение, поставленное скриптом, ложится в ОБЕ строки таблицы: `PoL::AlignmentAct` зовёт
/// писателя `sub_577D30` дважды — `(A,B,rel)` и `(B,A,rel)`.
#[test]
fn the_faction_table_takes_the_relation_both_ways() {
    let mut table = shipped_rows();
    assert!(!table.is_enemy("player", "syndicate"));
    assert!(!table.is_enemy("syndicate", "player"));

    table.set_relation("player", "syndicate", Relation::Enemy);

    assert!(table.is_enemy("player", "syndicate"));
    assert!(
        table.is_enemy("syndicate", "player"),
        "второй вызов писателя правит обратную строку"
    );
}

/// Фракции, которой в `alignment.txt` нет, скрипт назначить отношение не может — и в оригинале
/// тоже: `sub_577D30` выходит на нулевом id. В кампании таких имён 11 из 25.
#[test]
fn a_subteam_without_a_row_is_refused() {
    let mut table = shipped_rows();
    table.set_relation("player", "htpd", Relation::Enemy);
    assert!(table.get("htpd").is_none());
    assert!(!table.is_enemy("player", "htpd"));
}

/// Четыре строки настоящего `alignment.txt` (CP1251, табуляции), с колонками `name`/`description`.
fn shipped_rows() -> Alignment {
    let bytes = b"subteam\tenemies\tfriends\tname\tdescription\r\n\
player\tpolice mercenaries army s_service crusader\tnone\t\xc8\xb3\xf2\xee\xea\t...\r\n\
police\tplayer syndicate\tarmy s_service mercenaries trade_coalition pub_security rich_guard bar_guard\t\xcf\xee\xeb\xee\xf6\xe8\xff\t...\r\n\
syndicate\tpolice trade_coalition\tbar_guard\t\xd1\xe8\xed\xe4\xe8\xea\xe0\xf2\t...\r\n\
army\tsyndicate player\tpolice s_service\t\xc0\xf0\xec\xe8\xff\t...\r\n";
    Alignment::parse(bytes).expect("образец alignment.txt не разобрался")
}

// Репортёр наград — строка «Команда получила: …» в ленту

/// Квест `paid` в сборе, как его подаёт кампания: три `qsend` из триггеров по `on_use` (тот же
/// приём, что у `logic_pol_quest.rs`) двигают `stub`-задачи, и хук `on success` доигрывает до
/// конца. Возвращает (чего коснулся мир, что ушло в ленту).
fn quest_hand_in(source: &str, squad: usize) -> (Vec<Touch>, Vec<String>) {
    let mut runtime = campaign(source);
    let mut world = SpyWorld::with_squad(squad);
    runtime.enter_level("h_house", 0, &[]);
    runtime.object_used("hand_out", None);
    runtime.object_used("objective", None);
    runtime.object_used("hand_in", None);
    run_to_empty(&mut runtime, &mut world);
    (world.touches, world.feed)
}

/// Скелет квеста с наградным хуком: задачи двигают `qsend`-триггеры, хук несёт награды.
fn quest_source(on_success: &str) -> String {
    format!(
        "strigger hand_out = on_use(hand_out) : qsend(paid,quest_start_task_completed).\n\
         strigger objective = on_use(objective) : qsend(paid,quest_task_completed).\n\
         strigger hand_in = on_use(hand_in) : qsend(paid,quest_end_task_completed).\n\
         quest paid =\n\
         \x20task : stub;\n\
         \x20end_task : stub;\n\
         \x20holder : samlee;\n\
         \x20on success : {on_success};\n.\n"
    )
}

/// Строка из `{ДАН _samlee.act}` (`on success : ... & exp(100) & give(...) ×3`):
/// после сдачи квеста в ленте появляется ОДНА строка со ВСЕЙ наградой хука — опыт сырым числом
/// из скрипта, деньги, снаряжение-счётчик; ключи — из шипнутого `str_res.txt`, порядок и запятые
/// — по `{ДИЗ 0x624080}`.
#[test]
fn a_quest_hand_in_posts_one_reward_line() {
    let (touches, feed) = quest_hand_in(
        &quest_source("exp(100) & money(700) & give(mac15c_normal)"),
        1,
    );
    assert_eq!(
        touches,
        vec![
            Touch::Experience(vec![100]),
            Touch::Money(700),
            Touch::Give {
                item: "mac15c_normal".to_owned(),
                to: None,
            },
        ],
        "награда доходит до мира как и прежде — репортёр ей не мешает"
    );
    assert_eq!(
        feed,
        vec!["Команда получила: 700 денег, 100 опыта, снаряжение".to_owned()],
        "в ленте должна появиться одна строка награды (sub_624080 -> sub_56E350)"
    );
}

/// Награды нет — строки нет: вся печать `sub_624080` сидит внутри `if (exp || money || equip)`.
#[test]
fn a_rewardless_hand_in_stays_silent() {
    let (_touches, feed) = quest_hand_in(&quest_source("say(samlee,samlee___0_success)"), 1);
    assert!(
        feed.is_empty(),
        "пустой отчёт не печатает ничего, а напечатал: {feed:?}"
    );
}

/// Два `exp` в одном хуке — ОДНА строка с суммой: писатели `sub_624*` суммируют в открытый
/// отчёт, печать — один раз на закрытии.
#[test]
fn two_exp_acts_sum_into_one_line() {
    let (touches, feed) = quest_hand_in(&quest_source("exp(100) & exp(50)"), 1);
    assert_eq!(
        touches,
        vec![Touch::Experience(vec![100]), Touch::Experience(vec![50])]
    );
    assert_eq!(
        feed,
        vec!["Команда получила: 150 опыта".to_owned()],
        "сумма обоих exp одним сообщением"
    );
}

// phase(N)

/// `phase(N)` посреди уровня будит `context(L, фаза)` (≙ событие шины kind 13 → `sub_62EAB0`):
/// `lower.act` ВЗ запирает проводника `context(plaza,0)` и открывает пароль `context(plaza,1)`
/// после `phase(1)` на той же карте. Без пересчёта проводник говорил реплику Фича и не брал пароль.
#[test]
fn a_phase_act_wakes_context_with_a_phase_on_the_same_level() {
    let mut runtime = campaign(
        "strigger advance = on_use(lever) : phase(1).\n\
         trigger before = context(h_house,0) : wait(0).\n\
         trigger after = context(h_house,1) : wait(0).\n",
    );
    let mut world = SpyWorld::with_squad(1);
    runtime.enter_level("h_house", 0, &[]);
    run_to_empty(&mut runtime, &mut world);
    assert!(runtime.fired().iter().any(|name| name == "before"));
    assert!(!runtime.fired().iter().any(|name| name == "after"));

    runtime.object_used("lever", None);
    run_to_empty(&mut runtime, &mut world);
    assert!(
        runtime.fired().iter().any(|name| name == "after"),
        "context(h_house,1) обязан стать истинным сразу после phase(1): {:?}",
        runtime.fired()
    );
    assert_eq!(runtime.registry().phase(), 1);
}

/// Тот же пересчёт включает квест: `mayor_hunt_1` из `lower.act` ВЗ (`depends_on :
/// not_started(mayor_hunt_0) & completed(dead(alexander)) & context(plaza,1)`) открывался только
/// после повторного входа на карту, и Рой после `phase(1)` отвечал дежурной фразой.
#[test]
fn a_phase_act_enables_a_quest_that_depends_on_the_new_phase() {
    let mut runtime = campaign(
        "strigger advance = on_use(lever) : phase(1).\n\
         quest hunt =\n\
         \x20holder : roy;\n\
         \x20depends_on : context(h_house,1);\n\
         \x20start_task : talk(roy);\n\
         \x20end_task : talk(roy);\n.\n",
    );
    let mut world = SpyWorld::with_squad(1);
    runtime.enter_level("h_house", 0, &[]);
    run_to_empty(&mut runtime, &mut world);
    let hunt = runtime
        .registry()
        .quest_by_name("hunt")
        .expect("квест объявлен");
    assert!(!runtime.registry().quest(hunt).enabled);

    runtime.object_used("lever", None);
    run_to_empty(&mut runtime, &mut world);
    assert!(
        runtime.registry().quest(hunt).enabled,
        "depends_on context(h_house,1) обязан включить квест сразу после phase(1)"
    );
}
