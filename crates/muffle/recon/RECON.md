# muffle.dll — Recon Note (Phase 0)

_idalib decompile of a /tmp copy; exports/imports from `objdump -p`; internal architecture from the
~40 embedded RTTI class names. Image base `0x10000000`. Raw decompiles in `dump/` (gitignored)._

## Summary
`muffle.dll` (394 KB, **12 exports**, namespace `Muffle`) is the engine's **audio engine** — NOT a thin
wrapper. The public export surface is tiny (one interface class `ISound`), but the RTTI names reveal a
full game-audio stack inside (namespace `Muffle2` = the implementation): decoders, a DirectSound buffer
layer, positional emitters, a background worker thread, a music/"theme" system, and an **ANTLR-parsed
sound-script DSL** (the data-driven audio config). The public `ISound` is an abstract façade; the real
engine is injected a **`SndServices`** backend at init — a clean seam where DirectSound plugs in (and
where our cross-platform backend will).

## Imports (dependencies)
| DLL | role | our replacement |
|---|---|---|
| `DSOUND.dll` | **DirectSound8** output + 3D + effects (the audio backend) | **`cpal`** (cross-platform output) |
| `WINMM.dll` | Windows multimedia (timers / waveform) | std/`cpal` timing |
| `antlr.dll` | ANTLR 2.7 runtime — parses the **sound-script** | a Rust parser (`pest`/`nom`) |
| `mll_core.dll` | logging / utils / named_vars (✅ ported) | our `mll_core` crate |
| `stlport` / `MSVCR110` / `ole32` (COM for DSound) / `KERNEL32` / `USER32` | STL / CRT / COM / OS | `std` |

⇒ Backend is **replaced, not ported** (same policy as `stlport→std`, `zlib→miniz_oxide`): DirectSound →
`cpal`; the OGG/WAV decode → `symphonia`; the ANTLR sound-script → a Rust parser.

## Public API — `Muffle::ISound` (all 12 exports)
`ISound` is an **abstract interface** (vtable export `??_7ISound@Muffle@@6B@`); the concrete engine
(`MuffleImpl`/`Kernel`) lives behind it. Decompiled behavior:
- **`initInstance(SndServices* svc)`** (static) @ `0x160A0` — `operator new(0xBC)` (188-byte impl) then
  `sub_100161C0(svc)` to construct it; `atexit` teardown. **`SndServices` is the injected backend**
  (DirectSound device + file access), supplied by the caller (`kdgame`). ⇐ **the port seam.**
- **`instance() → ISound*`** (static) @ `0x16110` — singleton accessor.
- **`isInitialized() → bool`** (static) @ `0x16120` — `instance() != null`.
- **`shutInstance()`** (static) @ `0x16140` — destroy the singleton.
- **`emitSound(const string& name, float v)`** @ `0x1480` and **`emitSound(const string& a, const
  string& b, float v)`** @ `0x1450` — fire-and-forget one-shot. Both dispatch through the vtable:
  first `(*vtbl+32)(…)` (resolve the sound by name via the script), then `(*vtbl+24/+28)(…)` (play it).
  The `float` is the volume/gain; the 2-string form adds a second selector (likely a group/variant).
- **`createEmitter(const string& name) → auto_ptr<IEmitter>`** @ `0x13C0` and **`createEmitter(const
  string& a, const string& b)`** @ `0x1330` — create a **persistent, controllable source** (looping /
  3D-positioned), returned as an owning `auto_ptr<IEmitter>`. Dispatches `(*vtbl+32)` (resolve) then
  `(*vtbl+8/+12)` (build the emitter). `IEmitter`'s own methods (position/volume/play/stop) are
  **virtual and NOT exported** — recovered later from its vtable usage.
- ctor/copy-ctor/`operator=` for `ISound` (`0x12C0`/`0x12D0`/`0x12F0`).

So the whole game↔audio contract is: **init(services) · one-shot `emitSound(name, vol)` · persistent
`createEmitter(name) → IEmitter` (control via its interface) · instance/shutdown.** Small and clean.

## Internal architecture (from the RTTI class names — `Muffle2::*` = impl)
- **`Kernel`, `MuffleImpl`, `Worker`, `Work`, `Synchronized`** — the engine core + a **background worker
  thread** with synchronized work items (streaming/decoding off the caller thread). ⇒ multithreaded ✅.
- **`OggDecoder`, `WaveDecoder`, `Decoder`** — decode **OGG/Vorbis** (confirmed by embedded Vorbis error
  strings) and **WAV** to PCM. ⇒ our `symphonia` (both formats, pure Rust, iOS-friendly).
