//! `ThingScriptParser` — the tiny language that describes a pile of items.
//!
//! It appears in three places, always with the same syntax: the `content` column of
//! `item_sets.txt`, the `storage=` property of a `.mllev` container, and the `database=` property
//! of a readable terminal. A script is a whitespace-separated sequence of calls:
//!
//! ```text
//! medikit(advanced_medikit, 500) grenade(handy_grenade)
//! weapon(wolf2, bursting_cannon_shell, 10000)
//! armor(nohomoto_mark4, brain_accelarator, vision_amplifier, strength_amplifier)
//! info(human, loris) info(vehicle, patrol_drone)
//! ```
//!
//! The lexer is reconstructed from `sub_5385D0` (its throw names the class:
//! `LexerError_ThingScriptParser`), which maps each word to a token number:
//!
//! | 0 `key` | 1 `money` | 2 `implant` | 3 `camera` | 4 `shield` | 5 `weapon` | 6 `ammo` |
//! | 7 `armor` | 8 `scanner` | 9 `grenade` | 10 `medikit` | 11 `info` | 12 `human` |
//! | 13 `trader` | 14 `vehicle` | 15 `organization` | 16 `(` | 17 `)` | 18 `,` | 19 number |
//! | 20 any other identifier | 21 end of input |
//!
//! (Token 0's string sits at VA `0x692494`, which Hex-Rays prints as `unk_692494`; reading the PE
//! at that address gives `key`.)
//!
//! **`equip` is NOT a keyword.** `item_sets.txt` uses it once — `set_knee_left` reads
//! `equip(medic_toolkit)` — and the original's lexer classifies `equip` as a plain identifier
//! (token 20), so the parser fails there and the failure lands in `itemsets.log` (`sub_5C4A50`
//! logs `item_sets.xls: line = … pos = …`). This port reproduces that: [`ThingScript::parse`]
//! returns an error for that record instead of inventing an `equip` item, and the caller records
//! the diagnostic the same way the original does.

use serde::{Deserialize, Serialize};

use std::error::Error;
use std::fmt;

/// One item, or one encyclopedia record, produced by a script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThingSpec {
    /// `key(name)` — a door key or pass.
    Key(String),
    /// `money(amount)`, or bare `money()` — `sub_53D8F0` treats the number as optional.
    Money(Option<i32>),
    /// `implant(name)`.
    Implant(String),
    /// `camera(name)`.
    Camera(String),
    /// `shield(name)`.
    Shield(String),
    /// `weapon(name)`, `weapon(name, ammo)` or `weapon(name, ammo, rounds)`.
    Weapon {
        name: String,
        ammo: Option<String>,
        rounds: Option<i32>,
    },
    /// `ammo(name)` or `ammo(name, count)`.
    Ammo { name: String, count: Option<i32> },
    /// `armor(name)` — ONE argument. `sub_53CC00` (the rule the dispatcher calls for token 7)
    /// reads `'(' IDENT ')'` and nothing else, so the shipped `set_body`, which writes
    /// `armor(nohomoto_mark4, brain_accelarator, vision_amplifier, strength_amplifier)`, is a
    /// parse error in the original too.
    Armor(String),
    /// `scanner(name)`.
    Scanner(String),
    /// `grenade(name)`.
    Grenade(String),
    /// `medikit(name)` or `medikit(name, charge)`.
    Medikit { name: String, charge: Option<i32> },
    /// `info(category, key)` — an encyclopedia entry, not a carried item.
    Info { category: InfoCategory, key: String },
}

/// An `info(…)` category.
///
/// `sub_53D3F0` accepts FOURTEEN of the sixteen keywords here — every one except `money` and
/// `info` itself — so an encyclopedia entry can be filed under an item kind as readily as under
/// `human`. The shipped `database_06`/`database_13` use `info(weapon, …)`, which is why this is
/// not the four-value enum the `human`/`vehicle`/`organization`/`trader` majority suggests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InfoCategory {
    Key,
    Implant,
    Camera,
    Shield,
    Weapon,
    Ammo,
    Armor,
    Scanner,
    Grenade,
    Medikit,
    Human,
    Trader,
    Vehicle,
    Organization,
}

