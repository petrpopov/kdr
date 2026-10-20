//! Decode an Annex-B H.264 elementary stream to RGBA frames, exposed as `skin_ui::scene::FrameSource`.
//! Incremental: NAL units (split with `openh264::nal_units`) are fed one at a time; each pull
//! decodes until the next complete picture and converts YUV→RGBA. Playback advances by a fixed
//! frame period read from the transcode's `<clip>.fps` sidecar (raw Annex-B has no container
//! timing; the game's clips range 10..30 fps — default 15 when the sidecar is absent).
//!
//! Нативные размеры: перекодированный поток несёт паддинг до чётного (`pad=ceil(iw/2)*2`
//! в `tools/transcode_videos.sh` — bink1 95→96 и т.д.), а оригинал показывает клип поверхностью
//! ровно нативного размера {ДИЗ `sub_4F1D00`}. Источник читает заголовок исходного `<clip>.bik`
//! рядом с потоком и ОБРЕЗАЕТ каждый кадр до него; нет `.bik` — отдаёт размеры потока как есть.
use openh264::formats::YUVSource;
use skin_ui::scene::FrameSource;
use std::path::Path;
use std::time::Duration;

const DEFAULT_FPS: u32 = 15;

pub struct Openh264Source {
    decoder: openh264::decoder::Decoder,
    data: Vec<u8>,
    units: Vec<(usize, usize)>, // NAL unit byte ranges within `data` (incl. start codes)
    next_unit: usize,
    rgba: Vec<u8>,
    dims: (u32, u32),
    /// Нативные размеры из заголовка исходного `.bik` (нет файла — `None`).
    native: Option<(u32, u32)>,
    acc: Duration,               // time accumulator
    pub(crate) period: Duration, // 1/fps
    done: bool,
    have_frame: bool,
    loop_playback: bool,
}

impl Openh264Source {
    pub fn open(path: &Path) -> Option<Self> {
        let data = std::fs::read(path).ok()?;
        let units: Vec<(usize, usize)> = {
            let base = data.as_ptr() as usize;
            openh264::nal_units(&data)
                .map(|nal| {
                    let start = nal.as_ptr() as usize - base;
                    (start, start + nal.len())
                })
                .collect()
        };
        if units.is_empty() {
            return None;
        }
        let fps: u32 = std::fs::read_to_string(path.with_extension("fps"))
            .ok()
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(DEFAULT_FPS)
            .max(1);
        let native = std::fs::read(path.with_extension("bik"))
            .ok()
            .and_then(|hdr| bink_native_dims(&hdr));
        let decoder = openh264::decoder::Decoder::new().ok()?;
        Some(Self {
            decoder,
            data,
            units,
            next_unit: 0,
            rgba: Vec::new(),
            dims: (0, 0),
            native,
            acc: Duration::ZERO,
            period: Duration::from_micros(1_000_000 / fps as u64),
            done: false,
            have_frame: false,
            loop_playback: false,
        })
    }

    /// Builder: restart from the first NAL when the stream drains (menu decorations).
    pub fn looping(mut self, on: bool) -> Self {
        self.loop_playback = on;
        self
    }

    /// Период кадра по `<clip>.fps`.
    pub fn frame_period(&self) -> Duration {
        self.period
    }

    /// Decode NAL units until one produces a frame; fill `self.rgba`/`self.dims`.
    fn decode_next(&mut self) -> bool {
        // At most one wrap-around per call, so an undecodable stream can't spin forever.
        for _ in 0..2 {
            while self.next_unit < self.units.len() {
                let (s, e) = self.units[self.next_unit];
                self.next_unit += 1;
                if let Ok(Some(yuv)) = self.decoder.decode(&self.data[s..e]) {
                    let (dw, dh) = yuv.dimensions();
                    let (mut w, mut h) = (dw as u32, dh as u32);
                    self.rgba.resize((w * h * 4) as usize, 0);
                    yuv.write_rgba8(&mut self.rgba);
                    if let Some((nw, nh)) = self.native {
                        // Кроп только СУЖАЕТ: кривой заголовок не может расшить поток.
                        let (nw, nh) = (nw.min(w), nh.min(h));
                        crop_rgba(&mut self.rgba, w, h, nw, nh);
                        w = nw;
                        h = nh;
                    }
                    self.dims = (w, h);
                    self.have_frame = true;
                    return true;
                }
            }
            if self.loop_playback {
                // Clips start with SPS/PPS + IDR, so the decoder re-syncs from the top.
                self.next_unit = 0;
            } else {
                break;
            }
        }
        self.done = true;
        false
    }
}

