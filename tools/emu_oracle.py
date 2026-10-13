#!/usr/bin/env python3
"""Выполнить кусок машинного кода ОРИГИНАЛА и получить его настоящий ответ.

Зачем. Порт проверяется тестами, которые пишутся по нашему ЧТЕНИЮ дизассемблера: формула
выписывается из инструкций, а ожидаемое в тесте считается руками по этой же выписанной формуле.
Неверно прочитанные инструкции такой тест подтвердит. Здесь читать нечего — исполняются те самые
байты из `kdgame.exe`.

Чем это НЕ является. Это не запуск игры и не эмуляция Windows: ни импортов, ни системных вызовов,
ни кучи. Работает ровно для функций, которые читают аргументы и глобалы и возвращают число —
то есть для боевой арифметики, ради которой и заводилось. Функция, уходящая в `call`, либо зовётся
с середины (после геттеров, значения которых подставляем сами), либо ей подставляется заглушка.

Как устроено. PE-образ отображается по своему ImageBase со всеми секциями, включая `.data`
(глобалы вроде констант `unit_inv.txt` лежат там уже проинициализированными). Сверху — стек.
Выполнение идёт от `start` до `stop`; на `stop` останавливаемся, ничего по этому адресу не
исполняя. Результат читается из указанного регистра.

⚠️ `.bss` в образе нет — pefile отдаёт для таких секций пустые данные, и они остаются нулями,
что и соответствует рантайму (см. `explosion_damage_factor`).

Использование как библиотеки:

    from emu_oracle import Emulator
    emu = Emulator()                       # путь к бинарю по умолчанию -- кэш recon
    emu.set_f32(0x703F28, 7.0)             # при желании переопределить глобал
    out = emu.run(start=0x5273D9, stop=0x527432,
                  regs={'eax': 30},        # ловкость, как её вернул бы sub_581860
                  stack=[0, 0, 6.0],       # [ebp+8], [ebp+0xC] после пролога -- см. call_cdecl
                  ret='xmm0_f32')

Использование из командной строки — самопроверка на трёх функциях с известным ответом:

    .venv-emu/bin/python tools/emu_oracle.py --selftest
"""

from __future__ import annotations

import argparse
import struct
import sys
from pathlib import Path
from typing import Callable

import pefile
from unicorn import (
    UC_ARCH_X86,
    UC_HOOK_CODE,
    UC_HOOK_MEM_INVALID,
    UC_MODE_32,
    Uc,
    UcError,
)
from unicorn.x86_const import (
    UC_X86_REG_EAX,
    UC_X86_REG_EBP,
    UC_X86_REG_EBX,
    UC_X86_REG_ECX,
    UC_X86_REG_EDI,
    UC_X86_REG_EDX,
    UC_X86_REG_EIP,
    UC_X86_REG_ESI,
    UC_X86_REG_ESP,
    UC_X86_REG_XMM0,
    UC_X86_REG_XMM1,
    UC_X86_REG_XMM2,
    UC_X86_REG_XMM3,
    UC_X86_REG_XMM4,
    UC_X86_REG_XMM5,
    UC_X86_REG_XMM6,
    UC_X86_REG_XMM7,
)

def default_binary() -> Path:
    """Копия kdgame.exe в корпусе: `$KDR_RECON_DIR/kdgame/bin/kdgame.exe` (tools/kdr_env.py)."""
    from kdr_env import RECON_DIR, env_dir

    return env_dir(RECON_DIR) / "kdgame/bin/kdgame.exe"

#: Стек кладём заведомо в стороне от образа (образ живёт около 0x400000..0x720000).
STACK_BASE = 0x0200_0000
STACK_SIZE = 0x0010_0000

#: Место под ПОДДЕЛЬНЫЕ объекты. Функция, у которой заглушены геттеры, всё равно читает у
#: возвращённого указателя отдельные поля напрямую (`[info+0x98]`, `[info+0x30]`) — их надо
#: куда-то положить. Заглушка возвращает адрес отсюда, а вызывающий заранее заполняет поля.
SCRATCH_BASE = 0x0300_0000
SCRATCH_SIZE = 0x0001_0000

