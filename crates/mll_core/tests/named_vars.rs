// crates/mll_core/tests/named_vars.rs
use mll_core::named_vars::NamedVars;

fn sample() -> NamedVars {
    let mut nv = NamedVars::new();
    nv.set("width", "800");
    nv.set("title", "he said \"hi\"");
    nv
}

#[test]
fn get_set_order() {
    let mut nv = sample();
    assert_eq!(nv.get("width"), Some("800"));
    nv.set("width", "1024"); // overwrite keeps position
    assert_eq!(nv.get("width"), Some("1024"));
    let keys: Vec<_> = nv.iter().map(|(k, _)| k.clone()).collect();
    assert_eq!(keys, vec!["width", "title"]);
}

#[test]
fn text_format_is_exact() {
    let nv = sample();
    let s = nv.to_text();
    assert_eq!(
        s,
        "{\n\"width\" \"800\"\n\"title\" \"he said \\\"hi\\\"\"\n}"
    );
    let back = NamedVars::from_text(&s).unwrap();
    assert_eq!(back.get("title"), Some("he said \"hi\""));
    assert_eq!(back.to_text(), s); // roundtrip stable
}

#[test]
fn text_read_rejects_non_string_token() {
    // header ok but a bare (unquoted) token where a name is expected -> error
    let err = NamedVars::from_text("{\n bad \"v\"\n}");
    assert!(err.is_err());
}

#[test]
fn binary_format_is_exact() {
    let nv = sample();
    let bytes = nv.to_binary();
    // count = 2 (LE), then "width\0" "800\0" "title\0" "he said \"hi\"\0"
    let mut expect = Vec::new();
    expect.extend_from_slice(&2u32.to_le_bytes());
    for (k, v) in [("width", "800"), ("title", "he said \"hi\"")] {
        expect.extend_from_slice(k.as_bytes());
        expect.push(0);
        expect.extend_from_slice(v.as_bytes());
        expect.push(0);
    }
    assert_eq!(bytes, expect);
    let back = NamedVars::from_binary(&bytes).unwrap();
    assert_eq!(back.to_binary(), bytes); // roundtrip stable
}

#[test]
fn roundtrip_cyrillic_values() {
    let mut nv = NamedVars::new();
    nv.set("title", "Привет");

    let text = nv.to_text();
    let back_text = NamedVars::from_text(&text).unwrap();
    assert_eq!(back_text.get("title"), Some("Привет"));

    let bin = nv.to_binary();
    let back_bin = NamedVars::from_binary(&bin).unwrap();
    assert_eq!(back_bin.get("title"), Some("Привет"));
}
