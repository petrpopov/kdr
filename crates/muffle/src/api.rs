//! The public contract (≙ the 12 exports of Muffle::ISound + the unexported
//! virtuals kdgame calls through the vtable: master volume, listener update).
//! Process singleton like the original (`dword_10060874` + atexit) — ours is a
//! `Mutex<Option<Sound>>` with explicit shutdown, accessed via `Sound::with`.

use crate::backend::{Backend, BackendError};
use crate::emitter::Emitter;
use crate::kernel::{FileSource, Kernel};
use crate::math::Listener;
use crate::mixer::{Command, Mixer};
use crate::script::ParseError;
use crate::theme::ThemeManager;
use crate::voice::Voice;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Condvar, Mutex};

static INSTANCE: Mutex<Option<Sound>> = Mutex::new(None);

/// Идёт ли подъём звука в фоне ([`Sound::init_in_background`]); пока `true`, все входы синглтона
/// ждут: первое обращение игры к звуку встаёт за готовым движком, а не видит «звука нет».
static BOOTING: (Mutex<bool>, Condvar) = (Mutex::new(false), Condvar::new());

thread_local! {
    /// Этот поток и есть фоновый подъём: ему ждать самого себя нельзя.
    static IS_BOOTER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Ждёт конца фонового подъёма (если он идёт и вызывает не сам он).
fn wait_ready() {
    if IS_BOOTER.with(std::cell::Cell::get) {
        return;
    }
    let (flag, ready) = &BOOTING;
    let mut booting = flag.lock().unwrap_or_else(|e| e.into_inner());
    while *booting {
        booting = ready.wait(booting).unwrap_or_else(|e| e.into_inner());
    }
}

/// Снимает флаг подъёма и будит ждущих — и при панике задания.
struct BootDone;

impl Drop for BootDone {
    fn drop(&mut self) {
        let (flag, ready) = &BOOTING;
        *flag.lock().unwrap_or_else(|e| e.into_inner()) = false;
        ready.notify_all();
    }
}

pub struct Sound {
    kernel: Kernel,
    themes: ThemeManager,
    backend: Box<dyn Backend>,
    /// Диагностическая тень громкостей групп: последнее, что порт СКАЗАЛ mixer'у
    /// (`SetGroupVolume`; класс швов — мерь решение). Смесью это не является:
    /// фактический звук проверяется блоком захвата в тестах. Умолчание слотов mixer'а — 1.0.
    group_gains: [f32; crate::mixer::GROUP_SLOTS],
}

impl Sound {
    /// Запускает `job` (открытие устройства, [`Sound::init`], загрузка скриптов) в фоновом потоке.
    /// Флаг подъёма ставится ДО возврата, поэтому любой последующий `with`/`is_initialized`/
    /// `init`/`shutdown` из другого потока дожидается конца `job`; внутри `job` синглтон доступен
    /// как обычно. Поток не создался — `job` идёт здесь же, синхронно.
    pub fn init_in_background(job: impl FnOnce() + Send + 'static) {
        {
            let mut booting = BOOTING.0.lock().unwrap_or_else(|e| e.into_inner());
            if *booting {
                drop(booting);
                wait_ready();
                booting = BOOTING.0.lock().unwrap_or_else(|e| e.into_inner());
            }
            *booting = true;
        }
        let job = Arc::new(Mutex::new(Some(job)));
        let worker = Arc::clone(&job);
        let spawned = std::thread::Builder::new()
            .name("muffle-boot".into())
            .spawn(move || {
                let _done = BootDone;
                IS_BOOTER.with(|flag| flag.set(true));
                let taken = worker.lock().unwrap_or_else(|e| e.into_inner()).take();
                if let Some(job) = taken {
                    job();
                }
            });
        if spawned.is_err() {
            let taken = job.lock().unwrap_or_else(|e| e.into_inner()).take();
            IS_BOOTER.with(|flag| flag.set(true));
            let _done = BootDone;
            if let Some(job) = taken {
                job();
            }
            IS_BOOTER.with(|flag| flag.set(false));
        }
    }

    /// ≙ ISound::initInstance(SndServices*). Errors if already initialized
    /// or the backend can't start.
    pub fn init(
        mut backend: Box<dyn Backend>,
        files: Arc<dyn FileSource>,
    ) -> Result<(), BackendError> {
        wait_ready();
        let mut g = INSTANCE.lock().expect("mutex poisoned: a holder panicked");
        if g.is_some() {
            return Err(BackendError("muffle already initialized".into()));
        }
        let device = backend.format();
        let (tx, rx) = channel::<Command>();
        let mut mixer = Mixer::new(rx);
        backend.start(Box::new(move |out| mixer.render(out)))?;
        let kernel = Kernel::new(tx, files, device);
        *g = Some(Sound {
            kernel,
            themes: ThemeManager::new(),
            backend,
            group_gains: [1.0; crate::mixer::GROUP_SLOTS],
        });
        Ok(())
    }

    /// ≙ ISound::isInitialized().
    pub fn is_initialized() -> bool {
        wait_ready();
        INSTANCE
            .lock()
            .expect("mutex poisoned: a holder panicked")
            .is_some()
    }

    /// ≙ ISound::shutInstance().
    pub fn shutdown() {
        wait_ready();
        if let Some(mut s) = INSTANCE
            .lock()
            .expect("mutex poisoned: a holder panicked")
            .take()
        {
            s.themes.stop();
            s.backend.stop();
        }
    }

    /// ≙ ISound::instance() — run `f` against the singleton if initialized.
    /// (A `&'static` accessor can't be borrowed out of a Mutex — idiomatic
    /// replacement, noted in portmap.json.)
    pub fn with<R>(f: impl FnOnce(&mut Sound) -> R) -> Option<R> {
        wait_ready();
        INSTANCE
            .lock()
            .expect("mutex poisoned: a holder panicked")
            .as_mut()
            .map(f)
    }

    // ---- instance methods (the ISound methods + unexported virtuals) ----

    /// Load a `.seng` source into the script DB (the original lazy-loads on
    /// first miss; we load explicitly at init).
    pub fn load_script(&mut self, src: &str) -> Result<usize, ParseError> {
        self.kernel.load_script(src)
    }

    /// ≙ emitSound(name, vol).
    pub fn emit_sound(&mut self, name: &str, vol: f32) {
        self.kernel.emit_sound(name, "", vol);
    }

    /// ≙ emitSound(name, variant, vol); empty variant falls back to the default.
    pub fn emit_sound_variant(&mut self, name: &str, variant: &str, vol: f32) {
        self.kernel.emit_sound(name, variant, vol);
    }

    /// ≙ createEmitter(name).
    pub fn create_emitter(&mut self, name: &str) -> Option<Emitter> {
        self.kernel.create_emitter(name, "")
    }

    /// ≙ createEmitter(name, variant).
    pub fn create_emitter_variant(&mut self, name: &str, variant: &str) -> Option<Emitter> {
        self.kernel.create_emitter(name, variant)
    }

    /// Theme (music) entry — ThemeManager semantics (one active, crossfade).
    pub fn play_theme(&mut self, name: &str) -> bool {
        self.themes.play(&self.kernel, name)
    }

    /// ≙ `sub_558C60`'s call to `ISound` slot +32 (`0x558D80` area): the theme GROUP names
    /// the `music.seng` block (`"THEME"` — its `repeat; no3D` shape), the VARIANT names the
    /// concrete file (`sounds/themes/*.ogg` out of `Themes.txt`). Same crossfade semantics
    /// as [`Self::play_theme`].
    pub fn play_theme_variant(&mut self, name: &str, variant: &str) -> bool {
        self.themes.play_variant(&self.kernel, name, variant)
    }

    pub fn stop_theme(&mut self) {
        self.themes.stop();
    }

    pub fn theme_playing(&self) -> bool {
        self.themes
            .current()
            .map(|s| s.is_playing())
            .unwrap_or(false)
    }

    /// Диагностический шов (класс швов): имя блока СЕЙЧАС играющей темы —
    /// `"MAINMENU"`, `"CREDITS"`, `"THEME"`; `None` — тишина. Решение, а не звук.
    #[must_use]
    pub fn debug_theme_name(&self) -> Option<String> {
        self.themes.current_name().map(str::to_owned)
    }

    /// Unexported ISound virtuals kdgame uses (master volume get/set, update).
    pub fn set_master_volume(&mut self, g: f32) {
        let _ = self.kernel.tx().send(Command::SetMaster(g));
    }

    /// ≙ `ISound` slot +40 (`sub_40CF50`): the stored volume of one group. The original's
    /// option sliders land here per key — `musicvol` → group 1 (music), scaled `vol*0.01`
    /// ({ДИЗ 0x480C74} multiply by the `0.01` float at `0x6822EC`) — BEFORE this call.
    /// Gain 1.0 is the default; the group's voices compose it with their own volumes.
    pub fn set_group_volume(&mut self, group: usize, gain: f32) {
        if let Some(slot) = self.group_gains.get_mut(group) {
            *slot = gain;
        }
        let _ = self
            .kernel
            .tx()
            .send(Command::SetGroupVolume { group, gain });
    }

    /// Диагностический шов (класс швов): громкость группы, последняя отданная mixer'у
    /// через [`Self::set_group_volume`]. Не состояние смесителя, а решение вызывающего —
    /// фактический звук мерится блоком захвата (`backends::CaptureBackend`).
    #[must_use]
    pub fn group_volume(&self, group: usize) -> f32 {
        self.group_gains.get(group).copied().unwrap_or(1.0)
    }

    pub fn set_listener(&mut self, l: Listener) {
        let _ = self.kernel.tx().send(Command::SetListener(l));
    }

    /// ≙ `ISound` slot 13 (`muffle.dll:0x10016F10`): silence or restore one group.
    ///
    /// The original's slot 13 takes `(id, muted)` where `muted = (on == 0)`.
    /// The three ids the curtain uses are `3, 5, 2` (see `CURTAIN_SOUND_GROUPS`).
    pub fn set_group_muted(&mut self, group: usize, muted: bool) {
        let _ = self
            .kernel
            .tx()
            .send(Command::SetGroupMuted { group, muted });
    }

    /// Односеансный поток произвольного файла — дорожка ролика; `None` — файла нет (ролик немой). У
    /// оригинала звук `.bik` играет сам Bink своим DirectSound-буфером МИМО `ISound`, поэтому голос
    /// заводится ВНЕ дерева групп (`usize::MAX`): ни мастер, ни группы, ни мьюты не действуют;
    /// полная громкость, без зацикливания и 3D. Файл — сам `.bik` (Bink Audio разбирает крейт
    /// `bink`) или `.ogg` старой перекодировки.
    pub fn play_stream_once(&mut self, file: &str) -> Option<StreamHandle> {
        let (source, ctl) = self.kernel.spawn_stream(file, false)?;
        self.start_stream_voice(source, ctl)
    }

    /// То же для готового источника отсчётов: звук HD-ролика, который декодирует вызывающий (`label` — для сообщений об ошибках). Голос заводится так же, как у [`Self::play_stream_once`].
    pub fn play_pcm_once(
        &mut self,
        label: &str,
        source: Box<dyn crate::pcm::SampleStream>,
    ) -> Option<StreamHandle> {
        let (source, ctl) = self.kernel.spawn_pcm_stream(label, source)?;
        self.start_stream_voice(source, ctl)
    }

    fn start_stream_voice(
        &mut self,
        source: crate::pcm::ChunkSource,
        ctl: crate::kernel::StreamCtl,
    ) -> Option<StreamHandle> {
        let live = Arc::new(std::sync::atomic::AtomicUsize::new(1));
        let voice = Voice::new(
            self.kernel.next_id(),
            None,
            Box::new(source),
            1.0,
            false, // ролик играет один раз
            None,  // мимо 3D
            Some(live.clone()),
            self.kernel.device().rate,
            // ВНЕ дерева групп: как Bink мимо ISound — ни мастера, ни категорий
            usize::MAX,
        );
        let voice_id = voice.id;
        if self.kernel.tx().send(Command::Add(voice)).is_err() {
            return None;
        }
        Some(StreamHandle {
            voice_id,
            tx: self.kernel.tx(),
            ctl,
            live,
        })
    }
}

/// Ручка односеансного потока из [`Sound::play_stream_once`]: стоп и живость.
pub struct StreamHandle {
    voice_id: u64,
    tx: Sender<Command>,
    ctl: crate::kernel::StreamCtl,
    live: Arc<std::sync::atomic::AtomicUsize>,
}

impl StreamHandle {
    /// Мгновенный срез (скип ролика не кроссфейдит).
    pub fn stop(&self) {
        self.ctl.stop();
        let _ = self.tx.send(Command::Stop {
            voice: self.voice_id,
            fade: 0.0,
        });
    }

    /// Жив ли поток (голос ещё не доиграл и не остановлен).
    #[must_use]
    pub fn is_playing(&self) -> bool {
        use std::sync::atomic::Ordering;
        self.live.load(Ordering::Acquire) > 0
    }
}

impl Drop for StreamHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backends::CaptureBackend;
    use crate::pcm::AudioFormat;

    /// Аудио-риг без .seng: голый файл в temp-каталоге (DIRECT-поток, не блок скрипта).
    fn stream_rig() -> (std::path::PathBuf, crate::backends::CaptureHandle) {
        let dir = std::env::temp_dir().join(format!(
            "muffle-stream-once-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .subsec_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("film.wav"),
            crate::testutil::wav_i16(44100, 2, &vec![9000i16; 44100 * 4]),
        )
        .unwrap();
        let (backend, capture) = CaptureBackend::new(AudioFormat {
            rate: 44100,
            channels: 2,
        });
        Sound::init(Box::new(backend), Arc::new(crate::DirSource::new(&dir)))
            .expect("audio engine starts");
        (dir, capture)
    }

    /// Замок аудио-синглтона для тестов: `Sound` процессный, а `cargo test` гоняет тесты
    /// параллельно (иначе «already initialized»). Берётся на весь тест, движок гасится перед
    /// возвратом.
    fn audio_singleton() -> std::sync::MutexGuard<'static, ()> {
        static AUDIO: std::sync::Mutex<()> = std::sync::Mutex::new(());
        AUDIO
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// play_stream_once — односеансный поток произвольного файла со стопом.
    /// Дорожка ролика у оригинала идёт мимо ISound (Bink -> свой DirectSound-буфер),
    /// поэтому здесь нет ни группы, ни .seng-блока.
    #[test]
    fn a_standalone_stream_plays_and_stops_on_demand() {
        let _audio = audio_singleton();
        let (dir, capture) = stream_rig();
        let handle = Sound::with(|s| s.play_stream_once("film.wav"))
            .expect("звук поднят")
            .expect("файл из рига обязан стримиться");
        assert!(handle.is_playing(), "поток жив сразу после запуска");

        // Поток реально звучит в смеси.
        let mut audible = false;
        for _ in 0..400 {
            if capture
                .render_block(2048)
                .iter()
                .any(|sample| sample.abs() > 0.05)
            {
                audible = true;
                break;
            }
            // Поток декодирует свой поток-исполнитель: на загруженной машине (CI) первый кусок
            // приходит не сразу, а холостые блоки без паузы съедают все попытки за микросекунды.
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(audible, "поток обязан стать слышимым");

        handle.stop();
        for _ in 0..32 {
            if !handle.is_playing() {
                break;
            }
            capture.render_block(2048);
        }
        assert!(!handle.is_playing(), "стоп обязан снять поток");
        assert!(
            !capture
                .render_block(2048)
                .iter()
                .any(|sample| sample.abs() > 1e-4),
            "после стопа смесь молчит"
        );

        Sound::shutdown();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Источник отсчётов, который декодирует вызывающий (звук HD-ролика): моно 22050 Гц, пока не отдаст
    /// заданное число кусков по 1000 отсчётов.
    struct Tone {
        chunks_left: usize,
    }
    impl crate::pcm::SampleStream for Tone {
        fn format(&self) -> Option<AudioFormat> {
            Some(AudioFormat {
                rate: 22050,
                channels: 1,
            })
        }
        fn next_chunk(&mut self) -> Result<Option<Vec<f32>>, String> {
            if self.chunks_left == 0 {
                return Ok(None);
            }
            self.chunks_left -= 1;
            Ok(Some(vec![0.5; 1000]))
        }
    }

    /// play_pcm_once: готовый источник отсчётов звучит так же, как файл, приводится к формату
    /// устройства, кончается сам и снимается стопом.
    #[test]
    fn a_pcm_source_plays_to_the_end_and_stops_on_demand() {
        let _audio = audio_singleton();
        let (dir, capture) = stream_rig();
        let handle = Sound::with(|s| s.play_pcm_once("tone", Box::new(Tone { chunks_left: 30 })))
            .expect("звук поднят")
            .expect("источник обязан зазвучать");
        assert!(handle.is_playing());
        let mut audible = false;
        for _ in 0..400 {
            if capture
                .render_block(2048)
                .iter()
                .any(|sample| sample.abs() > 0.05)
            {
                audible = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(audible, "источник обязан стать слышимым");
        // 30 000 отсчётов при 22050 Гц — полторы секунды: поток кончается сам.
        for _ in 0..400 {
            if !handle.is_playing() {
                break;
            }
            capture.render_block(2048);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert!(!handle.is_playing(), "источник кончился — голос снят");

        // Второй: стоп посреди звука.
        let handle = Sound::with(|s| s.play_pcm_once("tone", Box::new(Tone { chunks_left: 1000 })))
            .expect("звук поднят")
            .expect("источник обязан зазвучать");
        handle.stop();
        for _ in 0..32 {
            if !handle.is_playing() {
                break;
            }
            capture.render_block(2048);
        }
        assert!(!handle.is_playing(), "стоп снимает и поток отсчётов");

        Sound::shutdown();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Фоновый подъём: первое обращение из главного потока дожидается готового движка, а не
    /// видит «звука нет»; сам фоновый поток пользуется синглтоном без самоблокировки.
    #[test]
    fn background_init_is_awaited_by_the_first_use() {
        let _audio = audio_singleton();
        Sound::init_in_background(|| {
            std::thread::sleep(std::time::Duration::from_millis(150));
            let (backend, _capture) = CaptureBackend::new(AudioFormat {
                rate: 44100,
                channels: 2,
            });
            Sound::init(
                Box::new(backend),
                Arc::new(crate::DirSource::new(std::env::temp_dir())),
            )
            .expect("audio engine starts");
            assert!(Sound::with(|_| ()).is_some(), "в самом подъёме звук виден");
        });
        assert!(
            Sound::is_initialized(),
            "обращение обязано дождаться подъёма"
        );
        assert!(Sound::with(|_| ()).is_some());
        Sound::shutdown();
        assert!(!Sound::is_initialized());
    }

    /// Отсутствующий файл — `None`, а не паника: ролик без дорожки немой.
    #[test]
    fn a_missing_stream_file_is_none_not_a_panic() {
        let _audio = audio_singleton();
        let (dir, _capture) = stream_rig();
        assert!(Sound::with(|s| s.play_stream_once("nope.wav"))
            .unwrap()
            .is_none());
        Sound::shutdown();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Дорожка ролика мастер-громкости не слышит: Bink у оригинала играет мимо `ISound`, голос
    /// потока вне дерева групп, поэтому `SetMaster` (например, приглушение `sub_40CE40` на время
    /// реплики) микс не меняет.
    #[test]
    fn a_film_track_ignores_the_master_volume() {
        let _audio = audio_singleton();
        let (dir, capture) = stream_rig();
        let handle = Sound::with(|s| s.play_stream_once("film.wav"))
            .expect("звук поднят")
            .expect("файл из рига обязан стримиться");

        // Дождаться слышимости ДО мастера — иначе сравнение мерило бы стартовый ноль.
        let mut audible = false;
        for _ in 0..400 {
            if capture
                .render_block(2048)
                .iter()
                .any(|sample| sample.abs() > 0.05)
            {
                audible = true;
                break;
            }
            // Поток декодирует свой поток-исполнитель: на загруженной машине (CI) первый кусок
            // приходит не сразу, а холостые блоки без паузы съедают все попытки за микросекунды.
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(audible, "предусловие: поток слышен на полной громкости");

        // Мастер в ноль — дорожка ролика играет как играла (микс Bink мимо ISound).
        Sound::with(|s| s.set_master_volume(0.0));
        let mut loudest = 0.0f32;
        for _ in 0..64 {
            let block = capture.render_block(2048);
            let peak = block
                .iter()
                .fold(0.0f32, |peak, sample| peak.max(sample.abs()));
            loudest = loudest.max(peak);
        }
        assert!(
            loudest > 0.05,
            "дорожка ролика не подчиняется мастеру: пик {loudest} обязан остаться полным"
        );

        handle.stop();
        Sound::with(|s| s.set_master_volume(1.0));
        Sound::shutdown();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
