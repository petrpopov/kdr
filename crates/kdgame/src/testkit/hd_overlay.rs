//! Синтетический HD-слой для тестов и замеров: картинки экранов настоящей игры, увеличенные «ближайшим» в [`crate::shell::HD_SCALE`] раз и положенные во временный `kdrport_hd/common/`. Нужен, чтобы проверять HD-путь меню, не завися от того, доложил ли владелец настоящие HD-файлы.

use crate::data::vfs::Assets;
use std::path::{Path, PathBuf};

/// Временный корень: `<корень>/kdrport_update/` (пустой, только якорь для поиска соседа) и `<корень>/kdrport_hd/common/...`.
pub struct HdOverlay {
    root: PathBuf,
    written: std::cell::Cell<usize>,
}

impl HdOverlay {
    #[must_use]
    pub fn new(tag: &str) -> Self {
        // Тесты идут параллельно в одном процессе: у каждого слоя свой каталог.
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let serial = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "kdr-hdoverlay-{tag}-{}-{serial}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("kdrport_update")).expect("временный каталог");
        std::fs::create_dir_all(root.join("kdrport_hd/common")).expect("временный каталог");
        Self {
            root,
            written: std::cell::Cell::new(0),
        }
    }

    /// `Assets` игры `game` с этим слоем сверху.
    #[must_use]
    pub fn assets(&self, game: &Path) -> Assets {
        Assets::with_update_dirs(game.to_path_buf(), "", &[self.root.join("kdrport_update")])
    }

    /// Сколько картинок положено.
    #[must_use]
    pub fn written(&self) -> usize {
        self.written.get()
    }

    /// Кладёт HD-версию картинки `logical`: оригинал из `assets`, каждый пиксель — блок `HD_SCALE`×`HD_SCALE`. `false` — оригинала нет или он не читается.
    pub fn add(&self, assets: &Assets, logical: &str) -> bool {
        let Ok(source) = std::fs::read(assets.asset(logical)) else {
            return false;
        };
        let Ok(original) = skin_ui::tga::decode_picture(&source) else {
            return false;
        };
        let k = crate::shell::HD_SCALE;
        let (w, h) = (original.w * k, original.h * k);
        let mut bytes = vec![0u8; 18];
        bytes[2] = 2;
        bytes[12..14].copy_from_slice(&(w as u16).to_le_bytes());
        bytes[14..16].copy_from_slice(&(h as u16).to_le_bytes());
        bytes[16] = 32;
        bytes[17] = 0x28;
        bytes.reserve((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                let pixel = original.px[((y / k) * original.w + x / k) as usize];
                bytes.extend_from_slice(&pixel.to_le_bytes());
            }
        }
        let path = self.root.join("kdrport_hd/common").join(logical);
        std::fs::create_dir_all(path.parent().expect("родитель")).expect("каталог");
        std::fs::write(path, bytes).expect("запись");
        self.note_source(logical, &source);
        self.written.set(self.written.get() + 1);
        true
    }

    /// Кладёт HD-версию ролика `logical` (логическое имя его `.bik`, например `polmis/binks/tr.bik`): файл `mkv` копируется под именем `.mkv`, в опись идёт сумма настоящего `.bik` по пути `bik`.
    pub fn add_video(&self, logical: &str, mkv: &Path, bik: &Path) {
        let stem = logical.rsplit_once('.').map_or(logical, |(stem, _)| stem);
        let path = self
            .root
            .join("kdrport_hd/common")
            .join(format!("{stem}.mkv"));
        std::fs::create_dir_all(path.parent().expect("родитель")).expect("каталог");
        std::fs::copy(mkv, path).expect("копия ролика");
        self.note_source(logical, &std::fs::read(bik).expect("оригинал ролика"));
    }

    /// Строка описи HD-слоя ([`crate::data::vfs::HD_MANIFEST_NAME`]): из какого оригинала сделан HD-файл `logical`.
    pub fn note_source(&self, logical: &str, original: &[u8]) {
        use std::io::Write as _;
        let path = self
            .root
            .join("kdrport_hd/common")
            .join(crate::data::vfs::HD_MANIFEST_NAME);
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .expect("опись");
        writeln!(file, "{:08x}\t{logical}", crc32fast::hash(original)).expect("опись");
    }

    /// Кладёт HD-версии всех картинок листа `Scripts/interface/<screen>.txt`.
    pub fn add_screen(&self, assets: &Assets, screen: &str) {
        let Some(sheet) = crate::shell::load_screen(assets, screen) else {
            return;
        };
        for logical in crate::level::ui::screen_assets(&sheet.model).pictures {
            self.add(assets, &logical);
        }
    }
}

impl Drop for HdOverlay {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}
