//! Переводчик на маленьких выдержках (без данных игры). Разбор выхода парсером актов —
//! `tests/unit/convert_pc18.rs` (слой `logic` отсюда не виден).

use super::*;
use std::collections::HashMap;

/// Выдержки таблиц 1.8: по строке-две на случай из спецификации.
pub(crate) fn sample_inputs() -> HashMap<String, Vec<u8>> {
    let quests_1 = "Quest Name\tSystem Name\tAutostart\tAutoFinish\tQuest Holder\tDescription\tPhase\tQuest Tasks\tDependencies\tStart Bonus\tComplete Bonus\tFailed Bonus\tPassed Bonus\tPassed OK Bonus\tStart message\tComplete message\tInprogress message\tPassed message\tFailed message\tPassed OK message\tJournal message\r\n\
Разговор с бомжом.\tstart_game\t\t\tbartolomiu\t-\t\"0;1;2;3\"\ttalk(samlee)\t\t\texperience(100)\texperience(-500)\t\t\tЭй, парень $(quests/bartolomiu/b_01)\tМолодец\tИди к Сам Ли\t-\tСам Ли умер\t-\tБродяга советует.\r\n\
Союз обездоленных.\tmainline_00\t\t\tbartolomiu\t-\t0,1,2,3\ttalk(moru)\tquest(start_game,gone)\t\texperience(200)\texperience(-100)\talignment(player,syndicate,NEUTRAL)\texperience(200)\tПомоги Мору\tНу что?\tПомоги же\tНу что, помог Мору?\tЗря\tНу что?\tБартоломью странный.\r\n\
\tjob_join\tyes\tyes\t\t\t0;1;2;3\ttalk(job)\t\t\tadd_hero(job)\t\t\t\t\tЯ с тобой\t\t\t\t\t\r\n\
\tsamlee_03\t\t\tsamlee\t\t0;1;2;3\tbring(money500)\tquest(1_06_quest,started)\tadd_hero(moru)\texpirirnece(100)\t\talignment(player,samlee,ENEMY)\t\tДенег\tСпасибо\t\t\t\t\t\r\n\
Опасный противник.\tsamlee_08\t\t\tmotty\t-\t0,1,2,3\tdead(loris)\t\tadd_hero(dinara)\texperience(300), add_hero(dinara), give_items(antishocker)\t\t\texperience(300), add_hero(dinara), give_items(antishocker)\tЗа тобой охотятся\tМолодец\t\t\t\t\t\r\n\
\t1_06_quest\tyes\t\t\t\t2\tkill(dawn)\t\t\t\t\t\t\t\t\t\t\t\t\t\r\n";
    let levels = "level\tepisode\tLevelName\r\nh_house\t0\tЖилая зона\r\nchina_town\t0\tКитайский квартал\r\nprison\t1\tТюрьма\r\n";
    let people =
        "sys_name\tname\tdescription\r\nbartolomiu\tБартоломью\tБродяга\r\n\tбез имени\t-\r\n";
    let traders = "sys_name\tdoshi\tsamlee\r\nproperties\t\t\r\nname\tДоши\tСам Ли\r\n";
    let phrases_1 = "sys_name\tphase0\tphase1\tphase2\tphase3\tfirst phrase\r\nentity_type\tphase0\tphase1\tphase2\tphase3\tfirst phrase\r\nstreet_trader\t$(units/st/lazy_01) Хот доги## Подходим $(units/st/lazy_02)\t\t\t\tЭй ты\r\nguard\tСтой\t\t\t\t-\r\nguard\tдубль\t\t\t\t\r\n";
    let ssphrases = "name\tcontent\r\nepisode1.scene6.troy\tНу что скажешь, герой? $(script_scenes/guard/ssphrase_01)\r\n";
    let episode0 = "scene\tstart level\texit to level\tkill\tuse\tquest finished\tobject\tlevel\tto level\tquest\tphase\r\nscene1\t\t\t\tx\t\tbartolomiu\th_house\t\t\t\r\nfinalvideo\t\tx\t\t\t\t\tcityhall\tlift\t\t\r\nscene9\tx\t\t\t\t\t\th_house\t\t\t\r\n";
    let episode1 = "scene\tstart level\texit to level\tkill\tuse\tquest finished\tobject\tlevel\tto level\tquest\tphase\r\nscene2\t\t\t\t\tx\t\tlift\t\t1_11_quest\t\r\n";
    let lift = "people\tphase\tzone\r\npolice\t0\tlight_police\r\nvehicles\tphase\r\n";
    [
        ("scripts/quests/quests_1.txt", quests_1),
        ("scripts/levels.txt", levels),
        ("scripts/logic/people.txt", people),
        ("scripts/logic/traders.txt", traders),
        ("scripts/logic/phrases_1.txt", phrases_1),
        ("scripts/ssphrases.txt", ssphrases),
        ("scripts/sscenes/episode0.txt", episode0),
        ("scripts/sscenes/episode1.txt", episode1),
        ("scripts/spawn/lift.txt", lift),
    ]
    .into_iter()
    .map(|(path, text)| (path.to_owned(), text::encode(text)))
    .collect()
}

