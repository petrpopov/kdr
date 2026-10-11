#!/usr/bin/env python3
"""Клиент отладочного порта игры (`-debugport N`, crates/kdgame/src/core/debug_port.rs).

Запуск игры:
    KDR_GAME_DIR=... cargo run -p kdr-game --bin kdrport --release -- -windowed -debugport 7777

Клиент:
    python3 tools/kdr_debug.py ai                # одна команда
    python3 tools/kdr_debug.py --port 7777 body 29
    python3 tools/kdr_debug.py                   # интерактивно; help — список команд

Протокол: строка команды -> текст ответа, конец ответа — строка «.».
"""

import argparse
import socket
import sys


def read_reply(stream):
    lines = []
    for raw in stream:
        line = raw.rstrip("\n")
        if line == ".":
            return "\n".join(lines)
        lines.append(line)
    raise ConnectionError("игра закрыла соединение")


def main():
    parser = argparse.ArgumentParser(description="клиент отладочного порта KDR")
    parser.add_argument("--port", type=int, default=7777)
    parser.add_argument("--host", default="127.0.0.1")
    parser.add_argument("command", nargs="*", help="команда; без неё — интерактивный режим")
    args = parser.parse_args()

    try:
        sock = socket.create_connection((args.host, args.port), timeout=10)
    except OSError as error:
        sys.exit(f"нет связи с {args.host}:{args.port}: {error} (игра запущена с -debugport?)")
    stream = sock.makefile("r", encoding="utf-8", newline="\n")

    def ask(line):
        sock.sendall((line + "\n").encode("utf-8"))
        return read_reply(stream)

    if args.command:
        print(ask(" ".join(args.command)))
        return

    print(f"kdr debugport {args.host}:{args.port} — help, quit")
    while True:
        try:
            line = input("kdr> ").strip()
        except (EOFError, KeyboardInterrupt):
            print()
            return
        if not line:
            continue
        if line in ("quit", "exit", "q"):
            return
        print(ask(line))


if __name__ == "__main__":
    main()
