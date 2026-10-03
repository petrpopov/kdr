//! `OptionsWrapper` — 25-записный буфер экрана настроек и две конверсии между виджетом и реестром настроек.
//! Рекон (экран настроек и применение): (раскладка обёртки, 25 слотов `OptionsUpdater`, `ok`,
//! `cancel`, пять немедленных настроек) и
//! и рекон вкладок (какой виджет какой вкладки какая запись, оба направления формул каждого
//! ползунка, с адресами).
//!
//! # Форма
//!
//! `OptionsWrapper` — массив из **25 записей по 12 байт** с `+4`: `newValue` (float, `+4+12*i`),
//! `oldValue` (float-копия, `+8+12*i`), `dirtyNew` (байт, `+12+12*i`), `dirtyOld` (байт,
//! `+13+12*i`), плюс указатель на синглтон `OptionsUpdater` по `+0x130`.
//! ⚠️ **Значение записи — всегда float и всегда в единицах ПОЛЗУНКА (`0..1`)**: чекбокс хранит
//! `0.0`/`1.0`, а не `0`/`1`, как в конфиге. Доказано дизассемблером: каждый из 15 сеттеров
//! чекбоксов — те же пять инструкций (`sub_4807C0`, rec 0:
//! `movzx eax, byte [ebp+8]; cvtdq2ps xmm0, xmm0; mov byte [ecx+0xC],1; movss [ecx+4],xmm0`). Эта
//! однородность и делает откат верным: один float на запись хранит любую настройку.
//! Две vtable не путать. Собственная vtable `OptionsWrapper` держит **сеттеры**, которые зовут
//! обработчики виджетов (`0x480xxx`); vtable синглтона `OptionsUpdater` `0x68264C` — 25
//! **применителей** (`0x409xxx`/`0x40Axxx`), слот `+4+4*rec`, переводящих единицы ползунка в
//! единицы конфига и пишущих реестр.
//! [`to_config`] — половина применителя; [`from_config`] — половина ресинхронизации конструкторов
//! вкладок (`sub_47FFE0` Video, `sub_47FCD0` Audio, `sub_47FED0` System, `sub_47FDB0` Camera).
//!
//! # ⛔ Реестр пишут ТОЛЬКО применители, т.е. только `ok` и `cancel`
//!
//! Сеттер виджета реестра настроек не трогает никогда — даже один из пяти ⚡ «немедленных»: они
//! немедленны для **движка**, а не для реестра, и в этом различие двух наблюдаемо разных игр.
//! Доказано: полный список вызываемых каждого из пяти —
//! **читатель** реестра плюс вызов движка, ни `sub_48FC80` (запись int), ни `sub_48FFC0` (запись float).
//!
//! | setter | rec | callees |
//! |---|---|---|
//! | `sub_480740` gamma | 7 | `sub_48F3F0` (read float), `sub_4ACDA0` (gamma ramp) |
//! | `sub_480520` ambient | 9 | `sub_48F550` (read int), `sub_40CD30` |
//! | `sub_480660` effects | 10 | `sub_48F550`, `sub_40CD60` |
//! | `sub_480C50` music | 11 | `sub_48F550`, `sub_40CF50` |
//! | `sub_480BD0` sensitivity | 14 | `sub_48F3F0`, `sub_4AD680` |
//!
//! `sub_480740` целиком: `sub_4ACDA0(a2 * 3.0); *(float *)(this + 88) = a2; v3 =
//! sub_48F3F0("system.video.gamma"); *(_WORD *)(this + 96) = 257; *(float *)(this + 92) = v3 *
//! 0.33333334;` — применить к движку, поставить новое значение, прочитать реестр, поднять оба
//! флага, оставить прочитанное копией. Записи нет.
//! Следствия, видимые пользователю в оригинале:
//! * **«покрутил гамму и вышел по `back`/`exit`»** (не `ok`, не `cancel`) оставляет в реестре
//!   СТАРУЮ гамму, и файл, который `Shell::~Shell` пишет на выходе, несёт старое значение, хотя
//!   экран выглядел иначе; порт с сеттером, пишущим реестр, сохранил бы новое;
//! * копия `oldValue` **не может устареть** — поэтому `mov word ptr [esi+off], 0x101` безусловен у
//!   всех пяти: второе перетаскивание перечитывает реестр, который никто не менял, так что
//!   «копировать раз» и «копировать каждый раз» — одна функция. [`OptionsWrapper::set`] не имеет
//!   охраны «первого перетаскивания» и не нуждается в ней.
//!
//! # ⚠️ Каждая константа здесь `f32`, и это несущее
//!
//! Считать в `f32`, не `f64`. Расширение не «чинит» баг громкости ниже и даже не убирает его — оно
//! его **переносит**: все 22 жертвы `f32` переживают круг в `f64`, зато `29` и `58` (целые в `f32`)
//! начинают терять единицу. Порт на `f64` разошёлся бы с оригиналом на 24 из 101 громкости в обе
//! стороны.
//! Проверено в [`tests::the_volume_round_trip_loses_one_on_exactly_twenty_two_values`].
//!
//! # ⛔ Баг громкости данных воспроизведён НАМЕРЕННО. Не «чинить»
//!
//! Ползунок громкости — `n * 0.01f` на пути к виджету и `trunc(p * 100.0f)` обратно. В `f32` круг
//! не тождествен: для `n` из `5, 10, 15, 20, 23, 27, 30, 40, 43, 46, 49, 53, 54, 59, 60, 67, 73,
//! 80, 86, 92, 98, 99` результат `n - 1` (рекон tabs-widgets §5.2, screen-apply §5.2).
//! Следствия, реальные в оригинале: игра **физически не может сохранить** громкость 5, 10, 15 …; и
//! «покрутил громкость, нажал Cancel» оставляет её на единицу ниже, потому что `Revert` отдаёт
//! копию (`cfg * 0.01f`) через тот же усекающий применитель.
//! Округление вместо усечения или `f64` расходится с оригиналом по обоим пунктам
//! ([`tests::the_volume_round_trip_loses_one_on_exactly_twenty_two_values`],
//! [`tests::cancelling_a_volume_nudge_leaves_it_one_lower`]).
//! Единица теряется в Cancel **в `Revert`, а не в сеттере**: сеттер лишь читает `n * 0.01f` в
//! копию; усечение — когда `Revert` отдаёт копию применителю, делающему `trunc(backup * 100.0f)`.
//!
//! # ⛔ Шаги ползунков берутся из КОДА, а не из `Scripts/interface/*.txt`
//!
//! Конструктор каждой вкладки кончается вызовом собственной функции ресинхронизации, первое
//! действие которой на каждый ползунок — `sub_4BD950` (`Slider::setStep`) с **зашитой** константой,
//! перекрывающей столбец `slide_step` таблицы `.txt`
//! (гамма: 0.025 в коде против 0.3 в таблице; тени: 1/6 против 0.1; у `System`/`Audio`/`Camera`
//! такого столбца вовсе нет). Шаги в [`SETTINGS`] — из кода.
//!
//! # ⛔ Чего модуль намеренно НЕ делает
//!
//! **Эффекта на движок нет нигде.** Каждый слот `OptionsUpdater` делает две вещи — пишет реестр и
//! дёргает движок, и здесь живёт только первая половина; пять ⚡ сеттеров делают одно — дёргают
//! движок, и здесь они **не делают ничего**, кроме копии. Вызовы движка:
//! `sub_4ACDA0` (гамма-рампа), `sub_40CD30` / `sub_40CD60` / `sub_40CF50` (громкость ambient /
//! effects / music), `sub_4AD680` (чувствительность мыши) и на неспешных записях `sub_403F60`,
//! `sub_413DD0`, `sub_451680`, `sub_49B820`.
//! У порта аналогов пока нет, а выдумывать — выдумка проводки. Писать [`SystemConfig`] (только из
//! `apply`/`revert`) — весь контракт. Файл тоже не пишется: `Apply` кончается `sub_48F120(1)` —
//! дампом ВСЕГО реестра в `system.cfg`; у порта это `cfg.save()` вызывающего
//! ([`OptionsWrapper::apply`]).

