//! Разбор и консервативный выбор базовой текстуры для файлов шейдеров в стиле Quake.
//!
//! Парсер намеренно сохраняет директивы, которые пока не интерпретирует: это позволяет позднейшим стадиям рендерера добавлять семантику без повторной токенизации игровых данных.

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
