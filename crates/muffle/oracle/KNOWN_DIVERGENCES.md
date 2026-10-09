# muffle — known divergences vs the original (documented, intentional)

Functional-reimpl policy: behavior is preserved where observable in game data;
platform/backend internals are NOT byte-matched. Each entry says what differs,
why, and how it was verified.

1. **DS3D rolloff curve. ✅ NO LONGER A DIVERGENCE — made faithful 2026-09-28**
   (recon `../recon/RECON-VOLUME-UNITS.md` §2, closes audit §A8's "linear to
   zero"). The original: listener `SetRolloffFactor(5.0)` once at Kernel init
   [ДИЗ 0x100154CD], per-buffer `SetMinDistance/SetMaxDistance` from the script's
   `distance min max`, buffers created WITHOUT `DSBCAPS_MUTE3DATMAXDISTANCE`
   [ДИЗ 0x1000E0C2..F5] ⇒ DirectSound3D inverse model with the volume FROZEN at
   the max-distance level (never zero beyond max). Ours now:
   `min/(min + 5.0·(d−min))` with `d` clamped to `max` (`math::distance_atten`).
   Consequences pinned by tests: the degenerate shipped `distance 15.0 9.0`
   never attenuates (clamped distance ≤ min); speech `distance 20.0 100.0`
   sits at ~0.167 at d=40 and freezes at ~0.048 beyond 100.
2. **Pan law.** Original: DS3D per-buffer 3D panning. Ours: linear balance from
   the azimuth projection on the listener's right vector `front × top`
   (center = unity both channels). ✅ Orientation made faithful 2026-10-09
   (A17a): kdgame hands `ISound` slot 14 the camera's look (`GraphPipe+0x60`),
   its OWN up (`+0x78`) and its eye (`+0x54`) [ДИЗ 0x4036A2..0x403762];
   `muffle.dll` (`0x10015F40`) passes eye → `SetPosition`, look/up →
   `SetOrientation`, flipping `z` on every vector (and on sources,
   [ДИЗ 0x1000EAC7]) — the engine world is right-handed, z-up. The port used
   to take world `+Y` as "up", which laid the right vector along the screen's
   vertical (a body at the bottom of the frame went ~88 % to the left
   channel). Still behavioral: the exact DS3D software pan curve (wine uses
   equal-power `sqrt` between speakers, i.e. −3 dB per channel at center;
   real Windows not measured). (Recon 2026-09-28: the original's `SetPan`
   path is provably inert — the pan-scale field defaults to 0 and no
   `DSBCAPS_CTRLPAN` flag is set [ДИЗ 0x10019270, 0x1000E0C2..F5] — ALL
   panning came from DS3D positioning.)
3. **Fade windows.** Original `Fader` ramp lengths are not observable in data.
   Ours: 5 ms declick on start/stop, 0.5 s theme crossfade (constants in
   voice.rs / theme.rs).
4. **`repeat 0`.** Parsed as `Some(0)` and treated as PLAY-ONCE (not loop) —
   evidence: the shipped blocks named `amb_onetime` / `lodinamic2d` use it.
   Bare `repeat` = infinite loop.
5. **Variant string (2-string emitSound/createEmitter). ✅ NO LONGER AN
   INTERPRETATION — CONFIRMED 2026-08-08 against kdgame's own call site.**
   The instruction to "re-verify when kdgame is ported" has been carried out:
   `kdgame.exe`'s `sub_558650` builds the variant as
   `"sounds/" + lowercase(name) + ".wav"` — it appends `.wav` only when `rfind`
   says the name does not already end in it, then prefixes `"sounds/"`.
   So a non-empty variant IS the VFS file path, exactly as this entry guessed.
   Recon: `docs/audit/recon-sound-danger-respawn.md`, question 1; the call
   itself goes through `Muffle::ISound::instance()` as a virtual, which is why
   `kdgame.exe` imports neither `emitSound` nor `createEmitter` by name.
   ⚠️ Still a divergence in ONE respect: nothing in the port calls any of this
   yet — `muffle` is a dependency of `kdgame` that no code invokes. Wiring is
   roadmap debt item 16.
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
