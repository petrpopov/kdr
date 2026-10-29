//! The Kernel (≙ Muffle2::Kernel): script DB, name->SoundDef resolve (variant = 2nd string, empty
//! => default; the variant supplies/overrides the file path), decode cache (device-rate stereo),
//! voice construction, one-shot emitSound.

use crate::decode::decode_bytes;
use crate::mixer::Command;
use crate::pcm::{normalize, AudioFormat, DecodedPcm, MemorySource};
use crate::script::{parse_str, ParseError, SoundDef};
use crate::voice::{Spatial, Voice};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

/// File access seam (the original's SndServices open-callback role).
/// Production = the game VFS via mll_fs; tests = a plain directory.
pub trait FileSource: Send + Sync {
    fn read(&self, vfs_path: &str) -> Option<Vec<u8>>;
    /// Есть ли файл (без чтения). По умолчанию «есть»: тогда о пропаже скажет сам `read`.
    fn exists(&self, _vfs_path: &str) -> bool {
        true
    }
}

/// Reads VFS paths under a root directory (Data_unpacked layout, tests).
pub struct DirSource {
    root: std::path::PathBuf,
}

impl DirSource {
    pub fn new(root: impl Into<std::path::PathBuf>) -> Self {
        DirSource { root: root.into() }
    }
}

impl FileSource for DirSource {
    fn read(&self, vfs_path: &str) -> Option<Vec<u8>> {
        std::fs::read(self.root.join(vfs_path)).ok()
    }
    fn exists(&self, vfs_path: &str) -> bool {
        self.root.join(vfs_path).is_file()
    }
}

/// The engine VFS adapter (paks + disk mounts via our mll_fs port).
pub struct MllFsSource {
    system: Mutex<mll_fs::System>,
}

impl MllFsSource {
    pub fn new(system: mll_fs::System) -> Self {
        MllFsSource {
            system: Mutex::new(system),
        }
    }
}

impl FileSource for MllFsSource {
    fn read(&self, vfs_path: &str) -> Option<Vec<u8>> {
        let path = mll_fs::FsPath::new(vfs_path);
        self.system
            .lock()
            .expect("mutex poisoned: a holder panicked")
            .read(&path)
            .ok()
    }
    fn exists(&self, vfs_path: &str) -> bool {
        self.system
            .lock()
            .expect("mutex poisoned: a holder panicked")
            .file_exists(&mll_fs::FsPath::new(vfs_path))
    }
}

/// A resolved (def, effective file) pair ready to play.
#[derive(Debug, Clone)]
pub struct ResolvedSound {
    pub def: SoundDef,
    pub file: String,
}

/// Handle keeping a streaming decode thread alive; signalling stop makes the
/// thread exit, which disconnects the chunk channel => the voice ends.
pub struct StreamCtl {
    pub stop: Arc<std::sync::atomic::AtomicBool>,
}

impl StreamCtl {
    pub fn stop(&self) {
        self.stop.store(true, std::sync::atomic::Ordering::Release);
    }
}

pub struct Kernel {
    defs: HashMap<String, SoundDef>,
    cache: Mutex<HashMap<String, Arc<DecodedPcm>>>,
    files: Arc<dyn FileSource>,
    tx: Sender<Command>,
    device: AudioFormat,
    next_id: Arc<AtomicU64>,
}

impl Kernel {
    pub fn new(tx: Sender<Command>, files: Arc<dyn FileSource>, device: AudioFormat) -> Self {
        Kernel {
            defs: HashMap::new(),
            cache: Mutex::new(HashMap::new()),
            files,
            tx,
            device,
            next_id: Arc::new(AtomicU64::new(1)),
        }
    }

    pub fn tx(&self) -> Sender<Command> {
        self.tx.clone()
    }

    pub fn device(&self) -> AudioFormat {
        self.device
    }

    pub fn next_id(&self) -> u64 {
        self.next_id.fetch_add(1, Ordering::Relaxed)
    }

    pub fn id_counter(&self) -> Arc<AtomicU64> {
        self.next_id.clone()
    }

    /// Load one script source; later defs with the same name win.
    /// Returns the number of blocks loaded.
    pub fn load_script(&mut self, src: &str) -> Result<usize, ParseError> {
        let defs = parse_str(src)?;
        let n = defs.len();
        for d in defs {
            self.defs.insert(d.name.clone(), d);
        }
        Ok(n)
    }

