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

// %g/%G ground truth was captured value-for-value from the ORIGINAL mll_core.dll under wine
// (oracle/harness/direct_call, 2026-09-28). The ONLY adjustment vs the captured bytes is the
// documented exponent-width divergence: the original prints 3 exponent digits (`1.23457e+006`,
// `1e-005`), the port prints a 2-digit minimum (`1.23457e+06`, `1e-05`) — KNOWN_DIVERGENCES.md.
#[test]
fn g_style_selection_and_zero_stripping() {
    // |x| >= 1e6 → e-style; below → f-style with stripped trailing zeros.
    assert_eq!(sprintf("%g", &[Arg::F64(1234567.0)]), "1.23457e+06");
    assert_eq!(sprintf("%g", &[Arg::F64(123456.0)]), "123456");
    assert_eq!(sprintf("%g", &[Arg::F64(12345.678)]), "12345.7");
    // X = -4 boundary stays f-style; X = -5 switches to e-style.
    assert_eq!(sprintf("%g", &[Arg::F64(0.0001)]), "0.0001");
    assert_eq!(sprintf("%g", &[Arg::F64(0.00001)]), "1e-05");
    // Trailing zeros removed; the point goes when no fraction survives.
    assert_eq!(sprintf("%g", &[Arg::F64(1.0)]), "1");
    assert_eq!(sprintf("%g", &[Arg::F64(100.0)]), "100");
    assert_eq!(sprintf("%g", &[Arg::F64(2.5)]), "2.5");
    assert_eq!(sprintf("%g", &[Arg::F64(0.0)]), "0");
    // %G uppercases E; the sign leads, zeros stripped.
    assert_eq!(sprintf("%G", &[Arg::F64(1234567.0)]), "1.23457E+06");
    assert_eq!(sprintf("%g", &[Arg::F64(-0.000012345)]), "-1.2345e-05");
}

#[test]
fn g_precision() {
    // P=3: the style switch is P > X (strictly), so X=3 already goes e-style.
    assert_eq!(sprintf("%.3g", &[Arg::F64(1234.5)]), "1.23e+03");
    assert_eq!(sprintf("%.3g", &[Arg::F64(123.4)]), "123");
    assert_eq!(sprintf("%.3g", &[Arg::F64(0.00012345)]), "0.000123");
    assert_eq!(sprintf("%.3g", &[Arg::F64(0.000012345)]), "1.23e-05");
    assert_eq!(sprintf("%.3g", &[Arg::F64(0.0123456)]), "0.0123");
    assert_eq!(sprintf("%.3g", &[Arg::F64(0.5)]), "0.5");
    // Precision 0 is taken as 1 (C99).
    assert_eq!(sprintf("%.0g", &[Arg::F64(42.0)]), "4e+01");
    // '#' keeps the trailing zeros and the decimal point.
    assert_eq!(sprintf("%#g", &[Arg::F64(1.0)]), "1.00000");
    // High precision keeps f-style for X=0 and round-trips all 17 digits.
    assert_eq!(
        sprintf("%.17g", &[Arg::F64(std::f64::consts::PI)]),
        "3.1415926535897931"
    );
}

#[test]
fn g_magnitude_bump_through_rounding() {
    // X is the exponent AFTER rounding to P digits: 999999.9 rounds to 1.00000e+06 (X=6) →
    // e-style with stripped zeros, while 999999.4 stays X=5 → f-style.
    assert_eq!(sprintf("%g", &[Arg::F64(999999.9)]), "1e+06");
    assert_eq!(sprintf("%g", &[Arg::F64(999999.4)]), "999999");
    assert_eq!(sprintf("%g", &[Arg::F64(9999999.0)]), "1e+07");
}

#[test]
fn g_width_and_zero_flag() {
    assert_eq!(sprintf("%12g", &[Arg::F64(0.0001)]), "      0.0001");
    assert_eq!(sprintf("%-12g", &[Arg::F64(0.0001)]), "0.0001      ");
    // The 0 flag zero-pads %g after the sign (C99 includes g/G; original: `00000.0001`).
    assert_eq!(sprintf("%010g", &[Arg::F64(0.0001)]), "00000.0001");
}
