//! Recursive-descent parser: tokens → Profile.
use super::model::*;
use super::token::{tokenize, Token};

pub fn parse(src: &str) -> Result<Profile, String> {
    let toks = tokenize(src);
    let mut p = P { t: toks, i: 0 };
    p.profile()
}

struct P {
    t: Vec<Token>,
    i: usize,
}
impl P {
    fn peek(&self) -> Option<&Token> {
        self.t.get(self.i)
    }
    fn next(&mut self) -> Option<Token> {
        let x = self.t.get(self.i).cloned();
        self.i += 1;
        x
    }
    fn eat(&mut self, want: &Token) -> Result<(), String> {
        match self.next() {
            Some(ref x) if x == want => Ok(()),
            other => Err(format!("expected {want:?}, got {other:?}")),
        }
    }
    fn ident(&mut self) -> Result<String, String> {
        match self.next() {
            Some(Token::Ident(s)) => Ok(s),
            other => Err(format!("expected ident, got {other:?}")),
        }
    }
    /// A value: bare ident, quoted string, or a number rendered back to text.
    fn value_str(&mut self) -> Result<String, String> {
        match self.next() {
            Some(Token::Ident(s)) => Ok(s),
            Some(Token::Str(s)) => Ok(s),
            Some(Token::Num(n)) => Ok(n.to_string()),
            other => Err(format!("expected value, got {other:?}")),
        }
    }
    fn int(&mut self) -> Result<i64, String> {
        match self.next() {
            Some(Token::Num(n)) => Ok(n),
            other => Err(format!("expected number, got {other:?}")),
        }
    }
    /// `{ n, n, n, ... }` → flat ints (commas optional in the DSL).
    fn brace_ints(&mut self) -> Result<Vec<i64>, String> {
        self.eat(&Token::LBrace)?;
        let mut v = Vec::new();
        loop {
            match self.peek() {
                Some(Token::RBrace) => {
                    self.i += 1;
                    break;
                }
                Some(Token::Comma) => {
                    self.i += 1;
                }
                Some(Token::Num(_)) => v.push(self.int()?),
                other => return Err(format!("bad int list near {other:?}")),
            }
        }
        Ok(v)
    }
    /// `{ v, v, v, ... }` → flat values (bare idents / strings; commas optional).
    fn brace_values(&mut self) -> Result<Vec<String>, String> {
        self.eat(&Token::LBrace)?;
        let mut v = Vec::new();
        loop {
            match self.peek() {
                Some(Token::RBrace) => {
                    self.i += 1;
                    break;
                }
                Some(Token::Comma) => {
                    self.i += 1;
                }
                Some(_) => v.push(self.value_str()?),
                None => return Err("unterminated value list".into()),
            }
        }
        Ok(v)
    }
    /// Exactly-4 int list `{a,b,c,d}` → tuple.
    fn rect4(&mut self) -> Result<(i32, i32, i32, i32), String> {
        let v = self.brace_ints()?;
        if v.len() != 4 {
            return Err(format!("expected 4 ints, got {}", v.len()));
        }
        Ok((v[0] as i32, v[1] as i32, v[2] as i32, v[3] as i32))
    }
    /// Exactly-2 int list `{a,b}` → tuple.
    fn pair(&mut self) -> Result<(i32, i32), String> {
        let v = self.brace_ints()?;
        if v.len() != 2 {
            return Err(format!("expected 2 ints, got {}", v.len()));
        }
        Ok((v[0] as i32, v[1] as i32))
    }
    /// `strres { file , key }`
    fn strref(&mut self) -> Result<StrRef, String> {
        // caller already consumed the `strres` ident
        self.eat(&Token::LBrace)?;
        let file = self.value_str()?;
        // optional comma
        if self.peek() == Some(&Token::Comma) {
            self.i += 1;
        }
        let key = self.value_str()?;
        self.eat(&Token::RBrace)?;
        Ok(StrRef { file, key })
    }
    /// A value that must be `strres { file , key }`: consumes the `strres` ident then the braces.
    fn strres_value(&mut self) -> Result<StrRef, String> {
        let id = self.ident()?;
        if id != "strres" {
            return Err(format!("expected strres, got '{id}'"));
        }
        self.strref()
    }

    // ---- top level ----------------------------------------------------------

