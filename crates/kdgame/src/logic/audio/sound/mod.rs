//! Звук: как игровое событие становится парой `(группа, вариант)`, которую играет `Muffle::ISound`.
//!
//! `kdgame.exe` импортирует из `muffle.dll` только `instance`/`initInstance`/`shutInstance`/
//! `isInitialized`; остальное — через vtable `ISound`. Форма вызова одна, и это НЕ
//! `emitSound("<file>")`:
//! 1. ГРУППА разрешается ОДИН раз слотом `+32` и кэшируется в статике (`"onetime"` в `sub_558870`,
//!    `"logic_2d"` в `sub_558740`, `"amb_onetime"` в ctor `FixedSound` `sub_4FA810`, `"looping"` в
//!    ctor `ActiveSound` `sub_4FA660`, `"lodinamic"`/`"lodinamiccycled"`/`"loambient"` в ctor
//!    плеера объекта `sub_40FC70`). Группа — блок `.seng` с `use3D`/`repeat`/`distance`
//!    (`Scripts/Sound/*.seng`);
//! 2. ФАЙЛ передаётся на каждом событии строкой-**вариантом** (путь VFS `"sounds/" + name (+
//!    ".wav")`); каноничный строитель `sub_558650` — [`variant_path`].
//!
//! Таблицы имя→файл у порта нет: имя берётся из данных (`weapons.txt:shot_sound`,
//! `Scripts/species/sounds.txt`, `3DEffects.txt`, `sounds=` объекта `.mllev`); модуль воспроизводит
//! выбор группы и вид варианта. Числовые коды событий активности/наблюдателя
//! (`HumanSoundStrategy::sub_583800`, `ShootSndPlayer::sub_583AE0` → `sub_547660`) идут через
//! `sub_546540` (перестановка на КЛЮЧИ статической таблицы `0x683E68` = строки
//! `Scripts/species/sounds.txt`, играются из схемы наблюдателя `sub_445B40`) — это [`event_voice`].
//! Шесть блоков `sound.seng` (`bullet`/`fierytrace`/`electrictrace`/`explosion`/`finallevel`/
//! `orbitalstation`) в цепочку НЕ входят и потребителя не имеют.

use std::collections::BTreeMap;

#[cfg(test)]
mod tests;

/// 3D-группа одиночных звуков, разрешается и кэшируется `sub_558870` `SndPlayerImp` (`0x558870`).
/// `Scripts/Sound/effects.seng`: `effect onetime { file "sounds/readyeffects/denied.wav"; distance
/// 20.0 100.0; }` — `file` — заглушка, вариант её всегда перекрывает.
pub const GROUP_ONETIME: &str = "onetime";

/// Непозиционная группа, разрешается и кэшируется `sub_558740` `SndPlayerImp` (`0x558740`).
/// `Scripts/Sound/logic.seng`: `effect logic_2d { no3D; }` — без файла по замыслу.
pub const GROUP_LOGIC_2D: &str = "logic_2d";

/// Одиночная позиционная группа ctor `FixedSound` `sub_4FA810` (`0x4FA810`) — звук системы эффектов
/// с чистой колонкой `SndMov`.
pub const GROUP_AMB_ONETIME: &str = "amb_onetime";

/// Зацикленная позиционная группа ctor `ActiveSound` `sub_4FA660` (`0x4FA660`) — звук системы
/// эффектов с взведённой `SndMov`; `ActiveSound::sub_4FAA80` затем двигает
/// `setPosition`/`setVelocity` эмиттера.
pub const GROUP_LOOPING: &str = "looping";

/// Одиночная группа плеера размещённого объекта, кэш `+80` в `sub_40FC70` (`0x40FC70`), выбирает
/// `sub_410060` (`0x410060`) для слотов 1 и 2.
pub const GROUP_LODINAMIC: &str = "lodinamic";

/// Зацикленная группа того же плеера, кэш `+84`, `sub_410060` выбирает для слотов 3 и 4.
pub const GROUP_LODINAMIC_CYCLED: &str = "lodinamiccycled";

/// 3D-группа одиночных, в которой звучит каждый ГОЛОС персонажа: `sub_448930` (`0x448930`) выбирает
/// между ней и `charactercycled` по флагу `cycled`.
/// `Scripts/Sound/character.seng`: `speech character { distance 20.0 100.0; use3D; }`, без файла —
/// вариант и есть весь звук.
pub const GROUP_CHARACTER: &str = "character";

/// Непозиционный близнец, `sub_448890` (`0x448890`) — для ячеек `Scripts/species/sounds.txt` с
/// пометкой `2d:`.
pub const GROUP_CHARACTER_2D: &str = "character2d";

/// ПОВТОРЯЮЩИЙСЯ (`repeat;`) близнец [`GROUP_CHARACTER`]: `sub_448930` (`0x448930`) берёт его при
/// ненулевом `cycled`.
/// `Scripts/Sound/character.seng`: `speech charactercycled { distance 20.0 100.0; repeat; use3D;
/// }`.
pub const GROUP_CHARACTER_CYCLED: &str = "charactercycled";

/// Повторяющийся непозиционный банк — `sub_448890` (`0x448890`) при ненулевом `cycled`: `speech
/// charactercycled2d { distance 20.0 49.0; repeat; no3D; }`.
pub const GROUP_CHARACTER_CYCLED_2D: &str = "charactercycled2d";

/// Банк реплики персонажа по паре флагов (2D, CYCLED) — вся развилка `sub_448930`/`sub_448890`
/// (`0x448930`/`0x448890`): обе строят имя банка из двух битов и уходят в общий запуск `sub_4489D0`
/// (группа слотом `+32`, эмиттер `+8`, игра `+16` с часами `sub_403A90`). Флаги берутся у тикеров
/// пула (`sub_445AD0`/`sub_44A570`): байт `+4` записи пула — 2D, `+5` — CYCLED. Плоская ветка —
/// `sub_448890`, позиционная — `sub_448930`.
#[must_use]
pub fn character_bank(flat: bool, cycled: bool) -> &'static str {
    match (flat, cycled) {
        (false, false) => GROUP_CHARACTER,
        (false, true) => GROUP_CHARACTER_CYCLED,
        (true, false) => GROUP_CHARACTER_2D,
        (true, true) => GROUP_CHARACTER_CYCLED_2D,
    }
}

/// Третья группа, которую кэширует плеер объекта (`+88`, `sub_40FC70`).
/// Ни одна ветка `sub_410060` её не выбирает, порт тоже не играет в ней; названа, потому что
/// конструктор доказывает, что дескриптор берётся.
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
pub const GROUP_LOAMBIENT: &str = "loambient";

/// `"sounds/" + lowercase(name)` плюс `".wav"`, если имя его ещё не содержит, — вариант каждого
/// события `SndPlayerImp`, `sub_558650` (`0x558650`), буквально:
///
/// ```text
/// for c in name: *out++ = tolower(c)
/// if (rfind(".wav", npos) == npos) out += ".wav"
/// return "sounds/" + out
/// ```
///
/// Не причёсано: тест — `rfind` по ВСЕЙ строке (любой `.wav` отменяет суффикс), понижение регистра
/// идёт ДО теста, так что `A.WAV` второго расширения не получает.
#[must_use]
pub fn variant_path(name: &str) -> String {
    let lowered = name.to_lowercase();
    let mut out = String::with_capacity(lowered.len() + 12);
    out.push_str("sounds/");
    out.push_str(&lowered);
    if !lowered.contains(".wav") {
        out.push_str(".wav");
    }
    out
}

/// Длина WAV в секундах по заголовку (`fmt ` + `data`), `None` для файла без них. Данные не декодируются: очереди нужна только длина записи.
#[must_use]
pub fn wav_seconds(bytes: &[u8]) -> Option<f32> {
    let u32_at = |at: usize| Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
    if bytes.get(0..4)? != b"RIFF" || bytes.get(8..12)? != b"WAVE" {
        return None;
    }
    let (mut at, mut byte_rate, mut data) = (12usize, 0u32, None);
    while at + 8 <= bytes.len() {
        let size = u32_at(at + 4)? as usize;
        match bytes.get(at..at + 4)? {
            b"fmt " => byte_rate = u32_at(at + 16)?,
            b"data" => data = Some(size.min(bytes.len().saturating_sub(at + 8))),
            _ => {}
        }
        at += 8 + size + (size & 1);
    }
    if byte_rate == 0 {
        return None;
    }
    data.map(|size| size as f32 / byte_rate as f32)
}

/// `"sounds/" + name + ".wav"` безусловно и без понижения регистра — строитель всех вызовов ВНЕ
/// `SndPlayerImp`:
/// * плеер размещённого объекта `sub_410060` (`0x410060`), склеивающий статические строки
///   `unk_70BEC0` (`"sounds/"`, `sub_6794D0`) и `unk_70BECC` вокруг текста слота;
/// * ctor `FixedSound` `sub_4FA810` (`0x4FA810`) и `ActiveSound` `sub_4FA660` (`0x4FA660`):
///   `"sounds/"`, затем `+= sub_404100(name, ".wav")`;
/// * периодический плеер звуков уровня `sub_4210E0` (`0x4210E0`). Намеренно НЕ [`variant_path`]
///   (регистр и готовое расширение проверяет только `sub_558650`). `unk_70BECC` в корпусе
///   отсутствует; что там `".wav"` — вывод по трём сородичам.
#[must_use]
pub fn plain_variant_path(name: &str) -> String {
    format!("sounds/{name}.wav")
}

