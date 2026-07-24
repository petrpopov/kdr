# `kdgame.exe` Milestone 2 — Static Level Renderer Design

**Status:** approved on 2026-07-24
**Depends on:** completed M1 boot/menu shell and the ported `Storage`/`vis`/`vis_mesh` stack.

## 1. Goal

New Game and `-level <name>` must open a real shipped `.mllev` level in the existing native
application, display its static geometry with base TGA textures through wgpu, and allow the user
to inspect the map with a free camera.

The loader must be generic across all 32 KDR maps. `h_house` is the primary interactive visual
gate, not a hardcoded special case.

## 2. Success criteria

- All 32 `Data_unpacked/kdr_maps/Maps/*.mllev` files parse without heuristic whole-file tag scans.
- Every outer level section is structurally consumed and reported, even when its runtime behavior
  is deferred.
- Static mesh repositories become typed render geometry without losing normals or texture
  coordinates.
- Per-level material names resolve against the shipped shader definitions.
- Each material draws one ordinary base texture and honors a static `tcMod scale`.
- The world uses a native-resolution depth-tested wgpu pass.
- Resize, fullscreen, 16:9, ultrawide, and HiDPI update projection and viewport correctly.
- M1 films and menus still render and accept input.
- All deferred shader and gameplay capabilities are explicitly recorded.

## 3. Grounded original behavior

Targeted recon established:

- `sub_41EF70` is the `PoLGameLevel` staged load orchestrator.
- It loads `maps/<level>.mllev`, the level shader set, `models/<level>.grid`, lightmaps, effects,
  objects, and sounds.
- Progress keys include `ld_loadlevel`, `ld_loadlevelgeom`, `ld_loadlevelpass`,
  `ld_loadlevelobj`, `ld_loadlevellght`, `ld_loadleveleff`, `ld_loadlevelsound`,
  and `ld_loadlevelend`.
- `sub_421F30` resolves level shader/environment information.
- `sub_4B12D0` reads `Scripts/camera.txt`; shipped values include free-camera near plane `1.0`
  and far plane `600.0`.
- The original uses one window and a software rasterizer inside `kdgame.exe`; DirectDraw presents
  the finished frame.

This port preserves the one-host observable model but intentionally replaces the original
rasterizer with wgpu.

## 4. Scope

### Included

- complete outer `.mllev` structural reader;
- mesh-array framing and typed `MASCEV04` repositories;
- renderer projection from `[Vis.*]` data;
- base material extraction from the per-level `.shader`;
- base TGA texture decode and GPU upload;
- static UV scale;
- opaque, two-sided, depth-tested rendering;
- free debug camera;
- New Game and direct `-level` routing;
- native viewport and legacy Canvas letterboxing;
- corpus, regression, and GPU smoke tests;
- recon/oracle/deferred ledgers.

### Excluded from this plan

- `$lightmap`;
- transparency, blending, alpha test, material culling, z-bias;
- reflection, multipass, animated UV, waves, glow;
- environment/sky shader rendering;
- level objects and entities;
- `.SKIN`/`.SKEL` and animation;
- `.grid`, tactical floors, turns, movement, and pathfinding;
- `.act` scripts and quests;
- combat, AI, save/load, HUD, spatial audio, runtime lights/effects;
- faithful tactical camera;
- reconstruction of the original CPU rasterizer.

The master roadmap assigns every excluded capability to M2.1–M9.

## 5. Architecture

### 5.1 Unified Canvas/GPU scene host

`skin_ui` keeps one `winit` event loop and one `wgpu::Surface`. It supports two scene kinds:

```rust
pub enum SceneNode {
    Canvas(Box<dyn Scene>),
    Gpu(Box<dyn GpuScene>),
}

pub trait GpuScene {
    fn tick(&mut self, dt: Duration, ctx: &mut SceneCtx) -> SceneCmd;
    fn on_event(&mut self, event: UiEvent, ctx: &mut SceneCtx) -> SceneCmd;
    fn render(&mut self, ctx: &mut SceneCtx, frame: &mut GpuFrame<'_>);
    fn cursor_mode(&self) -> CursorMode;
}

pub struct GpuFrame<'a> {
    pub device: &'a wgpu::Device,
    pub queue: &'a wgpu::Queue,
    pub encoder: &'a mut wgpu::CommandEncoder,
    pub color: &'a wgpu::TextureView,
    pub format: wgpu::TextureFormat,
    pub width: u32,
    pub height: u32,
}
```

Canvas scenes retain their current `render() -> Canvas` contract. `SceneCmd::Switch` carries a
`SceneNode`, allowing `MainMenu → GameScene → MainMenu` without recreating graphics state.

`WindowPolicy` supplies initial size, resizability, transparency, fullscreen, and the logical
Canvas size. The game policy starts as an opaque resizable 1280×720 window unless `-fs` requests
native borderless fullscreen. A Canvas is centered in the largest aspect-preserving viewport;
unused pixels are black.

The shell derives the policy once:

```rust
let fullscreen = options.fullscreen.unwrap_or(!config.video().windowed);
let policy = WindowPolicy {
    initial_size: (1280, 720),
    logical_canvas: (800, 600),
    resizable: true,
    transparent: false,
    fullscreen,
};
run_scenes(initial, text, sound, policy);
```

`-fs` and `-windowed` override `system.video.windowed`; without either flag the config controls
fullscreen. The old driver/device indices do not select a modern resolution.

### 5.2 Input

`UiEvent` carries real input rather than the M1 placeholder key value:

- key code plus pressed/released state;
- cursor position and relative motion;
- mouse button state;
- wheel delta;
- resize, scale-factor, and focus changes;
- close.

