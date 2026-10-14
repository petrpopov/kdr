//! Сценарии на других играх движка (Власть Закона, КДР до ремастера) и меню ремастера: бин `kdr-harness` запускается
//! отдельным процессом со своим `KDR_GAME_DIR` (игра процесса одна, а тесты одного бинаря делят
//! процесс). Каталоги — по переменным `KDR_STOCK_DIR`, `KDR_PC18_DIR`, `KDR_GAME_DIR`
//! (`kdr_test_paths`); нет переменной или каталога — тест пропускается.
use std::path::{Path, PathBuf};
use std::process::Command;

const VZ_DIR: &str = kdr_test_paths::STOCK_DIR;
const PC18_DIR: &str = kdr_test_paths::PC18_DIR;
const REMASTER_DIR: &str = kdr_test_paths::GAME_DIR;

/// Прогон сценария на игре из переменной `game_var`: `(прошёл ли, весь вывод бина)`; `None` —
/// игры нет.
fn run_scenario(game_var: &str, scenario: &str) -> Option<(bool, String)> {
    run_scenario_with_out(game_var, scenario).map(|(ok, text, _)| (ok, text))
}

/// [`run_scenario`] плюс каталог вывода прогона (снимки сценария с относительным путём).
fn run_scenario_with_out(game_var: &str, scenario: &str) -> Option<(bool, String, PathBuf)> {
    let game_dir = kdr_test_paths::dir(game_var)?;
    let scenario_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("scenarios")
        .join(scenario);
    let out = std::env::temp_dir().join(format!(
        "kdr-harness-other-{}-{}",
        scenario.replace('/', "_"),
        std::process::id()
    ));
    let output = Command::new(env!("CARGO_BIN_EXE_kdr-harness"))
        .arg("run")
        .arg(&scenario_path)
        .arg("--out")
        .arg(&out)
        .env("KDR_GAME_DIR", &game_dir)
        .output()
        .expect("kdr-harness запускается");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    Some((output.status.success(), text, out))
}

/// Первый файл с именем `name` под `dir` (каталог сценария внутри `--out`).
fn find_file(dir: &Path, name: &str) -> Option<PathBuf> {
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(found) = find_file(&path, name) {
                return Some(found);
            }
        } else if path.file_name().is_some_and(|file| file == name) {
            return Some(path);
        }
    }
    None
}

/// ВЗ: правки КДР (`kdrport_update/kdr/`, там свой `trigger inc_nturns`) к ВЗ не подключаются,
/// счётчик ходов растёт один раз за начало хода. До разделения `kdrport_update` по играм строк
/// было две.
#[test]
fn power_of_law_counts_a_turn_once() {
    let Some((ok, log)) = run_scenario(VZ_DIR, "vz/vz_turn_counter.kdr") else {
        return;
    };
    assert!(ok, "сценарий провален:\n{log}");
    assert!(
        log.contains("Власть Закона"),
        "игра определена как ВЗ:\n{log}"
    );
    assert_eq!(
        log.matches("trigger inc_nturns fired").count(),
        1,
        "inc_nturns срабатывает один раз за начало хода"
    );
}

/// ВЗ, новая игра на pd_5floor: стартовый `add_hero(player)` вопроса «Взять Кэти в команду?» не
/// задаёт — у `player` `cannot_dismiss = yes`, байт `+108` нулевой, `sub_5C62E0` вступает без окна.
#[test]
fn power_of_law_new_game_takes_katie_without_asking() {
    let Some((ok, log)) = run_scenario(VZ_DIR, "vz/vz_new_game_katie_joins.kdr") else {
        return;
    };
    assert!(ok, "сценарий провален:\n{log}");
    assert!(
        log.contains("add_hero(player) -- без вопроса (cannot_dismiss"),
        "вступление без окна:\n{log}"
    );
    assert!(
        log.contains("act hero_joined(player)"),
        "hero(player) поднят:\n{log}"
    );
}

