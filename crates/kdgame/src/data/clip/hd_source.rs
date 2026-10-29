//! HD-ролик (`kdrport_hd/.../<имя>.mkv`: AV1 + FLAC, крейт `hdclip`) как `skin_ui::scene::FrameSource`.
//!
//! Кадры декодирует фоновый поток и кладёт в очередь на несколько кадров: кадр сцены не ждёт
//! декодер. Темп тот же, что у Bink, — по накопленному времени тиков и точной частоте исходного
//! `.bik` (в Matroska частота хранится с округлением до наносекунды). Звук берётся из этого же
//! файла ([`HdSource::audio`]).
//!
//! Плотность кадра. Файл несёт кадр в 2 или 4 раза больше оригинала ([`HdSource::native_scale`]).
//! Холст получателя может быть плотнее или реже (меню в HD — в 4 раза, без HD — в 1): сцена просит
//! нужную плотность ([`FrameSource::set_output_scale`]), и поток-декодер сам приводит кадр к ней
//! (вверх — билинейно, вниз — усреднением блока), чтобы главный поток не делал этого в кадре.
use skin_ui::scene::{FramePixels, FrameSource};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, Sender, SyncSender, TryRecvError};
use std::sync::Arc;
use std::time::Duration;

/// Сколько готовых кадров ждёт в очереди (кадр 3200×2400 — 30 МБ).
const QUEUE_FRAMES: usize = 3;
/// Сколько ждать первого кадра при открытии.
const FIRST_FRAME_TIMEOUT: Duration = Duration::from_secs(5);

/// Готовый кадр: слова `0xAARRGGBB`, размер и плотность (пикселей кадра на пиксель оригинала).
struct Frame {
    px: Vec<u32>,
    width: u32,
    height: u32,
    scale: u32,
}

/// Что вернул поток-декодер.
type Item = Result<Frame, String>;

pub struct HdSource {
    frames: Receiver<Item>,
    recycle: Sender<Vec<u32>>,
    /// Последний показанный кадр.
    current: Frame,
    /// Он же байтами RGBA, для потребителей, которым нужны байты ([`FrameSource::next_rgba`]).
    rgba: Vec<u8>,
    /// Первый кадр, взятый при открытии, но ещё не показанный.
    first: Option<Frame>,
    /// Плотность кадров в файле.
    native_scale: u32,
    /// Просимая плотность (0 — как в файле).
    target: Arc<AtomicU32>,
    period: Duration,
    acc: Duration,
    have_frame: bool,
    done: bool,
    looping: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    path: PathBuf,
    has_audio: bool,
}

/// Потоки декодера: ядер хватает на пару кадров вперёд, но игре нужно оставить остальные.
fn decoder_threads() -> u32 {
    std::thread::available_parallelism()
        .map_or(2, |n| u32::try_from(n.get()).unwrap_or(2))
        .clamp(1, 4)
}

/// Можно ли привести кадр плотности `native` к `target` (целое отношение в любую сторону).
fn convertible(native: u32, target: u32) -> bool {
    target != 0
        && target != native
        && ((target > native && target.is_multiple_of(native))
            || (target < native && native.is_multiple_of(target)))
}

/// Привести пиксели `src` (`width × height`, плотность `native`) к плотности `target` в `out`; возвращает новый размер. `None` — приводить не нужно или нельзя (`out` не тронут).
fn resample_into(
    src: &[u32],
    (width, height): (u32, u32),
    native: u32,
    target: u32,
    out: &mut Vec<u32>,
) -> Option<(u32, u32)> {
    if !convertible(native, target) {
        return None;
    }
    let (w, h) = (width as usize, height as usize);
    if target > native {
        let k = (target / native) as usize;
        hdclip::resize::upscale_bilinear(src, w, h, k, out);
        Some((width * k as u32, height * k as u32))
    } else {
        let k = (native / target) as usize;
        if !w.is_multiple_of(k) || !h.is_multiple_of(k) {
            return None;
        }
        hdclip::resize::downscale_box(src, w, h, k, out);
        Some((width / k as u32, height / k as u32))
    }
}

/// [`resample_into`] для целого кадра: не вышло — кадр как есть.
fn convert(native: Frame, target: u32) -> Frame {
    let mut out = Vec::new();
    match resample_into(
        &native.px,
        (native.width, native.height),
        native.scale,
        target,
        &mut out,
    ) {
        Some((width, height)) => Frame {
            px: out,
            width,
            height,
            scale: target,
        },
        None => native,
    }
}

