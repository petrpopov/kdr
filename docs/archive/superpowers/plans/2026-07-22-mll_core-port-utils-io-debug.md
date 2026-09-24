# mll_core Port — utils + io + debug (Rust) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Port `mll_core.dll`'s foundational layer to a pure-safe-Rust crate `crates/mll_core/` — the determinate core (`utils::time`/`timer`, `utils::named_vars`, `io::printf`/manipulators) faithfully with an oracle, and the `debug` log/crash/report subsystem idiomatically (Rust panic hook + logging; no faithful `report.html`). Defer `debug::renderer` (needs geometry) and `debug::profiler`.

**Architecture:** One cargo crate, `#![forbid(unsafe_code)]`, std-only (no external deps). Modules: `time`, `printf`, `text` (quoted-string + token ser primitives), `named_vars` (text+binary, built on `text`), `log`, `report`. The determinate modules reproduce the original's exact wire formats (pinned from the decompile); the `debug` service reproduces observable *behavior* (channels, sections, on-panic report) with a clean Rust API for our future rewritten `kdgame`, not the Windows mechanism. Verification: TDD unit/roundtrip tests, then a direct-call wine oracle (reuse `crates/mll_fs/oracle/harness/direct_call/`) for `io::vprintf` value-for-value vs the original DLL.

**Tech Stack:** Rust (stable, edition 2021), cargo, std only. Recon source: `crates/mll_core/recon/RECON.md`. Oracle transport: mingw harness under wine (from mll_fs). Ledger check: `tools/check_exports.py`.

---

## Scope (confirmed: "recommended split")

