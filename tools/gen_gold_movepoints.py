#!/usr/bin/env python3
"""Снять золотые таблицы АРИФМЕТИКИ ОЧКОВ ДЕЙСТВИЯ, ИСПОЛНИВ код оригинала.

Семь функций вехи M5/M5-finish, все семь исполняются:

| таблица | функция | что доказано |
|---|---|---|
| `mp_per_hex.tsv` | `sub_57EA80` | порядок «присед ПЕРВЫМ, бег ВТОРЫМ», зажим `1.0`, усечение |
| `turn_start_mp.tsv` | `sub_5165F0` | бюджет хода = сила*K - вес*K, усечение, без зажима |
| `max_weight.tsv` | `sub_516B20` | предел переноски и то, что сила в нём -- СУММА ДВУХ полей |
| `hex_budget.tsv` | `sub_581A90` | перегруз => `0`, иначе ЦЕЛОЧИСЛЕННОЕ деление MP на цену |
| `spend_mp.tsv` | `sub_518DF0` | зажим остатка нулём (`cmovg`), обе ранние ветки |
| `route_cost.tsv` | `sub_572470` | цена маршрута и ОТРИЦАТЕЛЬНАЯ нехватка вместо цены |
| `turn_cost.tsv` | `sub_527830` + `0x5313B8` | цена разворота: `fmod`, сгиб через π, `ceil`, порог |

Границы функций и адреса глобалов сняты дизассемблером (`tools/pe_disasm.py`), не
Hex-Rays. Константы `unit_inv.txt` кладутся в их глобалы явно -- в образе лежат
скомпилированные умолчания (`hex_cost_factor2 = 1.0`), а игра переписывает их из файла
(`hex_cost_factor2 = 1.2`), и считать надо на тех числах, на которых считает игра.

Подмены. Тела, статы и режим -- живые объекты; их геттеры заглушаются, а поля, которые
функция читает у возвращённого указателя, кладутся в SCRATCH руками. Вес тела
(`sub_516B50`) и предел (`sub_516B20`) возвращаются через x87 `fld`, которого Unicorn не
моделирует, поэтому подменяется ПАРА «`call` + `fstp`»: заглушка кладёт число туда же, куда
его положил бы `fstp`, и продолжает СРАЗУ ПОСЛЕ него.

Выход -- TSV в `crates/kdgame/oracle/gold/`, дифф -- `crates/kdgame/tests/unit/oracle_m5_movepoints.rs`.

    .venv-emu/bin/python tools/gen_gold_movepoints.py
"""

from __future__ import annotations

import math
import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from emu_oracle import SCRATCH_BASE, Emulator  # noqa: E402

GOLD_DIR = Path(__file__).resolve().parent.parent / "crates/kdgame/oracle/gold"


def _f32(value: float) -> float:
    return struct.unpack("<f", struct.pack("<f", value))[0]


def _hex32(value: float) -> str:
    return f"{struct.unpack('<I', struct.pack('<f', value))[0]:08x}"


# -- глобалы unit_inv.txt ---------------------------------------------------------------
#
# Адреса взяты из инструкций, которые их читают (см. дизассемблер каждой функции ниже).
HEX_COST_FACTOR1 = 0x703EA8
HEX_COST_FACTOR2 = 0x703EAC
HEX_COST_FACTOR3 = 0x703EB0
HEX_COST_RUN_FACTOR = 0x703EB4
HEX_COST_CROUCH_FACTOR = 0x703EB8
MAX_WEIGHT_FACTOR = 0x703EBC
MPS_FOR_TURN_STRENGTH_FACTOR = 0x703EC0
MPS_FOR_TURN_WEIGHT_FACTOR = 0x703EC4

#: Шипнутый `Scripts/pol/unit_inv.txt` (прочитан с диска).
SHIPPED = {
    "hex_cost_factor1": 10.0,
    "hex_cost_factor2": 1.2,
    "hex_cost_factor3": 100.0,
    "hex_cost_run_factor": 1.31,
    "hex_cost_crouch_factor": 2.0,
    "max_weight_factor": 2.5,
    "mps_for_turn_strength_factor": 1.5,
    "mps_for_turn_weight_factor": 1.1,
}

