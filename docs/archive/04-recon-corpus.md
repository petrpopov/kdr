# 04 — Recon corpus: `recon_index.py` + `recon_query.py`

## The problem
Every ad-hoc recon pass (`pe_recon.py`, `ida_dump.py`) opens a `/tmp` copy of a binary,
runs 10-15 minutes of Hex-Rays auto-analysis, decompiles the handful of functions the
agent cares about right now, and throws the IDA database away when the process exits.
The next agent asking a different question repeats all of it from scratch. Two agents
running concurrently build two independent databases of the *same* binary. `/tmp` fills
up with `kdgame_*recon.exe` + `.id0/.id1/.id2/.nam/.til` leftovers from every such pass.

## The fix
Two tools, used together:

- **`tools/recon_index.py`** — a **one-time bulk export**. Runs under `.venv-ida`
  (needs idalib/IDA). Analyzes a binary once, decompiles **every** function, and writes
  everything to a plain-text/TSV corpus in a cache directory **outside the git repo**.
  It also **persists the IDA database** next to a cached copy of the binary, so a
  second run against the same binary reopens in seconds instead of re-analyzing.
- **`tools/recon_query.py`** — the **everyday tool**. Plain system `python3`, **no
  idalib, no IDA, no `.venv-ida`**. Reads the corpus `recon_index.py` produced. Because
  it doesn't touch IDA, any number of agents can query it in parallel with zero
  contention.

Since 2026-07-30 the corpus is additionally indexed as a **graph** (see the next section):
that is now step 1, `recon_query.py` is step 2, and IDA is step 3. Only fall back to
`ida_dump.py` / `pe_recon.py` / the live IDA MCP for what the corpus genuinely cannot
answer (see "What the corpus does NOT contain" below).

## The order to ask in (since 2026-08-08)

0. **The class view — start here for anything that is a C++ CLASS**, which is nearly
   everything the port reproduces. `~/.cache/kdr-recon/kdgame/classes/<Class>.c` is one
   readable file per class: declaration with its base classes, the member accesses its
   methods make through `this`, the slot map with every slot marked `[OVERRIDE of …]` or
   `[inherited from …]`, and the FULL body of every virtual method with the corpus
   annotations already inlined.

   ```bash
   cat ~/.cache/kdr-recon/kdgame/classes/_INDEX.md        # 825 classes by code size
   cat ~/.cache/kdr-recon/kdgame/classes/_HIERARCHY.md    # the inheritance forest
   cat ~/.cache/kdr-recon/kdgame/classes/PatrolEnemyNode.c
   ```

   Why this exists: reconstructing one class used to cost 10–15 blind queries, and the
   project repeatedly paid a whole session for a class it then read only half of. The
   join is mechanical, so it is done once for all 825 classes instead of per agent.
   Rebuild after the corpus or the annotations change:

   ```bash
   python3 tools/recon_hierarchy.py --target kdgame   # RTTI -> inheritance (PE only)
   python3 tools/recon_classes.py   --target kdgame   # the per-class files
   ```

   ⚠️ Two limits, both stated in every generated file: the bodies are raw Hex-Rays and
   stay HYPOTHESES until the disassembler or the data confirms them, and the `this + N`
   offsets are decimal at a scale that depends on the type Hex-Rays inferred — read the
   expression, never the bare number.

