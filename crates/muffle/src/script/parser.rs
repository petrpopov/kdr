//! Recursive-descent parser: `<category> <name> { <property>; ... }`.
//! Accepts the FULL keyword set from the original lexer literals table
//! (RECON.md Phase 0.5) even where the shipped corpus uses a subset.

use super::lexer::{tokenize, Token};
use super::model::{Category, Cone, Lifecycle, SoundDef};
use super::ParseError;

pub fn parse_str(src: &str) -> Result<Vec<SoundDef>, ParseError> {
    let toks = tokenize(src)?;
    let mut p = Parser { toks, pos: 0 };
    let mut defs = Vec::new();
    while !p.at_end() {
        defs.push(p.block()?);
    }
    Ok(defs)
}

struct Parser {
    toks: Vec<(Token, u32)>,
    pos: usize,
}

impl Parser {
    fn at_end(&self) -> bool {
        self.pos >= self.toks.len()
    }

    fn line(&self) -> u32 {
        self.toks
            .get(self.pos)
            .or_else(|| self.toks.last())
            .map(|t| t.1)
            .unwrap_or(1)
    }

    fn peek(&self) -> Option<&Token> {
        self.toks.get(self.pos).map(|t| &t.0)
    }

    fn next(&mut self) -> Option<(Token, u32)> {
        let t = self.toks.get(self.pos).cloned();
        if t.is_some() {
            self.pos += 1;
        }
        t
    }

    fn expect_ident(&mut self, what: &str) -> Result<String, ParseError> {
        match self.next() {
            Some((Token::Ident(s), _)) => Ok(s),
            other => Err(ParseError::new(
                other.map(|t| t.1).unwrap_or_else(|| self.line()),
                format!("expected {what}"),
            )),
        }
    }

    fn expect_number(&mut self, what: &str) -> Result<f64, ParseError> {
        match self.next() {
            Some((Token::Number(n), _)) => Ok(n),
            other => Err(ParseError::new(
                other.map(|t| t.1).unwrap_or_else(|| self.line()),
                format!("expected number for {what}"),
            )),
        }
    }

    fn expect_str(&mut self, what: &str) -> Result<String, ParseError> {
        match self.next() {
            Some((Token::Str(s), _)) => Ok(s),
            other => Err(ParseError::new(
                other.map(|t| t.1).unwrap_or_else(|| self.line()),
                format!("expected quoted string for {what}"),
            )),
        }
    }

    fn expect_semi(&mut self) -> Result<(), ParseError> {
        match self.next() {
            Some((Token::Semi, _)) => Ok(()),
            other => Err(ParseError::new(
                other.map(|t| t.1).unwrap_or_else(|| self.line()),
                "expected `;`",
            )),
        }
    }

    fn block(&mut self) -> Result<SoundDef, ParseError> {
        let line = self.line();
        let cat = self.expect_ident("block category")?;
        let category = match cat.as_str() {
            "effect" => Category::Effect,
            "theme" => Category::Theme,
            "ambient" => Category::Ambient,
            "speech" => Category::Speech,
            "debug" => Category::Debug,
            "menu" => Category::Menu,
            other => {
                return Err(ParseError::new(
                    line,
                    format!("unknown block category `{other}`"),
                ))
            }
        };
        let name = self.expect_ident("block name")?;
        match self.next() {
            Some((Token::LBrace, _)) => {}
            _ => return Err(ParseError::new(self.line(), "expected `{`")),
        }
        let mut def = SoundDef::new(category, name);
        loop {
            match self.peek() {
                Some(Token::RBrace) => {
                    self.pos += 1;
                    break;
                }
                Some(Token::Ident(_)) => self.property(&mut def)?,
                _ => return Err(ParseError::new(self.line(), "expected property or `}`")),
            }
        }
        Ok(def)
    }

    fn property(&mut self, def: &mut SoundDef) -> Result<(), ParseError> {
        let line = self.line();
        let key = self.expect_ident("property")?;
        match key.as_str() {
            "file" => def.file = Some(self.expect_str("file")?),
            "repeat" => {
                if matches!(self.peek(), Some(Token::Number(_))) {
                    def.repeat = Some(self.expect_number("repeat count")? as i64);
                } else {
                    def.repeat = Some(-1);
                }
            }
            "use3D" => def.spatial = true,
            "no3D" => def.spatial = false,
            "distance" => {
                let min = self.expect_number("distance min")? as f32;
                let max = self.expect_number("distance max")? as f32;
                def.distance = Some((min, max));
            }
            "cone" => {
                let mut params = Vec::new();
                while matches!(self.peek(), Some(Token::Number(_))) {
                    params.push(self.expect_number("cone param")? as f32);
                }
                def.cone = Some(Cone { params });
            }
            "volume" => def.volume = self.expect_number("volume")? as f32,
            "permanent" => def.lifecycle = Lifecycle::Permanent,
            "discard" => def.lifecycle = Lifecycle::Discard,
            "precache" => def.lifecycle = Lifecycle::Precache,
            "except" => {
                // parse-and-discard until `;` (semantics unused by the corpus)
                while !matches!(self.peek(), Some(Token::Semi) | None) {
                    self.pos += 1;
                }
            }
            other => return Err(ParseError::new(line, format!("unknown property `{other}`"))),
        }
        self.expect_semi()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minimal_effect() {
        let d =
            parse_str("effect bullet { file \"sounds/weapons/bullet.wav\"; distance 20.0 100.0; }")
                .unwrap();
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].category, Category::Effect);
        assert_eq!(d[0].name, "bullet");
        assert_eq!(d[0].file.as_deref(), Some("sounds/weapons/bullet.wav"));
        assert_eq!(d[0].distance, Some((20.0, 100.0)));
        assert!(d[0].spatial);
        assert_eq!(d[0].repeat, None);
    }

    #[test]
    fn repeat_bare_vs_zero() {
        let d = parse_str("effect a { repeat; } ambient b { repeat 0; }").unwrap();
        assert_eq!(d[0].repeat, Some(-1));
        assert!(d[0].loops());
        assert_eq!(d[1].repeat, Some(0));
        assert!(!d[1].loops());
        assert_eq!(d[1].category, Category::Ambient);
    }

    #[test]
    fn all_categories_and_full_keyword_set() {
        let src = "menu m { volume 0.5; cone 30 60 0.2; permanent; } \
                   speech s { no3D; } debug d { use3D; } \
                   theme t { precache; } effect e { discard; except foo 1 2; }";
        let d = parse_str(src).unwrap();
        assert_eq!(d[0].category, Category::Menu);
        assert_eq!(d[0].volume, 0.5);
        assert_eq!(d[0].cone.as_ref().unwrap().params, vec![30.0, 60.0, 0.2]);
        assert_eq!(d[0].lifecycle, Lifecycle::Permanent);
        assert!(!d[1].spatial);
        assert!(d[2].spatial);
        assert_eq!(d[3].lifecycle, Lifecycle::Precache);
        assert_eq!(d[4].lifecycle, Lifecycle::Discard); // `except` swallowed
    }

    #[test]
    fn errors_carry_lines() {
        assert!(parse_str("bogus x { }").is_err());
        let e = parse_str("effect a {\n  file \"x\"\n}").unwrap_err(); // missing `;`
        assert_eq!(e.line, 3);
        assert!(parse_str("effect a { unknownprop; }").is_err());
        assert!(parse_str("effect a { file \"x\";").is_err()); // missing `}`
    }
}