#: Объекты-подделки. Разнесены, чтобы одна функция не читала поля другой.
MODE = SCRATCH_BASE + 0x100  # `sub_5164E0`: режим тела (стойка +0x30, походка +0x2C)
STRATEGY = SCRATCH_BASE + 0x200  # `this` стратегии движения
STATS = SCRATCH_BASE + 0x300  # `this` статов
LINK_A = SCRATCH_BASE + 0x400  # [stats+0x24]
LINK_B = SCRATCH_BASE + 0x500  # [LINK_A+0x18]
BODY = SCRATCH_BASE + 0x600  # [LINK_B+0x4C] -- сила лежит здесь
FLAGS_OWNER = SCRATCH_BASE + 0x700  # [stats+0x6C]
ROUTE = SCRATCH_BASE + 0x800  # `this` расчёта маршрута


def apply_shipped(emu: Emulator, overrides: dict[str, float] | None = None) -> None:
    values = dict(SHIPPED)
    values.update(overrides or {})
    emu.set_f32(HEX_COST_FACTOR1, values["hex_cost_factor1"])
    emu.set_f32(HEX_COST_FACTOR2, values["hex_cost_factor2"])
    emu.set_f32(HEX_COST_FACTOR3, values["hex_cost_factor3"])
    emu.set_f32(HEX_COST_RUN_FACTOR, values["hex_cost_run_factor"])
    emu.set_f32(HEX_COST_CROUCH_FACTOR, values["hex_cost_crouch_factor"])
    emu.set_f32(MAX_WEIGHT_FACTOR, values["max_weight_factor"])
    emu.set_f32(MPS_FOR_TURN_STRENGTH_FACTOR, values["mps_for_turn_strength_factor"])
    emu.set_f32(MPS_FOR_TURN_WEIGHT_FACTOR, values["mps_for_turn_weight_factor"])


def link_body(emu: Emulator) -> None:
    """Цепочка `[stats+0x24] -> +0x18 -> +0x4C`, которой ходят `sub_5165F0`/`sub_516B20`."""
    emu.set_i32(STATS + 0x24, LINK_A)
    emu.set_i32(LINK_A + 0x18, LINK_B)
    emu.set_i32(LINK_B + 0x4C, BODY)


# -- 1. sub_57EA80: цена одного гекса ---------------------------------------------------
#
#   0x57EAF8  movd xmm0, eax          ; ловкость, как её вернула цепочка геттеров
#   0x57EAFC  cvtdq2ps
#   0x57EAFF  movss xmm1, [0x703EAC]  ; factor2
#   0x57EB07  divss xmm0, [0x703EB0]  ; / factor3
#   0x57EB12  subss xmm1, xmm0
#   0x57EB16  mulss xmm1, [0x703EA8]  ; * factor1
#   0x57EB1E  movss [ebp+8], xmm1
#   0x57EB23  call sub_5164E0 ; cmp [eax+0x30], 1 ; jne  -> присед: * [0x703EB8]  ПЕРВЫМ
#   0x57EB43  call sub_5164E0 ; cmp [eax+0x2C], 1 ; jne  -> бег:    / [0x703EB4]  ВТОРЫМ
#   0x57EB5B  movss xmm1, [0x68210C] ; comiss xmm1, xmm0 ; jbe  -> зажим снизу единицей
#   0x57EB6E  cvttss2si eax, xmm0     ; УСЕЧЕНИЕ, не округление
#   0x57EB76  mov [esi+8], eax
HEX_START = 0x57EAF8
HEX_STOP = 0x57EB79
HEX_MODE_CALLS = (0x57EB23, 0x57EB43)


def install_mode_stubs(emu: Emulator) -> None:
    """`sub_5164E0` отдаёт объект режима; кладём вместо него подделку из SCRATCH."""

    def make(after: int):
        def handler(emulator: Emulator) -> int:
            emulator.set_reg("eax", MODE)
            return after

        return handler

    for call in HEX_MODE_CALLS:
        emu.stub(call, make(call + 5))


