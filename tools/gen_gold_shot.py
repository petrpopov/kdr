#!/usr/bin/env python3
"""Золотая таблица точности СТРЕЛЬБЫ: `sub_527930`, исполненная целиком.

Самая рискованная арифметика M6: формула из полутора сотен инструкций, и один комментарий
разработчиков к ней уже оказался ложным (`super::accuracy`'s module doc). Здесь она не читается,
а ИСПОЛНЯЕТСЯ — см. `crates/kdgame/oracle/EMULATOR-ORACLE.md`.

    .venv-emu/bin/python tools/gen_gold_shot.py

# Почему заглушек так много

`sub_527930(shooter, weapon, aim)` ходит по живым объектам: берёт позиции, характеристики бойца и
колонки оружия через двадцать вызовов. Все они заглушены — каждая заглушка отдаёт ровно одно
число, которое вызывающий задаёт сам. Заглушено ТОЛЬКО получение данных; вся арифметика между
вызовами исполняется как есть, включая `tanf` и `powf` (они настоящие импорты MSVCR110, которых в
образе нет, поэтому считаются в Python).

⚠️ Значит наше суждение сохраняется ровно в одном месте: «этот геттер возвращает вот эту
величину». Соответствие снято дизассемблером и записано ниже у каждой заглушки.
"""

from __future__ import annotations

import math
import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from emu_oracle import SCRATCH_BASE, Emulator  # noqa: E402

GOLD_DIR = Path(__file__).resolve().parent.parent / "crates/kdgame/oracle/gold"

FUNCTION_START = 0x527930
#: Функция выходит через четыре разных `ret`; ловушка возврата приводит все на этот адрес.
FUNCTION_STOP = 0x527CB6

# -- глобалы unit_inv.txt, опознанные по инструкциям, которые их читают ------------------
ACF = 0x703ECC  # accuracy_common_factor -- множитель всей скобки  (0x527BD1)
ADF = 0x703EC8  # accuracy_distance_factor -- масштаб дистанции    (0x527B4F)
AUF = 0x703ED0  # accuracy_unit_factor -- множитель меткости бойца (0x527B84)
AAF = 0x703ED4  # accuracy_ammo_factor -- множитель затухания      (0x527BAD)
ADP = 0x703ED8  # accuracy_distance_power -- показатель степени    (0x527B68 -> powf)
AWV = 0x703EDC  # accuracy_weapon_value                            (0x527BB8)
AWF = 0x703EE0  # accuracy_weapon_factor -- делитель меткости ствола (0x527B9D)
SIT = 0x703EE4  # accuracy_sit_factor                              (0x527BE9)
SNAP = 0x703EE8  # snapshot_accuracy_factor                        (0x527C20)
AUTO = 0x703EEC  # autoshot_accuracy_factor                        (0x527C16)
MIN_SCATTER = 0x703F40  # (0x527939)
MAX_SCATTER = 0x703F44  # (0x52795E)

SHIPPED = {
    ACF: 1.0,
    ADF: 1.0,
    AUF: 1.2,
    AAF: 1.0,
    ADP: 1.1,
    AWV: 1.01,
    AWF: 100.0,
    SIT: 0.25,
    SNAP: 2.0,
    AUTO: 2.5,
    MIN_SCATTER: 0.3,
    MAX_SCATTER: 0.6,
}

# -- поддельные объекты -----------------------------------------------------------------
FAKE_INFO = SCRATCH_BASE + 0x100  # то, что отдаёт sub_5164E0
FAKE_OBJECT = SCRATCH_BASE + 0x400  # то, что отдаёт sub_538050 / sub_516680
SHOOTER_POS = SCRATCH_BASE + 0x600  # три float, куда пишет заглушка sub_546990
AIM_POS = SCRATCH_BASE + 0x700  # три float, третий аргумент функции

#: Поля, которые функция читает у `sub_5164E0` НАПРЯМУЮ, минуя геттеры.
INFO_CONE_ANGLE = FAKE_INFO + 0x98  # градусы; 0x527985, дальше tanf(угол * pi/180)
INFO_STANCE = FAKE_INFO + 0x30  # == 1 значит сидя; 0x527BE3


def _f32(value: float) -> float:
    return struct.unpack("<f", struct.pack("<f", value))[0]


def _hex32(value: float) -> str:
    return f"{struct.unpack('<I', struct.pack('<f', value))[0]:08x}"