/// A parsed script, in source order.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ThingScript {
    pub items: Vec<ThingSpec>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThingScriptError {
    /// Byte offset into the script where the parser gave up — the original logs a `pos` too.
    pub position: usize,
    pub kind: ThingScriptErrorKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThingScriptErrorKind {
    /// A word that is not one of the 16 keywords stood where an item kind was expected.
    /// `equip` is the shipped instance.
    NotAnItemKind {
        word: String,
    },
    Expected {
        what: &'static str,
        found: String,
    },
    /// `money(x)` needs a number, everything else needs a name.
    ExpectedNumber {
        found: String,
    },
    ExpectedName {
        found: String,
    },
    /// More arguments than the call takes.
    TooManyArguments {
        kind: &'static str,
    },
}

impl fmt::Display for ThingScriptError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "pos {}: ", self.position)?;
        match &self.kind {
            ThingScriptErrorKind::NotAnItemKind { word } => {
                write!(formatter, "{word:?} is not an item kind")
            }
            ThingScriptErrorKind::Expected { what, found } => {
                write!(formatter, "expected {what}, found {found:?}")
            }
            ThingScriptErrorKind::ExpectedNumber { found } => {
                write!(formatter, "expected a number, found {found:?}")
            }
            ThingScriptErrorKind::ExpectedName { found } => {
                write!(formatter, "expected a name, found {found:?}")
            }
            ThingScriptErrorKind::TooManyArguments { kind } => {
                write!(formatter, "too many arguments for {kind}")
            }
        }
    }
}

impl Error for ThingScriptError {}

/// One lexeme, mirroring `sub_5385D0`'s token numbers.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    Keyword(&'static str),
    /// Any other identifier: an item's `sys_name`, or `equip`.
    Identifier(String),
    Number(i32),
    Open,
    Close,
    Comma,
    End,
}

impl Token {
    fn describe(&self) -> String {
        match self {
            Token::Keyword(word) => (*word).to_owned(),
            Token::Identifier(word) => word.clone(),
            Token::Number(value) => value.to_string(),
            Token::Open => "(".to_owned(),
            Token::Close => ")".to_owned(),
            Token::Comma => ",".to_owned(),
            Token::End => "end of script".to_owned(),
        }
    }
}

/// The 16 words the original's lexer recognises, in its own token order.
const KEYWORDS: [&str; 16] = [
    "key",
    "money",
    "implant",
    "camera",
    "shield",
    "weapon",
    "ammo",
    "armor",
    "scanner",
    "grenade",
    "medikit",
    "info",
    "human",
    "trader",
    "vehicle",
    "organization",
];

impl ThingScript {
    /// Parse a whole script. An error stops the script — the original logs and moves to the next
    /// record rather than aborting the load, and callers here do the same.
    pub fn parse(text: &str) -> Result<Self, ThingScriptError> {
        // `sub_53C890` lower-cases the whole script into its stringstream before lexing, so
        // `Weapon(Wolf2)` and `weapon(wolf2)` are the same script.
        let lowered = text.to_ascii_lowercase();
        let mut lexer = Lexer::new(&lowered);
        let mut items = Vec::new();
        loop {
            let position = lexer.position;
            match lexer.next_token() {
                Token::End => break,
                Token::Keyword(kind) => items.push(parse_call(&mut lexer, kind, position)?),
                other => {
                    return Err(ThingScriptError {
                        position,
                        kind: match other {
                            Token::Identifier(word) => ThingScriptErrorKind::NotAnItemKind { word },
                            found => ThingScriptErrorKind::Expected {
                                what: "an item kind",
                                found: found.describe(),
                            },
                        },
                    })
                }
            }
        }
        Ok(ThingScript { items })
    }

