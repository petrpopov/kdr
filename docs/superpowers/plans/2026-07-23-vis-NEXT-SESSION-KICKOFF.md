# vis port — NEXT-SESSION KICKOFF (start here → straight into subagent-driven execution)

> **Read ONLY this file + the plan `docs/superpowers/plans/2026-07-23-vis-port.md`.** Nothing else needs
> re-studying — recon, scope, the Storage API, and every foundational unknown are already resolved and
> captured below. Do **not** re-recon, re-plan, or re-derive anything. Load the skill, do the preflight,
> then dispatch. The muffle port (already merged to `main`) is the proven template for this exact flow.

---

## 0. Where we are (one paragraph)
`muffle` is DONE and merged to `main`. Current module = **`vis`**, on branch **`feat/vis`**. **`vis` is the
serializable `[Vis.*]` scene/geometry object model built on `Storage` — NOT a graphics renderer.** Recon is
done (`crates/vis/recon/RECON.md`) and a full **15-task / 5-phase implementation plan** is written with
complete code per task (`docs/superpowers/plans/2026-07-23-vis-port.md`). **The crate is NOT implemented
yet.** Your job: execute that plan **subagent-driven**, exactly as muffle was executed.

## 1. Preflight (run first; expect all green)
```bash
cd /Users/petrpopov/Developer/projects/main/kdr
git checkout feat/vis
git status --short                              # expect EMPTY (clean tree)
git --no-pager log --oneline -3                 # 260153b docs(vis checkpoint) / aefaaec plan / ad7eaeb recon
source ~/.cargo/env && cargo --version          # cargo 1.97+
ls docs/superpowers/plans/2026-07-23-vis-port.md crates/vis/recon/RECON.md crates/storage/tests/mllev_ground_truth.rs
```
- **Byte-exact oracle ground truth** (env-gated; mount the T7 drive): real maps at
  `/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/kdr_maps/Maps` (override with `KDR_MAPS`). The
  oracle skips cleanly if absent — but you want it mounted so the 7 map classes are actually byte-verified.
