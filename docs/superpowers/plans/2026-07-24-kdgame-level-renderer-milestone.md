# `kdgame.exe` Milestone 2 Static Level Renderer Implementation Plan

> **For agentic workers:** REQUIRED: Use superpowers:subagent-driven-development (if subagents available) or superpowers:executing-plans to implement this plan. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make New Game and `-level <name>` load any of the 32 shipped KDR `.mllev` maps, draw its static geometry with one base texture per material through a native-resolution wgpu pipeline, and provide a free inspection camera without regressing M1.

**Architecture:** Keep one winit/wgpu host and add a direct-GPU scene beside existing Canvas scenes. Extend the GPU-independent `vis_mesh` model with a pure render projection, parse the complete outer level document in `kdgame`, resolve the deliberately small base-texture shader subset, and build a level-owned wgpu renderer. Everything outside static geometry/base texture/static UV scale remains parsed or ledgered but inactive.

**Tech Stack:** Rust 2021, `storage`, `vis`, `vis_mesh`, `mll_core`, `skin_ui`, winit 0.30, wgpu 22, `glam`, `bytemuck`, shipped `.mllev`/`.shader`/TGA data, headless idalib, optional Frida/Parallels visual capture.

**Design spec:** `docs/superpowers/specs/2026-07-24-kdgame-level-renderer-milestone-design.md`

---

## File map

### Workspace/dependencies

- Modify `Cargo.toml` — add workspace `glam` and `bytemuck`.
- Modify `crates/kdgame/Cargo.toml` — add `storage`, `vis`, `vis_mesh`, wgpu, winit, glam,
  bytemuck, and pollster dependencies.

### Pure level/runtime data

- Modify `crates/vis_mesh/src/mesh.rs` — retain Normal3/TexCoord2 and expose render projection.
- Modify `crates/vis_mesh/src/lib.rs` — export renderer-neutral projection module/types.
- Create `crates/vis_mesh/tests/render_projection.rs` — renderer-channel and tracing regressions.
- Create `crates/kdgame/src/level/mod.rs` — level subsystem facade and shared errors.
- Create `crates/kdgame/src/level/document.rs` — exact outer `.mllev` grammar.
- Create `crates/kdgame/src/level/shader.rs` — brace AST and M2 material projection.
- Create `crates/kdgame/src/level/assets.rs` — level metadata, overlay index, decoded textures.
- Create `crates/kdgame/src/level/camera.rs` — projection and free-camera state.

### Presentation

- Modify `crates/skin_ui/src/scene.rs` — Canvas/GPU scene variants and real input events.
- Modify `crates/skin_ui/src/window.rs` — shared surface rendering, resize, letterbox, cursor mode.
- Create `crates/skin_ui/tests/scene_modes.rs` — scene switching and viewport/input math.
- Create `crates/kdgame/src/level/gpu.rs` — GPU resources, pipeline, buffers, textures, depth.
- Create `crates/kdgame/src/level/scene.rs` — `GameScene` lifecycle and controls.
- Create `crates/kdgame/src/shell/assets.rs` — extract/extend the existing overlay resolver.
- Modify `crates/kdgame/src/shell/{mod.rs,scenes.rs,app.rs}` — shared assets and game routing.
- Modify `crates/kdgame/src/{lib.rs,core/boot.rs}` — expose level module and explicit route data.

### Tests and evidence

- Create `crates/kdgame/tests/level_document.rs` — hermetic outer-format fixtures.
- Create `crates/kdgame/tests/level_corpus.rs` — all 32 real maps.
- Create `crates/kdgame/tests/shader_parser.rs` — hermetic shader subset.
- Create `crates/kdgame/tests/shader_corpus.rs` — all shipped shader files.
- Create `crates/kdgame/tests/game_route.rs` — New Game/`-level`/`-load`.
- Create `crates/kdgame/tests/gpu_smoke.rs` — offscreen renderer validation.
- Modify `crates/kdgame/recon/RECON.md` and create
  `crates/kdgame/recon/LEVEL-FORMAT.md` — grounded M2 recon.
- Create `crates/kdgame/oracle/capture_level.js` — original level-load stage capture.
- Create `crates/kdgame/tests/oracle_level_trace.rs` — original/port trace comparison.
- Modify `crates/kdgame/oracle/{CAPTURE.md,KNOWN_DIVERGENCES.md,portmap.json}`.
- Modify `crates/kdgame/{README.md,NEXT-SESSION-KICKOFF.md}`, `HANDOFF.md`, and
  `docs/current.md` only at the completion task.

## Chunk 1: Ground truth and renderer-neutral data

### Task 0: Create the execution branch and prove the baseline

**Files:**
- Read: `HANDOFF.md`
- Read: `docs/current.md`
- Read: `docs/00-canonical-module-flow.md`
- Read: `docs/superpowers/specs/2026-07-24-kdgame-level-renderer-milestone-design.md`
- Read: `docs/superpowers/plans/2026-07-24-kdgame-level-renderer-milestone.md`

- [ ] **Step 1: Load session memory and inspect the source tree**

Call Engram `mem_context(project="kdr")`, then run:

```bash
git status --short --branch
git diff -- HANDOFF.md docs/current.md
```

Expected: `main` at the M1 merge; the intentional M1 status changes may still be present;
untracked `AGENTS.md` must not be added.

- [ ] **Step 2: Preserve the intentional tracked diff**

```bash
git diff -- HANDOFF.md docs/current.md > /tmp/kdr-pre-m2-status-docs.patch
```

