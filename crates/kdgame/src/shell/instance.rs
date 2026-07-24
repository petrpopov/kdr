//! Cross-platform single-instance guard. The original `kdgame.exe` used the named mutex
//! `CheckExistInstanceForPowerOfLaw`; the port uses an exclusive lock file, like `startup`.
use fs2::FileExt;
use std::fs::File;

/// Holds the lock for the process lifetime. `None` means another instance already owns it.
pub struct InstanceGuard(#[allow(dead_code)] File);

impl InstanceGuard {
    pub fn acquire() -> Option<Self> {
        let path = std::env::temp_dir().join("kdr_poweroflaw.lock");
        let file = File::create(path).ok()?;
        file.try_lock_exclusive().ok()?;
        Some(Self(file))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_a_second_guard_while_the_first_is_alive() {
        let first = InstanceGuard::acquire();
        assert!(first.is_some());
        assert!(InstanceGuard::acquire().is_none());
    }
}
