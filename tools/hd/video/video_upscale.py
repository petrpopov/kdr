#!/usr/bin/env python3
"""HD-ролики для KDRPort: BasicVSR++ «сжатие» (NTIRE21 track1, x1) -> lanczos xN -> AV1 + FLAC в Matroska.

Запуск:
    video_upscale.py <список.tsv> <корень kdrport_hd> [--reuse <другой корень kdrport_hd> ...]

Список (вывод `hd_sources --video`): первая строка `# <подкаталог игры>`, дальше
`логическое имя .bik<TAB>путь к .bik`.

Результат: `<корень>/<подкаталог>/<логическое имя без .bik>.mkv` и строка
`crc32<TAB>логическое имя .bik` в `<корень>/<подкаталог>/hd_manifest.txt` (опись общая
с картинками: читаем, сливаем, пишем с сортировкой по имени).

Договор с портом: Matroska; видео AV1 (SVT-AV1), 8 бит yuv420p (BT.601, ограниченный
диапазон), размер ровно N x оригинала (N = --scale, по умолчанию 2), число кадров ровно как
у .bik, ключевой кадр не реже раза в 2 с. Частота кадров ровно как у .bik: Matroska хранит
длительность кадра в наносекундах и метки в миллисекундах, поэтому точная рациональная
частота записана тегом дорожки KDR_FRAME_RATE (например 600/61). Звук: дорожки .bik
(Bink Audio), декодированные и сжатые без потерь во FLAC (s16) с исходной частотой и
числом каналов, той же длины; у роликов без звука — только видео.

Веса (в репозиторий не кладутся): basicvsr_plusplus_c128n25_ntire_decompress_track1_20210223-7b2eba02.pth,
https://download.openmmlab.com/mmediting/restorers/basicvsr_plusplus/basicvsr_plusplus_c128n25_ntire_decompress_track1_20210223-7b2eba02.pth
(OpenMMLab mmediting / mmagic, лицензия Apache-2.0); по умолчанию ищутся в `weights/` рядом со скриптом.
Сеть — `bvsrpp_net.py` рядом (ей нужен `rbvsr_net.py` с SPyNet и общими блоками).
"""
import argparse
import json
import math
import os
import shutil
import subprocess
import sys
import time
import zlib
from collections import deque
from fractions import Fraction
from pathlib import Path

import numpy as np
import torch
import torch.nn.functional as F

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from bvsrpp_net import load_bvsrpp  # noqa: E402

WEIGHTS = HERE / "weights" / "basicvsr_plusplus_c128n25_ntire_decompress_track1_20210223-7b2eba02.pth"
MIN_SIDE = 64      # BasicVSR++ без уменьшения на входе требует стороны >= 64
ALIGN = 4          # ... и кратные 4 (внутри уменьшает в 4 раза)
PIXEL_BUDGET = 30_000_000  # кадров_в_окне * W * H (с перекрытием); 62 кадра 800x600 на M3 Max 36 ГБ
PAD = 8            # перекрытие окон (кадров с каждой стороны)


def probe(path):
    j = json.loads(subprocess.check_output(
        ["ffprobe", "-v", "error", "-select_streams", "v:0", "-count_frames", "-show_entries",
         "stream=width,height,r_frame_rate,nb_read_frames", "-of", "json", str(path)],
        stdin=subprocess.DEVNULL))["streams"][0]
    return int(j["width"]), int(j["height"]), j["r_frame_rate"], int(j["nb_read_frames"])


def read_manifest(path):
    out = {}
    if path.exists():
        for line in path.read_text().splitlines():
            crc, _, rest = line.partition("\t")
            logical = rest.partition("\t")[0]
            if logical:
                out[logical] = crc
    return out


def update_manifest(path, logical, crc):
    """Перечитать опись (её же пишет обработка картинок), добавить строку, записать атомарно."""
    m = read_manifest(path)
    m[logical] = crc
    tmp = path.with_name(path.name + ".tmp")
    tmp.write_text("".join(f"{c}\t{lg}\n" for lg, c in sorted(m.items())))
    os.replace(tmp, path)


def out_path(root, logical):
    if (root / "objects").is_dir():
        for line in (root / "hd_manifest.txt").read_text().splitlines():
            fields = line.split("\t")
            if len(fields) == 3 and fields[1] == logical:
                sha = fields[2]
                if len(sha) == 64 and all(c in "0123456789abcdef" for c in sha):
                    return root / "objects" / (sha + ".mkv")
    return root / ((logical[:-4] if logical.lower().endswith(".bik") else logical) + ".mkv")