use crate::core::config::{Setting, SystemConfig};

#[cfg(test)]
mod tests;

/// Четыре дочерних диалога `OptionsScreen`: `Video` (`sub_47D810`), `Audio` (`sub_47C850`),
/// `System` (`sub_47D520`), `Camera` (`sub_47C9C0`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Video,
    Audio,
    System,
    Camera,
}

/// Какой виджет ведёт запись.
/// `Check` — `static` с `static_states = 2` (`sub_4BC060` хранит простой `int` индекса состояния в
/// `+0x4C`; float в чекбоксе нет вовсе). `Slider` — виджет `sub_4BD980`: `f32 ∈ [0,1]` по `+0x40`,
/// квантованный кратно шагу `f32` по `+0x44` — [`quantize`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Control {
    Check,
    Slider { step: f32 },
}

/// Строка таблицы из 25 записей: какой виджет какой вкладки пишет какой ключ конфига и как.
#[derive(Clone, Copy, Debug)]
pub struct SettingSpec {
    /// Индекс в массиве записей `OptionsWrapper`; он же выбирает слот `OptionsUpdater` `+4+4*rec`.
    pub rec: usize,
    pub tab: Tab,
    /// Имя виджета в раскладке `.txt` вкладки, как его передаёт её конструктор в `sub_48A730`.
    pub widget: &'static str,
    /// Все ключи конфига, которые пишет запись.
    /// Один у 24 записей, **три** у rec 4. ПЕРВЫЙ ключ — тот, который читает [`from_config`].
    pub keys: &'static [&'static str],
    pub control: Control,
    /// ⚡ Применяется в момент перетаскивания ползунка, до `ok` — [`OptionsWrapper::set`].
    pub immediate: bool,
}

impl SettingSpec {
    /// Шаг квантования, который `Slider::setStep` (`sub_4BD950`) зашивает для записи, или `0.0` для чекбокса.
    /// `0.0` — не заглушка: [`quantize`] с неположительным шагом — no-op по первой ветке
    /// `sub_4BD980`, что верно для виджета без шага.
    #[must_use]
    pub fn step(&self) -> f32 {
        match self.control {
            Control::Check => 0.0,
            Control::Slider { step } => step,
        }
    }
}

