//! Launch gate: install check (adapted; no registry read by default) + no_run single-instance lock.
use std::path::PathBuf;

/// Whether the game is considered installed. Default impl = always installed (we ARE the install),
/// unless an explicit "not installed" marker file is present. A Windows build may swap in a
/// registry-reading impl behind this trait.
pub trait InstallProbe {
    fn is_installed(&self) -> bool;
}

pub struct AssumeInstalled {
    pub marker: Option<PathBuf>,
}
impl InstallProbe for AssumeInstalled {
    fn is_installed(&self) -> bool {
        match &self.marker {
            Some(m) => !m.exists(),
            None => true,
        }
    }
}

/// Cross-platform single-instance guard via an exclusive lock file. Held for process lifetime.
///
/// The lock file lives in the system TEMP dir, never in the game's `Launcher/` folder: the
/// original holds a kernel mutex (`CreateMutexA("CheckRecurrentStart…")`, `sub_41DA60`) and
/// leaves NO artifact anywhere, while a file left behind in the game dir reads as launcher
/// garbage [audit С-9]. The file itself is NOT the guard — the advisory `flock` on it is —
/// so it is deliberately not unlinked on exit: unlinking would open a race where a second
/// launcher locks the dead inode while a third locks a fresh file, and a crashed process's
/// stale file blocks nothing (flock dies with the fd). The name is per-user so two users
/// sharing `/tmp` on Linux cannot deadlock on each other's permissions.
pub struct SingleInstance {
    _lock: std::fs::File,
}
impl SingleInstance {
    /// Returns None if another instance already holds the lock.
    pub fn acquire() -> Option<Self> {
        use std::io::Write;
        let path = lock_path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let file = std::fs::OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .open(&path)
            .ok()?;
        if !try_lock_exclusive(&file) {
            return None;
        }
        let _ = writeln!(&file, "{}", std::process::id());
        Some(Self { _lock: file })
    }
}

/// Where the single-instance lock file sits: the per-user system temp dir.
#[must_use]
pub fn lock_path() -> PathBuf {
    let user = std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .unwrap_or_default();
    std::env::temp_dir().join(format!(".startup.{user}.lock"))
}

#[cfg(unix)]
fn try_lock_exclusive(f: &std::fs::File) -> bool {
    // flock LOCK_EX|LOCK_NB via the cross-platform `fs2` crate (no unsafe libc calls).
    fs2::FileExt::try_lock_exclusive(f).is_ok()
}
#[cfg(windows)]
fn try_lock_exclusive(f: &std::fs::File) -> bool {
    fs2::FileExt::try_lock_exclusive(f).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn assume_installed_default_true() {
        assert!(AssumeInstalled { marker: None }.is_installed());
    }
    #[test]
    fn marker_flags_not_installed() {
        let dir = std::env::temp_dir().join(format!("kdr_gate_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let m = dir.join("NOT_INSTALLED");
        std::fs::write(&m, b"x").unwrap();
        assert!(!AssumeInstalled { marker: Some(m) }.is_installed());
    }
    #[test]
    fn second_instance_blocked() {
        let a = SingleInstance::acquire().expect("first");
        assert!(SingleInstance::acquire().is_none()); // second blocked while `a` alive
        drop(a);
    }

    /// The original's mutex leaves no artifact, and the game dir must stay clean: the lock
    /// file belongs to the TEMP dir, never to `Launcher/` [audit С-9].
    #[test]
    fn lock_file_lives_in_temp_not_the_game_dir() {
        let game_dir = std::env::temp_dir().join(format!("kdr_lockclean_{}", std::process::id()));
        std::fs::create_dir_all(&game_dir).unwrap();
        let _a = SingleInstance::acquire().expect("first");
        assert!(
            !game_dir.join(".startup.lock").exists(),
            "no lock artifact may appear in the game dir"
        );
        assert!(lock_path().starts_with(std::env::temp_dir()));
        let _ = std::fs::remove_dir_all(&game_dir);
    }
}
