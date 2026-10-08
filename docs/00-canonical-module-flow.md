# Canonical Module Flow (KDR) — from IDA to a built, oracle-verified project

The reusable playbook for reconstructing **any** KDR module (DLL, exe, or kdgame internals)
in one pass: recon → reconstruct → build → differential oracle → finish. Module-agnostic;
copy the checklist per module. Worked example: `crates/options` (exe, Frida transport). Next:
`mll_fs` (DLL, direct-call transport).

> **Principle:** functional cross-platform reimplementation (à la DevilutionX), verified by
> **diffing OUTPUTS against the original binary — not bytes**. Names come cheap (DLL exports +
> ~975 RTTI class names in the exe → demangled C++ signatures); reconstruct the rest by meaning.

## Two tracks per module
- **Track A — Faithful.** Cleaned reconstruction, **Windows-only** (mingw), behavior identical
  to the original, **verified by the differential oracle**. This is the reference + spec.
- **Track B — Portable.** Derived from A, cross-platform native (C++ or Rust), no library
  constraints. Where you develop/debug natively (CLion+LLDB). Started only after A is oracle-green.

Split every module into `src/core/` (platform-free logic — builds & tests natively on Mac) and
an OS layer (Win32/DirectX/etc.). The oracle targets `core`.

---

## The pipeline (one pass)

### Phase 0 — Recon  (idalib, on Mac, **no Frida**)
Work on a **/tmp copy** of the binary. Use `.venv-ida` + `tools/`:
- `pe_recon.py` — PE map (functions/imports/exports/strings/config-API).
- `ida_dump.py` — decompile by name/addr, or by xref of a string/import.
Produce a short recon note: entry points, exports, the target functions, and their **ABI**
(calling convention, whether state is a passed pointer vs a global). ABI correctness is
load-bearing downstream.

### Phase 1 — Reconstruct Track A  (readable C++17)
`src/core/` (platform-free) + OS layer + thin entry. Match the original's schema/format/ordering.
Follow the module's real libs (STLport/Boost/ANTLR/zlib as applicable).

### Phase 2 — Build  (mingw + CMake presets)
Single `CMakeLists.txt` + `CMakePresets.json` with:
- `win-mingw-debug` / `win-mingw-release` — mingw-w64 (i686 for 32-bit modules).
- `mac-native-tests` — native `core` + all oracle/unit tests (no windows.h, no VM).
Add `build.sh`, `.clang-format`. Opens in CLion via presets.

### Phase 3 — Differential oracle  (3 stages)
```
[1] map      IDA → <module>/faithful/oracle/map/<Module>.json (RVAs + sigs + ABI)  once, Mac, no Frida
[2] capture  drive the ORIGINAL on fuzzed inputs → committed goldens               offline, rare
[3] replay   native CTest runs OUR code, diffs vs goldens                          every build, no binary/VM/Frida
```

**The oracle is module-local.** Each module owns its oracle so it stays self-contained (and Track B
stays independent of it):
```
<module>/faithful/oracle/{map/<Module>.json, harness/{fuzz,spike,capture,frida_call}, README, SPIKE-RESULT}
<module>/faithful/tests/{golden/<Module>/**, <module>_replay_test.cpp}      # goldens + replay live in tests/
```
Shared across all modules (repo root): `tools/ida_dump.py` (recon + MAP_EMIT), this doc, `.venv-ida`.
The Frida capture venv is module-local + gitignored (`<module>/faithful/oracle/.venv-frida`).

**Stage 1 — map.** `tools/ida_dump.py` MAP_EMIT mode → `<module>/faithful/oracle/map/<Module>.json`
(per function: rva/export name, calling convention, arg/ret types, notes/caveats). Deterministic,
committed. Validate against recon (known defaults must appear); record unverified entries as a
`caveat`, never silently trust.

**Stage 2 — capture. Pick the transport by target type:**

