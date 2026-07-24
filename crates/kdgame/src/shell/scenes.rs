//! Boot/menu scenes built on `skin_ui` + `video`.
use std::path::PathBuf;

/// The shipped game-data layout under a ParadiseCrackedRemaster installation.
pub struct Assets {
    pub base: PathBuf,
}

impl Assets {
    pub fn new(base: PathBuf) -> Self {
        Self { base }
    }

    fn scripts(&self) -> PathBuf {
        self.base.join("Data_unpacked/kdr_scripts/Scripts")
    }

    /// `interface/<Name>.txt` screen definition.
    pub fn screen_file(&self, name: &str) -> PathBuf {
        self.scripts().join("interface").join(format!("{name}.txt"))
    }

    /// Resolve a path referenced by interface TSV: scripts-root first, game-root fallback.
    pub fn asset(&self, rel: &str) -> PathBuf {
        let scripts_path = self.scripts().join(rel);
        if scripts_path.exists() {
            scripts_path
        } else {
            self.base.join(rel)
        }
    }

    /// Logical boot-film name → offline-transcoded H.264 stream beside the original Bink.
    pub fn film(&self, name: &str) -> PathBuf {
        self.base.join("Video").join(format!("{name}.h264"))
    }

    /// Menu-widget `.bik` reference → its offline-transcoded `.h264` sibling.
    pub fn clip(&self, rel: &str) -> PathBuf {
        let h264 = rel
            .strip_suffix(".bik")
            .or_else(|| rel.strip_suffix(".BIK"))
            .unwrap_or(rel)
            .to_owned()
            + ".h264";
        self.asset(&h264)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assets_resolve_screens_films_and_transcoded_clips() {
        let base = std::path::PathBuf::from("/game");
        let assets = Assets::new(base.clone());

        assert_eq!(
            assets.screen_file("MainMenu"),
            base.join("Data_unpacked/kdr_scripts/Scripts/interface/MainMenu.txt")
        );
        assert_eq!(assets.film("pub_logo"), base.join("Video/pub_logo.h264"));
        assert_eq!(
            assets.clip("binks-kdr/rain.bik"),
            base.join("binks-kdr/rain.h264")
        );
    }
}
