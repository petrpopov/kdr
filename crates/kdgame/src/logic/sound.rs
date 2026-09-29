//! Sound: how a game event becomes the `(group, variant)` pair `Muffle::ISound` actually plays.
//!
//! `kdgame.exe` imports only four symbols from `muffle.dll` (`instance`/`initInstance`/
//! `shutInstance`/`isInitialized`, `imports.tsv`); everything else goes through the `ISound`
//! vtable. The shape of every call site is the same, and it is NOT `emitSound("<file>")`:
//!
//! 1. a GROUP name is resolved ONCE through slot `+32` and cached in a static
//!    (`"onetime"` in [`sub_558870`], `"logic_2d"` in [`sub_558740`], `"amb_onetime"` in
//!    `FixedSound`'s ctor `sub_4FA810`, `"looping"` in `ActiveSound`'s ctor `sub_4FA660`,
//!    `"lodinamic"`/`"lodinamiccycled"`/`"loambient"` in the per-object player's ctor
//!    `sub_40FC70`). The group is a `.seng` block that carries `use3D`/`repeat`/`distance` —
//!    `Scripts/Sound/*.seng`, shipped;
//! 2. the FILE is passed on every event as the **variant** string, built fresh, and the variant
//!    always spells a VFS path: `"sounds/" + name (+ ".wav")`. `sub_558650` is the canonical
//!    builder and is reproduced verbatim by [`variant_path`].
//!
//! So the port never needs a name→file table of its own: the file name comes from shipped data
//! (`weapons.txt:shot_sound`, `Scripts/species/sounds.txt`, `3DEffects.txt`'s sound column, a
//! `.mllev` object's `sounds=`) and this module only reproduces the two rules that turn it into a
//! call: which group, and what the variant string looks like.
//!
//! Not here, but SOLVED (W4c): the numeric activity/observer event codes
//! (`HumanSoundStrategy::sub_583800`, `ShootSndPlayer::sub_583AE0` → `sub_547660`). The `int`
//! goes through `sub_546540` — a shuffle table onto the KEYS of the static event table
//! `0x683E68`, i.e. rows of `Scripts/species/sounds.txt`, played from the OBSERVER'S OWN SCHEME
//! by `sub_445B40`; that mapping is [`event_voice`] below. The six `sound.seng` blocks
//! (`bullet`/`fierytrace`/`electrictrace`/`explosion`/`finallevel`/`orbitalstation`) are NOT
//! this chain and have no consumer at all — their names appear in no shipped binary.

use std::collections::BTreeMap;

/// 3-D one-shot group, resolved and cached by `SndPlayerImp`'s `sub_558870` (`0x558870`).
/// `Scripts/Sound/effects.seng`: `effect onetime { file "sounds/readyeffects/denied.wav";
/// distance 20.0 100.0; }` — the `file` is a placeholder the variant always overrides.
pub const GROUP_ONETIME: &str = "onetime";

/// Non-positional group, resolved and cached by `SndPlayerImp`'s `sub_558740` (`0x558740`).
/// `Scripts/Sound/logic.seng`: `effect logic_2d { no3D; }` — file-less by design.
pub const GROUP_LOGIC_2D: &str = "logic_2d";

/// One-shot positional group of `FixedSound`'s constructor `sub_4FA810` (`0x4FA810`) — the
/// effect-system sound with the `SndMov` column clear.
pub const GROUP_AMB_ONETIME: &str = "amb_onetime";

/// Looping positional group of `ActiveSound`'s constructor `sub_4FA660` (`0x4FA660`) — the
/// effect-system sound with the `SndMov` column set; `ActiveSound::sub_4FAA80` then keeps
/// pushing `setPosition`/`setVelocity` into the emitter as the effect moves.
pub const GROUP_LOOPING: &str = "looping";

/// One-shot group of a placed object's sound player, cached at `+80` by `sub_40FC70`
/// (`0x40FC70`) and chosen by `sub_410060` (`0x410060`) for slots 1 and 2.
pub const GROUP_LODINAMIC: &str = "lodinamic";

/// Looping group of the same player, cached at `+84`, chosen by `sub_410060` for slots 3 and 4.
pub const GROUP_LODINAMIC_CYCLED: &str = "lodinamiccycled";

/// The 3-D one-shot group every character VOICE plays in — `sub_448930` (`0x448930`) picks
/// between it and `charactercycled` on its `cycled` flag. `Scripts/Sound/character.seng`:
/// `speech character { distance 20.0 100.0; use3D; }`, file-less, so the variant is the whole
/// content of the sound.
pub const GROUP_CHARACTER: &str = "character";

/// Its non-positional twin, `sub_448890` (`0x448890`) — used for the `2d:`-marked cells of
/// `Scripts/species/sounds.txt`.
pub const GROUP_CHARACTER_2D: &str = "character2d";

/// The REPEATING (`repeat;`) twin of [`GROUP_CHARACTER`] — `sub_448930` (`0x448930`) picks it
/// when its `cycled` argument is non-zero. `Scripts/Sound/character.seng`:
/// `speech charactercycled { distance 20.0 100.0; repeat; use3D; }`.
pub const GROUP_CHARACTER_CYCLED: &str = "charactercycled";

/// The repeating non-positional bank — `sub_448890` (`0x448890`) with a non-zero `cycled`
/// argument: `speech charactercycled2d { distance 20.0 49.0; repeat; no3D; }`.
pub const GROUP_CHARACTER_CYCLED_2D: &str = "charactercycled2d";

/// ⭐ **W4a: банк реплики персонажа по паре флагов (2D, CYCLED)** — вся развилка
/// `sub_448930`/`sub_448890` (`0x448930`/`0x448890`): обе функции строят имя банка из
/// ДВУХ своих битов и уходят в общий запуск `sub_4489D0` (разрешение группы слотом `+32`
/// `Muffle::ISound`, эмиттер слотом `+8`, игра слотом `+16` с часами `sub_403A90`).
///
/// Источник флагов у тикеров пула (`sub_445AD0`/`sub_44A570`): байт `+4` записи пула — 2D,
/// байт `+5` — CYCLED; `sub_448930(v4, v5)`/`sub_448890(v4, v5)` получают второй как свой
/// аргумент `a2`.
#[must_use]
pub fn character_bank(flat: bool, cycled: bool) -> &'static str {
    match (flat, cycled) {
        (false, false) => GROUP_CHARACTER,
        (false, true) => GROUP_CHARACTER_CYCLED,
        (true, false) => GROUP_CHARACTER_2D,
        (true, true) => GROUP_CHARACTER_CYCLED_2D,
    }
}

/// Third group the object player caches (`+88`, `sub_40FC70`). No branch of `sub_410060` selects
/// it, so nothing in the port emits with it either; named here because the constructor proves the
/// handle is taken.
pub const GROUP_LOAMBIENT: &str = "loambient";

/// `"sounds/" + lowercase(name)`, plus `".wav"` unless the name already contains it — the
/// variant string every `SndPlayerImp` event builds, `sub_558650` (`0x558650`), read verbatim:
///
/// ```text
/// for c in name: *out++ = tolower(c)
/// if (rfind(".wav", npos) == npos) out += ".wav"
/// return "sounds/" + out
/// ```
///
/// Two details are the original's, not tidy-ups of it: the test is `rfind` over the WHOLE string
/// (any `.wav` anywhere suppresses the suffix, not just a trailing one), and the lower-casing
/// happens BEFORE the test, so a name spelled `A.WAV` gets no second extension.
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

/// `"sounds/" + name + ".wav"`, unconditionally and without lower-casing — the builder every
/// call site OUTSIDE `SndPlayerImp` uses:
///
/// * the placed-object player, `sub_410060` (`0x410060`), which concatenates the static strings
///   `unk_70BEC0` (`"sounds/"`, initialised by `sub_6794D0`) and `unk_70BECC` around the slot text;
/// * `FixedSound`'s constructor `sub_4FA810` (`0x4FA810`) and `ActiveSound`'s `sub_4FA660`
///   (`0x4FA660`), which both build `"sounds/"` then `+= sub_404100(name, ".wav")`;
/// * the periodic level-sound player `sub_4210E0` (`0x4210E0`), same shape.
///
/// Deliberately NOT [`variant_path`]: only `sub_558650` lower-cases and only `sub_558650` tests
/// for an already-present extension. (`unk_70BECC`'s own initialiser is not in the decompiled
/// corpus; that it holds `".wav"` is read off the three siblings that spell the literal — вывод.)
#[must_use]
pub fn plain_variant_path(name: &str) -> String {
    format!("sounds/{name}.wav")
}

/// `"sounds/units/" + name + ".wav"` — the character-voice builder, `sub_448240` (`0x448240`),
/// which concatenates the static `unk_70C49C` (`"sounds/units/"`) with a token that has already
/// had **every** whitespace character removed by `sub_491DD0` (`0x491DD0`) — not trimmed, removed.
#[must_use]
pub fn unit_variant_path(name: &str) -> String {
    format!("sounds/units/{}.wav", strip_whitespace(name))
}

/// `sub_491DD0` (`0x491DD0`): copy the string, dropping every `isspace` character. Interior
/// spaces go too, which is why `"guard/death_01, guard/death_02"` splits cleanly on `,` without
/// a trim step.
#[must_use]
pub fn strip_whitespace(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

/// Which cached group a placed object's sound slot plays in, `sub_410060` (`0x410060`):
///
/// * slot `0` — never plays. The method's guard is `if (newState != 0 && !slotText.empty())`,
///   so index 0 is unreachable by construction (it is also the "no sound" column in the shipped
///   `sounds=` strings, which spell it `none`);
/// * slots `3` and `4` — `*(this+84)`, the **looping** `lodinamiccycled` handle;
/// * slots `1` and `2` — `*(this+80)`, the one-shot `lodinamic` handle.
#[must_use]
pub fn object_slot_group(slot: usize) -> Option<&'static str> {
    match slot {
        3 | 4 => Some(GROUP_LODINAMIC_CYCLED),
        1 | 2 => Some(GROUP_LODINAMIC),
        _ => None,
    }
}

/// The slot a placed object plays when it STARTS moving, `sub_426BD0` (`0x426BD0`):
/// `v8 = 2; if (currentState != 0.0) v8 = 1;` — 1 when it was open, 2 when it was shut.
#[must_use]
pub fn object_motion_slot(state_before: f32) -> usize {
    if state_before != 0.0 {
        1
    } else {
        2
    }
}

/// The slot it switches to when the movement ENDS, `sub_427EE0` (`0x427EE0`):
/// `v11 = 4; if (finalState != 0.0) v11 = 3;` — 3 settled open, 4 settled shut. Both are looping
/// ([`object_slot_group`]), i.e. an end state is a steady hum, not a one-shot.
#[must_use]
pub fn object_settled_slot(state_after: f32) -> usize {
    if state_after != 0.0 {
        3
    } else {
        4
    }
}

/// ⭐ **KDR-128** ≙ хвост `sub_402650` — старт игрового сеанса применяет ВСЕ ЧЕТЫРЕ громкости
/// из реестра к группам `ISound` слотом +40, каждая с масштабом `*0.01`
/// (`[ПСК, idalib]`: effects→гр. 3, ambient→гр. 5, music→гр. 1, voices→гр. 2; константа
/// `0.01` — `[0x480C74: mulss xmm0, [0x6822EC]]`). Зовётся из загрузки уровня
/// (`GameScene::start_level_music`) рядом со стартом темы — до первого ползунка у звука
/// уже правильная громкость. Без звуковой системы — тихий пропуск (`Sound::with` = `None`).
///
/// Пары «ключ → группа» — те же, что в [`crate::logic::options::volume_group`]; здесь они
/// в форме «ключ реестра», там — в форме «запись настроек».
pub fn apply_registry_volumes(cfg: &crate::core::config::SystemConfig) {
    for (key, group) in [
        ("game.sound.effectsvol", 3usize),
        ("game.sound.ambientvol", 5),
        ("game.sound.musicvol", 1),
        ("game.sound.voicesvol", 2),
    ] {
        let volume = cfg.int(key) as f32 * 0.01;
        muffle::Sound::with(|sound| sound.set_group_volume(group, volume));
    }
}

