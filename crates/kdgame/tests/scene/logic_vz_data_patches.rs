//! Исправления данных «Власти Закона» на НАСТОЯЩЕМ стоке 1.64: слой
//! `kdrport_update/vz/Scripts/acts/` поверх паков `KDR_STOCK_DIR`.
//!
//! Проверяется не только форма: акт `deep_talk_7` доходит до мира и просит подкрепление, роботы
//! `law.act` появляются после `ops_law_b_4`, третья ветка «Висячих садов» срабатывает только без
//! Бик-14, а `mark_un` платит те же 0/10/5/15, что `mark_a`. Старый сейв ложится на префикс
//! реестра: добавочный `zzz_vz_patches.act` не сдвигает условия, квесты и задачи кампании.

use crate::common::{skip, stock_dir};
use kdgame::data::Assets;
use kdgame::logic::alignment::Relation;
use kdgame::logic::pol::quest::QuestState;
use kdgame::logic::pol::runtime::PolRuntime;
use kdgame::logic::pol::saves::SavePol;
use kdgame::logic::pol::task::TaskState;
use kdgame::logic::pol::world::{MoveGait, MoveTarget, ScriptMove, ScriptWorld};
use std::path::PathBuf;

const DEEP_LEVEL: &str = "Scripts/acts/deep_level.act";
const LAW: &str = "Scripts/acts/law.act";
const POLICE_ORDERS: &str = "Scripts/acts/police_orders.act";
const APPENDED: &str = "Scripts/acts/zzz_vz_patches.act";

/// FNV-1a 64 эффективных файлов слоя ВЗ (сток 1.64 + правки; снято с тех же байтов, что читает VFS).
const DEEP_GOLDEN: u64 = 0x707c_4935_feea_b4f9;
const LAW_GOLDEN: u64 = 0x9c28_12e7_f5f8_fee8;
const POLICE_ORDERS_GOLDEN: u64 = 0xe9d9_badf_92a4_baa7;
const APPENDED_GOLDEN: u64 = 0xc97d_53fd_062f_490e;

const FRAME_LIMIT: usize = 400;

fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

fn repo_update_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../kdrport_update")
}

/// Сток без слоя и сток с репозиторным `kdrport_update/vz/` (как у игрока).
fn assets_pair() -> Option<(Assets, Assets)> {
    let stock = skip::unless(stock_dir(), "KDR_STOCK_DIR не задан")?;
    if stock.join("kdrport_update").is_dir() {
        skip::no_data("в каталоге ВЗ стоит свой kdrport_update");
        return None;
    }
    let without = Assets::with_mod(stock.clone(), "");
    let with = Assets::with_update_dirs(stock, "", &[repo_update_dir()]);
    Some((without, with))
}

fn runtime_with(assets: &Assets) -> PolRuntime {
    PolRuntime::load(assets)
}

/// Кусок файла от объявления `head` до закрывающей строки акта `);`.
fn act_block<'a>(text: &'a str, head: &str) -> &'a str {
    let start = text
        .find(head)
        .unwrap_or_else(|| panic!("в файле нет {head:?}"));
    let tail = &text[start..];
    let end = tail
        .find("\r\n\t\t\t);")
        .unwrap_or_else(|| panic!("у {head:?} нет конца акта"));
    &tail[..end]
}

/// Кусок файла от объявления квеста `head` до его закрывающей точки.
fn quest_block<'a>(text: &'a str, head: &str) -> &'a str {
    let start = text
        .find(head)
        .unwrap_or_else(|| panic!("в файле нет {head:?}"));
    let tail = &text[start..];
    let end = tail
        .find("\r\n.\r\n")
        .unwrap_or_else(|| panic!("у {head:?} нет конца квеста"));
    &tail[..end]
}

/// Мир-шпион: акты доходят до мира, а тест видит, что именно они попросили.
#[derive(Debug, Default)]
struct SpyWorld {
    spawned: Vec<String>,
    money: Vec<i32>,
}