/// ВЗ, pd_5floor: дверь `armory_door` рядом с Кэти (`Use=uo_autodoor` с заглавной) открывается
/// кликом — свойства читаются без учёта регистра, как `ReadVars` (`tolower` ключа и значения).
#[test]
fn power_of_law_capitalised_door_opens() {
    let Some((ok, log)) = run_scenario(VZ_DIR, "vz/vz_pd_5floor_armory_door.kdr") else {
        return;
    };
    assert!(ok, "сценарий провален:\n{log}");
    assert!(
        log.contains("click object \"armory_door\" at hex 10844 -- cursor manager Use"),
        "курсор над дверью — «использовать»:\n{log}"
    );
}

/// ВЗ, pd_5floor: решётка шахты вокруг стеклянной комнаты (`met_constr`) не залита красно-белой
/// полосой `run_eff01`. Полоса лежит на второй стадии устройства в проходе маски
/// (`sub_4B36B0` → `sub_4B4980`, `BLENDTEXTUREALPHA`, альфа — произведение, проверка альфы маски)
/// и видна только огоньками; своим проходом (альфа 255) она красила всю поверхность. Замер кадра
/// сверху: до правки красного и белого в окне шахты 21%, после — меньше 0.1%.
#[test]
fn power_of_law_shaft_lights_stay_on_the_mask() {
    let Some((ok, log, out)) = run_scenario_with_out(VZ_DIR, "vz/vz_shaft_lights.kdr") else {
        return;
    };
    assert!(ok, "сценарий провален:\n{log}");
    let path = find_file(&out, "vz_shaft_lights.png").expect("снимок сценария");
    let decoder = png::Decoder::new(std::fs::File::open(&path).expect("снимок открывается"));
    let mut reader = decoder.read_info().expect("заголовок PNG");
    let mut pixels = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut pixels).expect("кадр PNG");
    let channels = info.color_type.samples();
    let (width, height) = (info.width as usize, info.height as usize);
    // Окно шахты в кадре 1280×720 позы сценария, пересчитанное на фактический размер снимка.
    let (x0, x1) = (width * 340 / 1280, width * 560 / 1280);
    let (y0, y1) = (height * 120 / 720, height * 340 / 720);
    let (mut total, mut loud) = (0usize, 0usize);
    for y in y0..y1 {
        for x in x0..x1 {
            let at = (y * width + x) * channels;
            let (r, g, b) = (pixels[at], pixels[at + 1], pixels[at + 2]);
            total += 1;
            let red = r > 200 && g < 80 && b < 80;
            let white = r > 230 && g > 230 && b > 230;
            if red || white {
                loud += 1;
            }
        }
    }
    let share = loud as f64 / total as f64;
    assert!(
        share < 0.01,
        "решётка шахты залита красно-белым: {:.1}% окна ({})",
        share * 100.0,
        path.display()
    );
    let _ = std::fs::remove_dir_all(&out);
}

/// КДР 1.8: штурм `specops`/`armored_vechicle` из `__sys.act` ремастера на h_house не
/// запускается — правки КДР к 1.8 не подключаются; очки хода есть (`kdrport_update/pc18/`),
/// герой ходит по клику и тратит их.
#[test]
fn preremaster_h_house_walks_and_has_no_remaster_assault() {
    let Some((ok, log)) = run_scenario(PC18_DIR, "pc18/pc18_h_house_walk.kdr") else {
        return;
    };
    assert!(ok, "сценарий провален:\n{log}");
    assert!(log.contains("1.8"), "игра определена как 1.8:\n{log}");
    assert!(
        !log.contains("specops") && !log.contains("armored_vechicle"),
        "чужой штурм ремастера на 1.8"
    );
}

