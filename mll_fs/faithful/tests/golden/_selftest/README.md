# _selftest — labeled non-oracle fixtures

Reserved for synthetic harness self-tests (as in `Options/faithful/tests/golden/_selftest/`).
The current self-test is code-driven (`tests/pak_read_selftest.cpp` + the committed
`tests/data/enc_tiny.pak`), so no golden files live here yet. Real oracle goldens live under
`../mll_fs/` and come only from the original binary / `Data_unpacked/` — never fabricated.