/// A `Scripts/species/sounds.txt` cell: the sound names it offers and the percentage written
/// after `=`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SoundCue {
    /// The `,`-separated names, whitespace already removed, in file order. Duplicates are KEPT:
    /// `player`'s `lucky strike` cell lists `hacker/ls_01` twice, which doubles its odds.
    pub names: Vec<String>,
    /// The number between `=` and the terminating `%` or `;`. `0` when the cell had none.
    pub percent: i32,
}

impl SoundCue {
    /// The `index`-th name as a VFS path (`sounds/units/<name>.wav`).
    #[must_use]
    pub fn path(&self, index: usize) -> Option<String> {
        self.names.get(index).map(|name| unit_variant_path(name))
    }
}

/// One cell of `Scripts/species/sounds.txt`, parsed exactly the way `sub_448240` (`0x448240`)
/// parses it:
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
/// `key` is the per-row sub-key held at `+30` of the event table at `0x683E68` (stride 72): the
/// `random sound` row uses `"2d:"`, the `treatment`/`teammate` rows use `"high:"`, `"come:"`,
/// `"dismiss:"` and `"leave:"`, and every other row — including `death` — uses the empty key,
/// i.e. reads from the start of the cell.
///
/// Returns `None` for a cell that never reaches an `=`, which is how the shipped file spells "no
/// sound for this character" (most cells are empty).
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

/// `Scripts/species/sounds.txt` — the per-character sound scheme table.
///
/// `sub_448F40` (`0x448F40`) reads it into a two-level map keyed **column header first**:
/// `schemes[row0[i]][col0[j]] = cell[j][i]`, skipping empty cells. Column headers are character
/// scheme names (`player`, `guard`, `soldier`, …) and row headers are event names that match the
/// static table at `0x683E68` (`random sound`, `hurt`, `critical hurt`, `lucky strike`, `death`,
/// `enemy sighted`, …). `sub_447440` then walks that table per scheme and hands each cell to
/// [`parse_cue`].
#[derive(Debug, Clone, Default)]
pub struct SoundSchemes {
    schemes: BTreeMap<String, BTreeMap<String, String>>,
}

impl SoundSchemes {
    /// Row 0 is the header (column = scheme name), column 0 is the event name. `sub_448F40`'s
    /// loops both start at 1, so the `A1` cell (`sound scheme name`) and the `Priority` column
    /// are read as an ordinary scheme/event pair rather than skipped — reproduced as-is, since
    /// no lookup this port makes ever asks for them.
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

    /// The raw cell for one scheme/event pair.
    #[must_use]
    pub fn cell(&self, scheme: &str, event: &str) -> Option<&str> {
        self.schemes
            .get(&scheme.to_ascii_lowercase())?
            .get(&event.to_ascii_lowercase())
            .map(String::as_str)
    }

    /// The parsed cue for one scheme/event pair, with the empty sub-key every row but
    /// `random sound`/`treatment`/`teammate` uses.
    #[must_use]
    pub fn cue(&self, scheme: &str, event: &str) -> Option<SoundCue> {
        parse_cue(self.cell(scheme, event)?, "")
    }

    /// [`Self::cue`] с ПОДКЛЮЧОМ — для строк, у которых в одной клетке лежит несколько реплик:
    /// `random sound` (`2d:`/`3d:`), `treatment` (`low:`/`med:`/`high:`) и `teammate`
    /// ([`TEAMMATE_COME`] и три соседа). Подключ — поле `+0x1E` записи таблицы `0x683E68`.
    #[must_use]
    pub fn cue_with_key(&self, scheme: &str, event: &str, key: &str) -> Option<SoundCue> {
        parse_cue(self.cell(scheme, event)?, key)
    }

    /// ⭐ **KDR-147 (TD-A02): ПРИОРИТЕТ строки** — колонка `Priority` таблицы
    /// `Scripts/species/sounds.txt` (вторая колонка шапки; значение общее для всех схем).
    ///
    /// Так же его достаёт оригинал: `sub_447440` спрашивает у разобранной таблицы пару
    /// `("Priority", имя строки)` и кладёт `atoi` в `запись+0x40` банка — то место, с которым
    /// `sub_444510` сравнивает новую реплику. Разбор идёт СНИЗУ с данными, поэтому здесь нет
    /// ни одной зашитой цифры. Строки без числа (и пустая колонка) — `0`, как даёт `atoi`.
    #[must_use]
    pub fn priority(&self, event: &str) -> i32 {
        self.cell("priority", event)
            .and_then(|cell| cell.trim().parse::<i32>().ok())
            .unwrap_or(0)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.schemes.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.schemes.is_empty()
    }
}

/// The event row of `Scripts/species/sounds.txt` a killed body plays — `death` is the literal
/// row name in the shipped file and the literal string at `0x684018` in the event table.
pub const EVENT_DEATH: &str = "death";

/// The row a body plays when it takes damage but lives (`0x683F88` spells `critical hurt`; the
/// plain `hurt` row's own name is 4 characters and so below the string-dump threshold, but the
/// shipped file has it and it sits between `run` and `critical hurt`, exactly where the table's
/// 72-byte stride puts the two unnamed entries).
pub const EVENT_HURT: &str = "hurt";

/// ⭐ Строка `teammate` таблицы `Scripts/species/sounds.txt` — четыре реплики о составе отряда,
/// все четыре в ОДНОЙ клетке, разделённые подключами.
///
/// [ДАН/ДИЗ] Статическая таблица описаний событий `0x683E68` (шаг `0x48`) несёт четыре записи с
/// именем схемы `teammate` и подключами `come:` / `dismiss:` / `new:` / `leave:` (VA `0x684330`,
/// `0x684378`, `0x6843C0`, `0x684408`; ключи банка `19`…`22`). Разбор —
/// `docs/audit/recon-recruit-phrases.md` §2.4.
pub const EVENT_TEAMMATE: &str = "teammate";

/// Подключ реплики НОВИЧКА («я в деле»). Шлётся ему самому.
pub const TEAMMATE_COME: &str = "come:";
/// Подключ ОТВЕТА остальных на новичка. Шлётся каждому члену отряда, кроме него.
pub const TEAMMATE_NEW: &str = "new:";
/// Подключ реплики ВЫГНАННОГО. Шлётся ему самому.
pub const TEAMMATE_DISMISS: &str = "dismiss:";
/// Подключ ОТВЕТА остальных на уход. Шлётся каждому оставшемуся.
pub const TEAMMATE_LEAVE: &str = "leave:";

/// ⭐ Четыре строки таблицы звуков, которые тело говорит, когда в РУКЕ оказывается ствол
/// подходящего класса. Порядок — тот, в каком их проверяет `sub_5805B0`, он же порядок битов
/// [`WeaponVoice::bit`].
///
/// `[ДАН]` Записи `29`…`32` статической таблицы описаний событий `0x683E68` (шаг `0x48`):
/// имя строки лежит В САМОЙ записи (`+0`, ASCII), подключа нет (`+0x1E` пустой), ключ банка
/// (`+0x40`) равен `29`…`32`, а байт `+0x45` у всех четырёх — `1`, то есть реплика ПЛОСКАЯ
/// ([`GROUP_CHARACTER_2D`]). Байты прочитаны из образа, не с псевдокода.
pub const EVENT_GOT_ROCKET_LAUNCHER: &str = "got rocket launcher";
/// См. [`EVENT_GOT_ROCKET_LAUNCHER`]; запись `30`, ключ банка `30`.
pub const EVENT_GOT_AUTOCANNON: &str = "got autocannon";
/// См. [`EVENT_GOT_ROCKET_LAUNCHER`]; запись `31`, ключ банка `31`.
pub const EVENT_GOT_SHOTGUN: &str = "got shotgun";
/// См. [`EVENT_GOT_ROCKET_LAUNCHER`]; запись `32`, ключ банка `32`.
pub const EVENT_GOT_ENERGY_GUN: &str = "got energy gun";

/// ⭐ **KDR-147**: имена прочих строк таблицы `Scripts/species/sounds.txt`, которые переводит
/// `sub_583800`/соседние обработчики. Имя строки — запись `+0x00` статической таблицы
/// `0x683E68`, прочитана из образа побайтово; приоритеты этих строк — колонка `Priority` той
/// же таблицы звуков ([`SoundSchemes::priority`]).
pub const EVENT_LUCKY_STRIKE: &str = "lucky strike";
/// «По мне попали тяжело» — код `39` шлёт `sub_584D60` ЖЕРТВЕ, когда выстрел пришёлся в
/// голову (`v41 == 1`; коды зон `sub_537790`: 1=голова, 2=корпус, 3=руки, 4=ноги).
pub const EVENT_CRITICAL_HURT: &str = "critical hurt";
/// «Принял приказ идти» — хвост `sub_56BB00` `[ДИЗ 0x56BC96: sub_518BA0(0x28)]`.
pub const EVENT_MOVE_COMMAND: &str = "move command";
/// «Меня выбрали» — код `41`, отправитель Selector (`sub_56B0E0`).
pub const EVENT_SELECTION: &str = "selection";
/// «Принял приказ атаковать» — код `42`, отправитель AttackCursorMgr (`sub_56BD50`).
pub const EVENT_ATTACK_COMMAND: &str = "attack command";
/// «Открыть не удалось» — код `48` (`sub_546540(21) = 26`).
pub const EVENT_OPEN_FAILED: &str = "open failed";
/// «Открыть удалось» — код `49` (`sub_546540(20) = 25`); порядок ключей у пары
/// open failed/succeed ОБРАТНЫЙ порядку строк.
pub const EVENT_OPEN_SUCCEED: &str = "open succeed";
/// «Водителя нет» — код `51`, отправитель тот же `sub_56BB00`, что и у приказа идти:
/// клик по машине без водителя (`gf_no_driver`) `[ДИЗ 0x56BC72: push 0x33]`.
pub const EVENT_CAR_DRIVE_FAILED: &str = "car drive failed";
/// «Новый уровень» — код `50`, отправители `sub_514190`/`sub_518D40` (опыт за навык).
pub const EVENT_LEVELUP: &str = "levelup";
/// «Кидаю плазменную гранату» — код `52`, отправитель `sub_5BE6C0` (`sub_546540(28) = 33`).
pub const EVENT_USING_PLASMA_GRENADE: &str = "using plasma grenade";
/// «Нет линии огня» — код `19`; отправитель `sub_5B9760` собирает рядом сообщение из
/// `str_res["no_lof"]`, что и подтверждает семантику.
pub const EVENT_NO_LINE_OF_FIRE: &str = "no line of fire";

