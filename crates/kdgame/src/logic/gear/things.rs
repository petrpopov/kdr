//! `ThingScriptParser` — крошечный язык, описывающий кучу предметов. Встречается в трёх местах с
//! одним синтаксисом: колонка `content` в `item_sets.txt`, свойство `storage=` контейнера `.mllev`
//! и `database=` читаемого терминала. Скрипт — вызовы через пробелы:
//!
//! ```text
//! medikit(advanced_medikit, 500) grenade(handy_grenade)
//! weapon(wolf2, bursting_cannon_shell, 10000)
//! armor(nohomoto_mark4, brain_accelarator, vision_amplifier, strength_amplifier)
//! info(human, loris) info(vehicle, patrol_drone)
//! ```
//!
//! Лексер восстановлен из `sub_5385D0` (его throw называет класс `LexerError_ThingScriptParser`),
//! он отображает каждое слово в номер токена:
//!
//! | 0 `key` | 1 `money` | 2 `implant` | 3 `camera` | 4 `shield` | 5 `weapon` | 6 `ammo` |
//! |---|---|---|---|---|---|---|
//! | 7 `armor` | 8 `scanner` | 9 `grenade` | 10 `medikit` | 11 `info` | 12 `human` | 13 `trader` |
//! | 14 `vehicle` | 15 `organization` | 16 `(` | 17 `)` | 18 `,` | 19 число | 20 любой другой идентификатор |
//! | 21 конец входа | | | | | | |
//!
//! (Строка токена 0 — VA `0x692494`, Hex-Rays показывает `unk_692494`; PE по адресу даёт `key`.)
//! **`equip` — НЕ ключевое слово.** `item_sets.txt` использует его один раз — `set_knee_left`
//! читает `equip(medic_toolkit)`, — а лексер оригинала классифицирует `equip` как обычный
//! идентификатор (токен 20), разбор падает, и сбой попадает в `itemsets.log` (`sub_5C4A50` пишет
//! `item_sets.xls: line = … pos = …`). Порт повторяет: [`ThingScript::parse`] возвращает ошибку для
//! этой записи, а не выдумывает предмет `equip`, и вызывающий записывает диагностику как оригинал.

use serde::{Deserialize, Serialize};

use std::error::Error;
use std::fmt;

/// Один предмет или одна запись энциклопедии, порождённая скриптом.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThingSpec {
    /// `key(name)` — a door key or pass.
    Key(String),
    /// `money(amount)` или голое `money()` — `sub_53D8F0` считает число необязательным.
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
    /// `armor(name)` — ОДИН аргумент.
    /// `sub_53CC00` (правило, которое диспетчер зовёт для токена 7) читает `'(' IDENT ')'` и ничего
    /// больше, поэтому шипнутый `set_body` с `armor(nohomoto_mark4, brain_accelarator,
    /// vision_amplifier, strength_amplifier)` — ошибка разбора и у оригинала.
    Armor(String),
    /// `scanner(name)`.
    Scanner(String),
    /// `grenade(name)`.
    Grenade(String),
    /// `medikit(name)` or `medikit(name, charge)`.
    Medikit { name: String, charge: Option<i32> },
    /// `info(category, key)` — запись энциклопедии, а не носимый предмет.
    Info { category: InfoCategory, key: String },
}

/// Категория `info(…)`.
/// `sub_53D3F0` принимает ЧЕТЫРНАДЦАТЬ из шестнадцати ключевых слов — все, кроме `money` и самого
/// `info`, — так что запись энциклопедии подшивается под вид предмета так же легко, как под
/// `human`. Шипнутые `database_06`/`database_13` используют `info(weapon, …)`, поэтому это не
/// четырёхзначный enum, который подсказывает большинство `human`/`vehicle`/`organization`/`trader`.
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

/// Разобранный скрипт в порядке исходника.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ThingScript {
    pub items: Vec<ThingSpec>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThingScriptError {
    /// Смещение в байтах, на котором разбор сдался; оригинал тоже пишет `pos`.
    pub position: usize,
    pub kind: ThingScriptErrorKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThingScriptErrorKind {
    /// Слово, не входящее в 16 ключевых, стоит там, где ждали вид предмета; шипнутый пример — `equip`.
    NotAnItemKind {
        word: String,
    },
    Expected {
        what: &'static str,
        found: String,
    },
    /// `money(x)` требует число, всё остальное — имя.
    ExpectedNumber {
        found: String,
    },
    ExpectedName {
        found: String,
    },
    /// Больше аргументов, чем принимает вызов.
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

/// Одна лексема по номерам токенов `sub_5385D0`.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    Keyword(&'static str),
    /// Любой другой идентификатор: `sys_name` предмета или `equip`.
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

/// 16 слов, которые распознаёт лексер оригинала, в его порядке токенов.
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
    /// Разобрать весь скрипт.
    /// Ошибка останавливает скрипт: оригинал пишет в лог и идёт к следующей записи, а не обрывает
    /// загрузку; вызывающие здесь так же.
    pub fn parse(text: &str) -> Result<Self, ThingScriptError> {
        // `sub_53C890` приводит весь скрипт к нижнему регистру в stringstream до лексера, поэтому
        // `Weapon(Wolf2)` и `weapon(wolf2)` — один скрипт.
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

    /// Все `sys_name`, на которые ссылается скрипт, — для сверки с таблицами предметов.
    /// Ключи энциклопедии из `info(…)` предметами не являются и исключены.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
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
        // Каждое ключевое слово обработано выше; новое было бы правкой кода, а не данных.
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
                    // Всё остальное — посторонний символ; съесть, чтобы разбор завершился.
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

    /// Закрывающая скобка; с сообщением по виду, если дальше идут лишние аргументы.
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

    /// Аргумент `sys_name`.
    /// Каждое правило требует здесь токен 20 — обычный идентификатор, поэтому предмет с именем
    /// `shield` сослаться нельзя, а ключевое слово на этом месте — ошибка, а не имя.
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

    /// Ключ `info(category, key)` — голое слово.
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

    /// `, <name>`, если есть.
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

    /// Голое ведущее число, как у `money(500)` и не у `money()`.
    fn optional_leading_number(&mut self) -> Result<Option<i32>, ThingScriptError> {
        match self.peek_token() {
            Token::Number(_) => self.number().map(Some),
            _ => Ok(None),
        }
    }

    /// `, <number>`, если есть.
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
        // `army_box_2` местами пишет `ammo (standart_shell,30)`.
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
        // `set_body` пишет `armor(name, implant, implant, implant)`, а правило, которое диспетчер
        // зовёт для `armor` (`sub_53CC00`), читает `'(' IDENT ')'`: лишние аргументы — ошибка
        // разбора и у оригинала, и попадают в `itemsets.log`.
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
        // `sub_53D8F0` принимает пустой список аргументов.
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
        // `database_06`/`database_13` пишут оружие так, а `sub_53D3F0` принимает любое ключевое
        // слово, кроме `money` и `info`.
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
        // `sub_53C890` сначала делает `tolower()` всей строки.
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
        // Каждое правило требует токен 20 на месте имени.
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
        // `set_knee_left` в шипнутом `item_sets.txt` читает `equip(medic_toolkit)`; лексер
        // оригинала для `equip` возвращает «обычный идентификатор», поэтому запись не даёт предмета
        // и попадает в `itemsets.log`.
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
