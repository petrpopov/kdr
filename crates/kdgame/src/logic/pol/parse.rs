//! Recursive-descent parser for `.act`, ≙ `ActScriptParser` — start rule `script` = `sub_6105E0`.
//!
//! The grammar is not reconstructed here: it was recovered from the original's ANTLR rules and
//! written out as EBNF in `docs/audit/recon-script-01-grammar.md` §2.2, with one function address
//! per rule. This module is that EBNF, one Rust function per production, plus three data tables
//! ([`ACT_VERBS`], [`COND_VERBS`], [`TASK_VERBS`]) that carry the argument signature of every verb
//! — the same shape as the original's three jump tables (`sub_6030B0` base 131, `sub_603840` base
//! 157, `sub_603F90` base 157).
//!
//! # The four places a plausible-looking parser is silently wrong
//!
//! Every one of these parses the whole shipped corpus either way, so only the shape of the tree
//! shows the difference:
//!
//! 1. **`&` binds TIGHTER than `|`, and both are RIGHT-associative.** `a & b | c & d` is
//!    `Parallel(Sequential(a,b), Sequential(c,d))`. The outer rule of the original matches `|`
//!    (`sub_60F270` for actions, `sub_60EEF0` for conditions) and recurses into itself; the inner
//!    one matches `&` (`sub_617CD0` / `sub_6008C0`). Outer = lower precedence.
//! 2. **`&` and `|` mean different things on the two sides of `:`** — temporal composition on the
//!    right, boolean logic on the left. [`super::ast::ActExpr`] and [`super::ast::CondExpr`] are
//!    separate types for that reason.
//! 3. **A task expression is a LIST, not an operator expression**: `dead(a) dead(b) dead(c)` with
//!    no separator and no parentheses (`sub_61AFF0`).
//! 4. **`kill` has two arities**: one argument as a task (`sub_60BC00`), two as an action
//!    (`sub_60B8A0`). The same token 185, two grammatical contexts.
//!
//! And a fifth, cheaper to get right: `.` and `;` are the same terminator everywhere.
//!
//! # What happens to a syntax error — a decision, not a measurement
//!
//! The original **swallows syntax errors in complete silence**. `Parser::reportError` (vtable slot
//! 20) is `nullsub_2`; slots 19/21 build a string and throw it away; the image holds no ANTLR
//! diagnostic text at all (`expecting`, `mismatched`, `no viable` — zero hits). Every rule ends in
//! the stock ANTLR handler `reportError(ex); consume(); consumeUntil(follow);`, so a malformed
//! declaration simply vanishes from the game and the file keeps loading.
//!
//! **The port reproduces the RECOVERY and refuses to reproduce the SILENCE.** A malformed
//! declaration is dropped and parsing continues — anything else would make the port reject files
//! the original loads, and the shipped corpus is full of legacy the authors left behind. But every
//! drop is recorded in [`super::ast::Script::skipped`] with line, column and reason, so the port
//! can log what the original threw away. Silently losing data with no trace is a defect this
//! project has already paid for; a `Result` that refuses the whole file would be a different,
//! worse divergence.
//!
//! The recovery itself is an approximation, and is marked as one: ANTLR uses the per-rule FOLLOW
//! set, which the recon did not enumerate. [`Parser::recover`] instead consumes the offending
//! token and then skips to just past the next terminator at parenthesis depth 0, or stops in front
//! of the next declaration keyword. On the shipped corpus the difference is unobservable — nothing
//! is dropped at all.

use super::ast::{
    ActDef, ActExpr, ActRef, ActVerb, ActVerbKind, Arg, CondExpr, CondVerb, CondVerbKind,
    ConditionDef, CounterClause, CounterDef, Decl, Operand, QuestDef, QuestField, QuestHook,
    QuestMsg, RelOp, Script, Skipped, TaskDef, TaskExpr, TaskPrim, TaskVerb, TaskVerbKind,
    TriggerDef,
};
use super::lex::{lex, lex_str, Token, TokenKind};

/// What one verb argument may be. The language has no expression grammar for arguments: each slot
/// is one lexeme, or one of the two places a whole expression nests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Param {
    /// `IDENTIFIER`.
    Ident,
    /// `INTEGER` only — `exp`, `money`, `phase`, `add`, `pulse`, `episode`, `walk`/`run`/`crawl`.
    Int,
    /// `INTEGER` or `FLOATTYPE` — `wait`, `cam`/`camspline`.
    Number,
    /// `IDENTIFIER`, `INTEGER` or `FLOATTYPE` — the optional tail of `inc`/`dec`.
    IdentOrNumber,
    /// `IDENTIFIER` or `STRING` — `print`, the only verb that takes a string literal.
    IdentOrString,
    /// A nested action expression — `sscene(...)`, `report(...)`.
    Act,
    /// One of the six `qsend` messages.
    Msg,
    /// A full task expression, references allowed — `notcompleted(...)`.
    Task,
    /// A quest NAME if a bare identifier stands here, otherwise a task expression built only from
    /// task verbs — `completed(...)` / `failed(...)`. This is the one place the grammar needs more
    /// than one token of lookahead, and the one place the original's LL(4) shows.
    QuestOrTask,
}

/// The signature of one action verb — one row per rule of the 46-way dispatcher `sub_6030B0`.
#[derive(Debug, Clone, Copy)]
pub struct ActVerbSig {
    pub token: TokenKind,
    pub kind: ActVerbKind,
    /// The imaginary-token number the original's tree uses for this node (`off_7097F8` 4..=125).
    pub node: u16,
    /// Required arguments, in order. Empty means the verb takes no parentheses at all.
    pub params: &'static [Param],
    /// The single optional trailing argument, if the verb has one. No verb has two.
    pub tail: Option<Param>,
    /// `say`, `inc` and `dec` accept `.` in place of `,` between arguments — both branches join on
    /// one `match` call, exactly like the statement terminator (`sub_6090F0`, `0x617A78`).
    pub dot_sep: bool,
}

const IDENT: &[Param] = &[Param::Ident];
const IDENT2: &[Param] = &[Param::Ident, Param::Ident];
const IDENT3: &[Param] = &[Param::Ident, Param::Ident, Param::Ident];
const IDENT_INT: &[Param] = &[Param::Ident, Param::Int];
const IDENT_INT2: &[Param] = &[Param::Ident, Param::Int, Param::Int];
const INT: &[Param] = &[Param::Int];
const NONE: &[Param] = &[];