/// `"sounds/units/" + name + ".wav"` — строитель голосов персонажей, `sub_448240` (`0x448240`):
/// статическая `unk_70C49C` (`"sounds/units/"`) плюс токен, из которого `sub_491DD0` (`0x491DD0`)
/// убрал **каждый** пробельный символ (убрал, а не обрезал).
#[must_use]
pub fn unit_variant_path(name: &str) -> String {
    format!("sounds/units/{}.wav", strip_whitespace(name))
}

/// `sub_491DD0` (`0x491DD0`): копия строки без каждого `isspace`-символа.
/// Внутренние пробелы тоже уходят — поэтому `"guard/death_01, guard/death_02"` режется по `,` без
/// обрезки.
#[must_use]
pub fn strip_whitespace(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

/// Группа, в которой играет слот звука размещённого объекта, `sub_410060` (`0x410060`):
/// * слот `0` не играет никогда: охрана метода `if (newState != 0 && !slotText.empty())`, индекс 0
///   недостижим по построению (в `sounds=` данных это `none`);
/// * слоты `3` и `4` — `*(this+84)`, **зацикленный** `lodinamiccycled`;
/// * слоты `1` и `2` — `*(this+80)`, одиночный `lodinamic`.
#[must_use]
pub fn object_slot_group(slot: usize) -> Option<&'static str> {
    match slot {
        3 | 4 => Some(GROUP_LODINAMIC_CYCLED),
        1 | 2 => Some(GROUP_LODINAMIC),
        _ => None,
    }
}

/// Слот, который играет объект, когда НАЧИНАЕТ двигаться, `sub_426BD0` (`0x426BD0`): `v8 = 2; if
/// (currentState != 0.0) v8 = 1;` — 1, если был открыт, 2, если закрыт.
#[must_use]
pub fn object_motion_slot(state_before: f32) -> usize {
    if state_before != 0.0 {
        1
    } else {
        2
    }
}

/// Слот, на который объект переключается, когда движение КОНЧАЕТСЯ, `sub_427EE0` (`0x427EE0`): `v11
/// = 4; if (finalState != 0.0) v11 = 3;` — 3 осел открытым, 4 закрытым. Оба зацикленные
/// ([`object_slot_group`]): конечное состояние — ровный гул, не одиночный звук.
#[must_use]
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
pub fn object_settled_slot(state_after: f32) -> usize {
    if state_after != 0.0 {
        3
    } else {
        4
    }
}

/// ≙ хвост `sub_402650`: старт игрового сеанса применяет ВСЕ ЧЕТЫРЕ громкости из реестра к группам
/// `ISound` слотом +40 с масштабом `*0.01` (`{ПСК, idalib}`: effects→гр. 3, ambient→гр. 5,
/// music→гр. 1, voices→гр. 2; `0.01` — `[0x480C74: mulss xmm0, [0x6822EC]]`). Зовётся из загрузки
/// уровня (`GameScene::start_level_music`) рядом со стартом темы; без звуковой системы тихий
/// пропуск. Пары те же, что в `crate::logic::options::volume_group`, но по «ключу реестра».
pub fn apply_registry_volumes(cfg: &crate::core::config::SystemConfig) {
    for (key, group) in [
        ("game.sound.effectsvol", 3usize),
        ("game.sound.ambientvol", 5),
        ("game.sound.musicvol", 1),
        ("game.sound.voicesvol", 2),
    ] {
        let volume = cfg.int(key) as f32 * 0.01;
        crate::sound_with(|sound| sound.set_group_volume(group, volume));
    }
}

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

/// Нижняя доля периода болтовни при назначении следующего срока: `(rand01·0.2 + 0.9)·период`,
/// `{ДИЗ sub_44A570}` `double 0.9` по VA `0x6849F0` (порт считает во `f32`).
const CHATTER_JITTER_BASE: f32 = 0.9;
/// Размах случайной доли периода болтовни: `double 0.2` по VA `0x682110` (`{ДИЗ sub_44A570}`).
const CHATTER_JITTER_SPAN: f32 = 0.2;
/// Предел перебросов жребия, пока выпадает прошлая запись: число порта (у оригинала цикл без
/// предела), страховка от бесконечного цикла на испорченном генераторе.
const CHATTER_REROLL_GUARD: i32 = 64;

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
    schemes: BTreeMap<String, BTreeMap<String, String>>,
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

/// Строка `Scripts/species/sounds.txt`, которую играет убитое тело: `death` — буквальное имя строки
/// в файле и литерал `0x684018` таблицы событий.
pub const EVENT_DEATH: &str = "death";

/// Строка, которую тело играет, получив урон и выжив (`0x683F88` — `critical hurt`; имя `hurt` из 4
/// символов ниже порога дампа строк, но файл его несёт и оно стоит между `run` и `critical hurt`,
/// где 72-байтный шаг таблицы ставит две безымянные записи).
pub const EVENT_HURT: &str = "hurt";

/// Строка `teammate` `Scripts/species/sounds.txt` — четыре реплики о составе отряда в ОДНОЙ клетке,
/// разделённые подключами. {ДАН/ДИЗ} таблица описаний событий `0x683E68` (шаг `0x48`) несёт четыре
/// записи со схемой `teammate` и подключами `come:` / `dismiss:` / `new:` / `leave:` (VA
/// `0x684330`, `0x684378`, `0x6843C0`, `0x684408`; ключи банка `19`…`22`).
pub const EVENT_TEAMMATE: &str = "teammate";

/// Подключ реплики НОВИЧКА («я в деле»); шлётся ему самому.
pub const TEAMMATE_COME: &str = "come:";

/// Подключ ОТВЕТА остальных на новичка; шлётся каждому члену отряда, кроме него.
pub const TEAMMATE_NEW: &str = "new:";

/// Подключ реплики ВЫГНАННОГО; шлётся ему самому.
pub const TEAMMATE_DISMISS: &str = "dismiss:";

/// Подключ ОТВЕТА остальных на уход; шлётся каждому оставшемуся.
pub const TEAMMATE_LEAVE: &str = "leave:";

/// Четыре строки таблицы звуков, которые тело говорит, когда в РУКЕ оказывается ствол подходящего
/// класса; порядок — как проверяет `sub_5805B0`, он же порядок битов [`WeaponVoice::bit`]. `{ДАН}`
/// записи `29`…`32` таблицы `0x683E68` (шаг `0x48`): имя строки в самой записи (`+0`), подключа нет
/// (`+0x1E` пуст), ключ банка (`+0x40`) = `29`…`32`, байт `+0x45` у всех `1`: реплика ПЛОСКАЯ
/// ([`GROUP_CHARACTER_2D`]). Прочитано из образа.
pub const EVENT_GOT_ROCKET_LAUNCHER: &str = "got rocket launcher";

/// См. [`EVENT_GOT_ROCKET_LAUNCHER`]; запись `30`, ключ банка `30`.
pub const EVENT_GOT_AUTOCANNON: &str = "got autocannon";

/// См. [`EVENT_GOT_ROCKET_LAUNCHER`]; запись `31`, ключ банка `31`.
pub const EVENT_GOT_SHOTGUN: &str = "got shotgun";

/// См. [`EVENT_GOT_ROCKET_LAUNCHER`]; запись `32`, ключ банка `32`.
pub const EVENT_GOT_ENERGY_GUN: &str = "got energy gun";

/// Строка `lazy` (ключ банка `2`): реплика «скучает» на переходе тела `Stay -> Lazy`; позиционная ({ПСК sub_448B40} бит `1`).
pub const EVENT_LAZY: &str = "lazy";

/// {ОТСТ решение владельца} YOLO: какой ползунок шанса управляет строкой банка (`None` — строка не фоновая, не трогается). Фоновые: `lazy` (отдельно для тел игрока и прочих), приказы идти/атаковать, `critical miss`.
#[must_use]
pub fn background_voice_key(row: &str, player_side: bool) -> Option<&'static str> {
    use crate::core::config::{
        VOICE_COMMAND_CHANCE_KEY, VOICE_LAZY_NPC_CHANCE_KEY, VOICE_LAZY_PLAYER_CHANCE_KEY,
        VOICE_MISS_CHANCE_KEY,
    };
    match row {
        EVENT_LAZY if player_side => Some(VOICE_LAZY_PLAYER_CHANCE_KEY),
        EVENT_LAZY => Some(VOICE_LAZY_NPC_CHANCE_KEY),
        EVENT_MOVE_COMMAND | EVENT_ATTACK_COMMAND => Some(VOICE_COMMAND_CHANCE_KEY),
        EVENT_CRITICAL_MISS => Some(VOICE_MISS_CHANCE_KEY),
        _ => None,
    }
}

/// Процент клетки `sounds.txt`, умноженный на ползунок `scale` (0..=100 %): 100 — число прежнее, 0 — никогда (`sub_445AD0`: шанс `<=` броска молчит).
#[must_use]
pub fn scale_percent(percent: i32, scale: i64) -> i32 {
    let scale = scale.clamp(0, 100);
    i32::try_from(i64::from(percent) * scale / 100).unwrap_or(percent)
}

/// Строка `random sound` (ключи банка `0`/`1`): периодическая болтовня, период — число после `=`.
pub const EVENT_RANDOM_SOUND: &str = "random sound";

/// Имена прочих строк `Scripts/species/sounds.txt`, которые переводят `sub_583800`/соседние обработчики.
/// Имя строки — запись `+0x00` статической таблицы `0x683E68` (побайтно из образа); приоритеты —
/// колонка `Priority` той же таблицы ([`SoundSchemes::priority`]).
pub const EVENT_LUCKY_STRIKE: &str = "lucky strike";

