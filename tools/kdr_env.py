#!/usr/bin/env python3
"""Пути к данным игр для скриптов: те же переменные, что у тестов (`crates/test_paths`).

Зашитых путей машины разработчика в репозитории нет. Значение берётся:
1. из окружения процесса;
2. иначе из секции `[env]` ближайшего `.cargo/config.toml` выше репозитория (у владельца —
   родительский каталог репозитория; тот же файл, что видит `cargo test`).

Основная установка: KDR_GAME_DIR, если задан явно, иначе KDR_REMASTER_DIR (KDR_GAME_DIR в
[env] не кладут: cargo подставил бы его и в `cargo run` игры, перебив выбор в окне настроек).
Остальные: KDR_REMASTER205_DIR, KDR_REMASTER21_DIR,
KDR_STOCK_DIR («Власть Закона» 1.64), KDR_PC18_DIR (КДР 1.8.0), KDR_PC_ORIGINAL_DIR (КДР 2002),
KDR_RECON_DIR (корпус kdr-recon).
Подробно — docs/DEVELOPMENT.md.

Из Python:   from kdr_env import env_dir; game = env_dir("KDR_GAME_DIR")
Из shell:    GAME="$(python3 "$REPO/tools/kdr_env.py" KDR_GAME_DIR)" || exit 1
"""
import os
import re
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent

GAME_DIR = "KDR_GAME_DIR"
REMASTER_DIR = "KDR_REMASTER_DIR"
REMASTER205_DIR = "KDR_REMASTER205_DIR"
REMASTER21_DIR = "KDR_REMASTER21_DIR"
STOCK_DIR = "KDR_STOCK_DIR"
PC18_DIR = "KDR_PC18_DIR"
PC_ORIGINAL_DIR = "KDR_PC_ORIGINAL_DIR"
RECON_DIR = "KDR_RECON_DIR"

_LINE = re.compile(r'^\s*([A-Za-z_][A-Za-z0-9_]*)\s*=\s*(?:\{[^}]*?value\s*=\s*)?"([^"]*)"')


def _cargo_config_env() -> dict:
    """`[env]` всех `.cargo/config.toml` от репозитория вверх; ближний к репозиторию главнее."""
    found: dict = {}
    for directory in [REPO, *REPO.parents]:
        config = directory / ".cargo" / "config.toml"
        if not config.is_file():
            continue
        section = None
        for raw in config.read_text(encoding="utf-8").splitlines():
            line = raw.strip()
            if not line or line.startswith("#"):
                continue
            if line.startswith("["):
                section = line.strip("[] ")
                continue
            if section != "env":
                continue
            match = _LINE.match(raw)
            if match and match.group(1) not in found:
                found[match.group(1)] = match.group(2)
    return found


def _one(name: str):
    value = os.environ.get(name)
    if value:
        return value
    return _cargo_config_env().get(name) or None


def env_value(name: str):
    """Значение переменной (окружение, затем `.cargo/config.toml`) или None. Для KDR_GAME_DIR —
    он сам, иначе KDR_REMASTER_DIR."""
    if name == GAME_DIR:
        return _one(GAME_DIR) or _one(REMASTER_DIR)
    return _one(name)


def env_dir(name: str, required: bool = True):
    """Каталог из переменной `name`. Нет переменной или каталога: `required` — выход с понятной
    ошибкой, иначе None."""
    value = env_value(name)
    if value and Path(value).is_dir():
        return Path(value)
    if not required:
        return None
    if value:
        sys.exit(f"{name}={value}: каталога нет")
    if name == GAME_DIR:
        name = f"{GAME_DIR} (или {REMASTER_DIR})"
    sys.exit(
        f"переменная {name} не задана: задайте её в окружении или в .cargo/config.toml "
        f"секцией [env] вне репозитория (см. docs/DEVELOPMENT.md)"
    )


def recon_root() -> str:
    """Корень корпуса декомпиляции (`KDR_RECON_DIR`); нет — выход с понятной ошибкой."""
    return str(env_dir(RECON_DIR))


def main() -> None:
    if len(sys.argv) != 2:
        sys.exit("использование: kdr_env.py <ПЕРЕМЕННАЯ>  (печатает каталог)")
    print(env_dir(sys.argv[1]))


if __name__ == "__main__":
    main()
