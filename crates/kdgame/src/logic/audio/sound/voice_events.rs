//! События голоса: коды событий схем, выбор строки (`event_voice`), голоса оружия, неподключённые реплики.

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
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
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

pub(super) const fn two_d(row: &'static str) -> VoiceLine {
    VoiceLine {
        row,
        subkey: "",
        flat: true,
    }
}

pub(super) const fn three_d(row: &'static str) -> VoiceLine {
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
