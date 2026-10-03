//! Parser and conservative base-texture selection for Quake-style shader files.
//!
//! The parser intentionally preserves directives it does not yet interpret.  This
//! lets later renderer milestones add semantics without re-tokenizing game data.

use super::wave::{WaveFunc, WaveParams};
use std::collections::BTreeMap;
use std::fmt;

mod definitions;
mod parser;
mod stage;
mod types;

use self::parser::*;
use self::stage::*;
pub use self::types::*;

impl std::error::Error for ShaderError {}