#: Наборы констант. Второй -- СИНТЕТИЧЕСКИЙ, с приседом НЕ степенью двойки: на нём порядок
#: «присед первым, бег вторым» становится наблюдаемым, тогда как на шипнутых `2.0` умножение
#: точно и оба порядка совпадают бит-в-бит.
#:
#: Третий набор -- ТА САМАЯ тройка, на которой два порядка расходятся по разные стороны
#: целой границы (найдена поиском в `logic::movepoints::tests`). Именно она превращает
#: «порядок совпал» из совпадения в доказательство: без неё дифф-тест зелен и на порте с
#: переставленными строками.
def _bits(pattern: int) -> float:
    return struct.unpack("<f", struct.pack("<I", pattern))[0]


FACTOR_SETS = [
    ("shipped", {}),
    ("crouch_1_7", {"hex_cost_crouch_factor": 1.7}),
    (
        "order_probe",
        {
            "hex_cost_factor1": 1.0,
            "hex_cost_factor2": _bits(0x416869E8),
            "hex_cost_factor3": 100.0,
            "hex_cost_run_factor": _bits(0x40789502),
            "hex_cost_crouch_factor": _bits(0x402B2178),
        },
    ),
]


def dexterity_grid() -> list[int]:
    values = set(range(0, 141))
    # За пределом шипнутых характеристик, и с обеих сторон точки, где формула уходит в минус.
    values.update([-100, -10, -1, 150, 199, 200, 250, 300, 500, 1000])
    return sorted(values)


def mp_per_hex_rows(emu: Emulator) -> list[tuple[str, ...]]:
    install_mode_stubs(emu)
    rows: list[tuple[str, ...]] = []
    for _, overrides in FACTOR_SETS:
        apply_shipped(emu, overrides)
        crouch = emu.get_f32(HEX_COST_CROUCH_FACTOR)
        run = emu.get_f32(HEX_COST_RUN_FACTOR)
        factor1 = emu.get_f32(HEX_COST_FACTOR1)
        factor2 = emu.get_f32(HEX_COST_FACTOR2)
        factor3 = emu.get_f32(HEX_COST_FACTOR3)
        for crouching in (0, 1):
            for running in (0, 1):
                emu.set_i32(MODE + 0x30, 1 if crouching else 2)
                emu.set_i32(MODE + 0x2C, 1 if running else 2)
                for dexterity in dexterity_grid():
                    cost = emu.run(
                        start=HEX_START,
                        stop=HEX_STOP,
                        regs={"eax": dexterity, "esi": STRATEGY},
                        stack=[0],
                        ret="eax",
                    )
                    rows.append(
                        (
                            _hex32(factor1),
                            _hex32(factor2),
                            _hex32(factor3),
                            _hex32(run),
                            _hex32(crouch),
                            str(dexterity),
                            str(crouching),
                            str(running),
                            str(cost),
                        )
                    )
    return rows


# -- 2. sub_5165F0: очки действия на начало хода ----------------------------------------
#
#   eax = [obj+0x54] + [obj+0x2C]              ; сила + бонус силы -- ДВА слагаемых
#   xmm0 = (float)eax * [0x703EC0]             ; * mps_for_turn_strength_factor
#   [ebp-8] = xmm0
#   call sub_516B50 ; fstp [ebp-4]             ; переносимый вес
#   xmm0 = [ebp-4] * [0x703EC4]                ; * mps_for_turn_weight_factor
#   xmm1 = [ebp-8] - xmm0
#   eax = cvttss2si xmm1                       ; УСЕЧЕНИЕ; отрицательное НЕ зажимается
TURN_MP_START = 0x5165F0
TURN_MP_STOP = 0x51663F
TURN_MP_WEIGHT_CALL = 0x516619
TURN_MP_AFTER_FSTP = 0x516621


def install_weight_stub(emu: Emulator, address: int, after: int, local: int, box: list[float]) -> None:
    """Подменить пару «`call` геттера веса + `fstp`»: положить число прямо в локальную."""

    def handler(emulator: Emulator) -> int:
        emulator.set_f32(Emulator.local_of_own_frame(local), box[0])
        return after

    emu.stub(address, handler)