class ShotOracle:
    """Один настроенный прогон `sub_527930`."""

    def __init__(self) -> None:
        self.emu = Emulator()
        for address, value in SHIPPED.items():
            self.emu.set_f32(address, value)
        # Значения, которые отдают заглушки-геттеры; вызывающий меняет их между прогонами.
        self.unit_accuracy = 0
        self.weapon_accuracy = 0
        self.falloff = 0
        self.fire_mode = 0
        self._install()

    # -- заглушки ----------------------------------------------------------------------
    #
    # Каждая подменяет ОДИН вызов по адресу его `call` и возвращает адрес следующей
    # инструкции. Соответствие «геттер -> величина» снято дизассемблером: см. комментарий.

    def _install(self) -> None:
        emu = self.emu

        def getter(next_ip: int, produce):
            def handler(inner: Emulator) -> int:
                inner.set_reg("eax", produce())
                return next_ip

            return handler

        # sub_5164E0(object) -> info. Восемь площадок, все отдают один и тот же поддельный
        # info: функция читает у него только +0x98 и +0x30, остальное уходит в заглушенные
        # геттеры.
        for call_site, next_ip in (
            (0x527980, 0x527985),
            (0x5279B0, 0x5279B5),
            (0x527A16, 0x527A1B),
            (0x527AA4, 0x527AA9),
            (0x527ACF, 0x527AD4),
            (0x527AE4, 0x527AE9),
            (0x527B1C, 0x527B21),
            (0x527B5C, 0x527B61),
            (0x527BDE, 0x527BE3),
        ):
            emu.stub(call_site, getter(next_ip, lambda: FAKE_INFO))

        # sub_538050(object) -> storage, sub_516680(storage) -> pool. Ни одно поле у них не
        # читается напрямую -- только через заглушенные геттеры.
        for call_site, next_ip in (
            (0x527ADD, 0x527AE2),
            (0x527AF2, 0x527AF7),
            (0x527B15, 0x527B1A),
            (0x527AFB, 0x527B00),
        ):
            emu.stub(call_site, getter(next_ip, lambda: FAKE_OBJECT))

        # sub_546990(info, out) -> out: позиция СТРЕЛКА, три float. Заглушка пишет их и
        # возвращает указатель, как сделала бы настоящая.
        def position(next_ip: int):
            def handler(inner: Emulator) -> int:
                out = inner.read_stack()  # `push eax` уже случился, `call` -- нет
                for index in range(3):
                    inner.set_f32(
                        out + 4 * index, inner.get_f32(SHOOTER_POS + 4 * index)
                    )
                inner.set_reg("eax", out)
                return next_ip

            return handler

        for call_site, next_ip in (
            (0x5279B7, 0x5279BC),
            (0x527A1D, 0x527A22),
            (0x527AAB, 0x527AB0),
        ):
            emu.stub(call_site, position(next_ip))

        # sub_537FB0(info): результат нигде не читается -- обе площадки просто пропускаем.
        for call_site, next_ip in ((0x527AD6, 0x527ADB), (0x527AEB, 0x527AF0)):
            emu.stub(call_site, getter(next_ip, lambda: 0))

        # sub_515D00(pool) -> МЕТКОСТЬ БОЙЦА: её результат идёт в [ebp-0x18] и там же
        # умножается на AUF (0x527B84).
        emu.stub(0x527B02, getter(0x527B07, lambda: self.unit_accuracy))

        # sub_537B50(info) -> ЗАТУХАНИЕ: результат идёт в [ebp-0xC] и умножается на AAF
        # (0x527BAD). Это закрывает UNRESOLVED порта «откуда берётся falloff».
        emu.stub(0x527B23, getter(0x527B28, lambda: self.falloff))

        # sub_537820(info) -> МЕТКОСТЬ ОРУЖИЯ: результат идёт в [ebp-4] и делится на AWF
        # (0x527B9D).
        emu.stub(0x527B63, getter(0x527B68, lambda: self.weapon_accuracy))

        # sub_516640(storage) -> РЕЖИМ ОГНЯ: 1 -> делить на snapshot, 2 -> на autoshot,
        # иначе не делить (0x527C10..0x527C28).
        emu.stub(0x527C05, getter(0x527C0A, lambda: self.fire_mode))

        # Импорты MSVCR110, которых в образе нет.
        def tanf(inner: Emulator) -> int:
            inner.set_xmm_f32(_f32(math.tan(inner.xmm_f32("xmm0"))))
            return 0x5279A2

        def powf(inner: Emulator) -> int:
            base = inner.xmm_f32("xmm0")
            exponent = inner.xmm_f32("xmm1")
            inner.set_xmm_f32(_f32(math.pow(base, exponent)))
            return 0x527B98

        emu.stub(0x52799D, tanf)
        emu.stub(0x527B93, powf)

    # -- прогон ------------------------------------------------------------------------

    def run(
        self,
        *,
        unit_accuracy: int,
        weapon_accuracy: int,
        falloff: int,
        distance: float,
        sitting: bool,
        fire_mode: int,
        cone_angle_degrees: float,
    ) -> int:
        self.unit_accuracy = unit_accuracy
        self.weapon_accuracy = weapon_accuracy
        self.falloff = falloff
        self.fire_mode = fire_mode

        self.emu.set_f32(INFO_CONE_ANGLE, cone_angle_degrees)
        self.emu.set_i32(INFO_STANCE, 1 if sitting else 0)
        # Стрелок в начале координат, цель -- по оси X на заданном расстоянии, чтобы
        # дистанция в формуле была ровно `distance`.
        for index, value in enumerate((0.0, 0.0, 0.0)):
            self.emu.set_f32(SHOOTER_POS + 4 * index, value)
        for index, value in enumerate((distance, 0.0, 0.0)):
            self.emu.set_f32(AIM_POS + 4 * index, value)

        return self.emu.run(
            start=FUNCTION_START,
            stop=FUNCTION_STOP,
            stack=[FAKE_OBJECT, FAKE_OBJECT, AIM_POS],
            ret="eax",
            own_prologue=True,
        )