/// ⭐ **п.31 аудита (§A8): строки, чьи отправители подключены этой задачей.** Отправители —
/// наблюдатели `StrategyDetail::ShootSndPlayer`/`VisSndPlayer` композита `sub_57EBA0`
/// (см. [`UNWIRED_VOICE_LINES`] — там полная карта класса); здесь только имена строк.
///
/// «Увидел врага» — `sub_583BF0` (слот 1 SpectatorObserver'а `VisSndPlayer`), ключ `4`.
pub const EVENT_ENEMY_SIGHTED: &str = "enemy sighted";
/// «Девушка» — там же, ключ `5`; гейт `sub_581FA0` — ИМЯ СХЕМЫ цели, а не «пол» вообще:
/// `[ДАН]` пара глобалов `0x7071A4`/`0x7071A8` указывает на `"stripper"` (VA `0x694448`) и
/// `"high_stripper"` (VA `0x694454`), и `sub_581FA0` сравнивает с ними строку сущности.
pub const EVENT_PRETTY_GIRL: &str = "pretty girl";
/// Схемы, на которые реагирует «pretty girl» ([`EVENT_PRETTY_GIRL`]); VA строк — в её доке.
pub const PRETTY_GIRL_SCHEMES: [&str; 2] = ["stripper", "high_stripper"];
/// «Бьют по мне» — `sub_5833B0` (case `6` GameObserver'а `ShootSndPlayer`), ключ `10`:
/// цель выстрела говорит про себя.
pub const EVENT_UNDER_FIRE: &str = "under fire";
/// «Три промаха подряд» — `sub_583B20` (EntityObserver `ShootSndPlayer`, код `43`), ключ `9`.
pub const EVENT_CRITICAL_MISS: &str = "critical miss";
/// «Враг умер» — `sub_5832E0` (case `3` GameObserver'а), ключи `18`/`19` → записи `23`/`24`.
pub const EVENT_ENEMY_DIED: &str = "enemy died";
/// Подключ «враг умер» плоской ветки (ключ `18`, запись `23`).
pub const ENEMY_DIED_2D: &str = "2d:";
/// Подключ «враг умер» позиционной ветки (ключ `19`, запись `24`).
pub const ENEMY_DIED_3D: &str = "3d:";
/// «Вижу взрыв термоплазмы» — `sub_583240` (case `1` GameObserver'а), ключ `29` → запись `34`.
pub const EVENT_SAW_TERMOPLASMA: &str = "saw termoplasma exlosion";
/// Строка сравнения `sub_583240` (`sub_4048D0(payload+5, off_7071AC)`): глобал `0x7071AC`
/// указывает на `"hit_large_plasma_explosion"` (VA `0x694464`, прочитано из образа побайтово).
/// Это имя эффекта ПРИЛЁТА плазменного боеприпаса (`ammunition.txt`: `plasma_grenade`,
/// `plasma_small_missile`) — сравнивается СЫРОЕ имя из таблицы, до развилки исходов.
pub const TERMOPLASMA_EXPLOSION_EFFECT: &str = "hit_large_plasma_explosion";
/// Строка `treatment` — три подключения, выбираемые порогами опасности.
pub const EVENT_TREATMENT: &str = "treatment";
/// Подключ «лечат» лёгкой степени — ключ `12` → запись `16` (низкая опасность).
pub const TREATMENT_LOW: &str = "low:";
/// Подключ «лечат» средней степени — ключ `11` → запись `17`.
pub const TREATMENT_MED: &str = "med:";
/// Подключ «лечат» тяжёлой степени — ключ `13` → запись `18`.
pub const TREATMENT_HIGH: &str = "high:";

/// ⭐ `sub_5816F0` целиком (`0x5816F0`, 39 байт): пороги эскалации «enemy sighted» →
/// `treatment low/med/high` по сумме `danger_points` видимых врагов.
///
/// ```text
/// if ( a1 > 30 ) return 2 * (a1 > 80) + 11;   // 31..80 -> 11 (med), > 80 -> 13 (high)
/// else return 12;                             // <= 30 -> 12 (low)
/// ```
///
/// Развилка снимана с дизассемблера ветвления, константы `30`/`80` — Immediate операндов.
/// Возврат — подключ [`EVENT_TREATMENT`].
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
    /// Строка таблицы `Scripts/species/sounds.txt`.
    pub event: &'static str,
}

/// ⭐ **Развилку решает КАЛИБР**, а не класс из `hold_type`.
///
/// `[ДИЗ]` `sub_5805B0` (`0x5805B0`), четыре ветки подряд одной формы:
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
/// Константы прочитаны из образа побайтово. Сравнение — точное равенство (`ucomiss`), поэтому
/// здесь тоже `==`: разбор колонки даёт ровно тот же `f32`, что и константа в образе.
///
/// `[ДАН]` Подтверждение по данным `weapons.txt`: `1.8` несут `briggit`, `brooklin`, `motty`,
/// `rk12`; `1.1` — `lok`, `beyker`, `mark8`, `mark21`, `simoto_m`, `simoto_mu`; `2.0` —
/// `white_wolf`, `wolf2`, `wolf2_upg`; `3.1` — `energic`, `mark4`. Ровно по одному классу
/// оружия на константу.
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

/// ⭐ **KDR-147 (TD-A01): одна реплика банка персонажа** — строка таблицы
/// `Scripts/species/sounds.txt` с её подключом и флагом «плоская».
///
/// Поля — три читаемых байта записи статической таблицы событий `0x683E68` (шаг `0x48`,
/// прочитана из образа `kdgame.exe` побайтово, `docs/audit/recon-recruit-phrases.md` §2.4):
/// `row` — имя записи `+0x00` (оно же имя строки таблицы звуков), `subkey` — подключ `+0x1E`,
/// `flat` — байт `+0x45`: `1` — реплика звучит ПЛОСКО (группа [`GROUP_CHARACTER_2D`],
/// `sub_448890`), `0` — позиционно из точки тела ([`GROUP_CHARACTER`], `sub_448930`).
/// Развилка снята с `sub_445AD0`: `cmp byte [edi+4], 0; je 0x448930`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VoiceLine {
    /// Имя строки `sounds.txt` (запись `+0x00` таблицы `0x683E68`).
    pub row: &'static str,
    /// Подключ (запись `+0x1E`); пустой — клетка читается от начала.
    pub subkey: &'static str,
    /// Байт `+0x45` записи: плоская (`character2d`) или позиционная (`character`).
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

/// ⭐ **KDR-147: перевод КОДА ШИНЫ СУЩНОСТИ в реплику банка** — весь `switch`
/// `sub_583800` (`0x583800`), по ветке на код.
///
/// Аргументы не выдуманы: каждая пара `(код → N)` снята с вызова
/// `sub_547660(сущность, N)` в своей ветке декомпиляции, а N → ключ банка — с таблицы
/// `sub_546540`; имена строк и подключи — из самого образа (таблица `0x683E68`, дамп
/// побайтово: `sub_583800` → `sub_546540` → ключ банка `+0x40` записи → строка `+0x00`).
///
/// ⛔ **Эта таблица опровергает раскладку `docs/audit/2026-08-24-registry-06-observer-bus.md`
/// §2.1/§2.2.** Список индексов там построен на сквозной нумерации строк и НЕ знает про
/// пропуск ключей `3`/`4` (две жёсткие записи «termoscanner», которые `sub_447440` вставляет
/// хвостом с приоритетом 100). Отсюда в старом списке «27 open failed, 28 open succeed,
/// 33 got shotgun, 36 saw termoplasma»; в образе же ключи такие: `open succeed = 25`,
/// `open failed = 26`, `car drive failed = 27`, `levelup = 28`, `using plasma grenade = 33`,
/// `no line of fire = 36`. Проверка вторым независимым фактом: отправитель кода `19`
/// (`sub_5B9760`) собирает сообщение из `str_res["no_lof"]` — то есть код `19` ведёт к строке
/// `no line of fire` (ключ 36), а НЕ к «saw termoplasma exlosion» (ключ 34), как было записано.
///
/// `None` — ветки в `sub_583800` нет (коды вне шестнадцати подписок) или ветка НЕ реплика:
/// код `36` играет ЗВУК САМОГО ОРУЖИЯ (`sub_516AF0` → `SndPlayerImp`, `sub_558100`) мимо
/// банка персонажа, поэтому реплики у него нет.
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

/// ⭐ **Заглушка строк банка `0x683E68`, оставшихся без отправителя** (п.31 аудита, §A8:
/// проводка 2026-09-28 подключила остальных — см. константы выше и разносчиков в
/// `level::scene`: `vis_snd_player_notices`, `shoot_snd_player_*`).
///
/// Это ВСЕ строки таблицы звуков, у которых в порте НЕТ отправителя, — с тем, КТО шлёт их
/// у оригинала и почему проводка невозможна. Ничего из перечисленного порт не играет;
/// задачи это не прячутся.
///
/// Отправители сняты с дизассемблирования и декомпиляции:
///
/// * `sub_448B40` (`0x448B40`) — драйвер СОСТОЯНИЯ ТЕЛА: зовёт `sub_444510` СЫРЫМИ ключами
///   по битам состояния (`this+86`): бит `1` → ключ `2` (ленивка), бит `8` → `3` и бит
///   `0x100` → `4` (шаг/бег — зацикленные termoscanner-записи, старт/стоп парой
///   `0x8000|3`/`0x8000|4`), бит `4` → `5` (`hurt`) — ⭐ ПОДКЛЮЧЁН: порт играет его из
///   `note_action_played` (смена движения на `Action::Hurt`), бит `0x80` → `8` (`death`,
///   играет `GameScene::play_voice`), бит `0x20` → `35` (`using plasma grenade`, стоп
///   `0x8000|35`). Прочие состояния шлют стоп-пары `0x8000|3`/`0x8000|4` и `0x8000|37`.
///   ⛔ `lazy` (бит 1) ОСТАЁТСЯ без отправителя: у порта переход `Stay → Lazy` живёт в
///   РЕНДЕР-ИНСТАНЦИИ (`level::skin_pass`, `logic::idle::dispatch`) и не проходит через
///   логический слой `note_action_played` — шва к банку нет, заводить его ради одной
///   строки — архитектурный вопрос владельцу.
/// * `random sound` (ключи `0`/`1`) — в эту таблицу НЕ входит ни один `switch`: случайная
///   болтовня живёт на периодическом таймере (после `=` там ИНТЕРВАЛ — у `player` `600`,
///   не процент), и его обработчик не найден (`recon-recruit-phrases.md`,
///   `UNRESOLVED` №3). Плюс запись `2d:` помечена байтом `+0x3C = 1`, а `sub_445AD0`
///   отказывается играть запись с ненулевым `+0` — «random sound 2d» у оригинала не звучит
///   ВООБЩЕ. Оба факта запрещают подавать эту строку в общий процентный проигрыватель.
/// * Ключи `3`/`4` (termoscanner) и `37` — жёсткие записи `sub_447440` («termoscanner=100%»,
///   приоритет 100) и ветка «мимо банка» (`sub_444510`: ключи `3`/`4`/`35`/`37` играются
///   СРАЗУ, без приоритета и без попадания в слот текущей). Ключ `37` кроме того — цель
///   СТОП-вызова `0x8000|37` (`32805`), которым `sub_583630` гасит «no line of fire» при
///   смене предмета на не-оружие.
pub const UNWIRED_VOICE_LINES: [(&str, &str, bool, u16, &str); 4] = [
    // (строка, подключ, плоская, ключ банка, отправитель оригинала)
    (
        "lazy",
        "",
        false,
        2,
        "sub_448B40 бит 1 (покой); у порта переход живёт в рендер-инстансе — шва нет",
    ),
    (
        "random sound",
        "2d:",
        true,
        0,
        "периодический болтун; запись +0x3C=1 — не звучит вовсе (UNRESOLVED №3)",
    ),
    (
        "random sound",
        "3d:",
        false,
        1,
        "периодический болтун; после `=` ИНТЕРВАЛ (player 600); обработчик не найден",
    ),
    (
        "walk/run termoscanner",
        "",
        true,
        3,
        "sub_448B40 биты 8/0x100 — зацикленный банк sub_447440 (100%), вне арбитража",
    ),
];