    fn profile(&mut self) -> Result<Profile, String> {
        let mut options = None;
        let mut background = None;
        let mut hotspots = Vec::new();
        let mut animation = None;
        let mut tips = None;
        while let Some(tok) = self.peek().cloned() {
            match tok {
                Token::Ident(k) => {
                    self.i += 1;
                    match k.as_str() {
                        "options" => options = Some(self.options()?),
                        "background" => background = Some(self.background()?),
                        "hotspot" => hotspots.push(self.hotspot()?),
                        "animation" => animation = Some(self.animation()?),
                        "tips_of_the_day" => tips = Some(self.tips()?),
                        other => return Err(format!("unknown top-level block '{other}'")),
                    }
                }
                other => return Err(format!("unexpected {other:?} at top level")),
            }
        }
        Ok(Profile {
            options: options.ok_or("missing options")?,
            background: background.ok_or("missing background")?,
            hotspots,
            animation,
            tips,
        })
    }

    // ---- block parsers ------------------------------------------------------

    fn options(&mut self) -> Result<OptionsDef, String> {
        self.eat(&Token::LBrace)?;
        let mut registry = None;
        let mut no_run_if_present = Vec::new();
        loop {
            let Some(tok) = self.next() else {
                return Err("unterminated options block".into());
            };
            match tok {
                Token::RBrace => break,
                Token::Ident(k) => match k.as_str() {
                    "registry" => registry = Some(self.registry()?),
                    "no_run_if_present" => no_run_if_present = self.strref_list()?,
                    other => return Err(format!("unknown options key '{other}'")),
                },
                other => return Err(format!("unexpected {other:?} in options")),
            }
        }
        Ok(OptionsDef {
            registry: registry.ok_or("options: missing registry")?,
            no_run_if_present,
        })
    }

    fn registry(&mut self) -> Result<RegistryDef, String> {
        self.eat(&Token::LBrace)?;
        let mut install = String::new();
        let mut error_message = None;
        loop {
            let Some(tok) = self.next() else {
                return Err("unterminated registry block".into());
            };
            match tok {
                Token::RBrace => break,
                Token::Ident(k) => match k.as_str() {
                    "install" => {
                        self.eat(&Token::Eq)?;
                        install = self.value_str()?;
                    }
                    "error_message" => {
                        self.eat(&Token::Eq)?;
                        error_message = Some(self.strres_value()?);
                    }
                    other => return Err(format!("unknown registry key '{other}'")),
                },
                other => return Err(format!("unexpected {other:?} in registry")),
            }
        }
        Ok(RegistryDef {
            install,
            error_message,
        })
    }

    /// `{ strres{..}, strres{..}, ... }` (commas optional).
    fn strref_list(&mut self) -> Result<Vec<StrRef>, String> {
        self.eat(&Token::LBrace)?;
        let mut v = Vec::new();
        loop {
            match self.peek() {
                Some(Token::RBrace) => {
                    self.i += 1;
                    break;
                }
                Some(Token::Comma) => {
                    self.i += 1;
                }
                Some(Token::Ident(_)) => v.push(self.strres_value()?),
                other => return Err(format!("bad strres list near {other:?}")),
            }
        }
        Ok(v)
    }

    fn background(&mut self) -> Result<Background, String> {
        self.eat(&Token::LBrace)?;
        let mut image = String::new();
        let mut sound = String::new();
        let mut title = None;
        let mut region = Vec::new();
        loop {
            let Some(tok) = self.next() else {
                return Err("unterminated background block".into());
            };
            match tok {
                Token::RBrace => break,
                Token::Ident(k) => match k.as_str() {
                    "image" => {
                        self.eat(&Token::Eq)?;
                        image = self.value_str()?;
                    }
                    "sound" => {
                        self.eat(&Token::Eq)?;
                        sound = self.value_str()?;
                    }
                    "title" => {
                        self.eat(&Token::Eq)?;
                        title = Some(self.strres_value()?);
                    }
                    "region" => {
                        self.eat(&Token::Eq)?;
                        let ints = self.brace_ints()?;
                        if ints.len() % 2 != 0 {
                            return Err(format!("region has odd int count {}", ints.len()));
                        }
                        region = ints
                            .chunks_exact(2)
                            .map(|c| (c[0] as i32, c[1] as i32))
                            .collect();
                    }
                    other => return Err(format!("unknown background key '{other}'")),
                },
                other => return Err(format!("unexpected {other:?} in background")),
            }
        }
        Ok(Background {
            image,
            sound,
            title: title.ok_or("background: missing title")?,
            region,
        })
    }