impl ScriptWorld for SpyWorld {
    fn spawn_by_sys_id(&mut self, sys_id: &str) -> usize {
        self.spawned.push(sys_id.to_owned());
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

    fn give_money(&mut self, amount: i32) {
        self.money.push(amount);
    }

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

    fn say_show(&mut self, _who: &str, _phrase_key: &str) -> bool {
        false
    }

    fn say_window_open(&self) -> bool {
        false
    }

    fn say_finish(&mut self) {}
}

/// Догнать очередь актов до покоя настоящими кадрами.
fn run_to_empty(runtime: &mut PolRuntime, world: &mut SpyWorld) {
    for _ in 0..FRAME_LIMIT {
        if runtime.queue().is_empty() {
            return;
        }
        runtime.tick(0.05, world);
    }
    panic!(
        "очередь актов не опустела за {FRAME_LIMIT} кадров: {:?}",
        runtime.queue().log().texts()
    );
}

fn set_counter(save: &mut SavePol, name: &str, value: i32) {
    let counter = save
        .counters
        .iter_mut()
        .find(|counter| counter.name == name)
        .unwrap_or_else(|| panic!("в сейве нет счётчика {name}"));
    counter.value = value;
}

fn set_trigger(save: &mut SavePol, name: &str, fired: bool) {
    let trigger = save
        .triggers
        .iter_mut()
        .find(|trigger| trigger.name == name)
        .unwrap_or_else(|| panic!("в сейве нет триггера {name}"));
    trigger.fired = fired;
}

fn trigger_fired(runtime: &PolRuntime, name: &str) -> bool {
    let id = runtime
        .registry()
        .trigger_by_name(name)
        .unwrap_or_else(|| panic!("в реестре нет триггера {name}"));
    runtime.registry().trigger(id).fired
}

/// Старый сейв ложится на префикс: условия, квесты и задачи кампании не сдвинулись.
fn assert_old_prefix(save: &SavePol, runtime: &PolRuntime, label: &str) {
    let now = runtime.snapshot();
    assert!(
        now.conditions.len() >= save.conditions.len(),
        "{label}: реестр короче старого сейва"
    );
    assert_eq!(
        &now.conditions[..save.conditions.len()],
        save.conditions.as_slice(),
        "{label}: условия старого сейва не префикс"
    );
    assert_eq!(
        &now.quests[..save.quests.len()],
        save.quests.as_slice(),
        "{label}: квесты старого сейва не префикс"
    );
    assert_eq!(
        &now.tasks[..save.tasks.len()],
        save.tasks.as_slice(),
        "{label}: задачи старого сейва не префикс"
    );
    for saved in &save.counters {
        assert_eq!(
            runtime.counter(&saved.name),
            Some(saved.value),
            "{label}: счётчик {}",
            saved.name
        );
    }
    for saved in &save.triggers {
        if let Some(id) = runtime.registry().trigger_by_name(&saved.name) {
            assert_eq!(
                runtime.registry().trigger(id).fired,
                saved.fired,
                "{label}: fired триггера {}",
                saved.name
            );
        }
    }
}

#[test]
fn the_vz_layer_carries_the_checked_bytes_and_none_of_them_without_the_layer() {
    let Some((without, with)) = assets_pair() else {
        return;
    };
    for (logical, golden) in [
        (DEEP_LEVEL, DEEP_GOLDEN),
        (LAW, LAW_GOLDEN),
        (POLICE_ORDERS, POLICE_ORDERS_GOLDEN),
        (APPENDED, APPENDED_GOLDEN),
    ] {
        let bytes = with
            .read_bytes(logical)
            .unwrap_or_else(|| panic!("слой ВЗ не отдаёт {logical}"));
        assert_eq!(fnv(&bytes), golden, "байты {logical}");
        assert_ne!(
            without.read_bytes(logical).as_deref(),
            Some(bytes.as_slice()),
            "{logical} не должен совпадать со стоком"
        );
    }
    assert!(
        without.read_bytes(APPENDED).is_none(),
        "добавочного файла нет в стоке"
    );

    let deep_bytes = with.read_bytes(DEEP_LEVEL).expect("deep_level");
    let deep = String::from_utf8_lossy(&deep_bytes);
    assert!(
        deep.contains("& say(fake_police_n,police_2_delich_2)\r\n\t\t\t);"),
        "в deep_talk_7 закрыта пропущенная скобка"
    );
    assert!(
        !deep.contains("police_2_delich_2);"),
        "старая строка без `)` ушла"
    );

    let police_bytes = with.read_bytes(POLICE_ORDERS).expect("police_orders");
    let police = String::from_utf8_lossy(&police_bytes);
    assert_eq!(police.matches("drone_use_11").count(), 1, "ордер 11");
    assert_eq!(police.matches("drone_use_12").count(), 1, "ордер 12");
    assert_eq!(police.matches("drone_use_13").count(), 1, "ордер 13");
    let order_12 = quest_block(&police, "quest order_12_q =");
    let order_13 = quest_block(&police, "quest order_13_q =");
    assert!(order_12.contains("say(drone_observer, drone_use_12)"));
    assert!(order_13.contains("say(drone_observer, drone_use_13)"));
    assert!(police.contains(
        "strigger order_12_use=order_12>3:sscene(spawnz(armored_vechicle_r)&camfocus(armored_vechicle_r)"
    ));
    assert!(police.contains(
        "strigger order_13_use=order_13>3:sscene(spawnz(police_car_r)&spawnz(police_driver_r)"
    ));
}

#[test]
fn the_campaign_loads_without_new_unresolved_names_and_the_tail_is_last() {
    let Some((without, with)) = assets_pair() else {
        return;
    };
    let plain = runtime_with(&without);
    let patched = runtime_with(&with);

    let plain_missing: Vec<_> = plain.registry().unresolved().to_vec();
    for missing in patched.registry().unresolved() {
        assert!(
            plain_missing.contains(missing),
            "слой ВЗ добавил неразрешённую ссылку: {missing:?}"
        );
        assert!(
            !missing.file.to_ascii_lowercase().contains("zzz_vz_patches"),
            "хвост ВЗ ссылается в никуда: {missing:?}"
        );
    }
    assert_eq!(
        patched.stats().files_found,
        plain.stats().files_found,
        "добавочный файл не входит в счёт поставки"
    );
    assert_eq!(patched.stats().files_parsed, plain.stats().files_parsed);

    let plain_files = plain.registry().files();
    let patched_files = patched.registry().files();
    assert_eq!(
        &patched_files[..plain_files.len()],
        plain_files,
        "файлы кампании остались тем же префиксом"
    );
    assert_eq!(
        patched_files.last().map(String::as_str),
        Some("zzz_vz_patches.act"),
        "хвост реестра — добавочный файл ВЗ"
    );

    // Одного совпадения количества мало: сверяем сами слоты до хвоста.
    // Поэлементно — чтобы падение называло место, а не печатало всю кампанию.
    for (index, (before, after)) in plain
        .registry()
        .quests()
        .iter()
        .zip(patched.registry().quests())
        .enumerate()
    {
        assert_eq!(after.name, before.name, "квест #{index}: имя");
        assert_eq!(after.file, before.file, "квест #{index}: файл");
        // Тело квеста у `order_12_q`/`order_13_q` меняется намеренно (ключ реплики 12/13);
        // для сейва важны имена/файлы и живой узел, а не текст акта.
        let before_id = plain
            .registry()
            .quest_by_name(&before.name)
            .unwrap_or_else(|| panic!("квест {} не найден в стоке", before.name));
        let after_id = patched
            .registry()
            .quest_by_name(&after.name)
            .unwrap_or_else(|| panic!("квест {} не найден в слое", after.name));
        let before = plain.registry().quest(before_id);
        let after = patched.registry().quest(after_id);
        assert_eq!(after.enabled, before.enabled, "квест {index}: enabled");
        assert_eq!(after.master, before.master, "квест {index}: master");
        assert_eq!(after.state, before.state, "квест {index}: state");
        assert_eq!(
            after.short_circuit, before.short_circuit,
            "квест {index}: short_circuit"
        );
        assert_eq!(
            after.pre_success_talk, before.pre_success_talk,
            "квест {index}: pre_success_talk"
        );
        assert_eq!(after.tasks, before.tasks, "квест {index}: tasks");
        assert_eq!(
            after.task_states, before.task_states,
            "квест {index}: task_states"
        );
        assert_eq!(after.remind, before.remind, "квест {index}: remind");
        assert_eq!(
            after.depends_on, before.depends_on,
            "квест {index}: depends_on"
        );
        assert_eq!(after.holder, before.holder, "квест {index}: holder");
        // `acts` не сверяем: восстановленный `deep_talk_7` и новый `gardens_help_a2` —
        // именованные акты, их ActId сдвигают НОМЕРА ТЕЛ, а не индексы сейва. Сейв хранит
        // состояния условий/квестов/задач, а не ActId; при загрузке тела пересобираются.
    }
    for (index, (before, after)) in plain
        .registry()
        .tasks()
        .iter()
        .zip(patched.registry().tasks())
        .enumerate()
    {
        assert_eq!(after.name, before.name, "задача #{index}: имя");
        assert_eq!(after.file, before.file, "задача #{index}: файл");
        assert_eq!(after.task, before.task, "задача #{index}: тело");
    }
    assert_eq!(
        &patched.snapshot().conditions[..plain.snapshot().conditions.len()],
        plain.snapshot().conditions.as_slice(),
        "условия кампании не сдвинулись"
    );

    for trigger in [
        "deep_lev_7",
        "gardens_action_a2",
        "money_trust_robot_mark_un",
        "money_add_trust_robot_mark_un",
    ] {
        assert!(
            patched.registry().trigger_by_name(trigger).is_some(),
            "нет триггера {trigger}"
        );
    }
    for act in ["deep_talk_7", "gardens_help_a2"] {
        assert!(
            patched.registry().act_by_name(act).is_some(),
            "нет акта {act}"
        );
    }
}

#[test]
fn deep_talk_7_queues_and_spawns_both_reinforcements() {
    let Some((_, with)) = assets_pair() else {
        return;
    };
    let mut runtime = runtime_with(&with);
    let trigger = runtime
        .registry()
        .trigger_by_name("deep_lev_7")
        .expect("deep_lev_7");
    assert!(
        runtime.registry().act_by_name("deep_talk_7").is_some(),
        "deep_talk_7"
    );
    assert!(
        runtime.registry().trigger(trigger).act.is_some(),
        "deep_lev_7 ставит акт"
    );
    assert!(
        runtime.debug_run_act("deep_talk_7"),
        "акт deep_talk_7 разрешается по имени"
    );
    let mut world = SpyWorld::default();
    run_to_empty(&mut runtime, &mut world);
    assert!(
        world.spawned.iter().any(|name| name == "fake_police_n"),
        "нет подкрепления fake_police_n: {:?}",
        world.spawned
    );
    assert!(
        world.spawned.iter().any(|name| name == "fake_stormtrooper"),
        "нет подкрепления fake_stormtrooper: {:?}",
        world.spawned
    );
}

#[test]
fn law_robots_appear_after_ops_law_b_4_in_both_branches() {
    let Some((_, with)) = assets_pair() else {
        return;
    };
    let bytes = with.read_bytes(LAW).expect("law.act");
    let law = String::from_utf8_lossy(&bytes);
    assert!(
        !law.contains("gardens_action_a2"),
        "ветка a2 — в хвосте, не в law.act"
    );
    for head in ["law_b0 =\tsscene(", "law_b1 =\tsscene("] {
        let block = act_block(&law, head);
        let ops4 = block.find("ops_law_b_4").expect("ops_law_b_4");
        let ops5 = block.find("ops_law_b_5").expect("ops_law_b_5");
        let robots = block
            .find("spawnz (cyber_spider_1)")
            .expect("спавн четырёх роботов");
        assert_eq!(
            block.matches("spawnz (cyber_spider_1)").count(),
            1,
            "{head}: один спавн паука"
        );
        assert!(ops4 < robots, "{head}: роботы до ops_law_b_4");
        assert!(robots < ops5, "{head}: роботы после ops_law_b_5");
        assert_eq!(
            block.matches("alignment(liar_t,htpd,enemy)").count(),
            1,
            "{head}: смена стороны htpd"
        );
        assert_eq!(
            block.matches("alignment(liar_t,player,enemy)").count(),
            1,
            "{head}: смена стороны player"
        );
    }
}

fn gardens_triggered(runtime: &PolRuntime, name: &str) -> bool {
    trigger_fired(runtime, name)
}

#[test]
fn the_third_gardens_branch_needs_charly_without_bik14() {
    let Some((_, with)) = assets_pair() else {
        return;
    };
    let cases = [
        (vec!["charly", "bik14", "fich"], "gardens_action_a1"),
        (vec!["charly", "bik14"], "gardens_action_a0"),
        (vec!["charly"], "gardens_action_a2"),
    ];
    for (heroes, expected) in cases {
        let mut runtime = runtime_with(&with);
        assert!(
            runtime.debug_set_counter("law", 10),
            "счётчик law есть в кампании"
        );
        assert!(
            runtime.debug_set_counter("nturns", 2),
            "счётчик nturns есть в кампании"
        );
        assert!(
            runtime.debug_set_counter("f_b_fin", 0),
            "счётчик f_b_fin есть в кампании"
        );
        let heroes: Vec<String> = heroes.into_iter().map(str::to_owned).collect();
        runtime.enter_level("gardens", 0, &heroes);

        for name in [
            "gardens_action_a0",
            "gardens_action_a1",
            "gardens_action_a2",
        ] {
            assert_eq!(
                gardens_triggered(&runtime, name),
                name == expected,
                "{heroes:?}: {name}"
            );
        }
        assert!(
            runtime.registry().act_by_name("gardens_help_a2").is_some(),
            "акт третьей ветки собран"
        );
        if expected == "gardens_action_a2" {
            let mut world = SpyWorld::default();
            run_to_empty(&mut runtime, &mut world);
            assert_eq!(
                runtime.counter("f_b_fin"),
                Some(1),
                "ветка доиграла до inc(f_b_fin)"
            );
            assert_eq!(
                world
                    .spawned
                    .iter()
                    .filter(|name| name.as_str() == "ultraops" || name.as_str() == "ultraops_1")
                    .count(),
                2,
                "третья ветка просит оба подкрепления: {:?}",
                world.spawned
            );
            runtime.tick(0.05, &mut world);
            assert_eq!(
                runtime.counter("f_b_fin"),
                Some(1),
                "strigger не повторяет ветку"
            );
        }
    }
}

#[test]
fn mark_un_money_matches_mark_a_for_all_four_cases() {
    let Some((_, with)) = assets_pair() else {
        return;
    };
    let cases = [
        (0, true, 10, "игрок убил"),
        (0, false, 0, "не игрок, без командира"),
        (1, true, 15, "игрок убил при командире"),
        (1, false, 5, "не игрок при командире"),
    ];
    for unit in ["mark_a", "mark_un"] {
        for (force, by_player, expected, label) in cases {
            let mut runtime = runtime_with(&with);
            assert!(
                runtime.debug_set_counter("force_command", force),
                "счётчик force_command есть в кампании"
            );
            runtime.body_died(unit, by_player, [0.0; 3]);
            let mut world = SpyWorld::default();
            run_to_empty(&mut runtime, &mut world);
            let total: i32 = world.money.iter().sum();
            assert_eq!(total, expected, "{unit}/{label}: выплаты {:?}", world.money);
        }
    }
}

#[test]
fn an_old_vz_save_keeps_the_base_prefix_and_new_conditions_are_fresh() {
    let Some((without, with)) = assets_pair() else {
        return;
    };
    let plain = runtime_with(&without);

    // (а) Сейв до второго хода: nturns ещё 1, сады не завершены.
    let mut before_second = plain.snapshot();
    set_counter(&mut before_second, "law", 10);
    set_counter(&mut before_second, "nturns", 1);
    set_counter(&mut before_second, "f_b_fin", 0);
    set_counter(&mut before_second, "agent_temp", 0);
    before_second.context_level = "gardens".to_owned();
    before_second.heroes.insert("charly".to_owned());
    before_second.quests[0].state = QuestState::Started;
    before_second.quests[0].task_states = [TaskState::NotCompleted; 3];
    before_second.tasks[0].internal = TaskState::NotCompleted;
    before_second.tasks[0].published = TaskState::NotCompleted;
    before_second.tasks[0].watched = vec!["fake_police_n".to_owned()];

    // (б) Уже завершённые «Висячие сады»: f_b_fin=1, первая ветка отработала.
    let mut completed_gardens = before_second.clone();
    set_counter(&mut completed_gardens, "law", 10);
    set_counter(&mut completed_gardens, "nturns", 2);
    set_counter(&mut completed_gardens, "f_b_fin", 1);
    set_trigger(&mut completed_gardens, "gardens_action_a0", true);
    completed_gardens.quests[0].state = QuestState::Completed;
    completed_gardens.tasks[0].internal = TaskState::Completed;
    completed_gardens.tasks[0].published = TaskState::Completed;

    // (в) Второй ход, сады ещё не завершены: новая устойчивая ветка должна ожить.
    let mut at_second_turn = completed_gardens.clone();
    set_counter(&mut at_second_turn, "f_b_fin", 0);
    set_trigger(&mut at_second_turn, "gardens_action_a0", false);

    for (label, save, should_fire) in [
        ("до второго хода", &before_second, false),
        ("сады завершены", &completed_gardens, false),
        ("второй ход", &at_second_turn, true),
    ] {
        let mut runtime = runtime_with(&with);
        runtime
            .apply_save(save)
            .unwrap_or_else(|error| panic!("{label}: старый сейв не лёг: {error}"));
        assert_old_prefix(save, &runtime, label);
        assert!(
            !trigger_fired(&runtime, "gardens_action_a2"),
            "{label}: новая ветка не сработала до входа на карту"
        );
        assert!(
            !trigger_fired(&runtime, "money_trust_robot_mark_un"),
            "{label}: выплата mark_un не была в старом сейве"
        );
        runtime.enter_level("gardens", 0, &["charly".to_owned()]);
        assert_eq!(
            trigger_fired(&runtime, "gardens_action_a2"),
            should_fire,
            "{label}: новая ветка после восстановления мира"
        );
    }

    // Новый сейв (уже с хвостом) читается тем же реестром без изменения формы.
    let mut fresh = runtime_with(&with);
    fresh
        .apply_save(&before_second)
        .expect("старый сейв ложится и на свежий рантайм");
    let new_save = fresh.snapshot();
    let mut round_trip = runtime_with(&with);
    round_trip
        .apply_save(&new_save)
        .expect("новый сейв ложится на тот же реестр");
    assert_eq!(
        round_trip.snapshot(),
        new_save,
        "новый сейв — точный раунд-трип"
    );
    assert!(
        round_trip
            .registry()
            .unresolved()
            .iter()
            .all(|missing| !missing.file.to_ascii_lowercase().contains("zzz_vz_patches")),
        "после нового сейва нет висячих ссылок хвоста"
    );
}
