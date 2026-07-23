//! End-to-end: Sound::init(CaptureBackend, DirSource) -> load_script ->
//! emit_sound / emitter / theme -> rendered output -> shutdown.

use muffle::pcm::AudioFormat;
use muffle::testutil::wav_i16;
use muffle::{CaptureBackend, DirSource, Listener, NullBackend, Sound, Vec3};
use std::sync::Arc;

const RATE: u32 = 8000;

#[test]
fn singleton_lifecycle_and_end_to_end_audio() {
    // -- setup a fake game dir --
    let dir = std::env::temp_dir().join(format!("muffle-api-test-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("sounds")).unwrap();
    std::fs::write(
        dir.join("sounds/tone.wav"),
        wav_i16(RATE, 1, &vec![16384i16; 4096]),
    )
    .unwrap();

    // -- lifecycle --
    assert!(!Sound::is_initialized());
    assert!(Sound::with(|_| ()).is_none());
    let fmt = AudioFormat {
        rate: RATE,
        channels: 2,
    };
    let (backend, handle) = CaptureBackend::new(fmt);
    Sound::init(Box::new(backend), Arc::new(DirSource::new(&dir))).unwrap();
    assert!(Sound::is_initialized());
    // double init must fail:
    let (b2, _h2) = CaptureBackend::new(fmt);
    assert!(Sound::init(Box::new(b2), Arc::new(DirSource::new(&dir))).is_err());

    // -- script + one-shot with the gain law --
    Sound::with(|s| {
        s.load_script("effect tone { no3D; file \"sounds/tone.wav\"; volume 0.5; }")
            .unwrap()
    })
    .unwrap();
    Sound::with(|s| s.emit_sound("tone", 0.8)).unwrap();
    let out = handle.render_block(256);
    // 0.5 sample * (0.5 script * 0.8 api) = 0.2 after the declick ramp
    assert!((out[200 * 2] - 0.2).abs() < 1e-3, "got {}", out[200 * 2]);

    // -- master volume + listener are accepted --
    Sound::with(|s| {
        s.set_master_volume(0.5);
        s.set_listener(Listener {
            position: Vec3::ZERO,
            front: Vec3::new(0.0, 0.0, 1.0),
        });
    })
    .unwrap();
    let out = handle.render_block(256);
    assert!(
        (out[200 * 2] - 0.1).abs() < 1e-3,
        "master halves it: {}",
        out[200 * 2]
    );

    // -- emitter round trip --
    let mut e = Sound::with(|s| s.create_emitter("tone")).unwrap().unwrap();
    e.play();
    handle.render_block(64);
    assert!(e.is_playing());
    e.stop();
    handle.render_block(256);
    handle.render_block(256);
    assert!(!e.is_playing());

    // -- shutdown + re-init --
    Sound::shutdown();
    assert!(!Sound::is_initialized());
    let (b3, _h3) = CaptureBackend::new(fmt);
    Sound::init(Box::new(b3), Arc::new(DirSource::new(&dir))).unwrap();
    Sound::shutdown();

    // NullBackend variant initializes too (headless environments)
    Sound::init(
        Box::new(NullBackend::new(fmt)),
        Arc::new(DirSource::new(&dir)),
    )
    .unwrap();
    Sound::shutdown();

    let _ = std::fs::remove_dir_all(&dir);
}
