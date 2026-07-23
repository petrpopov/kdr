//! OGG/Vorbis oracle: symphonia vs ffmpeg (independent reference decoder),
//! per-sample within epsilon (Vorbis is spec-deterministic; implementations
//! differ by ULPs — the user-chosen tolerant compare, see KNOWN_DIVERGENCES).
//! The reference is clamped to [-1, 1] to match symphonia's normalized-PCM
//! output (ffmpeg's raw f32le keeps Vorbis peaks > 1.0 unclamped).
//! Env-gated: skips cleanly without /Volumes/T7 or ffmpeg.

use muffle::decode::decode_bytes;
use std::process::Command;

const EPS: f32 = 2e-4;
const LEN_SLACK_SAMPLES: usize = 8192; // codec-delay trim differences

fn ffmpeg_f32le(path: &std::path::Path) -> Option<Vec<f32>> {
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(path)
        .args(["-f", "f32le", "-"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(
        out.stdout
            .chunks_exact(4)
            .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect(),
    )
}

#[test]
fn real_game_oggs_match_ffmpeg_within_eps() {
    let root = std::env::var("KDR_DATA_UNPACKED")
        .unwrap_or_else(|_| "/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked".into());
    if !std::path::Path::new(&root).is_dir() {
        eprintln!("skip: {root} not mounted");
        return;
    }
    // Skip cleanly when there is no *working* ffmpeg: absent from PATH, or
    // present but unable to launch (e.g. a broken dynamic link). A crashing
    // reference decoder must not fail the suite.
    match Command::new("ffmpeg").arg("-version").output() {
        Ok(o) if o.status.success() => {}
        _ => {
            eprintln!("skip: no working ffmpeg in PATH");
            return;
        }
    }
    let mut oggs: Vec<std::path::PathBuf> = Vec::new();
    let mut stack = vec![std::path::PathBuf::from(&root)];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .eq_ignore_ascii_case("ogg")
            {
                oggs.push(p);
            }
        }
    }
    oggs.sort();
    assert!(!oggs.is_empty(), "no .ogg found under {root}");
    for p in oggs.iter().take(6) {
        let bytes = std::fs::read(p).unwrap();
        let ours =
            decode_bytes(bytes, Some("ogg")).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
        let theirs = ffmpeg_f32le(p).unwrap_or_else(|| panic!("{}: ffmpeg failed", p.display()));
        let dl = ours.samples.len().abs_diff(theirs.len());
        assert!(
            dl <= LEN_SLACK_SAMPLES,
            "{}: length {} vs {} (diff {dl})",
            p.display(),
            ours.samples.len(),
            theirs.len()
        );
        let n = ours.samples.len().min(theirs.len());
        let mut max_d = 0.0f32;
        // symphonia normalizes decoded PCM to [-1, 1] (matching the original
        // engine's 16-bit DirectSound path); ffmpeg's raw f32le keeps Vorbis
        // inter-sample peaks > 1.0, so clamp the reference to the same clipping
        // convention — apples-to-apples (see KNOWN_DIVERGENCES).
        for (a, b) in ours.samples.iter().zip(&theirs).take(n) {
            let d = (a - b.clamp(-1.0, 1.0)).abs();
            if d > max_d {
                max_d = d;
            }
        }
        assert!(
            max_d <= EPS,
            "{}: max sample diff {max_d} > {EPS}",
            p.display()
        );
        eprintln!("{}: {} samples, max diff {max_d:e}", p.display(), n);
    }
}