GRID_UNIT = (0, 20, 40, 60, 80, 100)
GRID_WEAPON = (0, 30, 50, 70, 90, 100)
GRID_FALLOFF = (0, 1, 2, 5)
GRID_DISTANCE = (1.0, 2.0, 4.0, 6.0, 8.0, 12.0, 20.0, 35.0)
GRID_MODE = (0, 1, 2)


def main() -> int:
    GOLD_DIR.mkdir(parents=True, exist_ok=True)
    oracle = ShotOracle()
    rows: list[tuple[str, ...]] = []
    # Угол конуса берём ШИРОКИМ (45 градусов, tan = 1), чтобы радиус конуса `dist * tan(угол)`
    # на всех дистанциях сетки (от 1.0) превышал max_scatter = 0.6. Тогда не срабатывает ни
    # ранний выход «сразу 100», ни интерполяция между порогами, и меряется САМА формула.
    #
    # ⚠️ Первая версия брала УЗКИЙ угол -- и все 6912 строк вышли равными 100, потому что
    # сравнение на 0x5279ED устроено наоборот: МАЛЕНЬКИЙ радиус значит «цель внутри конуса»,
    # то есть гарантированное попадание. Гейт конуса меряется отдельной таблицей ниже.
    wide = 45.0
    for unit in GRID_UNIT:
        for weapon in GRID_WEAPON:
            for falloff in GRID_FALLOFF:
                for distance in GRID_DISTANCE:
                    for mode in GRID_MODE:
                        for sitting in (False, True):
                            value = oracle.run(
                                unit_accuracy=unit,
                                weapon_accuracy=weapon,
                                falloff=falloff,
                                distance=_f32(distance),
                                sitting=sitting,
                                fire_mode=mode,
                                cone_angle_degrees=wide,
                            )
                            rows.append(
                                (
                                    str(unit),
                                    str(weapon),
                                    str(falloff),
                                    _hex32(distance),
                                    str(mode),
                                    "1" if sitting else "0",
                                    str(value),
                                )
                            )

    path = GOLD_DIR / "shot_accuracy.tsv"
    with path.open("w", encoding="utf-8") as handle:
        handle.write(
            "# Снято ИСПОЛНЕНИЕМ sub_527930 из kdgame.exe (tools/gen_gold_shot.py).\n"
            "# Заглушены только геттеры данных; вся арифметика исполнена, включая tanf/powf.\n"
            "# Угол конуса 45 градусов -- широкий нарочно: радиус конуса больше max_scatter на\n"
            "# всех дистанциях сетки, поэтому меряется сама формула, а не гейт.\n"
            "# Значения f32 записаны шестнадцатеричным битовым узором.\n"
        )
        handle.write(
            "\t".join(
                ("unit_accuracy", "weapon_accuracy", "falloff", "distance_f32", "fire_mode", "sitting", "accuracy")
            )
            + "\n"
        )
        for row in rows:
            handle.write("\t".join(row) + "\n")
    print(f"{path.name}: {len(rows)} строк")

    # -- гейт конуса: та же функция, но угол широкий -----------------------------------
    cone_rows: list[tuple[str, ...]] = []
    for angle in (0.05, 0.5, 1.0, 2.0, 3.0, 5.0, 10.0, 20.0):
        for distance in GRID_DISTANCE:
            value = oracle.run(
                unit_accuracy=50,
                weapon_accuracy=70,
                falloff=1,
                distance=_f32(distance),
                sitting=False,
                fire_mode=0,
                cone_angle_degrees=angle,
            )
            radius = _f32(_f32(distance) * math.tan(math.radians(angle)))
            cone_rows.append((_hex32(angle), _hex32(distance), _hex32(radius), str(value)))

    path = GOLD_DIR / "shot_cone_gate.tsv"
    with path.open("w", encoding="utf-8") as handle:
        handle.write(
            "# Снято ИСПОЛНЕНИЕМ sub_527930 из kdgame.exe (tools/gen_gold_shot.py).\n"
            "# Меряет ГЕЙТ КОНУСА: радиус конуса на дистанции = dist * tan(угол), и он\n"
            "# сравнивается с accuracy_min_scatter (0.3) и accuracy_max_scatter (0.45 в образе,\n"
            "# 0.6 в шипнутом файле). Боец и ствол зафиксированы, меняются только угол и\n"
            "# дистанция.\n"
        )
        handle.write("\t".join(("cone_angle_f32", "distance_f32", "cone_radius_f32", "accuracy")) + "\n")
        for row in cone_rows:
            handle.write("\t".join(row) + "\n")
    print(f"{path.name}: {len(cone_rows)} строк")
    return 0


if __name__ == "__main__":
    sys.exit(main())
