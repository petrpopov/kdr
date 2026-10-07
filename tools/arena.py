#!/usr/bin/env python3
"""Полигон: дуэли стрелок -> цель по всем атакующим роботам и технике (слой `arena`).

    python3 tools/arena.py                 # вся матрица, 20 выстрелов в серии
    python3 tools/arena.py --filter spider # только стрелки с подстрокой в sys_name
    python3 tools/arena.py --reps 50 --level police_dept

Отчёт: target/arena/report.html, report.md, cases.json.
"""
import argparse, os, subprocess, sys

def main():
    p = argparse.ArgumentParser()
    p.add_argument("--filter", default="")
    p.add_argument("--reps", type=int, default=20)
    p.add_argument("--level", default="")
    a = p.parse_args()
    env = dict(os.environ)
    env["ARENA_FILTER"] = a.filter
    env["ARENA_REPS"] = str(a.reps)
    if a.level:
        env["ARENA_LEVEL"] = a.level
    cmd = ["cargo", "test", "-p", "kdgame", "--features", "arena", "--test", "arena",
           "robots", "--", "--ignored", "--nocapture"]
    proc = subprocess.run(cmd, env=env, stderr=subprocess.PIPE, text=True)
    for line in proc.stderr.splitlines():
        if line.startswith("arena:") or "panicked" in line:
            print(line)
    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    print("отчёт:", os.path.join(root, "target", "arena", "report.html"))
    sys.exit(proc.returncode)

if __name__ == "__main__":
    main()