/// The playable side of `Muffle::ISound` for the game layer.
///
/// The original throws the `IEmitter` away as soon as it has called `play()` (`sub_558870`
/// releases its reference on the next line) because the sound system owns the voice from then on.
/// This port's [`muffle::Emitter`] stops its voices when it drops, so a fire-and-forget positional
/// sound has to be parked somewhere until it finishes — that is all this type is. Nothing here
/// touches the audio device when `muffle` was never initialised (`Sound::with` answers `None`),
/// so a headless test or a machine with no output device plays no sound and reports no error.
pub struct SoundBridge {
    active: Vec<muffle::Emitter>,
    /// ⭐ **L2/L2б** ≙ `DialogScreen+0x64`: ОДИН голос, чей дескриптор хранят, чтобы потом его
    /// оборвать. В оригинале такой ровно один — озвучка реплики, и держит её само окно.
    ///
    /// `[ДИЗ]` `sub_45EBF0` кладёт ответ `sub_48CAC0` в поле окна `+0x64`, а хвост `sub_45D720`
    /// после выхода из вложенного цикла зовёт `WidgetSoundMgr::Player::vt[2]` (`sub_48D110`) —
    /// прямой `Stop` — и освобождает дескриптор. Разбор:
    /// `docs/audit/recon-l1-l2b-dialog-window-and-voice.md` §2.
    speech: Option<Speech>,
    /// ⭐ **Единственная ПОСЛЕДОВАТЕЛЬНАЯ очередь звука в игре** — реплики о составе отряда.
    ///
    /// `sub_444510` кладёт их в `deque`, а насос `sub_44A6A0` запускает следующую только когда
    /// предыдущая доиграла (`docs/audit/recon-recruit-phrases.md`). Всё остальное в игре звучит
    /// поверх, не дожидаясь никого, — оттого очередь и живёт отдельным полем, а не общим
    /// [`Self::active`].
    ///
    /// Хранятся уже РАЗЫГРАННЫЕ имена образцов: кубик бросается в момент события
    /// (`sub_445AD0`, [`crate::logic::rng::CrtRand`]), а не в момент проигрывания.
    queue: std::collections::VecDeque<String>,
    /// Та реплика, что звучит сейчас, — и её голос, если звуковую систему удалось поднять.
    /// `voice == None` (нет устройства, тест) означает «доиграла мгновенно»: ждать нечего.
    current: Option<Speech>,
    /// Последние [`VOICE_LOG_LIMIT`] реплик банка, В ПОРЯДКЕ ЗАПУСКА — диагностический шов.
    ///
    /// Сюда попадает и очередь отряда ([`SoundBridge::pump_voice_queue`]), и плоские реплики,
    /// звучащие сразу ([`SoundBridge::play_flat_cue`]), и приоритетные реплики тела
    /// ([`SoundBridge::play_body_cue`]): у них общий кубик и общий банк, а на машине без звука
    /// ни то, ни другое иначе не наблюдается.
    ///
    /// Заведён потому, что проверить порядок иначе нечем: очередь опустошается за несколько кадров,
    /// а слушать её обязан владелец, и просить его считать «сколько из пяти отозвалось» — не
    /// проверка. Список ограничен по длине, поэтому в живой игре не растёт.
    voice_log: Vec<String>,
    /// ⭐ W1: хвост последних UI-cue (`logic_sounds.txt`) в порядке эмитирования — шов
    /// [`SoundBridge::play_ui_oneshot`]; см. его доку.
    ui_log: Vec<String>,
    /// ⭐ **KDR-147 (TD-A02) ≙ поле `+0x1C` банка (`*(this+7)` декомпиляции): что у этой схемы
    /// звучит ПРЯМО СЕЙЧАС.** Ключ — имя схемы в нижнем регистре: у оригинала банк один на схему
    /// (глобальный массив банков по номеру схемы, `sub_547660` берёт его по `*(this+1)`
    /// наблюдателя), поэтому «текущая реплика» общая для всех тел одной схемы, а не personal.
    ///
    /// Слот живёт по закону `sub_444510` + `sub_44A820`: заполняется только той репликой,
    /// что РЕАЛЬНО заиграла (`sub_445BA0`), гасится при перебивании более важной
    /// (`sub_449F70`) и очищается насосом, когда голос доиграл. Без звуковой системы реплика
    /// считается «доигравшей мгновенно» — тот же договор, что у очереди отряда ниже.
    currents: std::collections::BTreeMap<String, CurrentVoice>,
    /// ⭐ **W4a ≙ пул случайной болтовни `sub_44A570`** (запись `random sound` схемы
    /// `Scripts/species/sounds.txt`, интервал после `=` — ПЕРИОД, не процент). Очередь отряда
    /// выше — ПОСЛЕДОВАТЕЛЬНАЯ (`sub_44A6A0` доигрывает), а этот пул — ПЕРИОДИЧЕСКИЙ: тик
    /// по дедлайну бросает `rand() % размер`, перебрасывает пока не сменится прошлая запись
    /// (кроме пула из одного имени) и играет её в банке [`character_bank`] с флагом
    /// `cycled = true`. Заводится швом [`SoundBridge::set_cycled_chatter`]; кто его
    /// наполняет в живой игре — UNRESOLVED-3 (`recon-recruit-phrases.md`), проводки выдумано
    /// не было.
    cycled_chatter: Option<CycledChatter>,
}

/// ⭐ **W4a ≙ состояние тикера `sub_44A570`:** период `*(this+3)`, прошлый индекс
/// `*(this+4)` (`-1` = ещё не играли), байты `+4`/`+5` — флаги 2D/CYCLED, дедлайн
/// `*(this+17)` («когда снова можно»), записи `*(this+5)..*(this+6)` по 12 байт — имена cue.
///
/// Жребий — СВОЙ сеяный LCG (тот же MSVC-генератор, что у частиц `level::particles`):
/// оригинал крутит общий `rand()`, последовательность которого зависит от всей игры до того,
/// поэтому честное совпадение потока невозможно и не заявляется — заявляется детерминизм
/// порта для тестов и захвата.
struct CycledChatter {
    /// Имена cue в порядке файла; `sounds/units/<имя>.wav` строит [`unit_variant_path`].
    names: Vec<String>,
    /// Период в секундах («=600» клетки `random sound` у `player`).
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

/// MSVC `rand()` — тот же 32-битный LCG с выходом из бит 16..30, что и `level::particles::Rng`
/// (скопирован, а не переиспользован, чтобы не тянуть level-слой в logic).
#[derive(Clone, Debug)]
struct CycledRng(u32);

impl CycledRng {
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
    variant: String,
    priority: i32,
    /// Живой голос, если звуковую систему удалось поднять; `None` — доиграла мгновенно.
    voice: Option<muffle::Emitter>,
}

/// Длина диагностического хвоста [`SoundBridge::voice_log`]. Шести хватает на полный отряд
/// (игрок плюс пять героев — предел `sub_5CA700`), взято с запасом.
const VOICE_LOG_LIMIT: usize = 16;

/// ⭐ **L2б** ≙ `WidgetSoundMgr::Reference` (`sub_48CAC0` строит его безусловно) плюс живой голос
/// в его поле `+8`, который заводит `Player::vt[1]` (`sub_48CE90`) и только если `ISound` поднят.
///
/// Разделение не косметическое: без звуковой системы у оригинала остаётся дескриптор без голоса,
/// и хвост `sub_45D720` всё равно проходит по нему целиком.
struct Speech {
    /// Имя образца — то, что ушло в `sub_48CAC0`. Диагностика и тестовый шов.
    variant: String,
    /// `Reference+8`: живой голос, если его удалось завести.
    voice: Option<muffle::Emitter>,
}

/// ⛔ **У моста больше нет своего генератора.** Оба его броска — «звучать ли» и «какой файл» —
/// идут из общего `rand()` библиотеки ([`crate::logic::rng::crt_rand`]), потому что именно оттуда
/// их берёт `sub_445AD0`: `call 0x4FAB30` (это `rand() * 1/32767`) и `call [0x681248]` (`rand()`).
/// Прежнее зерно `SOUND_SEED` было выдумкой порта и держалось на записи «место, читающее процент,
/// не найдено»; место нашлось, и это `sub_445AD0`.
impl Default for SoundBridge {
    fn default() -> Self {
        SoundBridge {
            active: Vec::new(),
            speech: None,
            queue: std::collections::VecDeque::new(),
            current: None,
            voice_log: Vec::new(),
            ui_log: Vec::new(),
            currents: std::collections::BTreeMap::new(),
            cycled_chatter: None,
        }
    }
}

impl SoundBridge {
    /// ≙ `SndPlayerImp::sub_558870` (`0x558870`): `createEmitter(group, variant)` →
    /// `setPosition(p)` → `play()`. Answers whether a voice was actually started.
    pub fn emit_at(&mut self, group: &str, variant: &str, position: [f32; 3]) -> bool {
        let Some(Some(mut emitter)) =
            muffle::Sound::with(|sound| sound.create_emitter_variant(group, variant))
        else {
            return false;
        };
        emitter.set_position(muffle::Vec3::new(position[0], position[1], position[2]));
        emitter.play();
        self.active.push(emitter);
        true
    }

    /// ⭐ Событие строки `teammate`: бросить кубик и, если он лёг, поставить реплику В ОЧЕРЕДЬ.
    ///
    /// [ДИЗ] `sub_445AD0` (`0x445AD0`) целиком:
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
    /// ⛔ Порядок бросков важен: сначала «звучать ли», потом «какой файл», и оба из ОДНОГО потока
    /// `rand()`. Поменять их местами или взять индекс из другого генератора — и последовательность
    /// голосов разойдётся с оригиналом, а слухом это уже не проверишь.
    ///
    /// Отвечает, поставлена ли реплика в очередь.
    pub fn enqueue_teammate_cue(&mut self, cue: &SoundCue) -> bool {
        let Some(variant) = self.roll_cue(cue) else {
            return false;
        };
        self.queue.push_back(variant);
        true
    }

    /// Два броска `sub_445AD0` подряд — «звучать ли» и «какой файл», — отданные наружу одним
    /// именем, потому что через них проходит КАЖДОЕ событие звукового банка, а не только реплики
    /// отряда: `sub_444510` разводит события по трём веткам (`19`…`22` — очередь, `3`/`4`/`35`/`37`
    /// — сразу, остальные — с проверкой приоритета), и `sub_445AD0` стоит в конце всех трёх.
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

