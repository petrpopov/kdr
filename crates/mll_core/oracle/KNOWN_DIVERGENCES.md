# mll_core — Known Divergences (documented, sabotage-checked where a comparator exists)

- **`time`/`timer` — no raw RDTSC ticks.** The original stores a 64-bit TSC tick count and
  `seconds()` = ticks × measured-inverse-frequency. We store a `std::time::Duration` and expose
  `seconds()` (elapsed wall-clock seconds). Observable contract (elapsed seconds) is preserved;
  raw tick values are machine-meaningless and NOT reproduced. (Same class as `mll_fs::date()`.)
- **`printf` `%f`/`%e`/`%g` float formatting.** `%g`/`%G` implements the full C99 algorithm
  (precision P, default 6 / 0→1; X = exponent after rounding to P significant digits; `P > X ≥ −4`
  → `%f` style with precision P−1−X, else `%e` style with P−1; trailing zeros and a bare point
  removed unless `#`), captured value-for-value from `mll_core.dll` under wine on 2026-09-28 —
  including the boundary cases `999999.9 → 1e+006`, `0.0001 → 0.0001`, `0.00001 → 1e-005`,
  `%010g → 00000.0001`, `%#g 1 → 1.00000`. Two documented, float-only divergences remain
  (see `oracle/harness/direct_call/` + `tests/direct_call_replay.rs`):
  1. **Tie rounding.** MSVCR110 rounds ties half-away-from-even; Rust rounds half-to-even. On
     exact-half boundaries the last digit can differ by one.
  2. **Exponent width (`%e`/`%E` and the `%g`/`%G` e-branch).** MSVCR110 prints a
     **minimum-3-digit** exponent (`%e` golden `1.234568e+004`; freshly captured `%g` of 1234567 →
     `1.23457e+006`, of 0.00001 → `1e-005`), while the port prints a 2-digit minimum
     (`1.23457e+06`, `1e-05`). This is a fixed MSVC quirk, not a rounding effect.
  The replay comparator asserts byte-exact equality for every `d i u x X o s c` case and tolerates
  a mismatch ONLY when the format contains `f/e/E/g/G`. All 61 goldens are real DLL output; the
  non-float subset (58 cases) matches byte-for-byte, and both `%g` goldens (safe-range values)
  match byte-for-byte as well.
- **`debug` (log/report/crash) — not byte-faithful.** We reimplement the *service* (log channels,
  report sections, on-panic dump) idiomatically (Rust panic hook + a plain text/HTML report), NOT
  the original `report.html` layout or the `SetUnhandledExceptionFilter`/`__debugbreak` mechanism.
  No oracle (no determinate external contract; report format is cosmetic).
