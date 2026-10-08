#!/usr/bin/env python3
"""Seeded, deterministic input generator for the Options config oracle.

Stage-3 of the differential-oracle framework (see
docs/superpowers/plans/2026-07-21-differential-oracle-framework.md, Task 3).
This script produces only the INPUTS the capture stage (Task 5) will feed to
the original Options.exe -- it does NOT call the original and does NOT write
any expected.cfg. Output layout mirrors (minus expected.cfg) the golden tree
consumed by Options/faithful/tests/oracle_replay_test.cpp:

    <out>/defaults/case0/                       # no input needed
    <out>/set_save/fuzz_NNNN/input.values       # "i/f/s <key> <value>" per line
    <out>/load_save/rt_NNNN/input.cfg           # raw `key "value"` cfg text

input.values contract (must match oracle_replay_test.cpp's applyValues AND
Options/faithful/tests/oracle_replay_test.cpp's set_save consumer exactly):
one assignment per line, "<type> <key> <rest-to-end-of-line>" where <type> is
one of i/f/s. The 2-char prefix ("i ", "f ", or "s ") is stripped, the next
whitespace-delimited token is the key, and everything after exactly one
following space is the value verbatim to end of line. Values must never
contain '\\n' or '\\r' -- the format is strictly one assignment per line.

Determinism: everything is drawn from a local random.Random(seed) instance
(default seed 1337), never the global `random` module and never a
nondeterministic source (no time, no os.urandom). Same --seed + --count
reproduces byte-identical output, which is required because goldens captured
later (Task 5) must stay in sync with these inputs.
"""
import argparse
import os
import random
import shutil

# --- The real config schema (source of truth: Options/faithful/src/core/config.cpp,
# Config::loadDefaults). Keep this list in sync if that function ever changes. ---

INT_KEYS = [
    "system.video.driver",
    "system.video.device",
    "system.video.width",
    "system.video.height",
    "system.video.bpp",
    "system.video.freq",
    "system.video.texquality",
    "system.video.mipmap",
    "system.video.windowed",
    "system.video.intel",
    "system.video.reflection",
    "system.sound.type",
    "system.video.triple",
    "system.video.shadowquality",
    "system.video.usecompressing",
    "system.video.tl_optimization",
    "system.video.lightmaps",
    "game.environment",
    "game.dynamic_lights",
    "game.mark_path",
    "game.mark_lands",
    "game.mark_exit_zone",
    "game.mark_wave_front",
    "game.marks_on_walls",
    "game.helper",
    "game.type",
]
assert len(INT_KEYS) == 26

FLOAT_KEYS = [
    "system.input.sensitivity",
    "system.video.gamma",
    "system.video.effectsquality",
    "system.net.refreshtime",
    "game.anispeed",
    "game.camera_speed",
    "game.animaquality",
]
assert len(FLOAT_KEYS) == 7

STRING_KEYS = ["game.mod"]
assert len(STRING_KEYS) == 1

ALL_KEYS = INT_KEYS + FLOAT_KEYS + STRING_KEYS

INT_MIN = -2147483648
INT_MAX = 2147483647

# Unknown-key pool for load_save malformation (keys the schema does NOT own;
# Config::load keeps these as strings per its "unknown -> keep as string" branch).
UNKNOWN_KEYS = [
    "system.video.nonexistent",
    "totally.unknown.key",
    "game.unused_flag",
    "legacy.setting.gone",
]

# Sample values used when a filler string assignment lands on game.mod.
MOD_NAME_POOL = ["", "default", "mod_alpha", "TestMod123", "мод", "space mod", "user's mod"]


def _no_line_breaks(value):
    """Defensive guard: string values must never contain \\n or \\r (one-line format)."""
    if "\n" in value or "\r" in value:
        raise ValueError(f"string value contains a forbidden line break: {value!r}")
    return value


# --------------------------------------------------------------------------
# set_save: random typed assignments (input.values)
# --------------------------------------------------------------------------

def random_int_str(rng):
    return str(rng.randint(INT_MIN, INT_MAX))


def random_float_str(rng, precision=None):
    if precision is None:
        precision = rng.randint(0, 6)
    value = rng.uniform(-100000.0, 100000.0)
    return f"{value:.{precision}f}"


