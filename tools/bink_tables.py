#!/usr/bin/env python3
"""Снять постоянные таблицы Bink 1 из binkw32.dll игры и напечатать `crates/bink/src/tables.rs`.

Таблицы — данные самой библиотеки RAD, которую игра везёт рядом с exe (`binkw32.dll`
ремастера и ВЗ, md5 14041a789fc9f4ca6d04dcc78fd80262). Смещения — файловые, сняты вручную
(поиск известного порядка обхода 0,1,8,9,2,3,... и соседних массивов), проверены сверкой
декодера с эталоном. Запуск:

    python3 tools/bink_tables.py /Volumes/T7/Games/ParadiseCrackedRemaster/binkw32.dll \
        > crates/bink/src/tables.rs
"""
import hashlib
import struct
import sys

MD5 = "14041a789fc9f4ca6d04dcc78fd80262"
SCAN = 0x3AE00          # 64 байта: порядок обхода коэффициентов DCT
PATTERNS = 0x3AE48      # 16 × 64 байта: порядки обхода блока «серия»
TREE_LENS = 0x3B250     # 16 × 16 байт: длины кодов 16 деревьев Хаффмана
TREE_CODES = 0x3B358    # 16 × 16 байт: сами коды (младший бит идёт первым)
INTRA_QUANT = 0x36D80   # 16 × 64 u32: множители деквантования внутрикадровых блоков
INTER_QUANT = 0x38DC0   # 16 × 64 u32: то же для межкадровых блоков
AUDIO_RLE = 0x4CF40     # 16 байт: длины серий звука (в восьмёрках коэффициентов)
CRIT_FREQS = 0x4CF54    # u32 до нуля: границы частотных полос звука, Гц


def main() -> None:
    data = open(sys.argv[1], "rb").read()
    digest = hashlib.md5(data).hexdigest()
    if digest != MD5:
        sys.exit(f"ожидалась binkw32.dll с md5 {MD5}, получена {digest}")

    def u8s(off, n):
        return list(data[off:off + n])

    def u32s(off, n):
        return list(struct.unpack_from(f"<{n}I", data, off))

    crit = []
    off = CRIT_FREQS
    while True:
        (v,) = struct.unpack_from("<I", data, off)
        if v == 0:
            break
        crit.append(v)
        off += 4

    out = []
    w = out.append
    w("//! Постоянные таблицы Bink 1. СГЕНЕРИРОВАНО `tools/bink_tables.py` из `binkw32.dll` игры")
    w(f"//! (md5 {MD5}); руками не править. {{ДАН}}: смещения в файле указаны у каждой таблицы.")
    w("")

    def arr_u8(name, off, n, doc):
        w(f"/// {doc} {{ДАН `binkw32.dll` +0x{off:X}}}")
        w(f"pub const {name}: [u8; {n}] = {u8s(off, n)};")
        w("")

    def arr2(name, ty, off, rows, cols, doc, reader):
        w(f"/// {doc} {{ДАН `binkw32.dll` +0x{off:X}}}")
        w(f"pub const {name}: [[{ty}; {cols}]; {rows}] = [")
        step = cols * (4 if ty == "u32" else 1)
        for r in range(rows):
            vals = reader(off + r * step, cols)
            if ty == "u32":
                w("    [" + ", ".join(f"0x{v:06X}" for v in vals) + "],")
            else:
                w(f"    {vals},")
        w("];")
        w("")

    arr_u8("SCAN", SCAN, 64, "Порядок обхода коэффициентов 8×8 (индекс в порядке чтения → позиция в блоке).")
    arr2("PATTERNS", "u8", PATTERNS, 16, 64, "Шестнадцать порядков обхода блока «серия».", u8s)
    arr2("TREE_LENS", "u8", TREE_LENS, 16, 16, "Длины кодов шестнадцати деревьев Хаффмана (символ i — i-й код).", u8s)
    arr2("TREE_CODES", "u8", TREE_CODES, 16, 16, "Коды деревьев Хаффмана, младший бит читается первым.", u8s)
    arr2("INTRA_QUANT", "u32", INTRA_QUANT, 16, 64,
         "Множители деквантования внутрикадровых блоков: 16 уровней × 64 позиции В ПОРЯДКЕ БЛОКА (не обхода).", u32s)
    arr2("INTER_QUANT", "u32", INTER_QUANT, 16, 64,
         "Множители деквантования межкадровых блоков, раскладка как у [`INTRA_QUANT`].", u32s)
    arr_u8("AUDIO_RLE", AUDIO_RLE, 16, "Длины серий звука в группах по 8 коэффициентов.")
    w(f"/// Границы критических полос звука, Гц (список до нуля). {{ДАН `binkw32.dll` +0x{CRIT_FREQS:X}}}")
    w(f"pub const CRITICAL_FREQS: [u32; {len(crit)}] = {crit};")
    print("\n".join(out))


if __name__ == "__main__":
    main()