/// Every action verb with its argument signature.
pub const ACT_VERBS: &[ActVerbSig] = &[
    sig(TokenKind::Walk, ActVerbKind::Walk, 8, IDENT_INT2),
    sig(TokenKind::WalkZ, ActVerbKind::WalkZ, 9, IDENT2),
    sig(TokenKind::Run, ActVerbKind::Run, 10, IDENT_INT2),
    sig(TokenKind::RunZ, ActVerbKind::RunZ, 11, IDENT2),
    sig(TokenKind::Crawl, ActVerbKind::Crawl, 12, IDENT_INT2),
    sig(TokenKind::CrawlZ, ActVerbKind::CrawlZ, 13, IDENT2),
    sig(TokenKind::Level, ActVerbKind::Level, 14, IDENT),
    sig(TokenKind::WinGame, ActVerbKind::WinGame, 15, NONE),
    sig(TokenKind::LooseGame, ActVerbKind::LooseGame, 16, NONE),
    sig(TokenKind::Wait, ActVerbKind::Wait, 17, &[Param::Number]),
    sig(
        TokenKind::QSend,
        ActVerbKind::QSend,
        18,
        &[Param::Ident, Param::Msg],
    ),
    sig(TokenKind::SScene, ActVerbKind::SScene, 19, &[Param::Act]),
    ActVerbSig {
        tail: Some(Param::IdentOrNumber),
        dot_sep: true,
        ..sig(TokenKind::Inc, ActVerbKind::Inc, 20, IDENT)
    },
    ActVerbSig {
        tail: Some(Param::IdentOrNumber),
        dot_sep: true,
        ..sig(TokenKind::Dec, ActVerbKind::Dec, 21, IDENT)
    },
    sig(TokenKind::CamFocus, ActVerbKind::CamFocus, 22, IDENT),
    sig(
        TokenKind::EnableCounter,
        ActVerbKind::EnableCounter,
        23,
        IDENT,
    ),
    sig(
        TokenKind::DisableCounter,
        ActVerbKind::DisableCounter,
        24,
        IDENT,
    ),
    sig(TokenKind::Exp, ActVerbKind::Exp, 26, INT),
    sig(TokenKind::Money, ActVerbKind::Money, 27, INT),
    sig(TokenKind::Report, ActVerbKind::Report, 28, &[Param::Act]),
    sig(TokenKind::Pulse, ActVerbKind::Pulse, 29, IDENT_INT),
    ActVerbSig {
        tail: Some(Param::Ident),
        ..sig(TokenKind::Give, ActVerbKind::Give, 30, IDENT)
    },
    sig(TokenKind::Add, ActVerbKind::Add, 31, IDENT_INT),
    sig(TokenKind::Reset, ActVerbKind::Reset, 32, IDENT),
    sig(TokenKind::AddRank, ActVerbKind::AddRank, 33, IDENT),
    sig(TokenKind::AddHero, ActVerbKind::AddHero, 34, IDENT),
    sig(TokenKind::RemoveHero, ActVerbKind::RemoveHero, 35, IDENT),
    sig(TokenKind::Phase, ActVerbKind::Phase, 36, INT),
    sig(
        TokenKind::ForceAddHero,
        ActVerbKind::ForceAddHero,
        37,
        IDENT,
    ),
    sig(TokenKind::EnableLevel, ActVerbKind::EnableLevel, 38, IDENT),
    sig(
        TokenKind::DisableLevel,
        ActVerbKind::DisableLevel,
        39,
        IDENT,
    ),
    sig(TokenKind::Disappear, ActVerbKind::Disappear, 40, IDENT),
    sig(TokenKind::CamSet, ActVerbKind::CamSet, 41, IDENT),
    ActVerbSig {
        tail: Some(Param::Number),
        ..sig(TokenKind::CamSpline, ActVerbKind::CamSpline, 42, IDENT)
    },
    ActVerbSig {
        tail: Some(Param::Number),
        ..sig(TokenKind::Cam, ActVerbKind::Cam, 42, IDENT)
    },
    ActVerbSig {
        tail: Some(Param::Ident),
        ..sig(TokenKind::Movie, ActVerbKind::Movie, 43, IDENT)
    },
    sig(TokenKind::Spawn, ActVerbKind::Spawn, 44, IDENT),
    sig(TokenKind::SpawnZ, ActVerbKind::SpawnZ, 44, IDENT),
    sig(TokenKind::Destruct, ActVerbKind::Destruct, 45, IDENT),
    sig(TokenKind::Shoot, ActVerbKind::Shoot, 46, IDENT2),
    sig(TokenKind::Die, ActVerbKind::Die, 47, IDENT),
    sig(TokenKind::Kill, ActVerbKind::Kill, 48, IDENT2),
    sig(TokenKind::AddRec, ActVerbKind::AddRec, 49, IDENT3),
    sig(TokenKind::EraseRec, ActVerbKind::EraseRec, 50, IDENT),
    ActVerbSig {
        tail: Some(Param::Ident),
        dot_sep: true,
        ..sig(TokenKind::Say, ActVerbKind::Say, 51, IDENT)
    },
    sig(TokenKind::Open, ActVerbKind::Open, 52, IDENT),
    sig(TokenKind::Close, ActVerbKind::Close, 53, IDENT),
    sig(TokenKind::AddNews, ActVerbKind::AddNews, 54, IDENT),
    sig(TokenKind::CamFollow, ActVerbKind::CamFollow, 55, IDENT),
    sig(TokenKind::Alignment, ActVerbKind::Alignment, 56, IDENT3),
    sig(
        TokenKind::Print,
        ActVerbKind::Print,
        263,
        &[Param::IdentOrString],
    ),
];

/// A row with no optional tail and comma separators — the common case.
const fn sig(
    token: TokenKind,
    kind: ActVerbKind,
    node: u16,
    params: &'static [Param],
) -> ActVerbSig {
    ActVerbSig {
        token,
        kind,
        node,
        params,
        tail: None,
        dot_sep: false,
    }
}

/// The signature of one condition/signal verb — the 20-way dispatcher `sub_603840`.
#[derive(Debug, Clone, Copy)]
pub struct CondVerbSig {
    pub token: TokenKind,
    pub kind: CondVerbKind,
    pub node: u16,
    pub params: &'static [Param],
    pub tail: Option<Param>,
    /// The kind to use when a [`Param::QuestOrTask`] slot turned out to hold a task expression:
    /// `completed(<quest>)` is node 73 while `completed(<task>)` is node 89.
    pub alt: Option<(CondVerbKind, u16)>,
}

