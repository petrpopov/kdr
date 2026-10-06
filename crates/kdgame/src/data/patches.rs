//! Исправления ДАННЫХ КДР: правки текста файлов игры при загрузке, без вмешательства в код движка.
//!
//! КДР — data-мод стока 1.64, ошибки в его данных родные; движок PoL обязан вести себя как
//! оригинал, поэтому ошибку в скрипте чиним в самом скрипте, а не в движке. Каждая правка — запись
//! [`DataPatch`] с описанием ошибки; точное совпадение `find` обязательно (иначе правка не
//! применяется и в stderr идёт предупреждение: данные не те, что ожидались). Перечень правок и
//! отличия от оригинала — `KNOWN_DIVERGENCES.md`, раздел «Исправления данных».

/// Одна правка файла: список замен `find` (ASCII, первое вхождение) → `replace`.
pub struct DataPatch {
    /// Имя файла в нижнем регистре, как его видит загрузчик скриптов.
    pub file: &'static str,
    /// Что за ошибка в данных и что правим.
    pub description: &'static str,
    pub replacements: &'static [(&'static str, &'static str)],
}

/// Штурм тюрьмы: `inc(prison_storm_started)` стоит ПОСЛЕ акта, акт делает `remove_hero(X)`, и
/// `nohero(X)` даёт фронт ветке следующего героя при ещё живом `prison_storm_started = 1`, так
/// что играют две сцены. Сам `prison_storm_started` двигать нельзя: `_doors.act` ждёт `= 1` на
/// время сцены (иначе `kill(gate_N)` внутри неё откроет двери второй раз). Поэтому заводим
/// отдельный счётчик `prison_scene_played`: акт увеличивает его ПЕРВЫМ, все шесть веток требуют
/// `= 0`. Порядок Джером > Тони > Джоб остаётся как в скрипте (его задают `nohero(...)`).
pub const PATCHES: &[DataPatch] = &[DataPatch {
    file: "__sys.act",
    description: "prison storm: one scene per storm, not one per squad hero",
    replacements: &[
        ("counter prison_storm_started;", "counter prison_storm_started; counter prison_scene_played;"),
        ("prison_jerom_trigger_a = context(prison) & prison_storm_started = 1", "prison_jerom_trigger_a = context(prison) & prison_storm_started = 1 & prison_scene_played = 0"),
        (": prison_jerom_act_a & inc(prison_storm_started)", ": inc(prison_scene_played) & prison_jerom_act_a & inc(prison_storm_started)"),
        ("prison_jerom_trigger_b = context(prison) & prison_storm_started = 1", "prison_jerom_trigger_b = context(prison) & prison_storm_started = 1 & prison_scene_played = 0"),
        (": prison_jerom_act_b & inc(prison_storm_started)", ": inc(prison_scene_played) & prison_jerom_act_b & inc(prison_storm_started)"),
        ("prison_tony_trigger_a = context(prison) & prison_storm_started = 1", "prison_tony_trigger_a = context(prison) & prison_storm_started = 1 & prison_scene_played = 0"),
        (": prison_tony_act_a & inc(prison_storm_started)", ": inc(prison_scene_played) & prison_tony_act_a & inc(prison_storm_started)"),
        ("prison_tony_trigger_b = context(prison) & prison_storm_started = 1", "prison_tony_trigger_b = context(prison) & prison_storm_started = 1 & prison_scene_played = 0"),
        (": prison_tony_act_b & inc(prison_storm_started)", ": inc(prison_scene_played) & prison_tony_act_b & inc(prison_storm_started)"),
        ("prison_job_trigger_a = context(prison) & prison_storm_started = 1", "prison_job_trigger_a = context(prison) & prison_storm_started = 1 & prison_scene_played = 0"),
        (": prison_job_act_a & inc(prison_storm_started)", ": inc(prison_scene_played) & prison_job_act_a & inc(prison_storm_started)"),
        ("prison_job_trigger_b = context(prison) & prison_storm_started = 1", "prison_job_trigger_b = context(prison) & prison_storm_started = 1 & prison_scene_played = 0"),
        (": prison_job_act_b & inc(prison_storm_started)", ": inc(prison_scene_played) & prison_job_act_b & inc(prison_storm_started)"),
    ],
}];

/// Применить к файлу `file` (имя в нижнем регистре) все его правки; возвращает исправленные байты.
#[must_use]
pub fn apply(file: &str, bytes: Vec<u8>) -> Vec<u8> {
    apply_with(PATCHES, file, bytes)
}

/// То же по произвольному списку (для проверки самого механизма).
#[must_use]
pub fn apply_with(patches: &[DataPatch], file: &str, mut bytes: Vec<u8>) -> Vec<u8> {
    for patch in patches.iter().filter(|p| p.file == file) {
        for (find, replace) in patch.replacements {
            match find_bytes(&bytes, find.as_bytes()) {
                Some(at) => {
                    bytes.splice(at..at + find.len(), replace.bytes());
                }
                None => eprintln!(
                    "kdr data patch ({}): `{find}` not found in {file}, replacement skipped",
                    patch.description
                ),
            }
        }
    }
    bytes
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_once_and_only_in_named_file() {
        let patches = [DataPatch {
            file: "a.act",
            description: "t",
            replacements: &[("x & y", "y & x")],
        }];
        assert_eq!(
            apply_with(&patches, "a.act", b"q x & y z x & y".to_vec()),
            b"q y & x z x & y"
        );
        assert_eq!(apply_with(&patches, "b.act", b"x & y".to_vec()), b"x & y");
    }
}
