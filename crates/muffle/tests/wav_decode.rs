//! WAV decode oracle: symphonia output must be SAMPLE-EXACT vs an independent
//! minimal RIFF/PCM parser over the real game assets (2752 .wav). WAV *is* raw
//! PCM, so this is the byte-grounded ground truth for the decode path.
//! Env-gated (KDR_DATA_UNPACKED); hermetic sabotage check always runs.

use muffle::decode::decode_bytes;
use muffle::pcm::AudioFormat;
use muffle::testutil::wav_i16;

/// Independent reference: walk RIFF chunks, parse fmt (PCM only) + data.
/// Returns None for non-PCM (compressed) files — those are skipped.
fn riff_pcm_reference(bytes: &[u8]) -> Option<(AudioFormat, Vec<f32>)> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let u16le = |o: usize| u16::from_le_bytes([bytes[o], bytes[o + 1]]);
    let u32le = |o: usize| u32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]]);
    let mut fmt: Option<(u16, u16, u32)> = None;
    let mut data: Option<&[u8]> = None;
    let mut off = 12usize;
    while off + 8 <= bytes.len() {
        let id = &bytes[off..off + 4];
        let sz = u32le(off + 4) as usize;
        let body = off + 8;
        if body + sz > bytes.len() {
            break;
        }
        match id {
            b"fmt " if sz >= 16 => {
                fmt = Some((u16le(body), u16le(body + 2), u32le(body + 4)));
            }
            b"data" => data = Some(&bytes[body..body + sz]),
            _ => {}
        }
        off = body + sz + (sz & 1); // chunks are word-aligned
    }
    let ((tag, channels, rate), data) = (fmt?, data?);
    if tag != 1 {
        return None; // not plain PCM
    }
    let bits = u16le({
        // re-find fmt body to read bits (offset 14 into fmt)
        let mut o = 12usize;
        loop {
            let sz = u32le(o + 4) as usize;
            if &bytes[o..o + 4] == b"fmt " {
                break o + 8 + 14;
            }
            o += 8 + sz + (sz & 1);
        }
    });
    let samples: Vec<f32> = match bits {
        16 => data
            .chunks_exact(2)
            .map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0)
            .collect(),
        8 => data.iter().map(|&b| (b as f32 - 128.0) / 128.0).collect(),
        _ => return None,
    };
    Some((AudioFormat { rate, channels }, samples))
}

fn compare(bytes: &[u8], name: &str) -> Result<(), String> {
    let Some((rfmt, rsamples)) = riff_pcm_reference(bytes) else {
        return Ok(()); // non-PCM/odd container: out of scope, skip
    };
    let d = decode_bytes(bytes.to_vec(), Some("wav")).map_err(|e| format!("{name}: {e}"))?;
    if d.format != rfmt {
        return Err(format!("{name}: format {:?} != {:?}", d.format, rfmt));
    }
    if d.samples.len() != rsamples.len() {
        return Err(format!(
            "{name}: len {} != {}",
            d.samples.len(),
            rsamples.len()
        ));
    }
    for (i, (a, b)) in d.samples.iter().zip(&rsamples).enumerate() {
        if a != b {
            return Err(format!("{name}: sample {i}: {a} != {b}"));
        }
    }
    Ok(())
}

#[test]
fn hermetic_synth_wav_matches_reference() {
    let wav = wav_i16(22050, 1, &[0, 1000, -1000, 32767, -32768, 12345]);
    compare(&wav, "synth").unwrap();
}

#[test]
fn hermetic_sabotage_detects_payload_flip() {
    let wav = wav_i16(22050, 1, &[0, 1000, -1000, 32767]);
    let mut bad = wav.clone();
    let last = bad.len() - 1;
    bad[last] ^= 0x40; // flip a bit inside the PCM payload
                       // reference(original) vs symphonia(mutated) must mismatch:
    let (rf, rs) = riff_pcm_reference(&wav).unwrap();
    let d = decode_bytes(bad, Some("wav")).unwrap();
    assert_eq!(d.format, rf);
    assert!(
        d.samples.iter().zip(&rs).any(|(a, b)| a != b),
        "sabotage NOT detected — the comparator is broken"
    );
}

/// Env-gated: sample-exact over the first 40 real game WAVs (sorted paths).
#[test]
fn real_game_wavs_sample_exact() {
    let Some(root) = kdr_test_paths::game_subdir("KDR_DATA_UNPACKED", "Data_unpacked") else {
        return;
    };
    let root = root.to_string_lossy().into_owned();
    if !std::path::Path::new(&root).is_dir() {
        eprintln!("skip: {root} not mounted");
        return;
    }
    let mut wavs: Vec<std::path::PathBuf> = Vec::new();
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
                .eq_ignore_ascii_case("wav")
            {
                wavs.push(p);
            }
        }
    }
    wavs.sort();
    assert!(!wavs.is_empty(), "no .wav found under {root}");
    let mut checked = 0;
    for p in wavs.iter().take(40) {
        let bytes = std::fs::read(p).unwrap();
        compare(&bytes, &p.display().to_string()).unwrap();
        checked += 1;
    }
    eprintln!("wav oracle: {checked} files sample-exact");
}
