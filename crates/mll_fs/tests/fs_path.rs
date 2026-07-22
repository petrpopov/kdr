use mll_fs::FsPath;

fn parts(raw: &str) -> Vec<String> {
    FsPath::new(raw)
        .components()
        .map(|s| s.to_string())
        .collect()
}

#[test]
fn normalization() {
    assert_eq!(
        parts("Scripts\\Acts\\ann.act"),
        ["scripts", "acts", "ann.act"]
    );
    assert_eq!(parts("/Pictures/Interface/"), ["pictures", "interface"]);
    assert_eq!(parts("a/b/c"), ["a", "b", "c"]);
    assert_eq!(parts("SINGLE"), ["single"]);
    assert!(parts("").is_empty());
    assert!(parts("/").is_empty());
    assert_eq!(
        FsPath::new("MixEd\\Slash/Style").to_str(),
        "mixed/slash/style"
    );
    assert_eq!(FsPath::new("a/b/c").len(), 3);
}