/// Every condition and signal verb with its argument signature.
pub const COND_VERBS: &[CondVerbSig] = &[
    CondVerbSig {
        alt: Some((CondVerbKind::CompletedTask, 89)),
        ..cond(
            TokenKind::Completed,
            CondVerbKind::CompletedQuest,
            73,
            &[Param::QuestOrTask],
        )
    },
    CondVerbSig {
        alt: Some((CondVerbKind::FailedTask, 90)),
        ..cond(
            TokenKind::Failed,
            CondVerbKind::FailedQuest,
            74,
            &[Param::QuestOrTask],
        )
    },
    cond(TokenKind::Started, CondVerbKind::StartedQuest, 75, IDENT),
    cond(TokenKind::Passed, CondVerbKind::PassedQuest, 76, IDENT),
    cond(
        TokenKind::NotStarted,
        CondVerbKind::NotStartedQuest,
        77,
        IDENT,
    ),
    cond(TokenKind::Hero, CondVerbKind::Hero, 85, IDENT),
    cond(TokenKind::NoHero, CondVerbKind::NoHero, 86, IDENT),
    cond(TokenKind::Episode, CondVerbKind::Episode, 87, INT),
    CondVerbSig {
        tail: Some(Param::Int),
        ..cond(TokenKind::Context, CondVerbKind::Context, 88, IDENT)
    },
    cond(
        TokenKind::NotCompleted,
        CondVerbKind::NotCompletedTask,
        91,
        &[Param::Task],
    ),
    cond(TokenKind::Alive, CondVerbKind::Alive, 92, IDENT),
    cond(TokenKind::Dead, CondVerbKind::Dead, 93, IDENT),
    cond(TokenKind::OnKill, CondVerbKind::OnKill, 118, IDENT),
    cond(TokenKind::OnDead, CondVerbKind::OnDead, 119, IDENT),
    CondVerbSig {
        tail: Some(Param::Ident),
        ..cond(TokenKind::OnUse, CondVerbKind::OnUse, 120, IDENT)
    },
    cond(TokenKind::OnTalk, CondVerbKind::OnTalk, 121, IDENT),
    cond(TokenKind::OnStartTurn, CondVerbKind::OnStartTurn, 122, NONE),
    cond(TokenKind::OnEndTurn, CondVerbKind::OnEndTurn, 123, NONE),
    CondVerbSig {
        tail: Some(Param::Ident),
        ..cond(
            TokenKind::OnLeaveLevel,
            CondVerbKind::OnLeaveLevel,
            124,
            IDENT,
        )
    },
];

const fn cond(
    token: TokenKind,
    kind: CondVerbKind,
    node: u16,
    params: &'static [Param],
) -> CondVerbSig {
    CondVerbSig {
        token,
        kind,
        node,
        params,
        tail: None,
        alt: None,
    }
}

/// The signature of one task verb — the 10-way dispatcher `sub_603F90` (base 157, span 33, which
/// is why `(` at 155 cannot open a task expression).
#[derive(Debug, Clone, Copy)]
pub struct TaskVerbSig {
    pub token: TokenKind,
    pub kind: TaskVerbKind,
    pub node: u16,
    /// How many identifiers the verb takes. No task verb takes a number.
    pub arity: usize,
}

/// Every task verb.
pub const TASK_VERBS: &[TaskVerbSig] = &[
    task(TokenKind::Bring, TaskVerbKind::Bring, 59, 2),
    task(TokenKind::Bring2, TaskVerbKind::Bring2, 60, 2),
    task(TokenKind::Kill, TaskVerbKind::Kill, 61, 1),
    task(TokenKind::Dead, TaskVerbKind::Dead, 62, 1),
    task(TokenKind::Stub, TaskVerbKind::Stub, 63, 0),
    task(TokenKind::Alive, TaskVerbKind::Alive, 65, 1),
    task(TokenKind::Talk, TaskVerbKind::Talk, 66, 1),
    task(TokenKind::Talk2, TaskVerbKind::Talk2, 67, 1),
    task(TokenKind::Eliminate, TaskVerbKind::Eliminate, 68, 2),
];

const fn task(token: TokenKind, kind: TaskVerbKind, node: u16, arity: usize) -> TaskVerbSig {
    TaskVerbSig {
        token,
        kind,
        node,
        arity,
    }
}

/// The action verb a token opens, if any.
#[must_use]
pub fn act_verb_sig(token: TokenKind) -> Option<&'static ActVerbSig> {
    ACT_VERBS.iter().find(|row| row.token == token)
}

/// The condition verb a token opens, if any.
#[must_use]
pub fn cond_verb_sig(token: TokenKind) -> Option<&'static CondVerbSig> {
    COND_VERBS.iter().find(|row| row.token == token)
}

/// The task verb a token opens, if any.
#[must_use]
pub fn task_verb_sig(token: TokenKind) -> Option<&'static TaskVerbSig> {
    TASK_VERBS.iter().find(|row| row.token == token)
}

/// Parse one CP1251 `.act` file.
///
/// Never fails: a malformed declaration lands in [`Script::skipped`], as the module doc argues.
#[must_use]
pub fn parse(bytes: &[u8]) -> Script {
    finish(lex(bytes))
}

/// Parse already-decoded `.act` source.
#[must_use]
pub fn parse_str(source: &str) -> Script {
    finish(lex_str(source))
}

fn finish(lexed: super::lex::Lexed) -> Script {
    let mut script = Parser::new(&lexed.tokens).script();
    for error in lexed.errors {
        script.skipped.push(Skipped {
            line: error.line,
            column: error.column,
            message: error.message,
            dropped_tokens: 0,
        });
    }
    script
        .skipped
        .sort_by_key(|note| (note.line, note.column, note.dropped_tokens));
    script
}

/// Where a rule gave up: the position of the offending token and what was wanted instead.
struct Fail {
    line: u32,
    column: u32,
    message: String,
}

struct Parser<'a> {
    tokens: &'a [Token],
    at: usize,
    skipped: Vec<Skipped>,
}

type Parsed<T> = Result<T, Fail>;

impl<'a> Parser<'a> {
    fn new(tokens: &'a [Token]) -> Self {
        Self {
            tokens,
            at: 0,
            skipped: Vec::new(),
        }
    }

    // ---- token stream -----------------------------------------------------

    fn here(&self) -> &Token {
        // the stream always ends with EOF, so the last token is a valid answer for any overrun
        self.tokens
            .get(self.at)
            .unwrap_or_else(|| self.tokens.last().expect("lex always emits EOF"))
    }

    fn la(&self) -> TokenKind {
        self.here().kind
    }

    fn advance(&mut self) -> Token {
        let token = self.here().clone();
        if self.at < self.tokens.len() {
            self.at += 1;
        }
        token
    }

    fn eat(&mut self, kind: TokenKind) -> bool {
        if self.la() == kind {
            self.advance();
            true
        } else {
            false
        }
    }

    fn fail<T>(&self, wanted: &str) -> Parsed<T> {
        let token = self.here();
        let found = if token.kind == TokenKind::Eof {
            "end of file".to_owned()
        } else {
            format!("`{}`", token.text)
        };
        Err(Fail {
            line: token.line,
            column: token.column,
            message: format!("expected {wanted}, found {found}"),
        })
    }