    /// Every `sys_name` the script refers to, for cross-checking against the item tables.
    /// Encyclopedia keys from `info(…)` are NOT items and are excluded.
    #[must_use]
    pub fn referenced_names(&self) -> Vec<&str> {
        let mut names = Vec::new();
        for item in &self.items {
            match item {
                ThingSpec::Key(name)
                | ThingSpec::Implant(name)
                | ThingSpec::Camera(name)
                | ThingSpec::Shield(name)
                | ThingSpec::Scanner(name)
                | ThingSpec::Grenade(name) => names.push(name.as_str()),
                ThingSpec::Weapon { name, ammo, .. } => {
                    names.push(name.as_str());
                    names.extend(ammo.as_deref());
                }
                ThingSpec::Ammo { name, .. } | ThingSpec::Medikit { name, .. } => {
                    names.push(name.as_str())
                }
                ThingSpec::Armor(name) => names.push(name.as_str()),
                ThingSpec::Money(_) | ThingSpec::Info { .. } => {}
            }
        }
        names
    }
}

fn parse_call(
    lexer: &mut Lexer<'_>,
    kind: &'static str,
    position: usize,
) -> Result<ThingSpec, ThingScriptError> {
    lexer.expect(Token::Open, "(")?;
    let item = match kind {
        "money" => ThingSpec::Money(lexer.optional_leading_number()?),
        "key" => ThingSpec::Key(lexer.name()?),
        "implant" => ThingSpec::Implant(lexer.name()?),
        "camera" => ThingSpec::Camera(lexer.name()?),
        "shield" => ThingSpec::Shield(lexer.name()?),
        "scanner" => ThingSpec::Scanner(lexer.name()?),
        "grenade" => ThingSpec::Grenade(lexer.name()?),
        "weapon" => {
            let name = lexer.name()?;
            let ammo = lexer.optional_name()?;
            let rounds = lexer.optional_number()?;
            ThingSpec::Weapon { name, ammo, rounds }
        }
        "ammo" => {
            let name = lexer.name()?;
            let count = lexer.optional_number()?;
            ThingSpec::Ammo { name, count }
        }
        "medikit" => {
            let name = lexer.name()?;
            let charge = lexer.optional_number()?;
            ThingSpec::Medikit { name, charge }
        }
        "armor" => ThingSpec::Armor(lexer.name()?),
        "info" => {
            let category_at = lexer.position;
            let category = match lexer.next_token() {
                Token::Keyword("key") => InfoCategory::Key,
                Token::Keyword("implant") => InfoCategory::Implant,
                Token::Keyword("camera") => InfoCategory::Camera,
                Token::Keyword("shield") => InfoCategory::Shield,
                Token::Keyword("weapon") => InfoCategory::Weapon,
                Token::Keyword("ammo") => InfoCategory::Ammo,
                Token::Keyword("armor") => InfoCategory::Armor,
                Token::Keyword("scanner") => InfoCategory::Scanner,
                Token::Keyword("grenade") => InfoCategory::Grenade,
                Token::Keyword("medikit") => InfoCategory::Medikit,
                Token::Keyword("human") => InfoCategory::Human,
                Token::Keyword("trader") => InfoCategory::Trader,
                Token::Keyword("vehicle") => InfoCategory::Vehicle,
                Token::Keyword("organization") => InfoCategory::Organization,
                found => {
                    return Err(ThingScriptError {
                        position: category_at,
                        kind: ThingScriptErrorKind::Expected {
                            what: "an info category",
                            found: found.describe(),
                        },
                    })
                }
            };
            lexer.expect(Token::Comma, ",")?;
            ThingSpec::Info {
                category,
                key: lexer.bare_name()?,
            }
        }
        // Every keyword is handled above; a new one would be a code change, not data.
        other => {
            return Err(ThingScriptError {
                position,
                kind: ThingScriptErrorKind::NotAnItemKind {
                    word: other.to_owned(),
                },
            })
        }
    };
    lexer.expect_close(kind)?;
    Ok(item)
}