const CHECK: Control = Control::Check;

/// 25 записей по порядку.
/// Строки — из рекона вкладок §1, и они **не одинаково достоверны** (разметка рекона
/// `[ДИЗ]`/`[ВЫВ]`; слить в «доказано» значило бы заявить больше, чем даёт корпус). Цепочка из трёх
/// звеньев:
///
/// | link | how it was established |
/// |---|---|
/// | widget name → dialog field | `[ВЫВ]` — the tab constructors' `sub_48A730(this, "<name>")` order, read off Hex-Rays |
/// | dialog field → wrapper slot | `[ВЫВ]` — the `onCommand` / slot-42 handlers, short bodies but still pseudocode |
/// | wrapper slot → record offset `+4+12*rec` → updater slot `+4+4*rec` → key string | `[ДИЗ]` — setter bodies and the string each applier pushes before `sub_48FC80`/`sub_48FFC0` |
///
/// Последнее звено твёрдо дизассемблерное; первые два — вывод, сверенный с обратными функциями
/// (ресинхронизация вкладок), трогающими те же поля с теми же ключами.
/// ⚠️ **Audio — слабая строка.** `sub_47FCD0`, обратная функция вкладки Audio, **никогда не
/// дизассемблировалась** (рекон tabs-widgets UNRESOLVED-3, 221 байт по `0x47FCD0`): берётся по
/// одному псевдокоду, поэтому сверки, укрепляющей Video/System/Camera, для четырёх громкостей нет.
/// Их **порядок** — `voices`, `ambient`, `effects`, `music` на записях 8..=11 — самое подменяемое в
/// таблице, а четыре остальным идентичны (тот же шаг, формула, тип), так что перестановку здесь
/// никто не заметит. Если оракул покажет, что не тот ползунок двигает не ту громкость, начинать с
/// `0x47FCD0`.
/// Прямое свидетельство порядка — `sub_47F410` (`Audio::onCommand`, `[ВЫВ]`), отображающая поля
/// `+88/+92/+96/+100` на слоты обёртки `+36/+40/+44/+48`, и то, что ⚡ только три из четырёх:
/// `voices` — лишний `[ДИЗ]`, что независимо пригвождает запись 8.
pub const SETTINGS: [SettingSpec; 25] = [
    SettingSpec {
        rec: 0,
        tab: Tab::Video,
        widget: "marks",
        keys: &["game.marks_on_walls"],
        control: CHECK,
        immediate: false,
    },
    SettingSpec {
        rec: 1,
        tab: Tab::Video,
        widget: "lights",
        keys: &["game.dynamic_lights"],
        control: CHECK,
        immediate: false,
    },
    SettingSpec {
        rec: 2,
        tab: Tab::Video,
        widget: "environment",
        keys: &["game.environment"],
        control: CHECK,
        immediate: false,
    },
    SettingSpec {
        rec: 3,
        tab: Tab::System,
        widget: "path",
        keys: &["game.mark_path"],
        control: CHECK,
        immediate: false,
    },
    // ⚠️ ОДИН чекбокс, ТРИ ключа: `0x40A000` пушит все три одним байтом. Путь обратного чтения
    // (`sub_47FED0` через геттер `sub_47E730`) смотрит только `game.mark_wave_front`, поэтому
    // вручную правленый файл, где три расходятся, на экране не виден.
    SettingSpec {
        rec: 4,
        tab: Tab::System,
        widget: "hexgrid",
        keys: &[
            "game.mark_wave_front",
            "game.mark_exit_zone",
            "game.mark_lands",
        ],
        control: CHECK,
        immediate: false,
    },
    SettingSpec {
        rec: 5,
        tab: Tab::Video,
        widget: "shadows",
        keys: &["system.video.shadowquality"],
        control: Control::Slider { step: SHADOW_STEP },
        immediate: false,
    },
    SettingSpec {
        rec: 6,
        tab: Tab::Video,
        widget: "effects",
        keys: &["system.video.effectsquality"],
        control: Control::Slider { step: 0.025 },
        immediate: false,
    },
    SettingSpec {
        rec: 7,
        tab: Tab::Video,
        widget: "gamma",
        keys: &["system.video.gamma"],
        control: Control::Slider { step: 0.025 },
        immediate: true,
    },
    // ⚠️ `voices` НЕ немедленна, хотя три других громкости да: сеттер `sub_481180` — три инструкции
    // без вызова движка, и применитель `0x40A2A0` его тоже не имеет.
    SettingSpec {
        rec: 8,
        tab: Tab::Audio,
        widget: "voices",
        keys: &["game.sound.voicesvol"],
        control: Control::Slider { step: 0.01 },
        immediate: false,
    },
    SettingSpec {
        rec: 9,
        tab: Tab::Audio,
        widget: "ambient",
        keys: &["game.sound.ambientvol"],
        control: Control::Slider { step: 0.01 },
        immediate: true,
    },
    SettingSpec {
        rec: 10,
        tab: Tab::Audio,
        widget: "effects",
        keys: &["game.sound.effectsvol"],
        control: Control::Slider { step: 0.01 },
        immediate: true,
    },
    SettingSpec {
        rec: 11,
        tab: Tab::Audio,
        widget: "music",
        keys: &["game.sound.musicvol"],
        control: Control::Slider { step: 0.01 },
        immediate: true,
    },
    SettingSpec {
        rec: 12,
        tab: Tab::System,
        widget: "anima",
        keys: &["game.anispeed"],
        control: Control::Slider { step: 0.001 },
        immediate: false,
    },
    SettingSpec {
        rec: 13,
        tab: Tab::System,
        widget: "camera",
        keys: &["game.camera_speed"],
        control: Control::Slider { step: 0.001 },
        immediate: false,
    },
    SettingSpec {
        rec: 14,
        tab: Tab::System,
        widget: "mouse",
        keys: &["system.input.sensitivity"],
        control: Control::Slider { step: 0.001 },
        immediate: true,
    },
    SettingSpec {
        rec: 15,
        tab: Tab::Camera,
        widget: "enemy_movement",
        keys: &["game.hidden_movement.enemy_related.move"],
        control: CHECK,
        immediate: false,
    },
    SettingSpec {
        rec: 16,
        tab: Tab::Camera,
        widget: "neutral_movement",
        keys: &["game.hidden_movement.neutral_related.move"],
        control: CHECK,
        immediate: false,
    },
    SettingSpec {
        rec: 17,
        tab: Tab::Camera,
        widget: "ally_movement",
        keys: &["game.hidden_movement.friend_related.move"],
        control: CHECK,
        immediate: false,
    },
    SettingSpec {
        rec: 18,
        tab: Tab::Camera,
        widget: "civilian_movement",
        keys: &["game.hidden_movement.civilian_humans_traders.move"],
        control: CHECK,
        immediate: false,
    },
    SettingSpec {
        rec: 19,
        tab: Tab::Camera,
        widget: "vehicle_movement",
        keys: &["game.hidden_movement.civilian_vehicles.move"],
        control: CHECK,
        immediate: false,
    },
    SettingSpec {
        rec: 20,
        tab: Tab::Camera,
        widget: "enemy_fire",
        keys: &["game.hidden_movement.enemy_related.shoot"],
        control: CHECK,
        immediate: false,
    },
    SettingSpec {
        rec: 21,
        tab: Tab::Camera,
        widget: "neutral_fire",
        keys: &["game.hidden_movement.neutral_related.shoot"],
        control: CHECK,
        immediate: false,
    },
    SettingSpec {
        rec: 22,
        tab: Tab::Camera,
        widget: "ally_fire",
        keys: &["game.hidden_movement.friend_related.shoot"],
        control: CHECK,
        immediate: false,
    },
    SettingSpec {
        rec: 23,
        tab: Tab::Camera,
        widget: "civilian_fire",
        keys: &["game.hidden_movement.civilian_humans_traders.shoot"],
        control: CHECK,
        immediate: false,
    },
    SettingSpec {
        rec: 24,
        tab: Tab::Camera,
        widget: "vehicle_fire",
        keys: &["game.hidden_movement.civilian_vehicles.shoot"],
        control: CHECK,
        immediate: false,
    },
];

