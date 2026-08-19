//! Сессия E, задача E1: ЗАПИСЬ реплики — то, что оригинал собирает на стеке перед показом окна.
//!
//! Разведка: `docs/audit/recon-script-10-say-and-modality.md` (окно и модальность),
//! `docs/audit/recon-script-05-dialogs.md` §2.1 и §2.5 (запись, `DialogScreen.txt`).
//! Контракт порта: `docs/superpowers/specs/2026-08-19-script-engine-session-e-say.md` §3.
//!
//! # Что здесь есть и чего здесь нет
//!
//! Здесь — ЧИСТАЯ половина `sub_550FB0` (`0x550FB0`), единственной функции образа, которая
//! показывает реплику: сборка четырёхполевой записи и путь к портрету. Окна здесь нет: окно —
//! это `DialogScreen`, ребёнок `GameScreen`, и живёт оно в сцене
//! ([`crate::level::scene::GameScene`]), потому что показ требует экрана, звука и камеры.
//!
//! `[ПСК]` `sub_550FB0`, по шагам:
//!
//! ```text
//! sub_550FB0(entity a1, localeRecord a2):
//!     v16 = sys_name(a1)                       // sub_52BD00(sub_5B23E0(a1))  -> ПОРТРЕТ
//!     v17 = displayName(a1) + ": " + a2[0]     // sub_52B5B0; разделитель — литерал 0x692BCC
//!     v18 = a2[+12]                            // имя WAV из locale.txt
//!     v19 = 0x40000000 (=2.0f)                 // третий аргумент sub_48CAC0, см. ниже
//!     громкость = ISound::vt[48](0); sub_40CE40(громкость * 0.5)   // приглушить
//!     sub_52B850()->vt[2](a1, 0x3E4CCCCD)                          // 0.2f — камера на говорящего
//!     sub_45D720(sub_481960(), &v16)                               // МОДАЛЬНО показать окно
//!     sub_40CE40(громкость)                                        // вернуть громкость
//! ```
//!
//! # Три ловушки, за которые уже заплачено разведкой
//!
//! 1. **Разделитель — литерал в коде.** `[ДИЗ]` байты по `0x692BCC` = `3A 20 00` = `": "`.
//!    В `str_res.txt` есть ключ `first_phrase` = `%s: %s`, который выглядит форматом этой самой
//!    строки, — но его не читает НИКТО (`recon-script-05-dialogs.md` §2.1, §4.4). Не использовать.
//! 2. **Портрет разговора — отдельный файл** `<sys_name>_talk.tga`, не тот, что в мониторе отряда
//!    (`crate::level::hud::portrait_path`, суффиксы `_gray`/`_dead`).
//! 3. **Поле `+36` (всегда `2.0f`) — НЕ громкость**, пока не доказано: единственный вызывающий
//!    всегда даёт одно значение, различить данными нечем (`recon-script-05-dialogs.md`
//!    UNRESOLVED-4, «не подставлять константу вслепую»). Порт играет звук с обычной громкостью и
//!    записал это в `crates/kdgame/oracle/KNOWN_DIVERGENCES.md`.

use crate::logic::locale::Phrase;

/// `[ДИЗ]` `0x6F1F88 → 0x685060`: начало пути к портрету разговора.
pub const PORTRAIT_PREFIX: &str = "Pictures/Interface/Portraits/";

/// `[ДИЗ]` `0x6F1F8C → 0x685080`: его хвост.
pub const PORTRAIT_SUFFIX: &str = "_talk.tga";

/// `[ДИЗ]` `0x692BCC` = `3A 20 00`. Между именем и текстом, без вариантов.
pub const NAME_SEPARATOR: &str = ": ";

/// `[ПСК]` `sub_45EBF0`: канал, в котором играет озвучка реплики — `sub_48CAC0(имя, "COMMON", …)`.
/// `[ДАН]` группа объявлена в `Scripts/Sound/interface.seng:32` (`effect COMMON`).
pub const SPEECH_GROUP: &str = "COMMON";

