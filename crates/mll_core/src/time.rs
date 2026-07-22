// crates/mll_core/src/time.rs
//! `mll::utils::time` / `timer` — high-resolution elapsed timing.
//!
//! The original is a 64-bit RDTSC tick count with `seconds() = ticks * invFreq`. We model an
//! elapsed **duration** (raw ticks are machine-meaningless — see KNOWN_DIVERGENCES).
use std::time::{Duration, Instant};

/// An elapsed time value (the port of `mll::utils::time`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Time(Duration);

impl Time {
    /// Elapsed seconds (`mll::utils::time::seconds`).
    pub fn seconds(self) -> f32 {
        self.0.as_secs_f32()
    }
    /// The underlying duration.
    pub fn duration(self) -> Duration {
        self.0
    }
}

impl From<Duration> for Time {
    fn from(d: Duration) -> Self {
        Time(d)
    }
}

impl std::ops::Add for Time {
    type Output = Time;
    fn add(self, rhs: Time) -> Time {
        Time(self.0 + rhs.0)
    }
}

impl std::ops::Sub for Time {
    type Output = Time;
    /// Saturating (the original subtracts unsigned tick counts; we clamp at zero).
    fn sub(self, rhs: Time) -> Time {
        Time(self.0.saturating_sub(rhs.0))
    }
}

impl std::ops::AddAssign for Time {
    fn add_assign(&mut self, rhs: Time) {
        self.0 += rhs.0;
    }
}

impl std::ops::SubAssign for Time {
    fn sub_assign(&mut self, rhs: Time) {
        self.0 = self.0.saturating_sub(rhs.0);
    }
}

/// A stopwatch (the port of `mll::utils::timer`): records a start instant; `elapsed()` = now - start.
#[derive(Clone, Copy, Debug)]
pub struct Timer(Instant);

impl Timer {
    /// Start a timer at the current instant (`timer::timer()`).
    pub fn start() -> Self {
        Timer(Instant::now())
    }
    /// Elapsed time since `start()` (`timer::get()`).
    pub fn elapsed(&self) -> Time {
        Time(self.0.elapsed())
    }
}