Expected: patch file contains only the known M1 status/launch-command changes, or is empty if they
were committed before this plan began.

- [ ] **Step 3: Create the feature branch in the current checkout**

```bash
git switch -c codex/kdgame-m2-level-renderer
```

Expected: the new branch is active; the intentional `HANDOFF.md`/`docs/current.md` changes remain
in place. Do not add the untracked root `AGENTS.md`. The user explicitly chose no worktree.

- [ ] **Step 4: Run the baseline**

```bash
KDR_GAME_DIR=/Volumes/T7/Games/ParadiseCrackedRemaster cargo test --workspace
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
```

Expected: exit 0 for all three commands. Record any pre-existing skip/future-incompat messages in
the execution log; do not fix unrelated warnings.

### Task 1: Finish just-in-time recon of the complete outer `.mllev` document

**Files:**
- Modify: `crates/kdgame/recon/RECON.md`
- Create: `crates/kdgame/recon/LEVEL-FORMAT.md`
- Create: `crates/kdgame/recon/raw/sub_41EF70.c`
- Create: `crates/kdgame/recon/raw/sub_41E660.c`
- Create: `crates/kdgame/recon/raw/sub_41FED0.c`
- Create: `crates/kdgame/recon/raw/sub_420670.c`
- Create: `crates/kdgame/recon/raw/sub_421F30.c`
- Create: `crates/kdgame/recon/raw/sub_4B12D0.c`
- Create: `crates/kdgame/oracle/map/LevelLoad.json`

- [ ] **Step 1: Copy the executable and dump the grounded functions**

```bash
mkdir -p /tmp/kdgame-m2-recon
cp /Volumes/T7/Games/ParadiseCrackedRemaster/kdgame.exe /tmp/kdgame-m2-recon/kdgame.exe
TARGET=/tmp/kdgame-m2-recon/kdgame.exe \
OUTDIR=/tmp/kdgame-m2-recon/dump \
DUMP_EAS='0x41EF70,0x41E660,0x41FED0,0x420670,0x421F30,0x4B12D0' \
.venv-ida/bin/python tools/ida_dump.py
cp /tmp/kdgame-m2-recon/dump/sub_*.c crates/kdgame/recon/raw/
```

Expected: six non-empty `sub_<EA>.c` decompilations; do not open the mounted original in idalib.

- [ ] **Step 2: Map every outer section helper**

For each call made by `sub_41EF70`, classify:

- input stream operation;
- section name/progress key;
- version/count fields;
- loop bounds;
- byte/block-size checks;
- downstream runtime owner.

Write the table into `LEVEL-FORMAT.md`. Unknown calls must be named `unknown_<ea>` and retain their
address; do not infer schemas from English labels alone.

- [ ] **Step 3: Ground the level/progress capture ABI**

Follow the xrefs from the `ld_loadlevel*` strings inside `sub_41EF70` to the shared progress-stage
callback. Decompile that callback and record its VA, RVA, calling convention, and argument
containing the stage key. Emit a machine-readable ABI map:

```bash
TARGET=/tmp/kdgame-m2-recon/kdgame.exe \
MAP_OUT=crates/kdgame/oracle/map/LevelLoad.json \
MAP_BINARY=kdgame.exe \
MAP_TARGETS='loadLevel=0x41EF70,progress=0x<grounded-callback-va>' \
.venv-ida/bin/python tools/ida_dump.py
```

Replace `<grounded-callback-va>` with the Task 2 finding before running the command. The resulting
JSON is the sole source for the Frida hook addresses/argument positions in Task 11.

- [ ] **Step 4: Pin renderer coordinate conventions**

Use the decompiled camera/matrix helpers plus representative `h_house` positions, normals, and UVs
to record:

- world up and forward axes;
- handedness;
- row-vector engine matrix → glam column-vector conversion;
- texture V direction after `skin_ui::tga` normalizes image origin.

Add one numeric example for every conversion to `LEVEL-FORMAT.md`. Do not postpone axis/UV flips
to visual trial-and-error inside the GPU task.

- [ ] **Step 5: Build a read-only byte walker in `/tmp`**

Use a throwaway Python script under `/tmp` to walk the exact framing derived above across all 32
maps. It must report each section path, start/end offset, count, and unconsumed bytes. It must not
scan arbitrarily for `"MASCEV04"`; tags are legal only at offsets established by the framing.

Run:

```bash
python3 /tmp/kdr_mllev_outer_probe.py \
  /Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/kdr_maps/Maps
```

Expected: 32 maps, every file ends at its declared structural boundary, and variations are listed.

- [ ] **Step 6: Commit the recon checkpoint**

```bash
git add crates/kdgame/recon crates/kdgame/oracle/map/LevelLoad.json
git commit -m "docs(kdgame): map the complete mllev level document"
```

### Task 2: Preserve render channels in `vis_mesh`

**Files:**
- Modify: `crates/vis_mesh/src/mesh.rs`
- Modify: `crates/vis_mesh/src/lib.rs`
- Create: `crates/vis_mesh/src/render.rs`
- Create: `crates/vis_mesh/tests/render_projection.rs`

- [ ] **Step 1: Write the failing projection test**

Create a synthetic repository containing one Shape with Position3, Normal3, TexCoord2, Index16,
Material, and Node objects. Assert:

```rust
let mesh = Mesh::from_repository(&repo);
let render = mesh.render_mesh();
assert_eq!(render.pieces[0].positions.len(), 3);
assert_eq!(render.pieces[0].normals.len(), 3);
assert_eq!(render.pieces[0].tex_coords.len(), 3);
assert_eq!(render.pieces[0].indices, vec![0, 1, 2]);
assert_eq!(render.pieces[0].material_name.as_deref(), Some("WallShad"));
```