- **idalib** (only if the ref-encoding task needs re-confirming — it's already resolved, see §3): venv
  `.venv-ida/bin/python`, always on a **/tmp copy** of a DLL, `import idapro` first.
- ⚠️ **rtk gotcha:** the `rtk` shell proxy can return **stale/mangled** `git log`/`git rev-parse` output.
  For any merge/branch ground-truth use **`rtk proxy git …`** or `git cat-file -p HEAD`. (Tests/cargo are
  fine.) This bit us during the muffle merge — don't trust a single filtered `git log` for critical calls.

## 2. The execution recipe (subagent-driven — proven on muffle, 21/21 tasks green + merged)
**Invoke `superpowers:subagent-driven-development` first.** Then loop **per PHASE** (group the phase's tasks
into one implementer dispatch — the plan already commits once per task; this is what worked for muffle):

For each of the 5 phases, in order:
1. **Implementer** — dispatch ONE subagent (`rust-engineer` preferred, else `general-purpose`), synchronous
   (`run_in_background:false`; implementers share the git tree → **never run two in parallel**). Give it:
   the phase's task numbers to implement **from the plan** (the plan has exact code — tell it to read those
   task sections and follow them verbatim, per-task commit with the plan's commit messages), **plus the
   grounding in §3 + §4 below** so it never re-derives. It self-reviews, reports commit SHAs + test counts +
   any deviation.
2. **Reviewer** — dispatch ONE subagent (`general-purpose` or `code-reviewer`), synchronous: **spec-compliance
   FIRST, then code-quality, in one pass.** It must **independently run** `cargo test -p vis`,
   `cargo fmt --check`, `cargo clippy -p vis --all-targets -- -D warnings`, and (Phase 4+) the oracle with
   `/Volumes/T7` mounted. Be skeptical — **scrutinize any change to a test or to the oracle** (a weakened
   oracle is a defect), and independently verify claimed deviations. Fix-loop (implementer fixes → reviewer
   re-checks) until spec ✅ + quality ✅ + tools green.
3. Next phase.

After all 5 phases: **one final holistic review** over the whole `feat/vis` diff (integration coherence, the
byte-exact `.mllev` oracle actually passes on real data, `check_exports` PASS, `#![forbid(unsafe_code)]`,
honest ledger), then **`superpowers:finishing-a-development-branch`**. muffle → user chose **local merge to
`main`** (`git merge --no-ff`, re-test on merged tree, delete branch, then push on request). Ask which for vis.

**Phase → task map** (confirm exact numbers/line-ranges by skimming the plan's `### Task N` headers):
- **P1** T1–2 — crate skeleton + workspace wiring + `algebra.rs` value types. *(mechanical → sonnet)*
- **P2** T3–4 — `storage::slot::Ref` + typed slot helpers (`read_ref`/`write_ref`/`read_string`/`read_pod`)
  incl. the **reference-encoding task**, + `OptionSet` (order-preserving). *(Opus — touches `crates/storage`)*
- **P3** T5–10 — the 13 classes (`ChannelBase`+7×`Channel<T>`, `Node`, `Piece`, `Shape`, `Particles`,
  `Material`, `PolyGroup`, `AnimTrack`), one bite-sized task each. *(sonnet; each = struct + from_slot + store
  + Persistent impl + unit round-trip)*
- **P4** T11–12 — `register_all` + synthetic round-trip (all 13) + **byte-exact `.mllev` oracle** (7 map
  classes). *(Opus — the correctness keystone)*
- **P5** T13–15 — `oracle/portmap.json` + `check_exports.py` **`Vis` namespace** PASS (no regression on
  mll_fs/mll_core/Storage/muffle) + `KNOWN_DIVERGENCES.md` + `README.md` + **fix `docs/current.md`** (vis is a
  data model, NOT wgpu) + update `HANDOFF.md` + fmt/clippy. *(Opus)*

**Model guidance:** sonnet for mechanical phases (P1, P3); Opus for P2 (storage change + idalib), P4 (oracle),
P5 (shared tool + docs), and **all reviews**.

## 3. Resolved foundational facts — BAKE IN, do NOT re-derive
1. **Reference (`Storage::PtrJunction`) inside an object body = little-endian `u32`; null = `0xFFFFFFFF`.**
   Solved from 3098 real `[Vis.*]` bodies across all 32 maps + Storage slot decompile. Our Storage port kept
   bodies opaque, so this was never modeled — the plan adds `storage::slot::Ref` + `read_ref`/`write_ref`.
   For a byte-exact round-trip you **read/write the raw ref bytes verbatim** (no pointer resolution needed).
   The `.mllev` oracle validates the width instantly (wrong width shifts every following field → fails).
2. **`OptionSet` = order-preserving `Vec<(String, OptionValue)>`** → byte-exact round-trip **by
   construction**, no STLport hash-bucket reproduction. Wire: `[u32 count]` then per entry
   `[cstr name][u32 tag][value]`; `tag 0 = Vec3 (12B)`, `1|3|4 = Scalar (raw 4B)`, `2 = Str (cstr)`,
   `0xFFFFFFFF = Null`. **Every shipped OptionSet and every `Material.body` is EMPTY** — so the hash-order
   question is moot for the oracle (still implement order-preserving for the synthetic tests).
3. **`AnimTrack` version = `{major:0, minor:1}`** (globals `0x10025050=0`, `0x10025054=1`; confirmed by
   `AnimTrack::store`). Bake as consts in the writer header.
4. **Repository type-table order = alphabetical** by `[Vis.X]` name. `register_all` must register the 13
   concrete classes **in alphabetical name order** so Storage's `ClassId`-sorted type table reproduces every
   map byte-exact (a registry unit test asserts this).
5. **Scope (user-confirmed): all 13 classes fully typed.** 7 map-present (`Node`, `Shape`, `Material`,
   `Channel<Position3|Normal3|TexCoord2|Index16>`) → **byte-exact `.mllev` oracle**. The other 6
   (`Particles`, `PolyGroup`, `AnimTrack`, `Channel<UInt|Float|TexCoord3>`) have **NO golden data anywhere**
   (grep-confirmed) → **synthetic round-trip** (build populated instance → store→restore→store == identity,
   + conformance to the decompiled §5 layout) + a `KNOWN_DIVERGENCES.md` caveat. Never fabricate a golden.

## 4. The `crates/storage` API the vis crate builds on (already verified — use exactly)
- `storage::persistent::Persistent: Any` = `{ fn class(&self)->ClassId; fn store(&self,&mut WriteSlot); fn as_any(&self)->&dyn Any }`.
  `Factory = fn(class: ClassId, slot: &mut ReadSlot) -> Box<dyn Persistent>`. `RawPersistent{class, body:Vec<u8>}` = the opaque fallback we replace per class.
- `storage::registry::Registry` = `{ register(name:&str, parent:Option<ClassId>, factory:Factory)->ClassId; class_by_name(&str)->Option<ClassId>; info(ClassId)->&ClassInfo; make(class:ClassId, &mut ReadSlot)->Box<dyn Persistent>; is_a(child,ancestor) }`. `ClassId = usize`.
- `storage::repository::Repository` = `{ new(tag); add_object(Box<dyn Persistent>); all(); get_objects(ClassId); store(&mut ObinStream, name_of: impl Fn(ClassId)->&str); restore(&mut IbinStream, own_tag:&str, reg:&Registry)->Result<Self> }`. Object body framed `[u32 len][bytes]`.
- `storage::slot::{WriteSlot(new/write_bytes/write_u32/into_bytes), ReadSlot<'a>(new/read_u32/rest)}` — **minimal today; the vis port ADDS typed helpers** (`read_ref`/`write_ref`, `read_string`/`write_string` via cstr, `read_pod`/`write_pod`), preferably ON `crates/storage/src/slot.rs` (they're generic Storage-slot helpers) — a tiny, reviewed storage change.
- `mll_core::io::ObinStream(new/write_u32/write_bytes/write_cstr[NUL-term]/as_bytes/into_bytes)` and `IbinStream(new(&[u8])/read_u32/read_bytes(n)/read_cstr[to NUL]/remaining/tell)`. `storage::version::Version{major,minor}` with `store/restore`.
- **Oracle template:** `crates/storage/tests/mllev_ground_truth.rs` (restores real `.mllev`, asserts byte-exact round-trip with opaque `RawPersistent`). vis's `crates/vis/tests/mllev_vis_oracle.rs` mirrors it but registers **typed** factories for the 7 map classes and asserts each `[Vis.*]` object's blob re-emits byte-identical (+ sabotage: flip a byte → must fail).

## 5. Class schemas — authoritative source
`crates/vis/recon/RECON.md` §5 (per-class field order + byte sizes: Node/Piece/Shape/Particles/Material/
ChannelBase/PolyGroup/AnimTrack/OptionSet), §4 (`Channel<T>` = ChannelBase + `[u32 count][count × sizeof(T)]`,
7 instantiations, strides 2/4/8/12), §6 (value types → `algebra.rs`: `Point2[f32;2]`, `Point3`/`Vector3[f32;3]`,
`Quaternion[f32;4]`, `Matrix3[f32;16]`, all `#[repr(C)]` + le_bytes). The plan (Task 5–10) already encodes
these as complete code — the implementer follows the plan; RECON.md is the cross-check.

## 6. Definition of done (the 4-point check, run in Phase 5 + final review)
1. `cargo test -p vis` green (unit round-trip for all 13 + the byte-exact `.mllev` oracle passing on real
   maps with `/Volumes/T7` mounted; env-gated tests skip cleanly without it).
2. Byte-exact `.mllev` oracle confirms the 7 map classes round-trip byte-identical (sabotage-checked); the 6
   map-absent classes covered by synthetic round-trip.
3. `python3 tools/check_exports.py /Volumes/T7/Games/ParadiseCrackedRemaster/vis.dll crates/vis/oracle/portmap.json` → **PASS**, and re-run the checker on mll_fs/mll_core/Storage/muffle → **no regression**.
4. `cargo fmt --check` + `cargo clippy --all-targets -- -D warnings` (whole workspace) clean; `#![forbid(unsafe_code)]` holds.

## 7. After vis
Next module = **`vis_mesh`** (the aim-bug locus: runtime mesh + ray-vs-OBB, the `[B.*]` classes that consume
these `vis` objects). New recon pass. Update `docs/current.md` + `HANDOFF.md` when vis merges.

---
_Kickoff authored 2026-07-23 at the vis plan checkpoint. Companion: the plan (`…-vis-port.md`), the recon
(`crates/vis/recon/RECON.md`), and `HANDOFF.md` → "▶ NEXT SESSION = execute the vis plan". Engram (project
`kdr`) has the same facts if this file is ever lost._