    fn expect(&mut self, kind: TokenKind, wanted: &str) -> Parsed<Token> {
        if self.la() == kind {
            Ok(self.advance())
        } else {
            self.fail(wanted)
        }
    }

    fn ident(&mut self) -> Parsed<String> {
        Ok(self.expect(TokenKind::Identifier, "a name")?.text)
    }

    /// `.` or `;` — one terminator with two spellings (`0x5FE828`..`0x5FE838`).
    fn terminator(&mut self) -> Parsed<()> {
        if self.la().is_terminator() {
            self.advance();
            Ok(())
        } else {
            self.fail("`;` or `.`")
        }
    }

    fn integer(&mut self) -> Parsed<i64> {
        let token = self.expect(TokenKind::Integer, "an integer")?;
        token.text.parse::<i64>().map_err(|_| Fail {
            line: token.line,
            column: token.column,
            message: format!("integer `{}` does not fit", token.text),
        })
    }

    // ---- script -----------------------------------------------------------

    /// `script = { declaration } EOF` ≙ `sub_6105E0`.
    fn script(mut self) -> Script {
        let mut decls = Vec::new();
        while self.la() != TokenKind::Eof {
            let start = self.at;
            match self.declaration() {
                Ok(decl) => decls.push(decl),
                Err(fail) => {
                    let dropped = self.recover();
                    self.skipped.push(Skipped {
                        line: fail.line,
                        column: fail.column,
                        message: fail.message,
                        dropped_tokens: dropped,
                    });
                }
            }
            if self.at == start {
                // no rule can loop forever on the same token
                self.advance();
            }
        }
        Script {
            decls,
            skipped: self.skipped,
        }
    }

    /// ANTLR's `consume(); consumeUntil(FOLLOW)` — see the module doc on why this is an
    /// approximation and what it approximates.
    fn recover(&mut self) -> usize {
        let start = self.at;
        let mut depth = 0usize;
        while self.la() != TokenKind::Eof {
            let kind = self.la();
            if kind == TokenKind::LBrace {
                depth += 1;
            } else if kind == TokenKind::RBrace {
                depth = depth.saturating_sub(1);
            } else if depth == 0 && kind.is_terminator() {
                self.advance();
                break;
            } else if depth == 0 && self.at > start && starts_declaration(kind) {
                break;
            }
            self.advance();
        }
        self.at - start
    }

    /// `declaration = counterDef | conditionDef | questDef | taskDef | triggerDef | actDef`,
    /// dispatched on `LA(1)` exactly as `sub_6105E0` does.
    fn declaration(&mut self) -> Parsed<Decl> {
        match self.la() {
            TokenKind::Counter => Ok(Decl::Counter(self.counter_def()?)),
            TokenKind::Condition => Ok(Decl::Condition(self.condition_def()?)),
            TokenKind::Quest => Ok(Decl::Quest(self.quest_def()?)),
            TokenKind::Task => Ok(Decl::Task(self.task_def()?)),
            TokenKind::Trigger | TokenKind::Strigger => Ok(Decl::Trigger(self.trigger_def()?)),
            TokenKind::Identifier => Ok(Decl::Act(self.act_def()?)),
            _ => self.fail("a declaration"),
        }
    }

    /// `counter [disabled] IDENT [= INTEGER] { (inc|dec) : condExpr term } term` ≙ `sub_604F30`.
    ///
    /// Not one shipped counter uses `disabled`, an initial value or an `inc`/`dec` clause; all 111
    /// of them are the bare `counter NAME;`.
    fn counter_def(&mut self) -> Parsed<CounterDef> {
        self.expect(TokenKind::Counter, "`counter`")?;
        let disabled = self.eat(TokenKind::Disabled);
        let name = self.ident()?;
        let initial = if self.eat(TokenKind::Equals) {
            Some(self.integer()?)
        } else {
            None
        };
        let mut clauses = Vec::new();
        while matches!(self.la(), TokenKind::Inc | TokenKind::Dec) {
            let increment = self.la() == TokenKind::Inc;
            self.advance();
            self.expect(TokenKind::Colon, "`:`")?;
            let condition = self.cond_expr()?;
            self.terminator()?;
            clauses.push(CounterClause {
                increment,
                condition,
            });
        }
        self.terminator()?;
        Ok(CounterDef {
            name,
            disabled,
            initial,
            clauses,
        })
    }

    /// `condition IDENT = condExpr term` ≙ `sub_6042C0`.
    fn condition_def(&mut self) -> Parsed<ConditionDef> {
        self.expect(TokenKind::Condition, "`condition`")?;
        let name = self.ident()?;
        self.expect(TokenKind::Equals, "`=`")?;
        let condition = self.cond_expr()?;
        self.terminator()?;
        Ok(ConditionDef { name, condition })
    }

    /// `task [IDENT] = taskExpr term` ≙ `sub_619AF0`. The name is optional in the grammar.
    fn task_def(&mut self) -> Parsed<TaskDef> {
        self.expect(TokenKind::Task, "`task`")?;
        let name = if self.la() == TokenKind::Identifier {
            Some(self.ident()?)
        } else {
            None
        };
        self.expect(TokenKind::Equals, "`=`")?;
        let task = self.task_expr(true)?;
        self.terminator()?;
        Ok(TaskDef { name, task })
    }

    /// `(trigger|strigger) IDENT = condExpr : actExpr term` ≙ `sub_61B200`.
    fn trigger_def(&mut self) -> Parsed<TriggerDef> {
        let saved = self.la() == TokenKind::Strigger;
        self.advance();
        let name = self.ident()?;
        self.expect(TokenKind::Equals, "`=`")?;
        let condition = self.cond_expr()?;
        self.expect(TokenKind::Colon, "`:`")?;
        let action = self.act_expr()?;
        self.terminator()?;
        Ok(TriggerDef {
            name,
            saved,
            condition,
            action,
        })
    }

    /// `IDENT = actExpr term` ≙ `sub_5FE5C0` — a named act.
    fn act_def(&mut self) -> Parsed<ActDef> {
        let name = self.ident()?;
        self.expect(TokenKind::Equals, "`=`")?;
        let action = self.act_expr()?;
        self.terminator()?;
        Ok(ActDef { name, action })
    }