/// Нативная ширина/высота из заголовка Bink 1 (`BIK` + тег версии): `u32le` по смещениям
/// 0x14/0x18 {ДАН: снято с `binks-kdr/bink1.bik` (95×52) и `Video/episode1.bik` (640×320)}.
/// `None` у мусора/обрезанного файла/нулевых размеров.
fn bink_native_dims(hdr: &[u8]) -> Option<(u32, u32)> {
    fn le32(b: &[u8]) -> u32 {
        u32::from_le_bytes([b[0], b[1], b[2], b[3]])
    }
    if hdr.len() < 0x1C || !hdr.starts_with(b"BIK") {
        return None;
    }
    let (w, h) = (le32(&hdr[0x14..0x18]), le32(&hdr[0x18..0x1C]));
    if w == 0 || h == 0 || w > 8192 || h > 8192 {
        return None;
    }
    Some((w, h))
}

/// Уплотнить RGBA-кадр `w × h` до `nw × nh` (паддинг справа/снизу — от ffmpeg `pad`).
fn crop_rgba(rgba: &mut Vec<u8>, w: u32, h: u32, nw: u32, nh: u32) {
    if nw > w || nh > h {
        return;
    }
    let (w, nw) = (w as usize, nw as usize);
    for y in 0..nh as usize {
        let (src, dst) = (y * w * 4, y * nw * 4);
        rgba.copy_within(src..src + nw * 4, dst);
    }
    rgba.truncate(nw * nh as usize * 4);
}

