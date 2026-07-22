// crates/mll_core/src/log.rs
//! `mll::debug::log` / `log_holder` — idiomatic named-channel logging.
//!
//! Not byte-faithful (see KNOWN_DIVERGENCES): reproduces the *behavior* — named channels you can
//! write to and read back / flush. Our rewritten `kdgame` will call this clean API.
use std::collections::BTreeMap;

/// A single named log channel accumulating text.
pub struct Log {
    buf: String,
    valid: bool,
}

impl Default for Log {
    fn default() -> Self {
        Log {
            buf: String::new(),
            valid: true,
        }
    }
}

impl Log {
    /// `log::get_stream` + `operator<<`: append text.
    pub fn write(&mut self, s: &str) {
        self.buf.push_str(s);
    }
    /// `log::flush` — flush to the sink (in-memory sink: a no-op).
    pub fn flush(&mut self) {}
    /// `log::valid`.
    pub fn is_valid(&self) -> bool {
        self.valid
    }
    /// Read back what was logged (test/inspection helper).
    pub fn contents(&self) -> &str {
        &self.buf
    }
}

/// `mll::debug::log_holder` — the registry/singleton of named channels.
#[derive(Default)]
pub struct LogHolder {
    channels: BTreeMap<String, Log>,
}

impl LogHolder {
    pub fn new() -> Self {
        LogHolder::default()
    }
    /// `log_holder::operator[](name)` — get-or-create a channel.
    pub fn channel(&mut self, name: &str) -> &mut Log {
        self.channels.entry(name.to_string()).or_default()
    }
}