/// «По мне попали тяжело» — код `39` шлёт `sub_584D60` ЖЕРТВЕ, когда выстрел пришёлся в голову
/// (`v41 == 1`; коды зон `sub_537790`: 1=голова, 2=корпус, 3=руки, 4=ноги).
pub const EVENT_CRITICAL_HURT: &str = "critical hurt";

/// «Принял приказ идти» — хвост `sub_56BB00` `{ДИЗ 0x56BC96: sub_518BA0(0x28)}`.
pub const EVENT_MOVE_COMMAND: &str = "move command";

/// «Меня выбрали» — код `41`, отправитель Selector (`sub_56B0E0`).
pub const EVENT_SELECTION: &str = "selection";

/// «Принял приказ атаковать» — код `42`, отправитель AttackCursorMgr (`sub_56BD50`).
pub const EVENT_ATTACK_COMMAND: &str = "attack command";

/// «Открыть не удалось» — код `48` (`sub_546540(21) = 26`).
pub const EVENT_OPEN_FAILED: &str = "open failed";

/// «Открыть удалось» — код `49` (`sub_546540(20) = 25`); порядок ключей open failed/succeed
/// ОБРАТНЫЙ порядку строк.
pub const EVENT_OPEN_SUCCEED: &str = "open succeed";

/// «Водителя нет» — код `51`, отправитель тот же `sub_56BB00`, что у приказа идти: клик по машине
/// без водителя (`gf_no_driver`) `{ДИЗ 0x56BC72: push 0x33}`.
pub const EVENT_CAR_DRIVE_FAILED: &str = "car drive failed";

/// «Новый уровень» — код `50`, отправители `sub_514190`/`sub_518D40` (опыт за навык).
pub const EVENT_LEVELUP: &str = "levelup";

/// «Кидаю плазменную гранату» — код `52`, отправитель `sub_5BE6C0` (`sub_546540(28) = 33`).
pub const EVENT_USING_PLASMA_GRENADE: &str = "using plasma grenade";

/// «Нет линии огня» — код `19`; отправитель `sub_5B9760` собирает рядом сообщение из
/// `str_res["no_lof"]`, что подтверждает семантику.
pub const EVENT_NO_LINE_OF_FIRE: &str = "no line of fire";

/// Строки, чьи отправители подключены: наблюдатели `StrategyDetail::ShootSndPlayer`/`VisSndPlayer`
/// композита `sub_57EBA0` (карта класса — [`UNWIRED_VOICE_LINES`]); здесь только имена.
/// «Увидел врага» — `sub_583BF0` (слот 1 SpectatorObserver'а `VisSndPlayer`), ключ `4`.
pub const EVENT_ENEMY_SIGHTED: &str = "enemy sighted";

/// «Девушка» — там же, ключ `5`; гейт `sub_581FA0` — ИМЯ СХЕМЫ цели, а не «пол» вообще: `{ДАН}`
/// глобалы `0x7071A4`/`0x7071A8` указывают на `"stripper"` (VA `0x694448`) и `"high_stripper"` (VA
/// `0x694454`), `sub_581FA0` сравнивает с ними строку сущности.
pub const EVENT_PRETTY_GIRL: &str = "pretty girl";

/// Схемы, на которые реагирует «pretty girl» ([`EVENT_PRETTY_GIRL`]); VA строк — в её доке.
pub const PRETTY_GIRL_SCHEMES: [&str; 2] = ["stripper", "high_stripper"];

/// `sub_581FA0`: `sys_name` цели (`sub_52BD00(sub_5B23E0(цель))`, как в `sub_550FB0`) совпадает по длине и байтам
/// с `"stripper"` или `"high_stripper"`; ни вид, ни флаг `people.txt` не читаются, `stripper2`/`prostitute*` молчат.
#[must_use]
pub fn is_pretty_girl_scheme(sys_name: &str) -> bool {
    PRETTY_GIRL_SCHEMES.contains(&sys_name)
}

/// «Бьют по мне» — `sub_5833B0` (case `6` GameObserver'а `ShootSndPlayer`), ключ `10`: цель
/// выстрела говорит про себя.
pub const EVENT_UNDER_FIRE: &str = "under fire";

/// «Три промаха подряд» — `sub_583B20` (EntityObserver `ShootSndPlayer`, код `43`), ключ `9`.
pub const EVENT_CRITICAL_MISS: &str = "critical miss";

/// «Враг умер» — `sub_5832E0` (case `3` GameObserver'а): `sub_547660(.., 18)` → `sub_546540` → ключ банка `23`.
pub const EVENT_ENEMY_DIED: &str = "enemy died";

/// Подключ плоской записи «enemy died» (ключ `23`); в данных пуста у всех схем.
pub const ENEMY_DIED_2D: &str = "2d:";

/// Подключ позиционной записи «enemy died» (ключ `23`).
pub const ENEMY_DIED_3D: &str = "3d:";

/// «Враг разорван» — `sub_5832E0` зовёт `sub_547660(.., 19)`, `sub_546540(19)` = ключ банка `24` (`0x683E68`: «enemy exploded»).
pub const EVENT_ENEMY_EXPLODED: &str = "enemy exploded";

/// Реплика «enemy exploded»: позиционная запись `3d:` (плоская `2d:` ключа `24` в данных пуста у всех схем, как у «enemy died»).
#[must_use]
pub const fn enemy_exploded_voice() -> VoiceLine {
    VoiceLine {
        row: EVENT_ENEMY_EXPLODED,
        subkey: ENEMY_DIED_3D,
        flat: false,
    }
}

/// «Вижу взрыв термоплазмы» — `sub_583240` (case `1` GameObserver'а), ключ `29` → запись `34`.
pub const EVENT_SAW_TERMOPLASMA: &str = "saw termoplasma exlosion";

/// Строка сравнения `sub_583240` (`sub_4048D0(payload+5, off_7071AC)`): `0x7071AC` указывает на
/// `"hit_large_plasma_explosion"` (VA `0x694464`, побайтно из образа) — имя эффекта ПРИЛЁТА
/// плазменного боеприпаса (`ammunition.txt`: `plasma_grenade`, `plasma_small_missile`);
/// сравнивается СЫРОЕ имя из таблицы, до развилки исходов.
pub const TERMOPLASMA_EXPLOSION_EFFECT: &str = "hit_large_plasma_explosion";

/// Строка `treatment` — три подключа по порогам опасности.
pub const EVENT_TREATMENT: &str = "treatment";

/// Подключ «лечат» лёгкой степени — ключ `12` → запись `16`.
pub const TREATMENT_LOW: &str = "low:";

/// Подключ «лечат» средней степени — ключ `11` → запись `17`.
pub const TREATMENT_MED: &str = "med:";

/// Подключ «лечат» тяжёлой степени — ключ `13` → запись `18`.
pub const TREATMENT_HIGH: &str = "high:";

/// `sub_5816F0` целиком (`0x5816F0`, 39 байт): пороги эскалации «enemy sighted» → `treatment
/// low/med/high` по сумме `danger_points` видимых врагов.
///
/// ```text
/// if ( a1 > 30 ) return 2 * (a1 > 80) + 11;   // 31..80 -> 11 (med), > 80 -> 13 (high)
/// else return 12;                             // <= 30 -> 12 (low)
/// ```
///
/// `30`/`80` — immediate-операнды ветвления. Возврат — подключ [`EVENT_TREATMENT`].
#[must_use]
pub const fn treatment_subkey(danger_points: i32) -> &'static str {
    if danger_points > 80 {
        TREATMENT_HIGH
    } else if danger_points > 30 {
        TREATMENT_MED
    } else {
        TREATMENT_LOW
    }
}

/// Одна ветка `sub_5805B0`: «бит не взведён И калибр равен константе → взвести бит и сказать».
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WeaponVoice {
    /// Номер бита в маске «эту фразу тело уже говорило» — `test cl, 1|2|4|8`.
    pub bit: u8,
    pub event: &'static str,
}

/// **Развилку решает КАЛИБР**, а не класс из `hold_type`. `{ДИЗ}` `sub_5805B0` (`0x5805B0`), четыре
/// ветки одной формы:
///
/// ```text
/// 0x5805C0  call 0x537860            ; v = *(ThingInfo + 148) -- колонка `caliber`
/// 0x5805D0  test cl, 1               ; бит 0 уже взведён?
/// 0x5805D5  ucomiss xmm0, [0x694AF4] ; 1.7999999523
/// 0x5805E5  push 0x18                ; -> ключ банка 31, `got shotgun`
/// 0x5805E9  test cl, 2 / 0x68335C    ; 1.1000000238 -> ключ 30, `got autocannon`
/// 0x580602  test cl, 4 / 0x682300    ; 2.0          -> ключ 32, `got energy gun`
/// 0x58061B  test cl, 8 / 0x6924E4    ; 3.0999999046 -> ключ 29, `got rocket launcher`
/// 0x58063F  call 0x547660            ; sub_547660(человек, индекс)
/// ```
///
/// Константы из образа. Сравнение — точное равенство (`ucomiss`), поэтому и здесь `==` (разбор
/// колонки даёт тот же `f32`). `{ДАН}` `weapons.txt`: `1.8` — `briggit`, `brooklin`, `motty`,
/// `rk12`; `1.1` — `lok`, `beyker`, `mark8`, `mark21`, `simoto_m`, `simoto_mu`; `2.0` —
/// `white_wolf`, `wolf2`, `wolf2_upg`; `3.1` — `energic`, `mark4`: по одному классу оружия на
/// константу.
#[must_use]
pub fn weapon_voice(caliber: f32) -> Option<WeaponVoice> {
    let voice = if caliber == 1.8 {
        WeaponVoice {
            bit: 0,
            event: EVENT_GOT_SHOTGUN,
        }
    } else if caliber == 1.1 {
        WeaponVoice {
            bit: 1,
            event: EVENT_GOT_AUTOCANNON,
        }
    } else if caliber == 2.0 {
        WeaponVoice {
            bit: 2,
            event: EVENT_GOT_ENERGY_GUN,
        }
    } else if caliber == 3.1 {
        WeaponVoice {
            bit: 3,
            event: EVENT_GOT_ROCKET_LAUNCHER,
        }
    } else {
        return None;
    };
    Some(voice)
}