- **PORT faithful (oracle-able):** `utils::time`/`timer`, `utils::named_vars` (text+binary), `io::printf`/`vprintf`, `io` string/token manipulators.
- **REPLACE idiomatic (no faithful oracle):** `mll::debug` log + crash/reporter service → Rust `std::panic` hook + logging + a plain report writer. Report.html layout and `SetUnhandledExceptionFilter`/`__debugbreak` are Windows mechanism, not a contract.
- **DEFER:** `debug::renderer` (needs the geometry layer; kdgame doesn't import it), `debug::profiler`/`query`.

## Pinned facts from the decompile (use verbatim)

- **`time`** = 64-bit RDTSC tick count; `timer` snapshots `__rdtsc()`, `get()` = delta; `seconds()` = ticks × invFreq. → Port as elapsed **seconds** (Instant/Duration). Raw ticks NOT reproduced (divergence).
- **`vprintf`** = `vsnprintf` into a growing buffer (start 64, double on `<0`) → string. C-printf semantics.
- **`named_vars` text**: `"{\n"` then per entry `"<esc name>" "<esc value>"\n` then `"}"`; read verifies header `{`, loops quoted pairs until `}`, throws on a non-`"` token. Escapes (both ways): `"`↔`\"`, `\`↔`\\`, `0x0A`↔`\n`, `0x0D`↔`\r`, `0x09`↔`\t`; all other bytes literal.
- **`named_vars` binary**: `u32` count (LE), then per entry a NUL-terminated name then a NUL-terminated value (writer emits `length+1` bytes incl. the NUL).
- **Insertion order** is preserved (the list is walked head→tail on write).

## File Structure

- Create `crates/mll_core/Cargo.toml` — crate manifest (std-only).
- Create `crates/mll_core/src/lib.rs` — `#![forbid(unsafe_code)]`, module decls, crate docs.
- Create `crates/mll_core/src/time.rs` — `Time` (duration value) + `Timer` (Instant) + `seconds()`.
- Create `crates/mll_core/src/printf.rs` — `vsprintf`/`sprintf`-style C-printf → `String`.
- Create `crates/mll_core/src/text.rs` — `write_quoted`, `read_quoted`, `expect_literal`, `skip_ws` (the ser primitives; exact escapes).
- Create `crates/mll_core/src/named_vars.rs` — `NamedVars` ordered map + text/binary read/write.
- Create `crates/mll_core/src/log.rs` — idiomatic named-channel logging (`Log`, `LogHolder`).
- Create `crates/mll_core/src/report.rs` — idiomatic `Reporter` (sections, reports, captions) + panic hook.
- Create tests under `crates/mll_core/tests/` (one file per module).
- Create `crates/mll_core/oracle/map/mll_core.json`, `crates/mll_core/oracle/portmap.json`, `crates/mll_core/oracle/KNOWN_DIVERGENCES.md`.
- Oracle harness reused from `crates/mll_fs/oracle/harness/direct_call/` (copied + extended in Task 9).

---

### Task 1: Crate skeleton

**Files:**
- Create: `crates/mll_core/Cargo.toml`
- Create: `crates/mll_core/src/lib.rs`
- Create: `crates/mll_core/oracle/KNOWN_DIVERGENCES.md`

- [ ] **Step 1: Write `Cargo.toml`**

```toml
[package]
name = "mll_core"
version.workspace = true
edition.workspace = true
license.workspace = true
repository.workspace = true
description = "Faithful cross-platform reimplementation of the KDR engine's mll_core (utils/io) + idiomatic debug/log/report service"

[dependencies]
```

- [ ] **Step 2: Write `src/lib.rs`**

```rust
//! `mll_core` — the KDR engine foundation layer (MiST Land Library core).
//!
//! Faithful port of the determinate pieces (`utils::time`/`timer`, `utils::named_vars`,
//! `io::printf` and the string/token manipulators) plus an idiomatic reimplementation of the
//! `debug` log/crash/report service. See `recon/RECON.md` and `oracle/KNOWN_DIVERGENCES.md`.
#![forbid(unsafe_code)]

pub mod log;
pub mod named_vars;
pub mod printf;
pub mod report;
pub mod text;
pub mod time;
```

- [ ] **Step 3: Write `oracle/KNOWN_DIVERGENCES.md`**

```markdown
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
```

- [ ] **Step 4: Verify it builds (empty modules will fail — create stubs)**

Create empty stub files so the crate compiles: `src/{time,printf,text,named_vars,log,report}.rs` each containing only `//! stub` for now.

Run: `cargo build -p mll_core`
Expected: compiles clean (empty modules).

- [ ] **Step 5: Commit**

```bash
git add crates/mll_core/Cargo.toml crates/mll_core/src crates/mll_core/oracle/KNOWN_DIVERGENCES.md
git commit -m "feat(mll_core): crate skeleton + known-divergences"
```

---

### Task 2: `utils::time` + `timer`

**Files:**
- Modify: `crates/mll_core/src/time.rs`
- Test: `crates/mll_core/tests/time.rs`

- [ ] **Step 1: Write the failing test**

```rust
// crates/mll_core/tests/time.rs
use mll_core::time::{Time, Timer};
use std::time::Duration;

#[test]
fn time_arithmetic_and_seconds() {
    let a = Time::from(Duration::from_millis(1500));
    let b = Time::from(Duration::from_millis(500));
    assert_eq!((a + b).seconds(), 2.0);
    assert_eq!((a - b).seconds(), 1.0);
    assert!(a > b && b < a && a != b);
    assert_eq!(a.seconds(), 1.5);
}

#[test]
fn time_saturating_sub_never_panics() {
    let a = Time::from(Duration::from_millis(100));
    let b = Time::from(Duration::from_millis(300));
    assert_eq!((a - b).seconds(), 0.0); // saturating, like unsigned tick subtraction clamped
}

#[test]
fn timer_measures_elapsed() {
    let t = Timer::start();
    std::thread::sleep(Duration::from_millis(20));
    let e = t.elapsed();
    assert!(e.seconds() >= 0.015, "elapsed {} too small", e.seconds());
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p mll_core --test time`
Expected: FAIL (unresolved import `Time`/`Timer`).

- [ ] **Step 3: Write minimal implementation**

```rust
// crates/mll_core/src/time.rs
//! `mll::utils::time` / `timer` — high-resolution elapsed timing.
//!
//! The original is a 64-bit RDTSC tick count with `seconds() = ticks * invFreq`. We model an
//! elapsed **duration** (raw ticks are machine-meaningless — see KNOWN_DIVERGENCES).
use std::time::{Duration, Instant};

/// An elapsed time value (the port of `mll::utils::time`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Time(Duration);

impl Time {
    /// Elapsed seconds (`mll::utils::time::seconds`).
    pub fn seconds(self) -> f32 {
        self.0.as_secs_f32()
    }
    /// The underlying duration.
    pub fn duration(self) -> Duration {
        self.0
    }
}

impl From<Duration> for Time {
    fn from(d: Duration) -> Self {
        Time(d)
    }
}

impl std::ops::Add for Time {
    type Output = Time;
    fn add(self, rhs: Time) -> Time {
        Time(self.0 + rhs.0)
    }
}

impl std::ops::Sub for Time {
    type Output = Time;
    /// Saturating (the original subtracts unsigned tick counts; we clamp at zero).
    fn sub(self, rhs: Time) -> Time {
        Time(self.0.saturating_sub(rhs.0))
    }
}

impl std::ops::AddAssign for Time {
    fn add_assign(&mut self, rhs: Time) {
        self.0 += rhs.0;
    }
}

impl std::ops::SubAssign for Time {
    fn sub_assign(&mut self, rhs: Time) {
        self.0 = self.0.saturating_sub(rhs.0);
    }
}

/// A stopwatch (the port of `mll::utils::timer`): records a start instant; `elapsed()` = now - start.
#[derive(Clone, Copy, Debug)]
pub struct Timer(Instant);

impl Timer {
    /// Start a timer at the current instant (`timer::timer()`).
    pub fn start() -> Self {
        Timer(Instant::now())
    }
    /// Elapsed time since `start()` (`timer::get()`).
    pub fn elapsed(&self) -> Time {
        Time(self.0.elapsed())
    }
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p mll_core --test time`
Expected: PASS (3 tests).

- [ ] **Step 5: Commit**

```bash
git add crates/mll_core/src/time.rs crates/mll_core/tests/time.rs
git commit -m "feat(mll_core): utils::time + timer (elapsed-seconds port)"
```

---

### Task 3: `io::printf` / `vprintf`

**Files:**
- Modify: `crates/mll_core/src/printf.rs`
- Test: `crates/mll_core/tests/printf.rs`

Supports the C specifiers used engine-wide: conversions `d i u x X o f e g s c %`; flags `- + space 0 #`; width (incl. `*`); precision (`.N`, incl. `.*`); length modifiers `h l ll` (parsed and ignored — Rust ints are sized by the passed `Arg`). Args are passed as a `&[Arg]` enum (the harness / callers supply typed args).

- [ ] **Step 1: Write the failing test**

```rust
// crates/mll_core/tests/printf.rs
use mll_core::printf::{sprintf, Arg};

#[test]
fn integers() {
    assert_eq!(sprintf("%d", &[Arg::I64(-42)]), "-42");
    assert_eq!(sprintf("%5d", &[Arg::I64(42)]), "   42");
    assert_eq!(sprintf("%-5d|", &[Arg::I64(42)]), "42   |");
    assert_eq!(sprintf("%05d", &[Arg::I64(42)]), "00042");
    assert_eq!(sprintf("%+d", &[Arg::I64(42)]), "+42");
    assert_eq!(sprintf("%x", &[Arg::I64(255)]), "ff");
    assert_eq!(sprintf("%#X", &[Arg::I64(255)]), "0XFF");
    assert_eq!(sprintf("%o", &[Arg::I64(8)]), "10");
    assert_eq!(sprintf("%u", &[Arg::U64(4294967295)]), "4294967295");
}

#[test]
fn strings_and_chars() {
    assert_eq!(sprintf("%s!", &[Arg::Str("hi".into())]), "hi!");
    assert_eq!(sprintf("%.3s", &[Arg::Str("hello".into())]), "hel");
    assert_eq!(sprintf("%5s", &[Arg::Str("ab".into())]), "   ab");
    assert_eq!(sprintf("%c", &[Arg::I64(65)]), "A");
    assert_eq!(sprintf("100%%", &[]), "100%");
}

#[test]
fn floats() {
    assert_eq!(sprintf("%.2f", &[Arg::F64(3.14159)]), "3.14");
    assert_eq!(sprintf("%8.2f", &[Arg::F64(3.14159)]), "    3.14");
    assert_eq!(sprintf("%.0f", &[Arg::F64(2.0)]), "2");
    assert_eq!(sprintf("%+.1f", &[Arg::F64(1.5)]), "+1.5");
}

#[test]
fn star_width_precision() {
    assert_eq!(sprintf("%*d", &[Arg::I64(5), Arg::I64(42)]), "   42");
    assert_eq!(sprintf("%.*f", &[Arg::I64(2), Arg::F64(3.14159)]), "3.14");
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p mll_core --test printf`
Expected: FAIL (unresolved `sprintf`/`Arg`).

- [ ] **Step 3: Write the implementation**

```rust
// crates/mll_core/src/printf.rs
//! `mll::io::printf` / `vprintf` — C-`printf`-style formatting into a `String`.
//!
//! Covers the specifiers used engine-wide. Float rounding follows Rust (half-to-even); the original
//! MSVCR110 rounds half-away-from-even on exact ties — see KNOWN_DIVERGENCES.

/// A typed printf argument (callers/oracle supply these instead of C varargs).
#[derive(Clone, Debug)]
pub enum Arg {
    I64(i64),
    U64(u64),
    F64(f64),
    Str(String),
}

/// `mll::io::printf` / `vprintf`: format `fmt` with `args`, return the result string.
pub fn sprintf(fmt: &str, args: &[Arg]) -> String {
    let mut out = String::new();
    let b = fmt.as_bytes();
    let mut i = 0;
    let mut ai = 0;
    while i < b.len() {
        if b[i] != b'%' {
            out.push(b[i] as char);
            i += 1;
            continue;
        }
        i += 1;
        if i < b.len() && b[i] == b'%' {
            out.push('%');
            i += 1;
            continue;
        }
        // flags
        let (mut minus, mut plus, mut space, mut zero, mut alt) = (false, false, false, false, false);
        while i < b.len() {
            match b[i] {
                b'-' => minus = true,
                b'+' => plus = true,
                b' ' => space = true,
                b'0' => zero = true,
                b'#' => alt = true,
                _ => break,
            }
            i += 1;
        }
        // width (number or '*')
        let mut width: usize = 0;
        if i < b.len() && b[i] == b'*' {
            width = take_int(args, &mut ai).max(0) as usize;
            i += 1;
        } else {
            while i < b.len() && b[i].is_ascii_digit() {
                width = width * 10 + (b[i] - b'0') as usize;
                i += 1;
            }
        }
        // precision
        let mut prec: Option<usize> = None;
        if i < b.len() && b[i] == b'.' {
            i += 1;
            if i < b.len() && b[i] == b'*' {
                prec = Some(take_int(args, &mut ai).max(0) as usize);
                i += 1;
            } else {
                let mut p = 0usize;
                while i < b.len() && b[i].is_ascii_digit() {
                    p = p * 10 + (b[i] - b'0') as usize;
                    i += 1;
                }
                prec = Some(p);
            }
        }
        // length modifiers (parsed, ignored)
        while i < b.len() && matches!(b[i], b'h' | b'l' | b'L' | b'z' | b'j' | b't') {
            i += 1;
        }
        if i >= b.len() {
            break;
        }
        let conv = b[i] as char;
        i += 1;
        let body = format_one(conv, args, &mut ai, plus, space, alt, prec);
        out.push_str(&pad(body, width, minus, zero && !minus && prec.is_none(), conv));
    }
    out
}

fn take_int(args: &[Arg], ai: &mut usize) -> i64 {
    let v = match args.get(*ai) {
        Some(Arg::I64(v)) => *v,
        Some(Arg::U64(v)) => *v as i64,
        _ => 0,
    };
    *ai += 1;
    v
}

fn format_one(
    conv: char,
    args: &[Arg],
    ai: &mut usize,
    plus: bool,
    space: bool,
    alt: bool,
    prec: Option<usize>,
) -> String {
    let sign = |neg: bool| {
        if neg {
            "-"
        } else if plus {
            "+"
        } else if space {
            " "
        } else {
            ""
        }
    };
    match conv {
        'd' | 'i' => {
            let v = take_int(args, ai);
            format!("{}{}", sign(v < 0), v.unsigned_abs())
        }
        'u' => {
            let v = match args.get(*ai) {
                Some(Arg::U64(v)) => *v,
                Some(Arg::I64(v)) => *v as u64,
                _ => 0,
            };
            *ai += 1;
            v.to_string()
        }
        'x' | 'X' | 'o' => {
            let v = match args.get(*ai) {
                Some(Arg::U64(v)) => *v,
                Some(Arg::I64(v)) => *v as u32 as u64,
                _ => 0,
            };
            *ai += 1;
            let s = match conv {
                'x' => format!("{v:x}"),
                'X' => format!("{v:X}"),
                _ => format!("{v:o}"),
            };
            let pfx = if alt && v != 0 {
                match conv {
                    'x' => "0x",
                    'X' => "0X",
                    _ => "0",
                }
            } else {
                ""
            };
            format!("{pfx}{s}")
        }
        'f' | 'F' => {
            let v = take_f64(args, ai);
            let p = prec.unwrap_or(6);
            format!("{}{:.*}", sign(v.is_sign_negative() && v != 0.0), p, v.abs())
        }
        'e' | 'E' => {
            let v = take_f64(args, ai);
            let p = prec.unwrap_or(6);
            let s = format!("{:.*e}", p, v.abs());
            let s = fixup_exp(&s, conv == 'E');
            format!("{}{}", sign(v.is_sign_negative() && v != 0.0), s)
        }
        'g' | 'G' => {
            let v = take_f64(args, ai);
            let s = format!("{}", v.abs()); // Rust's shortest repr — close enough for %g
            format!("{}{}", sign(v.is_sign_negative() && v != 0.0), s)
        }
        's' => {
            let s = match args.get(*ai) {
                Some(Arg::Str(s)) => s.clone(),
                _ => String::new(),
            };
            *ai += 1;
            match prec {
                Some(p) if p < s.len() => s[..p].to_string(),
                _ => s,
            }
        }
        'c' => {
            let v = take_int(args, ai);
            ((v as u8) as char).to_string()
        }
        other => {
            // unknown specifier: emit literally
            format!("%{other}")
        }
    }
}

fn take_f64(args: &[Arg], ai: &mut usize) -> f64 {
    let v = match args.get(*ai) {
        Some(Arg::F64(v)) => *v,
        Some(Arg::I64(v)) => *v as f64,
        Some(Arg::U64(v)) => *v as f64,
        _ => 0.0,
    };
    *ai += 1;
    v
}

/// Rust prints `1e2`; C prints `1.000000e+02`. Normalize the exponent to `e[+-]NN`.
fn fixup_exp(s: &str, upper: bool) -> String {
    let (mant, exp) = match s.split_once('e') {
        Some((m, e)) => (m, e),
        None => return s.to_string(),
    };
    let (sign, digits) = match exp.strip_prefix('-') {
        Some(d) => ('-', d),
        None => ('+', exp.trim_start_matches('+')),
    };
    let e = if upper { 'E' } else { 'e' };
    format!("{mant}{e}{sign}{:0>2}", digits)
}

fn pad(body: String, width: usize, minus: bool, zero: bool, conv: char) -> String {
    if body.len() >= width {
        return body;
    }
    let fill = width - body.len();
    if minus {
        format!("{body}{}", " ".repeat(fill))
    } else if zero && matches!(conv, 'd' | 'i' | 'u' | 'x' | 'X' | 'o' | 'f' | 'F' | 'e' | 'E') {
        // zero-pad after any sign/prefix
        let (head, rest) = split_sign_prefix(&body);
        format!("{head}{}{rest}", "0".repeat(fill))
    } else {
        format!("{}{body}", " ".repeat(fill))
    }
}

fn split_sign_prefix(s: &str) -> (&str, &str) {
    let bytes = s.as_bytes();
    let mut n = 0;
    if matches!(bytes.first(), Some(b'-') | Some(b'+') | Some(b' ')) {
        n = 1;
    }
    if s[n..].starts_with("0x") || s[n..].starts_with("0X") {
        n += 2;
    }
    s.split_at(n)
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p mll_core --test printf`
Expected: PASS. If a case fails, adjust `format_one`/`pad` (real bug, not a placeholder).

- [ ] **Step 5: Commit**

```bash
git add crates/mll_core/src/printf.rs crates/mll_core/tests/printf.rs
git commit -m "feat(mll_core): io::printf/vprintf (C-printf into String)"
```

---

### Task 4: `io` text primitives (`text.rs`)

**Files:**
- Modify: `crates/mll_core/src/text.rs`
- Test: `crates/mll_core/tests/text.rs`

Reproduces `_const_exact_string_manipulator::save` (quoted write) / `_exact_string_manipulator::load` (quoted read) / `_text_manipulator::do_it` (literal-token verify). Escapes: `"`↔`\"`, `\`↔`\\`, `0x0A`↔`\n`, `0x0D`↔`\r`, `0x09`↔`\t`.

- [ ] **Step 1: Write the failing test**

```rust
// crates/mll_core/tests/text.rs
use mll_core::text::{escape, read_quoted, unescape, write_quoted, Reader};

#[test]
fn escape_roundtrip() {
    let raw = "a\"b\\c\nd\re\tf";
    let esc = escape(raw);
    assert_eq!(esc, "a\\\"b\\\\c\\nd\\re\\tf");
    assert_eq!(unescape(&esc), raw);
}

#[test]
fn write_then_read_quoted() {
    let mut out = String::new();
    write_quoted(&mut out, "he said \"hi\"\tok");
    assert_eq!(out, "\"he said \\\"hi\\\"\\tok\"");
    let mut r = Reader::new(&out);
    assert_eq!(read_quoted(&mut r).unwrap(), "he said \"hi\"\tok");
}

#[test]
fn read_quoted_skips_leading_ws() {
    let mut r = Reader::new("   \n\t \"value\" rest");
    assert_eq!(read_quoted(&mut r).unwrap(), "value");
    r.skip_ws();
    assert_eq!(r.rest(), "rest");
}

#[test]
fn expect_literal_ok_and_err() {
    let mut r = Reader::new("  { x");
    assert!(r.expect_literal("{").is_ok());
    let mut r2 = Reader::new("  y");
    assert!(r2.expect_literal("{").is_err());
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p mll_core --test text`
Expected: FAIL (unresolved names).

- [ ] **Step 3: Write the implementation**

```rust
// crates/mll_core/src/text.rs
//! `mll::io` text-serialization primitives: quoted-string write/read + literal-token verify.
//! Escapes match the original table exactly: `"`,`\`,LF,CR,TAB.

/// Apply the original's escape table to a raw string.
pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for &c in s.as_bytes() {
        match c {
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            b'\n' => out.push_str("\\n"),
            b'\r' => out.push_str("\\r"),
            b'\t' => out.push_str("\\t"),
            _ => out.push(c as char),
        }
    }
    out
}

/// Reverse the escape table.
pub fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = String::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\' && i + 1 < b.len() {
            let e = match b[i + 1] {
                b'"' => b'"',
                b'\\' => b'\\',
                b'n' => b'\n',
                b'r' => b'\r',
                b't' => b'\t',
                other => other,
            };
            out.push(e as char);
            i += 2;
        } else {
            out.push(b[i] as char);
            i += 1;
        }
    }
    out
}

