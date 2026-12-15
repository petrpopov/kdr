#!/usr/bin/env python3
"""HD-рескейл 2D-арта интерфейса в 4× (Upscayl) для слоя `kdrport_hd/<игра>/`.

Голубой RGB(0,255,255) в интерфейсе — ключ прозрачности. Перед апскейлом он
превращается в альфу, прозрачные пиксели заливаются цветом соседей (иначе модель
протащит голубую кайму на края), RGB и альфа масштабируются отдельно. На выходе —
32-битный TGA с настоящей альфой, ровно 4× оригинала, пути как в игре.

Сверка: HD уменьшается обратно в 4 раза и сравнивается с оригиналом (PSNR по
непрозрачным пикселям); ниже порога — в отчёт «посмотреть глазами».

    cargo run -p kdgame --release --example hd_sources -- <папка игры> > list.tsv
    python3 tools/hd/upscale.py list.tsv <папка игры>/kdrport_hd [--model M] [--only ПОДСТРОКА]

Список — какие файлы игра РЕАЛЬНО открывает (VFS порта: все паки, обновления, перевод 1.8);
собирать исходники из распакованных паков вручную нельзя (рамка меню ремастера лежит в
`kdr_scripts` и перекрывает рамку ВЗ того же размера). Вывод — `<корень>/<игра>/<логическое имя>`
и опись `<корень>/<игра>/hd_manifest.txt` (`crc32 оригинала<TAB>логическое имя`): порт берёт
HD-файл, только если сумма оригинала, который он открывает, совпала. Файл с той же суммой в описи
и готовым выводом пропускается — повторный прогон делает только новое и изменившееся.
Для сборки нескольких игр укажите одинаковый --cache <каталог>: повторные TGA с теми же
исходными байтами и моделью копируются без запуска сети. Не пишите в установленный пак.
"""
import argparse, hashlib, shutil, subprocess, sys, tempfile, zlib
from pathlib import Path
import numpy as np
from PIL import Image, ImageFilter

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


def scanlined(rgb):
    """Оригинал с «телевизионными» горизонтальными полосками (портреты, баннеры, превью карт):
    соседние строки различаются намного сильнее соседних столбцов."""
    g = rgb.mean(-1)
    if min(g.shape) < 4:
        return False
    v = np.abs(np.diff(g, axis=0)).mean()
    h = np.abs(np.diff(g, axis=1)).mean()
    return v > 1.8 * h and v > 10


SOFTEN_SIGMAS = (0.0, 0.6, 0.9, 1.2)


def soften_scanlines(hd, rgb):
    """Модель делает полоски жёстче оригинала. Лёгкое размытие: сила — та, при которой HD ближе
    всего к плавному (бикубическому) увеличению оригинала; оригиналу без нужды — 0."""
    h, w = rgb.shape[:2]
    ref = np.array(Image.fromarray(rgb.astype(np.uint8)).resize((w * K, h * K), Image.BICUBIC), np.float32)
    best, best_err = hd, None
    for sigma in SOFTEN_SIGMAS:
        cand = hd if sigma == 0 else np.array(
            Image.fromarray(hd).filter(ImageFilter.GaussianBlur(sigma)))
        err = ((cand.astype(np.float32) - ref) ** 2).mean()
        if best_err is None or err < best_err:
            best, best_err = cand, err
    return best


def psnr(a, b, mask):
    d = ((a - b) ** 2)[mask]
    return 99.0 if d.size == 0 or d.mean() == 0 else 10 * np.log10(255 ** 2 / d.mean())


