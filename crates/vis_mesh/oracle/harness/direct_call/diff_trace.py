#!/usr/bin/env python3
"""Differ for the vis_mesh traceRay oracle: compare two `<index> <distance>` streams.

One stream comes from the ORIGINAL `vis_mesh.dll` (trace_oracle.exe under wine), the other from the
Rust port (`cargo run -p vis_mesh --example oracle_trace -- trace`). Neither side is a committed
golden: both are produced from the same MASCEV04 bytes and the same ray list.

Compare rules (oracle/KNOWN_DIVERGENCES.md item 9):
  * hit/miss (distance < 0) must agree EXACTLY -- a miss is -1.0, never "a large distance";
  * a mutual hit's distances must agree within DIST_EPS (default 1e-4), which covers MSVCR110
    vs Rust float differences in the quaternion->matrix / 4x4 compose path.

DIST_EPS is a MEASUREMENT, not a comfortable round number. Over all 104 meshes of h_house x 200
rays, the worst observed |delta| between the original DLL and the port is 3.08e-05 (on the largest
mesh, 6033 vertices / 3939 triangles -- the longest accumulation chain in the corpus); every other
mesh sits near 1e-06. 1e-4 therefore keeps a ~3x margin over the measured worst case and all 104
meshes stay green, while the previous 1e-3 was ~32x the worst case and cost real sensitivity: under
a "scale x1.001" sabotage of the model it caught only 28-90 of the 122-146 hits per mesh, because
the rest of the induced error fit inside the tolerance.

`--sabotage <delta>` perturbs the SECOND stream's hit distances by `delta` before comparing. The
oracle is only meaningful if that makes it FAIL, so the runner always performs that check.

Usage: diff_trace.py <original.txt> <port.txt> [--eps 1e-4] [--sabotage 0.5] [--label NAME]
Exit code 0 == the streams agree.
"""
import sys


def load(path):
    out = {}
    for line in open(path):
        fields = line.split()
        if len(fields) == 2 and fields[0].isdigit():
            out[int(fields[0])] = float(fields[1])
    return out


def main():
    args = sys.argv[1:]
    eps, sabotage, label = 1e-4, 0.0, "trace"
    positional = []
    index = 0
    while index < len(args):
        if args[index] == "--eps":
            eps = float(args[index + 1]); index += 2
        elif args[index] == "--sabotage":
            sabotage = float(args[index + 1]); index += 2
        elif args[index] == "--label":
            label = args[index + 1]; index += 2
        else:
            positional.append(args[index]); index += 1
    if len(positional) != 2:
        print(__doc__)
        return 2

    original, port = load(positional[0]), load(positional[1])
    if not original or not port:
        print(f"FAIL [{label}]: an empty trace stream "
              f"({len(original)} original, {len(port)} port)")
        return 1
    if set(original) != set(port):
        print(f"FAIL [{label}]: ray sets differ ({len(original)} vs {len(port)})")
        return 1

    if sabotage:
        port = {k: (v + sabotage if v >= 0 else v) for k, v in port.items()}

    mismatches, hits, worst = [], 0, 0.0
    for key in sorted(original):
        a, b = original[key], port[key]
        if a >= 0:
            hits += 1
        if (a < 0) != (b < 0):
            mismatches.append((key, a, b, "hit/miss"))
        elif a >= 0:
            delta = abs(a - b)
            worst = max(worst, delta)
            if delta > eps:
                mismatches.append((key, a, b, f"delta {delta:.6g}"))

    print(f"[{label}] rays={len(original)} hits={hits} "
          f"max|delta|={worst:.6g} mismatches={len(mismatches)}")
    for key, a, b, why in mismatches[:10]:
        print(f"    ray {key}: original={a} port={b}  ({why})")
    return 1 if mismatches else 0


if __name__ == "__main__":
    sys.exit(main())