/// `[ПСК]` `sub_550FB0`: во сколько раз приглушается ОБЩАЯ громкость на время показа реплики.
pub const VOLUME_SCALE: f32 = 0.5;

/// `[ПСК]` `sub_550FB0`: `0x3E4CCCCD` = `0.2f` — за сколько камера доезжает до говорящего.
/// Та же величина, что у `camfollow` ([`crate::logic::pol::act::CAMFOLLOW_SMOOTHING`]), и это
/// совпадение констант, а не общий код: у реплики свой вызов `sub_52B850()->vt[2]`.
pub const CAMERA_SECONDS: f32 = 0.2;

/// Имя кнопки, закрывающей окно. `[ДАН]` `Scripts/Interface/DialogScreen.txt`: единственная
/// кнопка называется `back`. ⚠️ Владелец называет её «ОК» — это надпись на картинке, а не имя
/// виджета (`recon-script-10-say-and-modality.md` §2.2).
pub const BACK_BUTTON: &str = "back";

/// Виджет-текстбокс, в который уходит строка реплики. `[ДАН]` там же, `mode=console`.
pub const CONTENT_WIDGET: &str = "content";

/// Виджет, на месте которого рисуется портрет. `[ДАН]` там же, тип — `widget`: картинку ставит
/// КОД (`sub_45EBF0`, `vt[76]`), а не таблица.
pub const PORTRAIT_WIDGET: &str = "portrait";

/// Четыре скан-кода, которыми окно закрывается с клавиатуры — `[ПСК]` `sub_45F6F0` (слот 37),
/// цепочка `if / else if` по четырём глобальным флагам:
///
/// | клавиша | глобал | DIK |
/// |---|---|---|
/// | `Esc` | `byte_70DB89` | `0x01` |
/// | `Enter` | `byte_70DBA4` | `0x1C` |
/// | `Пробел` | `byte_70DBC1` | `0x39` |
/// | `NumEnter` | `byte_70DC24` | `0x9C` |
///
/// Порядок массива — порядок ветвей `if/else if`, и он наблюдаем: за кадр гасится ТОЛЬКО первый
/// взведённый флаг, поэтому нажатие «съедается» и не уходит в игру (`Пробел` в игре — камера на
/// бойца, `Enter` — конец хода).
pub const CLOSING_KEYS: [u8; 4] = [0x01, 0x1C, 0x39, 0x9C];

/// Закрывает ли этот скан-код окно реплики.
#[must_use]
pub fn closes_window(dik: u8) -> bool {
    CLOSING_KEYS.contains(&dik)
}

/// Четырёхполевая запись, которую `sub_550FB0` собирает на стеке и отдаёт в `sub_45EBF0`.
///
/// Поля `+0`, `+12`, `+24` — ровно эти три; `+36` (константа `2.0f`) не переносится, см. модульный
/// док, ловушка 3.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SayRecord {
    /// `+0`: `sys_name` говорящего. Из него, и только из него, строится путь к портрету.
    pub sys_name: String,
    /// `+12`: готовая строка `«Имя: текст»` — то, что уходит в текстбокс `content`.
    pub line: String,
    /// `+24`: путь к WAV из колонки `sound` файла `locale.txt`, уже с приставкой `sounds/`
    /// ([`crate::logic::locale`]).
    pub sound: String,
}

