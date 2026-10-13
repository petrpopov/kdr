//! Лексер `.act` — `ActScriptLexer`, ≙ `sub_5F9330` (конструктор) и `sub_5F9910` (`initLiterals`).
//!
//! Что дал рекон-корпус:
//! * таблица имён токенов `off_7097F8` — 264 записи, индекс И ЕСТЬ номер токена. Токены 4..=125 —
//!   «мнимые» узлы ANTLR, которых лексер не порождает (они в [`super::ast`]); 126..=244 —
//!   лексические; 245..=263 — защищённые правила лексера, до парсера доходят только `STRING` и
//!   `PRINT_ACT`;
//! * `initLiterals` регистрирует ровно **103** ключевых слова, каждое буква в букву как имя токена;
//!   синонимов нет. [`KEYWORDS`] — эта таблица в порядке номеров (из токенов 126..=244 шестнадцать
//!   — пунктуация и классы, 119 − 16 = 103).
//!
//! Лексические правила (дизассемблер, рекон §2.4):
//! * **с учётом регистра** — `CharScanner(buf, /*case_sensitive=*/true)`: `Counter` —
//!   идентификатор, не ключевое слово (поиск имён позже без учёта регистра — дело реестра);
//! * `/* … */` **без вложенности** и `//` до конца строки — `mSLASH` = `sub_5FBDA0` (`0x5FBDA0`):
//!   `match('/')`, затем `LA(1) == '*'` — `match('*')`, содержимое `sub_5FD000` (съедает
//!   `\r\n`/`\r`/`\n` с учётом `newline()`, `*` не перед `/`) и `match("*/")` (слот vtable +48),
//!   токена нет; иначе `LA(1) == '/'` — до `\r`/`\n`, токена нет; иначе
//!   `NoViableAltForCharException`. Путь измерен: `nextToken` (`sub_5FDF70`, слот 0 vtable
//!   `ActScriptLexer` `0x699514`) шлёт символ 47 в `mWS` (`sub_5FDE00`), `mWS` case 47 — в
//!   `sub_5FBDA0`. Обе формы живые: 35 из 53 файлов — по одному `/* … */` (отключённые скрипты
//!   ремастера; оригиналы в `PowerOfLawMissions/Scripts/acts/` открытым текстом), 9 `//` — в
//!   `__sys.act`, `_samlee.act`, `_syndicate.act`;
//! * идентификатор `(LETTER|'_') (LETTER|'_'|DIGIT)*`, **не начинается с цифры** — таблица первых
//!   символов `0x5FC598` ведёт `'0'..'9'` в правило числа;
//! * число `[+|-] DIGIT+ [ '.' DIGIT+ ] [ (e|E) [+|-] DIGIT+ ]` (`INT_OR_FLOAT`, `sub_5FC630`):
//!   знак — часть литерала (`exp(-500)` — один токен), дроби есть (`wait(0.5)`), хотя живые файлы
//!   их не используют;
//! * одиночное `!` — не токен, только `"!="`; `==` нет; `{` и `}` лексируются, но ни одно правило
//!   парсера их не берёт.
//!
//! # Кодировка
//!
//! CP1251 через [`mll_core::text::decode_cp1251`]. Вне комментариев все 53 файла чистый ASCII;
//! декодирование нужно для русской прозы в `/* … */`: байт ≥ 0x80 в комментарии иначе сломал бы
//! UTF-8-инвариант входной строки.

use mll_core::text::decode_cp1251;

/// `"`, открывающая и закрывающая `STRING`, записана escape-ом намеренно.
/// ⚠️ Не стиль: `tools/portmap_gen.py` глушит строковые литералы до поиска вызовов, и голый литерал
/// `'"'`
/// он принимает за открывающую кавычку и проглатывает до следующей `"` (12 КБ этого файла) — все
/// приватные методы там отчитываются как без вызывающих.
const QUOTE: char = '\u{22}';