Also construct `mesh.pieces()` and assert its trace triangle is unchanged.

- [ ] **Step 2: Run the test and verify the renderer data is missing**

```bash
cargo test -p vis_mesh --test render_projection -- --nocapture
```

Expected: FAIL because `RenderMesh`/`render_mesh` do not exist.

- [ ] **Step 3: Extend `RawPiece` without changing tracing**

Add `normals: Vec<Vector3>` and `tex_coords: Vec<Point2>` alongside existing vertices/indices.
Collect `ChannelData::Normal3` and `ChannelData::TexCoord2` by the same owning Shape reference.
Missing channels remain empty; do not synthesize data in `vis_mesh`.

- [ ] **Step 4: Add the pure render projection**

Implement `render.rs` with:

```rust
#[derive(Debug, Clone, PartialEq)]
pub struct RenderMesh {
    pub pieces: Vec<RenderPiece>,
    pub bounds: Obb3,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RenderPiece {
    pub name: String,
    pub positions: Vec<Point3>,
    pub normals: Vec<Vector3>,
    pub tex_coords: Vec<Point2>,
    pub indices: Vec<u16>,
    pub material_name: Option<String>,
    pub world: Matrix3,
}
```

`Mesh::render_mesh()` builds a rest-pose `MeshState`, resolves each piece's node matrix, resolves
the material name, and computes aggregate bounds. It returns owned renderer-neutral values and
imports no wgpu types.

- [ ] **Step 5: Run focused and regression tests**

```bash
cargo test -p vis_mesh --test render_projection -- --nocapture
cargo test -p vis_mesh
```

Expected: PASS; existing trace/animation tests remain unchanged.

- [ ] **Step 6: Commit**

```bash
git add crates/vis_mesh
git commit -m "feat(vis_mesh): expose renderer-neutral mesh geometry"
```

## Chunk 2: Level, shader, and asset loaders

### Task 3: Implement the exact outer `.mllev` reader

**Files:**
- Create: `crates/kdgame/src/level/mod.rs`
- Create: `crates/kdgame/src/level/document.rs`
- Modify: `crates/kdgame/src/lib.rs`
- Modify: `crates/kdgame/Cargo.toml`
- Create: `crates/kdgame/tests/level_document.rs`
- Modify: `crates/mll_core/src/io/binstream.rs` — cloneable structured stream errors.
- Modify: `crates/storage/src/{error,persistent,registry,repository,slot}.rs` and tests — fallible bounded repository decoding.
- Modify: `crates/vis/src/{animtrack,channel,material,node,optionset,particles,piece,polygroup,registry,shape}.rs` — fallible checked typed bodies.

- [ ] **Step 1: Add dependencies**

Add these direct path dependencies:

```toml
mll_core = { path = "../mll_core" }
storage = { path = "../storage" }
vis = { path = "../vis" }
vis_mesh = { path = "../vis_mesh" }
```

Do not rely on transitive dependencies. Do not add wgpu/math dependencies until their task.

- [ ] **Step 2: Write hermetic failing tests from grounded framing**

Construct a minimal binary document using test builders, not opaque checked-in game bytes. The complete document is one recursive archive beginning at offset zero:

```text
archive := u32 major, u32 minor, u32 root_count, entry[root_count]
entry := cstr name, u32 kind, u32 payload_size, u8 payload[payload_size],
         u32 child_count, entry[child_count]
```

Cover valid `root/general/shared/mesh`; two sequential repository children `mesh/0` and
`mesh/1`; named deferred sections after the mesh subtree; wrong archive version; wrong expected
path/name/count/kind; truncated payload/block; declared payload size/repository parse mismatch;
and trailing bytes. Canonical fixed counts are `root.children=2`, `root/general.children=6`, and
`root/general/shared.children=1`; `mesh` is `kind=1` with zero payload, while each numeric child
is `kind=0`, has zero children, and its declared payload is exactly one `MASCEV04` repository. All deferred
sections are consumed only by this recursive framing; never scan the full file for `MASCEV04`.

The public contract is:

```rust
let doc = LevelDocument::parse("fixture", &bytes)?;
assert_eq!(doc.meshes.len(), 2);
assert!(doc.sections.iter().any(|s| s.path.ends_with("/floors")));
assert_eq!(doc.consumed, bytes.len());
```

- [ ] **Step 3: Run and verify failure**

```bash
cargo test -p kdgame --test level_document -- --nocapture
```

Expected: FAIL because `kdgame::level::document` does not exist.

- [ ] **Step 4: Implement contextual errors**

Define:

```rust
pub struct LevelError {
    pub level: String,
    pub section: String,
    pub offset: usize,
    pub kind: LevelErrorKind,
}
```

Every reader helper accepts the current section path. No parser path may call `unwrap` on shipped
input.

- [ ] **Step 5: Lock the grounded grammar into this plan**

Before production parsing code, replace the remaining generic section wording in this task with
the exact field/loop table produced by Task 1, then review this chunk against
`LEVEL-FORMAT.md`. If the recon reveals a section whose boundary still cannot be derived without a
heuristic scan, stop and ask the user; do not code around the missing fact.

- [ ] **Step 6: Implement reader primitives and node headers**

