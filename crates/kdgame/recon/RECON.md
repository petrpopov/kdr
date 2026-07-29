# kdgame.exe — Recon (Phase 0)

_Recon of the final executable, `kdgame.exe` (KDR / ВЗ:ПИ 1.64 engine host). This note
covers (a) the whole-exe map for context, and (b) the **boot → main-menu subsystem** in
depth, which is the scope of **Milestone 1** (see
`docs/superpowers/specs/2026-07-24-kdgame-boot-menu-milestone-design.md`). Deeper per-subsystem
recon happens just-in-time as each later milestone is planned._

Binary: `/Volumes/T7/Games/ParadiseCrackedRemaster/kdgame.exe` (3.3 MB, x86-32, VS2012/MSVCR110,
image base `0x400000`, entry `0x64012f`). Work on a `/tmp` copy. Raw recon dumps in `recon/raw/`
(regenerate with `TARGET=/tmp/kdgame_copy.exe OUTDIR=/tmp/kdgame_recon .venv-ida/bin/python
tools/pe_recon.py`).

## 1. Whole-exe scale & shape
- **10 041 functions**, 4403 strings, **975 RTTI class names** (`recon/raw/rtti_classes.txt`).
  kdgame.exe is **the entire game**, not a module — as much code as all the engine DLLs combined,
  several times over. It MUST be ported as a sequence of sub-projects (milestones), not one plan.
- **Imported DLLs (19):** our ported engine — `mll_core`, `muffle`, `vis`, `vis_mesh`, `mutual`
  (+ `stlport` which we replace with `std`; `Storage`/`mll_fs` come transitively via vis/vis_mesh);
  third-party we replace — `antlr` (→ Rust parser), `binkw32` (→ offline transcode, see spec),
  `ijl10` (Intel JPEG — **no JPEG assets exist**, drop/stub); OS — `DDRAW`, `DINPUT`, `GDI32`,
  `USER32`, `KERNEL32`, `ADVAPI32`, `SHELL32`, `SHLWAPI`, `ole32`, `MSVCR110`.
- **Graphics is a real Direct3D7 fixed-function device, not a software rasterizer** — corrected by
  `recon/SHADER-RENDER-STATE.md` (M2.2): the exe `QueryInterface`s the DirectDraw7 object for
  `IID_IDirect3D7` (verified byte-for-byte at `unk_69ADD0`), calls `IDirect3D7::CreateDevice`, and
  drives the resulting `IDirect3DDevice7` (`VShader`, `VRegion`, `VirtualTexture`, `Camera` classes
  are the material/scene layer on top of it) through `SetRenderState`/`SetTextureStageState`/
  `SetTransform`, confirmed against the real D3D7 vtable slot offsets. `DDRAW`-only imports simply
  reflects that D3D7 is obtained via COM off the DirectDraw7 object rather than a separate D3D DLL
  import (normal for this API generation), not that rasterization is hand-rolled. Cross-platform:
  present the frame via our existing **wgpu** path (`skin_ui`), reproducing the fixed-function
  render state (blend/cull/depth/alpha-test) rather than the D3D7 call sequence itself.
- **Input:** only `DirectInputCreateEx` → winit.
- **Scripts:** full **ANTLR 2.7 C++ runtime** linked (`CharScanner`/`LLkParser`/`TreeParser`/AST)
  → kdgame runs `.act` game-logic scripts through it. Replace with a Rust parser (later milestone).
- **Subsystems (from RTTI vocabulary):** game logic `*Act`(82)/`*Strategy`(59)/entities
  (`Human`/`Vehicle`/`Weapon`/`Item`/`Thing`/`Unit`)/`Hex`/`Path`; UI
  `*Screen`(49)/`*Menu`/`*Widget`/`Icon`/`Cursor`/`Sheet`/`Console`; renderer
  `Camera`/`VShader`/`VRegion`/`VirtualTexture`; media Bink/JPEG.

## 2. The engine is data-driven (settles the "what does the engine do" question)
The game (KDR **or** stock ВЗ:ПИ) is defined entirely by external resources; the engine is a
generic interpreter. Evidence:
- Script/config trees referenced by the exe: `/logic /items /units /weapons /vehicles /characters
  /species /access /traders /inventory /item_sets /spawn /interface /gamescreen`.
- **`.act` = a quest/trigger DSL** (ANTLR-parsed). Sample (`kdr_scripts/Scripts/acts/0_trigger.act`):
  ```
  counter nturns;
  strigger add_player = context(pd_5floor,0):camfocus(player)&add_hero(player);
  trigger inc_nturns  = on_start_turn : inc(nturns);
  trigger clear_nturns = on_leave_level(aqua)|on_leave_level(metro)|... : reset(nturns);
  ```
  `event : action`. 53 `.act` files hold all story/NPC/mission/spawn logic.
- `scripts/startlevel.txt` = `h_house` (starting level is data).
- `Data_unpacked/datavz/` (stock ВЗ:ПИ base) + `kdr_*` overlays (KDR content) — KDR is layered on
  ВЗ:ПИ data. Free-movement vs mission-gating, exit points, one-way global transitions
  (Lower/Upper/Sky city, Space station), phase enemy swaps — **all in data** (`.act` triggers +
  `.mllev` exit points + spawn scripts), not engine code.
- ⇒ **Port the engine; the shipped data makes it the game** (DevilutionX model). Playability is
  tested by running real data.

## 3. Boot → main-menu subsystem (Milestone-1 scope, from decompile)
Decompiled functions in `recon/raw/` (`sub_46B020`, `sub_46BCE0`, `sub_67A800`, `sub_4ADFB0`,
`sub_678F90`). ABI: MSVC `__thiscall`/`__cdecl`, STLport strings on the stack.

