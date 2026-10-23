use mll_fs::FsPath;

fn parts(raw: &str) -> Vec<String> {
    FsPath::new(raw)
        .components()
        .map(|s| s.to_string())
        .collect()
}

// Строковую нормализацию сверяет `direct_call_replay::fs_path_matches_original_dll` по образцам
// оригинала; здесь — разбиение на части, которого в образцах нет.
#[test]
fn components_split_on_both_slashes_and_skip_empty_parts() {
    assert_eq!(
        parts("Scripts\\Acts\\ann.act"),
        ["scripts", "acts", "ann.act"]
    );
    assert_eq!(parts("/Pictures/Interface/"), ["pictures", "interface"]);
    assert!(parts("").is_empty());
    assert!(parts("/").is_empty());
    assert_eq!(FsPath::new("a/b/c").len(), 3);
}