struct Lexer<'a> {
    text: &'a [u8],
    position: usize,
}

impl<'a> Lexer<'a> {
    fn new(text: &'a str) -> Self {
        Lexer {
            text: text.as_bytes(),
            position: 0,
        }
    }

    fn next_token(&mut self) -> Token {
        while self
            .text
            .get(self.position)
            .is_some_and(u8::is_ascii_whitespace)
        {
            self.position += 1;
        }
        let Some(&byte) = self.text.get(self.position) else {
            return Token::End;
        };
        match byte {
            b'(' => {
                self.position += 1;
                Token::Open
            }
            b')' => {
                self.position += 1;
                Token::Close
            }
            b',' => {
                self.position += 1;
                Token::Comma
            }
            b'0'..=b'9' | b'-' => {
                let start = self.position;
                self.position += 1;
                while self.text.get(self.position).is_some_and(u8::is_ascii_digit) {
                    self.position += 1;
                }
                let digits = String::from_utf8_lossy(&self.text[start..self.position]);
                Token::Number(digits.parse().unwrap_or(0))
            }
            _ => {
                let start = self.position;
                while self
                    .text
                    .get(self.position)
                    .is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
                {
                    self.position += 1;
                }
                if start == self.position {
                    // Anything else is a stray character; consume it so parsing terminates.
                    self.position += 1;
                    return Token::Identifier(
                        String::from_utf8_lossy(&self.text[start..self.position]).into_owned(),
                    );
                }
                let word = String::from_utf8_lossy(&self.text[start..self.position]).into_owned();
                match KEYWORDS.iter().find(|keyword| **keyword == word) {
                    Some(keyword) => Token::Keyword(keyword),
                    None => Token::Identifier(word),
                }
            }
        }
    }

    fn peek_token(&mut self) -> Token {
        let saved = self.position;
        let token = self.next_token();
        self.position = saved;
        token
    }

    fn expect(&mut self, expected: Token, what: &'static str) -> Result<(), ThingScriptError> {
        let position = self.position;
        let found = self.next_token();
        if found == expected {
            Ok(())
        } else {
            Err(ThingScriptError {
                position,
                kind: ThingScriptErrorKind::Expected {
                    what,
                    found: found.describe(),
                },
            })
        }
    }

    /// Closing paren, with a kind-specific message when extra arguments follow.
    fn expect_close(&mut self, kind: &'static str) -> Result<(), ThingScriptError> {
        let position = self.position;
        match self.next_token() {
            Token::Close => Ok(()),
            Token::Comma => Err(ThingScriptError {
                position,
                kind: ThingScriptErrorKind::TooManyArguments { kind },
            }),
            found => Err(ThingScriptError {
                position,
                kind: ThingScriptErrorKind::Expected {
                    what: ")",
                    found: found.describe(),
                },
            }),
        }
    }

    /// A `sys_name` argument. Every rule demands token 20 here — a plain identifier — so an item
    /// literally named `shield` could not be referenced, and a keyword in this position is an
    /// error rather than a name.
    fn name(&mut self) -> Result<String, ThingScriptError> {
        let position = self.position;
        match self.next_token() {
            Token::Identifier(word) => Ok(word),
            found => Err(ThingScriptError {
                position,
                kind: ThingScriptErrorKind::ExpectedName {
                    found: found.describe(),
                },
            }),
        }
    }

    /// The `info(category, key)` key, which is a bare word.
    fn bare_name(&mut self) -> Result<String, ThingScriptError> {
        self.name()
    }

