//! Журнал квестов — то, что пишут `addrec(...)` и `eraserec(...)` и откуда читает вкладка `journal`.
//!
//! Вкладка `journal` у `JournalScreen` — **не** дневник игрока, а двухуровневый журнал квестов
//! (тема → записи), который заполняют скрипты кампании и больше ничто.
//!
//! # Два объекта за одним глаголом
//!
//! | original | here | what it is |
//! |---|---|---|
//! | `AIUtilsDetail::DiaryManagerImp`, singleton `0x70FC04` (`sub_52B890`) | [`Diary`] | сами записи: циклический двусвязный список 32-байтных узлов с 24-байтной записью `{int id, int parent, STL::string text, int flag}` |
//! | hash map `dword_711340` (`sub_5CBC90`) | индекс ключей внутри [`QuestLog`] | `quest key → {theme_id, entry_id}`, чтобы `eraserec(key)` нашёл то, что сделал `addrec(key, …)` |
//!
//! [`QuestLog`] владеет обоими: ни один из писателей (`sub_5CB7C0`, `sub_5CBCA0`) не работает с
//! одним. Третий объект — [`NewsPool`] (`AIUtilsDetail::NewsInfoPoolImp`, singleton `0x70FBE8`),
//! его скрипт заполняет `add_news(sys_name)`, читает вкладка `NewsSheet`; с дневником у него общий
//! только экран.
//!
//! # `parent == 0` — вся модель данных
//!
//! `[ДИЗ]` `sub_5CB7C0` строит две записи на стеке и проталкивает каждую через слот 2 (`Add`):
//!
//! ```text
//! 0x005cb809  mov  dword ptr [ebp - 0x24], eax   ; record.parent = 0        <- the THEME
//! 0x005cb812  mov  dword ptr [ebp - 0x14], 1     ; record.flag   = 1
//! 0x005cb82d  call dword ptr [edx + 8]           ; Add -> eax = theme_id
//! 0x005cb83f  mov  dword ptr [ebp - 0x68], esi   ; record.parent = theme_id <- the ENTRY
//! 0x005cb858  ...                                ; record.flag   = 1
//! 0x005cb860  call dword ptr [edx + 8]           ; Add -> eax = entry_id
//! 0x005cb870  mov  dword ptr [ebp - 0x8c], esi   ; into the key node: theme_id
//! 0x005cb876  mov  dword ptr [ebp - 0x88], eax   ; into the key node: entry_id
//! ```
//!
//! Один `addrec` делает ровно ДВЕ записи: безродительскую с текстом заголовка и её дочернюю с
//! текстом записи (их считают виджеты `theme_number`/`entry_number` в `JournalSheet.txt`).
//!
//! # Два поведения, которые иначе поймут неверно
//!
//! * **Повторный ключ не делает ничего.** `[ДИЗ]` `0x5cb7f2 call 0x5cb3b0` / `0x5cb7f9 jne
//!   0x5cb9a4`: ключ ищется ПЕРВЫМ, попадание прыгает мимо обоих `Add` и вставки в карту — не
//!   «обновить текст»,
//!   не «вторая запись под той же темой». `_syndicate.act` и `__sys.act` на это рассчитывают,
//!   переиздавая один `addrec` из нескольких триггеров.
//! * **`eraserec` удаляет ТЕМУ, а не одну строку.** `[ДИЗ]` `0x5cbcbf`/`0x5cbcce` удаляют
//!   `entry_id`, затем `theme_id`, и `Remove(theme_id)` (`sub_529770`, второй цикл на `0x529811 cmp
//!   dword ptr [esi + 0xc], edi`)
//!   заодно сносит все записи с этим `parent`. При одной записи на тему разницы не видно; она
//!   проявится, как только кто-то добавит вторую.
//!
//! # Чего модуль НЕ делает, намеренно
//!
//! * **Не разрешает ключи локали.** `[ДИЗ]` `sub_630A00` (добавление в `PoL::JournalAct`) дважды
//!   зовёт `sub_6300E0` (`0x630a31`, `0x630a47`) = `sub_5C6100()` → `sub_5C5A20(out, key)` и лишь
//!   потом кладёт `key`, `header_text`, `entry_text`
//!   в `sub_5CB7C0` (`0x630a4f`–`0x630a60`): текст здесь уже разрешён, разрешает АКТ.
//!   [`super::super::locale::Locale::string`] — этот поиск (`sub_5C5A20`) с сообщением промаха.
//! * **Не рисует** (`JournalScreen`/`JF_DiarySheet` — отдельный блок).
//! * **Не сигналит.** `Add` кончается `sub_50F660(&dword_70FB88, …)` + `sub_57CBF0()` —
//!   нотификацией «дневник менялся», чьих подписчиков не читали; выдумывать слушателя — способ тихо
//!   отключить функцию.
//!
//! # Откуда зовётся
//!
//! Вызывающий оригинала — `PoL::JournalAct::Do` (слот 6, `sub_630AD0`, vtable `0x69A860`): по
//! своему байту `mode` (`[ДИЗ]` `0x630ad3 cmp byte ptr [esi + 0x2c], 0`) идёт в `sub_630A00` (add)
//! или прямо в `sub_5CBCA0` (erase);
//! `add_news` — соседний `PoL::AddNewsAct::Do` (`sub_6308C0`). У порта эти три глагола попадают в
//! [`super::act::LeafAct`] (лог + завершение), а `apply_new_effects`
//! ([`super::runtime::PolRuntime`]) превращает лог обратно
//! в эффект: рядом с реестром живут [`QuestLog`] и [`NewsPool`], `apply_journal_verb` читает
//! [`super::ast::ActVerbKind::AddRec`]/`EraseRec`/`AddNews` из `args`, разрешает два ключа через
//! [`super::super::locale::Locale::string`] и зовёт [`QuestLog::add_rec`]. Живое доказательство:
//! вход в `h_house` запускает `strigger start_game` из `__sys.act`, чей акт начинается тремя
//! `addrec(...)`,
//! лог загрузки печатает `kdr pol: journal + one_manual_q -- РУКОВОДСТВО/СОВЕТЫ по игре`.
//!
//! Сериализация (слот 3, `sub_52D560`: `last_id`, счётчик, `{id, parent, string, flag}`) — в
//! [`super::saves`].

