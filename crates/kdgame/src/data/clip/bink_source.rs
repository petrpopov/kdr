//! Ролик `.bik` напрямую (крейт `bink`), как `skin_ui::scene::FrameSource`.
//!
//! Кадры читаются с диска по одному (ролик в 120 МБ не грузится целиком). Темп — точная
//! частота из заголовка (`fps_num / fps_den`, например 1199/50 у `pub_logo` ВЗ); размер — родной
//! размер ролика, без паддинга, который требовалось срезать у перекодированного `.h264`.
use skin_ui::scene::FrameSource;
use std::path::Path;
use std::time::Duration;

pub struct BinkSource {
    video: bink::Video<std::io::BufReader<std::fs::File>>,
    rgba: Vec<u8>,
    dims: (u32, u32),
    acc: Duration,
    period: Duration,
    done: bool,
    have_frame: bool,
    loop_playback: bool,
}

impl BinkSource {
    /// `None` — файла нет, это не Bink 1 `BIKi` или заголовок битый (причина — в stderr).
    pub fn open(path: &Path) -> Option<Self> {
        if !path.is_file() {
            return None;
        }
        let video = match bink::Video::open(path) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("kdrport video: {}: {e}", path.display());
                return None;
            }
        };
        let h = video.header();
        let period = Duration::from_secs_f64(h.frame_seconds());
        let dims = (h.width, h.height);
        Some(Self {
            video,
            rgba: Vec::new(),
            dims,
            acc: Duration::ZERO,
            period,
            done: false,
            have_frame: false,
            loop_playback: false,
        })
    }

    /// Builder: по концу ролика начинать сначала (петли меню).
    pub fn looping(mut self, on: bool) -> Self {
        self.loop_playback = on;
        self
    }

    /// Период кадра по заголовку ролика.
    pub fn frame_period(&self) -> Duration {
        self.period
    }

    /// Родные размеры кадра.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn dimensions(&self) -> (u32, u32) {
        self.dims
    }

    fn decode_next(&mut self) -> bool {
        // Не больше одной перемотки за вызов: пустой ролик не зациклит игру.
        for _ in 0..2 {
            match self.video.next_frame() {
                Ok(true) => {
                    self.video.write_rgba(&mut self.rgba);
                    self.have_frame = true;
                    return true;
                }
                Ok(false) if self.loop_playback => self.video.rewind(),
                Ok(false) => break,
                Err(e) => {
                    // Битый кадр: ролик заканчивается здесь же, игра идёт дальше.
                    eprintln!("kdrport video: кадр {}: {e}", self.video.position());
                    break;
                }
            }
        }
        self.done = true;
        false
    }
}

impl FrameSource for BinkSource {
    fn next_rgba(&mut self, dt: Duration) -> Option<(&[u8], u32, u32)> {
        if self.done {
            return None;
        }
        self.acc += dt;
        // Первый кадр — сразу, дальше по одному на период.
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