    fn number(&mut self) -> Result<i32, ThingScriptError> {
        let position = self.position;
        match self.next_token() {
            Token::Number(value) => Ok(value),
            found => Err(ThingScriptError {
                position,
                kind: ThingScriptErrorKind::ExpectedNumber {
                    found: found.describe(),
                },
            }),
        }
    }

    /// `, <name>` when present.
    fn optional_name(&mut self) -> Result<Option<String>, ThingScriptError> {
        if self.peek_token() != Token::Comma {
            return Ok(None);
        }
        let saved = self.position;
        self.next_token();
        match self.peek_token() {
            Token::Identifier(_) => self.name().map(Some),
            _ => {
                self.position = saved; // a number follows: not ours to eat
                Ok(None)
            }
        }
    }

    /// A bare leading number, as `money(500)` has and `money()` does not.
    fn optional_leading_number(&mut self) -> Result<Option<i32>, ThingScriptError> {
        match self.peek_token() {
            Token::Number(_) => self.number().map(Some),
            _ => Ok(None),
        }
    }

    /// `, <number>` when present.
    fn optional_number(&mut self) -> Result<Option<i32>, ThingScriptError> {
        if self.peek_token() != Token::Comma {
            return Ok(None);
        }
        self.next_token();
        self.number().map(Some)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Vec<ThingSpec> {
        ThingScript::parse(text).expect("parse").items
    }

    #[test]
    fn parses_a_sequence_of_calls_separated_by_whitespace() {
        let items = parse("medikit(advanced_medikit, 500) grenade(handy_grenade)");
        assert_eq!(
            items,
            [
                ThingSpec::Medikit {
                    name: "advanced_medikit".to_owned(),
                    charge: Some(500)
                },
                ThingSpec::Grenade("handy_grenade".to_owned()),
            ]
        );
    }

    #[test]
    fn a_space_before_the_paren_is_allowed() {
        // `army_box_2` writes `ammo (standart_shell,30)` in places.
        let items = parse("ammo (standart_shell,30)");
        assert_eq!(
            items,
            [ThingSpec::Ammo {
                name: "standart_shell".to_owned(),
                count: Some(30)
            }]
        );
    }

    #[test]
    fn a_weapon_carries_its_ammo_and_round_count() {
        assert_eq!(
            parse("weapon(wolf2, bursting_cannon_shell, 10000)"),
            [ThingSpec::Weapon {
                name: "wolf2".to_owned(),
                ammo: Some("bursting_cannon_shell".to_owned()),
                rounds: Some(10000),
            }]
        );
        assert_eq!(
            parse("weapon(wolf2)"),
            [ThingSpec::Weapon {
                name: "wolf2".to_owned(),
                ammo: None,
                rounds: None
            }]
        );
    }

    #[test]
    fn armor_takes_exactly_one_name() {
        assert_eq!(
            parse("armor(nohomoto_mark4)"),
            [ThingSpec::Armor("nohomoto_mark4".to_owned())]
        );
    }

    #[test]
    fn the_shipped_set_body_is_a_parse_error_because_armor_takes_no_implants() {
        // `set_body` writes armor(name, implant, implant, implant), but the rule the dispatcher
        // calls for `armor` (sub_53CC00) reads `'(' IDENT ')'` — the extra arguments are a parse
        // error in the original as well, and land in itemsets.log.
        let error =
            ThingScript::parse("armor(nohomoto_mark4, brain_accelarator, vision_amplifier)")
                .unwrap_err();
        assert_eq!(
            error.kind,
            ThingScriptErrorKind::TooManyArguments { kind: "armor" }
        );
    }

    #[test]
    fn money_takes_an_optional_number_and_never_a_name() {
        assert_eq!(parse("money(500)"), [ThingSpec::Money(Some(500))]);
        // sub_53D8F0 accepts an empty argument list.
        assert_eq!(parse("money()"), [ThingSpec::Money(None)]);
        let error = ThingScript::parse("money(loris)").unwrap_err();
        assert_eq!(
            error.kind,
            ThingScriptErrorKind::Expected {
                what: ")",
                found: "loris".to_owned()
            }
        );
    }

    #[test]
    fn info_records_carry_a_category_and_a_key() {
        assert_eq!(
            parse("info(human,loris) info(vehicle, patrol_drone)"),
            [
                ThingSpec::Info {
                    category: InfoCategory::Human,
                    key: "loris".to_owned()
                },
                ThingSpec::Info {
                    category: InfoCategory::Vehicle,
                    key: "patrol_drone".to_owned()
                },
            ]
        );
    }

    #[test]
    fn info_accepts_an_item_kind_as_a_category() {
        // database_06/database_13 file weapons this way, and sub_53D3F0 accepts every keyword
        // except `money` and `info`.
        assert_eq!(
            parse("info(weapon,mirk26)"),
            [ThingSpec::Info {
                category: InfoCategory::Weapon,
                key: "mirk26".to_owned()
            }]
        );
        let error = ThingScript::parse("info(money, m)").unwrap_err();
        assert!(matches!(
            error.kind,
            ThingScriptErrorKind::Expected {
                what: "an info category",
                ..
            }
        ));
    }

    #[test]
    fn a_script_is_lower_cased_before_lexing() {
        // sub_53C890 tolower()s the whole string first.
        assert_eq!(
            parse("Weapon(Wolf2)"),
            [ThingSpec::Weapon {
                name: "wolf2".to_owned(),
                ammo: None,
                rounds: None
            }]
        );
    }

    #[test]
    fn a_keyword_cannot_stand_in_for_an_item_name() {
        // Every rule demands token 20 for the name.
        let error = ThingScript::parse("grenade(shield)").unwrap_err();
        assert_eq!(
            error.kind,
            ThingScriptErrorKind::ExpectedName {
                found: "shield".to_owned()
            }
        );
    }

    #[test]
    fn info_rejects_a_category_the_lexer_does_not_know() {
        let error = ThingScript::parse("info(monster, blob)").unwrap_err();
        assert_eq!(
            error.kind,
            ThingScriptErrorKind::Expected {
                what: "an info category",
                found: "monster".to_owned()
            }
        );
    }

    #[test]
    fn equip_is_not_a_keyword_and_fails_exactly_as_the_original_does() {
        // `set_knee_left` in the shipped item_sets.txt reads `equip(medic_toolkit)`; the original's
        // lexer returns "plain identifier" for `equip`, so this record never yields an item and
        // ends up in itemsets.log instead.
        let error = ThingScript::parse("equip(medic_toolkit)").unwrap_err();
        assert_eq!(
            error.kind,
            ThingScriptErrorKind::NotAnItemKind {
                word: "equip".to_owned()
            }
        );
        assert_eq!(error.position, 0);
    }

    #[test]
    fn an_extra_argument_is_rejected_rather_than_ignored() {
        let error = ThingScript::parse("grenade(handy_grenade, 3)").unwrap_err();
        assert_eq!(
            error.kind,
            ThingScriptErrorKind::TooManyArguments { kind: "grenade" }
        );
    }

    #[test]
    fn a_missing_paren_is_an_error() {
        let error = ThingScript::parse("money 500").unwrap_err();
        assert_eq!(
            error.kind,
            ThingScriptErrorKind::Expected {
                what: "(",
                found: "500".to_owned()
            }
        );
    }

    #[test]
    fn referenced_names_lists_items_but_not_encyclopedia_keys() {
        let script = ThingScript::parse(
            "weapon(wolf2, standart_shell, 10) armor(suit) info(human, loris) money(5)",
        )
        .expect("parse");
        assert_eq!(
            script.referenced_names(),
            ["wolf2", "standart_shell", "suit"]
        );
    }

    #[test]
    fn an_empty_script_parses_to_nothing() {
        assert_eq!(ThingScript::parse("  ").expect("parse").items, []);
    }
}