/// Тип лексического токена с номером оригинала из `off_7097F8` (а не 0..N): дамп токенов сверяется
/// с эталонной таблицей из образа.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u16)]
pub enum TokenKind {
    /// Токен конца файла ANTLR, номер 1; один раз в конце потока.
    Eof = 1,

    Counter = 126,
    Equals = 127,
    /// `.` — a terminator, interchangeable with `;`.
    Dot = 128,
    /// `;` — a terminator, interchangeable with `.`.
    Semicolon = 129,
    Disabled = 130,
    Inc = 131,
    Colon = 132,
    Dec = 133,
    Condition = 134,
    Quest = 135,
    On = 136,
    PreSuccess = 137,
    DependsOn = 138,
    Holder = 139,
    CompletedOnStart = 140,
    Complons = 141,
    FailedOnStart = 142,
    Failons = 143,
    Start = 144,
    Success = 145,
    Failure = 146,
    Remind = 147,
    Task = 148,
    StartTask = 149,
    EndTask = 150,
    Trigger = 151,
    Strigger = 152,
    /// `|` — PARALLEL. ⚠️ The one that runs actions AT THE SAME TIME.
    Parallel = 153,
    /// `&` — SEQUENTIAL. ⚠️ The one that runs actions ONE AFTER ANOTHER, and binds tighter.
    Sequential = 154,
    /// `(` — named `LBRACE` by the original's own token table, brace or not.
    LBrace = 155,
    RBrace = 156,
    Dead = 157,
    Alive = 158,
    Context = 159,
    Comma = 160,
    OnLeaveLevel = 161,
    Episode = 162,
    Hero = 163,
    NoHero = 164,
    Identifier = 165,
    Integer = 166,
    Greater = 167,
    Less = 168,
    GreaterEqual = 169,
    LessEqual = 170,
    NotEqual = 171,
    OnKill = 172,
    OnDead = 173,
    OnTalk = 174,
    OnUse = 175,
    OnStartTurn = 176,
    OnEndTurn = 177,
    Completed = 178,
    Failed = 179,
    NotCompleted = 180,
    Passed = 181,
    Started = 182,
    NotStarted = 183,
    Eliminate = 184,
    Kill = 185,
    Bring = 186,
    Bring2 = 187,
    Stub = 188,
    Talk = 189,
    Talk2 = 190,
    Alignment = 191,
    CamFollow = 192,
    AddNews = 193,
    Open = 194,
    Close = 195,
    Say = 196,
    AddRec = 197,
    EraseRec = 198,
    Shoot = 199,
    Die = 200,
    Destruct = 201,
    Spawn = 202,
    SpawnZ = 203,
    Movie = 204,
    CamSet = 205,
    CamSpline = 206,
    Cam = 207,
    Disappear = 208,
    Phase = 209,
    EnableLevel = 210,
    DisableLevel = 211,
    AddHero = 212,
    ForceAddHero = 213,
    RemoveHero = 214,
    Report = 215,
    Exp = 216,
    Money = 217,
    CamFocus = 218,
    Walk = 219,
    Run = 220,
    Crawl = 221,
    WalkZ = 222,
    RunZ = 223,
    CrawlZ = 224,
    Level = 225,
    WinGame = 226,
    LooseGame = 227,
    Print = 228,
    Wait = 229,
    QSend = 230,
    SScene = 231,
    Pulse = 232,
    Give = 233,
    Reset = 234,
    Add = 235,
    EnableCounter = 236,
    DisableCounter = 237,
    AddRank = 238,
    QuestTaskCompleted = 239,
    QuestTaskFailed = 240,
    QuestStartTaskCompleted = 241,
    QuestStartTaskFailed = 242,
    QuestEndTaskCompleted = 243,
    QuestEndTaskFailed = 244,