/// Одна реплика банка персонажа — строка `Scripts/species/sounds.txt` с подключом и флагом
/// «плоская». Поля — три байта записи таблицы событий `0x683E68` (шаг `0x48`, из образа): `row` —
/// имя записи `+0x00` (оно же имя строки таблицы звуков), `subkey` — `+0x1E`, `flat` — `+0x45`: `1`
/// — ПЛОСКО ([`GROUP_CHARACTER_2D`], `sub_448890`), `0` — позиционно из точки тела
/// ([`GROUP_CHARACTER`], `sub_448930`). Развилка `sub_445AD0`: `cmp byte [edi+4], 0; je 0x448930`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VoiceLine {
    /// Имя строки `sounds.txt` (запись `+0x00` таблицы `0x683E68`).
    pub row: &'static str,
    /// Подключ (запись `+0x1E`); пустой — клетка читается с начала.
    pub subkey: &'static str,
    /// Байт `+0x45`: плоская (`character2d`) или позиционная (`character`).
    pub flat: bool,
}

const fn two_d(row: &'static str) -> VoiceLine {
    VoiceLine {
        row,
        subkey: "",
        flat: true,
    }
}

const fn three_d(row: &'static str) -> VoiceLine {
    VoiceLine {
        row,
        subkey: "",
        flat: false,
    }
}

/// Перевод КОДА ШИНЫ СУЩНОСТИ в реплику банка — весь `switch` `sub_583800` (`0x583800`), по ветке
/// на код. Каждая пара `(код → N)` снята с вызова `sub_547660(сущность, N)` своей ветки, N → ключ
/// банка — с таблицы `sub_546540`; имена строк и подключи — из образа (`0x683E68`: `sub_583800` →
/// `sub_546540` → ключ банка `+0x40` → строка `+0x00`).
///
/// ⛔ **Сквозная нумерация строк неверна**: она не знает про пропуск ключей `3`/`4` (две жёсткие
/// записи «termoscanner», которые `sub_447440` вставляет хвостом с приоритетом 100). В образе:
/// `open succeed = 25`, `open failed = 26`, `car drive failed = 27`, `levelup = 28`, `using plasma
/// grenade = 33`, `no line of fire = 36`. Независимый факт: отправитель кода `19` (`sub_5B9760`)
/// собирает сообщение из `str_res["no_lof"]` — код `19` ведёт к `no line of fire` (ключ 36), а НЕ к
/// «saw termoplasma exlosion» (ключ 34). `None` — ветки нет (коды вне шестнадцати подписок) или
/// ветка НЕ реплика: код `36` играет ЗВУК САМОГО ОРУЖИЯ (`sub_516AF0` → `SndPlayerImp`,
/// `sub_558100`) мимо банка персонажа.
#[must_use]
pub fn event_voice(code: u16) -> Option<VoiceLine> {
    let voice = match code {
        // case 19: только при стороне игрока (гейт в самом sub_583800 — `sub_516670 == 4`).
        19 => two_d(EVENT_NO_LINE_OF_FIRE),
        // case 36: звук оружия предмета — НЕ реплика банка, `None`.
        38 => two_d(EVENT_LUCKY_STRIKE),
        // case 39: у critical hurt байт +0x45 = 0 — реплика ПОЗИЦИОННАЯ, в отличие от соседей.
        39 => three_d(EVENT_CRITICAL_HURT),
        40 => two_d(EVENT_MOVE_COMMAND),
        41 => two_d(EVENT_SELECTION),
        42 => two_d(EVENT_ATTACK_COMMAND),
        44 => VoiceLine {
            row: EVENT_TEAMMATE,
            subkey: TEAMMATE_DISMISS,
            flat: true,
        },
        45 => VoiceLine {
            row: EVENT_TEAMMATE,
            subkey: TEAMMATE_LEAVE,
            flat: true,
        },
        46 => VoiceLine {
            row: EVENT_TEAMMATE,
            subkey: TEAMMATE_COME,
            flat: true,
        },
        47 => VoiceLine {
            row: EVENT_TEAMMATE,
            subkey: TEAMMATE_NEW,
            flat: true,
        },
        48 => two_d(EVENT_OPEN_FAILED),
        49 => two_d(EVENT_OPEN_SUCCEED),
        50 => two_d(EVENT_LEVELUP),
        51 => two_d(EVENT_CAR_DRIVE_FAILED),
        52 => two_d(EVENT_USING_PLASMA_GRENADE),
        _ => return None,
    };
    Some(voice)
}

/// Строки банка `0x683E68` без отправителя в порте: КТО шлёт их у оригинала и почему проводка
/// невозможна (остальные подключены: `level::scene`, `vis_snd_player_notices`,
/// `shoot_snd_player_*`). Ничего перечисленного порт не играет. Отправители сняты с
/// дизассемблирования и декомпиляции:
///
/// * `sub_448B40` (`0x448B40`) — драйвер СОСТОЯНИЯ ТЕЛА: зовёт `sub_444510` СЫРЫМИ ключами по битам
///   состояния (`this+86`): бит `1` → ключ `2` (ленивка, ПОДКЛЮЧЁН: `GameScene::play_lazy_voices`), `8` → `3` и `0x100` → `4` (шаг/бег —
///   зацикленные termoscanner-записи, старт/стоп парой `0x8000|3`/`0x8000|4`), `4` → `5` (`hurt`,
///   ПОДКЛЮЧЁН через `note_action_played`), `0x80` → `8` (`death`, `GameScene::play_voice`), `0x20`
///   → `35` (`using plasma grenade`, стоп `0x8000|35`). Прочие состояния шлют стоп-пары `0x8000|3`/
///   `0x8000|4` и `0x8000|37`. Переход `Stay → Lazy` живёт в РЕНДЕР-ИНСТАНЦИИ (`level::skin_pass`,
///   `logic::idle::dispatch`); шов к банку — `SkinPass::take_lazy_entries`.
/// * `random sound` (ключи `0`/`1`) — ни один `switch` не входит: болтовня живёт на периодическом
///   таймере (после `=` ИНТЕРВАЛ — у `player` `600`, не процент). ТИКЕР НАЙДЕН: `sub_44AF50`
///   (обновление сущности) на каждом кадре зовёт `sub_44A820(банк, время, байт +585)`, а та —
///   `sub_44A570` на каждой записи банка. Плоская `2d:` подключена
///   ([`SoundBridge::tick_scheme_chatter`]); позиционная `3d:` в данных пуста. Запись НЕ идёт через
///   `sub_445AD0` (процентный проигрыватель), поэтому байт `+0x3C` её не глушит.
/// * Ключи `3`/`4` (termoscanner) и `37` — жёсткие записи `sub_447440` («termoscanner=100%»,
///   приоритет 100) и ветка «мимо банка» (`sub_444510`: `3`/`4`/`35`/`37` играются СРАЗУ, без
///   приоритета и слота текущей). Ключ `37` — ещё и цель СТОП-вызова `0x8000|37` (`32805`), которым
///   `sub_583630` гасит «no line of fire» при смене предмета на не-оружие.
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
pub const UNWIRED_VOICE_LINES: [(&str, &str, bool, u16, &str); 2] = [
    // (строка, подключ, плоская, ключ банка, отправитель оригинала)
    (
        "random sound",
        "3d:",
        false,
        1,
        "позиционная запись `3d:` — в данных пуста у всех схем, играть нечего (плоская `2d:` подключена: SoundBridge::tick_scheme_chatter)",
    ),
    (
        "walk/run termoscanner",
        "",
        true,
        3,
        "sub_448B40 биты 8/0x100 — зацикленный банк sub_447440 (100%), вне арбитража",
    ),
];