def random_mod_str(rng):
    return _no_line_breaks(rng.choice(MOD_NAME_POOL))


def edge_int_assignments(rng):
    """ints: {0, -1, 1, INT_MAX, INT_MIN, random} -- one (key, value) per edge value."""
    values = [0, -1, 1, INT_MAX, INT_MIN, rng.randint(INT_MIN, INT_MAX)]
    return [("i", rng.choice(INT_KEYS), str(v)) for v in values]


def edge_float_assignments(rng):
    """floats: {0.0, 1.7, negative, large magnitude, random w/ varied precision}."""
    out = [
        ("f", rng.choice(FLOAT_KEYS), "0.0"),
        ("f", rng.choice(FLOAT_KEYS), "1.7"),
    ]
    negative = -abs(rng.uniform(1.0, 9999.0))
    out.append(("f", rng.choice(FLOAT_KEYS), f"{negative:.3f}"))
    large = rng.uniform(1e6, 1e9) * rng.choice([1, -1])
    out.append(("f", rng.choice(FLOAT_KEYS), f"{large:.2f}"))
    for precision in (0, 1, 4, 6):
        out.append(("f", rng.choice(FLOAT_KEYS), random_float_str(rng, precision)))
    return out


def edge_string_assignments():
    """strings (game.mod): {empty, cyrillic, spaces, embedded quote}."""
    values = ["", "пример", "some mod name", 'weird "quoted" mod']
    for v in values:
        _no_line_breaks(v)
    return [("s", "game.mod", v) for v in values]


def random_assignment(rng):
    key = rng.choice(ALL_KEYS)
    if key in INT_KEYS:
        return ("i", key, random_int_str(rng))
    if key in FLOAT_KEYS:
        return ("f", key, random_float_str(rng))
    return ("s", key, random_mod_str(rng))


def format_values_line(kind, key, value):
    _no_line_breaks(value)
    if value == "":
        return f"{kind} {key}"
    return f"{kind} {key} {value}"


def write_set_save_cases(rng, out_dir, count):
    # Edge values are queued once, then distributed round-robin across whatever
    # cases exist -- guarantees every edge value appears even if --count is small,
    # and spreads them out (rather than dumping them all into case 0) when --count
    # is generous.
    forced = edge_int_assignments(rng) + edge_float_assignments(rng) + edge_string_assignments()
    per_case = [[] for _ in range(count)]
    for i, item in enumerate(forced):
        per_case[i % count].append(item)

    for i in range(count):
        n_filler = rng.randint(1, 3)
        for _ in range(n_filler):
            per_case[i].append(random_assignment(rng))

        case_dir = os.path.join(out_dir, "set_save", f"fuzz_{i:04d}")
        os.makedirs(case_dir, exist_ok=True)
        lines = [format_values_line(k, key, val) for (k, key, val) in per_case[i]]
        with open(os.path.join(case_dir, "input.values"), "w", encoding="utf-8", newline="") as f:
            f.write("\n".join(lines) + "\n")


# --------------------------------------------------------------------------
# load_save: raw cfg text, valid + malformed variants (input.cfg)
# --------------------------------------------------------------------------

MALFORMATIONS = [
    "missing_quote",
    "extra_whitespace",
    "unknown_key",
    "duplicate_key",
    "crlf",
    "blank_lines",
]


def cfg_value_for_key(rng, key):
    if key in INT_KEYS:
        return str(rng.randint(INT_MIN, INT_MAX))
    if key in FLOAT_KEYS:
        return f"{rng.uniform(-1000.0, 1000.0):.6f}"
    return _no_line_breaks(rng.choice(MOD_NAME_POOL))


def build_valid_lines(rng):
    """A plausible `key "value"` cfg body: a random subset of real keys, random order."""
    n_keys = rng.randint(5, len(ALL_KEYS))
    keys = rng.sample(ALL_KEYS, n_keys)
    return [f'{key} "{cfg_value_for_key(rng, key)}"' for key in keys]


