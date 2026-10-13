//! StartUp launcher entry point.
use startup::reg_export::{write_reg, RegValue};
use std::path::{Path, PathBuf};

/// Write `install.reg` into `base`, describing the HKLM install key = the (absolute) game dir.
/// The original never touches the registry; we emit an importable `.reg` instead, and only on
/// the explicit `--export-reg` flag, so the registry stays clean by default. Returns the path.
pub fn export_reg(base: &Path) -> std::io::Result<PathBuf> {
    // The install "data" is the game directory path; canonicalize best-effort.
    let abs = std::fs::canonicalize(base).unwrap_or_else(|_| base.to_path_buf());
    let out = base.join("install.reg");
    write_reg(
        &out,
        "HKEY_LOCAL_MACHINE\\SOFTWARE\\MiST land\\PowerOfLawMissions",
        &[RegValue {
            name: "install".into(),
            data: abs.to_string_lossy().into_owned(),
        }],
    )?;
    Ok(out)
}

fn main() {
    options::init_build_version!();
    // `--export-reg [dir]`: emit install.reg (no window). Registry stays clean by default.
    let mut args = std::env::args();
    let _exe = args.next();
    let first = args.next();
    if first.as_deref() == Some("--export-reg") {
        let base = args
            .next()
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        match export_reg(&base) {
            Ok(p) => println!("wrote {}", p.display()),
            Err(e) => {
                eprintln!("export-reg error: {e}");
                std::process::exit(2);
            }
        }
        return;
    }

    // Base dir = folder of the executable's parent game dir, or arg[1], or CWD/Launcher.
    let base = first
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("Launcher"));
    let raw = match std::fs::read(base.join("profile.lsf")) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("cannot read profile.lsf in {}: {e}", base.display());
            std::process::exit(2);
        }
    };
    let text_bytes = startup::strres::decode_cp1251(&raw);
    let profile = match startup::lsf::parse(&text_bytes) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("parse error: {e}");
            std::process::exit(2);
        }
    };
    // Single-instance guard (no_run self-recurrence). The lock file lives in the TEMP dir —
    // the game dir stays clean (the original is a kernel mutex, no artifact at all).
    let _lock = startup::gate::SingleInstance::acquire();
    if _lock.is_none() {
        eprintln!("already running");
        return;
    }

    let (win, text) = match startup::app::build(
        &profile,
        &base,
        // Install state for `disable = if_installed/if_not_installed` gating. Default: we ARE
        // the install (marker None) — a Windows build can swap a registry-reading probe in.
        &startup::gate::AssumeInstalled { marker: None },
    ) {
        Ok(x) => x,
        Err(e) => {
            eprintln!("build error: {e}");
            std::process::exit(2);
        }
    };
    // PlaySoundA is a single voice: a new sound (hover/click) stops the intro melody —
    // CpalSoundPlayer::new_single_voice reproduces that; the mixing default is for menus.
    let sound = skin_ui::audio::CpalSoundPlayer::new_single_voice();
    // A failed hotspot launch must not end in exit code 0: the original reports it with a
    // MessageBox (see `app::on_action`); the port's stderr line + this flag exit non-zero.
    let launch_failed = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let cb = startup::app::on_action(base, launch_failed.clone());
    let result = match sound {
        Some(s) => skin_ui::window::run(win, text, s, cb),
        None => skin_ui::window::run(win, text, skin_ui::audio::SilentPlayer, cb),
    };
    if let Err(e) = result {
        eprintln!("startup: window failed: {e}");
        std::process::exit(1);
    }
    if launch_failed.load(std::sync::atomic::Ordering::SeqCst) {
        std::process::exit(3);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_reg_writes_hklm_install_file() {
        let dir = std::env::temp_dir().join(format!("kdr_export_reg_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let out = export_reg(&dir).expect("export_reg writes install.reg");
        assert_eq!(out, dir.join("install.reg"));
        let content = std::fs::read_to_string(&out).expect("install.reg readable");
        assert!(
            content.contains("[HKEY_LOCAL_MACHINE\\SOFTWARE\\MiST land\\PowerOfLawMissions]"),
            "missing HKLM key header:\n{content}"
        );
        assert!(
            content.contains("\"install\"="),
            "missing install value:\n{content}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
