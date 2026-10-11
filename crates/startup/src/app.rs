//! Wire a parsed Profile + on-disk assets into a skin_ui::SkinnedWindow, and provide the
//! action callback that launches / closes.
use crate::lsf::model::{DisableMode, ImagesDef, Profile};
use crate::{
    gate::InstallProbe,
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

/// Действует ли режим `disable = …` в этом запуске. Оригинал {ДИЗ sub_41C8A0, хвост после создания
/// каждого hotspot-контрола}:
/// ```text
/// mode==1 (if_installed)    && !broken(app+0x18==0) && regkey_open(*(app[1]+0x18)!=0) → disable
/// mode==2 (if_not_installed)&& (broken || !regkey_open)                                → disable
/// mode==3 (always)                                                                     → disable
/// ```
/// «installed» = !broken_install && ключ реестра открыт (app+0x18 ставится в 1 только в
/// catch(launcher_broken_installation) на 0x41D128, который затем перестраивает hotspot'ы;
/// registry+0x18 — HKEY от `RegOpenKeyA(HKLM, install)`); порт сводит оба сигнала в
/// [`InstallProbe::is_installed`].
pub fn disable_applies(mode: DisableMode, installed: bool) -> bool {
    match mode {
        DisableMode::None => false,
        DisableMode::IfInstalled => installed,
        DisableMode::IfNotInstalled => !installed,
        DisableMode::Always => true,
    }
}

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

/// Build the window. `base` = folder containing profile.lsf + images/ + sounds/ + locale/;
/// `probe` = install state for the `disable = if_installed/if_not_installed` hotspot gating
/// (the original reads the HKLM install key — see [`disable_applies`]).
pub fn build(
    profile: &Profile,
    base: &Path,
    probe: &dyn InstallProbe,
) -> Result<(SkinnedWindow<HotspotAction>, TextRenderer), String> {
    let bg = load_tga(base, &Some(profile.background.image.clone())).ok_or("bg tga")?;
    let (w, h) = bbox(&profile.background.region);
    let mask = Mask::from_polygon(&profile.background.region, w.max(bg.w), h.max(bg.h));
    let installed = probe.is_installed();

    let hotspots: Vec<Hotspot<HotspotAction>> = profile
        .hotspots
        .iter()
        .map(|hd| {
            let (l, t, r, b) = hd.rect;
            let mut hs = Hotspot::new(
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
            );
            if disable_applies(hd.disable, installed) {
                // Disabled stays for the whole session: the original marks the control at
                // creation time and the control then ignores input {ДИЗ sub_415F30 → ctl+0x2C=1}.
                hs.state = HotspotState::Disabled;
            }
            hs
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

    // {ОТСТ добавка порта} Нижняя строка поля подсказки отдана ссылке на страницу порта ([`port_link`]); подсказка переносится в поле на строку короче.
    let link = profile.tips.as_ref().map(|t| port_link(t.rect, t.font.rgb));
    let tips = profile.tips.as_ref().and_then(|t| {
        let tip_bottom = link
            .as_ref()
            .map_or(t.rect.3, |(panel, _)| panel.rect.t - 2);
        let raw = std::fs::read(base.join(&t.source)).ok()?;
        let text = TextRenderer::from_bytes(skin_ui::text::BUNDLED_FONT);
        let lines_raw = tips::parse(&decode_cp1251(&raw));
        // The original shows a RANDOM "tip of the day" each launch (not always the first). Font
        // size: the profile's `font.size` (e.g. 90) is TENTHS OF A POINT (recon: the launcher does
        // `lfHeight = -round(size * 0.1 * LOGPIXELSY/72)`), so 90 → 9pt → ~12px at 96 DPI.
        let px = ((t.font.size as f32) * 0.1 * (96.0 / 72.0)).max(8.0);
        let wrapped = if lines_raw.is_empty() {
            Vec::new()
        } else {
            let i = (next_rand(&mut rng) as usize) % lines_raw.len();
            text.wrap(&lines_raw[i], t.rect.2 - t.rect.0, px)
        };
        Some(TextPanel {
            rect: Rect::new(t.rect.0, t.rect.1, t.rect.2, tip_bottom),
            lines: wrapped,
            px,
            color: t.font.rgb | 0xFF00_0000,
        })
    });

    let strres = StrRes::parse(&decode_cp1251(
        &std::fs::read(base.join(&profile.background.title.file)).unwrap_or_default(),
    ));
    // Неразрешимый strres падает на литерал "<str_res_not_found>" — это строковый синглтон по
    // умолчанию оригинала, не запасной заголовок {ДИЗ: резолвер strres `sub_41E8E0` возвращает
    // `dword_46EB50` при промахе; синглтон инициализируется на 0x459F23..0x459F32 из литерала
    // `.rdata` на 0x5C365; заголовок идёт прямо в SetWindowTextA в `sub_41CEF0`}.
    let title = strres
        .resolve(&profile.background.title)
        .unwrap_or("<str_res_not_found>")
        .to_string();

    let (labels, hotspots) = match link {
        Some((panel, hotspot)) => (vec![panel], hotspots.into_iter().chain([hotspot]).collect()),
        None => (Vec::new(), hotspots),
    };
    let win = SkinnedWindow {
        background: bg,
        mask,
        title,
        start_sound: Some(base.join(&profile.background.sound)),
        slideshow,
        tips,
        labels,
        hotspots,
        // Original StartUp.exe icon (blue crystal figure), extracted to assets/icon.png.
        icon_png: Some(include_bytes!("../assets/icon.png").to_vec()),
    };
    Ok((win, TextRenderer::from_bytes(skin_ui::text::BUNDLED_FONT)))
}

/// Размер шрифта ссылки порта, пиксели.
const LINK_PX: f32 = 11.0;

/// Строка «KDRPort 0.1.0 · GitHub» в нижней строке поля подсказки `tips` (прямоугольник профиля `(l, t, r, b)`) и невидимая кнопка на ней: щелчок открывает страницу проекта в браузере (тот же путь, что у ссылок-кнопок профиля, [`launch::resolve`] → `Url`). {ОТСТ добавка порта}: у оригинального `StartUp.exe` ссылки нет.
pub fn port_link(tips: (i32, i32, i32, i32), rgb: u32) -> (TextPanel, Hotspot<HotspotAction>) {
    let (l, _, r, b) = tips;
    let line = (LINK_PX * 1.3).ceil() as i32;
    let rect = Rect::new(l, b - line, r, b);
    let panel = TextPanel {
        rect,
        lines: vec![format!("{} · GitHub", options::links::version_line())],
        px: LINK_PX,
        color: rgb | 0xFF00_0000,
    };
    let hotspot = Hotspot::new(
        rect,
        HotspotImages::default(),
        HotspotSounds::default(),
        HotspotAction {
            exec: Some(crate::lsf::model::Exec {
                path: options::links::GITHUB_URL.to_owned(),
                ..Default::default()
            }),
            close: false,
        },
    );
    (panel, hotspot)
}

/// Default alias map: original exe names → our binaries (extend as they land).
pub fn default_aliases() -> HashMap<String, String> {
    HashMap::from([("kdgame.exe".into(), "kdrport".into())])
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
                    // Оригинал: ShellExecuteA <= 32 ⇒ MessageBoxA("Error", MB_ICONERROR) {ДИЗ
                    // StartUp.json 0x1A670}. Решение порта (кроссплатформенно): без Win32 message
                    // box — ошибка в stderr, сессия помечается проваленной (процесс выходит ненулём
                    // после закрытия окна).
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

    /// A scriptable install probe for the disable-gating tests.
    struct FakeProbe(bool);
    impl InstallProbe for FakeProbe {
        fn is_installed(&self) -> bool {
            self.0
        }
    }

    /// Minimal uncompressed 24-bit TGA (type 2), `w×h` of solid blue — enough for `load_tga`.
    fn tiny_tga(w: u16, h: u16) -> Vec<u8> {
        let mut b = vec![0u8; 18];
        b[2] = 2; // uncompressed true-colour
        b[12..14].copy_from_slice(&w.to_le_bytes());
        b[14..16].copy_from_slice(&h.to_le_bytes());
        b[16] = 24; // bpp
        b.extend(std::iter::repeat_n([0x00u8, 0x00, 0xFF], w as usize * h as usize).flatten());
        b
    }

    /// Synthetic Launcher dir: profile.lsf with 4 hotspots exercising every disable mode,
    /// a real background TGA, no locale/ (title falls to the not-found default).
    fn launcher_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kdr_disable_{}_{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("images")).unwrap();
        std::fs::write(dir.join("images/main.tga"), tiny_tga(4, 4)).unwrap();
        std::fs::write(
            dir.join("profile.lsf"),
            r#"options { registry { install = "SOFTWARE\X" } }
               background { image = images/main.tga sound = sounds/x.wav
                            title = strres {locale/strres.txt,caption}
                            region = { 0,0, 4,0, 4,4, 0,4 } }
               hotspot { rectangle = {0,0,1,1}  action = close  disable = always }
               hotspot { rectangle = {1,0,2,1}  action = close  disable = if_installed }
               hotspot { rectangle = {2,0,3,1}  action = close  disable = if_not_installed }
               hotspot { rectangle = {3,0,4,1}  action = close }"#,
        )
        .unwrap();
        dir
    }

    fn states(dir: &Path, installed: bool) -> Vec<HotspotState> {
        let raw = std::fs::read(dir.join("profile.lsf")).unwrap();
        let profile = crate::lsf::parse(&decode_cp1251(&raw)).unwrap();
        let (win, _text) = build(&profile, dir, &FakeProbe(installed)).unwrap();
        win.hotspots.iter().map(|h| h.state).collect()
    }

    /// disable = always ⇒ Disabled under every install state {ДИЗ sub_41C8A0 mode 3}.
    #[test]
    fn disable_always_is_disabled_regardless_of_install() {
        for installed in [true, false] {
            let dir = launcher_dir("always");
            assert_eq!(
                states(&dir, installed)[0],
                HotspotState::Disabled,
                "always + installed={installed}"
            );
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// disable = if_installed ⇒ disabled only when the probe says installed {ДИЗ mode 1};
    /// the not-installed marker (the port's stand-in for a missing HKLM key) keeps it live.
    #[test]
    fn disable_if_installed_follows_the_probe() {
        let dir = launcher_dir("ifinst");
        assert_eq!(states(&dir, true)[1], HotspotState::Disabled);
        assert_eq!(states(&dir, false)[1], HotspotState::Normal);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// disable = if_not_installed is the mirror gate {ДИЗ mode 2} — this is the exact key
    /// the shipped profile spells (commented out) over the options.exe hotspot.
    #[test]
    fn disable_if_not_installed_is_the_mirror() {
        let dir = launcher_dir("ifnot");
        assert_eq!(states(&dir, false)[2], HotspotState::Disabled);
        assert_eq!(states(&dir, true)[2], HotspotState::Normal);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A hotspot without `disable` never starts Disabled, whatever the probe says.
    #[test]
    fn hotspots_without_disable_stay_live() {
        let dir = launcher_dir("plain");
        assert_eq!(states(&dir, true)[3], HotspotState::Normal);
        assert_eq!(states(&dir, false)[3], HotspotState::Normal);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An unresolvable caption strres shows the literal "<str_res_not_found>" — the original's
    /// default-string singleton {ДИЗ sub_41E8E0 → dword_46EB50 ← "<str_res_not_found>"
    /// @0x5C365, inited 0x459F23}, not an invented fallback caption.
    #[test]
    fn missing_caption_title_is_str_res_not_found() {
        let dir = launcher_dir("title"); // fixture ships no locale/strres.txt
        let raw = std::fs::read(dir.join("profile.lsf")).unwrap();
        let profile = crate::lsf::parse(&decode_cp1251(&raw)).unwrap();
        let (win, _text) = build(&profile, &dir, &FakeProbe(true)).unwrap();
        assert_eq!(win.title, "<str_res_not_found>");
        // and a RESOLVED key still wins over the default
        std::fs::create_dir_all(dir.join("locale")).unwrap();
        std::fs::write(dir.join("locale/strres.txt"), b"caption\tPCR Launcher\t\n").unwrap();
        let (win, _text) = build(&profile, &dir, &FakeProbe(true)).unwrap();
        assert_eq!(win.title, "PCR Launcher");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Ссылка порта встаёт в нижнюю строку поля подсказки, ведёт на страницу проекта и не закрывает окно.
    #[test]
    fn the_port_link_sits_in_the_last_tip_line_and_opens_the_project_page() {
        let (panel, hotspot) = port_link((287, 263, 477, 434), 0x0c9e4);
        assert_eq!(panel.rect, hotspot.rect);
        assert_eq!((panel.rect.l, panel.rect.r, panel.rect.b), (287, 477, 434));
        assert!(panel.rect.t > 263 && panel.rect.t < 434);
        assert!(panel.lines[0].contains(options::links::VERSION));
        let exec = hotspot.action.exec.clone().unwrap();
        assert_eq!(
            launch::resolve(&exec, Path::new("/game"), &default_aliases()),
            launch::Resolved::Url(options::links::GITHUB_URL.to_owned())
        );
        assert!(!hotspot.action.close);
    }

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