impl HdSource {
    /// Открыть `path`: разобрать заголовок и декодировать первый кадр. Кадр обязан быть `expected` (оригинал × `scale`). `period` — точный период кадра `.bik`. Причину отказа пишет в журнал; `None` — брать оригинал.
    pub fn open(path: &Path, expected: (u32, u32), scale: u32, period: Duration) -> Option<Self> {
        let warn = |why: &str| eprintln!("kdrport hd: {}: {why}; берётся оригинал", path.display());
        let mut video = match hdclip::mkv::VideoReader::open(path) {
            Ok(v) => v,
            Err(e) => {
                warn(&e.to_string());
                return None;
            }
        };
        let mut decoder = match hdclip::av1::Decoder::new(decoder_threads(), 2) {
            Ok(d) => d,
            Err(e) => {
                warn(&e.to_string());
                return None;
            }
        };
        let has_audio = hdclip::mkv::probe(path)
            .ok()
            .is_some_and(|i| i.audio.is_some());
        let (tx, frames) = std::sync::mpsc::sync_channel::<Item>(QUEUE_FRAMES);
        let (recycle, recycled) = std::sync::mpsc::channel::<Vec<u32>>();
        let looping = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        let target = Arc::new(AtomicU32::new(0));
        let config = video.config_obus().to_vec();
        let mut worker = Worker {
            tx,
            recycled,
            stop: stop.clone(),
            target: target.clone(),
            looping: looping.clone(),
            native_scale: scale,
        };
        std::thread::Builder::new()
            .name("hd-clip".into())
            .spawn(move || worker.run(&mut video, &mut decoder, &config))
            .ok()?;
        let mut source = Self {
            frames,
            recycle,
            current: Frame {
                px: Vec::new(),
                width: expected.0,
                height: expected.1,
                scale,
            },
            rgba: Vec::new(),
            first: None,
            native_scale: scale,
            target,
            period,
            acc: Duration::ZERO,
            have_frame: false,
            done: false,
            looping,
            stop,
            path: path.to_path_buf(),
            has_audio,
        };
        // Первый кадр сразу: проверка размера и страховка от битого файла.
        match source.frames.recv_timeout(FIRST_FRAME_TIMEOUT) {
            Ok(Ok(frame)) => {
                if (frame.width, frame.height) != expected {
                    warn(&format!(
                        "кадр {}x{}, ожидалось {}x{} (оригинал в {scale} раза больше)",
                        frame.width, frame.height, expected.0, expected.1
                    ));
                    return None;
                }
                source.first = Some(frame);
                Some(source)
            }
            Ok(Err(e)) => {
                warn(&e);
                None
            }
            Err(_) => {
                warn("первый кадр не пришёл");
                None
            }
        }
    }

    /// Builder: по концу ролика начинать сначала (петли меню).
    pub fn looping(self, on: bool) -> Self {
        self.looping.store(on, Ordering::Release);
        self
    }

    /// Период кадра (точный, от `.bik`).
    pub fn frame_period(&self) -> Duration {
        self.period
    }

    /// Плотность кадров в файле: 2 или 4.
    pub fn native_scale(&self) -> u32 {
        self.native_scale
    }

    /// Размер последнего кадра.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn dimensions(&self) -> (u32, u32) {
        (self.current.width, self.current.height)
    }

    /// Есть ли в файле звук.
    pub fn has_audio(&self) -> bool {
        self.has_audio
    }

    /// Звук ролика: свой читатель файла, независимый от кадров. `None` — звука нет или он не разбирается.
    pub fn audio(&self) -> Option<Box<dyn muffle::SampleStream>> {
        if !self.has_audio {
            return None;
        }
        match hdclip::mkv::AudioReader::open(&self.path) {
            Ok(Some(reader)) => Some(Box::new(MkvAudio(reader))),
            Ok(None) => None,
            Err(e) => {
                eprintln!(
                    "kdrport hd: {}: звук: {e}; ролик немой",
                    self.path.display()
                );
                None
            }
        }
    }

    fn take_next(&mut self) -> bool {
        let next = match self.first.take() {
            // Первый кадр пришёл в плотности файла: приводим здесь, один раз.
            Some(frame) => Ok(convert(frame, self.target.load(Ordering::Acquire))),
            None => match self.frames.try_recv() {
                Ok(item) => item,
                Err(TryRecvError::Empty) => return false,
                Err(TryRecvError::Disconnected) => {
                    self.done = true;
                    return false;
                }
            },
        };
        match next {
            Ok(frame) => {
                let old = std::mem::replace(&mut self.current, frame);
                if !old.px.is_empty() {
                    let _ = self.recycle.send(old.px);
                }
                self.have_frame = true;
                true
            }
            Err(e) => {
                // Битый кадр: ролик заканчивается здесь же, игра идёт дальше.
                eprintln!("kdrport hd: {}: {e}", self.path.display());
                self.done = true;
                false
            }
        }
    }
}

