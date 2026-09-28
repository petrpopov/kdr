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
//! 3. ⭐ **Поле `+36` (`2.0f`) — МНОЖИТЕЛЬ ГРОМКОСТИ озвучки реплики; waiver снят аудитом
//!    2026-09-28 (§A8, docs/archive/audit/2026-09-28-port-vs-original-audit.md).** Цепочка
//!    сцеплена по корпусу: [ПСК] `sub_45EBF0` передаёт `rec+36` в
//!    `sub_48CAC0(файл, "COMMON", +36)`; `sub_48C5C0` кладёт аргумент в `Sample+0x14`
//!    (`*(this+5) = a4`); хвост `sub_48CE90` зовёт `IEmitter::vt+28` (`setVolume`) с этим
//!    полем. Прежнее «данными не различить» держалось на единственном значении — plumbing
//!    доказывает, что это громкость, и порт применяет её ([`SPEECH_VOLUME`]).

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

/// ⭐ Множитель громкости озвучки реплики — `rec+36` ≙ третий аргумент `sub_48CAC0`
/// (`0x40000000` = `2.0f` в `sub_550FB0`): `sub_48C5C0` кладёт его в `Sample+0x14`, хвост
/// `sub_48CE90` применяет через `IEmitter::vt+28` (`setVolume`). Перенесён аудитом
/// 2026-09-28 (§A8): сюжетная речь звучит вдвое громче обычного cue — прежний порт
/// игрался с 1.0 и звучал вдвое тише оригинала.
pub const SPEECH_VOLUME: f32 = 2.0;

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
///
/// ⛔ **ПКМ в этом списке НЕТ — и это проверено, а не упущено** (правка аудита §D п.22,
/// 28.09 вечер). Аудит прочёл `sub_477230` как «кадровый апдейт окна реплики» с условием
/// `dword_70DA58 (ПКМ) || …` — оба чтения неверны: `sub_477230` несёт ТОЛЬКО vtable `CreditsMenu`
/// (`0x687A14`, слот 37 — тик титров), а `0x70DA58` — ОТПУСКАНИЕ ЛКМ, не ПКМ (насос
/// `sub_4AD130` `case 12` = `DIMOFS_BUTTON0`; полная таблица снимка —
/// [`crate::shell::double_click`]). У `DialogScreen` слот 37 — вот этот `sub_45F6F0`, и мышь
/// он читает только по ЛКМ (`dword_70DA54` — дописать текст). Где ПКМ в UI оригинала ДОКАЗАН —
/// [`GameScene::handle_hud_right_click`].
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

/// ⭐ **L8** ≙ `TextBox::ConsoleStrategy+0x10`: скорость набора текстбокса `mode=console`,
/// ЗНАКОВ В СЕКУНДУ.
///
/// `[ДИЗ]` `sub_487360` (конструктор стратегии), `0x4873A2`:
/// `mov dword ptr [esi + 0x10], 0x41A00000` — это ровно `20.0f`, не «около двадцати».
pub const TYPING_CHARS_PER_SECOND: f32 = f32::from_bits(0x41A0_0000);

/// ⭐ **L8:** сам курсор. `[ДИЗ]` `0x68903C` = байт `5F 00` = `"_"` — строка, которую конструктор
/// стратегии кладёт в отдельный виджет `Text` по имени `caret` (`sub_4877F0`, слот 6, вызывается
/// прямо из `sub_487360`).
pub const CARET_TEXT: &str = "_";

