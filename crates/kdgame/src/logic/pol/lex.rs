//! The `.act` lexer — `ActScriptLexer`, ≙ `sub_5F9330` (constructor) and `sub_5F9910`
//! (`initLiterals`).
//!
//! What the recon corpus handed over, and what this module therefore does not have to guess:
//!
//! * the original's token-name table `off_7097F8` has 264 entries, and the table index IS the
//!   token number. Tokens 4..=125 are ANTLR "imaginary" node types the lexer never produces (they
//!   live in [`super::ast`]); 126..=244 are the real lexical tokens; 245..=263 are protected lexer
//!   rules, of which only `STRING` and `PRINT_ACT` reach the parser.
//! * `initLiterals` registers exactly **103** keyword literals, and every one of them is spelled
//!   letter-for-letter like its token name. There are no synonyms and no hidden aliases.
//!   [`KEYWORDS`] is that table, in token-number order.
//! * of tokens 126..=244, sixteen are punctuation or lexical classes; 119 − 16 = 103, which is why
//!   [`KEYWORDS`] has exactly as many rows as `initLiterals` has literals.
//!
//! Lexical rules, each taken from the disassembler (recon §2.4):
//!
//! * **case-sensitive** — `CharScanner(buf, /*case_sensitive=*/true)`. `Counter` is an identifier,
//!   not the keyword. (Name LOOKUP later is case-insensitive, but that is the registry's business,
//!   not the lexer's.)
//! * `/* … */`, **not nested**, and `//` to end of line — measured, `mSLASH` = `sub_5FBDA0`
//!   (`0x5FBDA0`): `match('/')`, then if `LA(1) == '*'` — `match('*')`, the content rule
//!   `sub_5FD000` (eats `\r\n`/`\r`/`\n` with `newline()` bookkeeping, `*` not in front of `/`)
//!   and `match("*/")` (the vtable slot +48 is `CharScanner::match(const char*)`), producing no
//!   token; else if `LA(1) == '/'` — to the next `\r`/`\n`, consumed, no token; anything else
//!   throws `NoViableAltForCharException`. The route is measured too: `nextToken` (`sub_5FDF70`,
//!   `ActScriptLexer` vtable slot 0 at `0x699514`) sends char 47 to `mWS` (`sub_5FDE00`), and
//!   `mWS` case 47 goes to `sub_5FBDA0`. Both forms really occur in live data — 35 of the 53
//!   shipped files are one `/* … */` each (the remaster's disabled scripts; their stock
//!   originals in `PowerOfLawMissions/Scripts/acts/` are open text), and 9 `//` comments live
//!   in `__sys.act`, `_samlee.act` and `_syndicate.act`.
//! * an identifier is `(LETTER|'_') (LETTER|'_'|DIGIT)*` and **cannot start with a digit** — the
//!   first-character index table at `0x5FC598` routes `'0'..'9'` into the number rule instead.
//! * a number is `[+|-] DIGIT+ [ '.' DIGIT+ ] [ (e|E) [+|-] DIGIT+ ]` (`INT_OR_FLOAT`,
//!   `sub_5FC630`): the sign is part of the literal, so `exp(-500)` is one token, and floats exist
//!   (`wait(0.5)`) even though no live file uses one.
//! * `!` alone is not a token; only `"!="` is. There is no `==`.
//! * `{` and `}` lex, but no parser rule matches them — dead tokens.
//!
//! # Encoding
//!
//! Files are CP1251, decoded through [`mll_core::text::decode_cp1251`] like every other shipped
//! text file. Measured on the corpus: outside comments all 53 files are pure ASCII, so the
//! decoding matters only for the Russian prose inside `/* … */` — but it must still happen, or a
//! byte ≥ 0x80 inside a comment would break the UTF-8 invariant of the input string.

use mll_core::text::decode_cp1251;

/// The `"` that opens and closes a `STRING`, spelled as an escape on purpose.
///
/// ⚠️ Not style: `tools/portmap_gen.py` blanks string literals before it looks for call sites, and
/// its scanner reads a bare `'"'` CHARACTER literal as an opening quote. One such literal makes it
/// swallow everything up to the next `"` — 12 kB of this file, measured — so every private method
/// in that stretch is reported as having no callers. Writing the codepoint keeps the ledger honest.
const QUOTE: char = '\u{22}';