    /// `quest IDENT [disabled] = { questField } term` ≙ `sub_611300`.
    ///
    /// The final `term` is why a shipped quest ends on a line holding nothing but `.`.
    fn quest_def(&mut self) -> Parsed<QuestDef> {
        self.expect(TokenKind::Quest, "`quest`")?;
        let name = self.ident()?;
        let disabled = self.eat(TokenKind::Disabled);
        self.expect(TokenKind::Equals, "`=`")?;
        let mut fields = Vec::new();
        while !self.la().is_terminator() {
            fields.push(self.quest_field()?);
        }
        self.terminator()?;
        Ok(QuestDef {
            name,
            disabled,
            fields,
        })
    }

    /// One quest field ≙ the 13-way dispatcher `sub_614470`. Every field carries its own
    /// terminator.
    fn quest_field(&mut self) -> Parsed<QuestField> {
        let field = match self.la() {
            TokenKind::Task | TokenKind::StartTask | TokenKind::EndTask => {
                let which = self.advance().kind;
                self.expect(TokenKind::Colon, "`:`")?;
                let task = self.task_expr(true)?;
                match which {
                    TokenKind::StartTask => QuestField::StartTask(task),
                    TokenKind::EndTask => QuestField::EndTask(task),
                    _ => QuestField::Task(task),
                }
            }
            TokenKind::Holder => {
                self.advance();
                self.expect(TokenKind::Colon, "`:`")?;
                QuestField::Holder(self.ident()?)
            }
            TokenKind::Remind => {
                self.advance();
                self.expect(TokenKind::Colon, "`:`")?;
                QuestField::Remind(self.cond_expr()?)
            }
            TokenKind::DependsOn => {
                self.advance();
                self.expect(TokenKind::Colon, "`:`")?;
                QuestField::DependsOn(self.cond_expr()?)
            }
            TokenKind::On => {
                self.advance();
                let hook = self.quest_hook()?;
                self.expect(TokenKind::Colon, "`:`")?;
                QuestField::On(hook, self.act_expr()?)
            }
            _ => return self.fail("a quest field"),
        };
        self.terminator()?;
        Ok(field)
    }

    /// The word after `on`. Both spellings of the two "on start" hooks are accepted; shipped data
    /// only ever uses the short ones (`complons` 51×, `failons` 15×).
    fn quest_hook(&mut self) -> Parsed<QuestHook> {
        let hook = match self.la() {
            TokenKind::Start => QuestHook::Start,
            TokenKind::Success => QuestHook::Success,
            TokenKind::Failure => QuestHook::Failure,
            TokenKind::Remind => QuestHook::Remind,
            TokenKind::PreSuccess => QuestHook::PreSuccess,
            TokenKind::CompletedOnStart | TokenKind::Complons => QuestHook::CompletedOnStart,
            TokenKind::FailedOnStart | TokenKind::Failons => QuestHook::FailedOnStart,
            _ => return self.fail("a quest handler name"),
        };
        self.advance();
        Ok(hook)
    }

    // ---- action expressions ------------------------------------------------

    /// `actExpr = actAnd [ "|" actExpr ]` ≙ `sub_60F270`: the OUTER rule, so `|` is the LOWER
    /// precedence, and it recurses into itself on the right, so `|` is RIGHT-associative.
    fn act_expr(&mut self) -> Parsed<ActExpr> {
        let left = self.act_and()?;
        if self.eat(TokenKind::Parallel) {
            let right = self.act_expr()?;
            return Ok(ActExpr::Parallel(Box::new(left), Box::new(right)));
        }
        Ok(left)
    }

    /// `actAnd = actPrim [ "&" actAnd ]` ≙ `sub_617CD0`: the INNER rule — `&` binds tighter.
    fn act_and(&mut self) -> Parsed<ActExpr> {
        let left = self.act_prim()?;
        if self.eat(TokenKind::Sequential) {
            let right = self.act_and()?;
            return Ok(ActExpr::Sequential(Box::new(left), Box::new(right)));
        }
        Ok(left)
    }

    /// `actPrim = "(" actExpr ")" | actVerb | actRef` ≙ `sub_60FC40`.
    fn act_prim(&mut self) -> Parsed<ActExpr> {
        if self.eat(TokenKind::LBrace) {
            let inner = self.act_expr()?;
            self.expect(TokenKind::RBrace, "`)`")?;
            return Ok(inner);
        }
        if let Some(sig) = act_verb_sig(self.la()) {
            return Ok(ActExpr::Verb(self.act_verb(sig)?));
        }
        if self.la() == TokenKind::Identifier {
            return Ok(ActExpr::Ref(self.act_ref()?));
        }
        self.fail("an action")
    }

    /// `actRef = IDENT [ "(" arg { "," arg } ")" ]` ≙ `sub_616A60` → `sub_608970`.
    fn act_ref(&mut self) -> Parsed<ActRef> {
        let name = self.ident()?;
        let mut args = Vec::new();
        if self.eat(TokenKind::LBrace) {
            if self.la() != TokenKind::RBrace {
                loop {
                    args.push(self.operand()?);
                    if !self.eat(TokenKind::Comma) {
                        break;
                    }
                }
            }
            self.expect(TokenKind::RBrace, "`)`")?;
        }
        Ok(ActRef { name, args })
    }

    fn act_verb(&mut self, sig: &ActVerbSig) -> Parsed<ActVerb> {
        self.advance();
        let args = self.arguments(sig.params, sig.tail, sig.dot_sep, &mut None)?;
        Ok(ActVerb {
            kind: sig.kind,
            args,
        })
    }

    // ---- condition expressions ---------------------------------------------

    /// `condExpr = condAnd [ "|" condExpr ]` ≙ `sub_60EEF0` — same shape as [`Self::act_expr`],
    /// different meaning: this is boolean `or`, not "run both at once".
    fn cond_expr(&mut self) -> Parsed<CondExpr> {
        let left = self.cond_and()?;
        if self.eat(TokenKind::Parallel) {
            let right = self.cond_expr()?;
            return Ok(CondExpr::Or(Box::new(left), Box::new(right)));
        }
        Ok(left)
    }

    /// `condAnd = condPrim [ "&" condAnd ]` ≙ `sub_6008C0`.
    fn cond_and(&mut self) -> Parsed<CondExpr> {
        let left = self.cond_prim()?;
        if self.eat(TokenKind::Sequential) {
            let right = self.cond_and()?;
            return Ok(CondExpr::And(Box::new(left), Box::new(right)));
        }
        Ok(left)
    }

    /// `condPrim = "(" condExpr ")" | condVerb | counterTest` ≙ `sub_60FF70`.
    fn cond_prim(&mut self) -> Parsed<CondExpr> {
        if self.eat(TokenKind::LBrace) {
            let inner = self.cond_expr()?;
            self.expect(TokenKind::RBrace, "`)`")?;
            return Ok(inner);
        }
        if let Some(sig) = cond_verb_sig(self.la()) {
            return Ok(CondExpr::Verb(self.cond_verb(sig)?));
        }
        if matches!(self.la(), TokenKind::Identifier | TokenKind::Integer) {
            let left = self.operand()?;
            let compare = match rel_op(self.la()) {
                Some(op) => {
                    self.advance();
                    Some((op, self.operand()?))
                }
                None => None,
            };
            return Ok(CondExpr::Test { left, compare });
        }
        self.fail("a condition")
    }