/// КДР ремастер (любая версия, в том числе 2.1): меню, новая игра, h_house. Игра определена как
/// ремастер; все шрифты экранов (у 2.1 — и новые `mila_s_n`/`smallest_n`/`smallest_nt`) читаются.
#[test]
fn remaster_starts_a_new_game() {
    let Some((ok, log)) = run_scenario(REMASTER_DIR, "kdr21/kdr21_new_game.kdr") else {
        return;
    };
    assert!(ok, "сценарий провален:\n{log}");
    assert!(
        log.contains("ремастер"),
        "игра определена как ремастер:\n{log}"
    );
    assert!(
        !log.contains("interface font"),
        "шрифт интерфейса не прочитан:\n{log}"
    );
}

/// КДР 1.8 вне боя (`-sandbox`): очки хода видны, герой ходит по клику, очки не тратятся.
#[test]
fn preremaster_sandbox_walks_with_move_points_shown() {
    let Some((ok, log)) = run_scenario(PC18_DIR, "pc18/pc18_h_house_walk_sandbox.kdr") else {
        return;
    };
    assert!(ok, "сценарий провален:\n{log}");
}

/// YOLO «статистика игры» на фракциях ВЗ: убийство Кэти засчитано в подкоманду `htpd`, убийство полицейского полицейским — нет.
#[test]
fn power_of_law_game_stats_count_a_squad_kill() {
    let Some((ok, log)) = run_scenario(VZ_DIR, "vz/vz_game_stats_kill.kdr") else {
        return;
    };
    assert!(ok, "сценарий провален:\n{log}");
}

/// YOLO «статистика игры» на данных 1.8: человек и робот (`tech.txt` 1.8, `type = robot`) идут в свои группы.
#[test]
fn preremaster_game_stats_count_a_human_and_a_robot() {
    let Some((ok, log)) = run_scenario(PC18_DIR, "pc18/pc18_game_stats_kill.kdr") else {
        return;
    };
    assert!(ok, "сценарий провален:\n{log}");
}

/// КДР 1.8: переводчик старых таблиц (`kdrport_converted/`) — имя героя из колонки `name`
/// `people.txt`, Бартоломью выдаёт задание `start_game` репликой из `quests_1.txt`.
#[test]
fn preremaster_bartolomiu_gives_the_converted_quest() {
    let Some((ok, log)) = run_scenario(PC18_DIR, "pc18/pc18_h_house_quest.kdr") else {
        return;
    };
    assert!(ok, "сценарий провален:\n{log}");
    assert!(
        log.contains("kdr convert 1.8"),
        "слой перевода подключён:\n{log}"
    );
}

/// КДР 1.8: сцена `Episode1::Scene1` (`kdrport_update/pc18/Scripts/acts/pc18_scenes.act`) — герой
/// бежит к клетке (8,15), камера ведёт его, сцена уводит отряд на china_town.
#[test]
fn preremaster_e1_scene1_runs_to_the_cage_and_leaves_for_china_town() {
    let Some((ok, log)) = run_scenario(PC18_DIR, "pc18/pc18_e1_scene1.kdr") else {
        return;
    };
    assert!(ok, "сценарий провален:\n{log}");
    assert!(log.contains("run(player,8,15)"), "бег к клетке:\n{log}");
}

/// КДР 1.8: пролёт `Camera01` из `models/prison.cameras` (сцена `Episode2::Scene1`) — камера идёт
/// по ключам файла его длину и отпускается.
#[test]
fn preremaster_prison_plays_camera01() {
    let Some((ok, log)) = run_scenario(PC18_DIR, "pc18/pc18_prison_camera01.kdr") else {
        return;
    };
    assert!(ok, "сценарий провален:\n{log}");
    assert!(
        log.contains("camspline(Camera01, 0)"),
        "пролёт поставлен:\n{log}"
    );
    // `CamSplineAct` (`sub_631F90`/`sub_632150`): на время пролёта видны все этажи, на конце —
    // прежнее (на входе в уровень — только нижний).
    let shown = log.find("floors All (camspline)").expect("крыши на пролёт");
    let back = log
        .find("floors GroundOnly (camspline)")
        .expect("крыши снова сняты");
    assert!(shown < back, "сначала показ, потом возврат");
}