| Target | Transport | Frida? | How | Env |
|---|---|---|---|---|
| **DLL** (exported fns) — e.g. `mll_fs` | **direct-call** | **No** | a tiny harness `LoadLibrary`s the ORIGINAL dll, `GetProcAddress` the exports, calls them on fuzzed inputs, dumps outputs | **wine on Mac** (or Windows). No VM. |
| **exe / launcher / kdgame internals** | **Frida** | Yes | spawn/attach, build `NativeFunction`s by RVA from the map, call, read output | Parallels guest (reference/reliable) or wine (flaky — verify) |

Extra cross-check when byte-exact ground truth exists: e.g. `mll_fs` unpacking → diff against
`Data_unpacked/` **and** the original DLL. Two independent oracles from one flow.

**Stage 3 — replay.** Native CTest: for each golden, run OUR code and compare. **No binary, no
VM, no Frida — runs on every build.** Add a labeled `_selftest` fixture that proves the harness
itself (NOT an oracle). Compare **semantically/functionally**, not byte-for-byte, where a platform
artifact is expected (see Conventions).

### Phase 4 — Verify + finish
All tests green → `superpowers:finishing-a-development-branch` (merge/PR). Закрыть задачу в task-master.

---

## Capture environment (reliability)
- **Daily / CI:** native replay only — **no VM, no Frida**. This is the normal loop.
- **direct-call capture (DLLs):** a harness exe under **wine on Mac** — no VM, no Frida. Preferred.
- **Frida capture (exe):** **Parallels "Windows 11" guest** = reference (deterministic, reliable);
  **wine on host** works but is **flaky** (intermittent spawn aborts + silently dropped calls) →
  only with verification (capture twice + `diff -r`). Setup details: the module's
  `oracle/README.md` + `oracle/SPIKE-RESULT.md` (e.g. `crates/options/oracle/`), memory
  `kdr-frida-capture-env`.

## Conventions (non-negotiable)
- **Never fabricate goldens.** Every golden comes from the original binary (or byte-exact ground
  truth). If capture can't run, leave the real oracle skipped — don't test your own guess.
- **Functional, not byte.** Compare values/semantics. Tolerate *documented* platform artifacts
  (e.g. MSVCR110 `%f` half-away vs macOS libc half-to-even on float boundaries) via a
  **schema-gated / type-aware comparator** + a `KNOWN_DIVERGENCES.md`. The tolerance must never
  mask a real value bug — **sabotage-check** it (flip a value → must fail).
- **Defer honestly.** If a mapped function isn't what you thought (e.g. not the real parser),
  record the caveat and skip that op — don't produce meaningless goldens.
- **Preserve original bytes** where they matter: Windows text-mode goldens are CRLF → commit
  verbatim (`*.cfg -text` in `.gitattributes`); the replay normalizes `\r`.
- **`_selftest` fixtures are labeled non-oracles.** Real goldens live under `golden/<Module>/`.

## Toolchain quick reference
- **idalib:** `.venv-ida` (py3.10, `idapro`); `import idapro` first → `open_database(path, True)`
  → `ida_auto.auto_wait()` → `ida_hexrays.decompile`. Tools in `tools/`.
- **mingw-w64** (brew): `i686-w64-mingw32-*` (32-bit), CMake presets, `build.sh`.
- **Frida** (exe only): module-local `<module>/faithful/oracle/.venv-frida` + matching x86 `frida-server` (guest or wine).
- Full RE/run/build detail: `docs/archive/01-reconstruction-flow.md`, `archive/02-run-and-debug.md`, `archive/03-build.md`.