    fn cond_verb(&mut self, sig: &CondVerbSig) -> Parsed<CondVerb> {
        self.advance();
        let mut alt = sig.alt;
        let mut took_alt = None;
        let args = self.arguments(sig.params, sig.tail, false, &mut took_alt)?;
        if took_alt.is_none() {
            alt = None;
        }
        Ok(CondVerb {
            kind: alt.map_or(sig.kind, |(kind, _)| kind),
            args,
        })
    }

    // ---- task expressions ---------------------------------------------------

    /// `taskExpr = taskPrim { taskPrim }` ≙ `sub_61AFF0`.
    ///
    /// ⚠️ No separator, no operators, no parentheses. `allow_ref` is off inside
    /// `completed(...)`/`failed(...)`, where a bare identifier means the QUEST form instead.
    fn task_expr(&mut self, allow_ref: bool) -> Parsed<TaskExpr> {
        let mut parts = Vec::new();
        loop {
            if let Some(sig) = task_verb_sig(self.la()) {
                parts.push(TaskPrim::Verb(self.task_verb(sig)?));
            } else if allow_ref && self.la() == TokenKind::Identifier {
                parts.push(TaskPrim::Ref(self.ident()?));
            } else {
                break;
            }
        }
        if parts.is_empty() {
            return self.fail("a task");
        }
        Ok(TaskExpr { parts })
    }

    fn task_verb(&mut self, sig: &TaskVerbSig) -> Parsed<TaskVerb> {
        self.advance();
        let mut args = Vec::with_capacity(sig.arity);
        if sig.arity > 0 {
            self.expect(TokenKind::LBrace, "`(`")?;
            for index in 0..sig.arity {
                if index > 0 {
                    self.expect(TokenKind::Comma, "`,`")?;
                }
                args.push(self.ident()?);
            }
            self.expect(TokenKind::RBrace, "`)`")?;
        }
        Ok(TaskVerb {
            kind: sig.kind,
            args,
        })
    }

    // ---- shared argument machinery -------------------------------------------

    /// `"(" p { sep p } [ sep tail ] ")"`, or nothing at all when the verb has no parameters.
    ///
    /// `took_alt` reports back that a [`Param::QuestOrTask`] slot took its task-expression branch,
    /// which is what tells `completed`/`failed` apart from `completed`/`failed` on a task.
    fn arguments(
        &mut self,
        params: &[Param],
        tail: Option<Param>,
        dot_sep: bool,
        took_alt: &mut Option<()>,
    ) -> Parsed<Vec<Arg>> {
        if params.is_empty() && tail.is_none() {
            return Ok(Vec::new());
        }
        self.expect(TokenKind::LBrace, "`(`")?;
        let mut args = Vec::with_capacity(params.len() + usize::from(tail.is_some()));
        for (index, param) in params.iter().enumerate() {
            if index > 0 {
                self.separator(dot_sep)?;
            }
            args.push(self.param(*param, took_alt)?);
        }
        if let Some(tail) = tail {
            if self.at_separator(dot_sep) {
                self.advance();
                args.push(self.param(tail, took_alt)?);
            }
        }
        self.expect(TokenKind::RBrace, "`)`")?;
        Ok(args)
    }

    fn at_separator(&self, dot_sep: bool) -> bool {
        self.la() == TokenKind::Comma || (dot_sep && self.la() == TokenKind::Dot)
    }

    fn separator(&mut self, dot_sep: bool) -> Parsed<()> {
        if self.at_separator(dot_sep) {
            self.advance();
            Ok(())
        } else {
            self.fail("`,`")
        }
    }

    fn param(&mut self, param: Param, took_alt: &mut Option<()>) -> Parsed<Arg> {
        match param {
            Param::Ident => Ok(Arg::Ident(self.ident()?)),
            Param::Int => Ok(Arg::Int(self.integer()?)),
            Param::Number => self.number(),
            Param::IdentOrNumber => {
                if self.la() == TokenKind::Identifier {
                    Ok(Arg::Ident(self.ident()?))
                } else {
                    self.number()
                }
            }
            Param::IdentOrString => match self.la() {
                TokenKind::Identifier => Ok(Arg::Ident(self.ident()?)),
                TokenKind::String => Ok(Arg::Str(self.advance().text)),
                _ => self.fail("a name or a string"),
            },
            Param::Act => Ok(Arg::Act(Box::new(self.act_expr()?))),
            Param::Msg => self.quest_msg(),
            Param::Task => Ok(Arg::Task(self.task_expr(true)?)),
            Param::QuestOrTask => {
                if self.la() == TokenKind::Identifier {
                    Ok(Arg::Ident(self.ident()?))
                } else {
                    *took_alt = Some(());
                    Ok(Arg::Task(self.task_expr(false)?))
                }
            }
        }
    }

    /// `INTEGER | FLOATTYPE` ≙ `sub_609B20`.
    fn number(&mut self) -> Parsed<Arg> {
        match self.la() {
            TokenKind::Integer => Ok(Arg::Int(self.integer()?)),
            TokenKind::FloatType => {
                let token = self.advance();
                token.text.parse::<f64>().map(Arg::Float).map_err(|_| Fail {
                    line: token.line,
                    column: token.column,
                    message: format!("number `{}` does not parse", token.text),
                })
            }
            _ => self.fail("a number"),
        }
    }

    /// The second argument of `qsend` ≙ `sub_6124A0`.
    fn quest_msg(&mut self) -> Parsed<Arg> {
        let message = match self.la() {
            TokenKind::QuestTaskCompleted => QuestMsg::TaskCompleted,
            TokenKind::QuestTaskFailed => QuestMsg::TaskFailed,
            TokenKind::QuestStartTaskCompleted => QuestMsg::StartTaskCompleted,
            TokenKind::QuestStartTaskFailed => QuestMsg::StartTaskFailed,
            TokenKind::QuestEndTaskCompleted => QuestMsg::EndTaskCompleted,
            TokenKind::QuestEndTaskFailed => QuestMsg::EndTaskFailed,
            _ => return self.fail("a qsend message"),
        };
        self.advance();
        Ok(Arg::QuestMsg(message))
    }

    fn operand(&mut self) -> Parsed<Operand> {
        match self.la() {
            TokenKind::Identifier => Ok(Operand::Ident(self.advance().text)),
            TokenKind::Integer => Ok(Operand::Int(self.integer()?)),
            _ => self.fail("a name or an integer"),
        }
    }
}