/// A lexical token type, numbered exactly as the original numbers it in `off_7097F8`.
///
/// Keeping the original's numbers (rather than a fresh 0..N) is what makes a token dump diffable
/// against the golden table taken out of the image.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u16)]
pub enum TokenKind {
    /// ANTLR's end-of-file token, number 1. Produced once, at the end of the stream.
    Eof = 1,

    // ---- 126..=244: real lexical tokens ----------------------------------
    Counter = 126,
    /// `=`
    Equals = 127,
    /// `.` — a terminator, interchangeable with `;`.
    Dot = 128,
    /// `;` — a terminator, interchangeable with `.`.
    Semicolon = 129,
    Disabled = 130,
    Inc = 131,
    /// `:`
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
    /// `)`
    RBrace = 156,
    Dead = 157,
    Alive = 158,
    Context = 159,
    /// `,`
    Comma = 160,
    OnLeaveLevel = 161,
    Episode = 162,
    Hero = 163,
    NoHero = 164,
    Identifier = 165,
    Integer = 166,
    /// `>`
    Greater = 167,
    /// `<`
    Less = 168,
    /// `>=`
    GreaterEqual = 169,
    /// `<=`
    LessEqual = 170,
    /// `!=`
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

    // ---- 245..=251: lexer rules that still reach the parser ---------------
    /// A number with a fractional part. Accepted by `wait`, `cam`/`camspline`, `inc`/`dec` only.
    FloatType = 245,
    /// `"…"`. Accepted by `print` only; zero occurrences in shipped data.
    String = 246,
    /// `{` — lexes, and no parser rule matches it.
    LCurly = 250,
    /// `}` — same.
    RCurly = 251,
}

impl TokenKind {
    /// The original's token number, for diffing a token dump against the image's own table.
    #[must_use]
    pub fn id(self) -> u16 {
        self as u16
    }

    /// Is this token one of the two interchangeable declaration terminators?
    ///
    /// ⚠️ `.` and `;` are the SAME terminator, proven at `0x5FE828`..`0x5FE838`: the `DOT` branch
    /// and the `SEMICOLON` branch push different token numbers and then fall into one and the same
    /// `match` call, with no code after the join that could tell them apart.
    #[must_use]
    pub fn is_terminator(self) -> bool {
        matches!(self, TokenKind::Dot | TokenKind::Semicolon)
    }
}

/// The 103 keyword literals of `initLiterals` (`sub_5F9910`), in token-number order.
///
/// Order is deliberate: it is the order of the original's own table, so this array can be diffed
/// row-for-row against a golden `act_tokens.tsv` taken out of the image.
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

/// The keyword table looked up case-SENSITIVELY, or `None` for an ordinary identifier.
///
/// A linear scan over 103 rows: it keeps [`KEYWORDS`] in the original's token order (the property
/// that makes it diffable), and the whole shipped corpus is 300 kB of text.
#[must_use]
pub fn keyword(word: &str) -> Option<TokenKind> {
    KEYWORDS
        .iter()
        .find(|(literal, _)| *literal == word)
        .map(|(_, kind)| *kind)
}

/// One token, with the source position the diagnostics need.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    /// The lexeme exactly as written. For [`TokenKind::String`] the quotes are already stripped.
    pub text: String,
    /// 1-based line.
    pub line: u32,
    /// 1-based column, counted in characters. Tabs count as one: the original never calls ANTLR's
    /// `tab()`, so it does not expand tab stops either.
    pub column: u32,
}

/// A character the lexer could not begin any token with.
///
/// ⚠️ UNRESOLVED in the recon (§4.1): where a lexical error goes in the ORIGINAL is not known.
/// ANTLR wraps it in `TokenStreamRecognitionException`, which is not a `RecognitionException` and
/// so is NOT caught by a rule's recovery handler; no catch for it was found in `sub_5C8420`. The
/// port therefore does the only defensible thing — it drops the character, records it here and
/// keeps lexing — and says out loud that this is a choice, not a measurement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LexError {
    pub line: u32,
    pub column: u32,
    pub message: String,
}