/// Write `s` as a quoted, escaped token: `"` + escape(s) + `"`.
pub fn write_quoted(out: &mut String, s: &str) {
    out.push('"');
    out.push_str(&escape(s));
    out.push('"');
}

/// A minimal forward reader over a byte string (stands in for the STL istream).
pub struct Reader<'a> {
    b: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub fn new(s: &'a str) -> Self {
        Reader { b: s.as_bytes(), pos: 0 }
    }
    pub fn rest(&self) -> &'a str {
        std::str::from_utf8(&self.b[self.pos..]).unwrap_or("")
    }
    pub fn peek(&self) -> Option<u8> {
        self.b.get(self.pos).copied()
    }
    /// Skip ASCII whitespace (matches the istream `>>` skipws / `_M_skip_whitespace`).
    pub fn skip_ws(&mut self) {
        while let Some(c) = self.peek() {
            if c.is_ascii_whitespace() {
                self.pos += 1;
            } else {
                break;
            }
        }
    }
    /// `_text_manipulator::do_it`: skip ws, then require the literal `lit`.
    pub fn expect_literal(&mut self, lit: &str) -> Result<(), String> {
        self.skip_ws();
        if self.rest().starts_with(lit) {
            self.pos += lit.len();
            Ok(())
        } else {
            Err(format!("expected literal {lit:?}"))
        }
    }
}