    pub fn def(&self, name: &str) -> Option<&SoundDef> {
        self.defs.get(name)
    }

    /// name + variant -> the sound to play. Variant semantics (RECON Phase 0.5
    /// + the file-less corpus blocks): empty => the def's own file; non-empty
    ///   => the variant IS the VFS file path (supplies/overrides `file`).
    pub fn resolve(&self, name: &str, variant: &str) -> Option<ResolvedSound> {
        let def = self.defs.get(name)?.clone();
        let file = if variant.is_empty() {
            def.file.clone()?
        } else {
            variant.to_string()
        };
        Some(ResolvedSound { def, file })
    }

    /// Decode-and-normalize with caching (keyed by file path; entries are
    /// already at the device rate, stereo).
    pub fn pcm(&self, file: &str) -> Option<Arc<DecodedPcm>> {
        if let Some(hit) = self
            .cache
            .lock()
            .expect("mutex poisoned: a holder panicked")
            .get(file)
        {
            return Some(hit.clone());
        }
        let bytes = self.files.read(file).or_else(|| {
            eprintln!("muffle: file not found: {file}");
            None
        })?;
        let ext = file.rsplit('.').next();
        let decoded = match decode_bytes(bytes, ext) {
            Ok(d) => d,
            Err(e) => {
                eprintln!("muffle: decode failed for {file}: {e}");
                return None;
            }
        };
        let norm = Arc::new(normalize(&decoded, self.device.rate));
        self.cache
            .lock()
            .expect("mutex poisoned: a holder panicked")
            .insert(file.to_string(), norm.clone());
        Some(norm)
    }

    /// Build the Spatial block for a def (spawned at the origin; positioned
    /// sounds use emitters).
    pub fn spatial_of(def: &SoundDef) -> Option<Spatial> {
        def.spatial.then(|| Spatial::at_origin(def.distance))
    }

    /// One-shot fire-and-forget (≙ ISound::emitSound). Missing/broken sounds
    /// log and no-op (the shipped data contains e.g. `file "bad.wav"`).
    pub fn emit_sound(&self, name: &str, variant: &str, vol: f32) {
        let Some(r) = self.resolve(name, variant) else {
            eprintln!("muffle: emitSound: cannot resolve `{name}`/`{variant}`");
            return;
        };
        let Some(pcm) = self.pcm(&r.file) else { return };
        let group = crate::mixer::group_index(r.def.category);
        let voice = Voice::new(
            self.next_id(),
            None,
            Box::new(MemorySource::new(pcm)),
            r.def.volume * vol, // the proven gain law
            r.def.loops(),
            Self::spatial_of(&r.def),
            None,
            self.device.rate,
            group,
        );
        let _ = self.tx.send(Command::Add(voice));
    }

    /// Persistent controllable source (≙ ISound::createEmitter). Decodes
    /// eagerly (precache semantics); None if the sound can't resolve/decode.
    pub fn create_emitter(&self, name: &str, variant: &str) -> Option<crate::emitter::Emitter> {
        let r = self.resolve(name, variant).or_else(|| {
            eprintln!("muffle: createEmitter: cannot resolve `{name}`/`{variant}`");
            None
        })?;
        let pcm = self.pcm(&r.file)?;
        Some(crate::emitter::Emitter::new(
            self.next_id(),
            self.tx.clone(),
            pcm,
            r.def,
            self.device.rate,
            self.id_counter(),
        ))
    }

    /// Spawn a background decode thread for a streamed (theme) file.
    /// Chunks are 0x3000 frames (the original Worker's block size), already
    /// device-rate stereo; `sync_channel(4)` gives natural backpressure.
    /// `looped` => the thread re-decodes from the start at EOF.
    pub fn spawn_stream(
        &self,
        file: &str,
        looped: bool,
    ) -> Option<(crate::pcm::ChunkSource, StreamCtl)> {
        use crate::decode::{PacketDecoder, PacketSource};

        // Пропажу файла видно сразу (как и раньше: `None` без голоса), а само чтение, расшифровка пака и распаковка (десятки мегабайт у темы) идут в потоке декодера: звук начинается тогда же, когда раньше, но загрузка уровня не ждёт.
        if !self.files.exists(file) {
            eprintln!("muffle: theme file not found: {file}");
            return None;
        }
        let files = self.files.clone();
        let ext = file.rsplit('.').next().map(|s| s.to_string());
        let label = file.to_string();
        let mut bytes: Option<Vec<u8>> = None;
        self.spawn_pump(file.to_string(), looped, move || {
            if bytes.is_none() {
                let Some(read) = files.read(&label) else {
                    eprintln!("muffle: theme file not found: {label}");
                    return None;
                };
                bytes = Some(read);
            }
            // Однократный поток отдаёт байты декодеру без копии: дорожка ролика `.bik`
            // приходит целым файлом ролика (до 120 МБ у ВЗ).
            let pass = if looped {
                bytes.clone()?
            } else {
                bytes.take()?
            };
            match PacketDecoder::new(pass, ext.as_deref()) {
                Ok(p) => Some(Box::new(PacketSource(p)) as Box<dyn crate::pcm::SampleStream>),
                Err(e) => {
                    eprintln!("muffle: stream decode failed for {label}: {e}");
                    None
                }
            }
        })
    }