    /// A number with a fractional part. Accepted by `wait`, `cam`/`camspline`, `inc`/`dec` only.
    FloatType = 245,
    /// `"…"`. Accepted by `print` only; zero occurrences in shipped data.
    String = 246,
    /// `{` — lexes, and no parser rule matches it.
    LCurly = 250,
    /// Глаголы ПОРТА (`{ВЫВ ПОРТА}`), которых у языка оригинала нет: [`PORT_KEYWORDS`]. Номера вне
    /// таблицы `off_7097F8` (0..=263).
    KdrFace = 400,
    KdrPlace = 401,
    KdrSurround = 402,
    KdrRunTo = 403,
    KdrVanish = 404,
    /// `}` — same.
    RCurly = 251,
}

impl TokenKind {
    #[must_use]
    #[cfg(test)]
    pub fn id(self) -> u16 {
        self as u16
    }

    /// Один из двух взаимозаменяемых терминаторов объявления?
    /// ⚠️ `.` и `;` — ОДИН терминатор (`0x5FE828`..`0x5FE838`): ветки `DOT` и `SEMICOLON` кладут
    /// разные номера и падают в один `match`, после слияния кода, различающего их, нет.
    #[must_use]
    pub fn is_terminator(self) -> bool {
        matches!(self, TokenKind::Dot | TokenKind::Semicolon)
    }
}

/// 103 ключевых слова `initLiterals` (`sub_5F9910`) в порядке номеров токенов — порядок таблицы
/// оригинала, массив сверяется построчно с эталонным `act_tokens.tsv` из образа.
pub const KEYWORDS: [(&str, TokenKind); 103] = [
    ("counter", TokenKind::Counter),
    ("disabled", TokenKind::Disabled),
    ("inc", TokenKind::Inc),
    ("dec", TokenKind::Dec),
    ("condition", TokenKind::Condition),
    ("quest", TokenKind::Quest),
    ("on", TokenKind::On),
    ("pre_success", TokenKind::PreSuccess),
    ("depends_on", TokenKind::DependsOn),
    ("holder", TokenKind::Holder),
    ("completed_on_start", TokenKind::CompletedOnStart),
    ("complons", TokenKind::Complons),
    ("failed_on_start", TokenKind::FailedOnStart),
    ("failons", TokenKind::Failons),
    ("start", TokenKind::Start),
    ("success", TokenKind::Success),
    ("failure", TokenKind::Failure),
    ("remind", TokenKind::Remind),
    ("task", TokenKind::Task),
    ("start_task", TokenKind::StartTask),
    ("end_task", TokenKind::EndTask),
    ("trigger", TokenKind::Trigger),
    ("strigger", TokenKind::Strigger),
    ("dead", TokenKind::Dead),
    ("alive", TokenKind::Alive),
    ("context", TokenKind::Context),
    ("on_leave_level", TokenKind::OnLeaveLevel),
    ("episode", TokenKind::Episode),
    ("hero", TokenKind::Hero),
    ("nohero", TokenKind::NoHero),
    ("on_kill", TokenKind::OnKill),
    ("on_dead", TokenKind::OnDead),
    ("on_talk", TokenKind::OnTalk),
    ("on_use", TokenKind::OnUse),
    ("on_start_turn", TokenKind::OnStartTurn),
    ("on_end_turn", TokenKind::OnEndTurn),
    ("completed", TokenKind::Completed),
    ("failed", TokenKind::Failed),
    ("notcompleted", TokenKind::NotCompleted),
    ("passed", TokenKind::Passed),
    ("started", TokenKind::Started),
    ("not_started", TokenKind::NotStarted),
    ("eliminate", TokenKind::Eliminate),
    ("kill", TokenKind::Kill),
    ("bring", TokenKind::Bring),
    ("bring2", TokenKind::Bring2),
    ("stub", TokenKind::Stub),
    ("talk", TokenKind::Talk),
    ("talk2", TokenKind::Talk2),
    ("alignment", TokenKind::Alignment),
    ("camfollow", TokenKind::CamFollow),
    ("add_news", TokenKind::AddNews),
    ("open", TokenKind::Open),
    ("close", TokenKind::Close),
    ("say", TokenKind::Say),
    ("addrec", TokenKind::AddRec),
    ("eraserec", TokenKind::EraseRec),
    ("shoot", TokenKind::Shoot),
    ("die", TokenKind::Die),
    ("destruct", TokenKind::Destruct),
    ("spawn", TokenKind::Spawn),
    ("spawnz", TokenKind::SpawnZ),
    ("movie", TokenKind::Movie),
    ("camset", TokenKind::CamSet),
    ("camspline", TokenKind::CamSpline),
    ("cam", TokenKind::Cam),
    ("disappear", TokenKind::Disappear),
    ("phase", TokenKind::Phase),
    ("enable_level", TokenKind::EnableLevel),
    ("disable_level", TokenKind::DisableLevel),
    ("add_hero", TokenKind::AddHero),
    ("force_add_hero", TokenKind::ForceAddHero),
    ("remove_hero", TokenKind::RemoveHero),
    ("report", TokenKind::Report),
    ("exp", TokenKind::Exp),
    ("money", TokenKind::Money),
    ("camfocus", TokenKind::CamFocus),
    ("walk", TokenKind::Walk),
    ("run", TokenKind::Run),
    ("crawl", TokenKind::Crawl),
    ("walkz", TokenKind::WalkZ),
    ("runz", TokenKind::RunZ),
    ("crawlz", TokenKind::CrawlZ),
    ("level", TokenKind::Level),
    ("wingame", TokenKind::WinGame),
    ("loosegame", TokenKind::LooseGame),
    ("print", TokenKind::Print),
    ("wait", TokenKind::Wait),
    ("qsend", TokenKind::QSend),
    ("sscene", TokenKind::SScene),
    ("pulse", TokenKind::Pulse),
    ("give", TokenKind::Give),
    ("reset", TokenKind::Reset),
    ("add", TokenKind::Add),
    ("enable_counter", TokenKind::EnableCounter),
    ("disable_counter", TokenKind::DisableCounter),
    ("add_rank", TokenKind::AddRank),
    ("quest_task_completed", TokenKind::QuestTaskCompleted),
    ("quest_task_failed", TokenKind::QuestTaskFailed),
    (
        "quest_start_task_completed",
        TokenKind::QuestStartTaskCompleted,
    ),
    ("quest_start_task_failed", TokenKind::QuestStartTaskFailed),
    ("quest_end_task_completed", TokenKind::QuestEndTaskCompleted),
    ("quest_end_task_failed", TokenKind::QuestEndTaskFailed),
];