/// The token stream of one file, plus whatever the lexer had to throw away.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Lexed {
    /// Always ends with one [`TokenKind::Eof`].
    pub tokens: Vec<Token>,
    pub errors: Vec<LexError>,
}

/// Tokenize CP1251 `.act` bytes.
#[must_use]
pub fn lex(bytes: &[u8]) -> Lexed {
    lex_str(&decode_cp1251(bytes))
}

/// Tokenize already-decoded source.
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

    /// Consume one character, keeping the line/column cursor. `\r\n` counts as one line break, and
    /// a lone `\r` is a line break too — the original's WHITESPACE rule (`sub_5FDE00`) accepts all
    /// three spellings.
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

    /// Whitespace and both comment forms, `/* … */` (not nested) and `//` to end of line.
    ///
    /// ≙ `sub_5FBDA0` (`0x5FBDA0`), measured against the image, not chosen: the original's own
    /// lexer skips `/* … */` to the first `*/`, newlines included, and a bare `*/` therefore
    /// opens an unterminated block that swallows the rest of the file silently — exactly what
    /// this loop does through [`Self::bump`]'s line accounting. That reading is what makes 35 of
    /// the 53 shipped files lex to nothing: they are scripts the mod disabled by wrapping the
    /// whole file in one comment. A lone `/` is no token on either side — the original throws
    /// `NoViableAltForCharException` out of `mSLASH` and `nextToken`'s recovery consumes one
    /// character and goes on, which is the record-and-continue error below.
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

    /// The punctuation token starting here, longest match first (`>=` before `>`).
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
    ///
    /// The `.` is only eaten when a digit follows it: a terminator can legally sit right behind a
    /// number (`counter x = 5.`), and the original's parser runs at LL(4), so it has the lookahead
    /// to tell the two apart.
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

    /// `"…"` with the quotes stripped. An unterminated literal runs to end of file.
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

/// Does a number start here? Only when a sign is directly followed by a digit — otherwise `-` is
/// not a token at all and would be reported as stray.
fn starts_number(c: char, next: Option<char>) -> bool {
    c.is_ascii_digit() || (matches!(c, '+' | '-') && matches!(next, Some(d) if d.is_ascii_digit()))
}

/// How many characters a punctuation token spells.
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
        // the table is in token-number order, which is the property that makes it diffable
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
        // `0_trigger.act` is a FILE NAME, not an identifier: the first-character table at
        // 0x5FC598 routes digits into the number rule, so this text lexes as INTEGER + IDENTIFIER.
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
        // not nested: the FIRST `*/` closes, and what follows is code again -- here the trailing
        // `*/` is then two characters the lexer has no token for, which is the whole point
        let lexed = lex_str("/* /* */ quest */");
        assert_eq!(
            lexed.tokens.iter().map(|t| t.kind).collect::<Vec<_>>(),
            [TokenKind::Quest, TokenKind::Eof]
        );
        assert_eq!(lexed.errors.len(), 2, "the orphaned `*/` must be reported");
        // unterminated block comment swallows the rest of the file
        assert_eq!(kinds("/* quest"), []);
    }

    #[test]
    fn a_file_wrapped_in_one_block_comment_lexes_to_nothing_the_thirty_five_dead_files() {
        // lower.act is exactly this shape: `/*\r\n`, then hundreds of lines of real code, then
        // `\r\n*/`. Measured against the original: `mSLASH` (`sub_5FBDA0`, `0x5FBDA0`) skips it
        // all and returns no token, so the file contributes no declaration and no error — that
        // is WHY the remaster's disabled scripts are wrapped, and a port that lexes them as
        // code would disagree with the binary it ports.
        let lexed =
            lex_str("/*\r\n\r\nstrigger start_mission = context(plaza): first_mission.\r\n*/");
        assert_eq!(
            lexed.tokens.iter().map(|t| t.kind).collect::<Vec<_>>(),
            [TokenKind::Eof]
        );
        assert!(lexed.errors.is_empty(), "a comment is not an error");

        // the block's newlines still move the line counter: `sub_5FD000` calls `newline()` for
        // every `\r\n` it eats, and the token behind the comment knows its real line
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
        // "эпизод первый" as CP1251 bytes, inside a comment, exactly as `__sys.act` writes it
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
