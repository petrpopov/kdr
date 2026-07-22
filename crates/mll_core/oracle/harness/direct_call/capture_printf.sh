#!/usr/bin/env bash
# Drive the ORIGINAL mll_core.dll's io::vprintf (via harness.exe under wine) over a FIXED, seeded
# corpus covering every conversion (d i u x X o f e g s c), the flags (- + space 0 #), widths,
# precisions, `*` width/precision, and edge values (0, negatives, INT_MIN/MAX, empty string, a
# Cyrillic %s). Emits one golden line per case: {"fmt":..,"args":[..],"out":".."}. The `out` field
# is produced ENTIRELY by the original DLL — never hand-written. Deterministic; commit the result
# to crates/mll_core/tests/golden/printf/cases.jsonl. Run build.sh first.
set -euo pipefail
cd "$(dirname "$0")"
RUNDIR="${1:-/tmp/dcall_core}"
WINE="${WINE:-wine}"
export WINEDEBUG=-all

# UTF-8 hex of "привет" — passed via the codepage-safe sx: (hex) channel so there is zero argv
# codepage ambiguity; the DLL copies the bytes verbatim for %s.
CYR="$(printf '%s' 'привет' | xxd -p | tr -d '\n')"

US=$'\x1f' # field separator (never appears in a fmt or arg token)

# fmt<US>tok<US>tok...  — args are listed in vararg CONSUMPTION order (width, precision, value).
CASES=(
  # --- %d / %i: sign, edges ---
  "%d${US}i:0"
  "%d${US}i:42"
  "%d${US}i:-42"
  "%i${US}i:12345"
  "%d${US}i:2147483647"
  "%d${US}i:-2147483648"
  # --- %u / %x / %X / %o + '#' alt ---
  "%u${US}u:0"
  "%u${US}u:4294967295"
  "%x${US}u:255"
  "%X${US}u:255"
  "%#x${US}u:255"
  "%#X${US}u:255"
  "%o${US}u:8"
  "%#o${US}u:8"
  # --- flags: - + space 0 ---
  "%5d${US}i:42"
  "%-5d|${US}i:42"
  "%05d${US}i:42"
  "%+d${US}i:42"
  "% d${US}i:42"
  "%+d${US}i:-42"
  "%08x${US}u:255"
  # --- integer precision ---
  "%.5d${US}i:42"
  "%.0d${US}i:0"
  "%8.3d${US}i:5"
  "%.4x${US}u:255"
  # --- '*' width / precision ---
  "%*d${US}i:5${US}i:42"
  "%-*d|${US}i:5${US}i:42"
  "%.*d${US}i:3${US}i:42"
  # --- %c ---
  "%c${US}i:65"
  "%c${US}i:122"
  "%5c${US}i:65"
  "%-5c|${US}i:65"
  # --- %s: plain, precision, width, empty, Cyrillic ---
  "%s${US}s:hello"
  "%s!${US}s:hi"
  "%.3s${US}s:hello"
  "%5s${US}s:ab"
  "%-5s|${US}s:ab"
  "%s${US}s:"
  "%10.3s|${US}s:hello"
  "%s${US}sx:${CYR}"
  # --- %f / %e / %g (float group; ties + Windows 3-digit exponent tolerated at replay) ---
  "%f${US}f:3.14159"
  "%.2f${US}f:3.14159"
  "%8.2f${US}f:3.14159"
  "%.0f${US}f:2.0"
  "%+.1f${US}f:1.5"
  "%f${US}f:0.0"
  "%f${US}f:-3.5"
  "%08.2f${US}f:3.14159"
  "%e${US}f:12345.678"
  "%E${US}f:12345.678"
  "%.3e${US}f:0.0001234"
  "%g${US}f:0.0001234"
  "%g${US}f:123456.0"
  "%.*f${US}i:2${US}f:3.14159"
  "%*.*f${US}i:10${US}i:3${US}f:3.14159"
  # --- literals + multi-arg mixes ---
  "100%%"
  "no args here"
  "%d%% done${US}i:50"
  "%d-%s-%x${US}i:7${US}s:abc${US}u:255"
  "[%5d] %-8s|%c${US}i:42${US}s:hi${US}i:33"
  "%d %f %s${US}i:1${US}f:2.5${US}s:end"
)

# Run one wine invocation with a hard kill-guard (macOS has no `timeout`); a hung wine call can't
# stall the capture forever.
run_case() {
  ( "$WINE" harness.exe "$@" 2>/dev/null ) &
  local pid=$! n=0
  while kill -0 "$pid" 2>/dev/null; do
    sleep 0.5; n=$((n + 1))
    if [ "$n" -ge 60 ]; then
      kill -9 "$pid" 2>/dev/null || true
      wineserver -k 2>/dev/null || true
      echo "TIMEOUT" >&2
      return 124
    fi
  done
  wait "$pid"
}

cd "$RUNDIR"
for entry in "${CASES[@]}"; do
  IFS="$US" read -ra parts <<<"$entry"
  run_case printf "${parts[@]}"
done | tr -d '\r' # wine emits CRLF in text mode; commit LF goldens