// Литеральные `f32`-константы, которые грузят применители и функции ресинхронизации, прочитаны из
// PE по VA инструкций, а не из Hex-Rays (он дважды врал о константах с плавающей точкой):
// `[0x682ab4] = 0.5`, `[0x682ab8] = 3.0`, `[0x682abc] = 4.5`, `[0x682ac0] = 6.0`,
// `[0x682ac4] = 100.0`, `[0x6822ec] = 0.01`, `[0x682108] = 0.33333334`, `[0x688a3c] = 0.16666667`,
// `[0x688a40] = 0.22222222`.

/// `0x688a3c` = `0x3E2AAAAB`.
/// Он же шаг ползунка теней (`0x480047`) и обратный множитель `shadowquality` (`* 1/6`) и
/// `sensitivity` (`* 1/6`).
const SHADOW_STEP: f32 = 0.16666667;

/// `0x688a40` = `0x3E638E39`, обратная величина размаха `4.5` у `anispeed`/`camera_speed`.
const INV_SPEED_SPAN: f32 = 0.22222222;

/// `0x682108` = `0x3EAAAAAB`, обратная к размаху гаммы `3.0`.
const INV_GAMMA_SPAN: f32 = 0.33333334;

/// `0x6822ec` = `0x3C23D70A`. ⛔ Это `0.009999999776482582`, а не `1/100` — весь баг громкости в этой щели.
const INV_VOLUME_SPAN: f32 = 0.01;

/// Порядок, в котором `OptionsWrapper::Apply` (`sub_4811A0`) и `Revert` (`sub_4800C0`) обходят
/// записи: `0..=15` по возрастанию, затем пары Camera `move`/`shoot` вперемешку (`20, 16, 21, 17,
/// 22, 18, 23, 19, 24`) — так вызовы разложены в бинарнике.
/// ⚠️ **У порта порядок вообще не наблюдаем**, и никакой тест не сделает его таким: нет двух
/// записей с общим ключом, а три ключа rec 4 пишутся внутри цикла одной записи. Простой обход
/// `0..25` прошёл бы все тесты модуля. Воспроизведён, потому что так делает бинарник и это ничего
/// не стоит;
/// значение он получил бы, лишь если бы будущая запись писала ключ, который пишет и другая, или у
/// применителя была бы движковая половина с зависящим от порядка побочным эффектом.
pub const APPLY_ORDER: [usize; 25] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 20, 16, 21, 17, 22, 18, 23, 19, 24,
];