impl SayRecord {
    /// ≙ сборка записи в `sub_550FB0`: имя говорящего, `": "`, текст фразы.
    ///
    /// `display_name` — то, что даёт `sub_52B5B0`; в порту это локализованное имя строки
    /// `people.txt`/`tech.txt` ([`crate::logic::people::PeopleTables::localize`]). Пустое имя
    /// оставляется пустым: оригинал ничем его не подменяет, и четыре шипнутые строки
    /// (`people.speaker`, `people.tom_1` и две из `tech.txt`) действительно показываются без имени.
    #[must_use]
    pub fn compose(sys_name: &str, display_name: &str, phrase: &Phrase) -> SayRecord {
        // Склейка, а не форматирование: у оригинала это три `operator+=` подряд, и реестр
        // портирования видит имя константы только вне подстановки.
        let mut line = String::with_capacity(display_name.len() + phrase.text.len() + 2);
        line.push_str(display_name);
        line.push_str(NAME_SEPARATOR);
        line.push_str(&phrase.text);
        SayRecord {
            sys_name: sys_name.to_owned(),
            line,
            sound: phrase.sound.clone(),
        }
    }

    /// `[ДИЗ]` 0x45ECC1…0x45ECDA: `off_6F1F88 + sys_name + off_6F1F8C`.
    #[must_use]
    pub fn portrait_path(&self) -> String {
        portrait_path(&self.sys_name)
    }

    /// Есть ли что играть. Промах локали даёт пустую строку, неозвученная фраза — голое
    /// `"sounds/"` ([`Phrase::has_sound`]), и ни то ни другое файлом не является.
    #[must_use]
    pub fn has_sound(&self) -> bool {
        Phrase {
            text: String::new(),
            sound: self.sound.clone(),
        }
        .has_sound()
    }
}

/// `Pictures/Interface/Portraits/<sys_name>_talk.tga` — путь портрета разговора.
#[must_use]
pub fn portrait_path(sys_name: &str) -> String {
    let mut path = String::with_capacity(PORTRAIT_PREFIX.len() + sys_name.len() + 9);
    path.push_str(PORTRAIT_PREFIX);
    path.push_str(sys_name);
    path.push_str(PORTRAIT_SUFFIX);
    path
}

/// Показанная реплика вместе с ответом на единственный вопрос, который задаёт ей акт: «игрок уже
/// нажал?».
///
/// ≙ `DialogScreen` в момент показа: запись — то, что ушло в `sub_45EBF0`, [`Self::open`] — байт
/// `+92`, который взводят `sub_45E870` (клик по `back`) и `sub_45F6F0` (четыре клавиши).
///
/// ⭐ **Запись переживает закрытие окна, и это не небрежность.** Уборка оригинала (громкость,
/// состояние экранов, отметка «этот говорил» — `sub_5CECF0`) стоит ПОСЛЕ возврата из вложенного
/// цикла, то есть внутри того же `SayAct::update`; в порту это следующий кадр скриптовой очереди,
/// и к тому моменту `sys_name` говорящего всё ещё нужен.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SayWindow {
    /// Что показано.
    pub record: SayRecord,
    /// Ждёт ли окно нажатия. `false` = жетон взведён, хозяин заберёт своё в ближайшем кадре.
    pub open: bool,
    /// Кто прибирает за окном.
    pub owner: SayOwner,
}

/// ⭐ **E4:** кто открыл окно — от этого зависит, КТО делает уборку после закрытия.
///
/// У оригинала различия нет: `sub_550FB0` в обоих случаях зовётся синхронно, и хвост той же
/// функции возвращает громкость. У порта вложенного цикла нет, поэтому «хвост» кто-то должен
/// выполнить в следующем кадре, и это разные стороны:
///
/// * [`SayOwner::Act`] — реплику показал `PoL::SayAct`, он же держит очередь; уборка его
///   ([`crate::logic::pol::act_say`]);
/// * [`SayOwner::Chatter`] — болтовню показал `sub_5D0D00` **прямо из события разговора**, минуя
///   очередь актов; акта нет, значит прибирает сцена.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SayOwner {
    /// `PoL::SayAct` — реплика кампании.
    Act,
    /// `sub_5D0D00` — болтовня `random_phrases.txt`, показанная синхронно внутри `onTalk`.
    Chatter,
}