/// Ключевые слова ПОРТА `{ВЫВ ПОРТА}` — глаголы постановочных сцен КДР 1.8 (`game.exe` ставил их
/// кодом сцен, у языка актов kdgame/ремастера их нет; разбор — `docs/preremaster-convert-spec.md`,
/// раздел 7). Приставка `kdr_` — чтобы ни одно имя в данных игр не стало ключевым словом.
pub const PORT_KEYWORDS: [(&str, TokenKind); 5] = [
    ("kdr_face", TokenKind::KdrFace),
    ("kdr_place", TokenKind::KdrPlace),
    ("kdr_surround", TokenKind::KdrSurround),
    ("kdr_runto", TokenKind::KdrRunTo),
    ("kdr_vanish", TokenKind::KdrVanish),
];

/// Таблица ключевых слов с учётом РЕГИСТРА; `None` — обычный идентификатор.
/// Линейный скан по 103 строкам оригинала, затем по [`PORT_KEYWORDS`].
#[must_use]
pub fn keyword(word: &str) -> Option<TokenKind> {
    KEYWORDS
        .iter()
        .chain(PORT_KEYWORDS.iter())
        .find(|(literal, _)| *literal == word)
        .map(|(_, kind)| *kind)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    /// Лексема как написана; у [`TokenKind::String`] кавычки уже сняты.
    pub text: String,
    pub line: u32,
    /// Столбец с 1, в символах; табуляция — один: оригинал не зовёт `tab()` ANTLR и стопы табуляции
    /// не раскрывает.
    pub column: u32,
}

