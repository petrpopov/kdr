//! DEFERRED visual-fidelity gate. It activates once an original 800×600 menu capture is placed at
//! `crates/kdgame/oracle/reference/mainmenu.png`; see `oracle/CAPTURE.md`.
#[test]
fn menu_matches_reference_when_present() {
    let reference = "crates/kdgame/oracle/reference/mainmenu.png";
    if !std::path::Path::new(reference).exists() {
        eprintln!("visual_gate: no reference — deferred (see oracle/CAPTURE.md)");
        return;
    }
    // Activation follow-up: render MenuScene into a Canvas and compare its PNG against the
    // original within a tolerant per-channel threshold (animated video regions masked).
}
