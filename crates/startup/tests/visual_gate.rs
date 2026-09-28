//! FIDELITY GATE: render the shipped profile offscreen and compare to a reference screenshot of the
//! original StartUp.exe (captured once under wine), comparing ONLY pixels inside the polygon mask,
//! with a documented tolerance. Skips cleanly if either the game drive or the reference is absent.
use startup::{lsf::parse, strres::decode_cp1251};

// Committed once (Phase 3.2). Repo path: crates/startup/tests/fixtures/startup_reference.png.
// Resolved relative to CARGO_MANIFEST_DIR because cargo runs integration tests with the working
// directory set to the package root (crates/startup), not the workspace root — a bare relative
// path would never resolve and the gate would silently never activate.
const REF: &str = "tests/fixtures/startup_reference.png";
const MAX_MEAN_DIFF: f64 = 24.0; // per-channel mean abs diff tolerance (font/AA differ — see KNOWN_DIVERGENCES)

fn ref_path() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(REF)
}

#[test]
fn rendered_launcher_matches_reference() {
    let dir = std::path::PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster/Launcher");
    let reference = ref_path();
    if !dir.exists() || !reference.exists() {
        eprintln!("skip: need game drive + committed reference PNG");
        return;
    }
    let raw = std::fs::read(dir.join("profile.lsf")).unwrap();
    let profile = parse(&decode_cp1251(&raw)).unwrap();
    let (win, text) = startup::app::build(
        &profile,
        &dir,
        &startup::gate::AssumeInstalled { marker: None },
    )
    .unwrap();
    let frame = win.render(&text); // deterministic Canvas (ARGB, outside-mask = transparent)

    let (ref_px, rw, rh) = load_png(&reference);
    assert_eq!(
        (frame.w, frame.h),
        (rw, rh),
        "reference size must match render"
    );

    let (mut sum, mut n) = (0f64, 0u64);
    for y in 0..frame.h {
        for x in 0..frame.w {
            let a = frame.get(x, y);
            if a >> 24 == 0 {
                continue;
            } // outside mask: ignore (shape mechanism differs)
            let b = ref_px[(y * frame.w + x) as usize];
            for sh in [16, 8, 0] {
                sum +=
                    (((a >> sh) & 0xFF) as i32 - ((b >> sh) & 0xFF) as i32).unsigned_abs() as f64;
                n += 1;
            }
        }
    }
    let mean = sum / n as f64;
    assert!(
        mean <= MAX_MEAN_DIFF,
        "mean channel diff {mean:.1} > {MAX_MEAN_DIFF} (tune or investigate)"
    );
}

fn load_png(path: &std::path::Path) -> (Vec<u32>, u32, u32) {
    let decoder = png::Decoder::new(std::fs::File::open(path).unwrap());
    let mut reader = decoder.read_info().unwrap();
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).unwrap();
    let (w, h) = (info.width, info.height);
    let ch = info.color_type.samples();
    let mut px = vec![0u32; (w * h) as usize];
    for i in 0..(w * h) as usize {
        let (r, g, b) = (
            buf[i * ch] as u32,
            buf[i * ch + 1] as u32,
            buf[i * ch + 2] as u32,
        );
        px[i] = 0xFF00_0000 | (r << 16) | (g << 8) | b;
    }
    (px, w, h)
}
