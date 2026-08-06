#!/usr/bin/env python3
"""Золотые таблицы ПЛОЩАДНОГО ВЗРЫВА: два куска `sub_430BD0`, исполненные из бинаря.

    .venv-emu/bin/python tools/gen_gold_explosion.py

`sub_430BD0` — ядро `ParadiseExpMan` (см. заметку `recon_query.py func sub_430BD0`). Целиком
она неисполнима: ходит по живым спискам сцены, аллокаторам STL и красно-чёрному дереву. Но
вся её АРИФМЕТИКА лежит двумя сплошными кусками без вызовов, и они исполняются как есть.

# Кусок 1 — дистанция от точки взрыва до AABB объекта, `0x430DE7..0x430E90`

На входе `ebx` — блок параметров взрыва (точка в `+0/+4/+8`, радиус в `+0x18`), `esi` —
объект (AABB: минимум в `+0x91C/+0x920/+0x924`, максимум в `+0x928/+0x92C/+0x930`).
Считается покоординатный зазор до коробки и его длина через `sqrtps`; результат — `xmm1`.

⚠️ Кусок ЗАВИСИТ от `xmm4 == 0`: инструкция `xorps xmm4, xmm4` стоит выше по функции
(`0x430D72`), за границей исполняемого отрезка, и `movaps xmm2, xmm4` на `0x430E14`
пользуется ею как константой нуля. Поэтому здесь регистр обнуляется руками.

# Кусок 2 — затухание по дистанции, `0x430E96..0x430EBA`

На входе `xmm1` — дистанция из куска 1. Читает константу по `0x68210C` (в образе `1.0`) и
даёт `1.0` при `dist <= 1.0`, иначе `1.0 / dist**3`. Обратный КУБ, не квадрат.

Гейт радиуса между кусками (`comiss xmm1, [ebx+0x18]; ja`) в таблицы не входит: это одно
сравнение `dist <= radius`, читаемое глазом.
"""

from __future__ import annotations

import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from emu_oracle import SCRATCH_BASE, Emulator  # noqa: E402

GOLD_DIR = Path(__file__).resolve().parent.parent / "crates/kdgame/oracle/gold"

#: Блок параметров взрыва: `+0/+4/+8` — точка, `+0x18` — радиус.
PARAMS = SCRATCH_BASE
#: Поддельный объект сцены; нужны только два угла AABB далеко в его хвосте.
OBJECT = SCRATCH_BASE + 0x1000

AABB_MIN = (0x91C, 0x920, 0x924)
AABB_MAX = (0x928, 0x92C, 0x930)

DISTANCE_START, DISTANCE_STOP = 0x430DE7, 0x430E90
FALLOFF_START, FALLOFF_STOP = 0x430E96, 0x430EBA

#: Затухание по ТЕЛАМ живёт в другой функции и считается по другой формуле, чем по объектам:
#: `sub_401760` — тот самый цикл по сущностям, который и доставляет урон живым (зовёт слот 1
#: стратегии `DSBridge`). Радиус берётся из того же блока (`+0x18`), дистанция приходит на
#: стеке в `[ebp-0x44]`.
BODY_FALLOFF_START, BODY_FALLOFF_STOP = 0x4018A6, 0x4018E9
#: Смещение локальной с дистанцией в кадре `sub_401760`.
BODY_DISTANCE_LOCAL = 0x44


def _f32(value: float) -> float:
    return struct.unpack("<f", struct.pack("<f", value))[0]


def _hex32(value: float) -> str:
    #: Без префикса `0x` — так же, как в прочих золотых таблицах: их читает один и тот же
    #: `f32_from_hex` в `tests/oracle_m6_math.rs`, а он парсит голый шестнадцатеричный узор.
    return f"{struct.unpack('<I', struct.pack('<f', value))[0]:08x}"


class ExplosionOracle:
    def __init__(self) -> None:
        self.emu = Emulator()

    def distance(
        self,
        point: tuple[float, float, float],
        low: tuple[float, float, float],
        high: tuple[float, float, float],
    ) -> float:
        for index, value in enumerate(point):
            self.emu.set_f32(PARAMS + 4 * index, value)
        for offset, value in zip(AABB_MIN, low):
            self.emu.set_f32(OBJECT + offset, value)
        for offset, value in zip(AABB_MAX, high):
            self.emu.set_f32(OBJECT + offset, value)
        self.emu.zero_xmm("xmm4")
        return self.emu.run(
            DISTANCE_START,
            DISTANCE_STOP,
            regs={"ebx": PARAMS, "esi": OBJECT},
            ret="xmm1_f32",
        )

    def falloff(self, distance: float) -> float:
        self.emu.set_xmm_f32(distance, "xmm1")
        return self.emu.run(FALLOFF_START, FALLOFF_STOP, ret="xmm1_f32")

    def body_falloff(self, distance: float, radius: float) -> float:
        self.emu.set_f32(PARAMS + 0x18, radius)
        self.emu.set_f32(Emulator.local_of_given_frame(BODY_DISTANCE_LOCAL), distance)
        return self.emu.run(
            BODY_FALLOFF_START,
            BODY_FALLOFF_STOP,
            regs={"esi": PARAMS},
            ret="xmm1_f32",
        )