def audio_info(path):
    """[(sample_rate, channels, число сэмплов после декодирования)] по всем звуковым дорожкам."""
    j = json.loads(subprocess.check_output(
        ["ffprobe", "-v", "error", "-select_streams", "a", "-show_entries", "stream=sample_rate,channels",
         "-of", "json", str(path)], stdin=subprocess.DEVNULL))["streams"]
    out = []
    for i, st in enumerate(j):
        ch = int(st["channels"])
        raw = subprocess.run(["ffmpeg", "-nostdin", "-v", "error", "-i", str(path), "-map", f"0:a:{i}",
                              "-f", "s16le", "-acodec", "pcm_s16le", "-"],
                             stdin=subprocess.DEVNULL, capture_output=True, check=True).stdout
        out.append((int(st["sample_rate"]), ch, len(raw) // (2 * ch)))
    return out


def check_out(path, w, h, rate, frames, scale, audio):
    """Проверка договора. Возвращает список нарушений (пусто — всё верно)."""
    bad = []
    j = json.loads(subprocess.check_output(
        ["ffprobe", "-v", "error", "-count_frames", "-show_entries",
         "stream=codec_type,codec_name,width,height,r_frame_rate,nb_read_frames,pix_fmt:stream_tags:format=format_name",
         "-of", "json", str(path)], stdin=subprocess.DEVNULL))
    if "matroska" not in j["format"]["format_name"]:
        bad.append(f"контейнер {j['format']['format_name']}")
    vs = [s for s in j["streams"] if s["codec_type"] == "video"]
    if len(vs) != 1:
        return bad + [f"видеодорожек {len(vs)}"]
    s = vs[0]
    if s["codec_name"] != "av1":
        bad.append(f"кодек {s['codec_name']}")
    if s.get("pix_fmt") != "yuv420p":
        bad.append(f"pix_fmt {s.get('pix_fmt')}")
    if (int(s["width"]), int(s["height"])) != (scale * w, scale * h):
        bad.append(f"размер {s['width']}x{s['height']} != {scale*w}x{scale*h}")
    tag = {k.upper(): v for k, v in s.get("tags", {}).items()}.get("KDR_FRAME_RATE")
    if tag is None or Fraction(tag) != Fraction(rate):
        bad.append(f"тег KDR_FRAME_RATE {tag} != {rate}")
    if abs(Fraction(s["r_frame_rate"]) / Fraction(rate) - 1) > 1e-5:
        bad.append(f"частота {s['r_frame_rate']} != {rate}")
    if int(s["nb_read_frames"]) != frames:
        bad.append(f"кадров {s['nb_read_frames']} != {frames}")
    keys = subprocess.check_output(
        ["ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries", "packet=flags",
         "-of", "csv=p=0", str(path)], stdin=subprocess.DEVNULL).decode().split()
    gop = keyint(rate)
    last = None
    for i, f in enumerate(keys):
        if "K" in f:
            if last is None and i != 0:
                bad.append("первый кадр не ключевой")
            if last is not None and i - last > gop:
                bad.append(f"ключевые кадры {last}->{i} реже 2 с")
                break
            last = i
    if last is None:
        bad.append("нет ключевых кадров")
    elif len(keys) - last > gop:
        bad.append(f"хвост без ключевого кадра {len(keys) - last}")
    acodecs = [s["codec_name"] for s in j["streams"] if s["codec_type"] == "audio"]
    if any(c != "flac" for c in acodecs):
        bad.append(f"звук {acodecs}")
    got = audio_info(path)
    if got != audio:
        bad.append(f"звук (частота, каналы, сэмплы) {got} != {audio}")
    return bad


def keyint(rate):
    return max(1, math.floor(2 * Fraction(rate)))


class FrameReader:
    """Потоковое чтение кадров .bik в rgb24 (весь ролик в память не грузим)."""

    def __init__(self, src, w, h):
        self.w, self.h = w, h
        self.size = w * h * 3
        self.p = subprocess.Popen(["ffmpeg", "-nostdin", "-v", "error", "-i", str(src), "-map", "0:v:0",
                                   "-f", "rawvideo", "-pix_fmt", "rgb24", "-"],
                                  stdin=subprocess.DEVNULL, stdout=subprocess.PIPE)
        self.buf = {}
        self.next = 0
        self.eof = False

    def get(self, a, b):
        """Кадры [a, b) (b усечётся по концу ролика)."""
        while self.next < b and not self.eof:
            data = self.p.stdout.read(self.size)
            if len(data) < self.size:
                self.eof = True
                break
            self.buf[self.next] = np.frombuffer(data, np.uint8).reshape(self.h, self.w, 3)
            self.next += 1
        for k in [k for k in self.buf if k < a]:
            del self.buf[k]
        return [self.buf[i] for i in range(a, min(b, self.next))]

    def close(self):
        self.p.stdout.close()
        self.p.wait()


def encoder_cmd(w, h, rate, out, preset, crf, scale_n, extra_lossless=None):
    W2, H2 = scale_n * w, scale_n * h
    scale = (f"scale={W2}:{H2}:flags=lanczos+accurate_rnd+full_chroma_int"
             f":out_color_matrix=bt601:out_range=tv,format=yuv420p")
    color = ["-color_primaries", "smpte170m", "-color_trc", "smpte170m",
             "-colorspace", "smpte170m", "-color_range", "tv"]
    av1 = ["-c:v", "libsvtav1", "-preset", str(preset), "-crf", str(crf), "-g", str(keyint(rate)),
           "-svtav1-params", "irefresh-type=2:scd=0:enable-overlays=0", *color,
           "-fps_mode", "passthrough", "-an", "-f", "matroska", str(out)]
    cmd = ["ffmpeg", "-nostdin", "-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24",
           "-s", f"{w}x{h}", "-framerate", rate, "-i", "-"]
    if extra_lossless:
        cmd += ["-filter_complex", f"[0:v]{scale},split=2[a][b]",
                "-map", "[a]", *av1,
                "-map", "[b]", "-c:v", "ffv1", "-fps_mode", "passthrough", str(extra_lossless)]
    else:
        cmd += ["-vf", scale, *av1]
    return cmd


def mux_cmd(video, src, rate, out):
    """Видео копией + все звуковые дорожки .bik во FLAC (s16, исходные частота и каналы)."""
    return ["ffmpeg", "-nostdin", "-v", "error", "-y", "-i", str(video), "-i", str(src),
            "-map", "0:v:0", "-map", "1:a?", "-c:v", "copy", "-c:a", "flac", "-sample_fmt", "s16",
            "-metadata:s:v:0", f"KDR_FRAME_RATE={rate}", "-f", "matroska", str(out)]


def window_size(w, h):
    pw, ph = padded(w), padded(h)
    return max(12, min(300, PIXEL_BUDGET // (pw * ph) - 2 * PAD))


def padded(n):
    n = max(n, MIN_SIDE)
    return (n + ALIGN - 1) // ALIGN * ALIGN


def restore(model, dev, dt, src, w, h, total, enc_stdin, log):
    """BasicVSR++ «сжатие» x1 окнами с перекрытием; кадры уходят в кодировщик по порядку."""
    win = window_size(w, h)
    pw, ph = padded(w), padded(h)
    reader = FrameReader(src, w, h)
    written = 0
    t0 = time.time()
    s = 0
    while s < total:
        e = min(total, s + win)
        ws, we = max(0, s - PAD), min(total, e + PAD)
        frames = reader.get(ws, we)
        we = ws + len(frames)
        x = torch.from_numpy(np.stack(frames)).to(dev).permute(0, 3, 1, 2).to(dt).div_(255.)
        if (pw, ph) != (w, h):
            x = F.pad(x, (0, pw - w, 0, ph - h), mode="replicate")
        x = x.unsqueeze(0)
        if x.shape[1] == 1:  # одиночный кадр: сеть хочет хотя бы два
            x = torch.cat([x, x], 1)

        def on_frame(i, out):
            nonlocal written
            g = ws + i
            if s <= g < min(e, we):
                img = out[0, :, :h, :w].clamp(0, 1).mul(255.).round().to(torch.uint8).permute(1, 2, 0)
                enc_stdin.write(img.cpu().numpy().tobytes())
                written += 1

        model(x, on_frame)
        if dev.type == "mps":
            torch.mps.synchronize()
        el = time.time() - t0
        log(f"    {written}/{total} кадров, {el:.0f} с, {written / max(el, 1e-6):.2f} к/с")
        s = e
    reader.close()
    return written


def find_reuse(roots, crc):
    for r in roots:
        for man in Path(r).glob("*/hd_manifest.txt"):
            for logical, c in read_manifest(man).items():
                if c == crc and logical.lower().endswith(".bik"):
                    out = out_path(man.parent, logical)
                    if out.exists():
                        return out
    return None


def clean_appledouble(path):
    for p in Path(path).rglob("._*"):
        try:
            p.unlink()
        except OSError:
            pass


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("list", type=Path)
    ap.add_argument("dst", type=Path, help="корень kdrport_hd")
    ap.add_argument("--reuse", type=Path, action="append", default=[],
                    help="другой корень kdrport_hd: ролики с той же crc32 копируются оттуда")
    ap.add_argument("--only", default="", help="подстрока логического имени")
    ap.add_argument("--weights", type=Path, default=WEIGHTS)
    ap.add_argument("--scale", type=int, default=2, help="итоговый множитель (lanczos после сети)")
    ap.add_argument("--preset", type=int, default=5)
    ap.add_argument("--crf", type=int, default=20)
    ap.add_argument("--half", action="store_true", help="fp16 (быстрее, но не проверено на всех роликах)")
    ap.add_argument("--lossless-copy", type=Path, default=None,
                    help="(проверка качества) писать рядом ещё и ffv1 того же 2x yuv420p в этот каталог")
    ap.add_argument("--report", type=Path, default=None, help="дописывать строки отчёта (tsv)")
    a = ap.parse_args()

    lines = a.list.read_text().splitlines()
    assert lines[0].startswith("# "), "первая строка списка — # <подкаталог игры>"
    root = a.dst / lines[0][2:].strip()
    root.mkdir(parents=True, exist_ok=True)
    if (root / "objects").exists():
        ap.error("Это установленный объектный пак. Используйте его как --reuse, а не для записи.")
    manifest_path = root / "hd_manifest.txt"

    def log(msg):
        print(msg, flush=True)

    todo = []
    for line in lines[1:]:
        logical, _, src = line.partition("\t")
        if not logical or a.only.lower() not in logical.lower():
            continue
        crc = f"{zlib.crc32(Path(src).read_bytes()):08x}"
        if read_manifest(manifest_path).get(logical) == crc and out_path(root, logical).exists():
            continue
        todo.append((logical, Path(src), crc))
    log(f"{root}: к обработке {len(todo)} из {len(lines) - 1}")
    if not todo:
        return

    model = None
    dev = torch.device("mps" if torch.backends.mps.is_available() else "cpu")
    dt = torch.float16 if a.half else torch.float32
    failed = []
    for logical, src, crc in todo:
        w, h, rate, total = probe(src)
        with open(src, "rb") as f:
            hdr = f.read(44)
        if int.from_bytes(hdr[36:40], "little") & 0x00100000:
            log(f"  ВНИМАНИЕ: {logical} с альфа-каналом — альфа отбрасывается")
        out = out_path(root, logical)
        out.parent.mkdir(parents=True, exist_ok=True)
        tmp = out.with_name(out.stem + ".part.mkv")
        tmp_v = out.with_name(out.stem + ".part-video.mkv")
        audio = audio_info(src)
        t0 = time.time()
        how = "сеть"
        reuse = find_reuse([r for r in a.reuse if r.resolve() != a.dst.resolve()], crc)
        if reuse is not None:
            shutil.copyfile(reuse, tmp)
            how = f"копия {reuse}"
            log(f"  {logical}: та же crc {crc}, копирую {reuse}")
        else:
            log(f"  {logical}: {w}x{h} -> {a.scale*w}x{a.scale*h}, {rate}, {total} кадров, звук {audio}")
            if model is None:
                model = load_bvsrpp(str(a.weights), 128, 25, False).to(dev, dt)
            lossless = None
            if a.lossless_copy:
                a.lossless_copy.mkdir(parents=True, exist_ok=True)
                lossless = a.lossless_copy / (logical.replace("/", "__")[:-4] + ".mkv")
            with open(out.with_name(out.stem + ".enc.log"), "wb") as elog:
                enc = subprocess.Popen(encoder_cmd(w, h, rate, tmp_v, a.preset, a.crf, a.scale, lossless),
                                       stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, stderr=elog)
                with torch.inference_mode():
                    n = restore(model, dev, dt, src, w, h, total, enc.stdin, log)
                enc.stdin.close()
                rc = enc.wait()
            out.with_name(out.stem + ".enc.log").unlink(missing_ok=True)
            if rc == 0:
                rc = subprocess.run(mux_cmd(tmp_v, src, rate, tmp), stdin=subprocess.DEVNULL).returncode
            tmp_v.unlink(missing_ok=True)
            if rc != 0 or n != total:
                log(f"  ОШИБКА {logical}: кодировщик {rc}, кадров {n}/{total}")
                failed.append(logical)
                tmp.unlink(missing_ok=True)
                continue
        bad = check_out(tmp, w, h, rate, total, a.scale, audio)
        if bad:
            log(f"  ОШИБКА {logical}: договор нарушен: {'; '.join(bad)}")
            failed.append(logical)
            continue
        os.replace(tmp, out)
        update_manifest(manifest_path, logical, crc)
        clean_appledouble(root)
        el = time.time() - t0
        size = out.stat().st_size
        log(f"  готово {logical}: {el:.0f} с, {size / 1e6:.1f} МБ")
        if a.report:
            with open(a.report, "a") as r:
                r.write(f"{root.name}\t{logical}\t{w}x{h}\t{a.scale*w}x{a.scale*h}\t{rate}\t{total}\t{el:.0f}\t{size}\t{how}\n")
    clean_appledouble(root)
    if failed:
        log(f"НЕ СДЕЛАНО: {failed}")
        sys.exit(1)


if __name__ == "__main__":
    main()