    fn hotspot(&mut self) -> Result<HotspotDef, String> {
        self.eat(&Token::LBrace)?;
        let mut rect = None;
        let mut action = ActionFlags::default();
        let mut exec = None;
        let mut disable = DisableMode::None;
        let mut images = ImagesDef::default();
        let mut sounds = SoundsDef::default();
        loop {
            let Some(tok) = self.next() else {
                return Err("unterminated hotspot block".into());
            };
            match tok {
                Token::RBrace => break,
                Token::Ident(k) => match k.as_str() {
                    "rectangle" => {
                        self.eat(&Token::Eq)?;
                        rect = Some(self.rect4()?);
                    }
                    "action" => {
                        self.eat(&Token::Eq)?;
                        let (a, e) = self.action_value()?;
                        // Accumulate flags: a hotspot may carry several `action =` lines
                        // (flags line + a following exec line); the union is the effect.
                        action.execute |= a.execute;
                        action.close |= a.close;
                        // Only overwrite exec if this action carried an exec block.
                        if e.is_some() {
                            exec = e;
                        }
                    }
                    // Original [ДИЗ sub_411170]: `disable` is accepted beside `action` in the
                    // hotspot block; the value grammar [ДИЗ sub_40B950] is exactly
                    // always|if_installed|if_not_installed — anything else is a parse error
                    // (ANTLR NoViableAlt), so a bad value must fail the whole profile here too.
                    "disable" => {
                        self.eat(&Token::Eq)?;
                        disable = self.disable_value()?;
                    }
                    "images" => images = self.images_block()?,
                    "sounds" => sounds = self.sounds_block()?,
                    other => return Err(format!("unknown hotspot key '{other}'")),
                },
                other => return Err(format!("unexpected {other:?} in hotspot")),
            }
        }
        Ok(HotspotDef {
            rect: rect.ok_or("hotspot: missing rectangle")?,
            action,
            exec,
            disable,
            images,
            sounds,
        })
    }

    /// `always | if_installed | if_not_installed` [ДИЗ sub_40B950]; any other value is an error.
    fn disable_value(&mut self) -> Result<DisableMode, String> {
        match self.next() {
            Some(Token::Ident(s)) if s == "always" => Ok(DisableMode::Always),
            Some(Token::Ident(s)) if s == "if_installed" => Ok(DisableMode::IfInstalled),
            Some(Token::Ident(s)) if s == "if_not_installed" => Ok(DisableMode::IfNotInstalled),
            other => Err(format!(
                "bad disable value {other:?}: expected always|if_installed|if_not_installed"
            )),
        }
    }

    /// `action = <flags> [ { exec } ]` where flags are `execute`/`close` joined by `|`.
    /// After reading the flags, if the next token is `{`, parse the exec block.
    fn action_value(&mut self) -> Result<(ActionFlags, Option<Exec>), String> {
        let mut flags = ActionFlags::default();
        loop {
            match self.peek() {
                Some(Token::Ident(s)) if s == "execute" => {
                    self.i += 1;
                    flags.execute = true;
                }
                Some(Token::Ident(s)) if s == "close" => {
                    self.i += 1;
                    flags.close = true;
                }
                Some(Token::Pipe) => {
                    self.i += 1;
                }
                _ => break,
            }
        }
        let exec = if self.peek() == Some(&Token::LBrace) {
            Some(self.exec_block()?)
        } else {
            None
        };
        Ok((flags, exec))
    }

    fn exec_block(&mut self) -> Result<Exec, String> {
        self.eat(&Token::LBrace)?;
        let mut e = Exec::default();
        loop {
            let Some(tok) = self.next() else {
                return Err("unterminated exec block".into());
            };
            match tok {
                Token::RBrace => break,
                Token::Ident(k) => match k.as_str() {
                    "path" => {
                        self.eat(&Token::Eq)?;
                        e.path = self.value_str()?;
                    }
                    "workdir" => {
                        self.eat(&Token::Eq)?;
                        e.workdir = self.value_str()?;
                    }
                    "arguments" => {
                        self.eat(&Token::Eq)?;
                        e.arguments = self.value_str()?;
                    }
                    other => return Err(format!("unknown exec key '{other}'")),
                },
                other => return Err(format!("unexpected {other:?} in exec")),
            }
        }
        Ok(e)
    }

