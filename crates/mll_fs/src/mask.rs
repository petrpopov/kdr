//! `mask_regex`: a DOS-style file mask ('*','?') matched against a name. Translation
//! (from `recon/RECON.md`): escape metachars `[ ] \ + { } | ^ . - $`; a run of one-or-more
//! '*' -> the class below; a single '?' -> one of that class. The class excludes '/'.
use regex::Regex;

// Valid verbatim inside a regex bracket expression ('^' mid-class, '-' last -> literal).
const WILD_CLASS: &str = r"[a-zA-Z0-9_`~!@#$%^&.{}() -]";

fn is_escaped(c: char) -> bool {
    matches!(
        c,
        '[' | ']' | '\\' | '+' | '{' | '}' | '|' | '^' | '.' | '-' | '$'
    )
}

pub struct Mask {
    regex: Option<Regex>, // None if the translated pattern didn't compile
}

impl Mask {
    pub fn new(mask: &str) -> Self {
        let mut re = String::new();
        let chars: Vec<char> = mask.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            let c = chars[i];
            if c == '*' {
                re.push_str(WILD_CLASS);
                re.push('*');
                while i < chars.len() && chars[i] == '*' {
                    i += 1;
                }
            } else if c == '?' {
                re.push_str(WILD_CLASS);
                i += 1;
            } else {
                if is_escaped(c) {
                    re.push('\\');
                }
                re.push(c);
                i += 1;
            }
        }
        // Anchor for a full-name match.
        let anchored = format!("^(?:{re})$");
        Mask {
            regex: Regex::new(&anchored).ok(),
        }
    }

    pub fn is_valid(&self) -> bool {
        self.regex.is_some()
    }

    pub fn matches(&self, name: &str) -> bool {
        self.regex.as_ref().is_some_and(|r| r.is_match(name))
    }
}
