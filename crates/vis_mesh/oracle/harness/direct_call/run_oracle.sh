#!/usr/bin/env bash
# The vis_mesh DIFFERENTIAL ORACLE, end to end: original vis_mesh.dll (wine, direct-call) vs the
# Rust port, on the SAME MASCEV04 bytes and the SAME rays. Nothing here is a committed golden.
#
#   ./run_oracle.sh [map.mllev] [mesh_count] [rays_per_mesh]
#
# For each of the first N MASCEV04 repositories embedded in a shipped map
# (root/general/shared/mesh/<n> -- see ../../DEFERRED-ORACLE.md), it:
#   1. extracts the shipped bytes and re-serializes them through OUR writer (Mesh::to_masce);
#   2. generates a deterministic ray list sized to that mesh;
#   3. traces on the ORIGINAL DLL (shipped bytes), on the ORIGINAL DLL (our rewritten bytes), and
#      on the Rust port, and diffs all three;
#   4. runs the SABOTAGE check -- a 0.5-unit perturbation MUST make the diff fail, or the
#      comparison is a rubber stamp.
#
# EVERY STEP IS FATAL, and a run that diffed ZERO meshes is a FAILURE. The earlier version wrote
# `|| continue` on each step and only ever set fail=1 from a real diff mismatch, so a run in which
# nothing ran at all reported "ORACLE OK" with exit 0 -- e.g. on a .mllev path that does not exist.
# That is exactly the "comparison that always agrees" class this harness exists to rule out.
set -uo pipefail
cd "$(dirname "$0")"
HERE="$(pwd)"
REPO="$(cd ../../../../.. && pwd)"
# Папка игры: KDR_GAME_DIR из окружения или из ../.cargo/config.toml (tools/kdr_env.py); нет — ошибка.
GAME="$(python3 ../../../../../tools/kdr_env.py KDR_GAME_DIR)" || exit 1
MAP="${1:-$GAME/Data_unpacked/kdr_maps/Maps/h_house.mllev}"
COUNT="${2:-8}"
RAYS="${3:-200}"
RUN=/tmp/vis_mesh_oracle
export PATH="$HOME/.cargo/bin:$PATH"

./build.sh "$RUN" >/dev/null || exit 1
cargo build -q --manifest-path "$REPO/Cargo.toml" -p vis_mesh --example oracle_trace || exit 1
EX="cargo run -q --manifest-path $REPO/Cargo.toml -p vis_mesh --example oracle_trace --"

fail=0
compared=0
for i in $(seq 0 $((COUNT - 1))); do
  broke=""
  for step in extract rewrite rays trace; do
    case "$step" in
      extract) $EX extract "$MAP" "$i" "$RUN/m$i.masce" 2>/dev/null ;;
      rewrite) $EX rewrite "$RUN/m$i.masce" "$RUN/m${i}_rw.masce" 2>/dev/null ;;
      rays)    $EX rays "$RUN/m$i.masce" "$RAYS" "$RUN/m$i.rays" 2>/dev/null ;;
      trace)   $EX trace "$RUN/m$i.masce" "$RUN/m$i.rays" > "$RUN/port_$i.txt" ;;
    esac || { broke="$step"; break; }
  done
  if [ -n "$broke" ]; then
    echo "FAIL [mesh $i]: '$broke' failed -- a mesh that cannot be prepared is a failure, not a skip"
    fail=1
    continue
  fi

  for variant in "" "_rw"; do
    wine "$RUN/trace_oracle.exe" "Z:$RUN" "Z:$RUN/m$i$variant.masce" "Z:$RUN/m$i.rays" 2>/dev/null \
      | sed -n '/RAYS BEGIN/,$p' > "$RUN/orig_$i$variant.txt"
    python3 "$HERE/diff_trace.py" "$RUN/orig_$i$variant.txt" "$RUN/port_$i.txt" \
      --label "mesh $i${variant:+ (bytes rewritten by our writer)}" || fail=1
    compared=$((compared + 1))
  done

  # Sabotage: the same comparison, with the port's hits shifted 0.5 units. MUST fail.
  if python3 "$HERE/diff_trace.py" "$RUN/orig_$i.txt" "$RUN/port_$i.txt" \
       --sabotage 0.5 --label "mesh $i SABOTAGE" >/dev/null; then
    echo "FAIL: the sabotage check PASSED for mesh $i -- the comparison is not real"
    fail=1
  fi
done

if [ "$compared" -eq 0 ]; then
  echo "FAIL: zero mesh/variant pairs were diffed -- a run that compares nothing does not pass"
  fail=1
fi

echo "diffed $compared mesh/variant pairs over $COUNT requested meshes"
if [ "$fail" -eq 0 ]; then echo "ORACLE OK"; else echo "ORACLE FAILED"; fi
exit "$fail"