impl SayWindow {
    /// Свежеоткрытое окно.
    #[must_use]
    pub fn new(record: SayRecord, owner: SayOwner) -> SayWindow {
        SayWindow {
            record,
            open: true,
            owner,
        }
    }
}

/// ≙ `sub_40CE40(gain)` — общая громкость. Отдельная функция, потому что зовут её ДВА конца
/// одного действия: показ реплики делит её пополам, уборка возвращает.
///
/// ⚠️ **`1.0` как «прежнее значение» — решение порта**, а не прочитанный факт: у оригинала есть
/// геттер (`ISound::vt[48](0)`), у `muffle` порта его нет, а мастер-громкость не выставляет вообще
/// никто (три громкости `Options` до микшера не доходят, `crate::logic::options`). Записано в
/// `crates/kdgame/oracle/KNOWN_DIVERGENCES.md`; переделать, когда громкости `Options` дойдут.
///
/// Молчит, когда звука в процессе нет вовсе (`Sound::with` отвечает `None`) — то есть в каждом
/// тесте и на машине без устройства вывода.
pub fn set_master_volume(gain: f32) {
    let _ = muffle::Sound::with(|sound| sound.set_master_volume(gain));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_is_name_colon_space_text() {
        let phrase = Phrase {
            text: "У меня сейчас не совсем удачная полоса в жизни".to_owned(),
            sound: "sounds/quests/samlee/sm_01.wav".to_owned(),
        };
        let record = SayRecord::compose("samlee", "Сэм Ли", &phrase);
        assert_eq!(
            record.line,
            "Сэм Ли: У меня сейчас не совсем удачная полоса в жизни"
        );
        assert_eq!(record.sound, "sounds/quests/samlee/sm_01.wav");
        assert!(record.has_sound());
        assert_eq!(
            record.portrait_path(),
            "Pictures/Interface/Portraits/samlee_talk.tga"
        );
    }

    /// Промах локали показывается ИГРОКУ — `sub_5C5930` кладёт в текст `No such phrase: <key>` и
    /// пустой звук. Строка собирается из него так же, как из настоящей фразы.
    #[test]
    fn a_locale_miss_still_composes_a_line_and_carries_no_sound() {
        let phrase = Phrase {
            text: "No such phrase: nosuchkey".to_owned(),
            sound: String::new(),
        };
        let record = SayRecord::compose("job", "Джоб", &phrase);
        assert_eq!(record.line, "Джоб: No such phrase: nosuchkey");
        assert!(!record.has_sound());
    }

    /// Неозвученная фраза приходит с голым `"sounds/"` — это не файл, играть нечего.
    #[test]
    fn an_unvoiced_phrase_has_the_bare_prefix_and_is_not_playable() {
        let phrase = Phrase {
            text: "молча".to_owned(),
            sound: "sounds/".to_owned(),
        };
        assert!(!SayRecord::compose("x", "Икс", &phrase).has_sound());
    }

    /// Имени может не быть — тогда строка начинается прямо с разделителя, как в оригинале.
    #[test]
    fn an_empty_display_name_leaves_the_separator_in_place() {
        let phrase = Phrase {
            text: "текст".to_owned(),
            sound: String::new(),
        };
        assert_eq!(SayRecord::compose("speaker", "", &phrase).line, ": текст");
    }

    #[test]
    fn exactly_four_scan_codes_close_the_window() {
        for dik in [0x01_u8, 0x1C, 0x39, 0x9C] {
            assert!(closes_window(dik), "{dik:#04x}");
        }
        // Соседи по клавиатуре и всё прочее — нет. `0x0E` = Backspace, `0x1D` = Ctrl,
        // `0x38` = Alt, `0x9D` = RCtrl.
        for dik in [0x00_u8, 0x0E, 0x1D, 0x38, 0x9D, 0xFF] {
            assert!(!closes_window(dik), "{dik:#04x}");
        }
    }
}
