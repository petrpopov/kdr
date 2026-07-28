use kdgame::level::assets::AssetError;
use kdgame::shell::Assets;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_FIXTURE: AtomicUsize = AtomicUsize::new(0);

struct Fixture {
    base: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let base = std::env::temp_dir().join(format!(
            "kdr-level-assets-{}-{}",
            std::process::id(),
            NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&base).expect("fixture directory");
        Self { base }
    }

    fn write(&self, root: &str, logical: &str, content: &[u8]) {
        let path = self.base.join(root).join(logical);
        fs::create_dir_all(path.parent().expect("fixture parent")).expect("fixture parents");
        fs::write(path, content).expect("fixture file");
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
    }
}

const ROOTS: [&str; 8] = [
    "Data_unpacked/kdr_scripts",
    "Data_unpacked/kdr_maps",
    "Data_unpacked/kdr_textures",
    "Data_unpacked/kdr_pictures",
    "Data_unpacked/kdr_sounds_new",
    "Data_unpacked/kdr_sounds",
    "Data_unpacked/datavz",
    "",
];

#[test]
fn indexed_overlays_normalize_and_first_root_wins() {
    let fixture = Fixture::new();
    for (i, root) in ROOTS.into_iter().enumerate() {
        fixture.write(root, "Maps/Mixed.mllev", format!("root-{i}").as_bytes());
    }
    fixture.write(
        "Data_unpacked/kdr_scripts",
        "Shaders/House.shader",
        b"// \xcf\xf0\xe8\xe2\xe5\xf2\nshader",
    );
    fixture.write(
        "Data_unpacked/kdr_scripts",
        "Scripts/startlevel.txt",
        b"\xef\xbb\xbf \r\n House \n",
    );
    fixture.write(
        "Data_unpacked/kdr_textures",
        "Pictures/Texture.TGA",
        &tga_1x1_red(),
    );

    let assets = Assets::new(fixture.base.clone());
    assert_eq!(assets.level_bytes("mIxEd").unwrap(), b"root-0");
    assert_eq!(
        assets.level_shader_text("hOuSe").unwrap(),
        String::from_utf8_lossy(b"// \xcf\xf0\xe8\xe2\xe5\xf2\nshader")
    );
    assert_eq!(assets.start_level().unwrap(), "House");
    assert_eq!(
        assets
            .texture_rgba("./\\pictures\\texture.tga")
            .unwrap()
            .rgba,
        [255, 0, 0, 255]
    );
}

#[test]
fn every_overlay_position_has_the_documented_first_wins_priority() {
    for (winner, root) in ROOTS.into_iter().enumerate() {
        let fixture = Fixture::new();
        for (index, lower_root) in ROOTS.into_iter().enumerate().skip(winner) {
            fixture.write(
                lower_root,
                "Maps/Priority.mllev",
                format!("root-{index}").as_bytes(),
            );
        }
        let assets = Assets::new(fixture.base.clone());
        assert_eq!(
            assets.level_bytes("priority").unwrap(),
            format!("root-{winner}").as_bytes(),
            "{root} must precede lower overlays"
        );
    }
}

#[test]
fn missing_assets_are_structured_and_texture_diagnostics_are_deduplicated() {
    let fixture = Fixture::new();
    let assets = Assets::new(fixture.base.clone());

    assert!(matches!(
        assets.level_bytes("missing"),
        Err(AssetError::Missing { .. })
    ));
    assert!(matches!(
        assets.texture_rgba("Pictures/Missing.TGA"),
        Err(AssetError::Missing { .. })
    ));
    assert!(matches!(
        assets.texture_rgba(".\\pictures\\missing.tga"),
        Err(AssetError::Missing { .. })
    ));
    assert_eq!(
        assets.drain_missing_texture_diagnostics(),
        vec!["pictures/missing.tga"]
    );
    assert!(assets.drain_missing_texture_diagnostics().is_empty());
}

#[test]
fn level_names_cannot_traverse_or_contain_separators() {
    let fixture = Fixture::new();
    let assets = Assets::new(fixture.base.clone());
    for name in ["", "a/b", "a\\b", "..", "../house", "house.."] {
        assert!(matches!(
            assets.level_bytes(name),
            Err(AssetError::InvalidLevelName { .. })
        ));
        assert!(matches!(
            assets.level_shader_text(name),
            Err(AssetError::InvalidLevelName { .. })
        ));
    }
}

#[cfg(unix)]
#[test]
fn index_skips_symlinks_that_escape_the_overlay_root() {
    use std::os::unix::fs::symlink;

    let fixture = Fixture::new();
    let outside = fixture.base.with_extension("outside");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("escape.mllev"), b"outside").unwrap();
    let root = fixture.base.join("Data_unpacked/kdr_scripts/Maps");
    fs::create_dir_all(&root).unwrap();
    symlink(outside.join("escape.mllev"), root.join("escape.mllev")).unwrap();

    let assets = Assets::new(fixture.base.clone());
    assert!(matches!(
        assets.level_bytes("escape"),
        Err(AssetError::Missing { .. })
    ));
    let _ = fs::remove_dir_all(outside);
}

fn tga_1x1_red() -> Vec<u8> {
    let mut tga = vec![0; 18];
    tga[2] = 2;
    tga[12] = 1;
    tga[14] = 1;
    tga[16] = 24;
    tga.extend_from_slice(&[0, 0, 255]);
    tga
}