use super::super::locale2::Locale2;
use super::super::table::{Row, Table};
use std::collections::BTreeMap;
use std::fmt;

/// `parent`, делающий запись темой.
/// `[ДИЗ]` `0x5cb809`: `parent` темы пишется из `eax`, который предшествующий `test eax, eax` /
/// `jne` доказал нулём.
pub const THEME_PARENT: i32 = 0;

/// `flag`, который несёт каждая записанная скриптом запись: `[ДИЗ]` `0x5cb812` и `0x5cb848` — `mov
/// dword ptr [...], 1`.
/// ⚠️ Что поле ЗНАЧИТ — не установлено (рекон §6.4): скрипты всегда пишут `1`, оно сериализуется,
/// восемь читателей синглтона не читали. Гипотеза рекона («непрочитано», питает индикатор
/// `journal_update`) — гипотеза, не используется.
pub const SCRIPT_FLAG: i32 = 1;

/// Одна запись дневника — 24 байта по `node + 8`.
/// Раскладка `[ДИЗ]`: `+0` `id`, `+4` `parent`, `+8` `STL::string text`, `+20` `flag`.
/// `Serialize`/`Deserialize` — ровно то, что пишет `sub_52D560` (`{id, parent, string, flag}` на
/// запись) и читает парный загрузчик.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Record {
    /// Присваивается [`Diary::add`], не вызывающим.
    pub id: i32,
    /// `0` — тема, иначе [`Record::id`] темы, под которой висит запись.
    pub parent: i32,
    /// Текст как читает игрок: уже разрешён вызывающим через локаль.
    pub text: String,
    pub flag: i32,
}

impl Record {
    #[must_use]
    pub fn is_theme(&self) -> bool {
        self.parent == THEME_PARENT
    }
}

/// ≙ `AIUtilsDetail::DiaryManagerImp`, ленивый синглтон `0x70FC04` (`sub_52B890`).
/// Оригинал — циклический двусвязный список с головой-часовым; `Vec` в порядке списка снаружи
/// неотличим:
/// единственный порядок оригинала — обход итератора (слот 4, `sub_529260`) = порядок вставки.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Diary {
    /// ≙ счётчик по `this + 4`; [`Diary::remove`] его не сбрасывает.
    last_id: i32,
    records: Vec<Record>,
}

impl Diary {
    /// Пустой дневник — состояние `sub_52B890` после выделения часового.
    #[must_use]
    pub fn new() -> Diary {
        Diary::default()
    }

    /// ≙ слот 2, `sub_52C780` (`0x52C780`): добавить запись, вернуть выданный id.
    ///
    /// ⚠️ **`id` вызывающего игнорируется.** `[ДИЗ]`:
    ///
    /// ```text
    /// 0x0052c7c5  mov  ecx, dword ptr [ebx + 4]   ; last_id
    /// 0x0052c7cb  inc  ecx
    /// 0x0052c7cc  mov  dword ptr [ebx + 4], ecx   ; ++last_id
    /// 0x0052c7cf  mov  eax, dword ptr [eax + 4]   ; head->prev = the node just linked in
    /// 0x0052c7d2  mov  dword ptr [eax + 8], ecx   ; node->record.id = last_id
    /// ```
    ///
    /// Поэтому обе записи `sub_5CB7C0` ставят `record.id = 0` на стеке и всё равно получают
    /// настоящие id. Id начинаются с **1**, а `0` свободен и для «это тема» ([`THEME_PARENT`]), и
    /// для «очистить всё» ([`Diary::remove`]).
    /// Узел встаёт **перед часовым**, т.е. в хвост (`0x52c7b8`–`0x52c7c2`).
    pub fn add(&mut self, parent: i32, text: impl Into<String>, flag: i32) -> i32 {
        self.last_id += 1;
        self.records.push(Record {
            id: self.last_id,
            parent,
            text: text.into(),
            flag,
        });
        self.last_id
    }

    /// ≙ слот 0, `sub_52B180` (`0x52B180`): запись с этим id или ничего.
    #[must_use]
    pub fn find(&self, id: i32) -> Option<&Record> {
        self.records.iter().find(|record| record.id == id)
    }

    /// ≙ слот 1, `sub_529770` (`0x529770`): убрать одну запись **и всё под ней**. Три поведения `[ДИЗ]`:
    ///
    /// * `id == 0` очищает весь список (`0x5297bb test edx, edx` / `0x5297c2 call 0x530ed0`) и не
    ///   трогает `last_id` — id растут и через очистку;
    /// * иначе отцепляется первая запись с этим id (`0x5297d2 cmp dword ptr [esi + 8], edx`);
    ///   отсутствие — не ошибка, скан кончается у головы (`0x5297e1 je 0x529843`);
    /// * **только затем** и только если что-то убрано, уходят все записи с `parent` = убранному id
    ///   (`0x529811 cmp dword ptr [esi + 0xc], edi`, `edi` сохранён из id убранного узла).
    pub fn remove(&mut self, id: i32) {
        if id == 0 {
            self.records.clear();
            return;
        }
        let Some(index) = self.records.iter().position(|record| record.id == id) else {
            return;
        };
        self.records.remove(index);
        self.records.retain(|record| record.parent != id);
    }

