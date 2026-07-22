use mll_fs::Mask;

fn m(mask: &str, name: &str) -> bool {
    Mask::new(mask).matches(name)
}

#[test]
fn glob() {
    assert!(m("*.act", "ann.act"));
    assert!(!m("*.act", "ann.seng"));
    assert!(!m("*.act", "act")); // '*' is one-or-more of the class
    assert!(m("?.act", "a.act"));
    assert!(!m("?.act", "ab.act"));
    assert!(m("weapon_*.txt", "weapon_ak47.txt"));
    assert!(!m("*.txt", "dir/a.txt")); // class excludes '/', no crossing
    assert!(m("ann.act", "ann.act"));
    assert!(!m("ann.act", "annxact")); // '.' escaped -> literal dot
    assert!(Mask::new("*.act").is_valid());
}