def turn_start_mp_rows(emu: Emulator) -> list[tuple[str, ...]]:
    apply_shipped(emu)
    link_body(emu)
    weight_box = [0.0]
    install_weight_stub(emu, TURN_MP_WEIGHT_CALL, TURN_MP_AFTER_FSTP, 4, weight_box)

    strengths = [-10, 0, 1, 10, 25, 50, 75, 100, 150, 200]
    bonuses = [0, 5, 25, -5]
    weights = [0.0, 0.5, 1.0, 7.5, 10.0, 25.0, 40.0, 100.0, 1000.0, -5.0]

    rows: list[tuple[str, ...]] = []
    for strength in strengths:
        for bonus in bonuses:
            emu.set_i32(BODY + 0x54, strength)
            emu.set_i32(BODY + 0x2C, bonus)
            for weight in weights:
                weight_box[0] = _f32(weight)
                raw = emu.run(
                    start=TURN_MP_START,
                    stop=TURN_MP_STOP,
                    regs={"ecx": STATS},
                    own_prologue=True,
                    ret="eax",
                )
                rows.append(
                    (str(strength), str(bonus), _hex32(_f32(weight)), str(raw))
                )
    return rows


# -- 3. sub_516B20: предел переноски ----------------------------------------------------
#
#   ecx = [obj+0x54] + [obj+0x2C]              ; ТЕ ЖЕ два слагаемых, что и в sub_5165F0
#   xmm0 = (float)ecx / [0x703EBC]             ; / max_weight_factor
#   [ebp-4] = xmm0 ; fld [ebp-4]               ; результат возвращается через x87
MAX_WEIGHT_START = 0x516B20
MAX_WEIGHT_STOP = 0x516B4E


def max_weight_rows(emu: Emulator) -> list[tuple[str, ...]]:
    apply_shipped(emu)
    link_body(emu)
    rows: list[tuple[str, ...]] = []
    for strength in [-10, 0, 1, 3, 10, 25, 50, 75, 100, 150, 200, 1000]:
        for bonus in [0, 5, 25, -5]:
            emu.set_i32(BODY + 0x54, strength)
            emu.set_i32(BODY + 0x2C, bonus)
            emu.run(
                start=MAX_WEIGHT_START,
                stop=MAX_WEIGHT_STOP,
                regs={"ecx": STATS},
                own_prologue=True,
                ret="eax",
            )
            limit = emu.get_f32(Emulator.local_of_own_frame(4))
            rows.append((str(strength), str(bonus), _hex32(limit)))
    return rows


# -- 4. sub_581A90: бюджет шага в ГЕКСАХ ------------------------------------------------
#
#   [ebp-4] = вес тела ; [ebp-8] = предел переноски       (оба уже посчитаны выше по функции)
#   0x581AC6  movss xmm0, [ebp-4] ; comiss xmm0, [ebp-8]
#   0x581ACF  jbe                 ; вес > предела -> `xor eax, eax`, ВЫХОД: перегруженный не идёт
#   0x581AE2  call sub_5B23E0     ; текущие MP
#   0x581AE7  cdq ; idiv [edi+8]  ; ЦЕЛОЧИСЛЕННОЕ ДЕЛЕНИЕ СО ЗНАКОМ на цену гекса
#
# Входим с 0x581AC6: два геттера веса выше по функции уже отработали бы, их результат
# кладём в локальные руками.
BUDGET_START = 0x581AC6
BUDGET_STOP = 0x581AF1
BUDGET_STATS_CALL = 0x581ADB
BUDGET_MP_CALL = 0x581AE2