Canvas scenes receive coordinates inverse-mapped through the letterbox viewport. GPU scenes
receive physical coordinates/deltas. Mouse-look requests locked+hidden cursor, falling back to
confined on platforms where locking is unavailable. Relative motion comes from winit
`DeviceEvent::MouseMotion`, not cursor-position differences while locked.

### 5.3 Level document

`kdgame::level::document` owns the outer kdgame level grammar. It must not use an unrestricted
search for `"MASCEV04"` because that tag can occur coincidentally inside blobs. Recon comes first,
then the parser consumes:

- root/general/shared node hierarchy;
- counted mesh repository array and its exact inter-element framing;
- floors;
- objects;
- light/effect/sound and other observed siblings.

Runtime activation is separate from structural parsing. M2 converts only mesh repositories to
render assets, while retaining typed section metadata and exact byte ranges for future milestones.

Errors include file, section path, byte offset, expected construct, and actual value.

### 5.4 Render projection

`vis_mesh` remains GPU-independent. Its renderer seam is pure data:

```rust
pub struct RenderMesh {
    pub pieces: Vec<RenderPiece>,
    pub bounds: Obb3,
}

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

`RawPiece` is extended to retain `Normal3` and `TexCoord2`. Existing tracing uses only positions
and indices and must remain behaviorally unchanged. Node/world transforms are obtained through
the existing `MeshState` composition rules.

### 5.5 Shader subset

The parser builds a generic brace AST so unknown directives remain structurally valid:

```rust
pub struct ShaderDef {
    pub name: String,
    pub directives: Vec<Directive>,
    pub stages: Vec<ShaderStage>,
}
```

Names and keywords compare ASCII-case-insensitively. `//` comments and quoted arguments are
supported.

Base-stage selection:

1. Reject `map $lightmap`.
2. Reject a stage containing `tcGen reflection`.
3. Prefer an ordinary `map`/`clampmap` stage with `blendFunc ONE ZERO`.
4. Next prefer `SRC_ALPHA INV_SRC_ALPHA`.
5. Otherwise use the first remaining ordinary texture stage.
6. If no stage qualifies, use the diagnostic checkerboard.

Only `tcMod scale x y` is interpreted. Multiple static scale directives multiply together.
All other directives are retained in the AST but have no M2 runtime effect.

### 5.6 Assets and textures

An indexed resolver normalizes separators and lowercases relative paths to reproduce Windows
case-insensitive lookup. Overlay priority, highest first, is:

1. `kdr_scripts`;
2. `kdr_maps`;
3. `kdr_textures`;
4. `kdr_pictures`;
5. `kdr_sounds_new`;
6. `kdr_sounds`;
7. `datavz`;
8. game root.

The first indexed path wins; a lower-priority root never replaces an existing normalized key.
This preserves the M1 overlay order while adding map and texture roots.

The per-level material file is `Shaders/<level>.shader`. `levels.txt` is parsed for metadata, but
its environment/sky shader is not rendered in M2.

TGA decoding reuses and extends `skin_ui::tga`: type 2 and type 10 (RLE) true-color TGAs decode to
the existing ARGB `Canvas`; the level asset layer converts every `0xAARRGGBB` pixel to explicit
`[R,G,B,A]` bytes for wgpu. GPU textures are sRGB RGBA8 with repeat addressing, which is required
by UV scales greater than one. Malformed or unsupported TGA data and missing material/texture
paths produce a 2×2 magenta/black checkerboard and one deduplicated diagnostic.

### 5.7 GPU renderer and camera

The M2 renderer owns:

- one opaque textured pipeline;
- a depth texture recreated when the surface size changes;
- vertex/index buffers per level piece;
- cached bind groups per texture;
- a camera uniform;
- a clear color distinct from the checkerboard.

Rendering is unlit and two-sided in M2. This avoids making shader culling/blending part of the
base-texture gate.

`GameScene::load` is CPU-only and produces a `PreparedLevel`. `GameScene` starts with
`gpu: Option<GpuLevel> = None`; its first `render(GpuFrame)` lazily creates buffers, textures,
bind groups, and the surface-format-specific pipeline. Resize recreates only depth; a surface
format change recreates only the pipeline. GPU initialization returns `Result`; an error is stored,
the frame clears red, and the next `tick` switches to the Canvas diagnostic scene.

The free camera uses:

- 60° vertical FOV;
- near plane `0.1`;
- far plane `max(600, level_radius * 4)`;
- initial position derived from level bounds;
- WASD horizontal movement;
- Q/E vertical movement;
- mouse-look while captured;
- wheel-controlled logarithmic speed;
- `R` reset;
- `Esc` return to MainMenu.

## 6. Routing and failure behavior

- New Game reads `Scripts/startlevel.txt`; no hardcoded `h_house` fallback when the file exists.
- `-level <name>` overrides the start level.
- An unknown or malformed level shows a diagnostic scene with the full error and a Back action
  instead of panicking.
- `-load` reports that save loading belongs to M8 and returns to MainMenu.
- Resource-level failures use checkerboards where rendering can continue; structural corruption
  stops that level load with contextual diagnostics.

## 7. Verification

- Hermetic tests cover outer framing, renderer projection, shader selection, path normalization,
  camera/projection math, letterbox input mapping, and routing.
- Real-data tests cover all 32 `.mllev` files and every shipped `.shader`.
- An offscreen wgpu smoke test validates the pipeline and confirms non-clear textured pixels.
- `h_house` is the visual reference; at least two geometrically different maps are manually
  smoke-tested through `-level`.
- Pixel equality with the original is not an M2 gate because lightmaps and material stages are
  deliberately absent.
- M1 menu/film tests remain green.