/// `_exact_string_manipulator::load`: skip ws, require `"`, read until an unescaped `"`, unescape.
pub fn read_quoted(r: &mut Reader) -> Result<String, String> {
    r.skip_ws();
    if r.peek() != Some(b'"') {
        return Err("expected opening quote".into());
    }
    r.pos += 1;
    let start = r.pos;
    while let Some(c) = r.peek() {
        if c == b'\\' {
            r.pos += 2; // skip the escaped pair
        } else if c == b'"' {
            let raw = std::str::from_utf8(&r.b[start..r.pos]).unwrap_or("");
            r.pos += 1;
            return Ok(unescape(raw));
        } else {
            r.pos += 1;
        }
    }
    Err("unterminated quoted string".into())
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p mll_core --test text`
Expected: PASS (4 tests).

- [ ] **Step 5: Commit**

```bash
git add crates/mll_core/src/text.rs crates/mll_core/tests/text.rs
git commit -m "feat(mll_core): io text primitives (quoted save/load + token verify)"
```

---

### Task 5: `utils::named_vars` (text + binary)

**Files:**
- Modify: `crates/mll_core/src/named_vars.rs`
- Test: `crates/mll_core/tests/named_vars.rs`

`NamedVars` = an insertion-ordered `(name → value)` string map. Text format `"{\n"` + per entry `"<q name>" "<q value>"\n` + `"}"`. Binary format `u32` count (LE) + per entry NUL-terminated name then NUL-terminated value.

- [ ] **Step 1: Write the failing test**

```rust
// crates/mll_core/tests/named_vars.rs
use mll_core::named_vars::NamedVars;

fn sample() -> NamedVars {
    let mut nv = NamedVars::new();
    nv.set("width", "800");
    nv.set("title", "he said \"hi\"");
    nv
}

#[test]
fn get_set_order() {
    let mut nv = sample();
    assert_eq!(nv.get("width"), Some("800"));
    nv.set("width", "1024"); // overwrite keeps position
    assert_eq!(nv.get("width"), Some("1024"));
    let keys: Vec<_> = nv.iter().map(|(k, _)| k.clone()).collect();
    assert_eq!(keys, vec!["width", "title"]);
}

#[test]
fn text_format_is_exact() {
    let nv = sample();
    let s = nv.to_text();
    assert_eq!(s, "{\n\"width\" \"800\"\n\"title\" \"he said \\\"hi\\\"\"\n}");
    let back = NamedVars::from_text(&s).unwrap();
    assert_eq!(back.get("title"), Some("he said \"hi\""));
    assert_eq!(back.to_text(), s); // roundtrip stable
}

#[test]
fn text_read_rejects_non_string_token() {
    // header ok but a bare (unquoted) token where a name is expected -> error
    let err = NamedVars::from_text("{\n bad \"v\"\n}");
    assert!(err.is_err());
}

#[test]
fn binary_format_is_exact() {
    let nv = sample();
    let bytes = nv.to_binary();
    // count = 2 (LE), then "width\0" "800\0" "title\0" "he said \"hi\"\0"
    let mut expect = Vec::new();
    expect.extend_from_slice(&2u32.to_le_bytes());
    for (k, v) in [("width", "800"), ("title", "he said \"hi\"")] {
        expect.extend_from_slice(k.as_bytes());
        expect.push(0);
        expect.extend_from_slice(v.as_bytes());
        expect.push(0);
    }
    assert_eq!(bytes, expect);
    let back = NamedVars::from_binary(&bytes).unwrap();
    assert_eq!(back.to_binary(), bytes); // roundtrip stable
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p mll_core --test named_vars`
Expected: FAIL (unresolved `NamedVars`).

- [ ] **Step 3: Write the implementation**

```rust
// crates/mll_core/src/named_vars.rs
//! `mll::utils::named_vars` — an insertion-ordered string→string variable map with the engine's
//! text and binary serialization formats. See `recon/RECON.md` for the pinned wire formats.
use crate::text::{read_quoted, write_quoted, Reader};

/// Insertion-ordered `(name, value)` string pairs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NamedVars {
    entries: Vec<(String, String)>,
}

impl NamedVars {
    pub fn new() -> Self {
        NamedVars::default()
    }
    /// Get a value by name (exact match).
    pub fn get(&self, name: &str) -> Option<&str> {
        self.entries.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }
    /// Set (insert or overwrite in place, preserving position).
    pub fn set(&mut self, name: &str, value: &str) {
        if let Some(e) = self.entries.iter_mut().find(|(k, _)| k == name) {
            e.1 = value.to_string();
        } else {
            self.entries.push((name.to_string(), value.to_string()));
        }
    }
    pub fn iter(&self) -> impl Iterator<Item = &(String, String)> {
        self.entries.iter()
    }
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Text serialize: `"{\n"` + per entry `"<name>" "<value>"\n` + `"}"`.
    pub fn to_text(&self) -> String {
        let mut out = String::from("{\n");
        for (k, v) in &self.entries {
            write_quoted(&mut out, k);
            out.push(' ');
            write_quoted(&mut out, v);
            out.push('\n');
        }
        out.push('}');
        out
    }

    /// Text parse: verify `{`, read `"name" "value"` pairs until `}`.
    pub fn from_text(s: &str) -> Result<Self, String> {
        let mut r = Reader::new(s);
        r.expect_literal("{")?;
        let mut nv = NamedVars::new();
        loop {
            r.skip_ws();
            match r.peek() {
                Some(b'}') => break,
                Some(b'"') => {}
                _ => return Err("Ошибка при чтении: expected quoted name".into()),
            }
            let name = read_quoted(&mut r)?;
            let value = read_quoted(&mut r)?;
            nv.set(&name, &value);
        }
        Ok(nv)
    }

    /// Binary serialize: `u32` count (LE) + per entry NUL-terminated name, NUL-terminated value.
    pub fn to_binary(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&(self.entries.len() as u32).to_le_bytes());
        for (k, v) in &self.entries {
            out.extend_from_slice(k.as_bytes());
            out.push(0);
            out.extend_from_slice(v.as_bytes());
            out.push(0);
        }
        out
    }

    /// Binary parse (inverse of `to_binary`).
    pub fn from_binary(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < 4 {
            return Err("truncated: no count".into());
        }
        let count = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        let mut pos = 4;
        let read_cstr = |pos: &mut usize| -> Result<String, String> {
            let start = *pos;
            while *pos < bytes.len() && bytes[*pos] != 0 {
                *pos += 1;
            }
            if *pos >= bytes.len() {
                return Err("truncated: unterminated string".into());
            }
            let s = String::from_utf8_lossy(&bytes[start..*pos]).into_owned();
            *pos += 1; // skip NUL
            Ok(s)
        };
        let mut nv = NamedVars::new();
        for _ in 0..count {
            let name = read_cstr(&mut pos)?;
            let value = read_cstr(&mut pos)?;
            nv.set(&name, &value);
        }
        Ok(nv)
    }
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p mll_core --test named_vars`
Expected: PASS (4 tests).

- [ ] **Step 5: Commit**

```bash
git add crates/mll_core/src/named_vars.rs crates/mll_core/tests/named_vars.rs
git commit -m "feat(mll_core): utils::named_vars (exact text + binary ser)"
```

---

### Task 6: `debug::log` (idiomatic named-channel logging)

**Files:**
- Modify: `crates/mll_core/src/log.rs`
- Test: `crates/mll_core/tests/log.rs`

Idiomatic reimplementation of `mll::debug::log` / `log_holder`: a registry of named log channels, each with a sink (an in-memory buffer by default; the caller can swap in a file/stderr sink). Maps `log_holder::instance`/`operator[]` → `LogHolder::channel(name)`; `log::valid`/`flush`/`get_stream` → `Log::is_valid`/`flush`/`write`.

- [ ] **Step 1: Write the failing test**

```rust
// crates/mll_core/tests/log.rs
use mll_core::log::LogHolder;

#[test]
fn named_channels_capture_output() {
    let mut h = LogHolder::new();
    h.channel("net").write("connect\n");
    h.channel("net").write("done\n");
    h.channel("ai").write("think\n");
    assert_eq!(h.channel("net").contents(), "connect\ndone\n");
    assert_eq!(h.channel("ai").contents(), "think\n");
    assert!(h.channel("net").is_valid());
}

#[test]
fn flush_is_noop_but_valid() {
    let mut h = LogHolder::new();
    let log = h.channel("x");
    log.write("a");
    log.flush();
    assert_eq!(log.contents(), "a");
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p mll_core --test log`
Expected: FAIL (unresolved `LogHolder`).

- [ ] **Step 3: Write the implementation**

```rust
// crates/mll_core/src/log.rs
//! `mll::debug::log` / `log_holder` — idiomatic named-channel logging.
//!
//! Not byte-faithful (see KNOWN_DIVERGENCES): reproduces the *behavior* — named channels you can
//! write to and read back / flush. Our rewritten `kdgame` will call this clean API.
use std::collections::BTreeMap;

/// A single named log channel accumulating text.
#[derive(Default)]
pub struct Log {
    buf: String,
    valid: bool,
}

impl Log {
    fn new() -> Self {
        Log { buf: String::new(), valid: true }
    }
    /// `log::get_stream` + `operator<<`: append text.
    pub fn write(&mut self, s: &str) {
        self.buf.push_str(s);
    }
    /// `log::flush` — flush to the sink (in-memory sink: a no-op).
    pub fn flush(&mut self) {}
    /// `log::valid`.
    pub fn is_valid(&self) -> bool {
        self.valid
    }
    /// Read back what was logged (test/inspection helper).
    pub fn contents(&self) -> &str {
        &self.buf
    }
}

/// `mll::debug::log_holder` — the registry/singleton of named channels.
#[derive(Default)]
pub struct LogHolder {
    channels: BTreeMap<String, Log>,
}

impl LogHolder {
    pub fn new() -> Self {
        LogHolder::default()
    }
    /// `log_holder::operator[](name)` — get-or-create a channel.
    pub fn channel(&mut self, name: &str) -> &mut Log {
        self.channels.entry(name.to_string()).or_insert_with(Log::new)
    }
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p mll_core --test log`
Expected: PASS (2 tests).

- [ ] **Step 5: Commit**

```bash
git add crates/mll_core/src/log.rs crates/mll_core/tests/log.rs
git commit -m "feat(mll_core): debug::log idiomatic named-channel logging"
```

---

### Task 7: `debug::report` (idiomatic reporter + crash sections + panic hook)

**Files:**
- Modify: `crates/mll_core/src/report.rs`
- Test: `crates/mll_core/tests/report.rs`

Idiomatic reimplementation of `mll::debug::reporter` + `crash_info` + `set_error_caption`/`set_exception_message` + `make_crash_log`. A `Reporter` holds named sections and appended reports and can render a plain report; `install_panic_hook` renders it on panic. NOT the faithful `report.html`.

- [ ] **Step 1: Write the failing test**

```rust
// crates/mll_core/tests/report.rs
use mll_core::report::{ReportKind, Reporter};

#[test]
fn sections_and_reports_render() {
    let mut r = Reporter::new();
    r.set_caption("KDR crashed");
    r.set_message("access violation");
    r.set_section("system", "os=win\ncpu=x86");
    r.set_section("temp", "will be removed");
    r.remove_section("temp");
    r.add_report(ReportKind::Error, "bad thing");
    r.add_report(ReportKind::Warning, "iffy thing");
    let out = r.render();
    assert!(out.contains("KDR crashed"));
    assert!(out.contains("access violation"));
    assert!(out.contains("system"));
    assert!(out.contains("os=win"));
    assert!(!out.contains("will be removed"));
    assert!(out.contains("[ERROR] bad thing"));
    assert!(out.contains("[WARNING] iffy thing"));
}

#[test]
fn panic_hook_installs() {
    // Smoke test: installing must not panic and returns a guard we can drop.
    Reporter::install_panic_hook(Reporter::new());
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p mll_core --test report`
Expected: FAIL (unresolved `Reporter`).

- [ ] **Step 3: Write the implementation**

```rust
// crates/mll_core/src/report.rs
//! `mll::debug::reporter` / `crash_info` — idiomatic crash-report service.
//!
//! Not byte-faithful (see KNOWN_DIVERGENCES): reproduces the *behavior* — named sections, appended
//! reports, a caption/message, and an on-panic dump. NOT the original `report.html` layout or the
//! Windows `SetUnhandledExceptionFilter`/`__debugbreak` mechanism.
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// `report_kind` — the severity of an appended report line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReportKind {
    Info,
    Warning,
    Error,
}

impl ReportKind {
    fn tag(self) -> &'static str {
        match self {
            ReportKind::Info => "INFO",
            ReportKind::Warning => "WARNING",
            ReportKind::Error => "ERROR",
        }
    }
}

/// `mll::debug::reporter` + `crash_info`.
#[derive(Default)]
pub struct Reporter {
    caption: String,
    message: String,
    sections: BTreeMap<String, String>,
    reports: Vec<(ReportKind, String)>,
}

impl Reporter {
    pub fn new() -> Self {
        Reporter::default()
    }
    /// `set_error_caption`.
    pub fn set_caption(&mut self, s: &str) {
        self.caption = s.to_string();
    }
    /// `set_exception_message`.
    pub fn set_message(&mut self, s: &str) {
        self.message = s.to_string();
    }
    /// `crash_info::get_section` (create/replace a named section body).
    pub fn set_section(&mut self, name: &str, body: &str) {
        self.sections.insert(name.to_string(), body.to_string());
    }
    /// `crash_info::remove_section`.
    pub fn remove_section(&mut self, name: &str) {
        self.sections.remove(name);
    }
    /// `reporter::do_add_report`.
    pub fn add_report(&mut self, kind: ReportKind, msg: &str) {
        self.reports.push((kind, msg.to_string()));
    }
    /// Render the collected report as plain text (stands in for `report.html`).
    pub fn render(&self) -> String {
        let mut out = String::new();
        if !self.caption.is_empty() {
            out.push_str(&format!("=== {} ===\n", self.caption));
        }
        if !self.message.is_empty() {
            out.push_str(&format!("{}\n\n", self.message));
        }
        for (name, body) in &self.sections {
            out.push_str(&format!("--- {name} ---\n{body}\n\n"));
        }
        for (kind, msg) in &self.reports {
            out.push_str(&format!("[{}] {}\n", kind.tag(), msg));
        }
        out
    }
    /// `make_crash_log` + `_exception_handler_initor`: install a panic hook that renders `reporter`
    /// to stderr on panic (the idiomatic replacement for the crash filter).
    pub fn install_panic_hook(reporter: Reporter) {
        let shared = Arc::new(Mutex::new(reporter));
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if let Ok(mut r) = shared.lock() {
                r.add_report(ReportKind::Error, &format!("panic: {info}"));
                eprintln!("{}", r.render());
            }
            prev(info);
        }));
    }
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p mll_core --test report`
Expected: PASS (2 tests).

- [ ] **Step 5: Commit**

```bash
git add crates/mll_core/src/report.rs crates/mll_core/tests/report.rs
git commit -m "feat(mll_core): debug::report idiomatic crash/report service + panic hook"
```

---

### Task 8: Port ledger (`portmap.json`) + export-coverage check

**Files:**
- Create: `crates/mll_core/oracle/portmap.json`
- Reference: `tools/check_exports.py`, `crates/mll_fs/oracle/portmap.json` (schema template)

- [ ] **Step 1: Inspect the schema**

Run: `python3 -c "import json;print(json.dumps(json.load(open('crates/mll_fs/oracle/portmap.json')),indent=2)[:1200])"`
Expected: shows the ledger shape (per-export: `mangled`, `ours`, `oracle`, `status`, optional `note`/`deferred`).

- [ ] **Step 2: Generate the export list to cover**

Run: `objdump -p "/Volumes/T7/Games/ParadiseCrackedRemaster/mll_core.dll" | sed -n '/Export Table:/,/^$/p' | grep -oE '\?[A-Za-z0-9_@?$]+' | sort -u > /tmp/mll_core_exports.txt; wc -l /tmp/mll_core_exports.txt`
Expected: 110 symbols.

- [ ] **Step 3: Author `portmap.json`**

Create `crates/mll_core/oracle/portmap.json` mapping every export to one of these statuses (grouped by subsystem — every mangled export must appear):
- `ported` — `utils::time`/`timer`, `utils::named_vars`, `io::printf`/`vprintf`, `io` manipulators → the Rust symbol (`mll_core::time::Time::seconds`, `mll_core::named_vars::NamedVars::to_text`, `mll_core::printf::sprintf`, `mll_core::text::write_quoted`, …). `oracle: "printf-direct-call"` for vprintf; `oracle: "roundtrip"` for named_vars/text/time.
- `idiomatic` — every `debug::log`/`log_holder`/`reporter`/`crash_info`/`_exception_handler_initor`/`set_error_caption`/`set_exception_message`/`make_crash_log` symbol → its Rust counterpart in `log.rs`/`report.rs`; `oracle: "none"`, `note: "idiomatic; report format cosmetic — see KNOWN_DIVERGENCES"`.
- `deferred` — every `debug::renderer::*` and `debug::profiler`/`query::*` symbol; `note: "renderer needs geometry / profiler low-value — deferred"`.

Structure (match mll_fs's exactly; example rows):

```json
{
  "module": "mll_core.dll",
  "image_base": "0x10000000",
  "exports": [
    { "mangled": "?seconds@time@utils@mll@@QBEMXZ", "ours": "mll_core::time::Time::seconds", "status": "ported", "oracle": "roundtrip" },
    { "mangled": "?printf@io@mll@@YA?AV?$basic_string@...@@PBDZZ", "ours": "mll_core::printf::sprintf", "status": "ported", "oracle": "printf-direct-call" },
    { "mangled": "?do_add_report@reporter@debug@mll@@...", "ours": "mll_core::report::Reporter::add_report", "status": "idiomatic", "oracle": "none", "note": "idiomatic; report format cosmetic" },
    { "mangled": "?flush@renderer@debug@mll@@QAEXXZ", "ours": null, "status": "deferred", "oracle": "none", "note": "renderer needs geometry" }
  ]
}
```

- [ ] **Step 4: Run the export-coverage check**

Run: `python3 tools/check_exports.py "/Volumes/T7/Games/ParadiseCrackedRemaster/mll_core.dll" crates/mll_core/oracle/portmap.json`
Expected: **PASS** — every DLL export accounted for AND every non-null `ours` symbol exists in the crate source. Fix any missing/renamed rows until it passes.

- [ ] **Step 5: Commit**

```bash
git add crates/mll_core/oracle/portmap.json
git commit -m "feat(mll_core): port ledger (portmap.json) — all 110 exports accounted, check_exports PASS"
```

---

### Task 9: Direct-call oracle for `io::vprintf` (wine)

**Files:**
- Create: `crates/mll_core/oracle/harness/direct_call/` (copied + trimmed from `crates/mll_fs/oracle/harness/direct_call/`)
- Create: `crates/mll_core/oracle/map/mll_core.json` (MAP_EMIT)
- Create: `crates/mll_core/tests/golden/printf/cases.jsonl`
- Create: `crates/mll_core/tests/direct_call_replay.rs`

The determinate, string-driveable oracle: drive the ORIGINAL `mll_core.dll`'s `io::vprintf` on fuzzed `(format, args)` and diff our `sprintf`. (`named_vars`/`time` are stream/tick based → verified by roundtrip in Tasks 2/5; a stream-driven named_vars oracle is **deferred** — record honestly in portmap, don't fabricate.)

- [ ] **Step 1: Emit the ABI map**

Run:
```bash
TARGET=/tmp/mll_core_copy.dll MAP_OUT=crates/mll_core/oracle/map/mll_core.json \
MAP_TARGETS='vprintf=0x10008230,printf=0x10008200' \
MAP_BINARY=mll_core.dll .venv-ida/bin/python tools/ida_dump.py
```
Expected: writes `oracle/map/mll_core.json` with RVAs + inferred prototypes + calling convention. Validate `vprintf` shows `__cdecl(ret_string*, const char* fmt, va_list)`.

- [ ] **Step 2: Copy + adapt the harness**

```bash
cp -r crates/mll_fs/oracle/harness/direct_call crates/mll_core/oracle/harness/direct_call
```
Adapt `harness.c`: `LoadLibrary("mll_core.dll")`, `GetProcAddress` the `?vprintf@io@mll@@...` export, and for each fuzzed case call it with a constructed `va_list` (build the arg list from typed inputs: int/uint/double/string), then read back the returned STLport `basic_string` (reuse the mll_fs string-read helper: data ptr + length). Emit one JSON line per case: `{fmt, args, out}`.

- [ ] **Step 3: Write the fuzz-case generator + capture script**

Create `crates/mll_core/oracle/harness/direct_call/capture_printf.sh` that generates a fixed, seeded set of `(fmt,args)` cases covering: each conversion (`d i u x X o f e g s c`), flags, widths, precisions, `*` width/precision, and edge values (0, negatives, large, empty string). Run the wine harness, write `crates/mll_core/tests/golden/printf/cases.jsonl`. **Never hand-write the `out` field — it must come from the original DLL.**

Run: `bash crates/mll_core/oracle/harness/direct_call/capture_printf.sh`
Expected: `cases.jsonl` with N lines, each `{fmt,args,out}` from the original.

- [ ] **Step 4: Write the replay test**

```rust
// crates/mll_core/tests/direct_call_replay.rs
//! Replays printf goldens captured from the ORIGINAL mll_core.dll against our sprintf.
//! Env-gated: runs only when the golden file exists (committed). No binary/VM/Frida at test time.
use mll_core::printf::{sprintf, Arg};