def budget_rows(emu: Emulator) -> list[tuple[str, ...]]:
    mp_box = [0]

    def stats_stub(emulator: Emulator) -> int:
        emulator.set_reg("eax", STATS)
        return BUDGET_STATS_CALL + 5

    def mp_stub(emulator: Emulator) -> int:
        emulator.set_reg("eax", mp_box[0])
        return BUDGET_MP_CALL + 5

    emu.stub(BUDGET_STATS_CALL, stats_stub)
    emu.stub(BUDGET_MP_CALL, mp_stub)

    rows: list[tuple[str, ...]] = []
    # Вес против предела: обе стороны точного равенства -- зажим `jbe`, то есть РАВНЫЙ
    # пределу вес перегрузом НЕ считается.
    weights = [(0.0, 40.0), (39.9, 40.0), (40.0, 40.0), (40.1, 40.0), (100.0, 40.0)]
    mps = [-7, 0, 1, 6, 7, 8, 12, 13, 24, 100]
    # Ноль в делителе не берём: `idiv` на нём даёт #DE, и оригинал этого не проверяет --
    # см. заметку в отчёте. Цена гекса из `sub_57EA80` всегда >= 1 из-за её зажима.
    prices = [1, 2, 3, 7, 12]
    for weight, limit in weights:
        for mp in mps:
            for price in prices:
                emu.set_f32(Emulator.local_of_given_frame(4), _f32(weight))
                emu.set_f32(Emulator.local_of_given_frame(8), _f32(limit))
                emu.set_i32(STRATEGY + 8, price)
                mp_box[0] = mp
                budget = emu.run(
                    start=BUDGET_START,
                    stop=BUDGET_STOP,
                    regs={"edi": STRATEGY},
                    ret="eax",
                )
                rows.append(
                    (
                        _hex32(_f32(weight)),
                        _hex32(_f32(limit)),
                        str(mp),
                        str(price),
                        str(budget),
                    )
                )
    return rows


# -- 5. sub_518DF0: списание очков ------------------------------------------------------
#
#   flags = [[esi+0x6C]+8] >> 0x14 ; test al, 1 ; jne  -> ВЫХОД, ничего не списано
#   call sub_5C3800 ; test al, al  ; jne          -> вне боя: ВЫХОД, ничего не списано
#   ecx = [esi+0xC] + [ebp+8]      ; дельта ОТРИЦАТЕЛЬНА
#   eax = 0 ; cmovg eax, ecx       ; зажим нулём: `> 0`, а не `>= 0`
#   [esi+0xC] = eax
SPEND_START = 0x518DF0
SPEND_STOP = 0x518E31
SPEND_COMBAT_CALL = 0x518E03


def spend_rows(emu: Emulator) -> list[tuple[str, ...]]:
    combat_box = [0]

    def combat_stub(emulator: Emulator) -> int:
        # `sub_5C3800` возвращает ИСТИНУ, когда учёт ВЫКЛЮЧЕН (вне боя).
        emulator.set_reg("eax", combat_box[0])
        return SPEND_COMBAT_CALL + 5

    emu.stub(SPEND_COMBAT_CALL, combat_stub)
    emu.set_i32(STATS + 0x6C, FLAGS_OWNER)

    rows: list[tuple[str, ...]] = []
    for accounting_off in (0, 1):
        for exempt in (0, 1):
            for mp in (0, 1, 5, 7, 12, 100, -3):
                for delta in (0, -1, -5, -7, -12, -100, 5):
                    emu.set_i32(FLAGS_OWNER + 8, 0x0010_0000 if exempt else 0)
                    emu.set_i32(STATS + 0xC, mp)
                    combat_box[0] = accounting_off
                    emu.run(
                        start=SPEND_START,
                        stop=SPEND_STOP,
                        regs={"ecx": STATS},
                        stack=[delta],
                        own_prologue=True,
                        ret="eax",
                    )
                    rows.append(
                        (
                            str(accounting_off),
                            str(exempt),
                            str(mp),
                            str(delta),
                            str(emu.get_i32(STATS + 0xC)),
                        )
                    )
    return rows


# -- 6. sub_572470: цена маршрута -------------------------------------------------------
#
#   0x57265D  imul eax, esi          ; цена = цена_гекса * длина_маршрута
#   0x572662  mov [ebx+0xC], eax
#   0x572671  cmp [ebx+0xC], eax     ; eax = текущие MP (sub_5B23E0)
#   0x572674  jle                    ; цена <= MP -> так и оставить
#   0x572676  call sub_5C3800 ; jne  ; вне боя -> так и оставить
#   0x57268D  sub eax, [ebx+0xC]     ; иначе MP - цена: ОТРИЦАТЕЛЬНАЯ нехватка
ROUTE_START = 0x57265D
ROUTE_STOP = 0x572693
ROUTE_STUBS = (0x572665, 0x57266C, 0x572676, 0x572681, 0x572688)