/// Играющая сторона `Muffle::ISound` для игрового слоя. Оригинал выбрасывает `IEmitter` сразу после
/// `play()` (`sub_558870`): голосом владеет звуковая система. Эмиттер порта [`muffle::Emitter`]
/// останавливает голоса при drop, поэтому выстрелил-и-забыл позиционный звук надо где-то держать —
/// это и делает тип. Без инициализированного `muffle` (`Sound::with` = `None`) устройства не
/// трогает.
pub struct SoundBridge {
    active: Vec<muffle::Emitter>,
    /// Зацикленные звуки живых эффектов (`SndMov`: `ActiveSound` стоит, пока стоит эффект, {ПСК sub_4D2A50}): ключ — ключ эффекта; `None` — запрос был, голоса нет (нет устройства или файла).
    loops: std::collections::BTreeMap<u64, Option<muffle::Emitter>>,
    /// Сколько раз просили запустить позиционный голос ([`Self::emit_at`]), даже когда звуковой системы нет: шов теста.
    emit_requests: u32,
    /// Последние [`EMIT_LOG_LIMIT`] запросов [`Self::emit_at`] — `группа/вариант` в порядке запуска, и без звуковой системы: шов полигона (`tests/arena`), который проверяет, прозвучал ли выстрел.
    emit_log: Vec<String>,
    /// ≙ `DialogScreen+0x64`: ОДИН голос, чей дескриптор хранят, чтобы оборвать.
    /// В оригинале такой ровно один — озвучка реплики, держит её само окно. `{ДИЗ}` `sub_45EBF0`
    /// кладёт ответ `sub_48CAC0` в поле окна `+0x64`,
    /// хвост `sub_45D720` после вложенного цикла зовёт `WidgetSoundMgr::Player::vt[2]`
    /// (`sub_48D110`) — прямой `Stop` — и освобождает дескриптор.
    speech: Option<Speech>,
    /// **Единственная ПОСЛЕДОВАТЕЛЬНАЯ очередь звука в игре** — реплики о составе отряда:
    /// `sub_444510` кладёт их в `deque`, насос `sub_44A6A0` запускает следующую, когда предыдущая
    /// доиграла; остальное звучит поверх, поэтому очередь — отдельное поле, не [`Self::active`].
    /// Хранятся уже РАЗЫГРАННЫЕ имена: кубик бросается в момент события (`sub_445AD0`,
    /// [`crate::logic::rng::CrtRand`]).
    queue: std::collections::VecDeque<String>,
    /// Реплика, звучащая сейчас, и её голос, если звуковую систему удалось поднять; `voice == None`
    /// (нет устройства, тест) = «доиграла мгновенно».
    current: Option<Speech>,
    /// Последние [`VOICE_LOG_LIMIT`] реплик банка В ПОРЯДКЕ ЗАПУСКА — диагностический шов: очередь
    /// отряда ([`SoundBridge::pump_voice_queue`]), плоские (`SoundBridge::play_flat_cue`) и
    /// приоритетные ([`SoundBridge::play_body_cue`]); без звука порядок иначе ненаблюдаем. Длина
    /// ограничена.
    voice_log: Vec<String>,
    /// Хвост последних UI-cue (`logic_sounds.txt`) в порядке эмитирования — шов
    /// [`SoundBridge::play_ui_oneshot`].
    ui_log: Vec<String>,
    /// ≙ поле `+0x1C` банка (`*(this+7)`): что у этого ТЕЛА звучит ПРЯМО СЕЙЧАС. Ключ — номер тела:
    /// у оригинала голосовой банк свой у каждого тела (`Person+48`, создаёт `sub_445BF0` через
    /// `sub_447440`), одинаковые враги одной схемы не глушат друг друга. Слот по `sub_444510` +
    /// `sub_44A820`: заполняется только РЕАЛЬНО заигравшей репликой (`sub_445BA0`), гасится
    /// перебиванием более важной (`sub_449F70`), очищается насосом. Без звуковой системы реплика
    /// «доигравшая мгновенно», как у очереди отряда.
    currents: std::collections::BTreeMap<usize, CurrentVoice>,
    /// Пул случайной болтовни ≙ `sub_44A570` (запись `random sound`, интервал после `=` — ПЕРИОД,
    /// не процент). Очередь отряда ПОСЛЕДОВАТЕЛЬНАЯ (`sub_44A6A0`), пул ПЕРИОДИЧЕСКИЙ: тик по
    /// дедлайну бросает `rand() % размер`, перебрасывает, пока не сменится прошлая запись (кроме
    /// пула из одного имени), играет в банке [`character_bank`] с `cycled = true`. Заводится
    /// [`SoundBridge::set_cycled_chatter`]; кто наполняет его в живой игре — UNRESOLVED-3
    /// (`recon-recruit-phrases.md`), проводка не выдумана.
    cycled_chatter: Option<CycledChatter>,
    /// Таймеры болтовни ПО ТЕЛАМ ≙ поля `+0x44` (дедлайн) и `+0x10` (прошлый индекс) записи `random sound` банка тела: запись одна на ячейку (`2d:` и `3d:` — две записи). Ключ — номер тела и флаг плоской. Тикает [`SoundBridge::tick_scheme_chatter`].
    scheme_chatter: std::collections::BTreeMap<(usize, bool), SchemeChatter>,
    /// Часы тика, в котором болтовня уже запущена: второй герой с наступившим дедлайном в тот же тик откладывается (`{ВЫВ}` замер владельца: фразы героев не накладываются; не зависит от устройства звука).
    chatter_started_at: Option<f32>,
    /// Строка `sounds.txt`, ради которой вызывающий сейчас просит реплику: только для строки журнала `kdr voice:` ([`SoundBridge::note_voice_event`]).
    voice_event: String,
    /// Последняя позиция слушателя ([`SoundBridge::note_listener`]): только для журнала `kdr voice:`.
    listener: Option<[f32; 3]>,
}

/// Расстояние между двумя точками мира.
fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// Строка журнала `kdr voice:` для реплики тела ([`SoundBridge::play_body_cue`]). Диагностика жалобы «фоновые фразы накладываются и орут»: номер тела (у оригинала голосовой банк свой у каждого тела, `{ДИЗ 0x4445D2}` сравнивает приоритет только с `bank+0x1C` этого тела), расстояние до слушателя для позиционной реплики (громкость падает по `distance 20 100` группы `character`, `muffle::math::distance_atten`) и сколько реплик других тел звучит в этот момент — наложение в журнале видно числом, а не на слух.
#[must_use]
pub fn body_voice_log_line(
    scheme: &str,
    body: usize,
    event: &str,
    variant: &str,
    listener_distance: Option<f32>,
    others_playing: usize,
) -> String {
    let place = match listener_distance {
        Some(metres) => format!("до слушателя {metres:.0} м"),
        None => "плоская".to_owned(),
    };
    format!(
        "kdrport voice: {scheme} event {event} -> {variant} [тело #{body}, {place}, звучат ещё {others_playing}]"
    )
}

/// Запись `random sound` одной схемы: что и как часто говорить ([`SoundBridge::tick_scheme_chatter`]).
#[derive(Clone, Copy)]
pub struct ChatterPool<'a> {
    /// Номер тела: голосовой банк свой у каждого тела.
    pub body: usize,
    /// Имя схемы тела (для журнала `kdr voice:`).
    pub scheme: &'a str,
    /// Имена cue ячейки в порядке файла.
    pub names: &'a [String],
    /// Число после `=`: период в секундах.
    pub period: f32,
    /// Плоская (`2d:`) или позиционная (`3d:`) запись.
    pub flat: bool,
    /// Позиция тела для позиционной записи.
    pub position: [f32; 3],
    /// Колонка `Priority` строки (`random sound` — `1`).
    pub priority: i32,
    /// Внешний запрет: окно реплики или сценка скрипта. `{ВЫВ}` замер владельца по оригиналу: болтовня не звучит поверх `say`/`sscene`; действует как флаг «перенести» оригинала (дедлайн уезжает вперёд).
    pub hold: bool,
}

/// Таймер одной записи `random sound` банка схемы.
#[derive(Default)]
struct SchemeChatter {
    /// `*(this+17)`: дедлайн. Запись создаётся нулём (`{ДАН}`), но порт при первом тике ставит его как при переносе: `{ВЫВ}` замер владельца — при входе на карту болтовни нет, она возникает при простое ([`SoundBridge::tick_scheme_chatter`]).
    next_at: f32,
    /// Дедлайн уже назначен.
    armed: bool,
    /// `*(this+4)`: прошлый индекс, `None` = `-1`.
    last: Option<usize>,
}

/// Состояние тикера `sub_44A570`: период `*(this+3)`, прошлый индекс `*(this+4)` (`-1` = не
/// играли), байты `+4`/`+5` — флаги 2D/CYCLED, дедлайн `*(this+17)`, записи `*(this+5)..*(this+6)`
/// по 12 байт — имена cue. Жребий — СВОЙ сеяный LCG (тот же MSVC-генератор, что у частиц
/// `level::particles`): оригинал крутит общий `rand()`, честное совпадение невозможно и не
/// заявляется — заявлен детерминизм порта для тестов и захвата.
struct CycledChatter {
    /// Имена cue в порядке файла; `sounds/units/<имя>.wav` строит [`unit_variant_path`].
    names: Vec<String>,
    /// Период в секундах («=600» ячейки `random sound` у `player`).
    interval: f32,
    /// Байт `+4` пула: плоская ветка — `sub_448890`, позиционная — `sub_448930`.
    flat: bool,
    /// Позиция тела для позиционного банка; у плоского не читается.
    position: [f32; 3],
    /// `*(this+4)`: индекс прошлой записи, `None` = `-1`.
    last: Option<usize>,
    /// `*(this+17)`: время следующего жребия.
    next_at: f32,
    /// Сеяный генератор жребия и джиттера.
    rng: CycledRng,
}

/// MSVC `rand()` — тот же 32-битный LCG с выходом из бит 16..30, что `level::particles::Rng`
/// (скопирован, чтобы не тянуть level-слой в logic).
#[derive(Clone, Debug)]
struct CycledRng(u32);

impl CycledRng {
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    const fn new(seed: u32) -> Self {
        Self(seed)
    }

    /// `rand()`: 0..=32767.
    fn next_u15(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(214_013).wrapping_add(2_531_011);
        (self.0 >> 16) & 0x7FFF
    }

    /// `rand()/32768` — в [0,1); джиттер дедлайна.
    fn unit(&mut self) -> f32 {
        self.next_u15() as f32 * 0.000_030_517_578
    }
}

/// Слот «что звучит сейчас» одного банка — запись оригинала `+0x20` байтами наружу.
struct CurrentVoice {
    /// Имя образца, ушедшее в микшер, и его приоритет (`запись+0x40` банка).
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    variant: String,
    priority: i32,
    /// Живой голос, если звуковую систему удалось поднять; `None` — доиграла мгновенно.
    voice: Option<muffle::Emitter>,
}