Add a private cursor wrapper with checked `read_u16` (only if needed), `read_u32`, `read_cstr`,
and `take(len)`. Parse the archive header `{major, minor, root_count}` at offset zero, then each
recursive entry in the exact order `name, kind, payload_size, payload, child_count, children`.
Validate expected canonical names/contracts and include `level`, `section`, and header-start offset
in version/name/count errors. Run the malformed-header tests until they pass while the valid
full-document test still fails at repository restoration.

- [ ] **Step 7: Implement the mesh repository array**

Use `mll_core::io::IbinStream` and `storage::Repository::restore` with `vis::register_all` only
for the already-delimited payload of each `mesh/<n>` child. Validate its sequential decimal index,
`kind=0`, `child_count=0`, and exact `IbinStream::tell() == payload.len()` after restore. Convert
every restored repository with `Mesh::from_repository`; do not use alternate element headers or
magic-tag scanning. `Repository::restore` is the single bounded Storage framing decoder: it checks
counts/RLE/blob boundaries before factories allocate, and typed Vis factories are fallible. Preserve
Storage's major-only compatibility check. The document enforces aggregate entry/name/path/vector
allocation budgets with headroom above the 788-node corpus maximum; `SectionRecord.path` is lossy
display only and retains raw `name_bytes` identity.

Run the two-repository fixture and payload/truncation tests; expected PASS for mesh framing and
FAIL only at the first deferred section.

- [ ] **Step 8: Implement every deferred section boundary from Task 1**

Consume floors, objects, light/effect/sound, and every other observed sibling using its grounded
count/length grammar. Store:

- `Vec<Mesh>`;
- `Vec<SectionRecord { path, version, count, range }>`;
- `consumed`;
- typed or raw deferred-section metadata required to advance exactly without activating it.

Do not use tag searching as the primary parse mechanism.

- [ ] **Step 9: Run tests**

```bash
cargo test -p kdgame --test level_document -- --nocapture
```

Expected: all hermetic tests PASS.

- [ ] **Step 10: Commit**

```bash
git add Cargo.toml Cargo.lock crates/kdgame crates/mll_core crates/storage crates/vis   docs/superpowers/plans/2026-07-24-kdgame-level-renderer-milestone.md
git commit -m "feat(kdgame): parse the complete mllev document"
```

### Task 4: Parse shader files and select the M2 base material

**Files:**
- Create: `crates/kdgame/src/level/shader.rs`
- Create: `crates/kdgame/tests/shader_parser.rs`

- [ ] **Step 1: Write tokenizer/parser tests**

Cover:

- `//` comments and mixed keyword case;
- nested material/stage braces;
- quoted tokens;
- `map` and `clampmap`;
- `$lightmap`;
- `tcGen reflection`;
- static `tcMod scale`;
- ignored unknown directives;
- malformed/unbalanced braces with line/column errors.

- [ ] **Step 2: Write base-stage tests**

Use real-shaped fixtures:

```rust
assert_eq!(
    defs["msbeton_3shad"].base_material(),
    Some(BaseMaterial {
        texture: "textures/surface/betonc.tga".into(),
        uv_scale: [1.0, 1.0],
    })
);

assert_eq!(
    defs["hhb1window_1shad"].base_material().unwrap().texture,
    "textures/windows/glassbp.tga"
);
```

The second assertion proves the reflection stage is rejected even when it appears first.

- [ ] **Step 3: Run and verify failure**

```bash
cargo test -p kdgame --test shader_parser -- --nocapture
```

Expected: FAIL because the parser is absent.

- [ ] **Step 4: Implement generic AST plus the narrow projection**

Implement tokens, `ShaderFile`, `ShaderDef`, `ShaderStage`, and `Directive`. Preserve unknown
directives as name+arguments. Comparison is ASCII-case-insensitive; original spelling is retained
for diagnostics.

Implement the exact scoring from the design spec and multiply repeated `tcMod scale` values.
Do not interpret any other shader directive.

- [ ] **Step 5: Run tests and commit**

```bash
cargo test -p kdgame --test shader_parser -- --nocapture
git add crates/kdgame/src/level/shader.rs crates/kdgame/tests/shader_parser.rs
git commit -m "feat(kdgame): parse base texture shader stages"
```

### Task 5: Build the case-insensitive level asset resolver

**Files:**
- Create: `crates/kdgame/src/shell/assets.rs`
- Create: `crates/kdgame/src/level/assets.rs`
- Modify: `crates/kdgame/src/shell/{mod.rs,scenes.rs}`
- Modify: `crates/skin_ui/src/tga.rs`
- Create: `crates/kdgame/tests/level_assets.rs`

- [ ] **Step 1: Extract existing `Assets` without behavior changes**

Move the existing `Assets` type and overlay methods from `scenes.rs` to `shell/assets.rs`.
Re-export it from `shell::mod`. Run:

```bash
cargo test -p kdgame
```

Expected: existing M1 tests PASS before new behavior is added.

- [ ] **Step 2: Write failing resolver tests**

In a temp fixture create mixed-case paths under `kdr_textures` and `datavz`. Assert:

- slash and case normalization;
- exact first-wins priority:
  `kdr_scripts → kdr_maps → kdr_textures → kdr_pictures → kdr_sounds_new → kdr_sounds → datavz → game root`;
- `.mllev`, per-level shader, `startlevel.txt`, and TGA resolve;
- missing path returns structured `AssetError`;
- diagnostics deduplicate repeated missing texture lookups.

- [ ] **Step 3: Run and verify failure**

```bash
cargo test -p kdgame --test level_assets -- --nocapture
```

- [ ] **Step 4: Implement the indexed resolver**

