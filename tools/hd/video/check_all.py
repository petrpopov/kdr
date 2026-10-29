"""Проверка договора по всем HD-роликам: python check_all.py <список.tsv> <корень kdrport_hd> [...пары]"""
import sys, zlib
from pathlib import Path
from video_upscale import check_out, probe, audio_info, read_manifest, out_path
args = sys.argv[1:]; bad_total = 0; n = 0
for tsv, dst in zip(args[::2], args[1::2]):
    lines = Path(tsv).read_text().splitlines()
    root = Path(dst) / lines[0][2:].strip()
    man = read_manifest(root / 'hd_manifest.txt')
    pics = sum(1 for k in man if not k.lower().endswith('.bik'))
    print(f'{root}: строк картинок в описи {pics}')
    for line in lines[1:]:
        lg, _, src = line.partition('\t'); n += 1
        crc = f'{zlib.crc32(Path(src).read_bytes()):08x}'
        out = out_path(root, lg); bad = []
        if man.get(lg) != crc: bad.append(f'опись {man.get(lg)} != {crc}')
        if not out.exists(): bad.append('нет файла')
        else:
            w, h, rate, total = probe(src)
            bad += check_out(out, w, h, rate, total, 2, audio_info(src))
        leftovers = list(root.rglob('._*')) + list(root.rglob('*.part*'))
        print(f"  {'OK ' if not bad else 'ПЛОХО'} {lg} {'; '.join(bad)}")
        bad_total += bool(bad)
    if leftovers: print('  мусор:', leftovers[:5])
print(f'итого {n} роликов, с нарушениями {bad_total}')
