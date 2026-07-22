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

---

# Phase 0.5 — DEEP RECON (full decompile, 2026-07-23)

_All five open questions above are now ANSWERED from the binary. idalib full-decompile of ~80 funcs
(`dump/deep/*.c`, gitignored) + vtable walk (`dump/_orientation.txt`) via `muffle_recon.py`. Facts below
are from the decompile, not guesses. RVAs are file offsets (add image base `0x10000000` for VA)._

## Object model (proven)
- **`MuffleImpl`** (the concrete `ISound`, 188 bytes = `operator new(0xBC)`): `{ vtable; SndServices* svc;
  Kernel kernel /*embedded @ +8*/ }`. Singleton pointer in `dword_10060874`; `instance()` returns it;
  `initInstance(svc)` = `new(0xBC)` + ctor `sub_100161C0` + `atexit(shutInstance)`.
- **`Kernel` ctor** (`sub_100153F0`): stores `svc`; `svc->vt[+20]()` → param to `DirectSoundCreate8(&guid,
  param)` (device/window); builds Primary Buffer; `svc->vt[+16]()` → a second service (VFS root); starts
  the `Worker`; sets master volume via `BufferCtrl::vt[+60]`. ⇒ **`SndServices` (injected backend) exposes
  at least: a device/window handle (`vt+20`), a VFS/service handle (`vt+16`), and a file-open-by-name
  callback** used by `FileMgmt` (`sub_1000C2C0`: try disk `stat` else `svc`-callback → stream handle;
  null → throw `"File not found: "`). In our port: `Backend` trait = `cpal` output + `mll_fs` for files.

## `ISound` impl behaviour — `MuffleImpl` vtable (@ RVA `0x3f844`)
| slot | RVA | meaning |
|--|--|--|
| [0] +0 | `0x16a60` | **debug dump** (prints `PlayingSound/Synchronized/Work/SoundBuffer/BufferCtrl/Decoder/Emitter count`), NOT the dtor |
| [2] +8 | `0x163b0` | `createEmitter` build, **2-string** (name, variant) → `sub_10015B00` → `EmitterProxy` |
| [3] +12 | `0x16310` | `createEmitter` build, **1-string** (variant = empty string) |
| [6] +24 | `0x166e0` | `emitSound` one-shot, **1-string**: resolve → **gain = record.volume × arg** → spawn `PlayingSound` (`sub_10013710`) |
| [7] +28 | `0x164c0` | `emitSound` one-shot, **2-string**: **if 2nd string empty → default**, else resolve(name)+variant |
| [8] +32 | `0x168e0` | **`resolve(name)`** → `Kernel::findSound` |
| others | | dtor, master vol get/set, pause/resume, per-frame update |

- **Gain law (proven):** final voice gain = the script block's **`volume`** (default `1.0` = `1065353216`)
  **× the `float` passed to `emitSound`/`emitSound`**. Distance attenuation applies on top (3D voices).
- **2nd string selector (answered Q4):** it's a **variant/sub-name**; **empty → fall back to a default**
  (`kernel + 12`). Both `emitSound(a,b,vol)` and `createEmitter(a,b)` pass it into `resolve`.

## `Kernel::findSound` = resolve (`sub_10015DD0`, answers Q1/Q4)
`v = lookup(name)` in the parsed record DB; **if missing, lazy-load the script** (`sub_10012910(0,
"Muffle", …, name)`) then retry. So a logical name → its `effect/theme/ambient/speech/debug/menu` record.

