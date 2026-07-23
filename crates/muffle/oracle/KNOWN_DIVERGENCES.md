# muffle — known divergences vs the original (documented, intentional)

Functional-reimpl policy: behavior is preserved where observable in game data;
platform/backend internals are NOT byte-matched. Each entry says what differs,
why, and how it was verified.

1. **DS3D rolloff curve.** Original: DirectSound3D inverse-distance rolloff
   between `distance min max`. Ours: linear interpolation (1.0 at min, 0.0 at
   max); degenerate ranges (`distance 15.0 9.0` in gamelevel.seng) become a
   step at min. Behavioral choice per the spec; revisit with a direct-call
   capture only if a gameplay need appears.
2. **Pan law.** Original: DS3D per-buffer 3D panning. Ours: linear balance from
   the azimuth projection on `cross(UP, front)` (center = unity both channels).
   The left/right SIGN convention is pinned by our tests but not yet verified
   against the original's world handedness — re-pin at the kdgame port.
3. **Fade windows.** Original `Fader` ramp lengths are not observable in data.
   Ours: 5 ms declick on start/stop, 0.5 s theme crossfade (constants in
   voice.rs / theme.rs).
4. **`repeat 0`.** Parsed as `Some(0)` and treated as PLAY-ONCE (not loop) —
   evidence: the shipped blocks named `amb_onetime` / `lodinamic2d` use it.
   Bare `repeat` = infinite loop.
5. **Variant string (2-string emitSound/createEmitter).** Decompile proves:
   2nd string, empty => default. Grounded interpretation: a non-empty variant
   IS the VFS file path (the corpus ships file-less speech/gamelevel templates
   that must receive a file at call time). Re-verify against kdgame's call
   sites when kdgame is decompiled/ported.
6. **OGG decode.** symphonia vs the original's libVorbis 20030909: per-sample
   epsilon 2e-4 tolerance vs an ffmpeg reference (measured typically <1e-5).
   Vorbis is spec-deterministic; ULP-level differences are expected.
   Concretely: symphonia clamps its decoded Vorbis f32 output to the normalized
   **[-1, 1]** PCM range (matching the original's 16-bit DirectSound path, which
   physically cannot exceed full-scale), whereas a raw `ffmpeg -f f32le`
   reference keeps inter-sample reconstruction peaks slightly **>1.0**. So the
   OGG oracle (`tests/ogg_decode.rs`) clamps the ffmpeg reference to [-1, 1]
   before comparing; EPS stays 2e-4, and the measured max per-sample diff over
   the 6 real game OGGs was **~3.6e-7** (3.58e-7). The working ffmpeg for the
   oracle on this machine is `/opt/ffmpeg` (the Homebrew build is broken).
7. **Sample conversion scale.** i16 -> f32 as s/32768.0 (symphonia's
   convention), verified sample-exact vs an independent RIFF parser on real
   game WAVs.
8. **Threading.** Original: ONE `Worker` thread services all streaming +
   waitable timers. Ours: the cpal callback thread + one std::thread per
   streaming (theme) voice with a bounded chunk channel. Observable behavior
   (gapless streamed music, decoupled from render) is identical.
9. **Script loading.** Original lazy-loads scripts on first resolve miss
   (Kernel::findSound -> sub_10012910). Ours: explicit `load_script` at init
   (kdgame will feed all 8 .seng up front). Same resolved set.
10. **Singleton.** Original: global impl pointer + atexit teardown. Ours:
    `Mutex<Option<Sound>>` + explicit `shutdown()`; `instance()` becomes
    `Sound::with(closure)`.
11. **Resampling.** Original played buffers at the device format via DirectSound
    frequency conversion. Ours: offline linear resample to the device rate at
    load/stream time (identity when rates match — regression-tested exact).
12. **Themes force non-spatial** regardless of the def's `use3D` default
    (`theme MAINMENU` has no `no3D` yet is plainly music) — matches
    ThemeManager behavior; positional themes don't exist in the data.
