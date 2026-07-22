// crates/mll_core/tests/printf.rs
// 3.14159 below is an arbitrary rounding-test literal, not an attempt at `f64::consts::PI`.
#![allow(clippy::approx_constant)]
use mll_core::printf::{sprintf, Arg};

#[test]
fn integers() {
    assert_eq!(sprintf("%d", &[Arg::I64(-42)]), "-42");
    assert_eq!(sprintf("%5d", &[Arg::I64(42)]), "   42");
    assert_eq!(sprintf("%-5d|", &[Arg::I64(42)]), "42   |");
    assert_eq!(sprintf("%05d", &[Arg::I64(42)]), "00042");
    assert_eq!(sprintf("%+d", &[Arg::I64(42)]), "+42");
    assert_eq!(sprintf("%x", &[Arg::I64(255)]), "ff");
    assert_eq!(sprintf("%#X", &[Arg::I64(255)]), "0XFF");
    assert_eq!(sprintf("%o", &[Arg::I64(8)]), "10");
    assert_eq!(sprintf("%u", &[Arg::U64(4294967295)]), "4294967295");
}

#[test]
fn strings_and_chars() {
    assert_eq!(sprintf("%s!", &[Arg::Str("hi".into())]), "hi!");
    assert_eq!(sprintf("%.3s", &[Arg::Str("hello".into())]), "hel");
    assert_eq!(sprintf("%5s", &[Arg::Str("ab".into())]), "   ab");
    assert_eq!(sprintf("%c", &[Arg::I64(65)]), "A");
    assert_eq!(sprintf("100%%", &[]), "100%");
}

#[test]
fn floats() {
    assert_eq!(sprintf("%.2f", &[Arg::F64(3.14159)]), "3.14");
    assert_eq!(sprintf("%8.2f", &[Arg::F64(3.14159)]), "    3.14");
    assert_eq!(sprintf("%.0f", &[Arg::F64(2.0)]), "2");
    assert_eq!(sprintf("%+.1f", &[Arg::F64(1.5)]), "+1.5");
}

#[test]
fn star_width_precision() {
    assert_eq!(sprintf("%*d", &[Arg::I64(5), Arg::I64(42)]), "   42");
    assert_eq!(sprintf("%.*f", &[Arg::I64(2), Arg::F64(3.14159)]), "3.14");
}
