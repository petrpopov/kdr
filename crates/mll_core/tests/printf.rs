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

#[test]
fn integer_precision() {
    // Precision on integers = minimum number of digits (zero-padded).
    assert_eq!(sprintf("%.3d", &[Arg::I64(5)]), "005");
    // Zero value with precision 0 → no digits at all.
    assert_eq!(sprintf("%.0d", &[Arg::I64(0)]), "");
    // Width applies to the precision-padded digits (space-filled, not zero).
    assert_eq!(sprintf("%5.3d", &[Arg::I64(5)]), "  005");
    // Precision applies to hex digits too.
    assert_eq!(sprintf("%.4x", &[Arg::I64(255)]), "00ff");
}

#[test]
fn float_zero_flag_with_precision() {
    // The `0` flag still zero-pads floats even when a precision is given.
    assert_eq!(sprintf("%08.2f", &[Arg::F64(3.14159)]), "00003.14");
}

#[test]
fn cyrillic_literal_and_arg_preserved() {
    assert_eq!(
        sprintf("Привет, %s!", &[Arg::Str("мир".into())]),
        "Привет, мир!"
    );
    assert_eq!(sprintf("ошибка загрузки", &[]), "ошибка загрузки");
    assert_eq!(sprintf("%d файлов", &[Arg::I64(3)]), "3 файлов");
}

#[test]
fn string_precision_utf8_no_panic() {
    // A byte precision that would slice through a multi-byte char must not panic; it backs off to
    // the largest valid char boundary ≤ p (here 2 bytes → "h", since "é" starts at byte 1).
    let got = sprintf("%.2s", &[Arg::Str("héllo".into())]);
    assert_eq!(got, "h");
    assert!("héllo".starts_with(&got));
}
