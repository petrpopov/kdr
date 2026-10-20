//! Звуковые схемы видов (`Scripts/species/sounds.txt`, `sub_448F40`): ячейки cue и их разбор.

use super::*;

/// Ячейка `Scripts/species/sounds.txt`: предлагаемые имена звуков и процент после `=`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SoundCue {
    /// Имена через `,` без пробелов, в порядке файла.
    /// Дубликаты СОХРАНЕНЫ: ячейка `lucky strike` у `player` дважды перечисляет `hacker/ls_01`, что
    /// удваивает его шанс.
    pub names: Vec<String>,
    /// Число между `=` и завершающим `%` или `;`; `0`, если в ячейке его нет.
    pub percent: i32,
}

impl SoundCue {
    /// `index`-е имя как путь VFS (`sounds/units/<name>.wav`).
    #[must_use]
    pub fn path(&self, index: usize) -> Option<String> {
        self.names.get(index).map(|name| unit_variant_path(name))
    }
}

/// Одна ячейка `Scripts/species/sounds.txt`, разобранная ровно как `sub_448240` (`0x448240`):
///
/// ```text
/// start = 0
/// if !key.empty():  start = cell.find(key); if none -> nothing; start += key.len()
/// loop:
///     stop = cell.find_first_of(",=", start); if none -> nothing more
///     push strip_whitespace(cell[start..stop])
///     start = stop + 1
///     if cell[stop] == '=' : break
/// end = cell.find_first_of(";%", start)      // the percentage
/// ```
///
/// `key` — подключ строки (`+30` записи таблицы событий `0x683E68`, шаг 72): `random sound` —
/// `"2d:"`, `treatment`/`teammate` — `"high:"`, `"come:"`, `"dismiss:"`, `"leave:"`, остальные
/// (включая `death`) — пустой ключ. `None` для ячейки, не доходящей до `=`: «у этого персонажа
/// звука нет» (большинство ячеек пусты).
#[must_use]
pub fn parse_cue(cell: &str, key: &str) -> Option<SoundCue> {
    let bytes = cell.as_bytes();
    let mut start = 0usize;
    if !key.is_empty() {
        start = cell.find(key)? + key.len();
    }
    let mut names = Vec::new();
    loop {
        let stop = bytes[start..]
            .iter()
            .position(|&b| b == b',' || b == b'=')
            .map(|offset| start + offset)?;
        let token = strip_whitespace(&cell[start..stop]);
        if !token.is_empty() {
            names.push(token);
        }
        let terminator = bytes[stop];
        start = stop + 1;
        if terminator == b'=' {
            break;
        }
    }
    let end = bytes[start..]
        .iter()
        .position(|&b| b == b';' || b == b'%')
        .map_or(cell.len(), |offset| start + offset);
    let percent = strip_whitespace(&cell[start..end])
        .parse::<i32>()
        .unwrap_or(0);
    Some(SoundCue { names, percent })
}

/// `Scripts/species/sounds.txt` — таблица схем звуков персонажа. `sub_448F40` (`0x448F40`) читает
/// её в двухуровневую карту, ключуемую **сперва заголовком столбца**: `schemes[row0[i]][col0[j]] =
/// cell[j][i]`, пропуская пустые ячейки. Столбцы — имена схем (`player`, `guard`, `soldier`, …),
/// строки — имена событий таблицы `0x683E68` (`random sound`, `hurt`, `critical hurt`, `lucky
/// strike`, `death`, `enemy sighted`, …). `sub_447440` обходит таблицу по схемам и отдаёт ячейки в
/// [`parse_cue`].
#[derive(Debug, Clone, Default)]
pub struct SoundSchemes {
    pub(super) schemes: BTreeMap<String, BTreeMap<String, String>>,
}

impl SoundSchemes {
    /// Строка 0 — шапка (столбец = имя схемы), столбец 0 — имя события.
    /// Оба цикла `sub_448F40` начинаются с 1, так что ячейка `A1` (`sound scheme name`) и столбец
    /// `Priority` читаются как обычная пара схема/событие, а не пропускаются — воспроизведено как
    /// есть: ни один поиск порта их не спрашивает.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let mut rows = text
            .lines()
            .map(|line| line.split('\t').collect::<Vec<_>>());
        let Some(header) = rows.next() else {
            return SoundSchemes::default();
        };
        let mut schemes: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
        for row in rows {
            let Some(event) = row.first().map(|cell| cell.trim()) else {
                continue;
            };
            if event.is_empty() {
                continue;
            }
            for (column, cell) in row.iter().enumerate().skip(1) {
                if cell.is_empty() {
                    continue;
                }
                let Some(scheme) = header.get(column).map(|name| name.trim()) else {
                    continue;
                };
                if scheme.is_empty() {
                    continue;
                }
                schemes
                    .entry(scheme.to_ascii_lowercase())
                    .or_default()
                    .insert(event.to_ascii_lowercase(), (*cell).to_owned());
            }
        }
        SoundSchemes { schemes }
    }

    /// Сырая ячейка пары схема/событие.
    #[must_use]
    pub fn cell(&self, scheme: &str, event: &str) -> Option<&str> {
        self.schemes
            .get(&scheme.to_ascii_lowercase())?
            .get(&event.to_ascii_lowercase())
            .map(String::as_str)
    }

    /// Разобранный cue пары схема/событие с пустым подключом, как у всех строк, кроме `random
    /// sound`/`treatment`/`teammate`.
    #[must_use]
    pub fn cue(&self, scheme: &str, event: &str) -> Option<SoundCue> {
        parse_cue(self.cell(scheme, event)?, "")
    }

    /// [`Self::cue`] с ПОДКЛЮЧОМ — для строк, где в одной клетке несколько реплик: `random sound`
    /// (`2d:`/`3d:`), `treatment` (`low:`/`med:`/`high:`) и `teammate` ([`TEAMMATE_COME`] и три
    /// соседа). Подключ — поле `+0x1E` записи таблицы `0x683E68`.
    #[must_use]
    pub fn cue_with_key(&self, scheme: &str, event: &str, key: &str) -> Option<SoundCue> {
        parse_cue(self.cell(scheme, event)?, key)
    }

    /// ПРИОРИТЕТ строки — колонка `Priority` `Scripts/species/sounds.txt` (вторая колонка шапки,
    /// общая для схем). `sub_447440` спрашивает у таблицы `("Priority", имя строки)` и кладёт
    /// `atoi` в `запись+0x40` банка — по нему `sub_444510` сравнивает новую реплику. Из данных;
    /// строки без числа — `0`.
    #[must_use]
    pub fn priority(&self, event: &str) -> i32 {
        self.cell("priority", event)
            .and_then(|cell| cell.trim().parse::<i32>().ok())
            .unwrap_or(0)
    }

    #[must_use]
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.schemes.len()
    }
}