def route_rows(emu: Emulator) -> list[tuple[str, ...]]:
    mp_box = [0]
    combat_box = [0]

    def stats_stub(address: int):
        def handler(emulator: Emulator) -> int:
            emulator.set_reg("eax", STATS)
            return address + 5

        return handler

    def mp_stub(address: int):
        def handler(emulator: Emulator) -> int:
            emulator.set_reg("eax", mp_box[0])
            return address + 5

        return handler

    def combat_stub(address: int):
        def handler(emulator: Emulator) -> int:
            emulator.set_reg("eax", combat_box[0])
            return address + 5

        return handler

    emu.stub(0x572665, stats_stub(0x572665))
    emu.stub(0x57266C, mp_stub(0x57266C))
    emu.stub(0x572676, combat_stub(0x572676))
    emu.stub(0x572681, stats_stub(0x572681))
    emu.stub(0x572688, mp_stub(0x572688))

    rows: list[tuple[str, ...]] = []
    for accounting_off in (0, 1):
        for mp in (0, 1, 7, 12, 24, 100):
            for price in (1, 2, 7, 12):
                for hexes in (0, 1, 2, 3, 7, 12, 100):
                    mp_box[0] = mp
                    combat_box[0] = accounting_off
                    emu.set_i32(ROUTE + 0xC, 0)
                    emu.run(
                        start=ROUTE_START,
                        stop=ROUTE_STOP,
                        regs={"eax": price, "esi": hexes, "ebx": ROUTE, "edi": STATS},
                        ret="eax",
                    )
                    rows.append(
                        (
                            str(accounting_off),
                            str(mp),
                            str(price),
                            str(hexes),
                            str(emu.get_i32(ROUTE + 0xC)),
                        )
                    )
    return rows


# -- 7. sub_527830: цена РАЗВОРОТА -------------------------------------------------------
#
# Полный дизассемблер тела (`tools/pe_disasm.py 0x527830 0x5278C4`) -- ни одной ветки, кроме
# сгиба через π:
#
#   0x527836  mov ecx, [ebp+8] ; call sub_5164E0     ; объект режима тела
#   0x527840  call sub_5466C0  ; fstp [ebp-4]        ; ТЕКУЩИЙ курс, через x87
#   0x527848  movss xmm0, [ebp-4]
#   0x52784d  subss xmm0, [ebp+0xC]                  ; курс - цель
#   0x527852  andps xmm0, [0x682C10]                 ; fabs (маска ffffff7f x4)
#   0x527859  cvtss2sd xmm0, xmm0 ; movsd [ebp-8], xmm0
#   0x527862  fld [ebp-8] ; fld [0x6849F8] ; call 0x63FD54 ; fstp [ebp-8]
#                                                    ; fmod В ДВОЙНОЙ точности,
#                                                    ; модуль = (double)(f32 2π)
#   0x527873  movsd xmm1, [ebp-8] ; cvtpd2ps xmm1, xmm1   ; обратно в f32
#   0x52787c  comiss xmm1, [0x684A00] ; jbe          ; > π ?  ([0x684A00] = f32 π)
#   0x527885  movss xmm0, [0x684A04] ; subss xmm0, xmm1 ; movaps xmm1, xmm0   ; 2π - δ
#   0x527894  divss xmm1, [0x703F64]                 ; / порог
#   0x52789c  cvtps2pd xmm0, xmm1 ; call [0x6812B8]  ; ceil, СНОВА в двойной
#   0x5278ad  fstp [ebp-8] ; movsd xmm0, [ebp-8] ; cvtpd2ps xmm0, xmm0
#   0x5278bc  cvttss2si eax, xmm0                    ; результат -- ЗНАКОВЫЙ int
#
# Аргументов ДВА: `ret` без числа (cdecl) и вызов у `sub_5AE170` чистит стек на 8 -- то есть
# `[ebp+8]` тело и `[ebp+0xC]` целевой угол, а НЕ `double a2` из псевдокода (Hex-Rays склеивает
# `[ebp-8]`/`[ebp-4]` в фиктивный `__int64` ровно здесь).
#
# Входим с 0x527848: два ведущих `call`а -- это «дай текущий курс тела», их результат кладём
# в `[ebp-4]` сами (`from_angle`). Дальше исполняется ВСЁ, включая обе конверсии в double.
TURN_START = 0x527848
TURN_STOP = 0x5278C0