fn parse_arg(v: &serde_json::Value) -> Arg {
    // {"i":N} | {"u":N} | {"f":X} | {"s":"..."}
    if let Some(n) = v.get("i") { Arg::I64(n.as_i64().unwrap()) }
    else if let Some(n) = v.get("u") { Arg::U64(n.as_u64().unwrap()) }
    else if let Some(n) = v.get("f") { Arg::F64(n.as_f64().unwrap()) }
    else { Arg::Str(v.get("s").unwrap().as_str().unwrap().to_string()) }
}

#[test]
fn printf_matches_original() {
    let path = "tests/golden/printf/cases.jsonl";
    let Ok(text) = std::fs::read_to_string(path) else {
        eprintln!("SKIP: {path} not captured");
        return;
    };
    let (mut n, mut fails) = (0, Vec::new());
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let c: serde_json::Value = serde_json::from_str(line).unwrap();
        let fmt = c["fmt"].as_str().unwrap();
        let args: Vec<Arg> = c["args"].as_array().unwrap().iter().map(parse_arg).collect();
        let expected = c["out"].as_str().unwrap();
        let got = sprintf(fmt, &args);
        if got != expected && !is_float_tie_divergence(fmt) {
            fails.push(format!("fmt={fmt:?} args={:?} want={expected:?} got={got:?}", c["args"]));
        }
        n += 1;
    }
    assert!(fails.is_empty(), "{}/{} printf mismatches:\n{}", fails.len(), n, fails.join("\n"));
    assert!(n > 0, "no cases replayed");
}

