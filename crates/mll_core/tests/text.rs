use mll_core::text::{escape, read_quoted, unescape, write_quoted, Reader};

#[test]
fn escape_roundtrip() {
    let raw = "a\"b\\c\nd\re\tf";
    let esc = escape(raw);
    assert_eq!(esc, "a\\\"b\\\\c\\nd\\re\\tf");
    assert_eq!(unescape(&esc), raw);
}

#[test]
fn write_then_read_quoted() {
    let mut out = String::new();
    write_quoted(&mut out, "he said \"hi\"\tok");
    assert_eq!(out, "\"he said \\\"hi\\\"\\tok\"");
    let mut r = Reader::new(&out);
    assert_eq!(read_quoted(&mut r).unwrap(), "he said \"hi\"\tok");
}

#[test]
fn read_quoted_skips_leading_ws() {
    let mut r = Reader::new("   \n\t \"value\" rest");
    assert_eq!(read_quoted(&mut r).unwrap(), "value");
    r.skip_ws();
    assert_eq!(r.rest(), "rest");
}

#[test]
fn expect_literal_ok_and_err() {
    let mut r = Reader::new("  { x");
    assert!(r.expect_literal("{").is_ok());
    let mut r2 = Reader::new("  y");
    assert!(r2.expect_literal("{").is_err());
}

/// Robustness check: `read_quoted` operates on bytes, not chars. Confirm it does not
/// panic (and correctly round-trips) on multi-byte UTF-8 content such as Cyrillic text.
#[test]
fn read_quoted_non_ascii_no_panic() {
    let mut out = String::new();
    write_quoted(&mut out, "привет");
    let mut r = Reader::new(&out);
    assert_eq!(read_quoted(&mut r).unwrap(), "привет");
}

/// Robustness check: a trailing, unpaired `\` right at end-of-input makes `read_quoted`'s
/// `pos += 2` skip past `len` (it unconditionally treats `\` as the start of an escaped pair,
/// even with nothing after it). `rest()` must not panic when `pos > len`.
#[test]
fn reader_rest_safe_after_malformed_backslash() {
    let mut r = Reader::new("\"abc\\");
    let result = read_quoted(&mut r); // Err (unterminated); must not corrupt state
    assert!(result.is_err());
    assert_eq!(r.rest(), ""); // must not panic
}