def read_manifest(path):
    out = {}
    if path.exists():
        for line in path.read_text().splitlines():
            crc, _, logical = line.partition("\t")
            if logical:
                out[logical] = crc
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("list", type=Path, help="вывод примера hd_sources")
    ap.add_argument("dst", type=Path, help="корень kdrport_hd")
    ap.add_argument("--model", default="remacri-4x")
    ap.add_argument("--only", default="", help="подстрока логического имени (без регистра)")
    ap.add_argument("--redo-scanlined", action="store_true",
                    help="переделать картинки с полосками, даже если они уже готовы")
    ap.add_argument("--cache", type=Path, help="общий кэш TGA между играми по SHA-256 исходника и модели")
    args = ap.parse_args()

    lines = args.list.read_text().splitlines()
    assert lines[0].startswith("# "), "первая строка списка — # <игра>"
    root = args.dst / lines[0][2:].strip()
    manifest_path = root / "hd_manifest.txt"
    if (root / "objects").exists():
        ap.error("Это установленный объектный пак. Для сборки укажите отдельный каталог.")
    manifest = read_manifest(manifest_path)
    pending = {}
    copies = []
    cache = args.cache
    if cache:
        cache.mkdir(parents=True, exist_ok=True)
    todo = []
    for line in lines[1:]:
        logical, _, src = line.partition("\t")
        if args.only.lower() not in logical.lower():
            continue
        raw = Path(src).read_bytes()
        crc = f"{zlib.crc32(raw):08x}"
        if manifest.get(logical) == crc and (root / logical).exists():
            if not (args.redo_scanlined and scanlined(load(Path(src))[0])):
                continue
        if cache and not args.redo_scanlined:
            key = hashlib.sha256(f"v1:{args.model}:{K}:".encode() + raw).hexdigest()
            cached = cache / (key + ".tga")
            if cached.is_file() or cached in pending:
                copies.append((cached, logical, crc))
                continue
            pending[cached] = logical
        todo.append((logical, Path(src), crc))
    print(f"{root}: к обработке {len(todo)} из {len(lines) - 1}")
    if not todo and not copies:
        return
    with tempfile.TemporaryDirectory() as work:
        process(args, root, manifest_path, manifest, todo, pending, copies, Path(work))


def process(args, root, manifest_path, manifest, todo, pending, copies, tmp):
    ins, outs = tmp / "in", tmp / "out"
    ins.mkdir(); outs.mkdir()
    meta = {}
    for i, (logical, src, crc) in enumerate(todo):
        try:
            rgb, alpha = load(src)
        except Exception as error:
            print(f"  не читается: {logical} ({error})")
            continue
        Image.fromarray(bleed(rgb, alpha).round().clip(0, 255).astype(np.uint8)).save(ins / f"{i}.png")
        meta[i] = (logical, crc, rgb, alpha)
    # один запуск на весь список: модель грузится один раз
    if meta:
        subprocess.run([str(UPSCAYL / "bin/upscayl-bin"), "-i", str(ins), "-o", str(outs),
                    "-m", str(UPSCAYL / "models"), "-n", args.model, "-s", str(K), "-f", "png"],
                   check=True, capture_output=True)
    bad = []
    for i, (logical, crc, rgb, alpha) in meta.items():
        h, w = alpha.shape
        hd = np.array(Image.open(outs / f"{i}.png").convert("RGB"))
        assert hd.shape[:2] == (h * K, w * K), (logical, hd.shape)
        if scanlined(rgb):
            hd = soften_scanlines(hd, rgb)
        a_hd = np.array(Image.fromarray(alpha).resize((w * K, h * K), Image.LANCZOS))
        out = root / logical
        out.parent.mkdir(parents=True, exist_ok=True)
        Image.fromarray(np.dstack([hd, a_hd]), "RGBA").save(out, compression="tga_rle")
        manifest[logical] = crc
        back = np.array(Image.fromarray(hd).resize((w, h), Image.BOX)).astype(np.float32)
        score = psnr(back, rgb, alpha > 0)
        if score < SUSPICIOUS_PSNR:
            bad.append((score, logical))
    ready = {entry[0] for entry in meta.values()}
    for cached, logical in pending.items():
        if logical in ready:
            with tempfile.NamedTemporaryFile(dir=cached.parent, delete=False) as f:
                temp = Path(f.name)
            shutil.copyfile(root / logical, temp)
            temp.replace(cached)
    for cached, logical, crc in copies:
        if cached.exists():
            out = root / logical
            out.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(cached, out)
            manifest[logical] = crc
    manifest_path.write_text("".join(f"{crc}\t{logical}\n" for logical, crc in sorted(manifest.items())))
    print(f"готово: {len(meta)} через {args.model}, из кэша: {sum(c.is_file() for c, _, _ in copies)}")
    for score, logical in sorted(bad):
        print(f"  посмотреть глазами: {logical} (PSNR {score:.1f})")


if __name__ == "__main__":
    main()