## Per-module checklist (copy this for each new module)
- [ ] Phase 0: recon note (entry points, exports, target fns + ABI) via idalib on a /tmp copy
- [ ] Phase 1: reconstruct `src/core/` (platform-free) + OS layer + thin entry
- [ ] Phase 2: CMake presets (`win-mingw-*`, `mac-native-tests`) + `build.sh`; mingw build clean
- [ ] Native unit tests (roundtrip / self-test) green
- [ ] Stage 1: `<module>/faithful/oracle/map/<Module>.json` (ABI validated vs recon; caveats recorded)
- [ ] Stage 2: capture goldens — **direct-call (DLL, wine) or Frida (exe, guest)**; cross-check vs any byte-exact ground truth
- [ ] Stage 3: replay CTest green (+ labeled `_selftest`; comparator sabotage-checked)
- [ ] `KNOWN_DIVERGENCES.md` for any tolerated platform artifact
- [ ] Phase 4: `finishing-a-development-branch` + закрыть задачу в task-master

## Order (bottom-up)
geometry → `mll_core`/`Storage`/`mll_fs` → `vis`/`vis_mesh` → exe. Pilot = **`mll_fs`** (small,
self-contained, has byte-exact goldens in `Data_unpacked/`; DLL → direct-call, proves the DLL
transport with no Frida).

---

## Правила работы (выжимка; полный архив — `docs/archive/REGLAMENT.md`)

Порядок задачи: **разведка → спека → реализация → проводка → проверки → проверка глазами
владельца**. Задача не закрыта, пока владелец не подтвердил. Очередь работ и задачи —
**task-master**. Разборы раундов — `docs/archive/history/`.

**Четыре запрета агенту-реализатору:**

1. **Не выдумывать устройство.** Обоснование начинается с оригинала и пометки `[ДИЗ]`
   (дизассемблер: адрес + инструкции); данные идут ПОСЛЕ, как подтверждение. Формулировок
   «в данных бывает X, поэтому здесь Y» быть не должно.
2. **Не решать архитектурные вопросы.** Упёрся в то, чего нет в разведке — остановиться и
   спросить. «Решение порта» законно только для того, чего в оригинале НЕТ, а не для
   непрочитанного.
3. **Не запускать игру.** Проверку глазами делает владелец. Агент отдаёт: интеграционный
   тест по настоящим путям игры + список «что владелец увидит, какой командой, на какой карте».
4. **⛔ Не гонять мутации** (отменены владельцем 2026-09-02). Тесты пишутся до кода и обязаны
   падать на неверном решении сами; вносить порчу кода вручную и гонять прогонами не надо.

**Пометки источника** (обязательны в доке и отчётах): `[ДИЗ]` дизассемблер · `[ПСК]`
псевдокод Hex-Rays — **гипотеза, не факт** (врал проекту ≥4 раз: константы, пороги, знаки) ·
`[ДАН]` данные игры · `[ВЫВ]` вывод.
В комментариях Rust-кода — в фигурных скобках: `{ДИЗ}`, `{ПСК sub_XXXXXX}`, `{ДАН}`, `{ВЫВ}`
(квадратные rustdoc принимает за ссылки и ругается).

**Проверки перед сдачей:**

```bash
cargo test -p kdgame --lib                                  # debug, НЕ release
cargo test -p kdgame --test <бинари по радиусу правки>
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
python3 tools/check_wiring.py                               # exit 0
python3 tools/check_layers.py                               # exit 0: слои core→data→model→logic→level→scene/shell, зависимости только вниз
python3 tools/portmap_gen.py                                # wired=false не должен расти
```

- ⛔ не задавать `CARGO_TARGET_DIR` (общий каталог сборки даёт ложно-зелёный прогон);
- полный прогон по всему дереву — только по слову владельца;
- **модуль не готов, пока не подключён к рантайму** (`wired == false` — не готов).

**Делегирование:** worktree отпочкован от HEAD ⇒ шаг 0 агенту — `git merge main`;
⛔ коммитить ПОСЛЕ КАЖДОГО шага, а не в конце (агент может умереть в любой момент);
двум агентам одно рабочее дерево — только если НИ ОДИН не правит файлы; порождаемые файлы
(`portmap.generated.json`) конфликтуют всегда — разрешать перегенерацией.

Реестр повторяющихся ошибок (17 классов) и ограничения корпуса — `docs/archive/REGLAMENT.md` §6–7.