/// `Slider::setValue` (`sub_4BD980`, `0x4BD980`): привязать `value` к ближайшему кратному `step`,
/// затем зажать в `[0,1]`.
/// Верна в трёх деталях, где «здравое» округление ошиблось бы:
/// * **шаг `0.0` или меньше — no-op**: `0x4BD995 jbe` возвращается до касания поля (поэтому функции
///   ресинхронизации обязаны звать `setStep` ПЕРЕД `setValue`);
/// * **ровно `.5` округляется ВНИЗ**: тест `frac > 0.5` (`0x4BD9AF comiss; 0x4BD9B6 jbe`), не `>=`,
///   усечение до индекса кратного — `cvttss2si`, к нулю;
/// * нижний зажим записан `if !(x > 0.0) { x = 0.0 }` (`0x4BD9E7`), так что NaN тоже ложится в
///   `0.0`, а не пропагируется.
/// ⚠️ Известная кромка, из виджета недостижимая: `value / step >= i32::MAX` насыщает приведение `as
/// i32`, и следующий `n += 1` переполняется — паника в debug (у оригинала `cvttss2si` дал бы
/// `0x80000000` с заворотом). Значение ползунка в `[0,1]`, наименьший шаг `0.001`, отношение не
/// больше 1000; до кромки добирается лишь синтетический вызов.
#[must_use]
// `!(x > 0.0)` — это сама инструкция, а не стиль: она направляет NaN в 0.0, а «яснее» `x < 0.0`
// было бы другой функцией.
#[allow(clippy::neg_cmp_op_on_partial_ord)]
pub fn quantize(value: f32, step: f32) -> f32 {
    if step <= 0.0 {
        return value;
    }
    let q = value / step;
    // cvttss2si: усечение к нулю в i32.
    let mut n = q as i32;
    if q - (n as f32) > 0.5 {
        n += 1;
    }
    let mut x = (n as f32) * step;
    if x > 1.0 {
        x = 1.0;
    }
    if !(x > 0.0) {
        x = 0.0;
    }
    x
}

/// `p.clamp(0.0, 1.0)` так, как пишет `0x409D78..0x409D8D` — единственные два применителя с зажимом
/// (`anispeed`, `camera_speed`; ползунок уже зажал, так что на практике избыточно, воспроизведено
/// ради точности).
// Расписано ветка в ветку (`comiss; ja` дважды), а не `f32::clamp`, чтобы путь NaN и порядок
// операндов оставались видимо оригинальными.
#[allow(clippy::manual_clamp)]
fn clamp01(p: f32) -> f32 {
    if 0.0 > p {
        0.0
    } else if p > 1.0 {
        1.0
    } else {
        p
    }
}

/// Единицы ползунка → единицы конфига: арифметика слота `OptionsUpdater` записи `rec` (vtable
/// `0x68264C`, слот `+4+4*rec`) без вызова движка.
///
/// | rec | applier | formula |
/// |---|---|---|
/// | 5 | `0x40A230` | `Int(trunc(p * 6.0))` |
/// | 6 | `0x409EC0` | `Float(p)` — no `mulss` at all |
/// | 7 | `0x409FC0` | `Float(p * 3.0)` |
/// | 8,9,10,11 | `0x40A2A0`/`0x409D30`/`0x409EF0`/`0x40A0E0` | `Int(trunc(p * 100.0))` |
/// | 12,13 | `0x409D70`/`0x409DD0` | `Float(clamp01(p) * 4.5 + 0.5)` |
/// | 14 | `0x40A090` | `Float(p * 6.0 + 0.5)` |
/// | checks | 15 slots | `Int(0/1)` |
///
/// `trunc` — `cvttss2si`, к нулю, **не** округление (см. баг громкости в доке модуля).
///
/// # Panics
/// При `rec >= 25`.
#[must_use]
pub fn to_config(rec: usize, p: f32) -> Setting {
    match rec {
        // 0x40A230: mulss 6.0 ; cvttss2si ; call sub_48FC80
        5 => Setting::Int((p * 6.0) as i64),
        // 0x409EC0: значение уходит в sub_48FFC0 ровно как пришло с ползунка.
        6 => Setting::Float(p),
        // 0x409FC0: mulss 3.0 ; call sub_48FFC0 ; call sub_4ACDA0
        7 => Setting::Float(p * 3.0),
        // mulss 100.0 ; cvttss2si ; call sub_48FC80
        8..=11 => Setting::Int((p * 100.0) as i64),
        // 0x409D70 / 0x409DD0: тела побайтно одинаковы, кроме ключа и глобалов.
        12 | 13 => Setting::Float(clamp01(p) * 4.5 + 0.5),
        // 0x40A090: mulss 6.0 ; addss 0.5 ; call sub_48FFC0 ; call sub_4AD680
        14 => Setting::Float(p * 6.0 + 0.5),
        // 15 применителей чекбоксов: `movzx eax, byte [ebp+8]; push eax; push <key>; call
        // sub_48FC80`. Запись здесь держит только 0.0 или 1.0 — источник `*(widget+76) != 0`, bool.
        0..=4 | 15..=24 => Setting::Int(i64::from(p != 0.0)),
        _ => panic!("OptionsWrapper has 25 records, not {}", rec + 1),
    }
}