At `Assets::new`, recursively index the eight roots above in that order, mapping a normalized
relative path to the first real path. Use `HashMap::entry(...).or_insert(...)`; a lower-priority
root must never replace an existing key. Normalize `\` to `/`, remove leading `./` or `/`, and use
`to_ascii_lowercase`.

Add:

```rust
pub fn level_bytes(&self, name: &str) -> Result<Vec<u8>, AssetError>;
pub fn level_shader_text(&self, name: &str) -> Result<String, AssetError>;
pub fn start_level(&self) -> Result<String, AssetError>;
pub fn texture_rgba(&self, logical: &str) -> Result<DecodedTexture, AssetError>;
```

Reject level names containing separators or `..`.

- [ ] **Step 5: Add TGA type-10 RLE support**

Write `skin_ui::tga` tests for raw and RLE packets, including packets crossing scanline boundaries.
Extend the decoder for true-color image type 10 while preserving type-2 and 16/24/32-bit behavior.
`texture_rgba` converts each decoded Canvas pixel explicitly:

```rust
let rgba = canvas.px.iter().flat_map(|p| {
    let [b, g, r, a] = p.to_le_bytes();
    [r, g, b, a]
}).collect();
```

Malformed/unsupported TGA returns `AssetError::Decode`, never a partial image.

- [ ] **Step 6: Add checkerboard fallback**

`DecodedTexture::checkerboard()` is 2×2 magenta/black RGBA8. Fallback occurs in material assembly,
not inside `texture_rgba`, so tests can still distinguish missing assets.

- [ ] **Step 7: Run tests and commit**

```bash
cargo test -p kdgame --test level_assets -- --nocapture
cargo test -p kdgame
git add crates/kdgame/src/shell crates/kdgame/src/level/assets.rs crates/kdgame/tests/level_assets.rs
git add crates/skin_ui/src/tga.rs
git commit -m "feat(kdgame): resolve level shaders and textures across overlays"
```

## Chunk 3: Shared host and native GPU scene

### Task 6: Extend `skin_ui` with Canvas/GPU scene modes

**Files:**
- Modify: `crates/skin_ui/src/scene.rs`
- Modify: `crates/skin_ui/src/window.rs`
- Create: `crates/skin_ui/tests/scene_modes.rs`
- Modify: `crates/kdgame/src/shell/scenes.rs`

- [ ] **Step 1: Write viewport math tests**

Extract pure functions:

```rust
pub fn letterbox(surface: (u32, u32), logical: (u32, u32)) -> Viewport;
pub fn surface_to_logical(viewport: Viewport, point: (f64, f64)) -> Option<(i32, i32)>;
```

Test 800×600, 1280×720, ultrawide, HiDPI physical dimensions, and points in black bars.

- [ ] **Step 2: Write scene-transition/input tests**

Use dummy Canvas and GPU scenes. Assert:

- `SceneCmd::Switch(SceneNode::Gpu(...))` preserves the driver graphics generation;
- GPU→Canvas works;
- real KeyCode and press/release states arrive;
- Canvas mouse input is inverse-letterboxed;
- GPU mouse delta is not converted to logical 800×600 coordinates.

- [ ] **Step 3: Run and verify failure**

```bash
cargo test -p skin_ui --test scene_modes -- --nocapture
```

- [ ] **Step 4: Implement public API**

Add the design-spec `SceneNode`, `GpuScene`, `GpuFrame`, `CursorMode`, `WindowPolicy`, and rich
`UiEvent`. Change `SceneCmd::Switch` to carry `SceneNode`; update all M1 scene constructors and
tests mechanically to wrap `SceneNode::Canvas`.

The replacement entry point is:

```rust
pub fn run_scenes<S: SoundPlayer>(
    initial: SceneNode,
    text: TextRenderer,
    sound: S,
    policy: WindowPolicy,
)
```

`WindowPolicy` has exactly `initial_size`, `logical_canvas`, `resizable`, `transparent`, and
`fullscreen`. When `fullscreen` is true, create `Fullscreen::Borderless(None)`.

- [ ] **Step 5: Make Canvas presentation letterbox-aware**

Upload the logical Canvas texture as before, clear the whole surface black, and call
`RenderPass::set_viewport` with the pure `letterbox` result before drawing the presentation
triangle. Update cursor mapping through `surface_to_logical`. Run only the viewport and existing
M1 Canvas tests; expected PASS.

- [ ] **Step 6: Add direct GPU frame presentation**

For `SceneNode::Gpu`, acquire the same surface texture, create one encoder, pass
view/device/queue/format/physical size through `GpuFrame`, let the scene encode, submit exactly
once, and present. Do not upload or draw the Canvas texture in this branch. Run the dummy
Canvas→GPU→Canvas transition test; expected PASS.

- [ ] **Step 7: Add complete input and cursor handling**

Set the game window resizable and opaque. Reconfigure on non-zero resize. Apply cursor grab/visible
state after each scene event; release it on focus loss. Implement
`ApplicationHandler::device_event` and translate `DeviceEvent::MouseMotion` into relative
GPU-scene mouse motion; cursor-position differences are not a substitute while the cursor is
locked.

Run the input tests until key press/release, wheel, mouse buttons, relative motion, resize, and
focus loss pass for both scene kinds.

- [ ] **Step 8: Run skin and M1 regression tests**

```bash
cargo test -p skin_ui
cargo test -p kdgame
```

Expected: PASS; at 800×600 Canvas pixels and hit coordinates are unchanged.

- [ ] **Step 9: Commit**

```bash
git add crates/skin_ui crates/kdgame/src/shell/scenes.rs
git commit -m "feat(skin_ui): support GPU scenes beside legacy canvas scenes"
```

### Task 7: Implement camera math

**Files:**
- Modify: `Cargo.toml`
- Modify: `crates/kdgame/Cargo.toml`
- Create: `crates/kdgame/src/level/camera.rs`
- Create: `crates/kdgame/tests/camera.rs`

- [ ] **Step 1: Add math dependencies**

```toml
glam = "0.29"
bytemuck = { version = "1", features = ["derive"] }
wgpu = "22"
```

Use `glam.workspace`, `bytemuck.workspace`, `wgpu.workspace`, `winit.workspace`, and
`pollster.workspace` from `crates/kdgame/Cargo.toml`. `winit` and `pollster` already exist in the
workspace dependency table; do not rely on `skin_ui` to expose them transitively.

- [ ] **Step 2: Write failing pure camera tests**

Test:

- bounds-based initial camera sees the bounds center;
- 60° vertical FOV is stable when aspect changes;
- far plane is `max(600, radius*4)`;
- WASD/QE movement scales by `dt` and speed;
- pitch clamps below ±90°;
- wheel changes speed within explicit min/max bounds;
- reset restores the initial pose.
- the grounded world-up/forward convention from Task 1 maps to the expected view direction.

- [ ] **Step 3: Implement minimal camera**

Use `glam::Mat4` only in kdgame rendering code. Convert the engine's row-vector `Matrix3` into glam
explicitly with a unit test; do not reinterpret raw bytes.

- [ ] **Step 4: Run and commit**

```bash
cargo test -p kdgame --test camera -- --nocapture
git add Cargo.toml Cargo.lock crates/kdgame
git commit -m "feat(kdgame): add bounds-framed free camera"
```

### Task 8: Implement the base-texture wgpu renderer

**Files:**
- Create: `crates/kdgame/src/level/gpu.rs`
- Create: `crates/kdgame/src/level/base_texture.wgsl`
- Create: `crates/kdgame/tests/gpu_smoke.rs`

- [ ] **Step 1: Write a GPU-independent draw-packet test**

Assemble a synthetic textured triangle. Assert vertex interleaving, material grouping, UV scale,
index format, finite transform, and bounds before touching wgpu. Use a four-color corner texture
to assert the grounded V convention; do not add an unproven V flip in WGSL.

- [ ] **Step 2: Write the offscreen smoke test**

Request a compatible adapter, falling back to software. If no adapter exists, print one explicit
skip reason and return. Render the triangle into a 64×64 RGBA target plus depth texture, copy it to
a mapped buffer, and assert:

- no validation error;
- at least one pixel differs from clear color;
- both checker colors or fixture texture colors occur;
- depth ordering hides a farther overlapping triangle.

- [ ] **Step 3: Run and verify failure**

```bash
cargo test -p kdgame --test gpu_smoke -- --nocapture
```

- [ ] **Step 4: Implement POD draw and uniform layouts**

Use `bytemuck` POD types for `GpuVertex { position, uv }`, camera/model uniforms, and static UV
scale. Convert engine matrices numerically through the Task 7 helper; do not cast their memory.
Run the GPU-independent draw-packet test; expected PASS while the offscreen test still fails.

- [ ] **Step 5: Implement GPU textures and bind groups**

Upload explicit RGBA8 bytes as sRGB textures. Create one repeat sampler and one bind group per
deduplicated texture. Verify the corner-color orientation subtest before adding the render
pipeline.

- [ ] **Step 6: Implement pipeline and depth resources**

Pipeline policy:

- surface format supplied by `GpuFrame`;
- color target replacement, opaque alpha;
- depth format `Depth32Float`;
- depth compare `Less`, writes enabled;
- triangle list;
- no culling;
- repeat sampler;
- sRGB RGBA8 textures.

Depth texture is keyed by `(width,height)` and recreated after resize. Cache textures by normalized
logical path and pipelines by surface format.

Use an explicit two-phase lifetime:

```rust
pub struct PreparedLevel {
    pub draws: Vec<PreparedDraw>,
    pub textures: Vec<DecodedTexture>,
    pub bounds: Obb3,
}