/// Символ, с которого не начинается ни один токен. ⚠️ НЕ УСТАНОВЛЕНО (рекон §4.1): куда идёт
/// лексическая ошибка у оригинала. ANTLR оборачивает её в `TokenStreamRecognitionException`, не
/// являющуюся `RecognitionException` и потому НЕ ловимую обработчиком правила; ловушки в
/// `sub_5C8420` не найдено. Порт: символ отбрасывается, записывается здесь, лексирование идёт
/// дальше — выбор, не замер.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LexError {
    pub line: u32,
    pub column: u32,
    pub message: String,
}

/// Поток токенов одного файла и то, что лексер выбросил.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Lexed {
    pub tokens: Vec<Token>,
    pub errors: Vec<LexError>,
}

#[must_use]
pub fn lex(bytes: &[u8]) -> Lexed {
    lex_str(&decode_cp1251(bytes))
}

#[must_use]
pub fn lex_str(source: &str) -> Lexed {
    Lexer::new(source).run()
}

struct Lexer {
    chars: Vec<char>,
    at: usize,
    line: u32,
    column: u32,
    out: Lexed,
}

impl Lexer {
    fn new(source: &str) -> Self {
        Self {
            chars: source.chars().collect(),
            at: 0,
            line: 1,
            column: 1,
            out: Lexed::default(),
        }
    }

    fn peek(&self, ahead: usize) -> Option<char> {
        self.chars.get(self.at + ahead).copied()
    }

    /// Съесть символ с курсором строки/столбца.
    /// `\r\n` — один перевод строки, одиночный `\r` — тоже: правило WHITESPACE оригинала
    /// (`sub_5FDE00`) принимает все три написания.
    fn bump(&mut self) -> Option<char> {
        let c = self.peek(0)?;
        self.at += 1;
        match c {
            '\n' => {
                self.line += 1;
                self.column = 1;
            }
            '\r' => {
                if self.peek(0) != Some('\n') {
                    self.line += 1;
                    self.column = 1;
                }
            }
            _ => self.column += 1,
        }
        Some(c)
    }

    fn run(mut self) -> Lexed {
        loop {
            self.skip_trivia();
            let (line, column) = (self.line, self.column);
            let Some(c) = self.peek(0) else { break };
            if let Some(kind) = self.punctuation(c) {
                let text: String = self.take(kind_len(kind));
                self.push(kind, text, line, column);
            } else if c.is_ascii_alphabetic() || c == '_' {
                let word = self.word();
                let kind = keyword(&word).unwrap_or(TokenKind::Identifier);
                self.push(kind, word, line, column);
            } else if starts_number(c, self.peek(1)) {
                let (kind, text) = self.number();
                self.push(kind, text, line, column);
            } else if c == QUOTE {
                let text = self.string_literal();
                self.push(TokenKind::String, text, line, column);
            } else {
                self.bump();
                self.out.errors.push(LexError {
                    line,
                    column,
                    message: format!("stray character {c:?}"),
                });
            }
        }
        let (line, column) = (self.line, self.column);
        self.push(TokenKind::Eof, String::new(), line, column);
        self.out
    }

    fn push(&mut self, kind: TokenKind, text: String, line: u32, column: u32) {
        self.out.tokens.push(Token {
            kind,
            text,
            line,
            column,
        });
    }

    fn take(&mut self, count: usize) -> String {
        (0..count).filter_map(|_| self.bump()).collect()
    }

