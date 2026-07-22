# mll_core — Known Divergences (documented, sabotage-checked where a comparator exists)

- **`time`/`timer` — no raw RDTSC ticks.** The original stores a 64-bit TSC tick count and
  `seconds()` = ticks × measured-inverse-frequency. We store a `std::time::Duration` and expose
  `seconds()` (elapsed wall-clock seconds). Observable contract (elapsed seconds) is preserved;
  raw tick values are machine-meaningless and NOT reproduced. (Same class as `mll_fs::date()`.)
- **`printf` `%f`/`%e`/`%g` rounding.** MSVCR110 rounds ties half-away-from-even; Rust/libc round
  half-to-even. On exact-half float boundaries the last digit can differ by one. Documented; the
  oracle comparator flags only non-tie mismatches.
- **`debug` (log/report/crash) — not byte-faithful.** We reimplement the *service* (log channels,
  report sections, on-panic dump) idiomatically (Rust panic hook + a plain text/HTML report), NOT
  the original `report.html` layout or the `SetUnhandledExceptionFilter`/`__debugbreak` mechanism.
  No oracle (no determinate external contract; report format is cosmetic).