fn reader(files: &HashMap<String, Vec<u8>>) -> impl Fn(&str) -> Option<Vec<u8>> + '_ {
    move |path: &str| files.get(path).cloned()
}

fn file(output: &Output, path: &str) -> String {
    let bytes = &output
        .files
        .iter()
        .find(|(p, _)| p == path)
        .unwrap_or_else(|| panic!("нет {path}"))
        .1;
    mll_core::text::decode_cp1251(bytes)
}

/// Текст акта без выравнивания: подряд идущие пробелы и табуляции — один пробел. Отступы для
/// парсера актов не значат ничего, и сверка не должна от них зависеть.
fn squash(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut gap = false;
    for ch in text.chars() {
        if ch == ' ' || ch == '\t' {
            gap = true;
            continue;
        }
        if gap {
            out.push(' ');
            gap = false;
        }
        out.push(ch);
    }
    out
}

#[test]
fn the_mainline_quest_matches_the_specification_example() {
    let files = sample_inputs();
    let output = convert(&reader(&files));
    let act = squash(&file(&output, "Scripts/acts/pc18_quests_1.act"));
    let expected = "quest mainline_00 =\r\n\
\tdepends_on\t:\tpc18_e0_ph0123 & passed(start_game);\r\n\
\ttask\t\t:\ttalk(moru);\r\n\
\tstart_task\t:\ttalk(bartolomiu);\r\n\
\tend_task\t:\ttalk(bartolomiu);\r\n\
\tholder\t\t:\tbartolomiu;\r\n\
\tremind\t\t:\ton_talk(bartolomiu);\r\n\
\ton start\t:\tsay(bartolomiu,mainline_00_start) & addrec(mainline_00q,mainline_00_header,mainline_00_entry);\r\n\
\ton success\t:\tsay(bartolomiu,mainline_00_success) & exp(200) & eraserec(mainline_00q);\r\n\
\ton failure\t:\tsay(bartolomiu,mainline_00_failed) & exp(-100) & eraserec(mainline_00q);\r\n\
\ton remind\t:\tsay(bartolomiu,mainline_00_remind);\r\n\
\ton complons\t:\tsay(bartolomiu,mainline_00_passed) & exp(200) & eraserec(mainline_00q);\r\n\
\ton failons\t:\tsay(bartolomiu,mainline_00_failons) & alignment(player,syndicate,neutral) & eraserec(mainline_00q);\r\n\
.\r\n";
    assert!(act.contains(&squash(expected)), "{act}");
}

#[test]
fn a_holderless_autostart_quest_speaks_through_its_talk_target() {
    let files = sample_inputs();
    let output = convert(&reader(&files));
    let act = squash(&file(&output, "Scripts/acts/pc18_quests_1.act"));
    let expected = "quest job_join =\r\n\
\tdepends_on\t:\tpc18_e0_ph0123;\r\n\
\ttask\t\t:\ttalk(job);\r\n\
\ton success\t:\tsay(job,job_join_success) & add_hero(job);\r\n\
.\r\n";
    assert!(act.contains(&squash(expected)), "{act}");
}