/// КДР 1.8: пути `LVLSPL` `china_town` читаются при загрузке карты и режутся на куски клеток.
#[test]
fn preremaster_china_town_reads_its_bus_routes() {
    let Some((ok, log)) = run_scenario(PC18_DIR, "pc18/pc18_china_town_routes.kdr") else {
        return;
    };
    assert!(ok, "сценарий провален:\n{log}");
    for route in ["train01", "train02"] {
        assert!(
            log.contains(&format!("LVLSPL {route} -- ")),
            "путь {route}:\n{log}"
        );
    }
}

/// КДР 1.8: автобусы `china_town` ездят по своим маршрутам `LVLSPL` узлом `BusNode` порта. Два тела
/// `city_bus_02` — разные маршруты (метки `china_train1/2` → `bus(train01)`/`bus(train02)`):
/// каждое ставится на свой путь и едет по клеткам своего куска.
#[test]
fn preremaster_china_town_buses_drive_their_routes() {
    let Some((ok, log)) = run_scenario(PC18_DIR, "pc18/pc18_china_town_bus.kdr") else {
        return;
    };
    assert!(ok, "сценарий провален:\n{log}");
    assert_eq!(
        log.matches("placed on its route at").count(),
        2,
        "оба автобуса на маршрутах:\n{log}"
    );
    let moves: Vec<&str> = log
        .lines()
        .filter(|line| line.contains("MOVE body") && line.contains("city_bus_02"))
        .collect();
    let bodies: std::collections::BTreeSet<&str> = moves
        .iter()
        .filter_map(|line| line.split("MOVE body ").nth(1)?.split(' ').next())
        .collect();
    assert_eq!(bodies.len(), 2, "едут оба автобуса:\n{}", moves.join("\n"));
    assert!(
        !log.contains("SimpleBusRoute:"),
        "автобус не сходит с маршрута:\n{log}"
    );
}

/// КДР 1.8, `Episode2::Scene2` на lift: Том уходит с уровня, шесть солдат сцены идут шагом к
/// шести клеткам вокруг игрока (`kdr_surround`) и поворачиваются к нему (`kdr_face`).
#[test]
fn preremaster_lift_e2_scene2_soldiers_surround_the_player() {
    let Some((ok, log)) = run_scenario(PC18_DIR, "pc18/pc18_lift_e2_scene2.kdr") else {
        return;
    };
    assert!(ok, "сценарий провален:\n{log}");
    assert!(
        log.contains("disappear(tom) -- 1 body(ies)"),
        "Том ушёл:\n{log}"
    );
    assert!(
        log.contains("kdr_vanish(tom) -- в списке убитых торговцев"),
        "лавка Тома больше не ставится:\n{log}"
    );
    let walks = log
        .lines()
        .filter(|line| line.contains("MOVE body") && line.contains("\"soldier\""))
        .count();
    assert!(walks >= 6, "шесть солдат идут шагом ({walks}):\n{log}");
    assert!(
        log.contains("kdr_face(soldier) -> 6 body(ies) turned"),
        "солдаты повернулись к игроку:\n{log}"
    );
}

/// КДР 1.8, `Episode3::Scene2` на radar: пять specops сцены — и только они — на клетках
/// `(54 + i / 5, 34 + i % 5)` (`kdr_place`).
#[test]
fn preremaster_radar_e3_scene2_places_the_scene_specops() {
    let Some((ok, log)) = run_scenario(PC18_DIR, "pc18/pc18_radar_e3_scene2.kdr") else {
        return;
    };
    assert!(ok, "сценарий провален:\n{log}");
    assert!(
        log.contains("kdr_place(specops,54,34) -> 5 body(ies) placed"),
        "поставлены пять тел сцены:\n{log}"
    );
}