_GP_REGS = {
    "eax": UC_X86_REG_EAX,
    "ebx": UC_X86_REG_EBX,
    "ecx": UC_X86_REG_ECX,
    "edx": UC_X86_REG_EDX,
    "esi": UC_X86_REG_ESI,
    "edi": UC_X86_REG_EDI,
    "ebp": UC_X86_REG_EBP,
    "esp": UC_X86_REG_ESP,
}

_XMM_REGS = {
    "xmm0": UC_X86_REG_XMM0,
    "xmm1": UC_X86_REG_XMM1,
    "xmm2": UC_X86_REG_XMM2,
    "xmm3": UC_X86_REG_XMM3,
    "xmm4": UC_X86_REG_XMM4,
    "xmm5": UC_X86_REG_XMM5,
    "xmm6": UC_X86_REG_XMM6,
    "xmm7": UC_X86_REG_XMM7,
}


def _align_down(value: int, page: int = 0x1000) -> int:
    return value & ~(page - 1)


def _align_up(value: int, page: int = 0x1000) -> int:
    return (value + page - 1) & ~(page - 1)


class EmulationFailed(RuntimeError):
    """Код ушёл туда, где ничего не отображено, или упал по другой причине."""


class Emulator:
    """Один загруженный образ. Переиспользуй экземпляр: отображение стоит дороже прогона."""

    def __init__(self, binary: Path | str | None = None) -> None:
        self.path = Path(binary) if binary is not None else default_binary()
        if not self.path.exists():
            raise FileNotFoundError(
                f"{self.path} нет. Копия бинаря живёт в кэше recon; "
                "см. docs/04-recon-corpus.md"
            )
        pe = pefile.PE(str(self.path))
        self.image_base = pe.OPTIONAL_HEADER.ImageBase
        self.uc = Uc(UC_ARCH_X86, UC_MODE_32)
        self._map_image(pe)
        self.uc.mem_map(STACK_BASE, STACK_SIZE)
        self.uc.mem_map(SCRATCH_BASE, SCRATCH_SIZE)
        self._faults: list[tuple[int, int]] = []
        self.uc.hook_add(UC_HOOK_MEM_INVALID, self._on_invalid)
        self._stubs: dict[int, "Callable[[Emulator], int]"] = {}
        self.uc.hook_add(UC_HOOK_CODE, self._on_code)

    # -- загрузка -------------------------------------------------------------------

    def _map_image(self, pe: pefile.PE) -> None:
        """Отобразить каждую секцию по её виртуальному адресу, с её сырым содержимым.

        Секции без сырых данных (`.bss`) остаются нулями — ровно как в рантайме до первой
        записи.
        """
        for section in pe.sections:
            va = self.image_base + section.VirtualAddress
            size = max(section.Misc_VirtualSize, len(section.get_data()))
            start = _align_down(va)
            length = _align_up(va + size) - start
            try:
                self.uc.mem_map(start, length)
            except UcError:
                # Секции могут делить страницу с соседней — уже отображено, это нормально.
                pass
            data = section.get_data()
            if data:
                self.uc.mem_write(va, data)

    # -- адреса кадра ---------------------------------------------------------------
    #
    # Оба фиксированы, чтобы вызывающий мог прочитать локальную переменную функции ПОСЛЕ
    # прогона: этот бинарь возвращает float через `fld dword ptr [ebp-N]`, а x87 Unicorn не
    # моделирует, поэтому результат берётся прямо из памяти.

    #: Значение `ebp`, которое видит функция, запущенная с точки ПОСЛЕ своего пролога.
    #: Её аргументы лежат по `frame + 8`, `frame + 0xC`, …
    frame = STACK_BASE + STACK_SIZE // 2

    #: Значение `esp` на входе. Функция, запущенная со СВОЕГО пролога (`push ebp; mov ebp,
    #: esp`), получит `ebp = entry_esp - 4`, и её локальная `[ebp-N]` окажется по
    #: `entry_esp - 4 - N`; [`local_of_own_frame`] это и считает.
    entry_esp = frame - 0x200

    @classmethod
    def local_of_own_frame(cls, offset: int) -> int:
        """Адрес локальной `[ebp-offset]` функции, запущенной с её собственного пролога."""
        return cls.entry_esp - 4 - offset

    @classmethod
    def local_of_given_frame(cls, offset: int) -> int:
        """Адрес локальной `[ebp-offset]` функции, запущенной ПОСЛЕ пролога (`ebp = frame`)."""
        return cls.frame - offset

    @classmethod
    def argument(cls, index: int) -> int:
        """Адрес `index`-го аргумента cdecl: `argument(0)` это `[ebp+8]`."""
        return cls.frame + 8 + 4 * index

    # -- доступ к памяти ------------------------------------------------------------

    def set_f32(self, address: int, value: float) -> None:
        self.uc.mem_write(address, struct.pack("<f", value))

    def get_f32(self, address: int) -> float:
        return struct.unpack("<f", self.uc.mem_read(address, 4))[0]

    def set_i32(self, address: int, value: int) -> None:
        self.uc.mem_write(address, struct.pack("<i", value))

    def get_i32(self, address: int) -> int:
        return struct.unpack("<i", self.uc.mem_read(address, 4))[0]

    # -- прогон ---------------------------------------------------------------------

    def _on_invalid(self, _uc, _access, address, size, _value, _user):  # noqa: ANN001
        self._faults.append((address, size))
        return False

    def stub(self, address: int, handler: "Callable[[Emulator], int]") -> None:
        """Подменить инструкцию по `address` вызовом Python.

        Нужно там, где оригинал зовёт функцию CRT через IAT: импортов в образе нет, и такой
        `call` ушёл бы в никуда. `handler` получает эмулятор, делает работу сам (обычно —
        читает аргумент со стека и пишет результат в память) и **возвращает адрес, с которого
        продолжить**, — так подменяется и сам `call`, и инструкция, забиравшая его результат
        из x87, который Unicorn не моделирует.
        """
        self._stubs[address] = handler

    def _on_code(self, _uc, address, _size, _user):  # noqa: ANN001
        handler = self._stubs.get(address)
        if handler is None:
            return
        self.uc.reg_write(UC_X86_REG_EIP, handler(self))

    def read_f64(self, address: int) -> float:
        return struct.unpack("<d", self.uc.mem_read(address, 8))[0]

    def write_f64(self, address: int, value: float) -> None:
        self.uc.mem_write(address, struct.pack("<d", value))

    def reg(self, name: str) -> int:
        return self.uc.reg_read(_GP_REGS[name])

    def set_reg(self, name: str, value: int) -> None:
        self.uc.reg_write(_GP_REGS[name], value & 0xFFFF_FFFF)

    def xmm_f32(self, name: str = "xmm0") -> float:
        raw = self.uc.reg_read(_XMM_REGS[name])
        return struct.unpack("<f", raw.to_bytes(16, "little")[:4])[0]

    def set_xmm_f32(self, value: float, name: str = "xmm0") -> None:
        """Записать `f32` в младшее слово регистра, СОХРАНИВ остальные три.

        `movss` в оригинале трогает только младшее слово; заглушка обязана вести себя так же,
        иначе она бы затирала то, что код положил рядом.
        """
        raw = self.uc.reg_read(_XMM_REGS[name]).to_bytes(16, "little")
        self.uc.reg_write(
            _XMM_REGS[name],
            int.from_bytes(struct.pack("<f", value) + raw[4:], "little"),
        )

    def zero_xmm(self, name: str) -> None:
        """Обнулить регистр ЦЕЛИКОМ.

        Нужно, когда исполняется не функция целиком, а её середина: код мог получить нулевой
        регистр от предшествующего `xorps`, оставшегося за границей исполняемого куска, и
        пользуется им как константой нуля.
        """
        self.uc.reg_write(_XMM_REGS[name], 0)

    def read_stack(self, offset: int = 0) -> int:
        """Слово по `[esp + offset]` — то, что заглушка видит вместо аргументов вызова."""
        return struct.unpack("<I", self.uc.mem_read(self.reg("esp") + offset, 4))[0]

    def run(
        self,
        start: int,
        stop: int,
        regs: dict[str, int] | None = None,
        stack: list[float | int] | None = None,
        ret: str = "eax",
        own_prologue: bool = False,
        timeout_us: int = 1_000_000,
    ) -> float | int:
        """Исполнить `[start, stop)` и вернуть результат.

        `regs` — целые значения регистров общего назначения на входе.

        `stack` — слова, которые лягут ВЫШЕ сохранённого `ebp`, то есть станут `[ebp+8]`,
        `[ebp+0xC]`, … Это то, что видит функция ПОСЛЕ пролога `push ebp; mov ebp, esp`, поэтому
        харнесс сам расставляет `ebp`/`esp` так, будто пролог уже выполнен. `float` кладётся как
        `f32`, `int` — как `i32`.

        `ret` — `'eax'`, `'xmm0_f32'`, `'xmm1_f32'` или `'st0_f32'` (последнее читает f32,
        который функция оставила на вершине стека перед `fld`, — см. `call_cdecl`).
        """
        self._faults.clear()

        frame = self.frame
        # Кадр после пролога: [ebp] = сохранённый ebp, [ebp+4] = адрес возврата,
        # [ebp+8] и дальше -- аргументы.
        self.uc.mem_write(frame, struct.pack("<I", 0xDEAD_BEEF))
        self.uc.mem_write(frame + 4, struct.pack("<I", stop))
        # Ловушка возврата на входном esp. Функция может выйти РАНЬШЕ конца -- у ранних веток
        # свой `pop ebp; ret` -- и тогда она читает адрес возврата отсюда, а не из кадра.
        # Оба слова = `stop`, поэтому ловушка работает и когда функция запущена со своего
        # пролога (её `ret` берёт [entry_esp]), и когда запущена после него (её `pop ebp`
        # съедает [entry_esp], а `ret` берёт [entry_esp+4]).
        self.uc.mem_write(self.entry_esp, struct.pack("<I", stop))
        if not own_prologue:
            self.uc.mem_write(self.entry_esp + 4, struct.pack("<I", stop))
        # Куда лягут аргументы, зависит от того, откуда запущена функция. Запущенная ПОСЛЕ
        # своего пролога, она уже видит `ebp = frame` и читает `[ebp+8]`. Запущенная СО своего
        # пролога (`own_prologue`), она сама сделает `push ebp`, и её `[ebp+8]` окажется на
        # `entry_esp + 4` -- ровно там, куда положил бы аргументы настоящий `call`.
        arguments = (frame + 8) if not own_prologue else (self.entry_esp + 4)
        for index, value in enumerate(stack or []):
            packed = (
                struct.pack("<f", value)
                if isinstance(value, float)
                else struct.pack("<i", value)
            )
            self.uc.mem_write(arguments + 4 * index, packed)

        self.uc.reg_write(UC_X86_REG_EBP, frame)
        self.uc.reg_write(UC_X86_REG_ESP, self.entry_esp)
        for name, value in (regs or {}).items():
            if name not in _GP_REGS:
                raise ValueError(f"неизвестный регистр {name!r}")
            self.uc.reg_write(_GP_REGS[name], value & 0xFFFF_FFFF)

        try:
            self.uc.emu_start(start, stop, timeout=timeout_us)
        except UcError as error:
            where = (
                f", первый сбой доступа по {hex(self._faults[0][0])}"
                if self._faults
                else ""
            )
            raise EmulationFailed(
                f"{hex(start)}..{hex(stop)}: {error}{where}"
            ) from error

        return self._read_result(ret)

    def _read_result(self, ret: str) -> float | int:
        if ret == "eax":
            return struct.unpack("<i", struct.pack("<I", self.uc.reg_read(UC_X86_REG_EAX)))[0]
        if ret.endswith("_f32") and ret.split("_")[0] in _XMM_REGS:
            raw = self.uc.reg_read(_XMM_REGS[ret.split("_")[0]])
            return struct.unpack("<f", raw.to_bytes(16, "little")[:4])[0]
        if ret == "st0_f32":
            # Функции этого бинаря возвращают float через `fld dword ptr [ebp-N]`, то есть
            # значение уже лежит в памяти; x87 Unicorn не моделирует, поэтому читаем оттуда.
            raise ValueError("для st0_f32 читай память напрямую через get_f32")
        raise ValueError(f"неизвестный источник результата {ret!r}")