/// The six comparison operators. ⚠️ Equality is the single `=`, token 127.
fn rel_op(kind: TokenKind) -> Option<RelOp> {
    Some(match kind {
        TokenKind::Greater => RelOp::Greater,
        TokenKind::Less => RelOp::Less,
        TokenKind::Equals => RelOp::Equal,
        TokenKind::LessEqual => RelOp::LessEqual,
        TokenKind::GreaterEqual => RelOp::GreaterEqual,
        TokenKind::NotEqual => RelOp::NotEqual,
        _ => return None,
    })
}

/// Tokens that can only be the first token of a top-level declaration — the stopping set of
/// [`Parser::recover`]. `IDENTIFIER` is deliberately NOT here: it starts a named act, but it also
/// occurs everywhere inside every expression, and stopping on it would abandon recovery instantly.
fn starts_declaration(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Counter
            | TokenKind::Condition
            | TokenKind::Quest
            | TokenKind::Task
            | TokenKind::Trigger
            | TokenKind::Strigger
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::pol::ast::DeclKind;

    fn one(source: &str) -> Decl {
        let script = parse_str(source);
        assert!(
            script.skipped.is_empty(),
            "{source:?} should parse: {:?}",
            script.skipped
        );
        assert_eq!(script.decls.len(), 1, "{source:?}");
        script.decls.into_iter().next().expect("one declaration")
    }

    fn act_of(source: &str) -> ActExpr {
        match one(source) {
            Decl::Act(def) => def.action,
            other => panic!("expected a named act, got {other:?}"),
        }
    }

    fn cond_of(source: &str) -> CondExpr {
        match one(source) {
            Decl::Trigger(def) => def.condition,
            other => panic!("expected a trigger, got {other:?}"),
        }
    }

    fn named(name: &str) -> ActExpr {
        ActExpr::Ref(ActRef {
            name: name.to_owned(),
            args: Vec::new(),
        })
    }

    fn test(name: &str) -> CondExpr {
        CondExpr::Test {
            left: Operand::Ident(name.to_owned()),
            compare: None,
        }
    }

    #[test]
    fn every_verb_table_row_is_reachable_and_unique() {
        for table in [
            ACT_VERBS
                .iter()
                .map(|row| row.token)
                .collect::<Vec<TokenKind>>(),
            COND_VERBS.iter().map(|row| row.token).collect(),
            TASK_VERBS.iter().map(|row| row.token).collect(),
        ] {
            let mut sorted = table.clone();
            sorted.sort_unstable();
            let before = sorted.len();
            sorted.dedup();
            assert_eq!(sorted.len(), before, "a token opens two rows of one table");
        }
        // no act verb may declare more than one optional tail's worth of arguments
        for row in ACT_VERBS {
            assert!(
                row.params.len() <= 3,
                "{:?} has too many parameters",
                row.kind
            );
        }
    }

    // ---- the precedence tests: the whole point of this file -----------------

    #[test]
    fn ampersand_binds_tighter_than_pipe_in_an_action() {
        // `a & b | c & d` == `(a & b) | (c & d)`. Flip the precedence and this becomes
        // `a & ((b | c) & d)` -- a DIFFERENT TREE that still parses every shipped file.
        assert_eq!(
            act_of("x = a & b | c & d;"),
            ActExpr::Parallel(
                Box::new(ActExpr::Sequential(
                    Box::new(named("a")),
                    Box::new(named("b"))
                )),
                Box::new(ActExpr::Sequential(
                    Box::new(named("c")),
                    Box::new(named("d"))
                )),
            )
        );
    }

    #[test]
    fn ampersand_binds_tighter_than_pipe_in_a_condition() {
        assert_eq!(
            cond_of("trigger t = a & b | c & d : x;"),
            CondExpr::Or(
                Box::new(CondExpr::And(Box::new(test("a")), Box::new(test("b")))),
                Box::new(CondExpr::And(Box::new(test("c")), Box::new(test("d")))),
            )
        );
    }

    #[test]
    fn both_operators_are_right_associative() {
        assert_eq!(
            act_of("x = a & b & c;"),
            ActExpr::Sequential(
                Box::new(named("a")),
                Box::new(ActExpr::Sequential(
                    Box::new(named("b")),
                    Box::new(named("c"))
                )),
            )
        );
        assert_eq!(
            act_of("x = a | b | c;"),
            ActExpr::Parallel(
                Box::new(named("a")),
                Box::new(ActExpr::Parallel(
                    Box::new(named("b")),
                    Box::new(named("c"))
                )),
            )
        );
    }

    #[test]
    fn parentheses_override_the_precedence() {
        assert_eq!(
            act_of("x = (a | b) & c;"),
            ActExpr::Sequential(
                Box::new(ActExpr::Parallel(
                    Box::new(named("a")),
                    Box::new(named("b"))
                )),
                Box::new(named("c")),
            )
        );
    }

    #[test]
    fn the_two_operators_produce_different_types_on_the_two_sides_of_the_colon() {
        // the same two characters, parsed by the same parser, must not land in the same enum
        let Decl::Trigger(def) = one("trigger t = a & b : c & d;") else {
            panic!("expected a trigger")
        };
        assert!(matches!(def.condition, CondExpr::And(..)));
        assert!(matches!(def.action, ActExpr::Sequential(..)));
    }

    // ---- terminators ---------------------------------------------------------

    #[test]
    fn a_dot_and_a_semicolon_are_the_same_terminator_everywhere() {
        let with_dots = parse_str(
            "counter c. trigger t = c > 1 : say(a,b). quest q = task : stub. holder : bob. .",
        );
        let with_semis = parse_str(
            "counter c; trigger t = c > 1 : say(a,b); quest q = task : stub; holder : bob; ;",
        );
        assert!(with_dots.skipped.is_empty(), "{:?}", with_dots.skipped);
        assert_eq!(with_dots, with_semis);
        assert_eq!(with_dots.decls.len(), 3);
    }

    // ---- the two properties recon found by checking the grammar on data -------

    #[test]
    fn kill_takes_one_argument_as_a_task_and_two_as_an_action() {
        let Decl::Quest(quest) = one("quest q = task : kill(mercenaries); .") else {
            panic!("expected a quest")
        };
        assert_eq!(
            quest.fields,
            [QuestField::Task(TaskExpr {
                parts: vec![TaskPrim::Verb(TaskVerb {
                    kind: TaskVerbKind::Kill,
                    args: vec!["mercenaries".to_owned()],
                })],
            })]
        );

        let ActExpr::Verb(verb) = act_of("x = kill(shooter,target);") else {
            panic!("expected a verb")
        };
        assert_eq!(verb.kind, ActVerbKind::Kill);
        assert_eq!(verb.args.len(), 2);

        // ...and the wrong arity in the wrong place is a dropped declaration, not a panic
        assert_eq!(parse_str("x = kill(one);").skipped.len(), 1);
    }

    #[test]
    fn a_task_expression_is_a_list_with_no_separator_and_no_parentheses() {
        let Decl::Quest(quest) = one("quest q = task : dead(andre) dead(max) dead(rocky); .")
        else {
            panic!("expected a quest")
        };
        let QuestField::Task(task) = &quest.fields[0] else {
            panic!("expected a task field")
        };
        assert_eq!(task.parts.len(), 3);
        // `(` is token 155 and the task dispatcher accepts 157..=190, so this cannot parse
        let parenthesised = parse_str("quest q = task : (dead(a) dead(b)); .");
        assert!(parenthesised.decls.is_empty());
        assert!(!parenthesised.skipped.is_empty());
    }

    // ---- lexical odds and ends ------------------------------------------------

    #[test]
    fn a_negative_integer_literal_is_one_token() {
        let ActExpr::Verb(verb) = act_of("x = exp(-500);") else {
            panic!("expected a verb")
        };
        assert_eq!(verb.kind, ActVerbKind::Exp);
        assert_eq!(verb.int(0), Some(-500));
    }

    #[test]
    fn say_inc_and_dec_accept_a_dot_between_their_arguments() {
        let ActExpr::Verb(dotted) = act_of("x = say(tom.hello);") else {
            panic!("expected a verb")
        };
        let ActExpr::Verb(comma) = act_of("x = say(tom,hello);") else {
            panic!("expected a verb")
        };
        assert_eq!(dotted, comma);
        // ...and no other verb does
        let dotted_give = parse_str("x = give(a.b);");
        assert!(dotted_give.decls.is_empty());
        assert!(!dotted_give.skipped.is_empty());
    }

    #[test]
    fn an_optional_tail_may_be_present_or_absent() {
        let ActExpr::Verb(short) = act_of("x = give(lucy);") else {
            panic!("expected a verb")
        };
        assert_eq!(short.args.len(), 1);
        let ActExpr::Verb(long) = act_of("x = give(lucy,tom);") else {
            panic!("expected a verb")
        };
        assert_eq!(long.args.len(), 2);
        let Decl::Trigger(def) = one("trigger t = context(h_house,0) : x;") else {
            panic!("expected a trigger")
        };
        let CondExpr::Verb(verb) = &def.condition else {
            panic!("expected a verb")
        };
        assert_eq!(verb.kind, CondVerbKind::Context);
        assert_eq!(verb.int(1), Some(0));
    }

    #[test]
    fn completed_tells_a_quest_name_from_a_task_expression() {
        let CondExpr::Verb(quest) = cond_of("trigger t = completed(quest_x) : a;") else {
            panic!("expected a verb")
        };
        assert_eq!(quest.kind, CondVerbKind::CompletedQuest);
        assert_eq!(quest.ident(0), Some("quest_x"));

        let CondExpr::Verb(task) = cond_of("trigger t = completed(eliminate(f,lvl)) : a;") else {
            panic!("expected a verb")
        };
        assert_eq!(task.kind, CondVerbKind::CompletedTask);
        assert!(matches!(task.args[0], Arg::Task(_)));
    }

    #[test]
    fn bare_verbs_take_no_parentheses() {
        assert_eq!(
            act_of("x = wingame;"),
            ActExpr::Verb(ActVerb {
                kind: ActVerbKind::WinGame,
                args: Vec::new(),
            })
        );
        assert!(matches!(
            cond_of("trigger t = on_start_turn : x;"),
            CondExpr::Verb(CondVerb {
                kind: CondVerbKind::OnStartTurn,
                ..
            })
        ));
    }

    #[test]
    fn a_quest_holds_every_one_of_its_seven_handlers() {
        let Decl::Quest(quest) = one("quest q =
                 depends_on : passed(p);
                 task : talk(a);
                 start_task : talk(b);
                 end_task : talk(c);
                 remind : nturns > 5;
                 holder : tom;
                 on start : a;
                 on success : b;
                 on failure : c;
                 on remind : d;
                 on pre_success : e;
                 on complons : f;
                 on failons : g;
             .")
        else {
            panic!("expected a quest")
        };
        let hooks: Vec<QuestHook> = quest
            .fields
            .iter()
            .filter_map(|field| match field {
                QuestField::On(hook, _) => Some(*hook),
                _ => None,
            })
            .collect();
        assert_eq!(
            hooks,
            [
                QuestHook::Start,
                QuestHook::Success,
                QuestHook::Failure,
                QuestHook::Remind,
                QuestHook::PreSuccess,
                QuestHook::CompletedOnStart,
                QuestHook::FailedOnStart,
            ]
        );
        assert_eq!(quest.fields.len(), 13);
    }

    #[test]
    fn the_long_and_short_spellings_of_the_on_start_hooks_agree() {
        let short = one("quest q = on complons : a; on failons : b; .");
        let long = one("quest q = on completed_on_start : a; on failed_on_start : b; .");
        assert_eq!(short, long);
    }

    // ---- error recovery --------------------------------------------------------

    #[test]
    fn a_broken_declaration_is_dropped_and_the_next_one_still_parses() {
        let script = parse_str("counter good; trigger broken = : nothing; counter also_good;");
        assert_eq!(script.decls.len(), 2);
        assert_eq!(
            script.decls.iter().map(Decl::name).collect::<Vec<_>>(),
            [Some("good"), Some("also_good")]
        );
        assert_eq!(script.skipped.len(), 1);
        assert_eq!(script.skipped[0].line, 1);
        assert!(script.skipped[0].dropped_tokens > 0);
    }

    #[test]
    fn a_file_that_is_one_big_comment_parses_to_nothing_at_all() {
        let script = parse_str("/*\ncounter x;\ntrigger t = a : b;\n*/");
        assert!(script.is_empty());
        assert_eq!(script.count(DeclKind::Counter), 0);
    }

    #[test]
    fn declaration_kinds_are_counted_separately_for_trigger_and_strigger() {
        let script = parse_str(
            "counter c; trigger t = c : a; strigger s = c : a; quest q = holder : bob; . act = a;",
        );
        assert!(script.skipped.is_empty(), "{:?}", script.skipped);
        assert_eq!(script.count(DeclKind::Counter), 1);
        assert_eq!(script.count(DeclKind::Trigger), 1);
        assert_eq!(script.count(DeclKind::Strigger), 1);
        assert_eq!(script.count(DeclKind::Quest), 1);
        assert_eq!(script.count(DeclKind::Act), 1);
    }
}