#: `fmod` и `ceil` -- функции CRT (первая через хелпер `__CIfmod` на x87, вторая через IAT);
#: подменяются буквально, с сохранением бесконечности и NaN как есть.
TURN_FMOD_PLATE = 0x527862
TURN_FMOD_AFTER = 0x527873
TURN_FMOD_MODULUS = 0x6849F8
TURN_CEIL_CALL = 0x5278A7
TURN_CEIL_AFTER = 0x5278B0

#: Порог «сколько радиан стоит 1 MP». В образе лежит компилированное умолчание `0x3FC90FDA`,
#: а парсер `unit_inv.txt` перезаписывает его сам -- см. плиту ниже.
TURN_THRESHOLD = 0x703F64

#: Плита парсера `unit_inv.txt`, которая и делает порог из `turn_angle_for_1mp`:
#:
#:   0x5313b8  movss xmm0, [ebp-0x10]        ; число из файла
#:   0x5313bd  mulss xmm0, [0x6918A8]        ; * 0x3C0EFA35 = f32(π/360)
#:   0x5313c8  movss [0x703F64], xmm0
#:
#: Гоняем её же, а не считаем порог в Python: так множитель `π/360` доказан ИСПОЛНЕНИЕМ, а
#: `UnitInv::turn_threshold_radians` диффится вместе с самой ценой.
TURN_MUL_START = 0x5313B8
TURN_MUL_STOP = 0x5313D0


def _rad(degrees: float) -> float:
    return _f32(degrees * math.pi / 180.0)


#: Курс тела на входе. Помимо круглых значений -- заведомо «не отнормированные» углы: движок
#: хранит курс как накопленный float, и `fmod` в теле функции существует ровно ради них.
TURN_FROM = [
    0.0,
    _rad(30.0),
    _rad(90.0),
    _rad(180.0),
    _rad(270.0),
    _rad(-135.0),
    _f32(1.0e6),
    _f32(-7.5),
]

#: Целевой угол. Градусы подобраны по границам: ±45 (ровно один шаг порога), 44/46 и 89/91
#: (обе стороны потолка), 179/180/181 (обе стороны сгиба через π), 359/360/361 (обе стороны
#: полного круга), ±720 (два круга -- живёт только благодаря `fmod`).
TURN_TO_DEGREES = [
    -720, -365, -180, -91, -45, -1, 0, 1, 44, 45, 46, 89, 90, 91,
    135, 179, 180, 181, 270, 359, 360, 361,
]

#: Три соседних узора вокруг шипнутого порога `π/4`: ровно порог, на 1 ULP ниже и на 1 ULP
#: выше. При `from = 0` они дают `δ` РОВНО на границе `ceil`, то есть ловят подмену `ceil` на
#: округление или на `floor` там, где разница в один бит.
TURN_TO_EXTRA = [_bits(0x3F490FDB), _bits(0x3F490FDA), _bits(0x3F490FDC), _f32(1.0e6), _f32(12.5)]

#: `turn_angle_for_1mp` из `unit_inv.txt`. `90.0` -- шипнутое; `0.0` -- вырожденный случай,
#: на котором оригинал делит на ноль (расхождение с портом записано в дифф-тесте).
TURN_ANGLES_FOR_1MP = [90.0, 180.0, 45.0, 30.0, 1.0, 0.0]