# -- самопроверка ------------------------------------------------------------------------

#: Глобалы `unit_inv.txt`, которые эти три функции читают. В образе они уже лежат со
#: значениями по умолчанию; шипнутый файл кладёт туда те же числа (проверено гейтом
#: `tests/logic_movepoints.rs`).
GTF1, GTF2, GTF3, GTF4 = 0x703F28, 0x703F2C, 0x703F30, 0x703F34
GAF, GDF = 0x703F38, 0x703F3C


def _selftest() -> int:
    """Три функции с независимо известным ответом.

    Проверяет сам харнесс, а не порт: если эти три расходятся с арифметикой, снятой руками с
    инструкций, значит сломано отображение или соглашение о кадре.
    """
    emu = Emulator()
    failures = 0

    # Шипнутые константы кладём явно: образ содержит компилированные умолчания, а игра
    # переписывает их из unit_inv.txt. Проверяем на тех же числах, что и порт.
    for address, value in (
        (GTF1, 7.0),
        (GTF2, 0.07),
        (GTF3, 10.0),
        (GTF4, 10.0),
        (GAF, 90.0),
        (GDF, 3.3),
    ):
        emu.set_f32(address, value)

    # 1. sub_5273C0 -- радиус разброса гранаты. Три ведущих call'а (получение ловкости)
    #    пропускаем: входим сразу после них, положив ловкость в eax.
    #    r = (GTF1 - (dex - GTF3) * GTF2) * dist / GTF4
    for dexterity, distance, expected in ((30, 6.0, 3.36), (10, 6.0, 4.2), (30, 3.0, 1.68)):
        got = emu.run(
            start=0x5273D9,
            stop=0x527432,
            regs={"eax": dexterity},
            stack=[0, distance],
            ret="xmm1_f32",
        )
        ok = abs(got - expected) < 1e-5
        failures += not ok
        print(
            f"{'ok  ' if ok else 'FAIL'} sub_5273C0 dex={dexterity} dist={distance}: "
            f"{got!r} (ждали {expected})"
        )

    # 2. Нижний зажим той же функции: невозможная в игре ловкость даёт отрицательную скобку,
    #    и оригинал отдаёт ровно 0.0 через [ebp+0xC].
    emu.run(
        start=0x5273D9,
        stop=0x52741B,
        regs={"eax": 200},
        stack=[0, 6.0],
        ret="xmm1_f32",
    )
    clamped = emu.get_f32(Emulator.argument(1))
    ok = clamped == 0.0
    failures += not ok
    print(f"{'ok  ' if ok else 'FAIL'} sub_5273C0 нижний зажим: {clamped!r} (ждали 0.0)")

    # 3. sub_510BE0 -- вещественный бросок ГПСЧ. Целиком, без пропусков: он не зовёт ничего,
    #    кроме sub_510E40, который тоже чистая арифметика.
    emu.set_i32(0x702B4C, 1)
    emu.run(start=0x510BE0, stop=0x510C11, ret="eax")
    state = emu.get_i32(0x702B4C)
    draw = emu.get_f32(Emulator.local_of_own_frame(4))
    ok_state = state == 48271
    failures += not ok_state
    print(f"{'ok  ' if ok_state else 'FAIL'} sub_510BE0 состояние: {state} (ждали 48271)")
    expected_draw = 48270.0 * (2.0**-31)
    ok_draw = abs(draw - expected_draw) < 1e-12
    failures += not ok_draw
    print(
        f"{'ok  ' if ok_draw else 'FAIL'} sub_510BE0 бросок: {draw!r} "
        f"(ждали {expected_draw!r})"
    )

    print("SELFTEST OK" if failures == 0 else f"SELFTEST FAILED: {failures}")
    return 1 if failures else 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default=None)
    parser.add_argument("--selftest", action="store_true")
    args = parser.parse_args()
    if args.selftest:
        return _selftest()
    parser.print_help()
    return 0


if __name__ == "__main__":
    sys.exit(main())