    /// Все записи в порядке обхода итератора оригинала (слот 4, `sub_529260`).
    #[must_use]
    pub fn records(&self) -> &[Record] {
        &self.records
    }

    /// Запись показана — бит 0 `flag` («непрочитано») гасится. ≙ [ДИЗ] `0x593250` в `sub_593180`
    /// (показ темы) и `0x591DA3` в `sub_591CE0` (показ записи): `and dword ptr [eax + 0x14],
    /// 0FFFFFFFEh`.
    /// Бит ставит `addrec` единицей, по нему индикатор `journal_update` отвечает «есть
    /// непрочитанное» (`sub_58D960`). Промах по id — не ошибка.
    pub fn mark_shown(&mut self, id: i32) {
        if let Some(record) = self.records.iter_mut().find(|record| record.id == id) {
            record.flag &= !1;
        }
    }

    /// Есть ли запись с непогашенным битом 0 — предикат индикатора `journal_update` ≙ `sub_58D960`:
    /// обход дневника до первой записи с `flag & 1 != 0`.
    #[must_use]
    pub fn has_unread(&self) -> bool {
        self.records.iter().any(|record| record.flag & 1 != 0)
    }

    /// Только темы — верхний уровень вкладки `journal`.
    pub fn themes(&self) -> impl Iterator<Item = &Record> {
        self.records.iter().filter(|record| record.is_theme())
    }

    pub fn entries_of(&self, theme: i32) -> impl Iterator<Item = &Record> {
        self.records
            .iter()
            .filter(move |record| record.parent == theme)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.records.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    /// ≙ `this + 4`: последний выданный id; часть формата сейва (`sub_52D560`).
    #[must_use]
    pub fn last_id(&self) -> i32 {
        self.last_id
    }
}

/// Чем владеет один ключ квеста ≙ узел хеша `+0x10`/`+0x14` (`[ДИЗ]` `0x5cbcbf` пушит `[esi +
/// 0x14]`, `0x5cbcce` — `[esi + 0x10]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct QuestEntry {
    /// Тема, которую `addrec` сделал из `header`.
    pub theme_id: i32,
    /// Запись, которую `addrec` сделал из `entry`; её `parent` — [`Self::theme_id`].
    pub entry_id: i32,
}

/// Дневник плюс индекс `quest key → {theme_id, entry_id}`, через который пишет скрипт. ≙ пара
/// `AIUtilsDetail::DiaryManagerImp` (`0x70FC04`) + hash map `dword_711340` (`sub_5CBC90`, ctor
/// `sub_5CB4F0`, таблица `sub_5CD360(100, …)`).
///
/// Индекс — [`BTreeMap`], а не 100-корзинная хеш-таблица: корзины снаружи не наблюдаемы (карту
/// спрашивают по одному ключу), а число корзин не установлено (STLport округляет 100 до простого).
/// Воспроизведено сравнение: `[ДИЗ]` `sub_5CB3B0` сравнивает размеры (`0x5cb415 cmp edi, eax`),
/// затем байты (`0x5cb437 call [0x681a24]`, `memcmp`), поэтому поиск **регистрозависим**, в отличие
/// от разрешения имён в
/// [`super::registry`]. Все ключи кампании — нижний регистр ASCII.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QuestLog {
    diary: Diary,
    keys: BTreeMap<String, QuestEntry>,
}

impl QuestLog {
    #[must_use]
    pub fn new() -> QuestLog {
        QuestLog::default()
    }

    /// ≙ `sub_5CB7C0` (`0x5CB7C0`) — `addrec(key, header, entry)` языка скриптов.
    /// `header_text`/`entry_text` — ТЕКСТ, не ключи локали (`PoL::JournalAct` разрешает до вызова).
    /// Ключ, уже стоящий в индексе, делает вызов
    /// **no-op**: ни записей, ни записи в индекс, текст существующей пары не меняется. Возвращает
    /// id двух новых записей или `None` для дубликата (удобство порта: оригинал ничего не
    /// возвращает, id читаются из индекса).
    pub fn add_rec(
        &mut self,
        key: &str,
        header_text: impl Into<String>,
        entry_text: impl Into<String>,
    ) -> Option<QuestEntry> {
        if self.keys.contains_key(key) {
            return None;
        }
        let theme_id = self.diary.add(THEME_PARENT, header_text, SCRIPT_FLAG);
        let entry_id = self.diary.add(theme_id, entry_text, SCRIPT_FLAG);
        let entry = QuestEntry { theme_id, entry_id };
        self.keys.insert(key.to_owned(), entry);
        Some(entry)
    }

    /// ≙ `sub_5CBCA0` (`0x5CBCA0`) — `eraserec(key)`.
    /// `[ДИЗ]` в этом порядке: найти ключ (`0x5cbcad`); промах — ничего (`0x5cbcb6 je 0x5cbce7`, ни
    /// диагностики, ни throw); попадание — `Remove(entry_id)` (`0x5cbcbf`),
    /// `Remove(theme_id)` (`0x5cbcce`), отцепить ключ (`0x5cbce2 call 0x5cbac0`).
    /// `Remove(theme_id)` сносит и детей — тема стирается ЦЕЛИКОМ. Возвращает, был ли ключ
    /// (оригинал — нет).
    pub fn erase_rec(&mut self, key: &str) -> bool {
        let Some(entry) = self.keys.remove(key) else {
            return false;
        };
        self.diary.remove(entry.entry_id);
        self.diary.remove(entry.theme_id);
        true
    }

