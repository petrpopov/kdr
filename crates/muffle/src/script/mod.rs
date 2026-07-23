//! The `.seng` sound-script DSL (parser + model). Self-contained on purpose —
//! extractable into a shared `scriptparse` crate if a 2nd consumer appears (YAGNI).

pub(crate) mod lexer;
pub mod model;
pub(crate) mod parser;

pub use model::{Category, Cone, Lifecycle, SoundDef};

/// Parse a whole `.seng` source into its blocks.
pub fn parse_str(src: &str) -> Result<Vec<SoundDef>, ParseError> {
    parser::parse_str(src)
}

/// Parse failure with a 1-based source line.
#[derive(Debug, Clone, PartialEq)]
pub struct ParseError {
    pub line: u32,
    pub msg: String,
}

impl ParseError {
    pub(crate) fn new(line: u32, msg: impl Into<String>) -> Self {
        ParseError {
            line,
            msg: msg.into(),
        }
    }
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "seng parse error at line {}: {}", self.line, self.msg)
    }
}

impl std::error::Error for ParseError {}