    fn images_block(&mut self) -> Result<ImagesDef, String> {
        self.eat(&Token::LBrace)?;
        let mut d = ImagesDef::default();
        loop {
            let Some(tok) = self.next() else {
                return Err("unterminated images block".into());
            };
            match tok {
                Token::RBrace => break,
                Token::Ident(k) => {
                    self.eat(&Token::Eq)?;
                    let v = self.value_str()?;
                    match k.as_str() {
                        "normal" => d.normal = Some(v),
                        "selected" => d.selected = Some(v),
                        "pressed" => d.pressed = Some(v),
                        "disabled" => d.disabled = Some(v),
                        other => return Err(format!("unknown images key '{other}'")),
                    }
                }
                other => return Err(format!("unexpected {other:?} in images")),
            }
        }
        Ok(d)
    }

    fn sounds_block(&mut self) -> Result<SoundsDef, String> {
        self.eat(&Token::LBrace)?;
        let mut d = SoundsDef::default();
        loop {
            let Some(tok) = self.next() else {
                return Err("unterminated sounds block".into());
            };
            match tok {
                Token::RBrace => break,
                Token::Ident(k) => {
                    self.eat(&Token::Eq)?;
                    let v = self.value_str()?;
                    match k.as_str() {
                        "mouse_click" => d.mouse_click = Some(v),
                        "mouse_over" => d.mouse_over = Some(v),
                        other => return Err(format!("unknown sounds key '{other}'")),
                    }
                }
                other => return Err(format!("unexpected {other:?} in sounds")),
            }
        }
        Ok(d)
    }

    fn animation(&mut self) -> Result<AnimDef, String> {
        self.eat(&Token::LBrace)?;
        let mut delay = 0u64;
        let mut origin = (0, 0);
        let mut images = Vec::new();
        loop {
            let Some(tok) = self.next() else {
                return Err("unterminated animation block".into());
            };
            match tok {
                Token::RBrace => break,
                Token::Ident(k) => match k.as_str() {
                    "delay" => {
                        self.eat(&Token::Eq)?;
                        delay = self.int()? as u64;
                    }
                    "origin" => {
                        self.eat(&Token::Eq)?;
                        origin = self.pair()?;
                    }
                    "images" => {
                        self.eat(&Token::Eq)?;
                        images = self.brace_values()?;
                    }
                    other => return Err(format!("unknown animation key '{other}'")),
                },
                other => return Err(format!("unexpected {other:?} in animation")),
            }
        }
        Ok(AnimDef {
            delay,
            origin,
            images,
        })
    }

    fn tips(&mut self) -> Result<TipsDef, String> {
        self.eat(&Token::LBrace)?;
        let mut rect = None;
        let mut source = String::new();
        let mut font = None;
        loop {
            let Some(tok) = self.next() else {
                return Err("unterminated tips block".into());
            };
            match tok {
                Token::RBrace => break,
                Token::Ident(k) => match k.as_str() {
                    "rectangle" => {
                        self.eat(&Token::Eq)?;
                        rect = Some(self.rect4()?);
                    }
                    "source" => {
                        self.eat(&Token::Eq)?;
                        source = self.value_str()?;
                    }
                    "font" => {
                        self.eat(&Token::Eq)?;
                        font = Some(self.font_spec()?);
                    }
                    other => return Err(format!("unknown tips key '{other}'")),
                },
                other => return Err(format!("unexpected {other:?} in tips")),
            }
        }
        Ok(TipsDef {
            rect: rect.ok_or("tips: missing rectangle")?,
            source,
            font: font.ok_or("tips: missing font")?,
        })
    }