    /// ≙ `sub_5CBCF0` (`0x5CBCF0`): прогнать [`QuestLog::erase_rec`] по всем ключам.
    /// НЕ `Diary::remove(0)`: оригинал чистит по ключам, и `last_id` растёт, как от серии
    /// `eraserec`.
    pub fn clear(&mut self) {
        let keys: Vec<String> = self.keys.keys().cloned().collect();
        for key in keys {
            self.erase_rec(&key);
        }
    }

    /// ≙ `sub_5CB3B0` на этой карте: чем владеет ключ.
    #[must_use]
    pub fn find(&self, key: &str) -> Option<QuestEntry> {
        self.keys.get(key).copied()
    }

    /// Есть ли ключ в журнале — предикат, который `addrec` спрашивает до всего.
    #[must_use]
    pub fn contains(&self, key: &str) -> bool {
        self.keys.contains_key(key)
    }

    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.keys.keys().map(String::as_str)
    }

    #[must_use]
    pub fn diary(&self) -> &Diary {
        &self.diary
    }

    /// Записи на запись — здесь [`Diary::mark_shown`].
    pub fn diary_mut(&mut self) -> &mut Diary {
        &mut self.diary
    }

    /// Сколько ключей в журнале: половина числа записей, пока в каждой теме одна запись (так в данных).
    #[must_use]
    pub fn len(&self) -> usize {
        self.keys.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    /// Перезапись живого состояния из сейва — `last_id`, записи и индекс ключей ЦЕЛИКОМ ≙ парный
    /// загрузчик `sub_52D560` (слот 3 `DiaryManagerImp`); индекс `dword_711340` читает его же
    /// парный кусок.
    /// Тихо: ни `Diary::Add`, ни `sub_57CBF0` не зовутся — после загрузки «В журнал добавлена
    /// запись» звучать не должно.
    pub fn restore(&mut self, last_id: i32, records: Vec<Record>, keys: Vec<(String, QuestEntry)>) {
        self.diary.last_id = last_id;
        self.diary.records = records;
        self.keys = keys.into_iter().collect();
    }
}

/// Таблица `Scripts/Logic/`, которую читает `add_news`; грузится через
/// [`super::super::tables::load_logic_table`].
pub const NEWS_TABLE: &str = "news";

/// Колонки, которые `sub_52EDA0` привязывает ПО ИМЕНИ, бросая `CasusImprovisus`, если нет.
/// ⚠️ `news` — колонка, похожая на текст, — **не среди них** и в данных `-` во всех 64 строках;
/// текст берётся из локали ([`NewsInfo::fill`]).
/// `phase` и `episode` ЧИТАЮТСЯ — [`NewsPool::refresh`] сверяет каждую строку с текущими эпизодом и
/// фазой кампании (`[ДИЗ]` `sub_52E960`→`sub_52EC30`).
pub const NEWS_COLUMNS: [&str; 5] = ["sys_name", "phase", "episode", "channel", "image"];

/// ≙ `sub_52CD60` (`0x52CD60`): содержит ли точечный список ячейки `current`.
///
/// `[ДИЗ]` ячейка токенизируется по набору `".,;: "` (литерал функции, обход
/// `sub_42C2B0`/`sub_42C3A0`), каждый токен через `sub_4060B0` = `boost::lexical_cast<int>`; равный
/// `current` — да, кончились — нет.
/// ПУСТАЯ ячейка не токенизируется и не совпадает ни с чем (в `news.txt` такие строки есть —
/// `news_07_rt`, `news_06_ug` — в пул не попадают).
/// ⚠️ ОТСТУПЛЕНИЕ: НЕчисловой токен (`bad_lexical_cast`) у оригинала бросает исключение, здесь
/// пропускается; все ячейки данных — цифры, разницы нет.
#[must_use]
pub fn filter_matches(cell: &str, current: i32) -> bool {
    cell.split(['.', ',', ';', ':', ' '])
        .filter(|token| !token.is_empty())
        .any(|token| token.parse::<i32>().is_ok_and(|value| value == current))
}

/// ≙ `AIUtilsDetail::NewsInfo` (vtable `0x691034`): одна новость, как показывает лист.
/// Объект оригинала — 52 байта: vptr и четыре `STL::string`; это ровно эти поля (`sub_52F270` пишет
/// `+4`, `+16`, `+28`, `+40` и больше ничего).
/// `Serialize`/`Deserialize` — пул новостей идёт в сейв целиком вместе с признаком прочтённости `shown`.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct NewsInfo {
    /// `+4` — собственный ключ строки: имя, с которым вызвали `add_news(...)`.
    pub sys_name: String,
    /// `+16` — текст из локали (НЕ из таблицы).
    pub text: String,
    /// `+28` — базовое имя картинки в `pictures/interface/JournalScreen/News/`.
    pub image: String,
    /// `+40` — подпись канала, уже по-русски в таблице (`Канал: RT16`), не ключ.
    pub channel: String,
    /// Показана ли игроку: оригинал гасит «непрочитано» ПОКАЗОМ записи (`58CF40` `has_unread` стоит
    /// на этом бите); порт отмечает показанную новость.
    pub shown: bool,
}

impl NewsInfo {
    /// ≙ `sub_52F270` (`0x52F270`): собрать новость из строки таблицы и оверлея локали.
    /// Ключ локали собирается, не хранится: `"news." + sys_name + ".news"`
    /// (`sub_404920`/`sub_404100`) и ищется в `locale2`
    /// (`sub_5C31D0`/`sub_5C31A0`), промах которой — тихая пустая строка (в отличие от локали
    /// журнала, печатающей промах). У всех 64 строк ключ есть.
    #[must_use]
    pub fn fill(row: &Row<'_>, locale2: &Locale2) -> NewsInfo {
        let sys_name = row.get("sys_name").unwrap_or_default().trim().to_owned();
        NewsInfo {
            text: locale2.field_owned(NEWS_TABLE, &sys_name, NEWS_TABLE),
            image: row.get("image").unwrap_or_default().trim().to_owned(),
            channel: row.get("channel").unwrap_or_default().trim().to_owned(),
            sys_name,
            shown: false,
        }
    }
}

