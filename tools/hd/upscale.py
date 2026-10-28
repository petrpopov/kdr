#!/usr/bin/env python3
"""HD-рескейл 2D-арта интерфейса в 4× (Upscayl) для слоя `kdrport_hd/<игра>/`.

Голубой RGB(0,255,255) в интерфейсе — ключ прозрачности. Перед апскейлом он
превращается в альфу, прозрачные пиксели заливаются цветом соседей (иначе модель
протащит голубую кайму на края), RGB и альфа масштабируются отдельно. На выходе —
32-битный TGA с настоящей альфой, ровно 4× оригинала, пути как в игре.

Сверка: HD уменьшается обратно в 4 раза и сравнивается с оригиналом (PSNR по
непрозрачным пикселям); ниже порога — в отчёт «посмотреть глазами».

    python3 tools/hd/upscale.py <корень исходников> <корень вывода> [--model M] [--only ПОДСТРОКА]

Корень исходников — распакованное дерево игры (`Pictures/...`); вывод кладётся с теми же
относительными путями, например в `$KDR_REMASTER_DIR/kdrport_hd/kdr`.
"""
import argparse, subprocess, sys, tempfile
from pathlib import Path
import numpy as np
from PIL import Image

UPSCAYL = Path("/Applications/Upscayl.app/Contents/Resources")
K = 4
KEY = np.array([0, 255, 255])
SUSPICIOUS_PSNR = 28.0


def load(path):
    im = Image.open(path)
    rgba = np.array(im.convert("RGBA"))
    has_alpha = im.mode == "RGBA" and (rgba[..., 3] != 0).any()
    keyed = (rgba[..., :3] == KEY).all(-1)
    alpha = rgba[..., 3].copy() if has_alpha else np.full(keyed.shape, 255, np.uint8)
    alpha[keyed] = 0
    return rgba[..., :3].astype(np.float32), alpha


def bleed(rgb, alpha, steps=64):
    """Заливка прозрачных пикселей средним цветом непрозрачных соседей."""
    rgb = rgb.copy()
    known = alpha > 0
    if known.all() or not known.any():
        return rgb
    for _ in range(steps):
        if known.all():
            break
        acc = np.zeros_like(rgb)
        cnt = np.zeros(known.shape, np.float32)
        for dy, dx in ((-1, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (1, 1), (-1, 1), (1, -1)):
            k = np.roll(known, (dy, dx), (0, 1))
            acc += np.roll(rgb, (dy, dx), (0, 1)) * k[..., None]
            cnt += k
        new = (~known) & (cnt > 0)
        rgb[new] = acc[new] / cnt[new][:, None]
        known |= new
    return rgb


def psnr(a, b, mask):
    d = ((a - b) ** 2)[mask]
    return 99.0 if d.size == 0 or d.mean() == 0 else 10 * np.log10(255 ** 2 / d.mean())


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("src", type=Path)
    ap.add_argument("dst", type=Path)
    ap.add_argument("--model", default="remacri-4x")
    ap.add_argument("--only", default="", help="подстрока относительного пути (без регистра)")
    args = ap.parse_args()

    files = sorted(p for p in args.src.rglob("*") if p.suffix.lower() == ".tga"
                   and args.only.lower() in str(p.relative_to(args.src)).lower())
    if not files:
        sys.exit("нет файлов")
    tmp = Path(tempfile.mkdtemp())
    ins, outs = tmp / "in", tmp / "out"
    ins.mkdir(); outs.mkdir()
    meta = {}
    for i, f in enumerate(files):
        rgb, alpha = load(f)
        Image.fromarray(bleed(rgb, alpha).round().clip(0, 255).astype(np.uint8)).save(ins / f"{i}.png")
        meta[i] = (f, rgb, alpha)
    # один запуск на весь каталог: модель грузится один раз
    subprocess.run([str(UPSCAYL / "bin/upscayl-bin"), "-i", str(ins), "-o", str(outs),
                    "-m", str(UPSCAYL / "models"), "-n", args.model, "-s", str(K), "-f", "png"],
                   check=True, capture_output=True)
    bad = []
    for i, (f, rgb, alpha) in meta.items():
        h, w = alpha.shape
        hd = np.array(Image.open(outs / f"{i}.png").convert("RGB"))
        assert hd.shape[:2] == (h * K, w * K), (f, hd.shape)
        a_hd = np.array(Image.fromarray(alpha).resize((w * K, h * K), Image.LANCZOS))
        out = args.dst / f.relative_to(args.src)
        out.parent.mkdir(parents=True, exist_ok=True)
        Image.fromarray(np.dstack([hd, a_hd]), "RGBA").save(out, compression="tga_rle")
        back = np.array(Image.fromarray(hd).resize((w, h), Image.BOX)).astype(np.float32)
        score = psnr(back, rgb, alpha > 0)
        if score < SUSPICIOUS_PSNR:
            bad.append((score, f.relative_to(args.src)))
    print(f"готово: {len(files)} файлов → {args.dst} (модель {args.model})")
    for score, rel in sorted(bad):
        print(f"  посмотреть глазами: {rel} (PSNR {score:.1f})")


if __name__ == "__main__":
    main()