    /// Односеансный поток из готового источника отсчётов ([`crate::pcm::SampleStream`]): дорожка HD-ролика, которую декодирует вызывающий. Тот же поток-подкачка и тот же вид на выходе, что у [`Self::spawn_stream`], без зацикливания.
    pub fn spawn_pcm_stream(
        &self,
        label: &str,
        source: Box<dyn crate::pcm::SampleStream>,
    ) -> Option<(crate::pcm::ChunkSource, StreamCtl)> {
        let mut source = Some(source);
        self.spawn_pump(label.to_string(), false, move || source.take())
    }

    /// Поток-подкачка: `next_pass` отдаёт источник очередного прохода (`None` — закончить); куски приводятся к формату устройства и уходят в канал пачками по 0x3000 кадров.
    fn spawn_pump(
        &self,
        label: String,
        looped: bool,
        mut next_pass: impl FnMut() -> Option<Box<dyn crate::pcm::SampleStream>> + Send + 'static,
    ) -> Option<(crate::pcm::ChunkSource, StreamCtl)> {
        use crate::pcm::{ChunkSource, Resampler};
        use std::sync::atomic::{AtomicBool, Ordering};

        let dst_rate = self.device.rate;
        let stop = Arc::new(AtomicBool::new(false));
        let stop_t = stop.clone();
        let (tx, rx) = std::sync::mpsc::sync_channel::<Vec<f32>>(4);
        std::thread::Builder::new()
            .name("muffle-stream".into())
            .spawn(move || {
                loop {
                    let Some(mut pd) = next_pass() else {
                        return;
                    };
                    let mut rs: Option<Resampler> = None;
                    const CHUNK: usize = 0x3000 * 2; // frames -> stereo samples
                    let mut acc: Vec<f32> = Vec::with_capacity(CHUNK);
                    let mut produced = 0usize;
                    loop {
                        if stop_t.load(Ordering::Acquire) {
                            return;
                        }
                        match pd.next_chunk() {
                            Ok(Some(raw)) => {
                                let r = rs.get_or_insert_with(|| {
                                    Resampler::new(
                                        pd.format()
                                            .expect("format is known once a chunk was decoded"),
                                        dst_rate,
                                    )
                                });
                                acc.extend(r.process(&raw));
                                produced += raw.len();
                                while acc.len() >= CHUNK {
                                    let rest = acc.split_off(CHUNK);
                                    if tx.send(std::mem::replace(&mut acc, rest)).is_err() {
                                        return; // receiver (voice) is gone
                                    }
                                }
                            }
                            Ok(None) => {
                                if let Some(r) = rs.as_mut() {
                                    acc.extend(r.finish());
                                }
                                if !acc.is_empty() && tx.send(std::mem::take(&mut acc)).is_err() {
                                    return;
                                }
                                break; // EOF of one pass
                            }
                            Err(e) => {
                                eprintln!("muffle: stream error in {label}: {e}");
                                return;
                            }
                        }
                    }
                    if !looped || produced == 0 {
                        if produced == 0 {
                            eprintln!("muffle: stream {label} produced no audio; stopping");
                        }
                        return; // channel drops => ChunkSource::ended()
                    }
                }
            })
            .ok()?;
        Some((
            ChunkSource::new(
                crate::pcm::AudioFormat {
                    rate: dst_rate,
                    channels: 2,
                },
                rx,
            ),
            StreamCtl { stop },
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::Vec3;
    use crate::mixer::Mixer;
    use crate::testutil::wav_i16;
    use std::sync::mpsc::channel;

    const RATE: u32 = 8000;

    // No tempdir crate: std::env::temp_dir() + pid-unique names, cleaned at test end.
    fn temp_dir_with_wav(name: &str, frames: usize) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "muffle-kernel-test-{}-{}",
            name,
            std::process::id()
        ));
        std::fs::create_dir_all(dir.join("sounds")).unwrap();
        let wav = wav_i16(RATE, 1, &vec![16384i16; frames]); // 0.5 amplitude mono
        std::fs::write(dir.join("sounds/tone.wav"), wav).unwrap();
        dir
    }