/// ⭐ **L8** ≙ `TextBox::ConsoleStrategy::Caret+0x88`: период мигания курсора, секунды.
///
/// `[ДИЗ]` `sub_487360`, `0x4873F9`: `mov dword ptr [edi + 0x88], 0x3E99999A` = `0.3f`.
/// Мигает он ТОЛЬКО когда набор закончен: пока текст печатается, ветка `else` в `sub_4885F0`
/// (слот 5) недостижима, и курсор просто едет за последним знаком.
pub const CARET_BLINK_SECONDS: f32 = f32::from_bits(0x3E99_999A);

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
#[derive(Debug, Clone, PartialEq)]
pub struct SayWindow {
    /// Что показано.
    pub record: SayRecord,
    /// Ждёт ли окно нажатия. `false` = жетон взведён, хозяин заберёт своё в ближайшем кадре.
    pub open: bool,
    /// Кто прибирает за окном.
    pub owner: SayOwner,
    /// ⭐ **L8** ≙ `ConsoleStrategy+0x8`: сколько знаков уже набрано.
    revealed: usize,
    /// ≙ `ConsoleStrategy+0x14`: момент, от которого отсчитывается следующая порция знаков.
    /// `None` ≙ нулю оригинала — секундомер ещё не заведён или набор кончен.
    stopwatch: Option<f32>,
    /// ≙ `ConsoleStrategy+0xD`: идёт ли набор. Пока идёт, курсор не мигает.
    typing: bool,
    /// ≙ `Caret+0x8C`: когда курсор в последний раз сменил состояние.
    blinked_at: f32,
    /// Виден ли курсор прямо сейчас.
    caret_visible: bool,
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
            revealed: 0,
            stopwatch: None,
            typing: true,
            blinked_at: 0.0,
            caret_visible: true,
        }
    }

    /// Сколько знаков в строке всего.
    #[must_use]
    fn length(&self) -> usize {
        self.record.line.chars().count()
    }

    /// ⭐ **L8** ≙ `sub_4885F0` (`ConsoleStrategy` слот 5), кадровый шаг набора.
    ///
    /// Оригинал дословно:
    ///
    /// ```text
    /// if (typing) {
    ///     if (t0 == 0.0) t0 = now;
    ///     n = (int)((now - t0) * 20.0);        // ОТБРАСЫВАНИЕ, а не округление
    ///     if (n != 0) {
    ///         нарисовать знаки [revealed .. revealed + n]
    ///         revealed += n;
    ///         if (revealed < len) t0 = now; else { typing = 0; t0 = 0.0; }
    ///         курсор виден
    ///     }
    /// } else if (now - blinked_at > 0.3) {     // мигание ТОЛЬКО после набора
    ///     курсор <- !курсор;  blinked_at = now;
    /// }
    /// ```
    ///
    /// Секундомер переставляется только в кадре, где `n != 0`: при 60 кадрах в секунду один кадр
    /// даёт `0.33` знака, то есть ноль, и остаток НЕ теряется — он копится до следующего целого.
    /// Именно поэтому получается ровно двадцать знаков в секунду, а не «по знаку на кадр».
    pub fn advance_typing(&mut self, now: f32) {
        if self.typing {
            let started = *self.stopwatch.get_or_insert(now);
            let count = ((now - started) * TYPING_CHARS_PER_SECOND) as i32;
            if count <= 0 {
                return;
            }
            self.revealed = self.revealed.saturating_add(count as usize);
            if self.revealed < self.length() {
                self.stopwatch = Some(now);
            } else {
                self.revealed = self.length();
                self.typing = false;
                self.stopwatch = None;
                self.blinked_at = now;
            }
            self.caret_visible = true;
        } else if now - self.blinked_at > CARET_BLINK_SECONDS {
            self.caret_visible = !self.caret_visible;
            self.blinked_at = now;
        }
    }

    /// ⭐ **KDR-122** ≙ слот 59 текстбокса `content` (`vt+236`), который форма реплики зовёт
    /// при ЛКМ по окну (`[ДИЗ sub_45F8C0]`, см. также 0x45F7E0/0x45F9A0): допечатать строку
    /// МГНОВЕННО. Окно не закрывается (жетон `+92` не взводится), звук — не дело этого метода.
    ///
    /// Инварианты — хвост обычного конца набора из [`Self::advance_typing`]: `typing = false`,
    /// секундомер снят; `blinked_at` НЕ переставляется (у слота 59 часов нет, и мигание
    /// продолжается от прежней отметки — первый же кадр может погасить курсор, как у оригинала).
    pub fn finish_typing(&mut self) {
        if !self.typing {
            return;
        }
        self.revealed = self.length();
        self.typing = false;
        self.stopwatch = None;
        self.caret_visible = true;
    }

    /// ⭐ **L8 (переделка 2026-08-19):** сколько знаков набрано и виден ли курсор — ровно то, что
    /// стратегия оригинала держит у себя, а текстбокс получает как ДИАПАЗОН к готовой раскладке.
    ///
    /// ⛔ **Строка в текстбокс уходит ЦЕЛИКОМ** ([`Self::line`]): `[ДИЗ]` `sub_4BE3E0`
    /// (`0x4BE487`..`0x4BE4EC`) рисует диапазон `[from, to)` по раскладке ВСЕГО текста, а знаки до
    /// `from` только двигают перо. ⇒ буква стоит там, где стояла бы в готовой строке.
    ///
    /// Резать строку ДО раскладки (как порт делал до этой правки) значит пересчитывать раскладку
    /// каждый кадр: при `align=wide` растяжка между словами менялась с каждым знаком, и текст ехал
    /// влево — находка владельца «буквы летят справа налево, слева остаётся пробел».
    #[must_use]
    pub fn reveal(&self) -> crate::logic::interface::ConsoleReveal {
        crate::logic::interface::ConsoleReveal {
            revealed: self.revealed,
            caret: self.caret_visible,
        }
    }

    /// Вся строка реплики — то, что лежит в текстбоксе.
    #[must_use]
    pub fn line(&self) -> &str {
        &self.record.line
    }

    /// Что игрок видит одной строкой: набранная часть плюс курсор, если он сейчас горит.
    ///
    /// ⚠️ Это ТЕСТОВЫЙ И ЛОГОВЫЙ шов, а не то, что уходит в виджет: на экране курсор — отдельный
    /// виджет `Text` по имени `caret`, которому стратегия каждый кадр задаёт позицию
    /// (`sub_4885F0`: `caret->MoveTo(x, y)`), и в порту его рисует
    /// [`crate::level::ui::UiBuilder::text_box`] на месте пера.
    #[must_use]
    pub fn visible_line(&self) -> String {
        let typed: String = self.record.line.chars().take(self.revealed).collect();
        if self.caret_visible {
            typed + CARET_TEXT
        } else {
            typed
        }
    }

    /// Набран ли текст целиком. Тестовый шов.
    #[must_use]
    pub fn fully_typed(&self) -> bool {
        !self.typing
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

    /// ⭐ **L8:** три константы `TextBox::ConsoleStrategy` — БИТ В БИТ так, как их кладёт
    /// `sub_487360`, а не «примерно двадцать» и «примерно треть секунды».
    #[test]
    fn the_console_constants_are_the_images_own_bits() {
        assert_eq!(TYPING_CHARS_PER_SECOND.to_bits(), 0x41A0_0000);
        assert!((TYPING_CHARS_PER_SECOND - 20.0).abs() < f32::EPSILON);
        assert_eq!(CARET_BLINK_SECONDS.to_bits(), 0x3E99_999A);
        assert_eq!(CARET_TEXT, "_");
    }

    /// ⭐ **L8:** двадцать знаков в секунду, с накоплением остатка.
    ///
    /// Шестьдесят кадров в секунду дают `0.333` знака за кадр — то есть НОЛЬ после отбрасывания.
    /// Если бы секундомер переставлялся в каждом кадре, текст не появился бы вовсе; оригинал
    /// переставляет его только там, где порция ненулевая, поэтому остаток копится.
    #[test]
    fn a_click_finish_finishes_the_line_without_closing_the_window() {
        let phrase = Phrase {
            text: "длинная реплика, которая не успела напечататься целиком".to_owned(),
            sound: String::new(),
        };
        let mut window = SayWindow::new(SayRecord::compose("x", "", &phrase), SayOwner::Act);
        window.advance_typing(0.0);
        window.advance_typing(0.5);
        assert!(!window.fully_typed(), "перед кликом набор ещё идёт");
        let full = window.record.line.clone();

        // ⭐ KDR-122: клик по окну добивает печать мгновенно, окно НЕ закрывает (`[ДИЗ]
        // 0x45F8C0`: слот 59 текстбокса content), звук -- не дело этого метода.
        window.finish_typing();
        assert!(window.fully_typed(), "после клика набор кончен");
        assert_eq!(
            window.visible_line(),
            format!("{full}_"),
            "видна вся строка с курсором"
        );
        assert!(
            window.open,
            "окно НЕ закрывается кликом по тексту -- закрытие у back/клавиш"
        );

        // Набранный текст не растёт, курсор мигает от ПРЕЖНЕЙ отметки: слот 59 часов не несёт,
        // поэтому первый же кадровый шаг (0.6 - 0.0 > 0.3) гасит курсор, как у оригинала.
        window.advance_typing(0.6);
        assert_eq!(
            window.visible_line(),
            full,
            "курсор погас на первом шаге мигания"
        );
        window.advance_typing(0.6 + CARET_BLINK_SECONDS + 0.01);
        assert_eq!(
            window.visible_line(),
            format!("{full}_"),
            "и загорается снова"
        );
    }

    #[test]
    fn the_line_types_at_the_originals_twenty_characters_a_second() {
        let phrase = Phrase {
            // Заведомо длиннее двадцати знаков, иначе набор кончится раньше секунды и мерить
            // будет нечего.
            text: "abcdefghijklmnopqrstuvwxyz0123456789".to_owned(),
            sound: String::new(),
        };
        let mut window = SayWindow::new(SayRecord::compose("x", "", &phrase), SayOwner::Act);
        assert!(window.record.line.chars().count() > 25);

        // Первый кадр заводит секундомер и не показывает ничего.
        window.advance_typing(0.0);
        assert_eq!(window.visible_line(), "_");

        // Шестьдесят кадров по 1/60 c = одна секунда = ровно двадцать знаков.
        let mut now = 0.0_f32;
        for _ in 0..60 {
            now += 1.0 / 60.0;
            window.advance_typing(now);
        }
        let typed = window.visible_line();
        let shown = typed.chars().count() - 1; // курсор
                                               // ⚠️ Ровно двадцати НЕ получается, и это поведение оригинала, а не погрешность порта:
                                               // секундомер переставляется в `now`, то есть дробный остаток сверх целого числа знаков
                                               // ТЕРЯЕТСЯ (`t0 = now`, а не `t0 += n / 20`). Поэтому скорость всегда чуть НИЖЕ двадцати
                                               // и зависит от частоты кадров. Восстанавливать «потерянный» остаток запрещено: это была
                                               // бы правка оригинала, а не порта. Точное число зависит от накопления `f32` и в тесте не
                                               // закрепляется — закрепляются границы, которые арифметика перейти не может.
        assert!(
            shown <= 20,
            "потолок жёсткий: быстрее двадцати знаков в секунду набор идти не может, вышло {shown}"
        );
        assert!(
            shown >= 14,
            "и не медленнее трёх четвертей от него, иначе потерялся остаток, вышло {shown}"
        );
        assert!(!window.fully_typed(), "строка длиннее секунды набора");

        // ...а целиком она набирается примерно за `длина / 20` секунд.
        let total = window.record.line.chars().count();
        let mut guard = 0;
        while !window.fully_typed() && guard < 10_000 {
            now += 1.0 / 60.0;
            window.advance_typing(now);
            guard += 1;
        }
        assert!(window.fully_typed(), "набор обязан закончиться");
        assert_eq!(window.visible_line().chars().count(), total + 1);
        assert!(
            now < (total as f32 / TYPING_CHARS_PER_SECOND) * 1.5,
            "набор {total} знаков занял {now} c -- это заметно дольше, чем 20 знаков в секунду"
        );
    }

    /// Набранный до конца текст перестаёт расти, а курсор начинает мигать с периодом `0.3`.
    #[test]
    fn once_the_line_is_typed_the_caret_starts_blinking() {
        let phrase = Phrase {
            text: "ab".to_owned(),
            sound: String::new(),
        };
        let mut window = SayWindow::new(SayRecord::compose("", "", &phrase), SayOwner::Act);
        let full = window.record.line.clone();
        window.advance_typing(0.0);
        window.advance_typing(10.0);
        assert!(window.fully_typed(), "десять секунд хватит на любую фразу");
        assert_eq!(window.visible_line(), format!("{full}_"));

        // Пока не вышел период -- ничего не меняется.
        window.advance_typing(10.0 + CARET_BLINK_SECONDS - 0.01);
        assert_eq!(window.visible_line(), format!("{full}_"));
        // ...а за периодом курсор гаснет, и текст остаётся целым.
        window.advance_typing(10.0 + CARET_BLINK_SECONDS + 0.01);
        assert_eq!(window.visible_line(), full);
        // ...и загорается снова.
        window.advance_typing(10.0 + 2.0 * CARET_BLINK_SECONDS + 0.02);
        assert_eq!(window.visible_line(), format!("{full}_"));
    }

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
