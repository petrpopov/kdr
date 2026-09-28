//! Wire a parsed Profile + on-disk assets into a skin_ui::SkinnedWindow, and provide the
//! action callback that launches / closes.
use crate::lsf::model::{ImagesDef, Profile};
use crate::{
    launch,
    strres::{decode_cp1251, StrRes},
    tips,
};
use skin_ui::app::{Flow, SkinnedWindow};
use skin_ui::shape::{bbox, Mask};
use skin_ui::text::TextRenderer;
use skin_ui::widget::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Clone)]
pub struct HotspotAction {
    pub exec: Option<crate::lsf::model::Exec>,
    pub close: bool,
}

fn load_tga(base: &Path, rel: &Option<String>) -> Option<Image> {
    let rel = rel.as_ref()?;
    let bytes = std::fs::read(base.join(rel)).ok()?;
    skin_ui::tga::decode(&bytes).ok()
}
fn imgs(base: &Path, d: &ImagesDef) -> HotspotImages {
    HotspotImages {
        normal: load_tga(base, &d.normal),
        selected: load_tga(base, &d.selected),
        pressed: load_tga(base, &d.pressed),
        disabled: load_tga(base, &d.disabled),
    }
}

/// Nanosecond wall-clock seed for per-launch randomness (starting picture + tip of the day).
fn seed_from_time() -> u64 {
    let s = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9E37_79B9_7F4A_7C15);
    if s == 0 {
        0x9E37_79B9_7F4A_7C15
    } else {
        s
    }
}

/// xorshift64 — a cheap non-crypto RNG; we only need a couple of random indices.
fn next_rand(state: &mut u64) -> u64 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *state = x;
    x
}

/// Build the window. `base` = folder containing profile.lsf + images/ + sounds/ + locale/.
pub fn build(
    profile: &Profile,
    base: &Path,
) -> Result<(SkinnedWindow<HotspotAction>, TextRenderer), String> {
    let bg = load_tga(base, &Some(profile.background.image.clone())).ok_or("bg tga")?;
    let (w, h) = bbox(&profile.background.region);
    let mask = Mask::from_polygon(&profile.background.region, w.max(bg.w), h.max(bg.h));

    let hotspots = profile
        .hotspots
        .iter()
        .map(|hd| {
            let (l, t, r, b) = hd.rect;
            Hotspot::new(
                Rect::new(l, t, r, b),
                imgs(base, &hd.images),
                HotspotSounds {
                    mouse_click: hd.sounds.mouse_click.as_ref().map(|s| base.join(s)),
                    mouse_over: hd.sounds.mouse_over.as_ref().map(|s| base.join(s)),
                },
                HotspotAction {
                    exec: hd.exec.clone(),
                    close: hd.action.close,
                },
            )
        })
        .collect();

    // Per-launch randomness: the original shows a random starting picture + a random tip each run.
    let mut rng = seed_from_time();
    let slideshow = profile.animation.as_ref().map(|a| {
        let mut ss = SlideShow::new(
            a.images
                .iter()
                .filter_map(|p| load_tga(base, &Some(p.clone())))
                .collect(),
            a.origin,
            a.delay,
        );
        if !ss.images.is_empty() {
            ss.idx = (next_rand(&mut rng) as usize) % ss.images.len();
        }
        ss
    });

    let tips = profile.tips.as_ref().and_then(|t| {
        let raw = std::fs::read(base.join(&t.source)).ok()?;
        let text = TextRenderer::from_bytes(skin_ui::text::BUNDLED_FONT);
        let lines_raw = tips::parse(&decode_cp1251(&raw));
        // The original shows a RANDOM "tip of the day" each launch (not always the first).
        // Font size: the profile's `font.size` (e.g. 90) is TENTHS OF A POINT (recon: the launcher
        // does `lfHeight = -round(size * 0.1 * LOGPIXELSY/72)`), so 90 → 9pt → ~12px at 96 DPI.
        // Our hardcoded 16px was too big (clipped the tip); derive it faithfully instead.
        let px = ((t.font.size as f32) * 0.1 * (96.0 / 72.0)).max(8.0);
        let wrapped = if lines_raw.is_empty() {
            Vec::new()
        } else {
            let i = (next_rand(&mut rng) as usize) % lines_raw.len();
            text.wrap(&lines_raw[i], t.rect.2 - t.rect.0, px)
        };
        Some(TextPanel {
            rect: Rect::new(t.rect.0, t.rect.1, t.rect.2, t.rect.3),
            lines: wrapped,
            px,
            color: t.font.rgb | 0xFF00_0000,
        })
    });

    let strres = StrRes::parse(&decode_cp1251(
        &std::fs::read(base.join(&profile.background.title.file)).unwrap_or_default(),
    ));
    let title = strres
        .resolve(&profile.background.title)
        .unwrap_or("Launcher")
        .to_string();

    let win = SkinnedWindow {
        background: bg,
        mask,
        title,
        start_sound: Some(base.join(&profile.background.sound)),
        slideshow,
        tips,
        hotspots,
        // Original StartUp.exe icon (blue crystal figure), extracted to assets/icon.png.
        icon_png: Some(include_bytes!("../assets/icon.png").to_vec()),
    };
    Ok((win, TextRenderer::from_bytes(skin_ui::text::BUNDLED_FONT)))
}