    /// `font = "Arial", 90, 0x0c9e4` → name, size, rgb (commas optional).
    fn font_spec(&mut self) -> Result<FontSpec, String> {
        let name = match self.next() {
            Some(Token::Str(s)) => s,
            Some(Token::Ident(s)) => s,
            other => return Err(format!("expected font name, got {other:?}")),
        };
        if self.peek() == Some(&Token::Comma) {
            self.i += 1;
        }
        let size = self.int()?;
        if self.peek() == Some(&Token::Comma) {
            self.i += 1;
        }
        let rgb = self.int()? as u32;
        Ok(FontSpec { name, size, rgb })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const MINI: &str = r#"
      options { registry { install = "SOFTWARE\X" error_message = strres {locale/strres.txt,broken_installation} }
                no_run_if_present { strres {locale/strres.txt,application} } }
      background { image = images/main.tga  sound = sounds/autorun.wav
                   title = strres {locale/strres.txt,caption}  region = { 0,0, 10,0, 10,10, 0,10 } }
      hotspot { rectangle = {44,334,188,363}  action = execute
                action = execute { path = "options.exe" workdir = "" arguments = "" }
                images { normal = images/options.tga selected = images/options_p.tga }
                sounds { mouse_click = sounds/pressed.wav mouse_over = sounds/selected.wav } }
      hotspot { rectangle = {76,119,204,176} action = close|execute
                action = execute { path = "kdgame.exe" } }
      animation { delay = 60 origin = {253,52} images = { images/picture_01.tga, images/picture_02.tga } }
      tips_of_the_day { rectangle = {287,263,477,434} source = locale/tips.txt font = "Arial",90,0x0c9e4 }
    "#;
    #[test]
    fn parses_minimal_profile() {
        let p = parse(MINI).expect("parse");
        assert_eq!(p.options.registry.install, "SOFTWARE\\X");
        assert_eq!(p.options.no_run_if_present.len(), 1);
        assert_eq!(p.background.region.len(), 4);
        assert_eq!(p.hotspots.len(), 2);
        assert_eq!(p.hotspots[0].rect, (44, 334, 188, 363));
        assert_eq!(p.hotspots[0].exec.as_ref().unwrap().path, "options.exe");
        assert_eq!(
            p.hotspots[1].action,
            ActionFlags {
                execute: true,
                close: true
            }
        );
        assert_eq!(p.hotspots[1].exec.as_ref().unwrap().path, "kdgame.exe");
        let a = p.animation.unwrap();
        assert_eq!((a.delay, a.origin, a.images.len()), (60, (253, 52), 2));
        let t = p.tips.unwrap();
        assert_eq!(t.rect, (287, 263, 477, 434));
        assert_eq!(
            t.font,
            FontSpec {
                name: "Arial".into(),
                size: 90,
                rgb: 0x0c9e4
            }
        );
    }

    /// `disable` accepts exactly the three original values [ДИЗ sub_40B950]; the value is
    /// remembered per-hotspot and absent by default.
    #[test]
    fn parses_disable_modes() {
        let base = |val: &str| {
            format!(
                r#"options {{ registry {{ install = "S" }} }}
                   background {{ image = i title = strres {{f,k}} region = {{0,0, 1,0, 1,1, 0,1}} }}
                   hotspot {{ rectangle = {{0,0,10,10}} action = close disable = {val} }}"#
            )
        };
        assert_eq!(
            parse(&base("always")).unwrap().hotspots[0].disable,
            DisableMode::Always
        );
        assert_eq!(
            parse(&base("if_installed")).unwrap().hotspots[0].disable,
            DisableMode::IfInstalled
        );
        assert_eq!(
            parse(&base("if_not_installed")).unwrap().hotspots[0].disable,
            DisableMode::IfNotInstalled
        );
        // no key ⇒ default
        let src = r#"options { registry { install = "S" } }
            background { image = i title = strres {f,k} region = {0,0, 1,0, 1,1, 0,1} }
            hotspot { rectangle = {0,0,10,10} action = close }"#;
        assert_eq!(parse(src).unwrap().hotspots[0].disable, DisableMode::None);
    }

    /// The original throws ANTLR NoViableAlt for any other disable value [ДИЗ sub_40B950] —
    /// the profile does not open. `error` in particular is NOT a disable value (it is an
    /// exec-block key [ДИЗ sub_40DC90 case 25]), so it must fail here.
    #[test]
    fn bad_disable_value_is_a_parse_error() {
        for bad in ["error", "never", "\"always\""] {
            let src = format!(
                r#"options {{ registry {{ install = "S" }} }}
                   background {{ image = i title = strres {{f,k}} region = {{0,0, 1,0, 1,1, 0,1}} }}
                   hotspot {{ rectangle = {{0,0,10,10}} action = close disable = {bad} }}"#
            );
            assert!(parse(&src).is_err(), "disable = {bad} must not parse");
        }
    }
}