    /// ⭐ **KDR-147 (TD-A02) ≙ общая ветка `sub_444510` — реплика банка С ПРИОРИТЕТОМ.**
    ///
    /// Порядок решения — оригинальный, до последнего сравнения:
    ///
    /// 1. **приоритетный гейт ДО кубика** — `sub_444510`: играть только если текущей нет
    ///    (`*(this+7) == 0`) или приоритет текущей СТРОГО меньше нового
    ///    (`*(текущая+64) < *(новая+64)`). Равный НЕ перебивает, а проигравшая заявка жребия
    ///    НЕ ТРАТИТ — у оригинала `sub_445AD0` стоит внутри ветки, и лишний бросок сдвинул бы
    ///    общую последовательность `rand()`;
    /// 2. кубик ([`Self::roll_cue`], два броска `sub_445AD0`);
    /// 3. запуск и — только если образец РЕАЛЬНО заиграл (`sub_445BA0` спрашивает у эмиттера
    ///    «играет ли») — перебивание текущей (`sub_449F70` гасит её голос) и запись новой в
    ///    слот `*(this+7)`.
    ///
    /// ⚠️ **Двоякий смысл «не заиграло».** Если звуковая система вообще не поднята (тест,
    /// безголовая машина), реплика считается «доигравшей мгновенно» — слот переезжает, и
    /// арбитраж наблюдаем без устройства; тот же договор, что у насоса очереди
    /// ([`Self::pump_voice_queue`]). Если же система ЕСТЬ, а образец не заиграл (нет файла,
    /// группа не резолвится) — это `sub_445BA0 == 0`: текущая реплика продолжает звучать и
    /// остаётся в слоте, новая не запоминается.
    ///
    /// `flat` и `cycled` выбирают группу байтами записи: плоская — ветку `sub_448890`,
    /// позиционная — `sub_448930`, а внутри них флаг `cycled` — повторяющийся банк
    /// `charactercycled[2d]` против обычного `character[2d]` ([`character_bank`], W4a).
    /// Возвращает, заиграла ли реплика.
    pub fn play_body_cue(
        &mut self,
        scheme: &str,
        cue: &SoundCue,
        priority: i32,
        position: [f32; 3],
        flat: bool,
        cycled: bool,
    ) -> bool {
        let bank = scheme.to_ascii_lowercase();
        // (1) гейт приоритета — до всякого жребия, сравнение строгое, как у оригинала.
        if let Some(current) = self.currents.get(&bank) {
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
        let started = match muffle::Sound::with(|sound| {
            sound.create_emitter_variant(group, &variant)
        }) {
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
        if !started && muffle::Sound::is_initialized() {
            return false;
        }
        // Перебить текущую — `sub_449F70` гасит голос прежней записи.
        if let Some(mut old) = self.currents.remove(&bank) {
            if let Some(emitter) = old.voice.as_mut() {
                emitter.stop();
            }
        }
        if self.voice_log.len() == VOICE_LOG_LIMIT {
            self.voice_log.remove(0);
        }
        self.voice_log.push(variant.clone());
        self.currents.insert(
            bank,
            CurrentVoice {
                variant,
                priority,
                voice,
            },
        );
        true
    }

    /// Слот «что звучит сейчас» у схемы — тот самый `*(this+7)` банка. Диагностика и тестовый
    /// шов: `(образец, приоритет)`.
    #[must_use]
    pub fn voice_current(&self, scheme: &str) -> Option<(&str, i32)> {
        self.currents
            .get(&scheme.to_ascii_lowercase())
            .map(|voice| (voice.variant.as_str(), voice.priority))
    }

    /// ≙ насос `sub_44A6A0`: если очередь не пуста и предыдущая реплика доиграла — начать
    /// следующую. Зовётся каждый кадр.
    ///
    /// «Доиграла» без звуковой системы — сразу: ждать нечего, и очередь не должна вставать колом
    /// на безголовой машине.
    ///
    /// ⭐ **Группа — [`GROUP_CHARACTER_2D`], то есть реплики отряда ПЛОСКИЕ, а не позиционные.**
    /// Развилку выбирает байт `+4` записи банка (см. [`Self::enqueue_teammate_cue`]: `!= 0` —
    /// плоская ветка этой группы, `== 0` — позиционная [`GROUP_CHARACTER`]), а он копируется из
    /// смещения `+0x45` статической записи таблицы событий, чей адрес назван у
    /// [`EVENT_TEAMMATE`]. [ДАН] У всех четырёх записей `teammate` там `1`; для сравнения у
    /// `death` — `0`, а у пары `random sound` — `1` у `2d:` и `0` у `3d:`, ровно как и написано
    /// в их подключах.
    ///
    /// ⭐ **KDR-147**: заодно голова `sub_44A820` — покадровая расчистка слотов «что звучит
    /// сейчас»: реплика, чей голос перестал играть (или мгновенно доигравшая без звуковой
    /// системы), освобождает банк, и следующая реплика любого приоритета снова может звучать.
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
        let voice = match muffle::Sound::with(|sound| {
            sound.create_emitter_variant(GROUP_CHARACTER_2D, &variant)
        }) {
            Some(Some(mut emitter)) => {
                emitter.play();
                Some(emitter)
            }
            _ => None,
        };
        if self.voice_log.len() == VOICE_LOG_LIMIT {
            self.voice_log.remove(0);
        }
        self.voice_log.push(variant.clone());
        self.current = Some(Speech { variant, voice });
    }

    /// Тестовый и диагностический шов: что звучит сейчас и сколько ещё ждёт очереди.
    #[must_use]
    pub fn voice_queue_state(&self) -> (Option<&str>, usize) {
        (
            self.current.as_ref().map(|voice| voice.variant.as_str()),
            self.queue.len(),
        )
    }

    /// ⭐ **W4a ≙ завод пула болтовни:** имена cue из клетки `random sound` схемы, период
    /// после `=`, флаг `2d:`/`3d:` клетки и позиция тела. Дедлайн первого жребия — сейчас
    /// (`*(this+17)` стартует нулём), прошлый индекс — «не играли» (`-1`).
    ///
    /// Живой наполнятор этого шва — UNRESOLVED-3 (кто тикает пул `sub_44A570` в оригинале,
    /// не найден); до его решения пул заводят тесты и диагностика.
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

    /// ⭐ **W4a ≙ тик `sub_44A570`:** дедлайн `*(this+17)` истёк — бросить `rand() % размер`,
    /// перебрасывать пока выпал прошлая запись (пул из одного имени не перебрасывают:
    /// `if (v4 == 1) break`), сыграть выбор в банке [`character_bank`] с флагом пула и
    /// назначить следующий дедлайн с джиттером `(0.9 + 0.2·rand01)·период` (форма
    /// `(часы·0.2 + 0.9)·период + дедлайн` оригинала; его «часы» — не копируем точно,
    /// это джиттер, а не расписание).
    ///
    /// Игра идёт МИМО приоритетного арбитража [`Self::play_body_cue`]: у тикера нет ни кубика
    /// процента, ни приоритета — запись пула уже «выиграла» тем, что наступил её срок. Запуск
    /// — тот же `sub_4489D0`: погасить прежний голос этого игрока (`sub_449F70`), зажечь новый.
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
            while len > 1 && index == last && guard < 64 {
                index = pool.rng.next_u15() as usize % len;
                guard += 1;
            }
        }
        let variant = unit_variant_path(&pool.names[index]);
        let flat = pool.flat;
        let position = pool.position;
        pool.last = Some(index);
        let jitter = (0.9 + 0.2 * pool.rng.unit()) * pool.interval;
        pool.next_at += jitter.max(0.0);

