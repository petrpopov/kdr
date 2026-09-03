//! Cross-platform single-instance guard. The original `kdgame.exe` used the named mutex
//! `CheckExistInstanceForPowerOfLaw`; the port uses an exclusive lock file, like `startup`.
use fs2::FileExt;
use std::fs::File;

/// Holds the lock for the process lifetime. `None` means another instance already owns it.
pub struct InstanceGuard(#[allow(dead_code)] Option<File>);

impl InstanceGuard {
    pub fn acquire() -> Option<Self> {
        // ⭐ Headless-прогонщик (`kdr-harness`): сцену можно крутить в нескольких процессах
        // сразу (прогон сценариев + живая игра рядом), и lock-файл одного экземпляра на то
        // «нет окна — нет и конфликта поверх игрового поля» не нужен. Переменную ставит
        // сам harness; оконный запуск её не видит и держит прежнее поведение.
        if std::env::var_os("KDR_NO_INSTANCE_LOCK").is_some_and(|value| value == "1") {
            return Some(Self(None));
        }
        let path = std::env::temp_dir().join("kdr_poweroflaw.lock");
        let file = File::create(path).ok()?;
        file.try_lock_exclusive().ok()?;
        Some(Self(Some(file)))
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
