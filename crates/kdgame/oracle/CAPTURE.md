# Capturing original kdgame references

The original executable is not part of this repository. Captures must keep only non-proprietary
JSONL events and local screenshot paths; never commit maps, textures, binaries, or screenshots.

## M2 level stage trace

`capture_level.js` is a Frida agent. Its host driver must read the exact contents of
`map/LevelLoad.json`, call `rpc.exports.init(map_json)`, spawn or attach to the original
`kdgame.exe -nointro -nofilms -windowed -level h_house`, and write each string `send()` payload
verbatim as one JSON line to a local file. The agent uses the mapped `stlStringCStr` IAT method to decode the two actual
STL string arguments; it does not use guessed string-object offsets.

Validate a real capture before sharing it:

```bash
KDR_ORIGINAL_LEVEL_TRACE=/absolute/path/level-h_house.jsonl \
cargo test -p kdgame --test oracle_level_trace -- --nocapture
```

The trace must have one `level_enter`, all eight known stage callbacks exactly once, and a normal
`level_leave`. No trace has been committed: Wine exited 5; Parallels subsequently verified a matching
x86 Frida 17.16.4 server, remote spawn, exact module lookup, and hook initialization, but the
original reaches a pre-load `Power Of Law: Missions Exception` window and emits zero callbacks from
both the shared game and a temporary `C:\\KDR` copy. See `reference/README.md` for the exact local
paths and current pre-load-exception blocker, and `DEFERRED-PIXEL-GATE.md` for the M2.7 bounded
re-attempt (2026-07-29): both `kdgame.exe` and the stock ВЗ:ПИ 1.64 `polmis.exe` now reproduce the
SAME crash signature (`0xc0000005` at the same offset, same PE time stamp) under a non-interactive
Parallels launch -- new evidence the crash is shared stock-engine behavior, not a KDR-specific
regression, but still no reference frame.

## M1 menu image gate

The visual gate is intentionally deferred until macOS grants Screen Recording permission to the
Wine host.

1. Run the original `kdgame.exe` from
   `/Volumes/T7/Games/ParadiseCrackedRemaster` under Wine with `-nointro`.
2. Wait for the looping MainMenu videos to settle on a chosen frame.
3. Capture the exact 800×600 client area (no title bar or desktop).
4. Save it as `crates/kdgame/oracle/reference/mainmenu.png` only if project policy explicitly
   permits it.
5. Implement the comparison body in `tests/visual_gate.rs`: render `MenuScene` into a `Canvas`,
   encode PNG, mask the five animated video rectangles, and compare the remaining pixels within a
   documented tolerance.

Until the reference exists, `cargo test -p kdgame --test visual_gate` passes with an explicit
deferred message. This mirrors the established startup/vis_mesh oracle policy.