/// КДР 1.8, `Episode3::Scene3` на cybercenter: gem гибнет без виновника (`sub_53C630(gem, 0)`).
#[test]
fn preremaster_cybercenter_e3_scene3_destroys_gem() {
    let Some((ok, log)) = run_scenario(PC18_DIR, "pc18/pc18_cybercenter_e3_scene3.kdr") else {
        return;
    };
    assert!(ok, "сценарий провален:\n{log}");
    assert!(log.contains("act die(gem)"), "die(gem):\n{log}");
}

/// КДР 1.8 сквозь этапы 6–7: разговор с Бартоломью — реплика выдачи `start_game` (переводчик), затем
/// триггер сцены переводчика (`pc18_sscenes.act`) и сцена `Episode1::Scene1` ручного файла: бег к
/// клетке и уход на china_town.
#[test]
fn preremaster_talk_to_bartolomiu_plays_e1_scene1_after_the_quest_line() {
    let Some((ok, log)) = run_scenario(PC18_DIR, "pc18/pc18_h_house_e1_scene1_talk.kdr") else {
        return;
    };
    assert!(ok, "сценарий провален:\n{log}");
    assert!(
        log.contains("trigger pc18_ss_e0_0 fired"),
        "триггер сцены:\n{log}"
    );
    let line = log
        .find("say(bartolomiu,start_game_start) --")
        .expect("реплика выдачи");
    let run = log.find("act run(player,8,15)").expect("бег к клетке");
    assert!(line < run, "реплика задания раньше сцены");
}

/// КДР 1.8: «первая фраза» (`FirstPhraseDrv`) — приказ идти не исполняется, пока видимый с места
/// Бартоломью не повернётся и не заговорит; разговор тот же, что по клику: выдача `start_game`, затем
/// сцена `Episode1::Scene1`.
#[test]
fn preremaster_first_phrase_stops_the_walk_and_starts_the_talk() {
    let Some((ok, log)) = run_scenario(PC18_DIR, "pc18/pc18_h_house_first_phrase.kdr") else {
        return;
    };
    assert!(ok, "сценарий провален:\n{log}");
    assert!(
        log.contains("первая фраза: ходок") && log.contains("(sub_57EEE0)"),
        "наблюдатель и разговор вида 2:\n{log}"
    );
}

/// КДР 1.8: сцена `Episode1::Scene1` — только на первом разговоре с Бартоломью (строка таблицы
/// сцен одноразовая, как вычёркивание `sub_5B3990` → `sub_5B2410` у `game.exe`).
#[test]
fn preremaster_e1_scene1_plays_on_the_first_talk_only() {
    let Some((ok, log)) = run_scenario(PC18_DIR, "pc18/pc18_h_house_e1_scene1_once.kdr") else {
        return;
    };
    assert!(ok, "сценарий провален:\n{log}");
    assert_eq!(
        log.matches("trigger pc18_ss_e0_0 fired").count(),
        1,
        "строка сцены сработала один раз:\n{log}"
    );
}

/// КДР 1.8: дверь к Сам Ли, открытая кликом, открыта и на следующем заходе на china_town
/// (`levels.dat` `game.exe`: `sub_501400` пишет открытость на уходе, `sub_516B80` ставит на входе).
#[test]
fn preremaster_a_clicked_door_stays_open_for_the_next_visit() {
    let Some((ok, log)) = run_scenario(PC18_DIR, "pc18/pc18_china_town_door_stays_open.kdr") else {
        return;
    };
    assert!(ok, "сценарий провален:\n{log}");
    assert!(
        log.contains("open as left last visit"),
        "дверь открыта входом:\n{log}"
    );
}

