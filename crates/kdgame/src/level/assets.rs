//! Typed level, shader, and texture access over the shared game-data overlays.
use crate::level::dds;
use crate::shell::assets::normalize_logical;
use crate::shell::Assets;
use skin_ui::raster::Canvas;
use std::fmt;
use std::io;

#[derive(Debug)]
pub enum AssetError {
    InvalidLevelName {
        name: String,
    },
    Missing {
        logical: String,
    },
    Io {
        logical: String,
        context: &'static str,
        source: io::Error,
    },
    DecodeTexture {
        logical: String,
        source: skin_ui::tga::TgaError,
    },
    DecodeDds {
        logical: String,
        source: dds::DdsError,
    },
    InvalidText {
        logical: String,
        context: &'static str,
    },
    InvalidTexture {
        width: u32,
        height: u32,
        rgba_len: usize,
    },
}

impl fmt::Display for AssetError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidLevelName { name } => write!(formatter, "invalid level name {name:?}"),
            Self::Missing { logical } => write!(formatter, "asset not found: {logical}"),
            Self::Io {
                logical,
                context,
                source,
            } => write!(formatter, "cannot {context} {logical}: {source}"),
            Self::DecodeTexture { logical, source } => {
                write!(formatter, "cannot decode texture {logical}: {source}")
            }
            Self::DecodeDds { logical, source } => {
                write!(formatter, "cannot decode DDS texture {logical}: {source}")
            }
            Self::InvalidText { logical, context } => {
                write!(formatter, "invalid text in {logical} ({context})")
            }
            Self::InvalidTexture {
                width,
                height,
                rgba_len,
            } => write!(
                formatter,
                "invalid RGBA texture {width}x{height}: got {rgba_len} bytes"
            ),
        }
    }
}

impl std::error::Error for AssetError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::DecodeTexture { source, .. } => Some(source),
            Self::DecodeDds { source, .. } => Some(source),
            _ => None,
        }
    }
}

/// A renderer-neutral RGBA8 texture, tightly packed in top-left row order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodedTexture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    /// This texture's own shipped mip levels beyond level 0, in order, decoded verbatim from the
    /// source DDS file's embedded chain -- NEVER resampled by this port (M2.7 item 2: "prefer the
    /// shipped mips over generated ones where they exist"). Always empty for a TGA-sourced
    /// texture, the checkerboard fallback, or a DDS file that ships only one level;
    /// `gpu.rs`'s texture upload generates its own chain by hand only when this is empty (and the
    /// material does not say `nomipmap`).
    pub shipped_mips: Vec<MipLevel>,
}

/// One shipped DDS mip level beyond a [`DecodedTexture`]'s own level 0. See
/// [`DecodedTexture::shipped_mips`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MipLevel {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl DecodedTexture {
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Result<Self, AssetError> {
        validate_rgba_dimensions(width, height, rgba.len())?;
        Ok(Self {
            width,
            height,
            rgba,
            shipped_mips: Vec::new(),
        })
    }

    /// Attaches this texture's own shipped DDS mip levels (M2.7 item 2), replacing whatever was
    /// there before (there never is anything before this is called -- every constructor starts
    /// with an empty [`Self::shipped_mips`]).
    #[must_use]
    pub fn with_shipped_mips(mut self, shipped_mips: Vec<MipLevel>) -> Self {
        self.shipped_mips = shipped_mips;
        self
    }

    /// The material-layer fallback: 2×2 magenta/black alternating RGBA8 pixels.
    pub fn checkerboard() -> Self {
        Self {
            width: 2,
            height: 2,
            rgba: vec![
                255, 0, 255, 255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 0, 255, 255,
            ],
            shipped_mips: Vec::new(),
        }
    }

    fn from_canvas(canvas: Canvas) -> Result<Self, AssetError> {
        Self::new(canvas.w, canvas.h, canvas_to_rgba(&canvas))
    }
}

/// Checked RGBA8 byte-length validation shared by [`DecodedTexture::new`] and [`MipLevel`]
/// construction (`Assets::texture_rgba`'s DDS mip-chain path).
fn validate_rgba_dimensions(width: u32, height: u32, rgba_len: usize) -> Result<(), AssetError> {
    let expected = usize::try_from(u64::from(width) * u64::from(height))
        .ok()
        .and_then(|pixels| pixels.checked_mul(4));
    if expected != Some(rgba_len) {
        return Err(AssetError::InvalidTexture {
            width,
            height,
            rgba_len,
        });
    }
    Ok(())
}