#[test]
fn a_started_dependency_and_a_start_companion_use_the_running_counter() {
    let files = sample_inputs();
    let output = convert(&reader(&files));
    let act = squash(&file(&output, "Scripts/acts/pc18_quests_1.act"));
    // `quest(1_06_quest,started)` → ровно «идёт»; имя с цифры получает q_.
    assert!(act.contains(&squash(
        "depends_on\t:\tpc18_e0_ph0123 & pc18_run_q_1_06_quest = 1;"
    )));
    assert!(act.contains(&squash(
        "quest q_1_06_quest =\r\n\tdepends_on\t:\tpc18_e0_ph2;"
    )));
    assert!(act.contains(&squash("on start\t:\tinc(pc18_run_q_1_06_quest);")));
    // Start Bonus `add_hero(moru)` — временный спутник: уходит при сдаче и провале.
    assert!(act.contains(&squash(
        "on start\t:\tinc(pc18_run_samlee_03) & say(samlee,samlee_03_start) & add_hero(moru);"
    )));
    // Задание с `bring`: реплика Complete — ДО вопроса «отдать?» и изъятия (`sub_57B260`), то
    // есть в `on pre_success`; в `on success` реплики нет.
    assert!(act.contains(&squash(
        "on success\t:\tdec(pc18_run_samlee_03) & remove_hero(moru);"
    )));
    assert!(act.contains(&squash("on pre_success\t:\tsay(samlee,samlee_03_success);")));
    assert!(act.contains(&squash("task\t\t:\tbring(money500,samlee);")));
    let common = squash(&file(&output, "Scripts/acts/pc18_common.act"));
    assert!(common.contains(&squash("counter pc18_run_q_1_06_quest;")));
    assert!(common.contains(&squash("counter pc18_run_samlee_03;")));
    assert!(common.contains(&squash("strigger pc18_leave_e0_samlee_03_moru = episode(1) & pc18_run_samlee_03 = 1 : remove_hero(moru).")
    ));
    assert!(common.contains(&squash("condition pc18_e0_ph0123 = context(h_house,0) | context(h_house,1) | context(h_house,2) | context(h_house,3) | context(china_town,0) | context(china_town,1) | context(china_town,2) | context(china_town,3);")));
    assert!(common.contains(&squash(
        "condition pc18_e0_ph2 = context(h_house,2) | context(china_town,2);"
    )));
    assert!(common.contains(&squash("strigger pc18_leave_e0 = episode(1) : eraserec(start_gameq) & eraserec(mainline_00q) & eraserec(samlee_08q).")
    ));
}

/// `samlee_08`: Start и Complete — оба `add_hero(dinara)`. У game.exe она снимается (`sub_57B260`)
/// и спрашивается заново; `{ВЫВ ПОРТА}` решение владельца — спутник, которого награда берёт снова,
/// просто остаётся в отряде: ни снятия, ни повторного вопроса.
#[test]
fn a_start_companion_taken_again_by_the_reward_just_stays() {
    let files = sample_inputs();
    let output = convert(&reader(&files));
    let act = squash(&file(&output, "Scripts/acts/pc18_quests_1.act"));
    assert!(
        act.contains(&squash("on success\t:\tdec(pc18_run_samlee_08) & say(motty,samlee_08_success) & give(antishocker) & exp(300) & eraserec(samlee_08q);")),
        "{act}"
    );
}

#[test]
fn reward_typos_go_to_the_log_not_the_act() {
    let files = sample_inputs();
    let output = convert(&reader(&files));
    let act = file(&output, "Scripts/acts/pc18_quests_1.act");
    assert!(!act.contains("expirirnece"));
    assert!(output
        .log
        .lines()
        .iter()
        .any(|line| line.contains("samlee_03") && line.contains("expirirnece(100)")));
}

#[test]
fn messages_lose_the_voice_and_dashes_are_silent() {
    let files = sample_inputs();
    let output = convert(&reader(&files));
    let locale = file(&output, "Scripts/pol/locale.txt");
    assert!(locale.starts_with("sys_id\ttext\tsound\tdescription\r\n"));
    assert!(locale.contains("start_game_start\tЭй, парень\tquests/bartolomiu/b_01.wav\t\r\n"));
    // Passed message `-` — не показывается: ключа нет, и в акте нет say.
    assert!(!locale.contains("start_game_failons"));
    assert!(locale.contains("start_game_header\tРазговор с бомжом.\t\t\r\n"));
    assert!(locale.contains(
        "ss_e1_scene6_troy\tНу что скажешь, герой?\tscript_scenes/guard/ssphrase_01.wav\t\r\n"
    ));
    assert!(locale.contains("pc18_phr_1_street_trader_0_0\tХот доги\tunits/st/lazy_01.wav\t\r\n"));
    assert!(locale.contains("pc18_phr_1_street_trader_0_1\tПодходим\tunits/st/lazy_02.wav\t\r\n"));
}

#[test]
fn chatter_rows_carry_episode_phase_and_first_phrase() {
    let files = sample_inputs();
    let output = convert(&reader(&files));
    let table = file(&output, "Scripts/pol/random_phrases.txt");
    assert!(table.starts_with("sys_name\tphases\tphrases\tepisode\tfirst\r\n"));
    assert!(table.contains(
        "street_trader\t0\tpc18_phr_1_street_trader_0_0.pc18_phr_1_street_trader_0_1\t0\tpc18_phr_1_street_trader_first_0\r\n"
    ));
    assert!(!table.contains("entity_type"));
    // Прочерк в `first phrase` — фразы нет: ни ключа в таблице, ни строки в `locale.txt`.
    assert!(table.contains("guard\t0\tpc18_phr_1_guard_0_0\t0\t\r\n"));
    assert!(!file(&output, "Scripts/pol/locale.txt").contains("pc18_phr_1_guard_first"));
    assert!(output.log.lines().iter().any(|line| line.contains("guard")));
}

