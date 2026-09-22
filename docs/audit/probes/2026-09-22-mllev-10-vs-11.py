#!/usr/bin/env python3
"""Byte-level recon: чем карта формата 1.1 (ВЗ:ПИ) отличается от 1.0 (КДР/сток).

Статический разбор, ничего не исполняет. Делает три вещи:
  1. Заголовок (major, minor) всех 17 стоковых карт `maps/*.mllev`.
  representative-пара: pd_5floor.mllev (1.0) vs academy.mllev (1.1) — полный
  рекурсивный проход внешнего архива (имя-CStr, kind u32, payload, count u32,
  дети) с проверкой «кончилось ровно на EOF» и сбором СХЕМЫ: какие пути секций
  существуют, какие kind, распределения размеров payload.
  3. Внутренний формат root/general/basis/dat: заголовок версии, имена, грани
  (20 Б), вершины (44 Б), хвост load_helper — сравнение инвариантов 1.0 против 1.1.

Схемы сравниваются по нормализованному пути (номера этажей/мешей -> *).
Вывод — читаемый отчёт в stdout.
"""
import os
import struct
import sys
from collections import Counter, defaultdict
from pathlib import Path

GAME = Path(os.environ.get("KDR_GAME_DIR", "/Volumes/T7/Games/PowerOfLawMissions"))
MAPS = GAME / "maps"
A = MAPS / "pd_5floor.mllev"   # 1.0
B = MAPS / "academy.mllev"     # 1.1

NORMALIZERS = ("floors", "mesh")


def u32(buf, pos):
    return struct.unpack_from("<I", buf, pos)[0], pos + 4


def cstr(buf, pos):
    end = buf.index(b"\x00", pos)
    return buf[pos:end], end + 1


def norm_path(path: str) -> str:
    import re

    parts = path.split("/")
    out = []
    for part in parts:
        if re.fullmatch(r"\d+", part) or re.fullmatch(r"[^\d]+\d+", part):
            out.append(re.sub(r"\d+", "*", part))
        else:
            out.append(part)
    return "/".join(out)


def walk(buf, pos, parent, depth, stats, limit):
    name, pos = cstr(buf, pos)
    name_s = name.decode("cp1251", "replace")
    path = f"{parent}/{name_s}" if parent else name_s
    kind, pos = u32(buf, pos)
    size, pos = u32(buf, pos)
    payload = buf[pos:pos + size]
    if len(payload) != size:
        raise ValueError(f"{path}: payload обрезан ({len(payload)} из {size})")
    pos += size
    count, pos = u32(buf, pos)
    key = norm_path(path)
    st = stats[key]
    st["n"] += 1
    st["kinds"][kind] += 1
    st["sizes"][size] += 1
    st["counts"][count] += 1
    for _ in range(count):
        pos = walk(buf, pos, path, depth + 1, stats, limit)
    return pos


def header(buf, label):
    major, pos = u32(buf, 0)
    minor, pos = u32(buf, pos)
    count, pos = u32(buf, pos)
    print(f"{label}: archive {major}.{minor}, root_count={count}, file={len(buf)} B")
    return (major, minor), pos


def basis_payload(payload, label):
    pos = 0
    first, pos = u32(payload, pos)
    if first == 0xFFFFFFFF:
        major, pos = u32(payload, pos)
        minor, pos = u32(payload, pos)
        names_n, pos = u32(payload, pos)
        ver = f"explicit {major}.{minor}"
    else:
        names_n = first
        ver = "implicit 0.0"
    names = []
    for _ in range(names_n):
        nm, pos = cstr(payload, pos)
        names.append(nm.decode("cp1251", "replace"))
    faces_n, pos = u32(payload, pos)
    pos += faces_n * 20
    verts_n, pos = u32(payload, pos)
    pos += verts_n * 44
    trailer = len(payload) - pos
    print(f"  {label} basis: ver={ver} names={names_n} faces={faces_n} "
          f"vertices={verts_n} trailer(load_helper)={trailer} B, "
          f"consumed_exact={trailer >= 0}")
    # первые несколько имён материалов — для сравнения семантики
    print(f"    first names: {names[:4]}")
    return {"ver": ver, "faces": faces_n, "vertices": verts_n, "names": names_n}


def object_properties(payload):
    """u32 count, затем пары key/value CStr; возвращает ключи и остаток."""
    pos = 0
    n, pos = u32(payload, pos)
    keys = []
    ok = n < 4096
    if not ok:
        return None
    try:
        for _ in range(n):
            k, pos = cstr(payload, pos)
            v, pos = cstr(payload, pos)
            keys.append(k.decode("cp1251", "replace"))
    except ValueError:
        return None
    return keys, len(payload) - pos


def full_pass(path, label):
    buf = path.read_bytes()
    (major, minor), pos = header(buf, label)
    stats = defaultdict(lambda: {"n": 0, "kinds": Counter(), "sizes": Counter(),
                                 "counts": Counter()})
    for _ in range(1):  # root_count проверен выше
        pos = walk(buf, pos, "", 0, stats, 256)
    trailing = len(buf) - pos
    print(f"  walk ended at {pos}, trailing={trailing} B (должно быть 0)")
    assert trailing == 0, f"{label}: хвост {trailing}"
    return (major, minor), stats


def schema_signature(stats):
    sig = {}
    for key, st in stats.items():
        sig[key] = (st["n"], tuple(sorted(st["kinds"].items())),
                    (min(st["sizes"]), max(st["sizes"])),
                    tuple(sorted(st["counts"].items()))[:3])
    return sig