impl Drop for HdSource {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

impl HdSource {
    /// Сдвинуть воспроизведение на `dt`; `Some` — на текущее место лёг новый кадр.
    fn advance(&mut self, dt: Duration) -> Option<()> {
        if self.done {
            return None;
        }
        self.acc += dt;
        // Первый кадр — сразу, дальше по одному на период. Кадра в очереди нет — ждём его, не теряя накопленное время.
        if !self.have_frame || self.acc >= self.period {
            let was_due = self.acc >= self.period;
            if !self.take_next() {
                return None;
            }
            if was_due {
                self.acc -= self.period;
            }
            return Some(());
        }
        None
    }
}

impl FrameSource for HdSource {
    fn next_rgba(&mut self, dt: Duration) -> Option<(&[u8], u32, u32)> {
        self.advance(dt)?;
        self.rgba.clear();
        self.rgba.extend(
            self.current
                .px
                .iter()
                .flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, (p >> 24) as u8]),
        );
        Some((&self.rgba, self.current.width, self.current.height))
    }
    fn next_pixels(&mut self, dt: Duration) -> Option<(FramePixels<'_>, u32, u32, u32)> {
        self.advance(dt)?;
        let frame = &self.current;
        Some((
            FramePixels::Argb(&frame.px),
            frame.width,
            frame.height,
            frame.scale,
        ))
    }
    fn finished(&self) -> bool {
        self.done
    }
    fn scale(&self) -> u32 {
        self.current.scale
    }
    fn set_output_scale(&mut self, scale: u32) {
        self.target.store(scale, Ordering::Release);
    }
}

/// Поток-декодер: пакеты → кадры RGBA нужной плотности в очередь.
struct Worker {
    tx: SyncSender<Item>,
    recycled: Receiver<Vec<u32>>,
    stop: Arc<AtomicBool>,
    target: Arc<AtomicU32>,
    looping: Arc<AtomicBool>,
    native_scale: u32,
}

impl Worker {
    /// Отдать кадр, декодированный в `work`, в очередь, приведя к просимой плотности; `work` после вызова годится для следующего кадра. `false` — получателя больше нет.
    fn send(&self, work: &mut Vec<u32>, info: hdclip::av1::FrameInfo) -> bool {
        if self.stop.load(Ordering::Acquire) {
            return false;
        }
        let mut out = self.recycled.try_recv().unwrap_or_default();
        let target = self.target.load(Ordering::Acquire);
        let size = (info.width, info.height);
        let frame = match resample_into(work, size, self.native_scale, target, &mut out) {
            Some((width, height)) => Frame {
                px: out,
                width,
                height,
                scale: target,
            },
            None => {
                // Кадр уходит как есть: он в `work`, а `work` занимает свободный буфер.
                std::mem::swap(work, &mut out);
                Frame {
                    px: out,
                    width: info.width,
                    height: info.height,
                    scale: self.native_scale,
                }
            }
        };
        self.tx.send(Ok(frame)).is_ok()
    }

    fn fail(&self, error: &hdclip::Error) {
        let _ = self.tx.send(Err(error.to_string()));
    }

    fn run(
        &mut self,
        video: &mut hdclip::mkv::VideoReader,
        decoder: &mut hdclip::av1::Decoder,
        config: &[u8],
    ) {
        let mut sent = 0u64;
        // OBU последовательности из `av1C` — декодеру до первого пакета (результат не нужен).
        let mut scratch = Vec::new();
        if !config.is_empty() {
            let _ = decoder.decode_argb(config, &mut scratch);
        }
        let mut buf = Vec::new();
        loop {
            if self.stop.load(Ordering::Acquire) {
                return;
            }
            let packet = match video.next_packet() {
                Ok(Some(p)) => p,
                Ok(None) => {
                    // Конец файла: забрать застрявшие в кадровых потоках кадры.
                    loop {
                        match decoder.drain_argb(&mut buf) {
                            Ok(Some(info)) => {
                                sent += 1;
                                if !self.send(&mut buf, info) {
                                    return;
                                }
                            }
                            Ok(None) => break,
                            Err(e) => {
                                self.fail(&e);
                                return;
                            }
                        }
                    }
                    if !self.looping.load(Ordering::Acquire) || sent == 0 {
                        return;
                    }
                    decoder.flush();
                    if let Err(e) = video.rewind() {
                        self.fail(&e);
                        return;
                    }
                    if !config.is_empty() {
                        let _ = decoder.decode_argb(config, &mut scratch);
                    }
                    continue;
                }
                Err(e) => {
                    self.fail(&e);
                    return;
                }
            };
            match decoder.decode_argb(packet, &mut buf) {
                Ok(Some(info)) => {
                    sent += 1;
                    if !self.send(&mut buf, info) {
                        return;
                    }
                }
                Ok(None) => {}
                Err(e) => {
                    self.fail(&e);
                    return;
                }
            }
        }
    }
}

/// Звук HD-ролика как поток отсчётов для `muffle`.
struct MkvAudio(hdclip::mkv::AudioReader);

impl muffle::SampleStream for MkvAudio {
    fn format(&self) -> Option<muffle::AudioFormat> {
        let f = self.0.format();
        Some(muffle::AudioFormat {
            rate: f.rate,
            channels: f.channels,
        })
    }
    fn next_chunk(&mut self) -> Result<Option<Vec<f32>>, String> {
        self.0.next_chunk().map_err(|e| e.to_string())
    }
}