/// Длина диагностического хвоста [`SoundBridge::voice_log`]; шести хватает на полный отряд (игрок
/// плюс пять героев — предел `sub_5CA700`), взято с запасом.
const VOICE_LOG_LIMIT: usize = 16;
/// Длина журнала позиционных звуков [`SoundBridge::emit_log`].
const EMIT_LOG_LIMIT: usize = 64;

/// ≙ `WidgetSoundMgr::Reference` (`sub_48CAC0` строит его безусловно) плюс живой голос в его поле
/// `+8`, который заводит `Player::vt[1]` (`sub_48CE90`) и только если `ISound` поднят. Без звуковой
/// системы у оригинала остаётся дескриптор без голоса,
/// и хвост `sub_45D720` всё равно проходит по нему целиком.
struct Speech {
    /// Имя образца — то, что ушло в `sub_48CAC0` (диагностика и тестовый шов).
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    variant: String,
    /// `Reference+8`: живой голос, если удалось завести.
    voice: Option<muffle::Emitter>,
}

/// ⛔ **У моста больше нет своего генератора.** Оба броска — «звучать ли» и «какой файл» — идут из
/// общего `rand()` библиотеки ([`crate::logic::rng::crt_rand`]), потому что оттуда их берёт
/// `sub_445AD0`: `call 0x4FAB30` (`rand() * 1/32767`) и `call [0x681248]` (`rand()`).
/// Броски идут как у `sub_445AD0`.
impl Default for SoundBridge {
    fn default() -> Self {
        SoundBridge {
            active: Vec::new(),
            loops: std::collections::BTreeMap::new(),
            emit_requests: 0,
            emit_log: Vec::new(),
            speech: None,
            queue: std::collections::VecDeque::new(),
            current: None,
            voice_log: Vec::new(),
            ui_log: Vec::new(),
            currents: std::collections::BTreeMap::new(),
            cycled_chatter: None,
            voice_event: String::new(),
            scheme_chatter: std::collections::BTreeMap::new(),
            chatter_started_at: None,
            listener: None,
        }
    }
}