## `IEmitter` interface — 10-slot vtable (@ RVA `0x3f72c`; concrete `EmitterProxy` @ `0x3f758` forwards to `Muffle2::Emitter`) — answers Q2
`Emitter` fields (dword idx): **position vec3 @ [6..8]**, **velocity vec3 @ [9..11]**, **orientation/cone
dir vec3 @ [12..14]**, **`PlayingSound*` @ [15]**.
| slot | Emitter fn | meaning |
|--|--|--|
| [0] | `0x12670` | dtor |
| [1] | `0x11de0` | **play(a,b)** — spawn a `PlayingSound` bound to this emitter (inc. count) |
| [2] | `0x11de0`(defaults) | **play()** with stored defaults |
| [3] | `0x12360` | buffer/render op (allocates from a `[+12..+16]` byte range) — likely re-arm/rebuild; low-priority |
| [4] | `0x12090` | **setPosition(vec3)** (writes [6..8], only if changed) |
| [5] | `0x121b0` | **setVelocity(vec3)** (writes [9..11]) |
| [6] | `0x11f70` | **setOrientation(vec3)** (writes [12..14]) |
| [7] | `0x122d0` | **setVolume(float)** (forwards to `PlayingSound[+24].vt[+4]`) |
| [8] | `0x11d10` | **isPlaying() → bool** (scans the emitter's playing-sound list) |
| [9] | `0x12760` | returns constant `1` — `isValid()`/capability |
⇒ our `Emitter` = a controllable 3D voice: `play/stop`, `set_position/velocity/orientation`, `set_volume`,
`is_playing`. (`stop` is one of the "no-arg" slots; exact slot TBD but the set is clear.)

## `IThemeSession` — 6-slot vtable (@ `0x3f7e4`; `ThemeSessionProxy` @ `0x3f808`) — answers theme streaming (Q3-ish)
dtor + ~5 methods (play/stop/setVolume/fade/isPlaying). `ThemeManager` (`Muffle2::ThemeManager`) owns the
music sessions; a `theme` block streams an OGG via the same `Decoder`→`SoundBuffer` pump, no3D, looped.

## Decoder pipeline — pull, streamed on the Worker thread
- **`Decoder`** interface (5 slots): dtor + **`read(nFrames)`** + format/rewind/length.
- **`WaveDecoder`** (`sub_100185D0` ctor, `sub_10018A00` read): parse **RIFF/`WAVE`/`fmt `** (magics
  `'RIFF'`/`'WAVE'`/`'fmt '`); **PCM only** (throws `No riff`/`No wave`/`No fmt`/`Unknown fmt chunk`/
  `Unsupported bits per sample count`); `read` pulls `basic_istream::read` in **0x3000-frame blocks** →
  push to `SoundBuffer` (`sub_1000CD20`). `blockAlign @ +28`, position `@ +44`.
- **`OggDecoder`** (`sub_10018240` read): **libVorbis** (`Xiph.Org libVorbis I 20030909`), `ov_read`-style
  `sub_1001F910` into 0x3000-frame blocks → `SoundBuffer`. Errors `Bitstream is not Vorbis data` /
  `Vorbis version mismatch` / `Invalid Vorbis bitstream header`. `channels/blockAlign @ +7dw`, ov state `@ +190/+191`.
- ⇒ **`symphonia`** decodes both WAV(PCM) + OGG(Vorbis) → PCM; **our mixer pulls** frames (same pull model).

## Backend (DirectSound → cpal)
- Only DSOUND import = **`DirectSoundCreate8`**. Kernel builds device (`sub_10002000`) + **Primary Buffer**
  (`sub_10002310`), selects a 3-D algorithm, optional **DSFX** effects path (string *"buffer size is not
  great enough to enable effects processing"*). Per-voice: `SoundBuffer` (secondary DS buffer) +
  `BufferCtrl`/`BufferCtrlImpl` (volume/pan/frequency/3-D) + `BufferCtrlMgr`. Master vol at init via `BufferCtrl vt[+60]`.
- ⇒ replace with a **`cpal` output stream + our mixer**; DS "3-D + volume/pan" become our per-voice DSP
  (gain/pan/distance-attenuation). **No evidence any `.seng` enables spectral DSFX** — `distance`/`cone` are
  geometric 3-D only ⇒ **EQ stays deferred / faithful = attenuation only** (confirms the earlier decision).

## Threading & IO
- **`Worker`** via `_beginthreadex`; `Synchronized`/`Work` queue; `CreateWaitableTimerA`/`SetWaitableTimer`
  + events (`WaitForMultipleObjects`) = the streaming pump; `timeBeginPeriod`/`timeGetTime` for timing.
- Files: `FileMgmt` via the `SndServices` open-callback OR disk `stat` + `CreateFileMappingA`/`MapViewOfFile`
  (mmap). ⇒ our **streaming `std::thread`** feeding the `cpal` callback; files via **`mll_fs`** (read to buffer).
- `mll_core` coupling is **one import** — `debug::reporter::do_add_report` (logging) only.

## `.seng` grammar — FULL token set (from the lexer literals table `sub_100055E0`) — answers Q1
The parser accepts **more keywords than the shipped scripts use**. Token id in parens:
- **Block categories (6):** `effect`(14) · `theme`(13) · `ambient`(17) · `speech`(15) · `debug`(18) · **`menu`(16)**
- **Properties:** `file`(7) · `repeat`(8) · `use3D`(9) · `no3D`(10) · `distance`(11) · **`cone`(12)** · `volume`(26)
- **Lifecycle/flags:** **`precache`(23)** · **`discard`(24)** · **`except`(25)** · **`permanent`(27)**
- `FILE_NAME` = the quoted-string literal token.

Grammar (declarative): `<category> <name> { <property>; … }`. `distance min max` = 3-D rolloff;
`cone` = DS 3-D sound cone (angles); `volume f` = base gain (× the API arg); `repeat`/`repeat 0` = loop;
`use3D`/`no3D` = spatialization toggle; `permanent`/`discard`/`precache` = lifecycle hints. A faithful
Rust parser **accepts the full set** (unknown-in-corpus keywords parse to fields, mostly no-op for us).
The 8 shipped `.seng` (incl. non-empty `music.seng` = `theme MIST_LOGO/AFRICA/…`, `interface.seng` =
`theme MAINMENU/CREDITS` + `effect RAIN/CONSOLE/COMMON`) are the golden parse corpus.

## Net effect on the 5 open questions
1. Grammar — **DONE** (full token table above; 8 golden files). 2. `IEmitter` — **DONE** (9-method table).
3. Effects extent — **geometric 3-D only** (distance+cone), no spectral DSFX in data ⇒ EQ deferred.
4. 2-string forms — **variant/sub-name, empty → default**. 5. Oracle — decode sample-exact + parse golden
+ mixer behavioral (unchanged, now grounded).
