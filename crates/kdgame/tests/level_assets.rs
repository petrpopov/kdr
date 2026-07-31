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

/// `has_level` exists so the map-change wiring can ask "did this level ship?" on every key press
/// without paying a read of up to 5.6 MB (`stone_park.mllev`) for the answer, so what it must not
/// do is open the file. The observable form of that: a map deleted after the index was built still
/// reports as present, while `level_bytes` for it now fails. Both halves are asserted, because a
/// reimplementation in terms of `level_bytes(..).is_ok()` would pass the first half alone.
#[test]
fn has_level_answers_from_the_index_without_reading_the_map() {
    let fixture = Fixture::new();
    fixture.write("Data_unpacked/kdr_maps", "Maps/h_house.mllev", b"level");
    let assets = Assets::new(fixture.base.clone());

    assert!(assets.has_level("h_house"));
    assert!(assets.has_level("H_House"), "the index is case-insensitive");
    // `mutant_city` is the shape of the real case this guards: a level `levels.txt` names but
    // whose map the game never shipped (27 of the table's 58 rows are like it).
    assert!(!assets.has_level("mutant_city"));

    fs::remove_file(
        fixture
            .base
            .join("Data_unpacked/kdr_maps/Maps/h_house.mllev"),
    )
    .expect("remove the indexed map");
    assert!(
        assets.has_level("h_house"),
        "has_level must answer from the index, not by opening the file"
    );
    assert!(
        assets.level_bytes("h_house").is_err(),
        "the file really is gone, so a reading implementation would now say no"
    );
}