impl SoundBridge {
    /// Тестовый шов: число запросов [`Self::emit_at`] с начала жизни моста.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn emit_requests(&self) -> u32 {
        self.emit_requests
    }

    /// ≙ `SndPlayerImp::sub_558870` (`0x558870`): `createEmitter(group, variant)` →
    /// `setPosition(p)` → `play()`; отвечает, начат ли голос.
    pub fn emit_at(&mut self, group: &str, variant: &str, position: [f32; 3]) -> bool {
        self.emit_requests = self.emit_requests.wrapping_add(1);
        if self.emit_log.len() == EMIT_LOG_LIMIT {
            self.emit_log.remove(0);
        }
        self.emit_log.push(format!("{group}/{variant}"));
        let Some(Some(mut emitter)) =
            crate::sound_with(|sound| sound.create_emitter_variant(group, variant))
        else {
            return false;
        };
        emitter.set_position(muffle::Vec3::new(position[0], position[1], position[2]));
        emitter.play();
        self.active.push(emitter);
        true
    }

    /// Зацикленный звук эффекта под ключом `key`: звучит, пока его не снимет [`Self::stop_loop`] (эффект щита). Запрос с занятым ключом заменяет прежний.
    /// Отвечает, начат ли голос; запрос помнится и без устройства ([`Self::loop_count`]).
    pub fn start_loop(&mut self, key: u64, group: &str, variant: &str, position: [f32; 3]) -> bool {
        self.emit_requests = self.emit_requests.wrapping_add(1);
        let emitter = crate::sound_with(|sound| sound.create_emitter_variant(group, variant))
            .flatten()
            .map(|mut emitter| {
                emitter.set_position(muffle::Vec3::new(position[0], position[1], position[2]));
                emitter.play();
                emitter
            });
        let started = emitter.is_some();
        self.loops.insert(key, emitter);
        started
    }

    /// Снять зацикленный звук эффекта `key` (эффект ушёл — `sub_546470`); неизвестный ключ — тихо.
    pub fn stop_loop(&mut self, key: u64) {
        if let Some(Some(mut emitter)) = self.loops.remove(&key) {
            emitter.stop();
        }
    }

    /// Сколько зацикленных звуков заведено (шов тестов).
    #[must_use]
    pub fn loop_count(&self) -> usize {
        self.loops.len()
    }

    /// Событие строки `teammate`: бросить кубик и, если лёг, поставить реплику В ОЧЕРЕДЬ. {ДИЗ}
    /// `sub_445AD0` (`0x445AD0`) целиком:
    ///
    /// ```text
    /// 0x445ADC  call 0x4FAB30      ; r = rand() * (1/32767)
    /// 0x445AE4  movss xmm0, [edi+8]; шанс = процент * 0.01
    /// 0x445AE9  comiss xmm0, r
    /// 0x445AED  jbe  выход         ; шанс <= r -> МОЛЧАТЬ, сравнение СТРОГОЕ
    /// 0x445B06  call [0x681248]    ; rand()
    /// 0x445B0E  div  esi           ; индекс = rand() % количество имён
    /// ```
    ///
    /// ⛔ Порядок бросков важен: сначала «звучать ли», потом «какой файл», оба из ОДНОГО потока
    /// `rand()`; иначе последовательность голосов разойдётся с оригиналом, а слухом не проверить.
    /// Отвечает, поставлена ли реплика в очередь.
    pub fn enqueue_teammate_cue(&mut self, cue: &SoundCue) -> bool {
        let Some(variant) = self.roll_cue(cue) else {
            return false;
        };
        self.queue.push_back(variant);
        true
    }

    /// Два броска `sub_445AD0` подряд («звучать ли» и «какой файл») под одним именем: через них
    /// проходит КАЖДОЕ событие банка, не только реплики отряда: `sub_444510` разводит события по
    /// трём веткам (`19`…`22` — очередь, `3`/`4`/`35`/`37` — сразу, остальные — с проверкой
    /// приоритета),
    /// и `sub_445AD0` стоит в конце всех трёх.
    fn roll_cue(&mut self, cue: &SoundCue) -> Option<String> {
        if cue.names.is_empty() {
            return None;
        }
        let chance = cue.percent as f32 * 0.01;
        if chance <= crate::logic::rng::crt_rand_unit() {
            return None;
        }
        let index = crate::logic::rng::crt_rand() as usize % cue.names.len();
        cue.path(index)
    }

    /// ≙ общая ветка `sub_444510` — реплика банка С ПРИОРИТЕТОМ. Порядок решения оригинальный:
    ///
    /// 1. **приоритетный гейт ДО кубика** (`sub_444510`): играть, только если текущей нет
    ///    (`*(this+7) == 0`) или её приоритет СТРОГО меньше (`*(текущая+64) < *(новая+64)`). Равный
    ///    НЕ перебивает, а проигравшая заявка жребия НЕ ТРАТИТ (`sub_445AD0` внутри ветки; лишний
    ///    бросок сдвинул бы общую последовательность `rand()`);
    /// 2. кубик (`Self::roll_cue`, два броска `sub_445AD0`);
    /// 3. запуск и — только если образец РЕАЛЬНО заиграл (`sub_445BA0` спрашивает эмиттер) —
    ///    перебивание текущей (`sub_449F70`) и запись новой в слот `*(this+7)`.
    ///
    /// ⚠️ **Двоякий смысл «не заиграло».** Звуковой системы нет (тест): реплика «доигравшая
    /// мгновенно», слот переезжает, арбитраж наблюдаем без устройства (как у
    /// [`Self::pump_voice_queue`]). Система ЕСТЬ, а образец не заиграл (нет файла, группа не
    /// резолвится) — `sub_445BA0 == 0`: текущая продолжает звучать, новая не запоминается.
    /// `flat`/`cycled` выбирают группу байтами записи: плоская — ветка `sub_448890`, позиционная —
    /// `sub_448930`, `cycled` — `charactercycled[2d]` против `character[2d]` ([`character_bank`]).
    /// Возвращает, заиграла ли реплика.
    #[expect(
        clippy::too_many_arguments,
        reason = "аргументы sub_444510: тело, схема, реплика, приоритет, позиция, два флага группы"
    )]
    pub fn play_body_cue(
        &mut self,
        body: usize,
        scheme: &str,
        cue: &SoundCue,
        priority: i32,
        position: [f32; 3],
        flat: bool,
        cycled: bool,
    ) -> bool {
        let bank = scheme.to_ascii_lowercase();
        // (1) гейт приоритета — до всякого жребия, сравнение строгое, как у оригинала.
        if let Some(current) = self.currents.get(&body) {
            if current.priority >= priority {
                return false;
            }
        }
        // (2) кубик.
        let Some(variant) = self.roll_cue(cue) else {
            return false;
        };
        // (3) запуск.
        let group = character_bank(flat, cycled);
        let mut voice = None;
        let started = match crate::sound_with(|sound| sound.create_emitter_variant(group, &variant))
        {
            Some(Some(mut emitter)) => {
                if !flat {
                    emitter.set_position(muffle::Vec3::new(position[0], position[1], position[2]));
                }
                emitter.play();
                voice = Some(emitter);
                true
            }
            _ => false,
        };
        if !started && crate::sound_is_up() {
            return false;
        }
        let event = if self.voice_event.is_empty() {
            "?".to_owned()
        } else {
            self.voice_event.clone()
        };
        let listener_distance = (!flat)
            .then_some(self.listener)
            .flatten()
            .map(|listener| distance(listener, position));
        let others = self.playing_voices_except(body);
        eprintln!(
            "{}",
            body_voice_log_line(&bank, body, &event, &variant, listener_distance, others)
        );
        self.voice_event.clear();
        // Перебить текущую — `sub_449F70` гасит голос прежней записи.
        if let Some(mut old) = self.currents.remove(&body) {
            if let Some(emitter) = old.voice.as_mut() {
                emitter.stop();
            }
        }
        if self.voice_log.len() == VOICE_LOG_LIMIT {
            self.voice_log.remove(0);
        }
        self.voice_log.push(variant.clone());
        self.currents.insert(
            body,
            CurrentVoice {
                variant,
                priority,
                voice,
            },
        );
        true
    }

    /// Называет строку `sounds.txt` (`selection`, `death`, ...) для следующего запуска реплики: она попадёт в журнал `kdr voice:`. Звук запуск не меняет.
    pub fn note_voice_event(&mut self, event: &str) {
        event.clone_into(&mut self.voice_event);
    }

    /// Где сейчас слушатель `muffle` (камера): только для строки журнала `kdr voice:` — расстояние до говорящего тела. Звук не меняет, слушателя двигает сама звуковая система.
    pub fn note_listener(&mut self, position: [f32; 3]) {
        self.listener = Some(position);
    }

    /// Сколько реплик ДРУГИХ тел и очереди отряда звучит прямо сейчас (живые эмиттеры; без звуковой системы — ноль): для журнала, видно ли наложение.
    fn playing_voices_except(&self, body: usize) -> usize {
        self.currents
            .iter()
            .filter(|(owner, _)| **owner != body)
            .filter_map(|(_, current)| current.voice.as_ref())
            .chain(
                self.current
                    .iter()
                    .filter_map(|speech| speech.voice.as_ref()),
            )
            .filter(|voice| voice.is_playing())
            .count()
    }

    /// Одна строка журнала на запущенную реплику: кто, по какой строке банка, какой файл.
    fn log_voice(&mut self, scheme: &str, event: &str, variant: &str) {
        eprintln!("kdrport voice: {scheme} event {event} -> {variant}");
        self.voice_event.clear();
    }

    /// Слот «что звучит сейчас» у тела — `*(this+7)` его банка.
    /// Диагностика и тестовый шов: `(образец, приоритет)`.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn voice_current(&self, body: usize) -> Option<(&str, i32)> {
        self.currents
            .get(&body)
            .map(|voice| (voice.variant.as_str(), voice.priority))
    }

    /// ≙ насос `sub_44A6A0`: если очередь не пуста и предыдущая реплика доиграла — начать
    /// следующую; зовётся каждый кадр. Без звуковой системы «доиграла» сразу, чтобы очередь не
    /// вставала колом. **Группа — [`GROUP_CHARACTER_2D`]: реплики отряда ПЛОСКИЕ.** Развилку
    /// выбирает байт `+4` записи банка (`!= 0` — плоская, `== 0` — позиционная [`GROUP_CHARACTER`];
    /// см. [`Self::enqueue_teammate_cue`]), он копируется из `+0x45` статической записи таблицы
    /// событий (адрес у [`EVENT_TEAMMATE`]). {ДАН} у четырёх записей `teammate` там `1`; у `death`
    /// — `0`; у `random sound` — `1` у `2d:` и `0` у `3d:`. Заодно голова `sub_44A820` — покадровая
    /// расчистка слотов «что звучит сейчас»: реплика, чей голос перестал играть, освобождает банк,
    /// и следующая любого приоритета снова может звучать.
    pub fn pump_voice_queue(&mut self) {
        self.currents.retain(|_, current| {
            current
                .voice
                .as_ref()
                .is_some_and(muffle::Emitter::is_playing)
        });
        if self
            .current
            .as_ref()
            .and_then(|voice| voice.voice.as_ref())
            .is_some_and(muffle::Emitter::is_playing)
        {
            return;
        }
        self.current = None;
        let Some(variant) = self.queue.pop_front() else {
            return;
        };
        let voice = match crate::sound_with(|sound| {
            sound.create_emitter_variant(GROUP_CHARACTER_2D, &variant)
        }) {
            Some(Some(mut emitter)) => {
                emitter.play();
                Some(emitter)
            }
            _ => None,
        };
        self.log_voice("teammate queue", EVENT_TEAMMATE, &variant);
        if self.voice_log.len() == VOICE_LOG_LIMIT {
            self.voice_log.remove(0);
        }
        self.voice_log.push(variant.clone());
        self.current = Some(Speech { variant, voice });
    }

    /// Завод пула болтовни ≙ имена cue из ячейки `random sound`, период после `=`, флаг `2d:`/`3d:`
    /// и позиция тела. Дедлайн первого жребия — сейчас (`*(this+17)` стартует нулём), прошлый
    /// индекс — «не играли» (`-1`). Живой наполнитель — UNRESOLVED-3 (кто тикает пул `sub_44A570`,
    /// не найден); пока пул заводят тесты и диагностика.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn set_cycled_chatter(
        &mut self,
        names: &[&str],
        interval: f32,
        flat: bool,
        position: [f32; 3],
        seed: u32,
    ) {
        self.cycled_chatter = Some(CycledChatter {
            names: names.iter().map(|name| (*name).to_owned()).collect(),
            interval,
            flat,
            position,
            last: None,
            next_at: 0.0,
            rng: CycledRng::new(seed),
        });
    }

    /// Говорит ли сейчас хоть одно тело или очередь отряда (по живым эмиттерам; без звуковой системы — никогда).
    #[must_use]
    pub fn voice_busy(&self) -> bool {
        self.currents
            .values()
            .filter_map(|current| current.voice.as_ref())
            .chain(
                self.current
                    .iter()
                    .filter_map(|speech| speech.voice.as_ref()),
            )
            .any(muffle::Emitter::is_playing)
    }

    /// Тик `sub_44A570`: дедлайн `*(this+17)` истёк — бросить `rand() % размер`, перебрасывать,
    /// пока выпала прошлая запись (пул из одного имени не перебрасывают: `if (v4 == 1) break`),
    /// сыграть в банке [`character_bank`] с флагом пула и назначить следующий дедлайн с джиттером
    /// `(0.9 + 0.2·rand01)·период` (форма `(часы·0.2 + 0.9)·период + дедлайн` оригинала; «часы» не
    /// копируем — джиттер, не расписание). Игра идёт МИМО приоритетного арбитража
    /// [`Self::play_body_cue`]: у тикера нет ни процента, ни приоритета — запись «выиграла»
    /// наступившим сроком. Запуск — тот же `sub_4489D0`: погасить прежний голос игрока
    /// (`sub_449F70`), зажечь новый.
    pub fn pump_cycled_chatter(&mut self, now: f32) {
        let Some(pool) = self.cycled_chatter.as_mut() else {
            return;
        };
        if pool.names.is_empty() || now < pool.next_at {
            return;
        }
        let len = pool.names.len();
        let mut index = pool.rng.next_u15() as usize % len;
        if let Some(last) = pool.last {
            // `while (*(this+4) != -1) { if (v4 == 1) break; if (i != last) break; i = rand()%v4; }`
            let mut guard = 0;
            while len > 1 && index == last && guard < CHATTER_REROLL_GUARD {
                index = pool.rng.next_u15() as usize % len;
                guard += 1;
            }
        }
        let variant = unit_variant_path(&pool.names[index]);
        let flat = pool.flat;
        let position = pool.position;
        pool.last = Some(index);
        let jitter = (CHATTER_JITTER_BASE + CHATTER_JITTER_SPAN * pool.rng.unit()) * pool.interval;
        pool.next_at += jitter.max(0.0);

        // sub_4489D0: прежний голос этого банка гасится, новый занимает место; голос паркуется как
        // у любой реплики порта (эмиттер muffle обязан пережить звук).
        let group = character_bank(flat, true);
        let voice = match crate::sound_with(|sound| sound.create_emitter_variant(group, &variant)) {
            Some(Some(mut emitter)) => {
                if !flat {
                    emitter.set_position(muffle::Vec3::new(position[0], position[1], position[2]));
                }
                emitter.play();
                Some(emitter)
            }
            _ => None,
        };
        if let Some(voice) = voice {
            self.active.push(voice);
        }
        if self.voice_log.len() == VOICE_LOG_LIMIT {
            self.voice_log.remove(0);
        }
        self.voice_log.push(variant);
    }

    /// Тик записи `random sound` банка схемы `scheme` — `sub_44A570`, зовётся `sub_44A820` на КАЖДОМ кадре каждого нарисованного тела схемы (`sub_44AF50`: `sub_44A820(банк, время, байт +585)`).
    /// `{ПСК sub_44A570}` ветки по флагу «перенести»: флаг взведён — дедлайн = `(rand01 + 0.5)·период + сейчас`, звука нет; иначе при `дедлайн < сейчас` и `сейчас − дедлайн > rand01·период` — жребий `rand() % размер` с перебросом, пока выпала прошлая запись (пул из одного имени не перебрасывают), игра, `дедлайн += (rand01·0.2 + 0.9)·период`.
    /// `{ПСК sub_44A820}` флаг взводится, когда: тело не нарисовано (`drawn == false`, байт `+585`); запись плоская и очередь реплик отряда не пуста (`this+6 != 0`); приоритет записи (`random sound` — `1`) НИЖЕ приоритета звучащей сейчас реплики банка (`запись+64 < текущая+64`). `period` — число после `=` ячейки, в секундах (единица времени тика — часы мира, как у `sub_44AF50`); `roll` — равномерное `[0, 1)` (`sub_4FAB30`/`rand()`), общий генератор мира. Возвращает, заиграла ли болтовня.
    pub fn tick_scheme_chatter(
        &mut self,
        pool: &ChatterPool<'_>,
        drawn: bool,
        now: f32,
        roll: &mut dyn FnMut() -> f32,
    ) -> bool {
        let ChatterPool {
            body,
            scheme,
            names,
            period,
            flat,
            position,
            priority,
            hold,
        } = *pool;
        if names.is_empty() {
            return false;
        }
        let bank_name = scheme.to_ascii_lowercase();
        let current_priority = self
            .currents
            .get(&body)
            .map_or(0, |current| current.priority);
        // {ВЫВ} замер владельца: фразы разных героев не накладываются — пока звучит чья-то реплика банка, болтовня переносится (у оригинала то же делает сравнение приоритетов внутри ОДНОГО банка).
        let someone_speaking = self.currents.values().any(|current| {
            current
                .voice
                .as_ref()
                .is_some_and(muffle::Emitter::is_playing)
        });
        let postpone = !drawn
            || hold
            || self.chatter_started_at == Some(now)
            || someone_speaking
            || (flat && !self.queue.is_empty())
            || priority < current_priority;
        let clock = self.scheme_chatter.entry((body, flat)).or_default();
        if postpone || !clock.armed {
            clock.armed = true;
            clock.next_at = (roll() + 0.5) * period + now;
            return false;
        }
        if clock.next_at >= now || now - clock.next_at <= roll() * period {
            return false;
        }
        let len = names.len();
        let draw = |roll: &mut dyn FnMut() -> f32| ((roll() * len as f32) as usize).min(len - 1);
        let mut index = draw(roll);
        if let Some(last) = clock.last {
            // `for (i = rand() % n; last != -1; i = rand() % n) { if (n == 1) break; if (i != last) break; }`
            let mut guard = 0;
            while len > 1 && index == last && guard < CHATTER_REROLL_GUARD {
                index = draw(roll);
                guard += 1;
            }
        }
        clock.last = Some(index);
        self.chatter_started_at = Some(now);
        clock.next_at += (roll() * CHATTER_JITTER_SPAN + CHATTER_JITTER_BASE) * period;
        let variant = unit_variant_path(&names[index]);
        // {ДАН} `sub_447440` пишет в запись `random sound` байты из `0x683EAC`: `+5` (CYCLED) = 0, `+4` (плоская) = 1, поэтому `sub_448890(…, 0)` берёт группу `character2d` — ОДНОКРАТНУЮ. Группа `charactercycled2d` несёт `repeat;` и играла бы одну фразу по кругу.
        let group = character_bank(flat, false);
        let voice = match crate::sound_with(|sound| sound.create_emitter_variant(group, &variant)) {
            Some(Some(mut emitter)) => {
                if !flat {
                    emitter.set_position(muffle::Vec3::new(position[0], position[1], position[2]));
                }
                emitter.play();
                Some(emitter)
            }
            _ => None,
        };
        self.log_voice(&bank_name, "random sound", &variant);
        // {ПСК sub_44A820} звучащая болтовня становится «текущей» репликой банка, прежняя гаснет (`sub_449F70`): следующая приказная реплика её перебьёт, а не наложится.
        if let Some(mut old) = self.currents.remove(&body) {
            if let Some(emitter) = old.voice.as_mut() {
                emitter.stop();
            }
        }
        if self.voice_log.len() == VOICE_LOG_LIMIT {
            self.voice_log.remove(0);
        }
        self.voice_log.push(variant.clone());
        self.currents.insert(
            body,
            CurrentVoice {
                variant,
                priority,
                voice,
            },
        );
        true
    }

    /// Тестовый и диагностический шов: последние реплики очереди в порядке запуска.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn voice_log(&self) -> &[String] {
        &self.voice_log
    }

    /// Тестовый шов: последние запросы позиционных звуков ([`Self::emit_at`]) в порядке запуска.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn emit_log(&self) -> &[String] {
        &self.emit_log
    }

    /// ≙ cue-ветка `SndPlayerImp` (`sub_558100` → `sub_558BF0(N)`): 2D-oneshot в НЕПОЗИЦИОННОЙ
    /// группе (`logic_2d` разрешается и кэшируется его же `sub_558740`), позиция не задаётся — звук
    /// интерфейса. Эмиттер паркуется в `Self::active` до конца голоса и убирается [`Self::reap`]:
    /// у оригинала ссылку бросают сразу после `play()` (`sub_558870`), у muffle эмиттер владеет
    /// голосом. Запись в [`Self::ui_log`] делается ВСЕГДА, и без звуковой системы: журнал «какой
    /// cue эмитирован», не «что слышно» (как [`Self::speech_held`]).
    pub fn play_ui_oneshot(&mut self, group: &str, variant: &str) -> bool {
        let started = match crate::sound_with(|sound| sound.create_emitter_variant(group, variant))
        {
            Some(Some(mut emitter)) => {
                emitter.play();
                self.active.push(emitter);
                true
            }
            _ => false,
        };
        if self.ui_log.len() == VOICE_LOG_LIMIT {
            self.ui_log.remove(0);
        }
        self.ui_log.push(variant.to_owned());
        started
    }

    /// Последние эмитированные UI-cue в порядке запуска — диагностический шов
    /// (перетаскивание/торговля/levelup/журнал); лимит хвоста как у [`Self::voice_log`].
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn ui_log(&self) -> &[String] {
        &self.ui_log
    }

    /// ≙ последняя строка `sub_45EBF0` плюс `WidgetSoundMgr::Player::vt[1]` (`sub_48CE90`): начать
    /// озвучку реплики и СОХРАНИТЬ дескриптор. Это `createEmitter`, а не `emitSound`: слот 2
    /// `ISound` (`sub_48CE90`) берёт постоянный источник и играет его. Позиции нет: реплика звучит
    /// поверх сцены. Прежняя реплика обрывается (`sub_45EBF0` гасит `this[25]` до записи нового
    /// дескриптора). **Множитель громкости `rec+36` = `2.0f`.** {ПСК} `sub_45EBF0` →
    /// `sub_48CAC0(файл, "COMMON", rec+36)` → `Sample+0x14` (`sub_48C5C0`, `*(this+5) = a4`) →
    /// хвост `sub_48CE90` применяет его через `IEmitter::vt+28` (`setVolume`). Порт ставит его ДО
    /// `play()` (у оригинала вызовы синхронны). ⚠️ Слышимость множителя зависит от единиц конверсии
    /// muffle → DSBVOLUME (UNRESOLVED-8): порт доставляет множитель до голоса, а `ds_volume_curve`
    /// моделирует потолок 0 dB DirectSound — с блоком COMMON из данных (без `volume`) 1.0×2.0
    /// упирается в потолок, как живой буфер DS.
    pub fn speak(&mut self, group: &str, variant: &str) -> bool {
        self.stop_speech();
        let voice = match crate::sound_with(|sound| sound.create_emitter_variant(group, variant)) {
            Some(Some(mut emitter)) => {
                emitter.set_volume(crate::logic::say::SPEECH_VOLUME);
                emitter.play();
                Some(emitter)
            }
            // Звуковой системы нет (тест) или образец не нашёлся: дескриптор всё равно заводится —
            // `sub_48CAC0` строит `Reference` безусловно, а живой голос (`Reference+8`) появляется
            // только внутри `sub_48CE90` и под проверкой `ISound::instance()`.
            _ => None,
        };
        let playing = voice.is_some();
        self.speech = Some(Speech {
            variant: variant.to_owned(),
            voice,
        });
        playing
    }

    /// ≙ хвост `sub_45D720`: `Player::vt[2]` (`sub_48D110`, прямой `Stop` без длительности), затем
    /// освобождение дескриптора.
    /// Затухания здесь нет и быть не должно: в коде оригинала его нет;
    /// «очень короткий фейд», который слышит владелец, — хвост буфера микшера
    /// ([`muffle::Emitter::stop`] снимает голос за `DECLICK_SECONDS`, чтобы не щёлкнуло).
    pub fn stop_speech(&mut self) {
        if let Some(mut speech) = self.speech.take() {
            if let Some(emitter) = speech.voice.as_mut() {
                emitter.stop();
            }
        }
    }

    /// Звучит ли реплика прямо сейчас — опрос микшера (`Reference+8` жив и голос не кончился).
    #[must_use]
    #[cfg(test)]
    pub fn speaking(&self) -> bool {
        self.speech
            .as_ref()
            .and_then(|speech| speech.voice.as_ref())
            .is_some_and(muffle::Emitter::is_playing)
    }

    /// Держится ли дескриптор реплики — то же поле `+0x64`, но БЕЗ опроса микшера: без звуковой
    /// системы голос не играет, а дескриптор оригинал всё равно заводит и освобождает; наблюдаемая
    /// часть теста.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn speech_held(&self) -> Option<&str> {
        self.speech.as_ref().map(|speech| speech.variant.as_str())
    }

    /// Убрать эмиттеры, чьи голоса кончились; раз в кадр — иначе стрельба уровня копила бы по
    /// эмиттеру на выстрел на весь сеанс.
    pub fn reap(&mut self) {
        self.active.retain(muffle::Emitter::is_playing);
    }

    /// Сколько одиночных эмиттеров ещё припарковано (тестовый и диагностический шов).
    #[must_use]
    #[cfg(test)]
    pub fn parked(&self) -> usize {
        self.active.len()
    }
}

impl std::fmt::Debug for SoundBridge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SoundBridge")
            .field("parked", &self.active.len())
            .finish()
    }
}