    fn kernel_with(script: &str, dir: &std::path::Path) -> (Kernel, Mixer) {
        let (tx, rx) = channel();
        let mixer = Mixer::new(rx);
        let mut k = Kernel::new(
            tx,
            Arc::new(DirSource::new(dir)),
            AudioFormat {
                rate: RATE,
                channels: 2,
            },
        );
        k.load_script(script).unwrap();
        (k, mixer)
    }

    #[test]
    fn emit_sound_end_to_end_gain_law() {
        let dir = temp_dir_with_wav("gain", 4096);
        let (k, mut m) = kernel_with(
            "effect tone { no3D; file \"sounds/tone.wav\"; volume 0.5; }",
            &dir,
        );
        k.emit_sound("tone", "", 0.8); // control = script 0.5 * api 0.8 = 0.4 on a 0.5 sample
        let mut out = vec![0.0f32; 256];
        m.render(&mut out);
        // steady-state after declick, through the ORIGINAL's log curve
        // (recon/RECON-VOLUME-UNITS.md): 0.5 (sample) * curve(0.4)
        // = 0.5 * 10^(-916/2000) ≈ 0.1742
        let tail = out[200];
        assert!((tail - 0.5 * 0.348_337_31).abs() < 1e-3, "got {tail}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn variant_supplies_the_file_for_fileless_defs() {
        let dir = temp_dir_with_wav("variant", 512);
        let (k, mut m) = kernel_with("speech character { no3D; distance 20.0 100.0; }", &dir);
        assert!(
            k.resolve("character", "").is_none(),
            "file-less + empty variant"
        );
        let r = k.resolve("character", "sounds/tone.wav").unwrap();
        assert_eq!(r.file, "sounds/tone.wav");
        k.emit_sound("character", "sounds/tone.wav", 1.0);
        let mut out = vec![0.0f32; 128];
        m.render(&mut out);
        assert!(
            out.iter().any(|s| s.abs() > 0.1),
            "variant-file voice audible"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_and_broken_files_no_op() {
        let dir = temp_dir_with_wav("missing", 64);
        let (k, mut m) = kernel_with(
            "effect bad { no3D; file \"bad.wav\"; } effect nodef { no3D; }",
            &dir,
        );
        k.emit_sound("bad", "", 1.0); // file doesn't exist (shipped data has this)
        k.emit_sound("unknown_name", "", 1.0);
        k.emit_sound("nodef", "", 1.0); // no file, no variant
        let mut out = vec![0.0f32; 64];
        m.render(&mut out);
        assert!(out.iter().all(|s| *s == 0.0));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn mono_file_is_served_as_stereo_at_the_source_rate() {
        let dir = temp_dir_with_wav("cache", 64);
        let (k, _m) = kernel_with("effect t { file \"sounds/tone.wav\"; }", &dir);
        let a = k.pcm("sounds/tone.wav").unwrap();
        assert_eq!(a.format.channels, 2, "моно-файл отдаётся стерео");
        assert_eq!(a.format.rate, RATE);
        assert_eq!(
            a.samples.len(),
            64 * 2,
            "каждый кадр продублирован в оба канала"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn later_script_defs_override() {
        let dir = temp_dir_with_wav("override", 64);
        let (mut k, _m) = kernel_with("effect t { volume 0.1; file \"a.wav\"; }", &dir);
        k.load_script("effect t { volume 0.9; file \"b.wav\"; }")
            .unwrap();
        assert_eq!(k.def("t").unwrap().volume, 0.9);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn emitter_play_stop_position_lifecycle() {
        let dir = temp_dir_with_wav("emitter", 4096);
        let (k, mut m) = kernel_with(
            "effect fierytrace { repeat; file \"sounds/tone.wav\"; distance 10.0 20.0; }",
            &dir,
        );
        let mut e = k.create_emitter("fierytrace", "").unwrap();
        assert!(!e.is_playing());
        e.play();
        let mut out = vec![0.0f32; 256];
        m.render(&mut out);
        assert!(e.is_playing());
        assert!(out.iter().any(|s| s.abs() > 0.1), "at origin = audible");

        e.set_position(Vec3::new(0.0, -100.0, 0.0)); // beyond max, to the right (−Y)
        m.render(&mut out);
        // beyond max the ORIGINAL freezes at the max-distance level (no
        // MUTE3DATMAXDISTANCE flag): 10/(10+5*10)=1/6, hard right
        // (recon/RECON-VOLUME-UNITS.md)
        assert_eq!(out[127 * 2], 0.0, "hard right => left silent");
        // 0.5 (test wav amplitude) * 10/(10+5*10)
        assert!(
            (out[127 * 2 + 1] - 0.5 * 10.0f32 / 60.0).abs() < 1e-6,
            "frozen at max-distance level: {}",
            out[127 * 2 + 1]
        );

        e.set_position(Vec3::ZERO);
        e.set_volume(0.5);
        m.render(&mut out);
        assert!(out.iter().any(|s| s.abs() > 0.05));

        e.stop();
        m.render(&mut out); // fade-out completes inside this block
        m.render(&mut out);
        assert!(!e.is_playing(), "stopped emitter has no live voices");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn one_shot_emitter_voice_expires_by_itself() {
        let dir = temp_dir_with_wav("oneshot", 64); // 64 frames only
        let (k, mut m) = kernel_with("effect blip { no3D; file \"sounds/tone.wav\"; }", &dir);
        let mut e = k.create_emitter("blip", "").unwrap();
        e.play();
        let mut out = vec![0.0f32; 512];
        m.render(&mut out); // source ends inside the block
        assert!(!e.is_playing());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn dropping_emitter_stops_its_voices() {
        let dir = temp_dir_with_wav("dropstop", 4096);
        let (k, mut m) = kernel_with(
            "effect looped { repeat; no3D; file \"sounds/tone.wav\"; }",
            &dir,
        );
        let mut e = k.create_emitter("looped", "").unwrap();
        e.play();
        let mut out = vec![0.0f32; 256];
        m.render(&mut out);
        drop(e); // sends StopEmitter
        m.render(&mut out);
        m.render(&mut out);
        assert!(out.iter().all(|s| *s == 0.0), "voices faded out after drop");
    }

    #[test]
    fn theme_streams_loops_and_crossfades() {
        use crate::theme::ThemeManager;
        let dir = temp_dir_with_wav("theme", 2000); // short file => loops quickly
        let (k, mut m) = kernel_with(
            "theme MAINMENU { repeat; file \"sounds/tone.wav\"; } \
             theme CREDITS { repeat; file \"sounds/tone.wav\"; }",
            &dir,
        );
        let mut tm = ThemeManager::new();
        assert!(tm.play(&k, "MAINMENU"));
        assert!(!tm.play(&k, "NOPE"), "unknown theme refuses");

        // poll until audible (the stream thread needs a moment to fill chunks)
        let mut out = vec![0.0f32; 512];
        let mut audible = false;
        for _ in 0..200 {
            m.render(&mut out);
            if out.iter().any(|s| s.abs() > 0.05) {
                audible = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(audible, "theme became audible");
        assert!(tm.current().unwrap().is_playing());

        // render far past the 2000-frame file: `repeat` keeps it streaming
        let mut still = false;
        for _ in 0..40 {
            m.render(&mut out);
            std::thread::sleep(std::time::Duration::from_millis(2));
            if out.iter().any(|s| s.abs() > 0.05) {
                still = true;
            }
        }
        assert!(still, "looped theme keeps producing sound");

        assert!(tm.play(&k, "CREDITS"), "switching themes crossfades");
        tm.stop();
        for _ in 0..100 {
            m.render(&mut out);
            if out.iter().all(|s| *s == 0.0) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(out.iter().all(|s| *s == 0.0), "stopped theme goes silent");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn non_looped_stream_ends_by_itself() {
        let dir = temp_dir_with_wav("stream-end", 500);
        let (k, mut m) = kernel_with("theme ONCE { file \"sounds/tone.wav\"; }", &dir);
        let mut tm = crate::theme::ThemeManager::new();
        assert!(tm.play(&k, "ONCE"));
        let mut out = vec![0.0f32; 512];
        let mut ended = false;
        for _ in 0..300 {
            m.render(&mut out);
            if !tm.current().unwrap().is_playing() {
                ended = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert!(ended, "non-looped theme voice retired after EOF");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
