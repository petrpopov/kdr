// crates/mll_core/src/report.rs
//! `mll::debug::reporter` / `crash_info` — idiomatic crash-report service.
//!
//! Not byte-faithful (see KNOWN_DIVERGENCES): reproduces the *behavior* — named sections, appended
//! reports, a caption/message, and an on-panic dump. NOT the original `report.html` layout or the
//! Windows `SetUnhandledExceptionFilter`/`__debugbreak` mechanism.
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// `report_kind` — the severity of an appended report line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReportKind {
    Info,
    Warning,
    Error,
}

impl ReportKind {
    fn tag(self) -> &'static str {
        match self {
            ReportKind::Info => "INFO",
            ReportKind::Warning => "WARNING",
            ReportKind::Error => "ERROR",
        }
    }
}

/// `mll::debug::reporter` + `crash_info`.
#[derive(Default)]
pub struct Reporter {
    caption: String,
    message: String,
    sections: BTreeMap<String, String>,
    reports: Vec<(ReportKind, String)>,
}

impl Reporter {
    pub fn new() -> Self {
        Reporter::default()
    }
    /// `set_error_caption`.
    pub fn set_caption(&mut self, s: &str) {
        self.caption = s.to_string();
    }
    /// `set_exception_message`.
    pub fn set_message(&mut self, s: &str) {
        self.message = s.to_string();
    }
    /// `crash_info::get_section` (create/replace a named section body).
    pub fn set_section(&mut self, name: &str, body: &str) {
        self.sections.insert(name.to_string(), body.to_string());
    }
    /// `crash_info::remove_section`.
    pub fn remove_section(&mut self, name: &str) {
        self.sections.remove(name);
    }
    /// `reporter::do_add_report`.
    pub fn add_report(&mut self, kind: ReportKind, msg: &str) {
        self.reports.push((kind, msg.to_string()));
    }
    /// Render the collected report as plain text (stands in for `report.html`).
    pub fn render(&self) -> String {
        let mut out = String::new();
        if !self.caption.is_empty() {
            out.push_str(&format!("=== {} ===\n", self.caption));
        }
        if !self.message.is_empty() {
            out.push_str(&format!("{}\n\n", self.message));
        }
        for (name, body) in &self.sections {
            out.push_str(&format!("--- {name} ---\n{body}\n\n"));
        }
        for (kind, msg) in &self.reports {
            out.push_str(&format!("[{}] {}\n", kind.tag(), msg));
        }
        out
    }
    /// `make_crash_log` + `_exception_handler_initor`: install a panic hook that renders `reporter`
    /// to stderr on panic (the idiomatic replacement for the crash filter).
    pub fn install_panic_hook(reporter: Reporter) {
        let shared = Arc::new(Mutex::new(reporter));
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if let Ok(mut r) = shared.lock() {
                r.add_report(ReportKind::Error, &format!("panic: {info}"));
                eprintln!("{}", r.render());
            }
            prev(info);
        }));
    }
}
