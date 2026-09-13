#!/usr/bin/env python3
"""Статическая ведомость повторного аудита; НЕ игровой oracle.

Использует лишь прочитанные в этом аудите пути, таблицы ресурсов и байты PE.
Запуск из корня репозитория; stdout — JSON. Ничего в установке игры не меняет.
"""
import csv
import hashlib
import json
import os
from pathlib import Path
import re
import struct
import zipfile

ROOT = Path(__file__).resolve().parents[3]
GAME = Path(os.environ.get("KDR_GAME_DIR", "/Volumes/T7/Games/ParadiseCrackedRemaster"))
RECON = Path.home() / ".cache/kdr-recon/kdgame"
MANIFEST = ROOT / "docs/audit/2026-09-12-top-down-evidence.json"


def digest(data):
    return hashlib.sha256(data).hexdigest()


def main():
    previous = json.loads(MANIFEST.read_text())
    result = {"schema": 1, "kind": "static-evidence-not-runtime-oracle",
              "audited_commit": "14c905b2169781d96f74600ebe525d11464d0489",
              "game_root": str(GAME)}
    result["source_fingerprints"] = [
        {"path": p, "sha256": digest(Path(p).read_bytes())}
        for p in sorted(set(previous["source_paths"]))
    ]
    result["source_paths"] = previous["source_paths"]
    import pefile
    pe = pefile.PE(str(RECON / "bin/kdgame.exe"))
    result["original_exe_sha256"] = digest((RECON / "bin/kdgame.exe").read_bytes())
    checks = {
        "quit_question_call": (0x479A59, "e8620f0000"),
        "quit_answer_test": (0x479A8A, "85f6"),
        "quit_flag_only_after_answer": (0x479A93, "c6400c01"),
        "film_space": (0x46C2CC, "803dc1dc700000"),
        "film_escape": (0x46C2D5, "803d89dc700000"),
        "journal_up_field": (0x46EE79, "894674"),
        "journal_down_field": (0x46EEBB, "894678"),
        "journal_left_field": (0x46EEFD, "89467c"),
        "journal_right_field": (0x46EF47, "898680000000"),
        "journal_index_origin": (0x47151C, "8d4774"),
        "journal_pass_index": (0x47154C, "56"),
        "journal_repeat_tab_news": (0x471991, "6a04"),
        "faction_pair_notify": (0x577E36, "e805faffff"),
        "faction_entity_notify": (0x577E51, "e8cafbffff"),
        "faction_manager_event9": (0x577E5D, "6a09"),
        "faction_manager_dispatch": (0x577E63, "e8f877f9ff"),
        "new_game_persistent_reset_slot": (0x5CAC98, "ff5018"),
        "task_predicate_compare": (0x62D846, "3b4114"),
        "task_predicate_equal": (0x62D849, "0f94c0"),
        "task_predicate_notify": (0x62D866, "e845bdffff"),
        "debris_x_sign_rng": (0x4EECB8, "e8e3be0000"),
        "debris_y_sign_rng": (0x4EED02, "e899be0000"),
        "debris_initial_angle_two_pi": (0x4EEE45, "c70424db0fc940"),
        "debris_scale_factor_read": (0x4EEF04, "f30f104620"),
        "debris_scale_rng": (0x4EEF0F, "e8ecbb0000"),
        "die_flag_kill": (0x621E2D, "6a01"),
        "die_flag_shoot": (0x621E2F, "6a00"),
        "kill_flag_kill": (0x6226C4, "6a01"),
        "kill_flag_shoot": (0x6226C6, "6a01"),
        "shoot_flag_kill": (0x623B04, "6a00"),
        "shoot_flag_shoot": (0x623B06, "6a01"),
        "task_dead_tests_mode_flag": (0x627CDB, "807e1c00"),
        "task_dead_banks_completion": (0x627CFE, "c7461001000000"),
        "task_kill_banks_failure": (0x627D29, "c7461002000000"),
        "task_kill_banks_completion": (0x627D66, "c7461001000000"),
        "spawn_created_event3": (0x54BF70, "6a03"),
        "spawn_created_flag0": (0x54BF7D, "c645fc00"),
        "human_destructor_manager8": (0x512D23, "6a08"),
        "human_destructor_dispatch": (0x512D29, "e832c9ffff"),
    }
    result["pe_checks"] = []
    for name, (va, expected) in checks.items():
        actual = pe.get_data(va - pe.OPTIONAL_HEADER.ImageBase, len(bytes.fromhex(expected))).hex()
        assert actual == expected, (name, hex(va), actual, expected)
        result["pe_checks"].append({"name": name, "va": hex(va), "bytes": actual})
    result["resources"] = []
    for pack, logical in [("kdr_pictures", "pictures/interface/gamescreen/monitor.tga"),
                          ("datavz", "pictures/interface/gamescreen/monitor.tga"),
                          ("kdr_scripts", "scripts/interface/personmonitor.txt")]:
        with zipfile.ZipFile(GAME / "Data" / (pack + ".pak")) as archive:
            name = next(n for n in archive.namelist() if n.lower() == logical)
            data = archive.read(name, pwd=b"[removed]*******************")
        unpacked = GAME / "Data_unpacked" / pack / name
        assert data == unpacked.read_bytes(), unpacked
        entry = {"pack": pack, "logical": logical, "path": str(unpacked),
                 "sha256": digest(data), "archive_equals_unpacked": True}
        if logical.endswith(".tga"):
            entry["dimensions"] = list(struct.unpack_from("<HH", data, 12))
        result["resources"].append(entry)
    result["films"] = [
        {"name": name, "files": {ext: {"exists": (p := GAME / "Video" / (name + ext)).is_file(),
                                         "size": p.stat().st_size if p.is_file() else None}
                                  for ext in (".bik", ".h264", ".fps", ".ogg")}}
        for name in ("pub_logo", "mist_logo", "intro", "episode1", "episode2", "episode3", "episode4", "add_final")
    ]
    # This describes ONLY the common ParticleSystem dispatch, not halo/debris implementations.
    source = (ROOT / "crates/kdgame/src/level/particles.rs").read_text()
    predicate = source[source.index("pub fn implements_class"):source.index("pub fn from_def")]
    supported = set(re.findall(r'"(\w+)"', predicate))
    source = (ROOT / "crates/kdgame/src/level/effects.rs").read_text()
    mapping = dict((name, int(i)) for name, i in re.findall(r'"(\w+)"\s*=>\s*(\d+)', source[source.index("pub fn preset_id"):source.index("pub fn playable")]))
    table = GAME / "Data_unpacked/kdr_scripts/Scripts/Effects/3DEffects.txt"
    systems, name, ignored = {}, "", []
    for line, row in enumerate(csv.reader(table.read_text(encoding="cp1251").splitlines(), delimiter="\t"), 1):
        if line == 1 or not row:
            continue
        if row[0].strip():
            name = row[0].strip()
        if len(row) > 3 and row[3].strip():
            cls = row[3].strip()
            if cls not in mapping:
                ignored.append({"line": line, "text": cls})
                continue
            systems.setdefault(name, []).append({"line": line, "class": cls, "id": mapping[cls],
                "common_particle_factory": cls in supported})
    result["effect_table"] = {"path": str(table), "sha256": digest(table.read_bytes()),
        "scope": "class support only; route allowlists and specialized halo/glass/debris are separate",
        "supported_classes": sorted(supported), "systems": systems, "ignored_non_class_cells": ignored}
    # Strip comments without losing line numbers; not an alternate ACT parser or graph oracle.
    result["task_condition_data_sites"] = []
    result["scripted_death_data_sites"] = []
    acts = GAME / "Data_unpacked/kdr_scripts/Scripts/acts"
    for path in sorted(acts.glob("*.act")):
        raw = path.read_text(encoding="cp1251")
        clean = re.sub(r"/\*.*?\*/", lambda m: "\n" * m[0].count("\n"), raw, flags=re.S)
        clean = re.sub(r"//[^\n]*", "", clean)
        for line, text in enumerate(clean.splitlines(), 1):
            if "eliminate(" in text or re.search(r"task\s*:\s*kill\(", text):
                result["task_condition_data_sites"].append({"path": str(path), "line": line,
                    "source_sha256": digest(path.read_bytes()), "text": text.strip()})
            if re.search(r"\b(?:kill\([^,\n]+,|die\(|print\()", text):
                result["scripted_death_data_sites"].append({"path": str(path), "line": line,
                    "source_sha256": digest(path.read_bytes()), "text": text.strip()})
    result["probe_run"] = previous.get("probe_run", {})
    result["additional_probe_runs"] = previous.get("additional_probe_runs", [])
    print(json.dumps(result, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