def main():
    print("=== 1. Заголовки всех стоковых карт ===")
    versions = {}
    for mllev in sorted(MAPS.glob("*.mllev")):
        buf = mllev.read_bytes()[:12]
        major, minor = struct.unpack_from("<II", buf, 0)
        versions.setdefault((major, minor), []).append(mllev.name)
    for ver, names in sorted(versions.items()):
        print(f"  {ver[0]}.{ver[1]}: {len(names)} карт: {', '.join(sorted(names))}")

    print("\n=== 1b. Структура root/* и root/general/* по всем картам ===")
    for mllev in sorted(MAPS.glob("*.mllev")):
        buf = mllev.read_bytes()
        root_kids, general_kids = [], []

        def top(pos, parent):
            name_b, pos = cstr(buf, pos)
            name = name_b.decode("cp1251", "replace")
            path_s = f"{parent}/{name}" if parent else name
            kind, pos = u32(buf, pos)
            size, pos = u32(buf, pos)
            pos += size
            count, pos = u32(buf, pos)
            if path_s == "root":
                pass
            kids = []
            for _ in range(count):
                kid_b, _ = cstr(buf, pos)
                kids.append(kid_b.decode("cp1251", "replace"))
                pos = top(pos, path_s)
            if path_s == "root":
                root_kids.extend(kids)
            if path_s == "root/general":
                general_kids.extend(kids)
            return pos

        top(12, "")
        print(f"  {mllev.name}: root=[{', '.join(root_kids)}]  "
              f"general=[{', '.join(general_kids)}]")

    print("\n=== 2. Полный проход: pd_5floor (1.0) vs academy (1.1) ===")
    (_, stats_a) = full_pass(A, "pd_5floor")
    (_, stats_b) = full_pass(B, "academy")
    sig_a, sig_b = schema_signature(stats_a), schema_signature(stats_b)

    only_a = sorted(set(sig_a) - set(sig_b))
    only_b = sorted(set(sig_b) - set(sig_a))
    print(f"\n  путей только в 1.0 ({len(only_a)}): {only_a[:10]}")
    print(f"  путей только в 1.1 ({len(only_b)}): {only_b[:10]}")
    common = set(sig_a) & set(sig_b)
    shifted = [k for k in sorted(common) if sig_a[k] != sig_b[k]]
    print(f"  общих путей: {len(common)}; с отличающейся сигнатурой: {len(shifted)}")
    for key in shifted[:12]:
        print(f"    {key}\n      1.0: {sig_a[key]}\n      1.1: {sig_b[key]}")

    print("\n=== 2b. Секции верхних уровней (root/*, root/general/*) ===")
    for label, stats in (("1.0", stats_a), ("1.1", stats_b)):
        top = sorted(k for k in stats if k.count("/") <= 2)
        print(f"  [{label}] {len(top)} путей верхних уровней:")
        for key in top:
            print(f"    {key}  x{stats[key]['n']}")

    print("\n=== 3. Свойства объектов (ключи) ===")
    ka, kb = Counter(), Counter()
    for buf_label, stats, into in (("1.0", stats_a, ka), ("1.1", stats_b, kb)):
        path = A if buf_label == "1.0" else B
        buf = path.read_bytes()
        # повторный проход, но со сбором свойств объектов
        props = defaultdict(list)

        def walk2(pos, parent):
            name, pos = cstr(buf, pos)
            path_s = f"{parent}/{name.decode('cp1251', 'replace')}" if parent else name.decode("cp1251", "replace")
            kind, pos = u32(buf, pos)
            size, pos = u32(buf, pos)
            payload = buf[pos:pos + size]
            pos += size
            count, pos = u32(buf, pos)
            norm = norm_path(path_s)
            if (norm.startswith("root/general/floors/") and "/object/" in norm
                    and kind == 0 and count == 0):
                got = object_properties(payload)
                if got:
                    keys, rem = got
                    into.update(keys)
                    props["remainders"].append(rem)
            for _ in range(count):
                pos = walk2(pos, path_s)
            return pos

        (major, _), pos = header(buf, f"  [{buf_label}] re-pass")
        walk2(pos, "")
    print(f"  1.0 ключи: {len(ka)} уникальных, {sum(ka.values())} всего")
    print(f"  1.1 ключи: {len(kb)} уникальных, {sum(kb.values())} всего")
    print(f"  только в 1.1: {sorted(set(kb) - set(ka))}")
    print(f"  только в 1.0: {sorted(set(ka) - set(kb))}")

    print("\n=== 4. Внутренний формат basis ===")
    for label, path in (("1.0", A), ("1.1", B)):
        buf = path.read_bytes()

        def find_basis(pos, parent):
            name, pos = cstr(buf, pos)
            path_s = f"{parent}/{name.decode('cp1251', 'replace')}" if parent else name.decode("cp1251", "replace")
            kind, pos = u32(buf, pos)
            size, pos = u32(buf, pos)
            payload = buf[pos:pos + size]
            pos += size
            count, pos = u32(buf, pos)
            if path_s == "root/general/basis/dat":
                basis_payload(payload, label)
            for _ in range(count):
                pos = find_basis(pos, path_s)
            return pos

        header(buf, f"  [{label}]")
        find_basis(12, "")
    return 0


if __name__ == "__main__":
    sys.exit(main())