- **`BufferCtrl`, `BufferCtrlImpl`, `BufferCtrlMgr`, `SoundBuffer`** — the **DirectSound8 buffer** layer
  (primary buffer + per-voice secondary buffers). Strings confirm `CLSID_DirectSound8`/`IDirectSound8`,
  a Primary Buffer, 3-D algorithm selection, and an **effects path** ("buffer size is not great enough
  to enable effects processing" = DirectSound `DSFX`). ⇒ replaced by a `cpal` output + our mixer voices.
- **`Emitter`, `EmitterProxy`, `IEmitter`, `PlayingSound`, `PlayingSoundMgr`, `SoundStateSeeker`,
  `Fader`** — positioned/looping **sources**, the set of currently-playing sounds, and **volume faders**
  (fade in/out ramps). `"use3D"`/`"no3D"` toggles per-source 3D positioning (DirectSound3D). ⇒ our mixer
  voices with gain/pan/fade + a spatial (distance-attenuation) model.
- **`ThemeManager`, `ThemeSession`, `ThemeSessionProxy`, `IThemeSession`** — a **music / "theme"**
  system: background-music sessions selected per scene/context. ⇒ a music-layer in our engine.
- **`Script`, `IScript`, `SoundScriptParser`, `SoundScriptLexer`, `SoundScriptRecorder`,
  `SoundScriptParserTokenTypes`** — the **sound-script DSL** parsed via ANTLR (`antlr::CharScanner`/
  `InputBuffer` over an `istream`). Keywords seen: `theme`, `volume`, `use3D`/`no3D`. This is the
  **data-driven audio config** (which logical sound name → which file(s), volume, 3D, theme grouping,
  variants). ⇒ a Rust parser reproducing the same grammar/semantics.
- **`FileMgmt`, `FileMgmtWork`** — sound-file loading (through the VFS / `mll_fs`). ⇒ our `mll_fs` crate.
- Debug counters confirm the live object model: `PlayingSound count`, `SoundBuffer count`,
  `BufferCtrl count`, `Decoder count`, `Emitter count`.

## Where the user's requirements land (facts, not guesses)
- **Cross-platform + iPad** — backend seam is `SndServices` (injected). Replace with `cpal`
  (WASAPI/CoreAudio incl. **iOS**/ALSA/AAudio) + `symphonia` (pure-Rust OGG/WAV decode). No C libs ⇒ iPad-clean.
- **Doesn't fight the video engine** — audio already runs on its own `Worker` thread; `cpal` uses a
  dedicated audio callback thread, independent of the `wgpu` render thread. Decoupled by design.
- **Multithreaded / concurrent sounds** — the `Worker`/`Kernel` + `PlayingSoundMgr` mixing of many
  `PlayingSound`s. Maps to our mixer + a streaming thread.
- **Config-driven audio settings** — the **sound-script DSL** (ANTLR) IS the external config. Reproduce it.
- **Equalizer** — **no dedicated EQ/filter class exists**. The only DSP surface is (a) `Fader` (volume
  ramps) and (b) DirectSound's `DSFX` effects path (occlusion/reverb-style — the likely "muffle"). A
  user equalizer is **not** an original feature; a biquad EQ could be *added* later, but is not required
  to be faithful. Confirm the exact effect use from the sound-script grammar during the port.

## Rust port mapping (the plan seed)
| Original (`Muffle`/`Muffle2`) | Rust port |
|---|---|
| `ISound` façade (init/emit/createEmitter/instance) | `muffle::Sound` public API (keep the thin contract) |
| `SndServices` (injected DirectSound backend) | a `Backend` trait; default impl = **`cpal`** output |
| `OggDecoder`/`WaveDecoder` | **`symphonia`** (OGG/Vorbis + WAV) → PCM |
| `BufferCtrl`/`SoundBuffer` + `PlayingSoundMgr` | a **mixer** (N voices → `cpal` stream) |
| `Emitter`/`IEmitter`/`Fader` + `use3D` | mixer **voices** (gain/pan/fade + distance-attenuation) |
| `ThemeManager`/`ThemeSession` | a **music/theme** layer |
| `SoundScript*` (ANTLR) | a **Rust parser** for the sound-script DSL |
| `Kernel`/`Worker`/`Synchronized` | a **streaming/decode thread** + the `cpal` callback |
| `FileMgmt` | our `mll_fs` crate |

## The sound-script DSL — FOUND (`Data_unpacked/kdr_scripts/Scripts/Sound/*.seng`)
7 real script files (`sound`, `effects`, `music`, `gamelevel`, `character`, `interface`, `logic`;
416 lines total) = the **golden corpus** for the parser oracle. The grammar is a small declarative DSL:
```
effect <name> {            // a sound effect (SFX), referenced by emitSound/createEmitter(name)
    [repeat;]              // loop
    [no3D;] | [use3D;]     // spatial toggle (default 3D on)
    file "<vfs/path.wav>"; // the audio file (via mll_fs)
    [distance <min> <max>;]// 3D attenuation range (near = full, far = silent) — THE "muffle" effect
}
theme <name> { repeat; no3D; file "..."; }   // background music, played by the ThemeManager
// … line comments
```
⇒ `emitSound("bullet", vol)` resolves `effect bullet` and plays its `file` at `vol` with its
`distance` rolloff; `createEmitter("fierytrace")` builds a looping 3D source; `theme MIST_LOGO` is
music. **Confirms: "muffle" = 3D distance attenuation (`distance min max`), NOT a spectral equalizer.**
Audio assets: **2752 `.wav` + 22 `.ogg`** in `Data_unpacked/kdr_sounds*/` (SFX are WAV, music is OGG).

## Open questions for the port (resolve in Phase 1 / brainstorm)
1. **Sound-script grammar** — dump the ANTLR grammar/token types; find the actual script file(s) the
   game loads (via `Data_unpacked/`), so the Rust parser + a golden-corpus oracle are grounded in real data.
2. **`IEmitter` interface** — recover its vtable (position, velocity, volume, play/stop, loop) from usage.
3. **Effects extent** — does the script/engine actually enable `DSFX` (occlusion/reverb), or is "muffle"
   just 3D distance rolloff? Decide whether to model any spectral DSP.
4. **`emitSound`'s 2-string form + `createEmitter`'s 2-string form** — what's the second selector
   (group / variant / theme)? From the script semantics.
5. **Oracle strategy** — the decode path is byte/sample-exact verifiable (`.ogg`/`.wav` → PCM vs a
   reference decoder) = ground truth; the mixing/output path is not cross-backend byte-comparable →
   verify behaviorally. The **sound-script parse** is golden-corpus verifiable against real game scripts.
