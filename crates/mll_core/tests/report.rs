use mll_core::report::{ReportKind, Reporter};

#[test]
fn sections_and_reports_render() {
    let mut r = Reporter::new();
    r.set_caption("KDR crashed");
    r.set_message("access violation");
    r.set_section("system", "os=win\ncpu=x86");
    r.set_section("temp", "will be removed");
    r.remove_section("temp");
    r.add_report(ReportKind::Error, "bad thing");
    r.add_report(ReportKind::Warning, "iffy thing");
    let out = r.render();
    assert!(out.contains("KDR crashed"));
    assert!(out.contains("access violation"));
    assert!(out.contains("system"));
    assert!(out.contains("os=win"));
    assert!(!out.contains("will be removed"));
    assert!(out.contains("[ERROR] bad thing"));
    assert!(out.contains("[WARNING] iffy thing"));
}

#[test]
fn panic_hook_installs() {
    // Smoke test: installing must not panic and returns a guard we can drop.
    Reporter::install_panic_hook(Reporter::new());
}