/// Names that cannot address a map at all are not maps. Shares `level_path`'s rule with
/// `level_bytes`, so a caller cannot smuggle a traversal past the cheap check.
#[test]
fn has_level_rejects_names_that_cannot_address_a_map() {
    let fixture = Fixture::new();
    fixture.write("Data_unpacked/kdr_maps", "Maps/h_house.mllev", b"level");
    let assets = Assets::new(fixture.base.clone());

    for name in ["", "../h_house", "Maps/h_house", "a\\b"] {
        assert!(!assets.has_level(name), "{name:?}");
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
fn texture_extension_fallback_resolves_a_dds_sibling_and_is_diagnosed() {
    // Mirrors the shipped-corpus gap M2.3 fixes: shader text asks for `Art/Graffity_1.tga`,
    // but only `Art/Graffity_1.dds` is on disk in the same directory.
    let fixture = Fixture::new();
    fixture.write(
        "Data_unpacked/kdr_textures",
        "Art/Graffity_1.dds",
        &dds_1x1_a8r8g8b8(0x11, 0x22, 0x33, 0x80),
    );
    let assets = Assets::new(fixture.base.clone());

    let texture = assets.texture_rgba("Art/Graffity_1.tga").unwrap();
    assert_eq!(texture.rgba, [0x11, 0x22, 0x33, 0x80]);
    assert_eq!(
        assets.drain_texture_fallback_diagnostics(),
        vec![(
            "art/graffity_1.tga".to_owned(),
            "art/graffity_1.dds".to_owned()
        )]
    );
    // Draining is destructive, same convention as `drain_missing_texture_diagnostics`.
    assert!(assets.drain_texture_fallback_diagnostics().is_empty());
}

#[test]
fn texture_fallback_diagnostics_peek_is_non_destructive() {
    // `GameScene` reports this record per level load without emptying it (see
    // `texture_fallback_diagnostics` in shell/assets.rs), so a whole-run consumer such as the
    // level corpus test still sees every fallback across every level it loads.
    let fixture = Fixture::new();
    fixture.write(
        "Data_unpacked/kdr_textures",
        "Art/Graffity_1.dds",
        &dds_1x1_a8r8g8b8(0x11, 0x22, 0x33, 0x80),
    );
    let assets = Assets::new(fixture.base.clone());
    assets.texture_rgba("Art/Graffity_1.tga").unwrap();

    let expected = vec![(
        "art/graffity_1.tga".to_owned(),
        "art/graffity_1.dds".to_owned(),
    )];
    assert_eq!(assets.texture_fallback_diagnostics(), expected);
    // A second peek must see the same record: unlike `drain_texture_fallback_diagnostics`,
    // peeking must not consume it.
    assert_eq!(assets.texture_fallback_diagnostics(), expected);
    assert_eq!(assets.drain_texture_fallback_diagnostics(), expected);
    assert!(assets.texture_fallback_diagnostics().is_empty());
}

#[test]
fn texture_extension_fallback_does_not_fire_when_the_exact_path_exists() {
    let fixture = Fixture::new();
    fixture.write("Data_unpacked/kdr_textures", "Art/Both.tga", &tga_1x1_red());
    fixture.write(
        "Data_unpacked/kdr_textures",
        "Art/Both.dds",
        &dds_1x1_a8r8g8b8(0, 0xFF, 0, 0xFF),
    );
    let assets = Assets::new(fixture.base.clone());

    // The exact match wins (rule 1) even though an alternate-extension sibling also exists.
    assert_eq!(
        assets.texture_rgba("Art/Both.tga").unwrap().rgba,
        [255, 0, 0, 255]
    );
    assert!(assets.drain_texture_fallback_diagnostics().is_empty());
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

/// Builds a minimal 1x1 uncompressed `A8R8G8B8` DDS, matching the pixel-format variant the
/// shipped level textures use (masks `00FF0000/0000FF00/000000FF/FF000000`).
fn dds_1x1_a8r8g8b8(r: u8, g: u8, b: u8, a: u8) -> Vec<u8> {
    let mut dds = vec![0u8; 128];
    dds[0..4].copy_from_slice(b"DDS ");
    dds[4..8].copy_from_slice(&124u32.to_le_bytes());
    dds[12..16].copy_from_slice(&1u32.to_le_bytes()); // height
    dds[16..20].copy_from_slice(&1u32.to_le_bytes()); // width
    dds[76..80].copy_from_slice(&32u32.to_le_bytes()); // DDS_PIXELFORMAT.dwSize
    dds[80..84].copy_from_slice(&0x41u32.to_le_bytes()); // DDPF_ALPHAPIXELS | DDPF_RGB
    dds[88..92].copy_from_slice(&32u32.to_le_bytes()); // dwRGBBitCount
    dds[92..96].copy_from_slice(&0x00FF_0000u32.to_le_bytes()); // R mask
    dds[96..100].copy_from_slice(&0x0000_FF00u32.to_le_bytes()); // G mask
    dds[100..104].copy_from_slice(&0x0000_00FFu32.to_le_bytes()); // B mask
    dds[104..108].copy_from_slice(&0xFF00_0000u32.to_le_bytes()); // A mask
    dds.extend_from_slice(&[b, g, r, a]);
    dds
}

/// A 2x2 uncompressed `A8R8G8B8` DDS with `DDSD_MIPMAPCOUNT` set and one 1x1 mip level beyond the
/// base -- M2.7 item 2's "prefer the shipped mips over generated ones" fixture.
fn dds_2x2_a8r8g8b8_with_one_mip(base: (u8, u8, u8, u8), mip: (u8, u8, u8, u8)) -> Vec<u8> {
    let mut dds = vec![0u8; 128];
    dds[0..4].copy_from_slice(b"DDS ");
    dds[4..8].copy_from_slice(&124u32.to_le_bytes());
    dds[8..12].copy_from_slice(&0x2_0000u32.to_le_bytes()); // DDSD_MIPMAPCOUNT
    dds[12..16].copy_from_slice(&2u32.to_le_bytes()); // height
    dds[16..20].copy_from_slice(&2u32.to_le_bytes()); // width
    dds[28..32].copy_from_slice(&2u32.to_le_bytes()); // dwMipMapCount
    dds[76..80].copy_from_slice(&32u32.to_le_bytes()); // DDS_PIXELFORMAT.dwSize
    dds[80..84].copy_from_slice(&0x41u32.to_le_bytes()); // DDPF_ALPHAPIXELS | DDPF_RGB
    dds[88..92].copy_from_slice(&32u32.to_le_bytes()); // dwRGBBitCount
    dds[92..96].copy_from_slice(&0x00FF_0000u32.to_le_bytes()); // R mask
    dds[96..100].copy_from_slice(&0x0000_FF00u32.to_le_bytes()); // G mask
    dds[100..104].copy_from_slice(&0x0000_00FFu32.to_le_bytes()); // B mask
    dds[104..108].copy_from_slice(&0xFF00_0000u32.to_le_bytes()); // A mask
    let (r, g, b, a) = base;
    for _ in 0..4 {
        dds.extend_from_slice(&[b, g, r, a]);
    }
    let (r, g, b, a) = mip;
    dds.extend_from_slice(&[b, g, r, a]);
    dds
}

#[test]
fn dds_texture_carries_its_own_shipped_mip_chain() {
    let fixture = Fixture::new();
    fixture.write(
        "Data_unpacked/kdr_textures",
        "Art/Mip.dds",
        &dds_2x2_a8r8g8b8_with_one_mip((0x11, 0x22, 0x33, 0xFF), (0x44, 0x55, 0x66, 0xFF)),
    );
    let assets = Assets::new(fixture.base.clone());
    let texture = assets.texture_rgba("Art/Mip.dds").unwrap();
    assert_eq!((texture.width, texture.height), (2, 2));
    assert_eq!(&texture.rgba[0..4], &[0x11, 0x22, 0x33, 0xFF]);
    assert_eq!(texture.shipped_mips.len(), 1);
    assert_eq!(
        (
            texture.shipped_mips[0].width,
            texture.shipped_mips[0].height
        ),
        (1, 1)
    );
    assert_eq!(texture.shipped_mips[0].rgba, [0x44, 0x55, 0x66, 0xFF]);
}

#[test]
fn dds_texture_without_mipmapcount_flag_has_no_shipped_mips() {
    let fixture = Fixture::new();
    fixture.write(
        "Data_unpacked/kdr_textures",
        "Art/Single.dds",
        &dds_1x1_a8r8g8b8(1, 2, 3, 4),
    );
    let assets = Assets::new(fixture.base.clone());
    let texture = assets.texture_rgba("Art/Single.dds").unwrap();
    assert!(texture.shipped_mips.is_empty());
}

#[test]
fn tga_texture_never_has_shipped_mips() {
    let fixture = Fixture::new();
    fixture.write(
        "Data_unpacked/kdr_textures",
        "Pictures/Plain.tga",
        &tga_1x1_red(),
    );
    let assets = Assets::new(fixture.base.clone());
    let texture = assets.texture_rgba("Pictures/Plain.tga").unwrap();
    assert!(texture.shipped_mips.is_empty());
}