/// The engine's `0xAARRGGBB` [`Canvas`] pixels, repacked to tightly-packed top-left-row-order
/// RGBA8 bytes -- the same conversion [`DecodedTexture::from_canvas`] always applied, factored out
/// so a DDS file's shipped mip levels (M2.7 item 2) can reuse it without going through a whole
/// second [`DecodedTexture`].
fn canvas_to_rgba(canvas: &Canvas) -> Vec<u8> {
    let mut rgba = Vec::with_capacity(canvas.px.len().saturating_mul(4));
    for &pixel in &canvas.px {
        let [b, g, r, a] = pixel.to_le_bytes();
        rgba.extend_from_slice(&[r, g, b, a]);
    }
    rgba
}

impl Assets {
    /// Loads `Maps/<name>.mllev` from the first matching overlay.
    pub fn level_bytes(&self, name: &str) -> Result<Vec<u8>, AssetError> {
        let logical = level_path(name, "Maps", "mllev")?;
        self.read_logical(&logical)
    }

    /// Whether `Maps/<name>.mllev` is one of the shipped maps, answered from the startup index
    /// without touching the disk.
    ///
    /// Exists because the map-change wiring (`crate::level::scene::GameScene::go_through_exit`)
    /// has to ask this of a transition's destination on every key press, and the shipped maps run
    /// to 5.6 MB (`stone_park.mllev`): answering it as `level_bytes(name).is_ok()` reads the whole
    /// map into a buffer only to drop it, and then reads the same file a second time on the load
    /// that immediately follows.
    ///
    /// The index is the source of truth for what the game shipped. A map deleted after the index
    /// was built therefore still reports as present, and the attempt to enter it fails through the
    /// load's own error path -- which is the right place for it, rather than being silently
    /// reclassified as a level the game never shipped.
    #[must_use]
    pub fn has_level(&self, name: &str) -> bool {
        level_path(name, "Maps", "mllev")
            .ok()
            .and_then(|logical| self.indexed_path(&logical))
            .is_some()
    }

    /// Loads `Models/<name>.grid` from the first matching overlay. Used by `-entry N`
    /// (`GameScene::aim_camera_at_entry`) to locate a crossing point's hexes without a separate
    /// asset-resolution path of its own.
    pub fn grid_bytes(&self, name: &str) -> Result<Vec<u8>, AssetError> {
        let logical = level_path(name, "Models", "grid")?;
        self.read_logical(&logical)
    }

    /// Loads raw shader bytes so the shader parser can skip CP1251 comments safely.
    pub fn level_shader_bytes(&self, name: &str) -> Result<Vec<u8>, AssetError> {
        let logical = level_path(name, "Shaders", "shader")?;
        self.read_logical(&logical)
    }

    /// Loads shader text with deterministic lossy decoding. Real shader comments can
    /// be CP1251; [`crate::level::shader::ShaderFile::parse_bytes`] is preferred when
    /// exact byte handling matters.
    pub fn level_shader_text(&self, name: &str) -> Result<String, AssetError> {
        Ok(String::from_utf8_lossy(&self.level_shader_bytes(name)?).into_owned())
    }

