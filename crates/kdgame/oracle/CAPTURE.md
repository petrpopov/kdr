# Capturing the original main-menu reference

The visual gate is intentionally deferred until macOS grants Screen Recording permission to the
Wine host.

1. Run the original `kdgame.exe` from
   `/Volumes/T7/Games/ParadiseCrackedRemaster` under Wine with `-nointro`.
2. Wait for the looping MainMenu videos to settle on a chosen frame.
3. Capture the exact 800×600 client area (no title bar or desktop).
4. Save it as `crates/kdgame/oracle/reference/mainmenu.png`.
5. Implement the comparison body in `tests/visual_gate.rs`: render `MenuScene` into a `Canvas`,
   encode PNG, mask the five animated video rectangles, and compare the remaining pixels within a
   documented tolerance.

Until the reference exists, `cargo test -p kdgame --test visual_gate` passes with an explicit
deferred message. This mirrors the established startup/vis_mesh oracle policy.