def apply_malformation(rng, kind, lines):
    """Returns (lines, line_ending) after injecting one malformed-parser stressor."""
    lines = list(lines)
    line_ending = "\n"

    if kind == "missing_quote":
        idx = rng.randrange(len(lines))
        # build_valid_lines always emits `key "value"`, so the picked line ends with a
        # closing quote. Assert it (rather than a silent `if`) so a future value-pool
        # change that breaks the invariant surfaces loudly instead of no-op'ing the fuzz.
        assert lines[idx].endswith('"'), f"expected quoted line, got: {lines[idx]!r}"
        lines[idx] = lines[idx][:-1]  # drop closing quote -> unterminated value

    elif kind == "extra_whitespace":
        idx = rng.randrange(len(lines))
        pad = rng.choice(["  ", "\t", "   "])
        key, _, rest = lines[idx].partition(" ")
        lines[idx] = f"{pad}{key}{pad}{rest}{pad}"

    elif kind == "unknown_key":
        key = rng.choice(UNKNOWN_KEYS)
        value = _no_line_breaks(rng.choice(MOD_NAME_POOL + ["1", "-1", "3.14"]))
        lines.append(f'{key} "{value}"')

    elif kind == "duplicate_key":
        # Re-declare an existing key with a different value later in the file.
        idx = rng.randrange(len(lines))
        key = lines[idx].split(' "', 1)[0]
        lines.append(f'{key} "{cfg_value_for_key(rng, key)}"')

    elif kind == "crlf":
        line_ending = "\r\n"

    elif kind == "blank_lines":
        for _ in range(rng.randint(1, 3)):
            lines.insert(rng.randint(0, len(lines)), "")

    return lines, line_ending


def write_load_save_cases(rng, out_dir, count):
    for i in range(count):
        base_lines = build_valid_lines(rng)

        if i < len(MALFORMATIONS):
            # Front-load the malformations one-per-case: this guarantees the kinds
            # MALFORMATIONS[0:count] appear. Full coverage of ALL N kinds therefore
            # requires --count >= len(MALFORMATIONS) (with fewer cases the later kinds
            # -- duplicate_key, crlf, blank_lines -- never fire).
            kind = MALFORMATIONS[i]
        elif (i - len(MALFORMATIONS)) % 3 == 0:
            # Sprinkle further malformed cases among the rest.
            kind = rng.choice(MALFORMATIONS)
        else:
            kind = "valid"

        if kind == "valid":
            lines, line_ending = base_lines, "\n"
        else:
            lines, line_ending = apply_malformation(rng, kind, base_lines)

        case_dir = os.path.join(out_dir, "load_save", f"rt_{i:04d}")
        os.makedirs(case_dir, exist_ok=True)
        text = line_ending.join(lines) + line_ending
        with open(os.path.join(case_dir, "input.cfg"), "w", encoding="utf-8", newline="") as f:
            f.write(text)


# --------------------------------------------------------------------------

def write_defaults_case(out_dir):
    # No input needed for the `defaults` op (it's just DefaultConfig()+save() on
    # the original); the directory only needs to exist so the layout is complete.
    os.makedirs(os.path.join(out_dir, "defaults", "case0"), exist_ok=True)


def main():
    parser = argparse.ArgumentParser(
        description=(
            "Deterministic, seeded generator of fuzzed Options-config INPUTS "
            "(no oracle call, no expected.cfg -- see Task 5 for capture). "
            "Produces defaults/, set_save/, and load_save/ case directories "
            "under --out, matching the golden layout consumed by "
            "oracle_replay_test.cpp minus expected.cfg."
        )
    )
    parser.add_argument("--out", required=True, help="output work directory (created/overwritten)")
    parser.add_argument("--seed", type=int, default=1337, help="RNG seed (default: 1337)")
    parser.add_argument(
        "--count", type=int, default=32,
        help="number of set_save cases AND number of load_save cases (default: 32)",
    )
    args = parser.parse_args()

    if args.count < 1:
        parser.error("--count must be >= 1")

    rng = random.Random(args.seed)

    if os.path.exists(args.out):
        shutil.rmtree(args.out)
    os.makedirs(args.out, exist_ok=True)

    write_defaults_case(args.out)
    write_set_save_cases(rng, args.out, args.count)
    write_load_save_cases(rng, args.out, args.count)

    print(f"wrote {args.count} set_save cases + {args.count} load_save cases + 1 defaults case "
          f"to {args.out} (seed={args.seed})")


if __name__ == "__main__":
    main()