/// Почему [`NewsPool::add`] не взял имя.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NewsError {
    /// В таблице нет строки с таким `sys_name` ≙ `CasusImprovisus` из `sub_52EA50` с сообщением
    /// `NewsInfoReader: не найден profile для <NAME>!` (`[ДИЗ]` `0x52eb38`–`0x52eb57`, литералы
    /// `0x691064` и `0x6905F8`).
    UnknownProfile(String),
    /// Колонки, которую `sub_52EDA0` привязывает по имени, нет в таблице — оригинал отказывается
    /// грузить её вовсе (`[КОРПУС]`, рекон §3.2).
    MissingColumn(&'static str),
}

impl fmt::Display for NewsError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NewsError::UnknownProfile(name) => {
                write!(formatter, "NewsInfoReader: no news profile for <{name}>!")
            }
            NewsError::MissingColumn(column) => {
                write!(formatter, "news.txt has no column {column}")
            }
        }
    }
}

/// ≙ `AIUtilsDetail::NewsInfoPoolImp`, ленивый синглтон `0x70FBE8` (`sub_52BB00`): выданные игроку
/// новости в порядке выдачи.
/// `Vec`, как у оригинала: `sub_52DC30` меряет размер как `(end - begin) / 52`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NewsPool {
    items: Vec<NewsInfo>,
}

impl NewsPool {
    #[must_use]
    pub fn new() -> NewsPool {
        NewsPool::default()
    }

    /// ≙ слот 3, `sub_52E930` → `sub_52EA50` (`0x52EA50`) — `add_news(sys_name)` скрипта.
    ///
    /// `[ДИЗ]` скан начинается со строки **1** (`0x52eac3 cmp ebx, edi`, `edi = 1`, заголовок
    /// пропущен) и идёт до конца, сравнивая `sys_name` по размеру и байтам (`0x52eafc`,
    /// `0x52eb1e`). Попадание — заполнить
    /// (`0x52ebcc call 0x52f270`) и отдать приёмнику (`0x52ebdd call [eax + 4]`), т.е. `push_back`;
    /// промах — собрать сообщение и бросить.
    ///
    /// ⚠️ **Проверки дубликатов нет.** Единственный тест цикла — сравнение имени, попадание прыгает
    /// в fill-and-accept, поэтому `add_news(x)` дважды кладёт `x` дважды (в данных `add_news` 8 раз
    /// с 6 разными именами).
    /// ПУСТОЕ имя фильтрует АКТ выше: `[ДИЗ]` `sub_6308C0` `0x6308c9 string::empty()` / `0x6308d1
    /// jne` обходит пул целиком — этот гейт принадлежит `PoL::AddNewsAct`, как и разрешение локали.
    ///
    /// # Errors
    /// [`NewsError::UnknownProfile`] — нет такой строки; [`NewsError::MissingColumn`] — в таблице
    /// нет одной из [`NEWS_COLUMNS`].
    pub fn add(
        &mut self,
        table: &Table,
        locale2: &Locale2,
        sys_name: &str,
    ) -> Result<&NewsInfo, NewsError> {
        for column in NEWS_COLUMNS {
            if table.column_index(column).is_none() {
                return Err(NewsError::MissingColumn(column));
            }
        }
        let row = table
            .rows()
            .find(|row| row.get("sys_name").unwrap_or_default().trim() == sys_name)
            .ok_or_else(|| NewsError::UnknownProfile(sys_name.to_owned()))?;
        self.items.push(NewsInfo::fill(&row, locale2));
        Ok(self.items.last().expect("just pushed"))
    }

    /// ≙ `sub_52E960` → `sub_52EC30` (`0x52EC30`): пополнение пула, которое наблюдатель спавнера
    /// гонит на событиях входа на уровень и смены фазы (id 1 и 2 `Observer<Spawner*, int, void*>`,
    /// vtable `0x6910DC`).
    ///
    /// `[ДИЗ]` пул СНАЧАЛА ОЧИЩАЕТСЯ, затем `sub_52EC30` идёт по таблице со строки **1** (`v4 = 1`,
    /// заголовок пропущен), и каждая строка, чьи `episode` И `phase` совпали с текущими
    /// (оба через [`filter_matches`] = `sub_52CD60`), строится `sub_52F270` (тот же
    /// [`NewsInfo::fill`], что у `add`, с ключом локали) и добавляется. Акт `add_news` — ДРУГОЙ
    /// путь наполнения:
    /// скриптовая `add_news` ложится поверх обновлённого пула и умирает на следующем обновлении,
    /// как у оригинала.
    /// Эпизод/фазу оригинал читает из спавнера (`dword_70FD74`, слоты 2 и 4), здесь их передаёт
    /// вызывающий ([`super::runtime::PolRuntime::news_refresh`]).
    /// Хвостовая нотификация `sub_52E960` (id шины `0xA`, «новости изменились») в контракт НЕ
    /// входит: строку «В журнал добавлена запись» пишет только `sub_57CBF0`, которую Refresh не
    /// зовёт.
    ///
    /// # Errors
    /// [`NewsError::MissingColumn`] — в таблице нет одной из [`NEWS_COLUMNS`]; проверка ДО очистки,
    /// так что отвергнутая таблица оставляет пул нетронутым (оригинал отвергает таблицу при
    /// загрузке, `sub_52EDA0`).
    pub fn refresh(
        &mut self,
        table: &Table,
        locale2: &Locale2,
        episode: i32,
        phase: i32,
    ) -> Result<(), NewsError> {
        for column in NEWS_COLUMNS {
            if table.column_index(column).is_none() {
                return Err(NewsError::MissingColumn(column));
            }
        }
        self.items.clear();
        for row in table.rows() {
            let matches = row
                .get("episode")
                .is_some_and(|cell| filter_matches(cell, episode))
                && row
                    .get("phase")
                    .is_some_and(|cell| filter_matches(cell, phase));
            if matches {
                self.items.push(NewsInfo::fill(&row, locale2));
            }
        }
        Ok(())
    }