#: Коробка нарочно несимметричная и не в начале координат: симметричная спрятала бы путаницу
#: осей и минимума с максимумом.
BOX_LOW = (-1.5, 2.0, 0.25)
BOX_HIGH = (0.5, 6.0, 2.25)

#: Точки берутся по всем режимам покоординатного зазора: левее минимума, ВНУТРИ отрезка
#: (зазор ровно 0), правее максимума и точно на обеих границах.
AXIS_SAMPLES = {
    0: (-4.0, -1.5, -1.0, -0.5, 0.5, 1.0, 3.0),
    1: (0.0, 2.0, 3.0, 6.0, 9.5),
    2: (-2.0, 0.25, 1.0, 2.25, 5.0),
}

#: Радиусы взрыва: сетка обязана дать и плато шире дистанции, и плато уже неё. Числа взяты из
#: замера данных — `damage_radius` в `ammunition.txt` это `0.1` у 35 строк из 61, остальные от
#: `1.0` до `20`.
BODY_RADIUS_GRID = (0.1, 1.0, 3.0, 6.0, 9.0, 20.0)

DISTANCE_GRID = (
    0.0, 0.25, 0.5, 0.75, 0.999, 1.0, 1.0001, 1.25, 1.5, 2.0, 2.5,
    3.0, 4.0, 5.0, 6.5, 8.0, 9.0, 12.0, 20.0, 50.0,
)


def main() -> int:
    GOLD_DIR.mkdir(parents=True, exist_ok=True)
    oracle = ExplosionOracle()

    rows: list[tuple[str, ...]] = []
    for x in AXIS_SAMPLES[0]:
        for y in AXIS_SAMPLES[1]:
            for z in AXIS_SAMPLES[2]:
                point = (_f32(x), _f32(y), _f32(z))
                value = oracle.distance(point, BOX_LOW, BOX_HIGH)
                rows.append(
                    (
                        _hex32(point[0]),
                        _hex32(point[1]),
                        _hex32(point[2]),
                        _hex32(value),
                    )
                )

    path = GOLD_DIR / "explosion_distance.tsv"
    with path.open("w", encoding="utf-8") as handle:
        handle.write(
            "# Снято ИСПОЛНЕНИЕМ куска sub_430BD0 из kdgame.exe "
            "(0x430DE7..0x430E90, tools/gen_gold_explosion.py).\n"
            "# Дистанция от точки взрыва до AABB объекта: покоординатный зазор до коробки,\n"
            "# затем его длина. Внутри коробки по оси зазор равен нулю.\n"
            f"# Коробка: минимум {BOX_LOW}, максимум {BOX_HIGH}.\n"
            "# Значения f32 записаны шестнадцатеричным битовым узором.\n"
        )
        handle.write("\t".join(("point_x", "point_y", "point_z", "distance")) + "\n")
        for row in rows:
            handle.write("\t".join(row) + "\n")
    print(f"{path.name}: {len(rows)} строк")

    falloff_rows: list[tuple[str, str]] = []
    for distance in DISTANCE_GRID:
        value = oracle.falloff(_f32(distance))
        falloff_rows.append((_hex32(distance), _hex32(value)))

    path = GOLD_DIR / "explosion_falloff.tsv"
    with path.open("w", encoding="utf-8") as handle:
        handle.write(
            "# Снято ИСПОЛНЕНИЕМ куска sub_430BD0 из kdgame.exe "
            "(0x430E96..0x430EBA, tools/gen_gold_explosion.py).\n"
            "# Затухание урона взрыва по дистанции. Константа сравнения и числителя лежит\n"
            "# по 0x68210C и равна 1.0 (прочитана из образа): при dist <= 1.0 множитель 1.0,\n"
            "# иначе 1.0 / dist**3 -- обратный КУБ.\n"
            "# Значения f32 записаны шестнадцатеричным битовым узором.\n"
        )
        handle.write("\t".join(("distance", "falloff")) + "\n")
        for row in falloff_rows:
            handle.write("\t".join(row) + "\n")
    print(f"{path.name}: {len(falloff_rows)} строк")

    body_rows: list[tuple[str, str, str]] = []
    for radius in BODY_RADIUS_GRID:
        for distance in DISTANCE_GRID:
            value = oracle.body_falloff(_f32(distance), _f32(radius))
            body_rows.append((_hex32(radius), _hex32(distance), _hex32(value)))

    path = GOLD_DIR / "explosion_body_falloff.tsv"
    with path.open("w", encoding="utf-8") as handle:
        handle.write(
            "# Снято ИСПОЛНЕНИЕМ куска sub_401760 из kdgame.exe "
            "(0x4018A6..0x4018E9, tools/gen_gold_explosion.py).\n"
            "# Затухание урона взрыва по ТЕЛУ. Формула ДРУГАЯ, чем по объектам:\n"
            "#   плато 1.0, пока dist < radius/3 (константа 1/3 лежит по 0x682108),\n"
            "#   дальше 1.0 / (dist - radius/3 + 1)**3.\n"
            "# То есть плато зависит от радиуса взрыва, а не равно единице.\n"
            "# Значения f32 записаны шестнадцатеричным битовым узором.\n"
        )
        handle.write("\t".join(("radius", "distance", "falloff")) + "\n")
        for row in body_rows:
            handle.write("\t".join(row) + "\n")
    print(f"{path.name}: {len(body_rows)} строк")
    return 0


if __name__ == "__main__":
    sys.exit(main())