    /// Пробелы и обе формы комментариев ≙ `sub_5FBDA0` (`0x5FBDA0`), измерено по образу: `/* … */`
    /// пропускается до первого `*/`, включая переводы строк, а голый `*/` открывает незакрытый
    /// блок, молча глотающий остаток файла — поэтому 35 из 53 файлов лексируются в ничто (скрипты,
    /// отключённые обёрткой в один комментарий). Одиночный `/` — не токен: оригинал бросает
    /// `NoViableAltForCharException` из `mSLASH`, рекавери `nextToken` съедает символ и идёт
    /// дальше.
    fn skip_trivia(&mut self) {
        loop {
            match (self.peek(0), self.peek(1)) {
                (Some(c), _) if c.is_whitespace() => {
                    self.bump();
                }
                (Some('/'), Some('*')) => {
                    self.bump();
                    self.bump();
                    while let Some(c) = self.bump() {
                        if c == '*' && self.peek(0) == Some('/') {
                            self.bump();
                            break;
                        }
                    }
                }
                (Some('/'), Some('/')) => {
                    while let Some(c) = self.peek(0) {
                        if c == '\n' || c == '\r' {
                            break;
                        }
                        self.bump();
                    }
                }
                _ => return,
            }
        }
    }

    fn punctuation(&self, c: char) -> Option<TokenKind> {
        let next = self.peek(1);
        Some(match (c, next) {
            ('>', Some('=')) => TokenKind::GreaterEqual,
            ('<', Some('=')) => TokenKind::LessEqual,
            ('!', Some('=')) => TokenKind::NotEqual,
            ('>', _) => TokenKind::Greater,
            ('<', _) => TokenKind::Less,
            ('=', _) => TokenKind::Equals,
            ('.', _) => TokenKind::Dot,
            (';', _) => TokenKind::Semicolon,
            (':', _) => TokenKind::Colon,
            (',', _) => TokenKind::Comma,
            ('|', _) => TokenKind::Parallel,
            ('&', _) => TokenKind::Sequential,
            ('(', _) => TokenKind::LBrace,
            (')', _) => TokenKind::RBrace,
            ('{', _) => TokenKind::LCurly,
            ('}', _) => TokenKind::RCurly,
            _ => return None,
        })
    }

    fn word(&mut self) -> String {
        let mut word = String::new();
        while let Some(c) = self.peek(0) {
            if c.is_ascii_alphanumeric() || c == '_' {
                word.push(c);
                self.bump();
            } else {
                break;
            }
        }
        word
    }

    /// `INT_OR_FLOAT` ≙ `sub_5FC630`.
    /// `.` съедается, только если за ней цифра: терминатор законно стоит сразу за числом (`counter
    /// x = 5.`), парсер оригинала LL(4) отличает их просмотром.
    fn number(&mut self) -> (TokenKind, String) {
        let mut text = String::new();
        let mut kind = TokenKind::Integer;
        if matches!(self.peek(0), Some('+' | '-')) {
            text.push(self.bump().unwrap_or_default());
        }
        while matches!(self.peek(0), Some(c) if c.is_ascii_digit()) {
            text.push(self.bump().unwrap_or_default());
        }
        if self.peek(0) == Some('.') && matches!(self.peek(1), Some(c) if c.is_ascii_digit()) {
            kind = TokenKind::FloatType;
            text.push(self.bump().unwrap_or_default());
            while matches!(self.peek(0), Some(c) if c.is_ascii_digit()) {
                text.push(self.bump().unwrap_or_default());
            }
        }
        if matches!(self.peek(0), Some('e' | 'E')) {
            let sign = usize::from(matches!(self.peek(1), Some('+' | '-')));
            if matches!(self.peek(1 + sign), Some(c) if c.is_ascii_digit()) {
                kind = TokenKind::FloatType;
                text.push(self.bump().unwrap_or_default());
                if sign == 1 {
                    text.push(self.bump().unwrap_or_default());
                }
                while matches!(self.peek(0), Some(c) if c.is_ascii_digit()) {
                    text.push(self.bump().unwrap_or_default());
                }
            }
        }
        (kind, text)
    }

    /// `"…"` без кавычек; незакрытый литерал идёт до конца файла.
    fn string_literal(&mut self) -> String {
        self.bump();
        let mut text = String::new();
        while let Some(c) = self.bump() {
            if c == QUOTE {
                break;
            }
            text.push(c);
        }
        text
    }
}