        // sub_4489D0: прежний голос этого банка гасится, новый занимает его место. Голос
        // паркуется как у любой реплики порта: эмиттер muffle обязан пережить звук.
        let group = character_bank(flat, true);
        let voice = match muffle::Sound::with(|sound| sound.create_emitter_variant(group, &variant))
        {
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

    /// Тестовый и диагностический шов: последние реплики очереди в порядке запуска.
    #[must_use]
    pub fn voice_log(&self) -> &[String] {
        &self.voice_log
    }

    /// ⭐ **W1** ≙ cue-ветка `SndPlayerImp` (`sub_558100` → `sub_558BF0(N)`): 2D-oneshot в
    /// НЕПОЗИЦИОННОЙ группе (`logic_2d` резолвится и кэшируется его же `sub_558740`),
    /// позиция не задаётся — звук интерфейса, а не мира. Эмиттер паркуется в
    /// [`Self::active`] до конца голоса и убирается [`Self::reap`] — у оригинала ссылку
    /// бросают сразу после `play()` (как `sub_558870`), у muffle эмиттер владеет голосом и
    /// обязан пережить его.
    ///
    /// Запись в [`Self::ui_log`] делается ВСЕГДА — и без звуковой системы: это журнал
    /// «какой cue эмитирован», а не «что физически слышно» (тот же договор, что у
    /// [`Self::speech_held`]). На безголовой машине это единственный способ увидеть cue.
    pub fn play_ui_oneshot(&mut self, group: &str, variant: &str) -> bool {
        let started =
            match muffle::Sound::with(|sound| sound.create_emitter_variant(group, variant)) {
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

    /// Последние эмитированные UI-cue в порядке запуска — диагностический шов W1
    /// (перетаскивание/торговля/levelup/журнал). Тот же лимит хвоста, что у
    /// [`Self::voice_log`].
    #[must_use]
    pub fn ui_log(&self) -> &[String] {
        &self.ui_log
    }

    /// ⭐ **L2б** ≙ `sub_45EBF0`'s last line plus `WidgetSoundMgr::Player::vt[1]`
    /// (`sub_48CE90`): начать озвучку реплики и СОХРАНИТЬ дескриптор.
    ///
    /// Это `createEmitter`, а не `emitSound`, потому что в оригинале это `ISound` слот 2 —
    /// `sub_48CE90` берёт постоянный источник и играет его, а не выстреливает разовый звук.
    /// Позиция не задаётся: реплика звучит поверх сцены, а не из точки мира.
    ///
    /// Прежняя реплика при этом обрывается — `sub_45EBF0` гасит `this[25]` до того, как записать
    /// новый дескриптор.
    ///
    /// ⭐ **Аудит §A8 (2026-09-28): множитель громкости `rec+36` = `2.0f`.** [ПСК]
    /// `sub_45EBF0` → `sub_48CAC0(файл, "COMMON", rec+36)` → `Sample+0x14` (`sub_48C5C0`,
    /// `*(this+5) = a4`) → хвост `sub_48CE90` применяет его через `IEmitter::vt+28`
    /// (`setVolume`). Порт ставит его ДО `play()` — голос рождается сразу с правильной
    /// громкостью (у оригинала вызовы синхронные, порядок play→setVolume не слышен).
    /// ⚠️ Финальная слышимость множителя зависит от единиц конверсии muffle → DSBVOLUME
    /// (аудит UNRESOLVED-8): порт доставляет множитель до голоса честно, а кривая
    /// `ds_volume_curve` моделирует потолок 0 dB DirectSound — с шипнутым блоком COMMON
    /// (без `volume`) состав 1.0×2.0 упирается в этот потолок, как и у живого буфера DS.
    pub fn speak(&mut self, group: &str, variant: &str) -> bool {
        self.stop_speech();
        let voice = match muffle::Sound::with(|sound| sound.create_emitter_variant(group, variant))
        {
            Some(Some(mut emitter)) => {
                emitter.set_volume(crate::logic::say::SPEECH_VOLUME);
                emitter.play();
                Some(emitter)
            }
            // Звуковой системы нет (тест, машина без вывода) или образец не нашёлся. Дескриптор
            // всё равно заводится: `sub_48CAC0` строит `Reference` безусловно, а живой голос
            // (`Reference+8`) появляется только внутри `sub_48CE90`, и то под проверкой
            // `ISound::instance()`.
            _ => None,
        };
        let playing = voice.is_some();
        self.speech = Some(Speech {
            variant: variant.to_owned(),
            voice,
        });
        playing
    }

    /// ⭐ **L2/L2б** ≙ хвост `sub_45D720`: `Player::vt[2]` (`sub_48D110`, прямой `Stop` без
    /// длительности), затем освобождение дескриптора.
    ///
    /// Затухания здесь нет и быть не должно: в оригинале его нет в коде. То, что владелец слышит
    /// как «очень короткий фейд», — хвост буфера микшера ([`muffle::Emitter::stop`] снимает голос
    /// за `DECLICK_SECONDS`, чтобы не щёлкнуло).
    pub fn stop_speech(&mut self) {
        if let Some(mut speech) = self.speech.take() {
            if let Some(emitter) = speech.voice.as_mut() {
                emitter.stop();
            }
        }
    }

    /// Звучит ли реплика прямо сейчас — опрос микшера (`Reference+8` жив и голос не кончился).
    #[must_use]
    pub fn speaking(&self) -> bool {
        self.speech
            .as_ref()
            .and_then(|speech| speech.voice.as_ref())
            .is_some_and(muffle::Emitter::is_playing)
    }

    /// Держится ли дескриптор реплики — то же поле `+0x64`, но БЕЗ опроса микшера: без звуковой
    /// системы голос не играет, а дескриптор оригинал всё равно заводит и всё равно освобождает.
    /// Это и есть наблюдаемая часть L2б в тесте.
    #[must_use]
    pub fn speech_held(&self) -> Option<&str> {
        self.speech.as_ref().map(|speech| speech.variant.as_str())
    }

    /// Drops the emitters whose voices have finished. Called once a frame; without it a level's
    /// gunfire would accumulate one live emitter per shot for the whole session.
    pub fn reap(&mut self) {
        self.active.retain(muffle::Emitter::is_playing);
    }

    /// How many one-shot emitters are still parked. Test/diagnostic seam.
    #[must_use]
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::config::SystemConfig;

    #[test]
    fn variant_path_is_sub_558650_verbatim() {
        // The shipped `weapons.txt` spells `shot_sound` with capitals; the original lower-cases.
        assert_eq!(variant_path("weapons/Amc4_s"), "sounds/weapons/amc4_s.wav");
        // ...and the suffix is added only when `rfind(".wav")` misses.
        assert_eq!(variant_path("a.wav"), "sounds/a.wav");
        // `rfind` searches the WHOLE string, so a `.wav` in the middle suppresses the suffix too.
        // A "must end with .wav" reading would have produced `sounds/a.wav/b.wav`.
        assert_eq!(variant_path("a.wav/b"), "sounds/a.wav/b");
        assert_ne!(variant_path("a.wav/b"), "sounds/a.wav/b.wav");
        // Lower-casing happens BEFORE the test, so an upper-case extension is recognised.
        assert_eq!(variant_path("A.WAV"), "sounds/a.wav");
        assert_ne!(variant_path("A.WAV"), "sounds/a.wav.wav");
        // The empty name still gets both fixtures — the original has no early-out.
        assert_eq!(variant_path(""), "sounds/.wav");
    }

    #[test]
    fn the_object_and_unit_builders_are_not_the_variant_builder() {
        // `sub_410060` neither lower-cases nor checks for an existing extension, and the shipped
        // `sounds=` slots use a BACKSLASH the engine passes through untouched.
        assert_eq!(
            plain_variant_path("doors\\wood_door_03"),
            "sounds/doors\\wood_door_03.wav"
        );
        assert_eq!(plain_variant_path("A.wav"), "sounds/A.wav.wav");
        assert_ne!(plain_variant_path("A.wav"), variant_path("A.wav"));
        // `sub_448240` prefixes `sounds/units/` and drops every space, not just the outer ones.
        assert_eq!(
            unit_variant_path(" guard/death_01 "),
            "sounds/units/guard/death_01.wav"
        );
        assert_eq!(strip_whitespace("a b\tc"), "abc");
    }

    #[test]
    fn object_slots_pick_the_group_sub_410060_picks() {
        // Both sides of both branches, and the unreachable slot 0.
        assert_eq!(object_slot_group(0), None);
        assert_eq!(object_slot_group(1), Some(GROUP_LODINAMIC));
        assert_eq!(object_slot_group(2), Some(GROUP_LODINAMIC));
        assert_eq!(object_slot_group(3), Some(GROUP_LODINAMIC_CYCLED));
        assert_eq!(object_slot_group(4), Some(GROUP_LODINAMIC_CYCLED));
        assert_eq!(object_slot_group(5), None);
        // The looping/one-shot split is the whole point: slots 1/2 must NOT be the cycled group.
        assert_ne!(object_slot_group(2), object_slot_group(3));
    }

    #[test]
    fn object_state_transitions_choose_slots_sub_426bd0_and_sub_427ee0_choose() {
        assert_eq!(object_motion_slot(0.0), 2);
        assert_eq!(object_motion_slot(1.0), 1);
        assert_eq!(object_motion_slot(0.25), 1);
        assert_eq!(object_settled_slot(0.0), 4);
        assert_eq!(object_settled_slot(1.0), 3);
        // A door's shipped `sounds=` is `none;<door>;<door>;none;none`: the two named slots are
        // exactly the two MOTION slots, and the two settled slots are silent.
        let slots = [
            "none",
            "doors\\wood_door_03",
            "doors\\wood_door_03",
            "none",
            "none",
        ];
        assert_eq!(slots[object_motion_slot(0.0)], "doors\\wood_door_03");
        assert_eq!(slots[object_motion_slot(1.0)], "doors\\wood_door_03");
        assert_eq!(slots[object_settled_slot(1.0)], "none");
        assert_eq!(slots[object_settled_slot(0.0)], "none");
    }

    /// ⭐ W1: UI-cue эмитируется — и ЖУРНАЛИРУЕТСЯ — независимо от наличия аудио-устройства.
    /// Проверяется журнал, а не `bool`: звуковая система может быть поднята другим тестом.
    #[test]
    fn ui_oneshot_records_the_cue_even_without_audio() {
        let mut bridge = SoundBridge::default();
        let _ = bridge.play_ui_oneshot(GROUP_LOGIC_2D, "sounds/interface/pickup.wav");
        let _ = bridge.play_ui_oneshot(GROUP_LOGIC_2D, "sounds/interface/levelup.wav");
        assert_eq!(
            bridge.ui_log(),
            [
                "sounds/interface/pickup.wav",
                "sounds/interface/levelup.wav"
            ],
            "порядок запуска — порядок журнала"
        );
    }

    #[test]
    fn parse_cue_reads_a_shipped_death_cell() {
        let cue = parse_cue("guard/death_01, guard/death_02, guard/death_03=100%", "").unwrap();
        assert_eq!(
            cue.names,
            ["guard/death_01", "guard/death_02", "guard/death_03"]
        );
        assert_eq!(cue.percent, 100);
        assert_eq!(
            cue.path(1).as_deref(),
            Some("sounds/units/guard/death_02.wav")
        );
        assert_eq!(cue.path(3), None);
    }

    #[test]
    fn parse_cue_keeps_the_duplicate_the_shipped_file_has() {
        // `player`'s `lucky strike` row lists `hacker/ls_01` twice. Deduplicating it would halve
        // that clip's odds against the original's.
        let cue = parse_cue(
            "hacker/ls_01, hacker/ls_01, hacker/ls_02, hacker/ls_03=100%",
            "",
        )
        .unwrap();
        assert_eq!(cue.names.len(), 4);
        assert_eq!(cue.names[0], cue.names[1]);
    }

    #[test]
    fn parse_cue_honours_the_sub_key_and_refuses_a_cell_without_one() {
        let cell = "2d: hacker/rs_01, hacker/rs_02 =600";
        let two_d = parse_cue(cell, "2d:").unwrap();
        assert_eq!(two_d.names, ["hacker/rs_01", "hacker/rs_02"]);
        assert_eq!(two_d.percent, 600);
        // With the empty key the parse starts at 0 and the marker becomes part of the first
        // token -- that is what `sub_448240` does, not a bug this port fixes.
        let from_start = parse_cue(cell, "").unwrap();
        assert_eq!(from_start.names[0], "2d:hacker/rs_01");
        // A key that is not present yields nothing at all.
        assert_eq!(parse_cue("guard/death_01=100%", "2d:"), None);
        // A cell that never reaches `=` yields nothing (this is how "no sound" is spelled).
        assert_eq!(parse_cue("", ""), None);
        assert_eq!(parse_cue("guard/death_01", ""), None);
    }

    #[test]
    fn parse_cue_stops_the_percentage_at_either_terminator() {
        assert_eq!(parse_cue("a=40%", "").unwrap().percent, 40);
        assert_eq!(parse_cue("a=40;b", "").unwrap().percent, 40);
        assert_eq!(parse_cue("a=40", "").unwrap().percent, 40);
        // No number at all reads as 0, not as "always".
        assert_eq!(parse_cue("a=%", "").unwrap().percent, 0);
    }

    /// ⭐ KDR-147: таблица `event_voice` — ровно тот `switch`, что в `sub_583800`, и ровно те
    /// строки/подключи/флаг «плоская», что прочитаны из образа (таблица `0x683E68`, шаг `0x48`).
    /// Ошибка здесь перепутала бы реплики местами, поэтому приколота построчно.
    #[test]
    fn event_voice_matches_the_switch_and_the_pe_table() {
        // (код, строка, подключ, плоская) — аргументы sub_547660 → sub_546540 → банк.
        let expected: [(u16, &str, &str, bool); 15] = [
            (19, EVENT_NO_LINE_OF_FIRE, "", true),
            (38, EVENT_LUCKY_STRIKE, "", true),
            (39, EVENT_CRITICAL_HURT, "", false),
            (40, EVENT_MOVE_COMMAND, "", true),
            (41, EVENT_SELECTION, "", true),
            (42, EVENT_ATTACK_COMMAND, "", true),
            (44, EVENT_TEAMMATE, TEAMMATE_DISMISS, true),
            (45, EVENT_TEAMMATE, TEAMMATE_LEAVE, true),
            (46, EVENT_TEAMMATE, TEAMMATE_COME, true),
            (47, EVENT_TEAMMATE, TEAMMATE_NEW, true),
            (48, EVENT_OPEN_FAILED, "", true),
            (49, EVENT_OPEN_SUCCEED, "", true),
            (50, EVENT_LEVELUP, "", true),
            (51, EVENT_CAR_DRIVE_FAILED, "", true),
            (52, EVENT_USING_PLASMA_GRENADE, "", true),
        ];
        for (code, row, subkey, flat) in expected {
            let line = event_voice(code).unwrap_or_else(|| panic!("код {code} потерялся"));
            assert_eq!(line.row, row, "код {code}");
            assert_eq!(line.subkey, subkey, "код {code}");
            assert_eq!(line.flat, flat, "код {code}");
        }
        // Код 36 — звук оружия предмета, НЕ реплика; код 43 — подписки нет; вне списка — тоже.
        assert_eq!(event_voice(36), None);
        assert_eq!(event_voice(43), None);
        assert_eq!(event_voice(0), None);
    }

    /// Шипнутая таблица: приоритеты колонки `Priority` — те самые, с которыми `sub_444510`
    /// сравнивает заявки. Значения снимаются данными, а не зашиваются.
    #[test]
    fn the_shipped_priority_column_feeds_the_arbitration() {
        let Some(root) = std::env::var_os("KDR_GAME_DIR") else {
            return;
        };
        let path = std::path::Path::new(&root)
            .join("Data_unpacked/kdr_scripts/Scripts/species/sounds.txt");
        let Ok(bytes) = std::fs::read(&path) else {
            return;
        };
        let text: String = bytes.iter().map(|&b| b as char).collect();
        let schemes = SoundSchemes::parse(&text);
        assert_eq!(schemes.priority(EVENT_DEATH), 100);
        assert_eq!(schemes.priority(EVENT_CRITICAL_HURT), 90);
        assert_eq!(schemes.priority(EVENT_HURT), 50);
        assert_eq!(schemes.priority(EVENT_TEAMMATE), 40);
        assert_eq!(schemes.priority(EVENT_GOT_SHOTGUN), 30);
        assert_eq!(schemes.priority(EVENT_LUCKY_STRIKE), 10);
        assert_eq!(schemes.priority(EVENT_LEVELUP), 10);
        assert_eq!(schemes.priority(EVENT_MOVE_COMMAND), 5);
        assert_eq!(schemes.priority(EVENT_NO_LINE_OF_FIRE), 5);
        // Строка, которой в колонке нет, — ноль, как даёт atoi пустой клетки.
        assert_eq!(schemes.priority("no such row"), 0);
        // Каждая строка ЗАГЛУШКИ тоже существует в шипнутой таблице — заглушка не выдумана.
        // (Колонка Priority есть у КАЖДОЙ строки, так что проверка идёт по ней: у части схем
        // клетка строки пуста и через неё строку не достать.)
        for (row, subkey, _flat, _bank, _sender) in UNWIRED_VOICE_LINES {
            assert!(
                schemes.cell("priority", row).is_some(),
                "строки {row} нет в шипнутой таблице"
            );
            let _ = subkey;
        }
    }

    /// Четыре ветки `sub_5805B0` и их биты. Значения калибров берутся ИЗ ШИПНУТОЙ ТАБЛИЦЫ той же
    /// строкой, что и разбор колонки, — если бы `1.8` в файле и константа `0x694AF4` в образе
    /// разошлись хоть на бит, `ucomiss` не совпал бы и оригинал молчал бы тоже.
    #[test]
    fn the_caliber_fork_of_sub_5805b0_names_four_rows_and_four_bits() {
        let shotgun = weapon_voice("1.8".parse().unwrap()).expect("1.8");
        assert_eq!(shotgun.event, EVENT_GOT_SHOTGUN);
        assert_eq!(shotgun.bit, 0);
        let autocannon = weapon_voice("1.1".parse().unwrap()).expect("1.1");
        assert_eq!(autocannon.event, EVENT_GOT_AUTOCANNON);
        assert_eq!(autocannon.bit, 1);
        let energy = weapon_voice("2.0".parse().unwrap()).expect("2.0");
        assert_eq!(energy.event, EVENT_GOT_ENERGY_GUN);
        assert_eq!(energy.bit, 2);
        let rocket = weapon_voice("3.1".parse().unwrap()).expect("3.1");
        assert_eq!(rocket.event, EVENT_GOT_ROCKET_LAUNCHER);
        assert_eq!(rocket.bit, 3);
        // Все четыре бита разные — иначе «сказал один раз» гасило бы чужую фразу.
        let bits: std::collections::BTreeSet<u8> =
            [shotgun.bit, autocannon.bit, energy.bit, rocket.bit].into();
        assert_eq!(bits.len(), 4);
        // Любой другой калибр шипнутой таблицы фразы не рождает: `ucomiss` — точное равенство.
        for other in ["0.4", "0.6", "1.2", "1.6", "2.1", "2.3", "2.4", "5.0"] {
            assert_eq!(weapon_voice(other.parse().unwrap()), None, "{other}");
        }
    }

    /// Строки существуют в шипнутой таблице, и у Джоба они не пустые — тот самый замер владельца
    /// («Джоб один раз говорит фразу, когда даёшь ему дробовик»).
    #[test]
    fn the_shipped_table_has_the_four_got_weapon_rows() {
        let Some(root) = std::env::var_os("KDR_GAME_DIR") else {
            return;
        };
        let path = std::path::Path::new(&root)
            .join("Data_unpacked/kdr_scripts/Scripts/species/sounds.txt");
        let Ok(bytes) = std::fs::read(&path) else {
            return;
        };
        let text: String = bytes.iter().map(|&b| b as char).collect();
        let schemes = SoundSchemes::parse(&text);
        let job = schemes.cue("job", EVENT_GOT_SHOTGUN).expect("job/shotgun");
        assert_eq!(job.names, ["job/shotgun_01", "job/shotgun_02"]);
        assert_eq!(job.percent, 100);
        for event in [
            EVENT_GOT_ROCKET_LAUNCHER,
            EVENT_GOT_AUTOCANNON,
            EVENT_GOT_SHOTGUN,
            EVENT_GOT_ENERGY_GUN,
        ] {
            assert!(schemes.cue("job", event).is_some(), "job/{event}");
            assert!(schemes.cue("player", event).is_some(), "player/{event}");
        }
    }

    #[test]
    fn schemes_are_keyed_by_column_then_row() {
        let text = "sound scheme name\tPriority\tplayer\tguard\n\
                    hurt\t50\thacker/hurt_01=40%\tguard/hurt_01, guard/hurt_02=40%\n\
                    death\t100\thacker/death_01=100%\tguard/death_01=100%\n";
        let schemes = SoundSchemes::parse(text);
        assert_eq!(schemes.cell("guard", "death"), Some("guard/death_01=100%"));
        assert_eq!(schemes.cue("player", "hurt").unwrap().percent, 40);
        assert_eq!(
            schemes.cue("guard", "hurt").unwrap().names,
            ["guard/hurt_01", "guard/hurt_02"]
        );
        // The lookup order is column-then-row, so the transposed pair must NOT resolve.
        assert_eq!(schemes.cell("death", "guard"), None);
        assert_eq!(schemes.cue("nobody", "death"), None);
        assert_eq!(schemes.cue("guard", "no such event"), None);
        // `Priority` is column 1 and is read as an ordinary scheme, exactly as `sub_448F40`
        // reads it -- both loops start at 1, and neither skips it.
        assert_eq!(schemes.cell("priority", "death"), Some("100"));
    }

    /// The shipped table itself: 112 scheme columns, and `guard`'s death cue naming three files
    /// that exist on disk. Independent of every fixture above.
    #[test]
    fn the_shipped_sounds_table_parses() {
        let Some(root) = std::env::var_os("KDR_GAME_DIR") else {
            return;
        };
        let path = std::path::Path::new(&root)
            .join("Data_unpacked/kdr_scripts/Scripts/species/sounds.txt");
        let Ok(bytes) = std::fs::read(&path) else {
            return;
        };
        let text: String = bytes.iter().map(|&b| b as char).collect(); // CP1251 -> latin1 is
                                                                       // enough: every column and
                                                                       // row name is ASCII.
        let schemes = SoundSchemes::parse(&text);
        assert_eq!(schemes.len(), 112, "scheme columns in the shipped table");
        let death = schemes.cue("guard", EVENT_DEATH).expect("guard/death");
        assert_eq!(
            death.names,
            ["guard/death_01", "guard/death_02", "guard/death_03"]
        );
        assert_eq!(death.percent, 100);
        for index in 0..death.names.len() {
            let variant = death.path(index).unwrap();
            let on_disk = std::path::Path::new(&root)
                .join("Data_unpacked/kdr_sounds")
                .join(variant.replace("sounds/units/", "Sounds/UNITS/"));
            assert!(on_disk.is_file(), "{} missing", on_disk.display());
        }
        // `player`'s scheme is the hero's, and it is NOT the same clips as the guard's.
        let player = schemes.cue("player", EVENT_DEATH).expect("player/death");
        assert_ne!(player.names, death.names);
    }

    /// ⭐ Аудит §A8 (2026-09-28): озвучка реплики несёт множитель `rec+36` = `2.0f`
    /// (`sub_45EBF0` → `sub_48CAC0` → `Sample+0x14` → `sub_48CE90`'s `IEmitter::vt+28`).
    /// Блок рига несёт `volume 0.3`, чтобы множитель НЕ упирался в потолок 0 dB кривой
    /// (`ds_volume_curve` — модель DSBVOLUME): контроль играет ctrl=0.3, реплика — 0.6,
    /// отношение на лог-шкале = √2.
    #[test]
    fn speech_plays_at_its_doubled_volume() {
        let _lock = crate::test_support::audio_singleton();
        let dir = std::env::temp_dir().join(format!(
            "kdgame-speech-volume-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .subsec_nanos()
        ));
        std::fs::create_dir_all(dir.join("sounds")).unwrap();
        std::fs::write(
            dir.join("sounds").join("tone.wav"),
            muffle::testutil::wav_i16(44100, 2, &vec![9000i16; 44100 * 2]),
        )
        .unwrap();
        let format = muffle::pcm::AudioFormat {
            rate: 44100,
            channels: 2,
        };
        let (backend, capture) = muffle::CaptureBackend::new(format);
        muffle::Sound::init(
            Box::new(backend),
            std::sync::Arc::new(muffle::DirSource::new(&dir)),
        )
        .expect("audio engine starts");
        // `volume 0.3` в блоке — чтобы множитель НЕ упирался в потолок 0 dB кривой
        // (`ds_volume_curve` честно режет всё ≥ 1.0 в 1.0, как DSBVOLUME): контроль играет
        // ctrl=0.3, реплика — ctrl=0.6, и на лог-шкале кривой это слышимое отношение √2.
        muffle::Sound::with(|s| {
            s.load_script("effect COMMON { volume 0.3; file \"sounds/tone.wav\"; }")
                .unwrap()
        });
        let peak = |capture: &muffle::CaptureHandle| {
            capture
                .render_block(2048)
                .iter()
                .fold(0.0f32, |acc, &s| acc.max(s.abs()))
        };
        let drain_to_peak = |capture: &muffle::CaptureHandle| -> f32 {
            let mut loudest = 0.0f32;
            for _ in 0..64 {
                loudest = loudest.max(peak(capture));
            }
            loudest
        };

        // Контроль: обычный one-shot cue той же группы — громкость 1.0.
        let mut bridge = SoundBridge::default();
        assert!(bridge.play_ui_oneshot("COMMON", "sounds/tone.wav"));
        let plain = drain_to_peak(&capture);
        assert!(plain > 0.05, "контрольный cue слышен: {plain}");
        for _ in 0..64 {
            capture.render_block(2048);
        }

        // Реплика: тот же блок через `speak` — множитель `SPEECH_VOLUME` = 2.0.
        assert!(bridge.speak("COMMON", "sounds/tone.wav"));
        let speech = drain_to_peak(&capture);
        muffle::Sound::shutdown();
        let _ = std::fs::remove_dir_all(&dir);

        // Кривая — лог-шкала С ШАГОМ trunc (`ds_volume_curve`: 10^(trunc(1000·ln v)/2000)),
        // поэтому точное отношение кусочно: ctrl 0.3 → 0.250, 0.6 → 0.556, отношение 2.22.
        assert!(
            speech > plain * 1.8 && speech < plain * 2.6,
            "множитель 2.0 доезжает до голоса: ctrl 0.3→0.6 на кривой даёт ~2.22, \
             got plain={plain}, speech={speech}"
        );
    }

    /// ⭐ KDR-128: `apply_registry_volumes` (≙ хвост `sub_402650`) гонит громкости реестра
    /// в группы muffle до всякого ползунка. `musicvol 0` — тема замолкает, `100` — играет
    /// в полную силу (группа 1, `vol*0.01`).
    #[test]
    fn the_registry_volumes_land_in_the_mixer_at_level_start() {
        let _lock = crate::test_support::audio_singleton();
        let dir = std::env::temp_dir().join(format!(
            "kdgame-sound-volumes-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .subsec_nanos()
        ));
        std::fs::create_dir_all(dir.join("sounds")).unwrap();
        std::fs::write(
            dir.join("sounds").join("tone.wav"),
            muffle::testutil::wav_i16(44100, 2, &vec![9000i16; 44100 * 2]),
        )
        .unwrap();
        let format = muffle::pcm::AudioFormat {
            rate: 44100,
            channels: 2,
        };
        let (backend, capture) = muffle::CaptureBackend::new(format);
        muffle::Sound::init(
            Box::new(backend),
            std::sync::Arc::new(muffle::DirSource::new(&dir)),
        )
        .expect("audio engine starts");
        muffle::Sound::with(|s| {
            s.load_script("theme MAINMENU { repeat; file \"sounds/tone.wav\"; }")
                .unwrap()
        });
        muffle::Sound::with(|s| {
            assert!(s.play_theme("MAINMENU"));
        });
        let applied_group_gain =
            |group: usize| muffle::Sound::with(|s| s.group_volume(group)).unwrap_or(f32::NAN);
        let peak = |capture: &muffle::CaptureHandle| {
            capture
                .render_block(2048)
                .iter()
                .fold(0.0f32, |acc, &s| acc.max(s.abs()))
        };
        let mut audible = 0.0f32;
        for _ in 0..400 {
            audible = peak(&capture);
            if audible > 0.05 {
                break;
            }
        }
        assert!(audible > 0.05, "тема обязана зазвучать");

        // Реестр говорит «музыка 0» — `apply_registry_volumes` обязана замолчать тему.
        let mut cfg = SystemConfig::default();
        cfg.set_int("game.sound.musicvol", 0);
        apply_registry_volumes(&cfg);
        assert_eq!(
            applied_group_gain(1),
            0.0,
            "musicvol 0 обязан доехать до группы 1"
        );
        for _ in 0..8 {
            assert!(peak(&capture) < 1e-4, "musicvol 0 глушит группу 1");
        }

        // И обратно: «100» — полная громкость (ползунок не нужен).
        cfg.set_int("game.sound.musicvol", 100);
        apply_registry_volumes(&cfg);
        assert_eq!(
            applied_group_gain(1),
            1.0,
            "musicvol 100 = полный gain группы 1"
        );
        // Остальные три группы получают умолчание реестра (50 → 0.5).
        assert_eq!(applied_group_gain(3), 0.5, "effects");
        assert_eq!(applied_group_gain(5), 0.5, "ambient");
        assert_eq!(applied_group_gain(2), 0.5, "voices");

        muffle::Sound::shutdown();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The whole chain, once, in one test — it has to be one test because `muffle::Sound` is a
    /// process-wide singleton and the first half of this asserts that it is NOT initialised.
    ///
    /// Phase 1: with no audio engine (a CI runner, a headless capture, a machine with no output
    /// device) every entry point answers `false`, parks nothing and does not panic.
    ///
    /// Phase 2: with the engine up on a capture backend, the shipped `.seng` groups loaded and the
    /// shipped `.wav` files on disk, a shot sound emitted at the listener produces audible
    /// samples. This is the only test in the port that proves a game event reaches the mixer:
    /// everything else proves a string.
    #[test]
    fn a_shot_sound_travels_from_the_shipped_data_to_the_mixer() {
        // ⭐ KDR-128: в крейте теперь несколько тестов поднимают аудио-синглтон — весь
        // тест идёт под общим замком (`crate::test_support::audio_singleton`).
        let _lock = crate::test_support::audio_singleton();
        let mut bridge = SoundBridge::default();
        assert!(
            !muffle::Sound::is_initialized(),
            "no other test in this binary may initialise the audio singleton"
        );
        assert!(!bridge.emit_at(GROUP_ONETIME, "sounds/weapons/amc4_s.wav", [1.0, 2.0, 3.0]));
        assert!(!bridge.speak(GROUP_LOGIC_2D, "sounds/interface/pickup.wav"));
        // ⭐ L2б: дескриптор заводится ДАЖЕ без звуковой системы -- ровно так же, как
        // `sub_48CAC0` безусловно строит `Reference`, а голос в его поле `+8` появляется только
        // внутри `sub_48CE90` под проверкой `ISound::instance()`.
        assert_eq!(
            bridge.speech_held(),
            Some("sounds/interface/pickup.wav"),
            "без устройства голоса нет, а дескриптор есть"
        );
        assert!(!bridge.speaking());
        bridge.stop_speech();
        assert_eq!(bridge.speech_held(), None);
        bridge.reap();
        assert_eq!(bridge.parked(), 0);

        let root = std::path::PathBuf::from(
            std::env::var_os("KDR_GAME_DIR")
                .unwrap_or_else(|| "/Volumes/T7/Games/ParadiseCrackedRemaster".into()),
        )
        .join("Data_unpacked/kdr_sounds");
        // The shipped tree spells the directories `Sounds/...`; the variant spells them
        // `sounds/...`. On a case-insensitive volume `DirSource` resolves that by itself; where it
        // does not, the whole point of `Assets::file_source` is that the game does. Skip rather
        // than fail when the corpus is not mounted at all.
        if !root.join("Sounds/weapons/Amc4_s.wav").is_file() {
            eprintln!(
                "SKIPPED phase 2: no shipped corpus under {}",
                root.display()
            );
            return;
        }
        let scripts = std::path::PathBuf::from(
            std::env::var_os("KDR_GAME_DIR")
                .unwrap_or_else(|| "/Volumes/T7/Games/ParadiseCrackedRemaster".into()),
        )
        .join("Data_unpacked/kdr_scripts/Scripts/Sound");
        let format = muffle::pcm::AudioFormat {
            rate: 44100,
            channels: 2,
        };
        let (backend, capture) = muffle::CaptureBackend::new(format);
        muffle::Sound::init(
            Box::new(backend),
            std::sync::Arc::new(muffle::DirSource::new(&root)),
        )
        .expect("audio engine starts");
        let effects = std::fs::read_to_string(scripts.join("effects.seng")).expect("effects.seng");
        assert_eq!(
            muffle::Sound::with(|s| s.load_script(&effects)).unwrap(),
            Ok(3),
            "effects.seng defines amb_onetime, onetime and looping"
        );

        // The listener sits on top of the source: `effect onetime` is `distance 20.0 100.0`, so a
        // sound 200 units away would be attenuated to silence and this test would prove nothing.
        muffle::Sound::with(|s| s.set_listener(muffle::Listener::default()));
        let variant = variant_path("weapons/Amc4_s");
        assert!(
            bridge.emit_at(GROUP_ONETIME, &variant, [0.0, 0.0, 0.0]),
            "the shipped shot sound resolves and starts"
        );
        assert_eq!(
            bridge.parked(),
            1,
            "the emitter is held until its voice ends"
        );
        let block = capture.render_block(4096);
        assert!(
            block.iter().any(|sample| sample.abs() > 0.01),
            "the shot is audible in the mixer's output"
        );

        // A group no script defines resolves nothing, and an existing group with a file that is
        // not shipped decodes nothing -- both are no-ops rather than panics or silent successes.
        assert!(!bridge.emit_at("no_such_group", &variant, [0.0, 0.0, 0.0]));
        assert!(!bridge.emit_at(GROUP_ONETIME, "sounds/none.wav", [0.0, 0.0, 0.0]));
        assert_eq!(bridge.parked(), 1);

        muffle::Sound::shutdown();
    }

    // -----------------------------------------------------------------------
    // W4a: charactercycled / charactercycled2d — банк 2×2 и пул болтовни
    // -----------------------------------------------------------------------

    /// ⭐ W4a: `sub_448930`/`sub_448890` выбирают банк парой флагов (2D, CYCLED) — все четыре
    /// угла таблицы, именами шипнутого `character.seng` (у всех четырёх блоков есть `repeat`
    /// только у cycled-пар).
    #[test]
    fn character_bank_flags_pick_the_four_shipped_banks() {
        assert_eq!(character_bank(false, false), GROUP_CHARACTER);
        assert_eq!(character_bank(false, true), GROUP_CHARACTER_CYCLED);
        assert_eq!(character_bank(true, false), GROUP_CHARACTER_2D);
        assert_eq!(character_bank(true, true), GROUP_CHARACTER_CYCLED_2D);
        // Плоская ветка — ДРУГОЙ банк, и cycled — тоже: все четыре различны.
        let all = [
            character_bank(false, false),
            character_bank(false, true),
            character_bank(true, false),
            character_bank(true, true),
        ];
        for i in 0..all.len() {
            for j in (i + 1)..all.len() {
                assert_ne!(all[i], all[j]);
            }
        }
    }

    /// ⭐ W4a: жребий `sub_44A570` — из пула в ДВА имени за несколько тиков звучат ОБА, и одно
    /// и то же имя не звучит дважды подряд (переброс `while (i != last)` оригинала при
    /// размере пула 2 вырождается в строгое чередование).
    #[test]
    fn cycled_chatter_covers_the_whole_pool_and_never_repeats() {
        let mut bridge = SoundBridge::default();
        bridge.set_cycled_chatter(
            &["hacker/rs_01", "hacker/rs_02"],
            1.0,
            false,
            [3.0, 0.0, 5.0],
            7,
        );
        // Тот же поток тиков, что и живая сцена: каждый кадр зовут насос с текущим временем.
        for step in 0..12 {
            bridge.pump_cycled_chatter(step as f32 * 2.0);
        }
        let log: Vec<&str> = bridge.voice_log().iter().map(String::as_str).collect();
        assert!(log.contains(&"sounds/units/hacker/rs_01.wav"));
        assert!(log.contains(&"sounds/units/hacker/rs_02.wav"));
        // Строгое чередование пула из двух: никакая реплика не идёт за самой собой.
        for pair in log.windows(2) {
            assert_ne!(pair[0], pair[1], "the pool must re-roll a repeat");
        }
    }

    /// ⭐ W4a: детерминизм — один и тот же сеянный генератор даёт одинаковую последовательность
    /// (жребий оригинала — общий `rand()`; порт держит СВОЙ LCG на пул, как частицы на систему).
    #[test]
    fn cycled_chatter_is_seed_deterministic() {
        let run = |seed: u32| -> Vec<String> {
            let mut bridge = SoundBridge::default();
            bridge.set_cycled_chatter(&["a/x_01", "b/y_02", "c/z_03"], 1.0, true, [0.0; 3], seed);
            for step in 0..8 {
                bridge.pump_cycled_chatter(step as f32 * 2.0);
            }
            bridge.voice_log().to_vec()
        };
        assert_eq!(run(1234), run(1234));
        assert_ne!(run(1234), run(4321));
    }

    /// Пул без имён и не заведённый пул молчат; интервал отодвигает следующий жребий (пул не
    /// строчит очередью, а ждёт своего срока, как `sub_44A570` с его `*(this+17)` дедлайном).
    #[test]
    fn cycled_chatter_waits_for_its_deadline() {
        let mut bridge = SoundBridge::default();
        // Не заведён — тишина.
        bridge.pump_cycled_chatter(100.0);
        assert!(bridge.voice_log().is_empty());

        bridge.set_cycled_chatter(&["a/x_01"], 60.0, false, [0.0; 3], 1);
        bridge.pump_cycled_chatter(0.0);
        assert_eq!(bridge.voice_log().len(), 1, "the first deadline is now");
        // Интервал 60 секунд: до его истечения — ни одного нового запуска.
        for t in [1.0_f32, 10.0, 30.0, 59.0] {
            bridge.pump_cycled_chatter(t);
        }
        assert_eq!(
            bridge.voice_log().len(),
            1,
            "a 60-second pool stays silent before its deadline"
        );
        // Пул из ОДНОГО имени перебрасывать нечего: играется то же имя (ветка `if (v4 == 1) break`).
        bridge.pump_cycled_chatter(61.0);
        assert_eq!(bridge.voice_log().len(), 2);
        assert_eq!(bridge.voice_log()[0], bridge.voice_log()[1]);
    }
}
