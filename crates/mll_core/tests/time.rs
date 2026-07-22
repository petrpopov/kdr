// crates/mll_core/tests/time.rs
use mll_core::time::{Time, Timer};
use std::time::Duration;

#[test]
fn time_arithmetic_and_seconds() {
    let a = Time::from(Duration::from_millis(1500));
    let b = Time::from(Duration::from_millis(500));
    assert_eq!((a + b).seconds(), 2.0);
    assert_eq!((a - b).seconds(), 1.0);
    assert!(a > b && b < a && a != b);
    assert_eq!(a.seconds(), 1.5);
}

#[test]
fn time_saturating_sub_never_panics() {
    let a = Time::from(Duration::from_millis(100));
    let b = Time::from(Duration::from_millis(300));
    assert_eq!((a - b).seconds(), 0.0); // saturating, like unsigned tick subtraction clamped
}

#[test]
fn timer_measures_elapsed() {
    let t = Timer::start();
    std::thread::sleep(Duration::from_millis(20));
    let e = t.elapsed();
    assert!(e.seconds() >= 0.015, "elapsed {} too small", e.seconds());
}