    /// Все новости, старые первыми ≙ слот 5, `CreateIterator` (`sub_5292D0`).
    #[must_use]
    pub fn items(&self) -> &[NewsInfo] {
        &self.items
    }

    /// ≙ половина `58CF40`: есть ли непоказанная новость.
    /// Вход новостей (`591A70`, показ листа с кодом 4) стоит на этом предикате.
    #[must_use]
    pub fn has_unread(&self) -> bool {
        self.items.iter().any(|item| !item.shown)
    }

    /// Показанная новость становится прочитанной — только ДЕЙСТВИТЕЛЬНО показанная, не весь пул разом.
    pub fn mark_shown(&mut self, index: usize) {
        if let Some(item) = self.items.get_mut(index) {
            item.shown = true;
        }
    }

    /// ≙ слот 2, `sub_52FB50`: сколько новостей в пуле.
    #[must_use]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Перезапись пула из сейва в порядке выдачи, с сохранённой прочтённостью ≙ парный загрузчик
    /// куска `logic_news` (`sub_52BB00`): счётчик, затем элементы.
    /// Тихо: `add`/`fill` не зовутся, таблица и локаль не нужны.
    pub fn restore(&mut self, items: Vec<NewsInfo>) {
        self.items = items;
    }
}

/// ≙ цикл хеша `sub_5CB3B0` (`0x5CB3B0`) — хеш и этого индекса, и таблиц локали.
/// `[ДИЗ]` `0x5cb3d8`–`0x5cb3e4` по `size()` байтам строки:
///
/// ```text
/// 0x005cb3d0  xor  edx, edx                      ; i    = 0
/// 0x005cb3d2  ...                                ; edi  = 0 (0x5cb3bd xor edi, edi)
/// 0x005cb3d8  movsx ecx, byte ptr [edx + ebx]    ; c    = (signed char)s[i]
/// 0x005cb3dc  lea  edi, [edi + edi*4]            ; h   *= 5
/// 0x005cb3e0  add  edi, ecx                      ; h   += c
/// 0x005cb3e4  jb   0x5cb3d8
/// ```
///
/// Две детали, которые рекон оставил открытыми:
/// * байт читается **`movsx`**: байт CP1251 ≥ `0x80` даёт ОТРИЦАТЕЛЬНОЕ слагаемое (чтение рекона
///   `*(char *)` верно, теперь дизассемблировано);
/// * результат — **беззнаковый**: `0x5cb3f8 div ecx` делит на число корзин, `div` беззнаковая (отсюда `u32`).
///
/// Принимает байты, а не `&str`: оригинал хеширует байты строки (CP1251). Все ключи данных — ASCII,
/// где они совпадают. Порту значение не нужно (индекс — [`BTreeMap`]); записано, потому что это
/// именованная функция оригинала, общая для двух подсистем, и с неё начнётся будущий вопрос о
/// формате сейва или порядке корзин.
#[must_use]
pub fn key_hash(key: &[u8]) -> u32 {
    let mut hash: i32 = 0;
    for &byte in key {
        hash = hash.wrapping_mul(5).wrapping_add(i32::from(byte as i8));
    }
    #[allow(clippy::cast_sign_loss)]
    let hash = hash as u32;
    hash
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::table::encode_cp1251;

    fn news_table() -> Table {
        Table::parse(
            "news.txt",
            &encode_cp1251(
                "sys_name\tnews\tepisode\tphase\tchannel\timage\r\n\
                 news_01_rt\t-\t0\t2.3\tКанал: RT16\tnews_01_rt\r\n\
                 news_07_ug\t-\t0\t0.1\tКанал: UG\tnews_07_ug\r\n",
            ),
        )
        .expect("parse")
    }

    fn news_locale2() -> Locale2 {
        Locale2::parse(
            "locale2.txt",
            &encode_cp1251(
                "sys_id\ttext\r\n\
                 news.news_01_rt.news\tКомпания Нохомото...\r\n",
            ),
        )
        .expect("parse")
    }

    #[test]
    fn add_news_takes_the_text_from_the_locale_and_the_rest_from_the_table() {
        let (table, locale2) = (news_table(), news_locale2());
        let mut pool = NewsPool::new();

        let item = pool.add(&table, &locale2, "news_01_rt").expect("added");

        assert_eq!(item.sys_name, "news_01_rt");
        assert_eq!(item.text, "Компания Нохомото...");
        assert_eq!(item.channel, "Канал: RT16");
        assert_eq!(item.image, "news_01_rt");
    }

    #[test]
    fn a_news_row_without_a_locale_key_is_silently_blank() {
        // Промах `locale2` — пустая строка, не диагностика (наоборот локали журнала); мёртвая
        // колонка `news` НЕ запасной вариант: её никто не привязывает.
        let (table, locale2) = (news_table(), news_locale2());
        let mut pool = NewsPool::new();

        let item = pool.add(&table, &locale2, "news_07_ug").expect("added");

        assert_eq!(item.text, "");
        assert_eq!(item.channel, "Канал: UG");
    }

    #[test]
    fn the_same_news_can_be_added_twice() {
        // `[ДИЗ]` у `sub_52EA50` нет проверки дубликатов: попадание идёт прямо в fill-and-accept.
        let (table, locale2) = (news_table(), news_locale2());
        let mut pool = NewsPool::new();
        pool.add(&table, &locale2, "news_01_rt").expect("added");
        pool.add(&table, &locale2, "news_01_rt").expect("added");
        assert_eq!(pool.len(), 2);
    }

    #[test]
    fn an_unknown_news_name_is_an_error_not_a_blank_item() {
        let (table, locale2) = (news_table(), news_locale2());
        let mut pool = NewsPool::new();

        let error = pool
            .add(&table, &locale2, "news_99")
            .expect_err("no such row");

        assert_eq!(error, NewsError::UnknownProfile("news_99".to_owned()));
        assert!(pool.is_empty(), "a throw leaves the pool untouched");
    }

    #[test]
    fn a_table_missing_a_bound_column_is_refused() {
        let table = Table::parse(
            "news.txt",
            &encode_cp1251("sys_name\tnews\r\nnews_01_rt\t-\r\n"),
        )
        .expect("parse");
        let mut pool = NewsPool::new();

        assert_eq!(
            pool.add(&table, &news_locale2(), "news_01_rt"),
            Err(NewsError::MissingColumn("phase"))
        );
    }

    // Обновление пула по (episode, phase) — sub_52E960/52EC30/52CD60.

    /// Три строки в форме оригинала: два эпизода, фазы-списки разной длины (`0`, `0.1`, `2.3`, `0.1.2.3`).
    fn refresh_table() -> Table {
        Table::parse(
            "news.txt",
            &encode_cp1251(
                "sys_name\tepisode\tphase\tchannel\timage\r\n\
                 news_01_rt\t0\t2.3\tКанал: RT16\tnews_01_rt\r\n\
                 news_02_rt\t0\t0.1\tКанал: RT16\tnews_02_rt\r\n\
                 news_06_rt\t0\t0.1.2.3\tКанал: RT16\tnews_06_rt\r\n\
                 news_ncs_01\t1\t0.1\tКанал: NCS\tnews_ncs_01\r\n",
            ),
        )
        .expect("parse")
    }

    #[test]
    fn refresh_takes_only_rows_of_the_current_episode_and_phase() {
        let table = refresh_table();
        let locale2 = Locale2::default();
        let mut pool = NewsPool::new();

        // Фаза 0 эпизода 0: 02_rt («0.1») и 06_rt («0.1.2.3»); 01_rt («2.3») и эпизод 1 — мимо.
        pool.refresh(&table, &locale2, 0, 0).expect("refreshed");
        let names: Vec<&str> = pool
            .items()
            .iter()
            .map(|item| item.sys_name.as_str())
            .collect();
        assert_eq!(names, ["news_02_rt", "news_06_rt"]);

        // Фаза 3 того же эпизода: 01_rt («2.3» содержит 3) и 06_rt.
        pool.refresh(&table, &locale2, 0, 3).expect("refreshed");
        let names: Vec<&str> = pool
            .items()
            .iter()
            .map(|item| item.sys_name.as_str())
            .collect();
        assert_eq!(names, ["news_01_rt", "news_06_rt"]);

        pool.refresh(&table, &locale2, 1, 0).expect("refreshed");
        let names: Vec<&str> = pool
            .items()
            .iter()
            .map(|item| item.sys_name.as_str())
            .collect();
        assert_eq!(names, ["news_ncs_01"]);
    }

    #[test]
    fn refresh_clears_the_pool_before_filling() {
        // `sub_52E960` очищает пул: add_news-вставки умирают на следующем обновлении, если строка
        // не проходит фильтр.
        let (table, locale2) = (news_table(), news_locale2());
        let mut pool = NewsPool::new();
        pool.add(&table, &locale2, "news_07_ug").expect("added");

        pool.refresh(&table, &locale2, 0, 0).expect("refreshed");

        let names: Vec<&str> = pool
            .items()
            .iter()
            .map(|item| item.sys_name.as_str())
            .collect();
        assert_eq!(
            names,
            ["news_07_ug"],
            "0.1 содержит 0 — строка возвращается"
        );

        pool.refresh(&table, &locale2, 0, 3).expect("refreshed");
        let names: Vec<&str> = pool
            .items()
            .iter()
            .map(|item| item.sys_name.as_str())
            .collect();
        assert_eq!(
            names,
            ["news_01_rt"],
            "«2.3» содержит 3; add-нутая news_07_ug фильтр не прошла и умерла"
        );
    }

    #[test]
    fn refresh_fills_the_locale_text_like_add_news_does() {
        // `sub_52EC30` строит NewsInfo тем же `sub_52F270`, что add_news: текст из locale2 по ключу
        // news.<sys_name>.news.
        let (table, locale2) = (news_table(), news_locale2());
        let mut pool = NewsPool::new();

        pool.refresh(&table, &locale2, 0, 2).expect("refreshed");

        assert_eq!(pool.items()[0].sys_name, "news_01_rt");
        assert_eq!(pool.items()[0].text, "Компания Нохомото...");
        assert_eq!(pool.items()[0].channel, "Канал: RT16");
        assert!(
            !pool.items()[0].shown,
            "свежий рефреш — новости непрочитаны"
        );
    }

    #[test]
    fn refresh_refuses_a_table_without_bound_columns_untouched() {
        // Колонки проверяются ДО очистки: оригинал резолвит их при загрузке таблицы (52EDA0) и падает там же.
        let table = Table::parse(
            "news.txt",
            &encode_cp1251("sys_name\tnews\r\nnews_01_rt\t-\r\n"),
        )
        .expect("parse");
        let mut pool = NewsPool::new();

        assert_eq!(
            pool.refresh(&table, &Locale2::default(), 0, 0),
            Err(NewsError::MissingColumn("phase"))
        );
    }

    #[test]
    fn the_dot_list_filter_is_the_lexical_cast_over_the_delimiters() {
        // `sub_52CD60`: токены по ".,;: ", каждый через lexical_cast<int>, сравнение с текущим.
        assert!(filter_matches("0", 0));
        assert!(filter_matches("0.1", 1));
        assert!(filter_matches("0.1.2.3", 2));
        assert!(!filter_matches("0.1", 2));
        assert!(!filter_matches("2.3", 0));
        // Пустая ячейка (news_07_rt в news.txt) не содержит ничего.
        assert!(!filter_matches("", 0));
        assert!(filter_matches("0,1;2:3 4", 4));
        // Нечисловой токен оригинал бросает как bad_lexical_cast, порт пропускает (в данных таких нет).
        assert!(filter_matches("x.1", 1));
        assert!(!filter_matches("x", 1));
    }

    #[test]
    fn one_addrec_makes_a_theme_and_one_entry_under_it() {
        let mut log = QuestLog::new();
        let made = log
            .add_rec("ann_execution", "Казнь", "Энн просит...")
            .expect("new");

        assert_eq!(
            made,
            QuestEntry {
                theme_id: 1,
                entry_id: 2
            }
        );
        assert_eq!(log.diary().len(), 2);

        let theme = log.diary().find(1).expect("theme");
        assert!(theme.is_theme(), "the header record is the theme");
        assert_eq!(theme.text, "Казнь");
        assert_eq!(theme.flag, SCRIPT_FLAG);

        let entry = log.diary().find(2).expect("entry");
        assert_eq!(entry.parent, 1, "the entry hangs under the theme");
        assert_eq!(entry.text, "Энн просит...");
    }

    #[test]
    fn ids_start_at_one_because_zero_is_taken() {
        // `Add` выдаёт `++last_id`, id 0 не получает никто — поэтому 0 значит и «тема», и «очистить список».
        let mut diary = Diary::new();
        assert_eq!(diary.add(THEME_PARENT, "a", SCRIPT_FLAG), 1);
        assert_eq!(diary.add(1, "b", SCRIPT_FLAG), 2);
        assert_eq!(diary.last_id(), 2);
    }

    #[test]
    fn removing_a_theme_takes_its_entries_with_it() {
        let mut diary = Diary::new();
        let theme = diary.add(THEME_PARENT, "header", SCRIPT_FLAG);
        diary.add(theme, "one", SCRIPT_FLAG);
        diary.add(theme, "two", SCRIPT_FLAG);
        let other = diary.add(THEME_PARENT, "other", SCRIPT_FLAG);

        diary.remove(theme);

        assert_eq!(diary.len(), 1, "only the untouched theme is left");
        assert_eq!(diary.find(other).expect("kept").text, "other");
    }

    #[test]
    fn removing_zero_clears_the_list_but_not_the_counter() {
        let mut diary = Diary::new();
        diary.add(THEME_PARENT, "a", SCRIPT_FLAG);
        diary.add(THEME_PARENT, "b", SCRIPT_FLAG);

        diary.remove(0);

        assert!(diary.is_empty());
        assert_eq!(
            diary.last_id(),
            2,
            "`sub_530ED0` clears nodes, not `this+4`"
        );
        assert_eq!(diary.add(THEME_PARENT, "c", SCRIPT_FLAG), 3);
    }

    #[test]
    fn removing_an_id_that_is_not_there_is_not_an_error() {
        let mut diary = Diary::new();
        diary.add(THEME_PARENT, "a", SCRIPT_FLAG);
        diary.remove(77);
        assert_eq!(diary.len(), 1);
    }

    #[test]
    fn the_key_lookup_is_case_sensitive() {
        // `sub_5CB3B0` сравнивает размер, затем `memcmp`; `tolower` на этом пути нет.
        let mut log = QuestLog::new();
        log.add_rec("aqua_choose", "h", "e");
        assert!(log.contains("aqua_choose"));
        assert!(!log.contains("Aqua_Choose"));
    }

    #[test]
    fn the_hash_is_five_times_the_running_value_plus_a_signed_byte() {
        // Посчитано вручную по последовательности инструкций (эталонных значений в рекон нет).
        assert_eq!(key_hash(b""), 0);
        assert_eq!(key_hash(b"a"), 97);
        assert_eq!(key_hash(b"ab"), 5 * 97 + 98);
        assert_eq!(key_hash(b"abc"), 5 * (5 * 97 + 98) + 99);
        // `movsx`: 0xC0 — это -64, а не 192 (половина, которую рекон не мог подтвердить).
        assert_eq!(key_hash(&[0xC0]), (-64i32) as u32);
        assert_eq!(key_hash(&[0x61, 0xC0]), (5 * 97 - 64) as u32);
    }

    #[test]
    fn the_hash_wraps_instead_of_overflowing() {
        // 32-битное заворачивание `lea`/`add`: ключ, переполняющий хеш, — законный вход.
        let long = vec![b'z'; 64];
        // Независимый счёт `h = 5*h + c` по модулю 2^32 без операций, способных переполниться в debug.
        let expected = (0..64).fold(0u32, |hash, _| {
            hash.wrapping_mul(5).wrapping_add(b'z'.into())
        });
        assert_eq!(key_hash(&long), expected);
    }
}
