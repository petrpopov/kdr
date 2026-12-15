//! Счётчики цикла окна для разработчика: тиков логики и показанных кадров в секунду. Включаются `KDR_LOOP_STATS=1`, раз в секунду строка в stderr.

use std::time::{Duration, Instant};

/// Имя переменной окружения.
pub const ENV_VAR: &str = "KDR_LOOP_STATS";

/// Счётчик за текущую секунду.
#[derive(Debug)]
pub struct LoopStats {
    started: Instant,
    ticks: u32,
    presents: u32,
}

impl LoopStats {
    /// `Some`, если счётчики запрошены окружением.
    #[must_use]
    pub fn from_env() -> Option<Self> {
        std::env::var_os(ENV_VAR).map(|_| Self {
            started: Instant::now(),
            ticks: 0,
            presents: 0,
        })
    }

    /// Тик логики.
    pub fn tick(&mut self) {
        self.ticks += 1;
        self.flush();
    }

    /// Кадр подготовлен и показан.
    pub fn present(&mut self) {
        self.presents += 1;
    }

    fn flush(&mut self) {
        let elapsed = self.started.elapsed();
        if elapsed >= Duration::from_secs(1) {
            let secs = elapsed.as_secs_f64();
            eprintln!(
                "kdrport loop: тиков/с {:.1}, показов/с {:.1}",
                f64::from(self.ticks) / secs,
                f64::from(self.presents) / secs
            );
            self.started = Instant::now();
            self.ticks = 0;
            self.presents = 0;
        }
    }
}

/// Bounded CPU wall-time sample buffer, separate from the live counters.
/// Set `KDR_FRAME_PERF` to an output path; the TSV is written only on exit.
pub(crate) struct FramePerf {
    path: std::path::PathBuf,
    samples: Vec<PerfSpan>,
    pub(crate) tick: u64,
    shown: u64,
    unseen: u64,
    drops: u64,
    acquire_misses: u64,
}

struct PerfSpan {
    tick: u64,
    phase: &'static str,
    elapsed_ns: u128,
    size: (u32, u32),
}

impl FramePerf {
    pub(crate) fn from_env() -> Option<Self> {
        std::env::var_os("KDR_FRAME_PERF")
            .filter(|path| !path.is_empty())
            .map(|path| Self {
                path: path.into(),
                samples: Vec::with_capacity(65_536),
                tick: 0,
                shown: 0,
                unseen: 0,
                drops: 0,
                acquire_misses: 0,
            })
    }

    pub(crate) fn record(&mut self, phase: &'static str, started: Instant, size: (u32, u32)) {
        match phase {
            "shown_cpu" => self.shown += 1,
            "unseen_cpu" => self.unseen += 1,
            "acquire_miss" => self.acquire_misses += 1,
            _ => {}
        }
        if self.samples.len() < self.samples.capacity() {
            self.samples.push(PerfSpan {
                tick: self.tick,
                phase,
                elapsed_ns: started.elapsed().as_nanos(),
                size,
            });
        } else {
            self.drops += 1;
        }
    }

    pub(crate) fn write(self) -> std::io::Result<()> {
        use std::io::Write;
        let mut file = std::io::BufWriter::new(std::fs::File::create(self.path)?);
        writeln!(
            file,
            "# mode=window_cpu dt_ns={} os={} arch={} ticks={} shown={} unseen={} acquire_misses={} dropped_samples={}",
            crate::tick_clock::tick_period().as_nanos(),
            std::env::consts::OS,
            std::env::consts::ARCH,
            self.tick, self.shown, self.unseen, self.acquire_misses, self.drops
        )?;
        writeln!(file, "tick\tphase\telapsed_ns\twidth\theight")?;
        for sample in self.samples {
            writeln!(
                file,
                "{}\t{}\t{}\t{}\t{}",
                sample.tick, sample.phase, sample.elapsed_ns, sample.size.0, sample.size.1
            )?;
        }
        file.flush()
    }
}
