//! Штурм тюрьмы (`__sys.act:412-418`): три ветки отряда на одном `prison_storm_started = 1`.
//! Вопрос: при отряде «Джером + Джоб/Тони» играет одна сцена или две?
//!
//! `{ВЫВ}` две, друг за другом, и порт совпадает с оригиналом. `strigger` срабатывает на
//! ВОСХОДЯЩЕМ фронте всего условия (`0x6265D0`), а не «пока истинно»; `remove_hero(jerom)` в акте
//! Джерома — это `sub_5C71A0` → `sub_5287F0(тело, 8)`: сторона меняется (`sub_518F80`) и СРАЗУ
//! (`sub_54B1B0` → `sub_50F660`, обход подписчиков без очереди) уходит событие состава, на которое
//! `sub_62D510` перечитывает сторону. `nohero(jerom)` становится истинным, а счётчик
//! `prison_storm_started` ещё 1 (`inc` стоит ПОСЛЕ акта), поэтому условие ветки Джоба получает
//! фронт и её акт встаёт в очередь за актом Джерома; ни сцена, ни `strigger` другие триггеры не
//! блокируют (планировщик `sub_5C27D0` гоняет лишь голову очереди, постановку не фильтрует).
//! Тест `unpatched_*` фиксирует это поведение оригинала. Данные КДР исправлены
//! (`kdrport_update/kdr/Scripts/acts/__sys.act`: `inc` ПЕРЕД актом), на исправленных играет ровно одна сцена.

use kdgame::logic::pol::runtime::PolRuntime;
use kdgame::logic::pol::world::NoWorld;

/// Выжимка `__sys.act:412-418`: условия веток дословно, кроме `nturns`/`started`/`alive`; акты
/// сжаты до `remove_hero` → пауза → `force_add_hero`, как в оригинале.
const PRISON: &str = "\
counter prison_storm_started;
counter prison_enter_scnc;
strigger go = context(prison) & prison_storm_started = 0 & (hero(jerom) | hero(tony) | hero(job)) : inc(prison_storm_started).
strigger enter = on_use(gate) : inc(prison_enter_scnc).
strigger prison_jerom_trigger_a = context(prison) & prison_storm_started = 1 & prison_enter_scnc = 1 & hero(jerom) : prison_jerom_act_a & inc(prison_storm_started).
strigger prison_tony_trigger_a = context(prison) & prison_storm_started = 1 & prison_enter_scnc = 1 & nohero(jerom) & hero(tony) : prison_tony_act_a & inc(prison_storm_started).
strigger prison_job_trigger_a = context(prison) & prison_storm_started = 1 & prison_enter_scnc = 1 & nohero(jerom) & nohero(tony) & hero(job) : prison_job_act_a & inc(prison_storm_started).
prison_jerom_act_a = sscene(remove_hero(jerom) & wait(3) & force_add_hero(jerom) & wait(2));
prison_tony_act_a = sscene(remove_hero(tony) & wait(3) & force_add_hero(tony) & wait(2));
prison_job_act_a = sscene(remove_hero(job) & wait(3) & force_add_hero(job) & wait(2));
";

/// Какие `prison_*_trigger_a` сыграли при отряде `squad` (кроме героя игрока).
fn played(squad: &[&str], patched: bool) -> Vec<String> {
    let mut text = PRISON.to_owned();
    if patched {
        // Та же правка, что во внешнем `kdrport_update/kdr/Scripts/acts/__sys.act`, на выжимке.
        text = text
            .replace(
                "counter prison_storm_started;",
                "counter prison_storm_started; counter prison_scene_played;",
            )
            .replace(
                "& prison_storm_started = 1 &",
                "& prison_storm_started = 1 & prison_scene_played = 0 &",
            )
            .replace(": prison_", ": inc(prison_scene_played) & prison_");
    }
    let bytes = text.into_bytes();
    let mut runtime = PolRuntime::from_sources(vec![("__sys.act".to_owned(), bytes)]);
    let mut world = NoWorld;
    let mut heroes: Vec<String> = vec!["player".to_owned()];
    heroes.extend(squad.iter().map(|s| (*s).to_owned()));
    runtime.enter_level("prison", 0, &heroes);
    for _ in 0..4 {
        runtime.tick(0.5, &mut world);
    }
    runtime.object_used("gate", None);
    for _ in 0..200 {
        runtime.tick(0.5, &mut world);
    }
    runtime
        .fired()
        .iter()
        .filter(|n| n.starts_with("prison_") && n.ends_with("_a"))
        .cloned()
        .collect()
}

#[test]
fn a_lone_squad_member_plays_only_his_own_branch() {
    for patched in [false, true] {
        assert_eq!(played(&["job"], patched), ["prison_job_trigger_a"]);
        assert_eq!(played(&["tony"], patched), ["prison_tony_trigger_a"]);
        assert_eq!(played(&["jerom"], patched), ["prison_jerom_trigger_a"]);
    }
}

#[test]
fn unpatched_jerom_and_job_play_two_branches_in_a_row() {
    assert_eq!(
        played(&["jerom", "job"], false),
        ["prison_jerom_trigger_a", "prison_job_trigger_a"]
    );
}

#[test]
fn unpatched_jerom_and_tony_play_two_branches_in_a_row() {
    assert_eq!(
        played(&["jerom", "tony"], false),
        ["prison_jerom_trigger_a", "prison_tony_trigger_a"]
    );
}

#[test]
fn patched_every_combination_plays_one_scene_for_the_first_hero() {
    assert_eq!(played(&["jerom", "job"], true), ["prison_jerom_trigger_a"]);
    assert_eq!(played(&["jerom", "tony"], true), ["prison_jerom_trigger_a"]);
    assert_eq!(played(&["tony", "job"], true), ["prison_tony_trigger_a"]);
    assert_eq!(
        played(&["jerom", "tony", "job"], true),
        ["prison_jerom_trigger_a"]
    );
}