1. **The graph** — `search_code` / `search_graph` / `query_graph` in `codebase-memory-mcp`,
   project `Users-petrpopov-.cache-kdr-recon-kdgame-index_src`. That exact string is the
   project name: the server derives it from the indexed path, you do not choose it, and
   every call needs it. Start every question here — callers/callees, what has already been
   worked out (it sits in each function's `docstring`), and which functions occupy a
   class's vtable slots.

   **To find what is already understood, do NOT use `search_graph`'s BM25 query.**
   Measured: BM25 ranks on names and qualified names, not on `docstring`, so
   `search_graph(query="roof widget click handler")` returns a function literally named
   `floor` and misses the annotated `sub_570080` entirely. The two forms that do work:

   ```
   query_graph(project=..., query="MATCH (f:Function)
       WHERE f.docstring CONTAINS 'KNOWN:' RETURN f.name, f.docstring")
   search_code(project=..., pattern="KNOWN: .*roof", regex=true)
   ```
2. **The whole body** — `python3 tools/recon_query.py --target kdgame func <name|addr>`.
   The graph gives you the map and the header; come here for the full pseudocode. This is
   the ORIGINAL text, un-normalized.
3. **IDA** — only for what neither of the two has: the MAP_EMIT ABI oracle, types and
   structures, a fresh database for a binary nobody has indexed yet.

The index is derived and is rebuilt, never edited. After new annotations, or after the
corpus itself was re-exported:

```bash
# only needed when the corpus was re-indexed (this one does need IDA, and nothing else
# may be touching IDA at the same time)
.venv-ida/bin/python tools/recon_vtables.py --target kdgame

python3 tools/recon_normalize.py --target kdgame     # -> <cache>/kdgame/index_src
# then, over MCP: index_repository(repo_path="<cache>/kdgame/index_src", mode="fast")
```

⚠️ **`recon_normalize.py` alone changes nothing an agent can see.** It rewrites the tree on
disk; the graph keeps serving the previous index until `index_repository` runs again, and it
gives no hint that it is stale. This bit us during the very first run: annotations sat in
the built tree while the graph still answered `UNANNOTATED`. Rebuild and re-index together,
always — or verify with
`query_graph(query="MATCH (f:Function) WHERE f.docstring CONTAINS 'KNOWN:' RETURN count(f)")`
and compare against `wc -l recon/annotations/kdgame.jsonl`.

Annotations live in **git** (`recon/annotations/kdgame.jsonl`) and survive a `--rebuild`,
a wiped `~/.cache`, and a branch switch:

```bash
python3 tools/recon_note.py list --target kdgame --status unresolved
python3 tools/recon_note.py add  --target kdgame --ea 0x570080 --title "..." \
    --body "..." --tags roof,hud --status understood
```

**Record the outcome every time — the successes and the UNRESOLVED alike.** A negative
result nobody wrote down means the next agent repeats the same failure; that has already
cost this project three rounds on one question.

## What the graph gives you, and what it does not

Measured on `kdgame.exe` (10041 functions) on 2026-07-30; the full journal is in
`docs/superpowers/plans/2026-07-30-recon-graph-index.md`.

**Gives you:**
* **Every function is a node: 10041 / 10041.** Not for free — raw Hex-Rays output is not
  valid C, and indexing it directly yields roughly 7200. `tools/recon_normalize.py` strips
  register bindings (`@<eax>`), calling conventions (`__usercall`), inline `__asm`, and
  C++-qualified names that leak into a declaration; the losses concentrate in SSE/float
  and STL/exception frames, i.e. exactly where this project keeps needing to look.
* **A `docstring` on every function**, holding the address, size, status, the IDA
  callers/callees, the referenced strings and the accumulated annotations — so "which
  functions do we already understand about X" is an ordinary search.
* **Vtable slots as text.** `tools/recon_vtables.py` walked 990 vftables into
  `vtables.tsv`: **864 classes, 7496 slots**, 7 vftables yielded zero slots (all 7
  explained in the journal — one is a misidentified RVA array, six hit MSVC-folded
  methods IDA glued into a single function). Independent check: `GameScreen` came out at
  **43 slots**, the same number a previous session counted by hand in the GUI.

**Does not give you:**
* **The call graph in the index is not IDA's.** Its `CALLS` edges are recovered from the
  pseudocode TEXT: **22492 edges against 28044 direct calls in IDA = 80.2 %**. Exact
  direct calls stay in each function's header and in `recon_query.py callers`.
* **Vtables are not in the graph at all — only in the text.** The indexer makes nodes out
  of function *definitions* only, so `void *vtable_X[]` and the forward declarations
  around it produce `File`/`Module` nodes and **zero edges**. "Slot N of class X" is
  answered by `search_code`, in one call, and `path_filter` is mandatory rather than
  decorative — without it the pattern also matches the 19 nested `GameScreen::*` classes
  and returns the wrong one:

  ```python
  search_code(project="Users-petrpopov-.cache-kdr-recon-kdgame-index_src",
              pattern="vtable of GameScreen @",
              path_filter="_vtables/vtable_GameScreen\.c$", mode="full", limit=1)
  ```

  The reverse question — "which slot holds this function", the one static recon simply
  could not answer before — is the same shape:

  ```python
  search_code(pattern="    sub_4654D0,", path_filter="^_vtables/")
  ```

  125 of the 990 tables belong to classes owning more than one vftable (multiple
  inheritance), so those files carry an address suffix (`vtable_X__0x685904.c`) and the
  `path_filter` above must account for it.
* **An unlimited `docstring`.** It is truncated at about 500 characters, and only a single
  block comment `/* … */` survives into it whole: a run of `//` lines contributes only its
  last line, and a `//` line after a block comment discards the block. That is why the
  header is one block and why the knowledge (`KNOWN:` / `UNANNOTATED`) is placed at its
  very top, ahead of the call graph.
* **Facts.** Everything above is a layer over ONE unreviewed Hex-Rays pass. A find from the
  graph is a lead until disassembly or data confirms it — this project has already been
  misled twice that way (the `powf` arguments in the gamma ramp, and an SSE loop).

## Where the corpus lives
```
$KDR_RECON_CACHE/<stem>/          default $KDR_RECON_CACHE = ~/.cache/kdr-recon
```
`<stem>` is the binary's basename without extension (`kdgame.exe` -> `kdgame`). Nothing
under this tree is part of the git repo; there is no in-repo path to gitignore (`.i64`/
`.idb`/etc. are already covered by the existing `*.i64`/`*.idb`/... entries in
`.gitignore` as defense-in-depth, in case anyone ever points `--cache-root` inside the
repo by mistake).

## Layout (grep-friendly by design)
```
<cache>/<stem>/
  bin/<original-basename>          persistent copy of the binary + IDA's database
                                     files right next to it (whatever idalib names them
                                     — .i64, or .id0/.id1/.id2/.nam/.til). Re-running
                                     recon_index.py against the same binary reopens this
                                     instead of re-analyzing.
  meta.json                        source path, sha256, image base, bitness, counts,
                                     wall-clock time of the last export run
  functions.tsv                    ea  size  segment  status  name  demangled
  strings.tsv                      ea  length  text  ref_funcs(ea:name,ea:name,...)
  imports.tsv                      module  name  ea  ordinal
  exports.tsv                      name  ea  ordinal
  rtti.tsv                         classname  kind(type_descriptor|vftable)  ea
  callgraph.tsv                    caller_ea  caller_name  callee_ea  callee_name
  code/<EA8>_<name>.c              decompiled pseudocode, ONE FILE PER FUNCTION
  code_failed/<EA8>_<name>.txt     why Hex-Rays failed + raw disassembly fallback
```
Every table is plain TSV; every decompiled function is its own `.c`/`.txt` file named
`<8-hex-digit-address>_<sanitized-name>`. This means `grep -rn 'D3DFVF' <cache>/kdgame/`
or `grep -rn 'sinf' <cache>/kdgame/code_failed/` just works — no tool required — and
`recon_query.py`'s `grep` subcommand is exactly that, with nicer filters.

## Honest failure recording (read this before trusting an empty-looking function)
Hex-Rays cannot decompile everything — SSE-heavy code, some hand-tuned float/vector
sequences, and oversized functions are known failure modes (a previous manual pass hit
exactly this on a `sinf` call site: "positive sp value has been found"). A function
`recon_index.py` could not decompile is **never silently dropped**. It gets a file under
`code_failed/` with the exception message AND a raw-disassembly fallback (via
`idc.generate_disasm_line`), so a reader lands on the real instructions instead of
concluding the function is trivial or empty. `functions.tsv`'s `status` column is always
one of `decompiled` / `failed` — never blank.

## Resumability
Phase A (the index tables above) is cheap and is always regenerated on every run. Phase
B (decompiling every function body) is the expensive part and is resumable: a function
is skipped if its `code/` or `code_failed/` output file already exists on disk, so a
crash mid-export only costs the one in-flight function — just re-run the same command.
Use `--rebuild` to wipe the cache and start over (e.g. after the binary itself changed;
`recon_index.py` refuses to reuse a cache whose recorded sha256 doesn't match the
current binary unless you pass `--rebuild`).

## Usage
```bash
# one-time bulk export (needs .venv-ida; work on a /tmp copy per usual convention)
cp /Volumes/T7/Games/ParadiseCrackedRemaster/kdgame.exe /tmp/kdgame.exe
.venv-ida/bin/python tools/recon_index.py /tmp/kdgame.exe
.venv-ida/bin/python tools/recon_index.py /tmp/kdgame.exe --rebuild   # start over
.venv-ida/bin/python tools/recon_index.py /tmp/kdgame.exe --limit 200 # smoke test

# everyday queries (no venv, no IDA)
python3 tools/recon_query.py --target kdgame func sub_46B020
python3 tools/recon_query.py --target kdgame func 0x46B020
python3 tools/recon_query.py --target kdgame grep -i "D3DFVF"
python3 tools/recon_query.py --target kdgame grep "sinf" --failed-only
python3 tools/recon_query.py --target kdgame strings "system.cfg"
python3 tools/recon_query.py --target kdgame refs-import CreateFileA
python3 tools/recon_query.py --target kdgame callers sub_46B020
python3 tools/recon_query.py --target kdgame callees sub_46B020
python3 tools/recon_query.py --target kdgame rtti ShootActivity
python3 tools/recon_query.py --target kdgame stats
```

## Sequencing / concurrency
`recon_index.py` and `ida_dump.py`/`pe_recon.py` all drive the same single-threaded IDA
engine. **Never run two of them against the same binary at once** — check first:
```bash
pgrep -fl "idapro|ida_dump.py|pe_recon.py|recon_index.py"
```
`recon_index.py` does this check itself (best-effort, prints a warning) but cannot know
whether a concurrent job targets the *same* binary — check manually before launching a
bulk export.

## What the corpus DOES contain
- Every function's address, name, demangled signature, size, and segment.
- The Hex-Rays pseudocode of every function that could be decompiled.
- Every string, with the functions that reference it.
- Imports and exports (entry points).
- A call graph: for every function, the other functions it calls (edges derived from
  non-flow code cross-references — `ida_xref.fl_CN`/`fl_CF`, i.e. call instructions).
- A best-effort RTTI class-name / vftable list.

## Known gaps found while validating against `kdgame.exe` (be aware, not bugs)
- **The call graph misses indirect/vtable calls.** It's built from `fl_CN`/`fl_CF`
  (direct near/far call) code cross-references only. A function called exclusively
  through a function pointer or a C++ vtable slot (common for engine callbacks) will
  show **0 callers** in `callgraph.tsv` even though it plainly IS called — confirmed
  live: `sub_67A800` (`system.cfg` loader, see `crates/kdgame/recon/RECON.md`) has 4
  outgoing edges but 0 incoming ones. Don't read "0 callers" as "dead code" — grep the
  corpus for the function's name/address instead to be sure.
- **No named-data table.** Only functions, strings, imports, exports, and RTTI
  type-descriptor/vftable symbols are indexed. A named global that isn't one of those
  (e.g. a `IID_IDirect3D7` GUID constant IDA may have typed) isn't in any TSV, and won't
  show up in pseudocode either if Hex-Rays rendered the COM call as a bare vtable-slot
  dereference rather than a symbolic method name. Confirmed while testing: grepping the
  corpus for `IDirect3D7`/`CreateDevice` returns nothing even though `CLAUDE.md`
  documents the exe using them, because the exe reaches D3D7 via `QueryInterface` +
  vtable calls (COM), not a string or a resolvable symbol name.

## What the corpus does NOT contain (fall back to idalib for these)
- **Verified correctness.** Pseudocode is raw Hex-Rays output from ONE analysis pass —
  it has not been manually reviewed. Treat it the same way you'd treat `ida_dump.py`
  output: a strong starting point, not ground truth.
- **ABI / calling-convention extraction for the differential oracle.** That's
  `ida_dump.py`'s `MAP_EMIT` mode (`<module>/faithful/oracle/map/<Module>.json`) — the
  corpus doesn't attempt calling-convention or "is Config a global vs a pointer" inference.
  Use `ida_dump.py MAP_EMIT` for that, per `docs/00-canonical-module-flow.md`.
- **A full RTTI walker.** `rtti.tsv` is a cheap regex match over demangled
  `??_R0`/`??_7` symbol names (type descriptors / vftables) that IDA already named — not
  a proper vtable-layout / base-class-hierarchy walk. Good for "does this class exist and
  where's its vftable", not for full class hierarchy reconstruction.
  When it matters, take the class name it gives you into IDA/Ghidra directly.
- **Structures, enums, and other type information** Hex-Rays inferred during the pass —
  only the pseudocode text is captured, not IDA's type database. If you need to see or
  edit the actual `struct`/`enum` defs, that needs a live IDA session (idalib or GUI).
  the corpus.
- **Types not yet reconstructed on the current analysis pass.** If the corpus feels
  stale for a binary you know has been re-analyzed with better type info, `--rebuild`.
- **Anything about a binary that hasn't been exported yet.** Check
  `~/.cache/kdr-recon/` for what's actually there, or run `recon_query.py ... stats` —
  if the corpus doesn't exist, `recon_query.py` says so and tells you to run
  `recon_index.py` first, it does not silently return nothing.

## Relationship to the canonical module flow
`docs/00-canonical-module-flow.md`'s Phase 0 ("Recon") still names `pe_recon.py` +
`ida_dump.py` as its worked example — that's fine, they're the right tools for a
*targeted* first look at a brand-new module or for MAP_EMIT. Once a binary has gone
through `recon_index.py`, treat that as the corpus baseline for the *whole* binary and
use `recon_query.py` for the day-to-day "what does this function do / who calls this /
where's this string used" questions across every later milestone touching that binary.
