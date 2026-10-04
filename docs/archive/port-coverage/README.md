# Port coverage ledger (generated)

Regenerate: `python3 tools/port_coverage.py --target kdgame`

Two mechanical joins between the recon corpus and the Rust port.
Neither proves correctness; they bound the work so an audit can
claim to have skipped nothing.

## Original engine classes

- classes with a vftable: **825**
- virtual-method code: **463971 bytes**, of which **333943** (72.0%) belongs to a class the port cites by address
- `CITED`: 344 classes
- `NAME-ONLY`: 156 classes
- `NOTED`: 3 classes
- `UNTOUCHED`: 322 classes

Verdicts: `CITED` = some port file names one of its methods; `NAME-ONLY` = the port names the class but no method address; `NOTED` = a recon note exists but no port code cites it; `UNTOUCHED` = neither.

⚠️ A tiny class (under ~60 bytes of code) is usually a getter wrapping a field that some larger loader already reads, so `UNTOUCHED` on it means "the port cites the FIELD, not the wrapper" far more often than it means missing behaviour. Measured during the 2026-08-08 audit on `UsableProperty` (53 B), `DestructibleProperty` (33 B) and `KeyThing` (6 B): all three are already reproduced through `DynObjectOldData::ReadVars`. Sort by `code_bytes` and start at the top.

Full table: [`classes.tsv`](classes.tsv).

## `logic/` modules nothing outside them ever names

- **1** of the `logic/` modules are named by no non-test file outside themselves.

- `crates/kdgame/src/logic/ai/ai_car.rs` (522 lines)

This is the gap class the 2026-08-08 audit found seven times over: arithmetic recovered from the original, oracle-proven, unit-tested — and called by nobody, so the game never runs it and no green gate notices. Trait-object dispatch is invisible here, so `wired` proves nothing; UNWIRED is the finding. Table: [`unwired_modules.tsv`](unwired_modules.tsv).

## Port functions that cite nothing

- Rust `fn` scanned (non-test): **6042**
- citing no original address, class name or shipped table: **2381**

Trivial accessors are filtered out. A row here is not a defect; it is a place where a defect would be invisible. Full table: [`uncited_port_fns.tsv`](uncited_port_fns.tsv).