**Single instance** (`sub_4ADFB0`): `CreateMutexA(NULL, FALSE, "CheckExistInstanceForPowerOfLaw")`;
throws `CasusImprovisus` on failure. → cross-platform lock file (like `startup`'s `fs2` lock).

**Config** (`sub_67A800`): path = `<base>\system.cfg`; loaded into a **dotted-key registry**
queried as `sub_48F550("system.video.driver" | ".device" | ".bpp" | ".freq" | ".windowed" |
".triple")`. Matches the config our C++ `Options` reconstruction reads/writes. Window is **hardcoded
800×600** (`sub_46BCE0`: `v63=800; v64=600`); fullscreen(=2) vs windowed(=1) from
`system.video.windowed` and the `-fs` flag.

**Boot film sequence** (`sub_46B020`): if `sub_43D2D0("-nointro") == 0` (flag absent), enqueue three
films in order — **`pub_logo.bik` → `mist_logo.bik` → `intro.bik`** — and play them via
`SafetyBinkPlayer` (a `DDFrame::Controller`). Logical names `vmi_pub_logo`/`vmi_mist_logo`/
`vmi_intro` map to these files. Then:
```
if ( "-level" present || "-load" present ) sub_4797D0(1);   // boot straight into game
else                                       sub_4797D0(0);   // go to main menu
```

**Menu launcher** (`sub_46BCE0`, references `mainmenu_no_film`): sets up the DirectDraw video mode
(`DDFrame::VideoMode`, driver/device/bpp/freq/triple-buffer from config), plays the film queue
frame-by-frame with skip handling (mouse/keys → `byte_70DCC1`/`byte_70DC89`), honours `-nofilms`,
pauses/resumes `Muffle::ISound` around playback. Films load from `<cwd>\Video\<name>`.

**Native CLI flags already present:** `-nointro`, `-nofilms`, `-fs`, `-level <name>`, `-load <save>`
(parsed via `sub_43D2D0(name)` = "is flag present"). The user's desired custom launch options map
onto these (skip-intro, boot-into-save, boot-into-level) — Milestone 1 replicates them faithfully
and adds `-config <profile>` / `-windowed` / `-console`.

## 4. Menu is data-driven TSV (Milestone-1 scope)
Menu/screen definitions are **tab-separated tables** in `Data_unpacked/kdr_scripts/Scripts/interface/*.txt`
(header row of column names + one row per widget). Example `MainMenu.txt`:
- Columns: `name type region image tip button_image_{normal,selected,pushed}
  button_sound_{normal,selected,pushed} text_font text_color text_text text_align` (other screens add
  `static_states static_image{0,1} static_sound_click slide_step link`).
- 800×600 canvas; background `pictures/interface/MainMenu/interface.tga`.
- Widget types: **`button`** (3-state tga + 3 sounds + tip; names `game/options/cinematic/credits/exit`),
  **`widget`** with a `.bik` = an embedded looping **video** decoration (`binks-kdr/bink1..3.bik`,
  `logo.bik`, `rain.bik`), `widget` with `.tga` = static image, **`static`** = checkbox (n states),
  **`slider`**.
- Screens: `MainMenu.txt`, `OptionsMenu.txt`/`OptionsScreen.txt`/`System.txt`/`Video.txt`/`Audio.txt`,
  `SaveLoad.txt`, `CreditsMenu.txt`/`CreditsTiles.txt`, `VideoMenu.txt`, `TipOfTheDay.txt`, `System.txt`.
  Base set in `datavz/Scripts/Interface/` (`Console.txt`, `Cursors.txt`, `Frame.txt`, `LoadMenu.txt`,
  `SaveMenu.txt`, `Loading.txt`).
- New Game → `new_game` → `scripts/startlevel.txt` (`h_house`). Milestone 1 stubs the actual level
  load.

This maps almost 1:1 onto `skin_ui` (`raster`/`tga`/`text`/`Hotspot`/`SlideShow`/`TextPanel`/tips/
audio/wgpu present) + `startup`'s tokenizer discipline. New generic bits for `skin_ui`: a
`VideoWidget` (via a `VideoSource` seam) and a TSV widget-table loader.

## 5. Boot videos on disk
`Video/`: `mist_logo.bik` (14.3M), `pub_logo.bik` (5.2M), `intro.bik` (3.1M), `episode1-4.bik`
(63/16/19/18M — mid-game cutscenes, later), `add_final.bik`. `binks-kdr/`: `bink1-3.bik`, `logo.bik`,
`rain.bik`, `sign.bik`, `heartbeat0.bik` (menu-background loops). All Bink1. Transcoded offline to
H.264/MP4 (see spec); assets never committed (read from the game dir).

## 6. M2 level document recon

`PoLGameLevel::load` is `sub_41EF70` (VA `0x41EF70`, raw dump
`raw/sub_41EF70.c`). It opens `maps/<level>.mllev` as a bounded `PoL::VFileBuf`
stream, dispatches all eight `ld_loadlevel*` progress keys, loads global plus
level shader files, the optional `.grid`, and then consumes the complete level
archive. Geometry, pass/object metadata, optional lightmaps, effects and
sounds are separate loader phases; M2 validates all of them but activates only
the mesh array's static geometry.

The byte-level document and hook ABI are recorded in
[`LEVEL-FORMAT.md`](LEVEL-FORMAT.md). In particular, the mesh repository array
is entered only through its declared recursive archive entry/count/payload-size
framing: never find arbitrary `MASCEV04` bytes in the whole file. The shared stage hook is
`sub_40F1D0` (RVA `0xF1D0`), whose first cdecl stack argument is the stage-key
STL string; its machine-readable map is `oracle/map/LevelLoad.json`.