pub struct GpuLevel {
    format: wgpu::TextureFormat,
    depth_size: (u32, u32),
    // pipeline, depth, GPU textures/bind groups, vertex/index buffers
}

impl GpuLevel {
    pub fn create(frame: &GpuFrame<'_>, prepared: &PreparedLevel) -> Result<Self, GpuError>;
    pub fn render(
        &mut self,
        frame: &mut GpuFrame<'_>,
        prepared: &PreparedLevel,
        camera: &Camera,
    ) -> Result<(), GpuError>;
}
```

`PreparedLevel` is CPU-only and exists before a wgpu device. `GpuLevel` is created lazily on the
first GPU render. A size change recreates depth only; a surface-format change recreates the
pipeline before drawing.

- [ ] **Step 7: Implement WGSL**

Vertex shader transforms `model * view_projection`, passes `uv * uv_scale`; fragment shader samples
one texture. No light, vertex color, alpha discard, or additional stages.

- [ ] **Step 8: Make lazy creation and recreation tests pass**

Run offscreen renders twice at the same size, then after resize, then with a second target format
when supported. Assert GPU buffers/textures are not rebuilt on resize, depth is rebuilt, and the
pipeline is rebuilt only for a format change.

- [ ] **Step 9: Run and commit**

```bash
cargo test -p kdgame --test gpu_smoke -- --nocapture
git add crates/kdgame/src/level crates/kdgame/tests/gpu_smoke.rs
git commit -m "feat(kdgame): render depth-tested base-texture geometry"
```

## Chunk 4: End-to-end scene, corpus, and finish

### Task 9: Wire `GameScene`, New Game, and direct level boot

**Files:**
- Create: `crates/kdgame/src/level/scene.rs`
- Modify: `crates/kdgame/src/level/mod.rs`
- Modify: `crates/kdgame/src/core/boot.rs`
- Modify: `crates/kdgame/src/shell/{app.rs,scenes.rs}`
- Create: `crates/kdgame/tests/game_route.rs`

- [ ] **Step 1: Write route tests**

Assert:

- New Game reads `startlevel.txt`;
- `-level bar` chooses `bar`;
- `-level` wins over startlevel;
- names containing separators are rejected;
- `-load save1` returns the explicit M8-deferred diagnostic route;
- load errors construct an error Canvas scene with Back, not a panic.
- `-fs` forces `WindowPolicy.fullscreen=true`;
- `-windowed` forces false;
- with neither flag, `system.video.windowed=0/1` controls the policy;
- windowed initial size is 1280×720 and logical Canvas remains 800×600.

- [ ] **Step 2: Run and verify failure**

```bash
cargo test -p kdgame --test game_route -- --nocapture
```

- [ ] **Step 3: Implement `GameScene::load`**

Pipeline:

```text
Assets level bytes
  → LevelDocument
  → Mesh::render_mesh for every static mesh repo
  → per-level ShaderFile
  → BaseMaterial per piece
  → decoded texture or checkerboard
  → GPU draw packets
  → bounds-framed Camera
```

This produces CPU-only `PreparedLevel`; it must not create wgpu resources.

Print one summary:

```text
kdr level h_house: repos=N pieces=N triangles=N materials=N textures=N fallback=N
```

- [ ] **Step 4: Implement controls**

Track pressed keys across events, update movement in `tick(dt)`, apply relative mouse delta only
while captured, change speed from wheel, reset on R, and switch to a freshly constructed MainMenu
on Escape while releasing cursor capture.

On first `render`, create `GpuLevel` from `GpuFrame`; retain it for later frames. If creation or
rendering fails, store the error, clear the current frame red, and have the next `tick` switch to
the Canvas diagnostic scene.

- [ ] **Step 5: Replace the M1 stub**

`Route::IntoGame` creates `GameScene` directly after films. `Transition::IntoGame` from MainMenu
reads startlevel and switches to `SceneNode::Gpu`. Preserve all other menu transitions.
Replace `_config` in `shell/app.rs` with a used `config`, derive:

```rust
let fullscreen = options.fullscreen.unwrap_or(!config.video().windowed);
let policy = WindowPolicy {
    initial_size: (1280, 720),
    logical_canvas: (800, 600),
    resizable: true,
    transparent: false,
    fullscreen,
};
```

Pass `SceneNode` and `policy` into the new `run_scenes` signature.

- [ ] **Step 6: Run focused tests**

```bash
cargo test -p kdgame --test game_route -- --nocapture
cargo test -p kdgame
```

- [ ] **Step 7: Commit**

```bash
git add crates/kdgame
git commit -m "feat(kdgame): enter rendered levels from menu and CLI"
```

### Task 10: Gate all 32 maps and the shader corpus

**Files:**
- Create: `crates/kdgame/tests/level_corpus.rs`
- Create: `crates/kdgame/tests/shader_corpus.rs`

- [ ] **Step 1: Write the level corpus test**

Resolve `$KDR_MAPS`, otherwise use the mounted default and skip clearly if unavailable. Sort files.
For every `.mllev`:

- parse complete document;
- assert `consumed == file.len()`;
- assert at least one mesh/piece/triangle;
- assert finite positions, UVs, transforms, and bounds;
- assert every index is in range;
- build all draw packets without a GPU;
- collect material/texture fallbacks.

Assert exactly 32 files on the canonical data set. Print one deterministic summary row per map.

- [ ] **Step 2: Write the shader corpus test**

Walk all shipped `.shader` files in overlay priority order. Assert every file parses structurally,
definitions have unique normalized names within their effective overlay, and every selected UV
scale is finite. Print counts of definitions, base stages, lightmap-only/unsupported definitions,
and parse errors.

- [ ] **Step 3: Run corpus gates**

```bash
KDR_GAME_DIR=/Volumes/T7/Games/ParadiseCrackedRemaster \
KDR_MAPS=/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/kdr_maps/Maps \
cargo test -p kdgame --test level_corpus -- --nocapture

KDR_GAME_DIR=/Volumes/T7/Games/ParadiseCrackedRemaster \
cargo test -p kdgame --test shader_corpus -- --nocapture
```

Expected: 32 level successes and zero shader parse errors. Missing base textures may be reported
but must be deterministic and entered in `KNOWN_DIVERGENCES.md`.

- [ ] **Step 4: Commit**

```bash
git add crates/kdgame/tests
git commit -m "test(kdgame): gate every shipped map and shader file"
```

### Task 11: Update oracle evidence and perform native visual validation

**Files:**
- Create: `crates/kdgame/oracle/capture_level.js`
- Create: `crates/kdgame/tests/oracle_level_trace.rs`
- Modify: `crates/kdgame/oracle/CAPTURE.md`
- Modify: `crates/kdgame/oracle/KNOWN_DIVERGENCES.md`
- Modify: `crates/kdgame/oracle/portmap.json`
- Create: `crates/kdgame/oracle/reference/README.md`

- [ ] **Step 1: Capture the original stage trace through Frida**

Task 1 must identify the image-base-relative RVAs and signatures for the original level loader and
its progress-stage callback. Encode only those grounded RVAs in `capture_level.js`; attach to
original `kdgame.exe -level h_house` and emit JSON lines:

```json
{"event":"level_enter","level":"h_house"}
{"event":"stage","name":"ld_loadlevelgeom"}
{"event":"stage","name":"ld_loadlevelpass"}
{"event":"level_leave","ok":true}
```

Capture through Wine when stable or Parallels otherwise, following `oracle/CAPTURE.md`. Do not
guess argument positions: copy them from the Task 1 ABI map.

- [ ] **Step 2: Compare original and port stage order**

Have the Rust level loader emit the same logical trace into a test collector. The
`oracle_level_trace` test reads captured JSON when `KDR_ORIGINAL_LEVEL_TRACE` is set and asserts
that every original stage occurs in the same relative order. Inactive M2 runtime sections may
complete immediately but may not disappear from the trace.

- [ ] **Step 3: Record the structural oracle**

Document the per-map repo/piece/triangle/material/fallback summary and link it to the exact corpus
test command. Map recon addresses to Rust owners in `portmap.json`.

- [ ] **Step 4: Document intentional M2 visual divergences**

Explicitly list:

- no `$lightmap`;
- unlit/full-bright materials;
- opaque/two-sided rendering;
- no reflection/multipass/animation/environment sky;
- no runtime objects/effects/lights/sounds;
- free camera rather than tactical camera;
- checkerboard fallback inventory.

Each entry names M2.1–M8 as its destination.

- [ ] **Step 5: Launch `h_house`**

```bash
KDR_GAME_DIR=/Volumes/T7/Games/ParadiseCrackedRemaster \
cargo run -p kdr-game --bin kdr -- -nointro -nofilms -windowed -level h_house
```

Verify:

- real geometry is visible;
- base textures repeat at plausible density;
- no large pieces disappear during camera movement;
- WASD/QE/mouse/wheel/R work;
- resize preserves vertical FOV;
- Escape returns to MainMenu.

Save a screenshot path and observation in `oracle/reference/README.md`; do not commit proprietary
game textures or screenshots unless repository policy explicitly permits them.

- [ ] **Step 6: Smoke two contrast maps**

Run the same command for `bar` and `final` (or the two maps identified by corpus metrics as most
different). Record load summary and visible result.

- [ ] **Step 7: Commit**

```bash
git add crates/kdgame/oracle crates/kdgame/src crates/kdgame/tests/oracle_level_trace.rs
git commit -m "docs(kdgame): record the M2 level renderer oracle"
```

### Task 12: Full verification, documentation, and implementation handoff

**Files:**
- Modify: `crates/kdgame/README.md`
- Modify: `crates/kdgame/NEXT-SESSION-KICKOFF.md`
- Modify: `HANDOFF.md`
- Modify: `docs/current.md`
- Modify: `docs/superpowers/specs/2026-07-24-kdgame-master-roadmap-design.md`

- [ ] **Step 1: Run format and focused tests**

```bash
cargo fmt
KDR_GAME_DIR=/Volumes/T7/Games/ParadiseCrackedRemaster cargo test -p vis_mesh
KDR_GAME_DIR=/Volumes/T7/Games/ParadiseCrackedRemaster cargo test -p skin_ui
KDR_GAME_DIR=/Volumes/T7/Games/ParadiseCrackedRemaster cargo test -p kdgame
```

Expected: PASS.

- [ ] **Step 2: Run workspace verification**

Use `superpowers:verification-before-completion`:

```bash
KDR_GAME_DIR=/Volumes/T7/Games/ParadiseCrackedRemaster cargo test --workspace
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
```

Expected: all exit 0. Do not claim completion from earlier or partial output.

- [ ] **Step 3: Update durable status**

Mark M2 complete only if:

- 32-map corpus passed;
- shader corpus passed;
- native `h_house` visual gate passed;
- M1 regression passed;
- full workspace verification passed.

Set the next work item to **M2.1 lightmaps**, not M3, because the user explicitly requested
iterative material fidelity after proving the base texture.

- [ ] **Step 4: Commit the final M2 checkpoint**

```bash
git add HANDOFF.md docs/current.md docs/superpowers/specs/2026-07-24-kdgame-master-roadmap-design.md \
  crates/kdgame/README.md crates/kdgame/NEXT-SESSION-KICKOFF.md
git commit -m "docs: mark kdgame base-texture level renderer complete"
```

- [ ] **Step 5: Review the branch**

Run:

```bash
git status --short
git log --oneline --decorate main..HEAD
git diff --stat main...HEAD
```

Expected: only scoped M2 changes, intentional status-document changes, and frequent checkpoint
commits; untracked `AGENTS.md` remains untouched.

- [ ] **Step 6: Finish the development branch**

Use `superpowers:finishing-a-development-branch`. Do not merge or push without completing its
verification and integration choice.

## Deferred-work guardrail

While executing this plan, do **not** implement:

- lightmaps or any shader stage beyond base texture + static scale;
- alpha/blend/cull/reflection/animated shader behavior;
- entity activation, SKN2, animation, `.act`, `.grid`, tactical movement, combat, AI, or save/load;
- a separate game window or a CPU renderer;
- pixel-equality gates against the fully lit original frame.

If one of these appears necessary to make the base-texture path function, stop and present the
specific dependency and smallest boundary change to the user before changing the plan.