/// КДР 1.8: ворота тюрьмы, выбитые гранатой, выбиты и на следующем заходе на prison
/// (`game.exe`: взрыв пишет имя в множество разрушенных `sub_518CC0`, `levels.dat` уносит его,
/// вход снимает объект `sub_501400` → `sub_4AA0D0`).
#[test]
fn preremaster_a_blown_gate_stays_open_for_the_next_visit() {
    let Some((ok, log)) = run_scenario(PC18_DIR, "pc18/pc18_prison_blown_gate_stays_open.kdr")
    else {
        return;
    };
    assert!(ok, "сценарий провален:\n{log}");
    assert!(
        log.contains("restored destroyed object \"door_entr_01\""),
        "ворота сняты входом:\n{log}"
    );
}

/// КДР 1.8: курсор над мирным NPC — «использовать» и имя тела подсказкой (шрифт `Cursors.txt`
/// по правилу `game.exe`: первая строка).
#[test]
fn preremaster_cursor_over_a_civilian_names_him() {
    let Some((ok, log)) = run_scenario(PC18_DIR, "pc18/pc18_h_house_cursor_hint.kdr") else {
        return;
    };
    assert!(ok, "сценарий провален:\n{log}");
    assert!(
        log.contains("manager=Use kind=Some(CanUse)"),
        "курсор «использовать»:\n{log}"
    );
}

/// КДР 1.8, замечание владельца «точность всегда 0»: пробежка вне боя точность не снимает
/// (писатель канала `sub_518C80` пишет только в бою), на листе остаётся база `people.txt`.
#[test]
fn preremaster_running_outside_combat_keeps_accuracy() {
    let Some((ok, log)) = run_scenario(PC18_DIR, "pc18/pc18_run_accuracy_peace.kdr") else {
        return;
    };
    assert!(ok, "сценарий провален:\n{log}");
}

/// КДР 1.8: «Помощник» `game.exe` — новая игра открывает `new_game`, за ним подсказку игровой
/// формы `game_menu`; `ok` и клавиши закрывают, закрытое не возвращается, F1 на тактическом
/// экране повторяет подсказку формы, журнал показывает свою один раз.
#[test]
fn preremaster_helper_shows_its_hints_once_and_closes() {
    let Some((ok, log)) = run_scenario(PC18_DIR, "pc18/pc18_helper.kdr") else {
        return;
    };
    assert!(ok, "сценарий провален:\n{log}");
    assert_eq!(
        log.matches("помощник new_game (строка 2) показан").count(),
        1,
        "`new_game` ровно один раз:\n{log}"
    );
}

/// КДР 1.8, замечание владельца: окно «Помощника» поверх бойца не делает курсор «активным»
/// (`sub_4BA970`: `sub_4D5F30(0, …)` перед вложенным циклом — стрелка без подсказок), клик в мир
/// под окном не проходит; то же под вопросом «выйти на уровень?».
#[test]
fn preremaster_helper_window_blinds_the_world_cursor() {
    let Some((ok, log)) = run_scenario(PC18_DIR, "pc18/pc18_helper_modal_cursor.kdr") else {
        return;
    };
    assert!(ok, "сценарий провален:\n{log}");
}

/// Власть Закона: у `kdgame.exe` 1.64 «Помощника» нет — ни одного окна даже с живыми окнами.
#[test]
fn power_of_law_has_no_helper() {
    let Some((ok, log)) = run_scenario(VZ_DIR, "vz/vz_no_helper.kdr") else {
        return;
    };
    assert!(ok, "сценарий провален:\n{log}");
    assert!(!log.contains("помощник"), "окно помощника у ВЗ:\n{log}");
}

/// КДР 1.8, замечание владельца 1: сдача предмета — реплика Complete ДО вопроса «отдать?» и
/// изъятия (`sub_57B260` → `sub_57B0F0`); переводчик кладёт её в `on pre_success`.
#[test]
fn preremaster_bring_says_its_line_before_taking_the_item() {
    let Some((ok, log)) = run_scenario(PC18_DIR, "pc18/pc18_china_town_bring_order.kdr") else {
        return;
    };
    assert!(ok, "сценарий провален:\n{log}");
    let said = log
        .find("say(samlee,samlee_00_success) --")
        .expect("реплика сдачи прозвучала");
    let taken = log
        .find("bring money500 -> samlee -- предмет взят")
        .expect("деньги взяты");
    assert!(said < taken, "реплика раньше изъятия:\n{log}");
}

