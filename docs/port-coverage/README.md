# Port coverage ledger (generated)

Regenerate: `python3 tools/port_coverage.py --target kdgame`

Two mechanical joins between the recon corpus and the Rust port.
Neither proves correctness; they bound the work so an audit can
claim to have skipped nothing.

## Original engine classes

- classes with a vftable: **825**
- virtual-method code: **463971 bytes**, of which **269189** (58.0%) belongs to a class the port cites by address
- `CITED`: 280 classes
- `NAME-ONLY`: 190 classes
- `NOTED`: 6 classes
- `UNTOUCHED`: 349 classes

Verdicts: `CITED` = some port file names one of its methods; `NAME-ONLY` = the port names the class but no method address; `NOTED` = a recon note exists but no port code cites it; `UNTOUCHED` = neither.

⚠️ A tiny class (under ~60 bytes of code) is usually a getter wrapping a field that some larger loader already reads, so `UNTOUCHED` on it means "the port cites the FIELD, not the wrapper" far more often than it means missing behaviour. Measured during the 2026-08-08 audit on `UsableProperty` (53 B), `DestructibleProperty` (33 B) and `KeyThing` (6 B): all three are already reproduced through `DynObjectOldData::ReadVars`. Sort by `code_bytes` and start at the top.

Full table: [`classes.tsv`](classes.tsv).

### By milestone (classes each roadmap section names by name)

| milestone | classes | bytes | CITED | NAME-ONLY | NOTED | UNTOUCHED |
|---|--:|--:|--:|--:|--:|--:|
| M3 | 19 | 2934 | 3 | 5 | 1 | 10 |
| M4 | 2 | 270 | 0 | 0 | 0 | 2 |
| M5 | 20 | 7518 | 11 | 6 | 0 | 3 |
| M6 | 16 | 11163 | 6 | 7 | 0 | 3 |
| M7 | 40 | 54766 | 22 | 10 | 0 | 8 |
| M8 | 21 | 13947 | 9 | 9 | 0 | 3 |
| M9 | 24 | 9486 | 9 | 5 | 0 | 10 |
| M10 | 5 | 1414 | 0 | 1 | 0 | 4 |
| M11 | 11 | 3599 | 6 | 4 | 0 | 1 |

A milestone marked done whose classes are mostly `UNTOUCHED` is either reproducing them from data without citing them, or is not actually done. The ledger cannot tell which -- an audit can.

## `logic/` modules nothing outside them ever names

- **2** of the `logic/` modules are named by no non-test file outside themselves.

- `logic/flags.rs` (192 lines)
- `logic/hotline.rs` (169 lines)

This is the gap class the 2026-08-08 audit found seven times over: arithmetic recovered from the original, oracle-proven, unit-tested — and called by nobody, so the game never runs it and no green gate notices. Trait-object dispatch is invisible here, so `wired` proves nothing; UNWIRED is the finding. Table: [`unwired_modules.tsv`](unwired_modules.tsv).

## Port functions that cite nothing

- Rust `fn` scanned (non-test): **4878**
- citing no original address, class name or shipped table: **1906**

Trivial accessors are filtered out. A row here is not a defect; it is a place where a defect would be invisible. Full table: [`uncited_port_fns.tsv`](uncited_port_fns.tsv).