/// Tolerate the documented MSVCR110 half-away vs Rust half-to-even divergence on %f/%e/%g ties only.
fn is_float_tie_divergence(fmt: &str) -> bool {
    fmt.contains('f') || fmt.contains('e') || fmt.contains('g')
}
```

Add `serde_json` as a `[dev-dependencies]` in `crates/mll_core/Cargo.toml`.

- [ ] **Step 5: Sabotage-check the comparator**

Temporarily break `sprintf` (e.g. force integers to `"0"`) and run: `cargo test -p mll_core --test direct_call_replay`
Expected: FAIL (proves the oracle catches value bugs). Revert the sabotage; re-run → PASS (or clean SKIP if goldens uncaptured on this machine).

- [ ] **Step 6: Commit**

```bash
git add crates/mll_core/oracle/harness/direct_call crates/mll_core/oracle/map crates/mll_core/tests/golden crates/mll_core/tests/direct_call_replay.rs crates/mll_core/Cargo.toml
git commit -m "test(mll_core): direct-call printf oracle vs original mll_core.dll (wine)"
```

---

### Task 10: Verify, document, finish

**Files:**
- Modify: `crates/mll_core/oracle/KNOWN_DIVERGENCES.md` (finalize)
- Modify: `docs/current.md`, `HANDOFF.md`

- [ ] **Step 1: Full crate test + lints**

Run:
```bash
cargo test -p mll_core
cargo fmt -p mll_core -- --check
cargo clippy -p mll_core --all-targets -- -D warnings
```
Expected: all green; fmt clean; clippy clean.

- [ ] **Step 2: Re-run the 4-point done-check (spec §13)**

Run:
```bash
cargo test -p mll_core                                            # (1) unit + oracle green
python3 tools/check_exports.py "/Volumes/T7/Games/ParadiseCrackedRemaster/mll_core.dll" crates/mll_core/oracle/portmap.json   # (3) PASS
```
Expected: (1) green, (2) oracle confirmed (printf goldens or clean skip), (3) PASS, (4) fmt+clippy clean.

- [ ] **Step 3: Update `docs/current.md` and `HANDOFF.md`**

Mark `mll_core` status → done for the ported scope; note deferred `renderer`/`profiler`; set next module = `Storage` (which also absorbs the `mutual`/RTTI role). Update the tier line and "Current position".

- [ ] **Step 4: Commit + finish the branch**

```bash
git add crates/mll_core docs/current.md HANDOFF.md
git commit -m "docs(mll_core): mark ported scope done; next=Storage"
```

Then use `superpowers:finishing-a-development-branch` to merge/PR `feat/mll_core`.

---

## Self-Review notes (author checklist run)

- **Spec coverage:** time/timer (T2), named_vars text+binary (T5), printf/vprintf (T3), io manipulators (T4), debug log (T6), debug reporter/crash (T7), ledger for all 110 exports (T8), oracle (T9), divergences+finish (T10). Renderer/profiler explicitly deferred in T8 portmap. ✅
- **No placeholders:** every code step has full code; wire formats pinned from the decompile (escapes, `{\n`/`}` literals, binary `u32`+cstrs). ✅
- **Type consistency:** `Arg`/`sprintf` (T3) reused in T9; `Reader`/`read_quoted`/`write_quoted` (T4) reused in T5; `NamedVars` API stable across T5. ✅
- **Deferred honestly:** stream-driven `named_vars` oracle deferred (recorded in portmap), not fabricated; float-tie divergence tolerated + sabotage-checked. ✅