/// Единицы конфига → единицы ползунка (`0..1`): арифметика функции ресинхронизации каждой вкладки
/// при построении и снова после `cancel` — `sub_47FFE0` (Video), `sub_47FCD0` (Audio), `sub_47FED0`
/// (System), `sub_47FDB0` (Camera), все четыре гонит `sub_47FEA0`.
///
/// | rec | formula | reader |
/// |---|---|---|
/// | 5 | `int as f32 * 0.16666667` | `sub_48F550` |
/// | 6 | `float` | `sub_48F3F0` |
/// | 7 | `float * 0.33333334` | `sub_48F3F0` |
/// | 8..=11 | `int as f32 * 0.01` | `sub_48F550` |
/// | 12,13 | `(float - 0.5) * 0.22222222` | `sub_48F3F0` |
/// | 14 | `(float - 0.5) * 0.16666667` | `sub_48F3F0` |
/// | checks | `1.0` if the int is non-zero, else `0.0` | `sub_48F550` |
///
/// Результат здесь НЕ квантуется: оригинал отдаёт его `sub_4BD980`, который квантует; через
/// [`quantize`] идёт только [`OptionsWrapper::set`] — путь пользовательского перетаскивания. Читает
/// через [`SystemConfig::int`]/[`SystemConfig::float`], так что пропущенный файлом ключ разрешается
/// в зарегистрированное умолчание `sub_4908A0`, как поиск реестра оригинала.
///
/// # Panics
/// При `rec >= 25`.
#[must_use]
pub fn from_config(rec: usize, cfg: &SystemConfig) -> f32 {
    let key = SETTINGS[rec].keys[0];
    match rec {
        5 => cfg.int(key) as f32 * SHADOW_STEP,
        6 => cfg.float(key),
        7 => cfg.float(key) * INV_GAMMA_SPAN,
        8..=11 => cfg.int(key) as f32 * INV_VOLUME_SPAN,
        12 | 13 => (cfg.float(key) - 0.5) * INV_SPEED_SPAN,
        14 => (cfg.float(key) - 0.5) * SHADOW_STEP,
        0..=4 | 15..=24 => f32::from(u8::from(cfg.int(key) != 0)),
        _ => panic!("OptionsWrapper has 25 records, not {}", rec + 1),
    }
}

/// Одна 12-байтная запись обёртки.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Record {
    /// `+4+12*i` — что поставил пользователь, в единицах ползунка.
    new_value: f32,
    /// `+8+12*i` — значение реестра до изменения, тоже в единицах ползунка.
    /// Заполняют только пять немедленных записей.
    old_value: f32,
    /// `+12+12*i` — «пользователь тронул», ведёт `Apply`.
    dirty_new: bool,
    /// `+13+12*i` — «копия есть», ведёт `Revert`.
    dirty_old: bool,
}

/// Буфер экрана настроек: 25 записей, `ok` (`sub_4811A0`) и `cancel` (`sub_4800C0`).
/// Экран владеет одним (`OptionsScreen + 112`) и отдаёт тот же экземпляр всем четырём диалогам
/// (`dialog + 0x54`).
#[derive(Clone, Debug)]
pub struct OptionsWrapper {
    records: [Record; 25],
}

impl Default for OptionsWrapper {
    fn default() -> Self {
        Self::new()
    }
}

impl OptionsWrapper {
    /// Обёртка без касаний: 25 нулевых записей, оба флага опущены.
    #[must_use]
    pub fn new() -> Self {
        Self {
            records: [Record::default(); 25],
        }
    }