#[test]
fn names_come_from_the_table_columns() {
    let files = sample_inputs();
    let output = convert(&reader(&files));
    let locale2 = file(&output, "Scripts/pol/locale2.txt");
    assert!(locale2.contains("people.bartolomiu.name\tБартоломью\r\n"));
    assert!(locale2.contains("traders.samlee.name\tСам Ли\r\n"));
    assert!(locale2.contains("levels.prison.LevelName\tТюрьма\r\n"));
    assert!(
        !locale2.contains("без имени"),
        "строка без sys_name пропускается"
    );
}

#[test]
fn scene_rows_become_triggers_by_event_type() {
    let files = sample_inputs();
    let output = convert(&reader(&files));
    let act = file(&output, "Scripts/acts/pc18_sscenes.act");
    // Строка таблицы одноразовая: сыгранная сцена вычёркивает её (`sub_5B3990` → `sub_5B2410`).
    assert!(act.contains("\nstrigger pc18_ss_e0_0 = context(h_house) & on_talk(bartolomiu) & pc18_e0_ph0123 & pc18_guard_e1_scene1 : pc18_scene_e1_scene1."));
    assert!(
        !act.contains("\ntrigger "),
        "повторяемых триггеров сцен нет"
    );
    assert!(act.contains("strigger pc18_ss_e0_1 = context(lift) & episode(1) & pc18_guard_e1_finalvideo : pc18_scene_e1_finalvideo."));
    assert!(act.contains("strigger pc18_ss_e1_0 = passed(q_1_11_quest) & context(lift) & pc18_e1_ph0123 & pc18_guard_e2_scene2 : pc18_scene_e2_scene2."));
    assert!(!act.contains("scene9"), "имя вне фабрики — без триггера");
    assert!(output
        .log
        .lines()
        .iter()
        .any(|line| line.contains("scene9")));
}

#[test]
fn the_lift_table_gets_the_soldier_row() {
    let files = sample_inputs();
    let output = convert(&reader(&files));
    let lift = file(&output, "Scripts/spawn/lift.txt");
    assert!(lift.contains("police\t0\tlight_police\r\nsoldier\t\tsyndicate\t6\ts_a\t"));
}

#[test]
fn the_same_inputs_give_the_same_bytes() {
    let files = sample_inputs();
    let first = convert(&reader(&files));
    let second = convert(&reader(&files));
    assert_eq!(first.files, second.files);
}

/// Метка совпала — ничего не пишется; изменённый вход — пишется заново; первый кандидат, куда
/// нельзя писать, уступает следующему.
#[test]
fn the_stamp_skips_a_repeat_and_a_change_reconverts() {
    let root = std::env::temp_dir().join(format!("kdr-convert-pc18-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let dir = root.join(CONVERTED_DIR_NAME);
    let mut files = sample_inputs();
    let fp = fingerprint(&reader(&files));
    let first = ensure_in(std::slice::from_ref(&dir), fp, &reader(&files)).expect("записано");
    assert!(first.fresh);
    assert!(dir.join("Scripts/acts/pc18_quests_1.act").is_file());
    let stamp = fs::read(dir.join(STAMP_FILE)).expect("метка");

    // Повтор: метка совпала, файл, испорченный руками, не переписывается.
    fs::write(dir.join("Scripts/pol/locale.txt"), b"x").unwrap();
    let again = ensure_in(std::slice::from_ref(&dir), fp, &reader(&files)).expect("готово");
    assert!(!again.fresh);
    assert_eq!(fs::read(dir.join("Scripts/pol/locale.txt")).unwrap(), b"x");

    // Изменённый вход — новый отпечаток, перевод заново.
    files.insert(
        "scripts/logic/people.txt".to_owned(),
        text::encode("sys_name\tname\r\nlor\tЛор\r\n"),
    );
    let changed = fingerprint(&reader(&files));
    assert_ne!(changed, fp);
    let redone = ensure_in(std::slice::from_ref(&dir), changed, &reader(&files)).expect("записано");
    assert!(redone.fresh);
    assert_ne!(fs::read(dir.join(STAMP_FILE)).unwrap(), stamp);
    assert_ne!(fs::read(dir.join("Scripts/pol/locale.txt")).unwrap(), b"x");

    // Нельзя писать (на месте каталога — файл) — запасной кандидат.
    let blocked = root.join("blocked");
    fs::write(&blocked, b"file").unwrap();
    let fallback = root.join("fallback");
    let out = ensure_in(&[blocked, fallback.clone()], changed, &reader(&files)).expect("запасной");
    assert_eq!(out.dir, fallback);
    let _ = fs::remove_dir_all(&root);
}