/// Default alias map: original exe names → our binaries (extend as they land).
pub fn default_aliases() -> HashMap<String, String> {
    HashMap::from([("kdgame.exe".into(), "kdr".into())])
}

/// The action callback used by the event loop. `base` = the Launcher folder (profile.lsf
/// home); exes resolve from the GAME ROOT — see [`launch::game_root`]. `failed` is set when a
/// launch errors so the host can exit non-zero (see the comment in the closure).
pub fn on_action(
    base: PathBuf,
    failed: std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> impl FnMut(HotspotAction) -> Flow {
    let aliases = default_aliases();
    move |a: HotspotAction| {
        if let Some(exec) = &a.exec {
            let r = launch::resolve(exec, &launch::game_root(&base), &aliases);
            if let launch::Resolved::Spawn { program, .. } = &r {
                if let Err(e) = launch::perform(&r) {
                    // Original: ShellExecuteA <= 32 ⇒ MessageBoxA("Error", MB_ICONERROR)
                    // [ДИЗ StartUp.json 0x1A670]. Port decision (cross-platform): no Win32
                    // message box — the failure goes to stderr and marks the session failed
                    // (process exits non-zero after the window closes).
                    eprintln!("Error: cannot start {}: {e}", program.display());
                    failed.store(true, std::sync::atomic::Ordering::SeqCst);
                }
            }
        }
        if a.close {
            Flow::Close
        } else {
            Flow::Continue
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lsf::model::Exec;
    use skin_ui::app::Flow;

    #[test]
    fn failed_launch_marks_session_failed() {
        let failed = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let mut cb = on_action(
            PathBuf::from("/definitely/not/a/game/Launcher"),
            failed.clone(),
        );
        let flow = cb(HotspotAction {
            exec: Some(Exec {
                path: "no_such_thing.exe".into(),
                ..Default::default()
            }),
            close: false,
        });
        assert!(
            failed.load(std::sync::atomic::Ordering::SeqCst),
            "nonexistent exe must reach the error handling, not be swallowed"
        );
        assert_eq!(flow, Flow::Continue);
    }

    #[test]
    fn empty_exec_does_not_mark_failure() {
        let failed = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let mut cb = on_action(PathBuf::from("/game/Launcher"), failed.clone());
        let flow = cb(HotspotAction {
            exec: Some(Exec::default()),
            close: true,
        });
        assert!(!failed.load(std::sync::atomic::Ordering::SeqCst));
        assert_eq!(flow, Flow::Close);
    }
}