    /// Пользователь двинул виджет: собственный сеттер `OptionsWrapper` для записи `rec` (vtable
    /// слот `4*(rec+1)`, один из `sub_4804C0 … sub_481180`).
    /// Каждый сеттер сперва квантует через виджет — в запись попадает поле `+0x40` ползунка, уже
    /// привязанное `sub_4BD980`, — поэтому [`quantize`]
    /// идёт здесь с зашитым шагом записи (у чекбокса шаг `0.0` — no-op). Затем `newValue = v; dirtyNew = 1`.
    /// **Пять немедленных записей (7, 9, 10, 11, 14) делают ещё одно**, и не то, что первым
    /// подсказывает «немедленно»: их сеттеры пишут `mov word ptr [esi+off], 0x101` (*оба* флага
    /// одним store), **читают** текущее значение реестра, переводят в единицы ползунка и хранят как
    /// `oldValue`, и сразу отдают новое значение **движку**:
    /// `sub_4ACDA0` для гаммы, `sub_40CD30`/`sub_40CD60`/`sub_40CF50` для трёх громкостей,
    /// `sub_4AD680` для чувствительности.
    /// ⛔ **Реестр они НЕ пишут.** Не пишет и никакой другой сеттер — реестр пишут только
    /// применители `OptionsUpdater`, т.е. [`Self::apply`] и [`Self::revert`] (список вызываемых
    /// всех пяти — читатель плюс вызов движка, без `sub_48FC80`/`sub_48FFC0`; таблица и тело
    /// `sub_480740` — в доке модуля).
    /// Поэтому `cfg` берётся общей ссылкой: тип теперь высказывает факт. Это же закрыло вопрос,
    /// оставленный реконом: раз реестр не движется, копия не устаревает, а перечитывать её на
    /// каждом перетаскивании и читать только на первом — одна функция (потому `mov word ..., 0x101`
    /// безусловен у всех пяти).
    /// **Движковая половина — [`poke_engine`], и для гаммы она настоящая**: `set` по записи 7 тут
    /// же отдаёт значение `core::config::set_engine_gamma` (≙ `sub_4ACDA0`), так картинка следует
    /// за рукояткой при перетаскивании. У остальных четырёх немедленных записей цели у порта пока
    /// нет; чего каждая ждёт — в доке `poke_engine`, а не притворство, что готово.
    pub fn set(&mut self, rec: usize, p: f32, cfg: &SystemConfig) {
        let spec = &SETTINGS[rec];
        let value = quantize(p, spec.step());
        self.records[rec].new_value = value;
        self.records[rec].dirty_new = true;
        if spec.immediate {
            self.records[rec].old_value = from_config(rec, cfg);
            self.records[rec].dirty_old = true;
            poke_engine(rec, value);
        }
    }

    /// `OptionsWrapper::Apply` (`sub_4811A0`) — кнопка `ok`.
    /// Для каждой записи с поднятым `dirtyNew`, в порядке [`APPLY_ORDER`], зовёт её слот
    /// `OptionsUpdater` с `newValue`: слот пишет реестр ([`write`]) **и** дёргает движок
    /// ([`poke_engine`]).
    /// Затем сбрасывает **оба** флага у всех 25 записей — оригинал делает это одним `*(WORD*)(rec + 12) = 0` на запись.
    /// ⚠️ **`Apply` оригинала кончается `sub_48F120(1)` — дампом ВСЕГО реестра в `system.cfg`,
    /// каждого зарегистрированного ключа, а не только тронутых.** Этот шаг намеренно НЕ здесь:
    /// запись файла — `cfg.save()` вызывающего, функция остаётся чистой по обёртке и реестру.
    /// Забывший его теряет меньше, чем кажется: порт ещё и сбрасывает на выходе (как
    /// `Shell::~Shell`, `sub_4AE740`), теряются только настройки аварийно кончившегося сеанса.
    pub fn apply(&mut self, cfg: &mut SystemConfig) {
        for &rec in &APPLY_ORDER {
            if self.records[rec].dirty_new {
                write(rec, self.records[rec].new_value, cfg);
            }
        }
        self.clear_flags();
    }

    /// `OptionsWrapper::Revert` (`sub_4800C0`) — кнопка `cancel`; зеркало [`Self::apply`]: те же
    /// слоты, тот же порядок, но под `dirtyOld` и с `oldValue`.
    /// Откатить можно **не более пяти** записей — немедленных; это не недостаток: остальные 20 вне
    /// обёртки ничего не изменили.
    /// `Revert` файл тоже НЕ пишет (в `sub_4800C0` нет вызова `sub_48F120`), но оставляет
    /// откаченные значения в реестре, так что следующая запись — следующий `ok` или `Shell::~Shell`
    /// на выходе — их сохранит.
    /// ⚠️ Асимметрия из того, что [`Self::set`] реестр не пишет: `Revert` **пишет ключ, которого
    /// его собственный `set` не писал**. Откат гаммы кладёт явное `oldValue * 3.0` там, где раньше
    /// мог не быть ключа вовсе, только зарегистрированное умолчание, — и это значение не побитно
    /// равно исходному умолчанию (`0.8` возвращается как `0.8000001`).
    /// Так делает оригинал; тот же круг стоит громкостям единицы, но гораздо меньше. ⛔ На громкости
    /// он стоит целую единицу, намеренно: копия — `cfg * 0.01f`, применитель пишет `trunc(backup *
    /// 100.0f)` (док модуля).
    pub fn revert(&mut self, cfg: &mut SystemConfig) {
        for &rec in &APPLY_ORDER {
            if self.records[rec].dirty_old {
                write(rec, self.records[rec].old_value, cfg);
            }
        }
        self.clear_flags();
    }

    /// Хвост, общий для `sub_4811A0` и `sub_4800C0`: `for (i = 25; i; --i) { *(WORD*)(v2 - 1) = 0;
    /// v2 += 12; }` — оба байта флагов каждой записи одним 16-битным store.
    fn clear_flags(&mut self) {
        for record in &mut self.records {
            record.dirty_new = false;
            record.dirty_old = false;
        }
    }

    /// Тронул ли пользователь запись `rec` с последнего [`Self::apply`]/[`Self::revert`]
    /// (`dirtyNew`, `+12+12*rec`).
    #[must_use]
    pub fn is_dirty(&self, rec: usize) -> bool {
        self.records[rec].dirty_new
    }

