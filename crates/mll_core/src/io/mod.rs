//! `mll::io` — binary stream primitives (additive; the existing top-level `printf`/`text`/
//! `named_vars` modules are the faithful port of the rest of `mll::io` and are unaffected by
//! this module).

pub mod binstream;
pub use binstream::{IbinStream, ObinStream, StreamError};