    /// `Scripts/levels.txt` bytes, lossily decoded (M2.5 Task 7/design doc §6): the port only
    /// reads its `level`/`Longshot` columns (ASCII), which every shipped row spells identically
    /// regardless of the file's CP1251 `LevelName` column.
    pub fn levels_table_text(&self) -> Result<String, AssetError> {
        let bytes = self.read_logical("scripts/levels.txt")?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    /// `Scripts/Effects/3DEffects.txt` bytes, lossily decoded for the same reason
    /// [`Self::levels_table_text`] is: the port reads the system-name, class, shader and parameter
    /// columns, all ASCII in every shipped row, while the human-readable description column next
    /// to them is CP1251 Russian.
    pub fn effects_table_text(&self) -> Result<String, AssetError> {
        let bytes = self.read_logical("scripts/effects/3deffects.txt")?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    /// Loads shader bytes by a full logical path (already including `.shader`), used for the
    /// skybox/environment shader `Scripts/levels.txt` names by path rather than by level name --
    /// unlike [`Self::level_shader_bytes`], which is keyed to `Shaders/<level>.shader`. Byte-for-
    /// byte the same lookup as [`Self::asset_bytes`] (both are just [`Self::read_logical`]); kept
    /// as its own named method since callers reach for it by a different mental model (a shader
    /// path, not arbitrary character data), and [`Self::asset_bytes`] is the one with the doc
    /// comment explaining the non-panicking-on-miss contract both share.
    pub fn environment_shader_bytes(&self, logical: &str) -> Result<Vec<u8>, AssetError> {
        self.asset_bytes(logical)
    }

    /// Reads arbitrary asset bytes by a full logical path, with a real error on a miss (M4.5:
    /// `species/*.txt`, `.SKIN` and `.SKEL` character data). Deliberately NOT
    /// [`crate::shell::Assets::asset`], which resolves the same index but silently returns a
    /// non-existent path on a miss (`Assets::asset`'s own doc comment) -- a caller reading a
    /// binary `.SKIN`/`.SKEL` off that path would see a generic `io::Error` instead of this
    /// crate's own [`AssetError::Missing`].
    pub fn asset_bytes(&self, logical: &str) -> Result<Vec<u8>, AssetError> {
        self.read_logical(logical)
    }

    /// Reads and validates the single logical level name in `Scripts/startlevel.txt`.
    pub fn start_level(&self) -> Result<String, AssetError> {
        let logical = "scripts/startlevel.txt";
        let bytes = self.read_logical(logical)?;
        let text = std::str::from_utf8(&bytes).map_err(|_| AssetError::InvalidText {
            logical: logical.to_owned(),
            context: "expected UTF-8 level name",
        })?;
        let name = text.trim_start_matches('\u{feff}').trim();
        validate_level_name(name)?;
        Ok(name.to_owned())
    }

    /// Decodes a texture (TGA or DDS) to RGBA8. The requested logical path is resolved
    /// through the ordered fallback in [`Assets::resolve_texture_path`] before giving up;
    /// missing and malformed assets are reported to the caller, and checkerboard
    /// substitution intentionally belongs to material assembly, not here.
    pub fn texture_rgba(&self, logical: &str) -> Result<DecodedTexture, AssetError> {
        let logical = normalize_logical(logical);
        let Some((path, resolved)) = self.resolve_texture_path(&logical) else {
            self.note_missing_texture(logical.clone());
            return Err(AssetError::Missing { logical });
        };
        // Decode using the extension actually found on disk (a fallback hit can change it,
        // e.g. a `.tga` reference resolving to a shipped `.dds` sibling).
        let decode_logical = resolved.unwrap_or_else(|| logical.clone());
        let bytes = std::fs::read(path).map_err(|source| AssetError::Io {
            logical: logical.clone(),
            context: "read texture",
            source,
        })?;
        // `.dds` gets the DDS decoder; every other extension (in practice always `.tga`,
        // which is the only other format this decoder understands) goes through TGA. An
        // unrelated format resolved by the fallback (e.g. an unsupported `.jpg`/`.bmp`/`.pcx`
        // sibling) fails cleanly here with a typed `TgaError`, since its header will not pass
        // TGA validation — never a panic or silently-decoded garbage.
        if decode_logical.ends_with(".dds") {
            // M2.7 item 2: reads the file's OWN embedded mip chain (level 0 first) rather than
            // just level 0 -- "prefer the shipped mips over generated ones where they exist".
            // `dds::decode_mip_chain` always returns at least one level, so `mip_levels` never
            // panics on an empty result.
            let mut mip_levels = dds::decode_mip_chain(&bytes)
                .map_err(|source| AssetError::DecodeDds { logical, source })?;
            let base = mip_levels.remove(0);
            let texture = DecodedTexture::from_canvas(base)?;
            let shipped_mips = mip_levels
                .into_iter()
                .map(|canvas| -> Result<MipLevel, AssetError> {
                    let rgba = canvas_to_rgba(&canvas);
                    validate_rgba_dimensions(canvas.w, canvas.h, rgba.len())?;
                    Ok(MipLevel {
                        width: canvas.w,
                        height: canvas.h,
                        rgba,
                    })
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok(texture.with_shipped_mips(shipped_mips))
        } else {
            let canvas = skin_ui::tga::decode(&bytes)
                .map_err(|source| AssetError::DecodeTexture { logical, source })?;
            DecodedTexture::from_canvas(canvas)
        }
    }

    fn read_logical(&self, logical: &str) -> Result<Vec<u8>, AssetError> {
        let logical = normalize_logical(logical);
        let path = self
            .indexed_path(&logical)
            .ok_or_else(|| AssetError::Missing {
                logical: logical.clone(),
            })?;
        std::fs::read(path).map_err(|source| AssetError::Io {
            logical,
            context: "read asset",
            source,
        })
    }
}

fn level_path(name: &str, directory: &str, extension: &str) -> Result<String, AssetError> {
    validate_level_name(name)?;
    Ok(format!("{directory}/{name}.{extension}"))
}

fn validate_level_name(name: &str) -> Result<(), AssetError> {
    if name.is_empty() || name.contains('/') || name.contains('\\') || name.contains("..") {
        return Err(AssetError::InvalidLevelName {
            name: name.to_owned(),
        });
    }
    Ok(())
}