    /// Staged-значение записи `rec` в единицах ползунка (`newValue`, `+4+12*rec`).
    #[must_use]
    pub fn value(&self, rec: usize) -> f32 {
        self.records[rec].new_value
    }
}

/// Пишущая реестр половина слота `OptionsUpdater`: перевести [`to_config`] и протолкнуть через
/// `sub_48FC80` (int) или `sub_48FFC0` (float) по каждому ключу записи (три у rec 4).
/// ⛔ ЕДИНСТВЕННОЕ место модуля, пишущее [`SystemConfig`], достижимое только из
/// [`OptionsWrapper::apply`] и [`OptionsWrapper::revert`] — никогда из [`OptionsWrapper::set`], как
/// у оригинала (док модуля).
fn write(rec: usize, p: f32, cfg: &mut SystemConfig) {
    let value = to_config(rec, p);
    for key in SETTINGS[rec].keys {
        match value {
            Setting::Int(n) => cfg.set_int(key, n),
            Setting::Float(f) => cfg.set_float(key, f),
            // Недостижимо по построению: `to_config` возвращает только Int или Float, и ни один
            // слот настроек не зовёт строковый регистратор `sub_48F920`. Громко, а не молча, чтобы
            // будущая ошибка типа в `to_config` не выродилась в тихо записанный ноль.
            Setting::Str(s) => unreachable!("no options record writes a string, got {s:?}"),
        }
    }
    // У слота `OptionsUpdater` ДВЕ половины, и это первая. Вторая — вызов движка, и она необходима
    // и здесь: слот гаммы — `sub_409FC0 = { v = a1 * 3.0; sub_48FFC0("system.video.gamma", v);
    // sub_4ACDA0(v); }`
    // (по дизассемблеру `0x409FC8..0x409FF2`, оба вызова в одном теле). Без этой строки `cancel`
    // вернул бы реестр и оставил экран на откаченной картинке.
    poke_engine(rec, p);
}

/// **Движковая** половина записи настроек: что оригинал отдаёт подсистеме, а не реестру настроек.
/// Единицы ползунка на входе, единицы движка на выходе. Достигается из двух мест, как у оригинала:
/// [`OptionsWrapper::set`] для пяти ⚡ немедленных записей (сеттер → только движок)
/// и [`write`] для каждой применённой (`ok`/`cancel` → реестр *и* движок).
/// **Четыре громкости теперь имеют цель**: каждая ложится в громкость группы `muffle` (`ISound`
/// слот +40) со значением ПОЛЗУНКА — оригинал передаёт то же число `0..1` и из немедленного сеттера
/// (`sub_480520`/`sub_480660`/`sub_480C50`), и из применителя
/// (`sub_40A2A0`/`sub_409D30`/`sub_409EF0`/`sub_40A0E0`);
/// `*0.01` против 0..100 в конфиге — тот же масштаб. Id групп проверены на стороне потребителя
/// (`recon/annotations/kdgame-kdr126.jsonl`): music 1, voices 2, effects 3, ambient 5.
/// ⛔ Всё ещё заблокировано (и перечислено, а не отброшено): `system.input.sensitivity`
/// (`sub_4AD680`) требует множителя чувствительности мыши, которого во входном слое порта нет вовсе
/// (`logic/camera_input.rs` берёт сырые пиксели); подключить его сегодня значило бы выдумать цель.
fn poke_engine(rec: usize, p: f32) {
    // `sub_480740`: `sub_4ACDA0(a2 * 3.0)`, и `sub_409FC0` масштабирует той же `[0x682ab8] = 3.0f`
    // перед своим `sub_4ACDA0`. Родные `0..1` ползунка — пространство конфига/движка `0..3`;
    // `set_engine_gamma` применяет собственный зажим `[0.5, 6.0]` из `sub_4ACDA0`.
    if rec == GAMMA_REC {
        crate::core::config::set_engine_gamma(p * GAMMA_SLIDER_SCALE);
    }
    if let Some(group) = volume_group(rec) {
        muffle::Sound::with(|sound| sound.set_group_volume(group, p));
    }
}

/// Id группы `ISound +40`, которую кормит каждая запись громкости (`[ПСК, idalib]`): voices→2,
/// ambient→5, effects→3, music→1. У `sub_4AD680` (чувствительность) аналога в muffle нет, остаётся
/// `None`.
pub(crate) fn volume_group(rec: usize) -> Option<usize> {
    match rec {
        8 => Some(2),  // sub_40A2A0 → sub_40CF20
        9 => Some(5),  // sub_409D30 → sub_40CD30
        10 => Some(3), // sub_409EF0 → sub_40CD60
        11 => Some(1), // sub_40A0E0 → sub_40CF50
        _ => None,
    }
}

/// Индекс записи `system.video.gamma` — ⚡ запись, чей сеттер `sub_480740`, а слот применителя `sub_409FC0`.
const GAMMA_REC: usize = 7;

/// `[0x682ab8]` = `3.0f`, константа, на которую оба вызова движка гаммы умножают перед `sub_4ACDA0`
/// (`0x409FC8` и `0x480748` — один и тот же адрес операнда).
const GAMMA_SLIDER_SCALE: f32 = 3.0;