def turn_cost_rows(emu: Emulator) -> list[tuple[str, ...]]:
    def fmod_stub(emulator: Emulator) -> int:
        # `__CIfmod` берёт оба аргумента с x87-стека, которого Unicorn не моделирует; но оба
        # уже лежат в памяти -- делимое в [ebp-8], делитель в [0x6849F8].
        left = emulator.read_f64(Emulator.local_of_given_frame(8))
        right = emulator.read_f64(TURN_FMOD_MODULUS)
        emulator.write_f64(Emulator.local_of_given_frame(8), math.fmod(left, right))
        return TURN_FMOD_AFTER

    def ceil_stub(emulator: Emulator) -> int:
        argument = emulator.read_f64(emulator.reg("esp"))
        # Бесконечность и NaN CRT пропускает как есть -- округление их до целого стёрло бы
        # ровно тот квирк, ради которого сетка содержит нулевой порог.
        result = argument if not math.isfinite(argument) else float(math.ceil(argument))
        emulator.write_f64(Emulator.local_of_given_frame(8), result)
        return TURN_CEIL_AFTER

    emu.stub(TURN_FMOD_PLATE, fmod_stub)
    emu.stub(TURN_CEIL_CALL, ceil_stub)

    # `_rad(45)` и узор `0x3F490FDB` -- одно и то же число; дублировать строку незачем.
    targets: list[float] = []
    seen: set[str] = set()
    for value in [_rad(d) for d in TURN_TO_DEGREES] + TURN_TO_EXTRA:
        if _hex32(value) not in seen:
            seen.add(_hex32(value))
            targets.append(value)

    rows: list[tuple[str, ...]] = []
    for angle_for_1mp in TURN_ANGLES_FOR_1MP:
        emu.set_f32(Emulator.local_of_given_frame(0x10), _f32(angle_for_1mp))
        emu.run(start=TURN_MUL_START, stop=TURN_MUL_STOP, ret="eax")
        threshold = emu.get_f32(TURN_THRESHOLD)
        for from_angle in TURN_FROM:
            for to_angle in targets:
                emu.set_f32(Emulator.local_of_given_frame(4), from_angle)
                cost = emu.run(
                    start=TURN_START,
                    stop=TURN_STOP,
                    stack=[0, to_angle],
                    ret="eax",
                )
                rows.append(
                    (
                        repr(angle_for_1mp),
                        _hex32(threshold),
                        _hex32(from_angle),
                        _hex32(to_angle),
                        str(cost),
                    )
                )
    return rows


TABLES = [
    (
        "mp_per_hex.tsv",
        (
            "factor1_f32",
            "factor2_f32",
            "factor3_f32",
            "run_factor_f32",
            "crouch_factor_f32",
            "dexterity",
            "crouching",
            "running",
            "mp_per_hex",
        ),
        mp_per_hex_rows,
    ),
    (
        "turn_start_mp.tsv",
        ("strength", "strength_bonus", "carried_weight_f32", "raw_mp"),
        turn_start_mp_rows,
    ),
    ("max_weight.tsv", ("strength", "strength_bonus", "max_weight_f32"), max_weight_rows),
    (
        "hex_budget.tsv",
        ("carried_weight_f32", "max_weight_f32", "mp", "mp_per_hex", "hexes"),
        budget_rows,
    ),
    (
        "spend_mp.tsv",
        ("accounting_off", "exempt_flag", "mp", "delta", "mp_after"),
        spend_rows,
    ),
    (
        "route_cost.tsv",
        ("accounting_off", "mp", "mp_per_hex", "hexes", "cost"),
        route_rows,
    ),
    (
        "turn_cost.tsv",
        (
            "turn_angle_for_1mp",
            "threshold_f32",
            "from_angle_f32",
            "to_angle_f32",
            "cost",
        ),
        turn_cost_rows,
    ),
]


def main() -> int:
    GOLD_DIR.mkdir(parents=True, exist_ok=True)
    for filename, header, produce in TABLES:
        emu = Emulator()
        rows = produce(emu)
        path = GOLD_DIR / filename
        with path.open("w", encoding="utf-8") as handle:
            handle.write(
                "# снято ИСПОЛНЕНИЕМ байтов kdgame.exe -- tools/gen_gold_movepoints.py\n"
            )
            handle.write("\t".join(header) + "\n")
            for row in rows:
                handle.write("\t".join(row) + "\n")
        print(f"{path.name}: {len(rows)} строк")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
