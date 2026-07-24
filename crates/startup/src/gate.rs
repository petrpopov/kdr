//! Launch gate: install check (adapted; no registry read by default) + no_run single-instance lock.
use std::path::{Path, PathBuf};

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
pub struct SingleInstance {
    _lock: std::fs::File,
}
impl SingleInstance {
    /// Returns None if another instance already holds the lock.
    pub fn acquire(dir: &Path) -> Option<Self> {
        use std::io::Write;
        let path = dir.join(".startup.lock");
        // create_new fails if it exists AND is fresh; to be robust across crashes we use try-lock semantics:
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
        let dir = std::env::temp_dir().join(format!("kdr_lock_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let a = SingleInstance::acquire(&dir).expect("first");
        assert!(SingleInstance::acquire(&dir).is_none()); // second blocked while `a` alive
        drop(a);
    }
}