/// Число начинается, только если за знаком сразу цифра; иначе `-` вообще не токен и будет сообщён
/// как посторонний.
fn starts_number(c: char, next: Option<char>) -> bool {
    c.is_ascii_digit() || (matches!(c, '+' | '-') && matches!(next, Some(d) if d.is_ascii_digit()))
}

fn kind_len(kind: TokenKind) -> usize {
    match kind {
        TokenKind::GreaterEqual | TokenKind::LessEqual | TokenKind::NotEqual => 2,
        _ => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(source: &str) -> Vec<TokenKind> {
        lex_str(source)
            .tokens
            .into_iter()
            .map(|token| token.kind)
            .filter(|kind| *kind != TokenKind::Eof)
            .collect()
    }

    #[test]
    fn the_literal_table_has_the_hundred_and_three_rows_init_literals_registers() {
        assert_eq!(KEYWORDS.len(), 103);
        let mut seen: Vec<&str> = KEYWORDS.iter().map(|(literal, _)| *literal).collect();
        seen.sort_unstable();
        let before = seen.len();
        seen.dedup();
        assert_eq!(seen.len(), before, "a keyword is listed twice");
        for pair in KEYWORDS.windows(2) {
            assert!(
                pair[0].1.id() < pair[1].1.id(),
                "{:?} must precede {:?}",
                pair[0],
                pair[1]
            );
        }
    }

    #[test]
    fn keywords_are_case_sensitive_but_identifiers_may_hold_digits_and_underscores() {
        assert_eq!(kinds("counter"), [TokenKind::Counter]);
        assert_eq!(kinds("Counter"), [TokenKind::Identifier]);
        assert_eq!(kinds("COUNTER"), [TokenKind::Identifier]);
        assert_eq!(kinds("_tom_1"), [TokenKind::Identifier]);
        assert_eq!(kinds("counter_x"), [TokenKind::Identifier]);
    }

    #[test]
    fn a_digit_cannot_open_an_identifier_so_0_trigger_is_two_tokens() {
        // `0_trigger.act` — ИМЯ ФАЙЛА, не идентификатор: таблица первых символов `0x5FC598` ведёт
        // цифры в правило числа, текст лексируется как INTEGER + IDENTIFIER.
        let lexed = lex_str("0_trigger");
        assert_eq!(
            lexed.tokens.iter().map(|t| t.kind).collect::<Vec<_>>(),
            [TokenKind::Integer, TokenKind::Identifier, TokenKind::Eof]
        );
        assert!(lexed.errors.is_empty());
    }

    #[test]
    fn a_number_carries_its_sign_and_stops_before_a_terminating_dot() {
        let lexed = lex_str("exp(-500) 0.5 5. 1e3");
        let seen: Vec<(TokenKind, &str)> = lexed
            .tokens
            .iter()
            .map(|t| (t.kind, t.text.as_str()))
            .collect();
        assert_eq!(
            seen,
            [
                (TokenKind::Exp, "exp"),
                (TokenKind::LBrace, "("),
                (TokenKind::Integer, "-500"),
                (TokenKind::RBrace, ")"),
                (TokenKind::FloatType, "0.5"),
                (TokenKind::Integer, "5"),
                (TokenKind::Dot, "."),
                (TokenKind::FloatType, "1e3"),
                (TokenKind::Eof, ""),
            ]
        );
    }

    #[test]
    fn both_comment_forms_disappear_and_block_comments_do_not_nest() {
        assert_eq!(kinds("/* counter x; */ quest"), [TokenKind::Quest]);
        assert_eq!(kinds("// counter x;\nquest"), [TokenKind::Quest]);
        // Не вложенный: ПЕРВЫЙ `*/` закрывает, дальше снова код; хвостовой `*/` — два символа без токена.
        let lexed = lex_str("/* /* */ quest */");
        assert_eq!(
            lexed.tokens.iter().map(|t| t.kind).collect::<Vec<_>>(),
            [TokenKind::Quest, TokenKind::Eof]
        );
        assert_eq!(lexed.errors.len(), 2, "the orphaned `*/` must be reported");
        assert_eq!(kinds("/* quest"), []);
    }

    #[test]
    fn a_file_wrapped_in_one_block_comment_lexes_to_nothing_the_thirty_five_dead_files() {
        // `lower.act` — ровно такая форма: `/*\r\n`, сотни строк кода, `\r\n*/`. `mSLASH`
        // (`sub_5FBDA0`, `0x5FBDA0`) пропускает всё без токена и без ошибки: файл не даёт
        // объявлений. Отсюда обёртка отключённых скриптов ремастера; порт, лексирующий их как код,
        // разошёлся бы с бинарником.
        let lexed =
            lex_str("/*\r\n\r\nstrigger start_mission = context(plaza): first_mission.\r\n*/");
        assert_eq!(
            lexed.tokens.iter().map(|t| t.kind).collect::<Vec<_>>(),
            [TokenKind::Eof]
        );
        assert!(lexed.errors.is_empty(), "a comment is not an error");

        // Переводы строк блока двигают счётчик строк: `sub_5FD000` зовёт `newline()` на каждый
        // `\r\n`, токен за комментарием знает свою настоящую строку.
        let lexed = lex_str("/* one\r\ntwo\r\nthree */ quest");
        assert_eq!(
            lexed
                .tokens
                .iter()
                .map(|t| (t.kind, t.line))
                .collect::<Vec<_>>(),
            [(TokenKind::Quest, 3), (TokenKind::Eof, 3)]
        );
    }

    #[test]
    fn comparison_operators_take_the_longest_match_and_there_is_no_double_equals() {
        assert_eq!(
            kinds(">= > <= < != ="),
            [
                TokenKind::GreaterEqual,
                TokenKind::Greater,
                TokenKind::LessEqual,
                TokenKind::Less,
                TokenKind::NotEqual,
                TokenKind::Equals,
            ]
        );
        assert_eq!(kinds("=="), [TokenKind::Equals, TokenKind::Equals]);
    }

    #[test]
    fn a_stray_character_is_recorded_and_skipped_rather_than_stopping_the_lexer() {
        let lexed = lex_str("quest # counter");
        assert_eq!(
            lexed.tokens.iter().map(|t| t.kind).collect::<Vec<_>>(),
            [TokenKind::Quest, TokenKind::Counter, TokenKind::Eof]
        );
        assert_eq!(lexed.errors.len(), 1);
        assert_eq!((lexed.errors[0].line, lexed.errors[0].column), (1, 7));
    }

    #[test]
    fn cp1251_prose_inside_a_comment_survives_decoding() {
        // «эпизод первый» в байтах CP1251 внутри комментария, как пишет `__sys.act`.
        let mut bytes = b"/* ".to_vec();
        bytes.extend_from_slice(&[0xFD, 0xEF, 0xE8, 0xE7, 0xEE, 0xE4]);
        bytes.extend_from_slice(b" */ counter x;");
        let lexed = lex(&bytes);
        assert!(lexed.errors.is_empty());
        assert_eq!(
            lexed.tokens.iter().map(|t| t.kind).collect::<Vec<_>>(),
            [
                TokenKind::Counter,
                TokenKind::Identifier,
                TokenKind::Semicolon,
                TokenKind::Eof
            ]
        );
    }

    #[test]
    fn line_and_column_survive_all_three_line_break_spellings() {
        let lexed = lex_str("counter\r\nquest\rtask\ntrigger");
        let at: Vec<(u32, u32)> = lexed.tokens.iter().map(|t| (t.line, t.column)).collect();
        assert_eq!(at, [(1, 1), (2, 1), (3, 1), (4, 1), (4, 8)]);
    }
}
