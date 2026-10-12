//! Замеры корпуса, привязанные к ВЕРСИИ данных, а не зашитые в тест.
//!
//! Корпусный тест раньше писал `assert_eq!(widgets, 363)`: число верно для одной поставки (2.04) и
//! краснеет на другой (2.05 добавил `JournalSheet_.txt`) при правильном читателе. Теперь такое
//! число — замер: [`Measured::check`] сверяет его со снимком своей версии данных в
//! `oracle/reference/<набор>/<отпечаток>/<ключ>`, где отпечаток — хеш входных файлов набора.
//! Снимка для этих данных нет — замер не проверяется (тест печатает отпечаток); записать снимок:
//! `KDR_BLESS_SNAPSHOT=1`. Инварианты (каждый виджет разобран, каждый шрифт есть) остаются
//! обычными проверками.

use std::fmt::Debug;
use std::path::PathBuf;

/// FNV-1a 64 над кусками байт (граница куска входит в хеш).
pub fn fingerprint<'a>(chunks: impl IntoIterator<Item = &'a [u8]>) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for chunk in chunks {
        for byte in chunk {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash ^= chunk.len() as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// Снимок замеров одного набора для одной версии данных.
pub struct Measured {
    dir: PathBuf,
    bless: bool,
    known: bool,
}

impl Measured {
    /// `set` — имя набора (`interface`), `fingerprint` — отпечаток его входов.
    pub fn new(set: &str, fingerprint: &str) -> Self {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("oracle/reference")
            .join(set)
            .join(fingerprint);
        let bless = std::env::var_os("KDR_BLESS_SNAPSHOT").is_some();
        let known = dir.is_dir();
        if !known && !bless {
            eprintln!(
                "skip замеров: нет снимка `{set}` для этих данных (отпечаток {fingerprint}); \
                 записать: KDR_BLESS_SNAPSHOT=1"
            );
        }
        Self { dir, bless, known }
    }

    /// Сверяет замер `key` со снимком (или записывает его при `KDR_BLESS_SNAPSHOT`).
    ///
    /// # Panics
    /// Замер разошёлся со снимком своей версии данных, или снимок есть, а этого ключа в нём нет.
    pub fn check(&self, key: &str, value: impl Debug) {
        let text = format!("{value:#?}\n");
        let path = self.dir.join(key);
        if self.bless {
            std::fs::create_dir_all(&self.dir).expect("каталог снимка");
            std::fs::write(&path, &text).expect("записать замер");
            return;
        }
        if !self.known {
            return;
        }
        let expected = std::fs::read_to_string(&path).unwrap_or_else(|_| {
            panic!(
                "в снимке {} нет замера `{key}` (новый замер — KDR_BLESS_SNAPSHOT=1)",
                self.dir.display()
            )
        });
        assert_eq!(
            text, expected,
            "замер `{key}` разошёлся со снимком этих данных"
        );
    }
}