impl FrameSource for Openh264Source {
    fn next_rgba(&mut self, dt: Duration) -> Option<(&[u8], u32, u32)> {
        if self.done {
            return None;
        }
        self.acc += dt;
        // Decode the very first frame immediately; afterwards, one frame per `period`.
        if !self.have_frame || self.acc >= self.period {
            if self.acc >= self.period {
                self.acc -= self.period;
            }
            if !self.decode_next() {
                return None;
            }
            return Some((&self.rgba, self.dims.0, self.dims.1));
        }
        None
    }
    fn finished(&self) -> bool {
        self.done
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use skin_ui::scene::FrameSource;
    use std::time::Duration;
    /// Файл в папке игры ([`crate::testkit::game_dir`]); перекодированного `.h264` бывает не в
    /// каждой установке — тогда строка пропуска.
    fn in_game(relative: &str) -> std::path::PathBuf {
        crate::testkit::game_dir().join(relative)
    }
    fn clip() -> std::path::PathBuf {
        in_game("Video/intro.h264")
    }
    fn bink1() -> std::path::PathBuf {
        in_game("binks-kdr/bink1.h264")
    }
    #[test]
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    fn decodes_frames_with_stable_dimensions() {
        if !clip().exists() {
            crate::testkit::skip::no_data(clip().display());
            return;
        }
        let mut s = Openh264Source::open(&clip()).expect("open");
        let mut got = 0;
        let (mut w0, mut h0) = (0, 0);
        // pull ~20 frames at 15fps
        for _ in 0..40 {
            if let Some((buf, w, h)) = s.next_rgba(Duration::from_millis(66)) {
                assert_eq!(buf.len(), (w * h * 4) as usize);
                if got == 0 {
                    (w0, h0) = (w, h);
                } else {
                    assert_eq!((w, h), (w0, h0));
                }
                got += 1;
            }
            if s.finished() {
                break;
            }
        }
        assert!(got > 0, "decoded no frames");
    }
    #[test]
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    fn reads_fps_sidecar() {
        if !clip().exists() {
            crate::testkit::skip::no_data(clip().display());
            return;
        }
        // intro is 30fps → period ~33ms, not the 15fps default.
        let s = Openh264Source::open(&clip()).expect("open");
        assert_eq!(s.period, Duration::from_micros(1_000_000 / 30));
    }
    #[test]
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    fn looping_source_never_finishes() {
        if !clip().exists() {
            crate::testkit::skip::no_data(clip().display());
            return;
        }
        let mut s = Openh264Source::open(&clip()).expect("open").looping(true);
        // Drain more pulls than the clip has frames; a looping source must keep yielding.
        let mut got = 0;
        for _ in 0..500 {
            if s.next_rgba(Duration::from_millis(40)).is_some() {
                got += 1;
            }
            assert!(!s.finished());
        }
        assert!(got > 300, "looping source stalled (got {got})");
    }

    /// Синтетический заголовок Bink 1 по снятой с реальных файлов схеме: `BIK` + тег,
    /// `u32le` file_size, frame_count, largest_frame, fps, затем width @0x14, height @0x18.
    fn bik_header(fps: u32, w: u32, h: u32) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(b"BIKi");
        for v in [0xDEAD_BEEF_u32, 250, 0x514, fps, w, h] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b
    }
    /// Настоящие числа шипнутых файлов: `bink1.bik` — 95×52 (паддинг перекодирования 96),
    /// `episode1.bik` — 640×320 {ДАН, снято с заголовков}.
    #[test]
    fn bink_native_dims_reads_real_header_numbers() {
        assert_eq!(bink_native_dims(&bik_header(250, 95, 52)), Some((95, 52)));
        assert_eq!(
            bink_native_dims(&bik_header(15, 640, 320)),
            Some((640, 320))
        );
        assert_eq!(bink_native_dims(b"BIKb123"), None, "обрезанный файл");
        assert_eq!(bink_native_dims(b"not a bink header at all.."), None);
        assert_eq!(
            bink_native_dims(&bik_header(15, 0, 0)),
            None,
            "нулевые размеры"
        );
    }
    /// Кроп обязан съесть ровно паддинг: последний столбец/строку, добавленные ffmpeg `pad`.
    #[test]
    fn crop_rgba_strips_the_right_and_bottom_pad() {
        // 96×52, все пиксели красные, КРОМЕ паддинг-столбца x=95 (синий) и паддинг-строки y=51
        // у столбцов < 95 (зелёная). После кропа до 95×52 синих нет вовсе, длина -- 95*52*4.
        let (w, h, nw, nh) = (96u32, 52u32, 95u32, 51u32);
        let mut px = [255u8, 0, 0, 255].repeat((w * h) as usize); // всё красное
        let put = |px: &mut Vec<u8>, x: u32, y: u32, rgba: [u8; 4]| {
            let i = ((y * w + x) * 4) as usize;
            px[i..i + 4].copy_from_slice(&rgba);
        };
        for y in 0..h {
            put(&mut px, 95, y, [0, 0, 255, 255]); // паддинг-столбец
        }
        for x in 0..95 {
            put(&mut px, x, 51, [0, 255, 0, 255]); // паддинг-строка
        }
        crop_rgba(&mut px, w, h, nw, nh);
        assert_eq!(px.len(), (nw * nh * 4) as usize);
        assert_eq!(&px[0..4], &[255, 0, 0, 255], "(0,0) пережил кроп");
        assert_eq!(
            &px[px.len() - 4..],
            &[255, 0, 0, 255],
            "последний пиксель (94,50) -- красный: оба паддинга сняты"
        );
        assert!(
            !px.chunks(4)
                .any(|c| c == [0, 0, 255, 255] || c == [0, 255, 0, 255]),
            "паддинг-столбец и паддинг-строка обязаны исчезнуть"
        );
        // Кроп «наружу» ничего не делает.
        let mut same = vec![1u8; 16];
        crop_rgba(&mut same, 2, 2, 2, 2);
        assert_eq!(same.len(), 16);
    }
    /// Сквозной, env-gated: рядом с потоком лежит исходный `.bik` — источник обязан рапортовать
    /// НАТИВНЫЕ размеры (bink1: 95×52, а не 96×52 потока; intro: 800×600 без изменений).
    #[test]
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    fn native_dims_come_from_the_sibling_bik_header() {
        if !bink1().exists() || !clip().exists() {
            crate::testkit::skip::no_data("bink1.h264 / intro.h264");
            return;
        }
        let mut bink = Openh264Source::open(&bink1()).expect("open bink1");
        let (_, w, h) = bink
            .next_rgba(Duration::from_millis(66))
            .expect("первый кадр");
        assert_eq!(
            (w, h),
            (95, 52),
            "нативные размеры из bink1.bik, без паддинга"
        );
        let mut intro = Openh264Source::open(&clip()).expect("open intro");
        let (_, w, h) = intro
            .next_rgba(Duration::from_millis(66))
            .expect("первый кадр");
        assert_eq!((w, h), (800, 600), "чётные размеры кроп не трогает");
    }
}