/// КДР 1.8, замечание владельца 2: Мору и Томас, ушедшие в сцене `Episode1::Scene7`, больше не
/// расставляются (`sub_5B03E0`: список убитых героев, затем снятие) — ни на freezone, ни на
/// china_town.
#[test]
fn preremaster_e1_scene7_leavers_never_come_back() {
    let Some((ok, log)) = run_scenario(PC18_DIR, "pc18/pc18_freezone_e1_scene7_vanish.kdr") else {
        return;
    };
    assert!(ok, "сценарий провален:\n{log}");
}

/// КДР 1.8, сцена `Episode1::Scene6`: chill подходит к troy, даже когда игрок стоит на прежнем
/// фиксированном гексе подхода (54,70) — `kdr_runto` к свободному соседу troy (`sub_5AF450`).
#[test]
fn preremaster_e1_scene6_chill_walks_up_to_troy() {
    let Some((ok, log)) = run_scenario(PC18_DIR, "pc18/pc18_cityhall_e1_scene6.kdr") else {
        return;
    };
    assert!(ok, "сценарий провален:\n{log}");
    assert!(
        log.contains("kdr_runto(chill, Body(\"troy\")) -> body #"),
        "chill пошёл к troy:\n{log}"
    );
}

/// КДР 1.8, замечание владельца 5: заставки `buka`/`mistland`/`intro` и ролик новой игры
/// `e1_1.bik` (`sub_4C7910`, `sub_4D4100`) открываются — не имена kdgame.
#[test]
fn preremaster_films_open() {
    let Some((ok, log)) = run_scenario(PC18_DIR, "pc18/pc18_films.kdr") else {
        return;
    };
    assert!(ok, "сценарий провален:\n{log}");
    assert!(!log.contains("не открылся"), "ролик не открылся:\n{log}");
}

/// КДР 1.8, замечание владельца 4: шкафы кабинета Стрима (`command`, `HTCase07/08`, повёрнуты на
/// 90°) видны лицевой стороной с ящиками. Нормали `.bsp` лежат в осях объекта; без поворота в
/// мировые порт отсекал лицевую сторону, и сквозь шкаф была видна красная стена.
#[test]
fn preremaster_command_cabinets_show_their_fronts() {
    let Some((ok, log, out)) = run_scenario_with_out(PC18_DIR, "pc18/pc18_command_cabinets.kdr")
    else {
        return;
    };
    assert!(ok, "сценарий провален:\n{log}");
    let path = find_file(&out, "pc18_command_cabinets.png").expect("снимок сценария");
    let decoder = png::Decoder::new(std::fs::File::open(&path).expect("снимок открывается"));
    let mut reader = decoder.read_info().expect("заголовок PNG");
    let mut pixels = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut pixels).expect("кадр PNG");
    let channels = info.color_type.samples();
    let (width, height) = (info.width as usize, info.height as usize);
    // Окно шкафа в кадре 1280×720 позы сценария.
    let (x0, x1) = (width * 20 / 1280, width * 180 / 1280);
    let (y0, y1) = (height * 120 / 720, height * 260 / 720);
    let (mut total, mut red) = (0usize, 0usize);
    for y in y0..y1 {
        for x in x0..x1 {
            let at = (y * width + x) * channels;
            let (r, g, b) = (pixels[at], pixels[at + 1], pixels[at + 2]);
            total += 1;
            if r > 120 && g < 90 && b < 90 {
                red += 1;
            }
        }
    }
    let share = red as f64 / total as f64;
    assert!(
        share < 0.2,
        "сквозь шкаф видна красная стена: {:.1}% окна ({})",
        share * 100.0,
        path.display()
    );
    let _ = std::fs::remove_dir_all(&out);
}
