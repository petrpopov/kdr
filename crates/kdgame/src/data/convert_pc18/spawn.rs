//! Строки spawn-таблиц, которых сценам 1.8 не хватает (раздел 7.y спецификации). Таблица — целый
//! файл, поэтому переводчик пишет `Scripts/spawn/<карта>.txt` = файл 1.8 + строки: ручной файл в
//! `kdrport_update/pc18/` заменил бы таблицу пользователя целиком.
//!
//! E2 scene2 (предательство Тома, lift) {ПСК sub_5B7710}: шесть тел `people.txt` `soldier` в зоне
//! `syndicate`, у каждого `penta2` с 28 `standart_police_shell`, патроны
//! `advanced_police_shell`/`shock_police_shell`/`light_police_shell`, `fiery_grenade`, импланты
//! `strength_amplifier`×3 + `accuracy_implant`, подкоманда `s_a`. Колонки spawn этого один в один
//! не выражают — {ВЫВ} ближайшие наборы 1.8: `penta2_normal` (`item_sets.txt`: penta2 + 28
//! standart_police_shell), `add_06_high` (advanced/shock/light police shell). Пустая фаза — строка
//! только для `spawnz(soldier)` из сцены, при загрузке уровня не ставится.

use super::Log;

/// (логический путь, строка). Колонки 1.8: `people phase zone quantity label direction team hands
/// implants backpack body head knee_left knee_right`.
const ROWS: &[(&str, &str)] = &[(
    "scripts/spawn/lift.txt",
    "soldier\t\tsyndicate\t6\ts_a\t1-12\tenemy\tpenta2_normal\t\
     (+ strength_amplifier strength_amplifier strength_amplifier accuracy_implant)\t\
     add_06_high\t-\t-\tfiery_grenade\t-",
)];

pub(super) fn inputs() -> Vec<&'static str> {
    ROWS.iter().map(|(path, _)| *path).collect()
}

/// Файлы spawn с дописанными строками: строка встаёт в конец секции людей — перед первой строкой
/// заголовка `vehicles`/`traders`, иначе в конец файла.
pub(super) fn tables(read: &super::Reader<'_>, log: &mut Log) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    for (path, row) in ROWS {
        let Some(bytes) = read(path) else {
            log.note(path, "нет файла — строка сцены не дописана".to_owned());
            continue;
        };
        let text = mll_core::text::decode_cp1251(&bytes);
        let mut lines: Vec<&str> = text.split("\r\n").collect();
        // Хвост после последнего CRLF — пустая строка; вставляем до неё.
        let trailing = lines.last().is_some_and(|line| line.is_empty());
        if trailing {
            lines.pop();
        }
        let section_end = lines
            .iter()
            .position(|line| {
                let first = line
                    .split('\t')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .to_ascii_lowercase();
                first == "vehicles" || first == "traders"
            })
            .unwrap_or(lines.len());
        lines.insert(section_end, row);
        let mut joined = lines.join("\r\n");
        joined.push_str("\r\n");
        out.push(((*path).to_owned(), super::text::encode(&joined)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_row_goes_before_the_vehicles_section() {
        let source = "people\tphase\r\npolice\t0\r\nvehicles\tphase\r\ndrone\t0\r\n";
        let read =
            |path: &str| (path == "scripts/spawn/lift.txt").then(|| source.as_bytes().to_vec());
        let mut log = Log::default();
        let out = tables(&read, &mut log);
        let text = String::from_utf8(out[0].1.clone()).expect("ascii");
        let lines: Vec<&str> = text.split("\r\n").collect();
        assert_eq!(lines[0], "people\tphase");
        assert_eq!(lines[1], "police\t0");
        assert!(lines[2].starts_with("soldier\t\tsyndicate\t6\t"));
        assert_eq!(lines[3], "vehicles\tphase");
        assert!(text.ends_with("drone\t0\r\n"));
    }
}
