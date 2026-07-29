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
}

impl DecodedTexture {
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Result<Self, AssetError> {
        let expected = usize::try_from(u64::from(width) * u64::from(height))
            .ok()
            .and_then(|pixels| pixels.checked_mul(4));
        if expected != Some(rgba.len()) {
            return Err(AssetError::InvalidTexture {
                width,
                height,
                rgba_len: rgba.len(),
            });
        }
        Ok(Self {
            width,
            height,
            rgba,
        })
    }

    /// The material-layer fallback: 2×2 magenta/black alternating RGBA8 pixels.
    pub fn checkerboard() -> Self {
        Self {
            width: 2,
            height: 2,
            rgba: vec![
                255, 0, 255, 255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 0, 255, 255,
            ],
        }
    }

    fn from_canvas(canvas: Canvas) -> Result<Self, AssetError> {
        let mut rgba = Vec::with_capacity(canvas.px.len().saturating_mul(4));
        for pixel in canvas.px {
            let [b, g, r, a] = pixel.to_le_bytes();
            rgba.extend_from_slice(&[r, g, b, a]);
        }
        Self::new(canvas.w, canvas.h, rgba)
    }
}

impl Assets {
    /// Loads `Maps/<name>.mllev` from the first matching overlay.
    pub fn level_bytes(&self, name: &str) -> Result<Vec<u8>, AssetError> {
        let logical = level_path(name, "Maps", "mllev")?;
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

    /// Loads shader bytes by a full logical path (already including `.shader`), used for the
    /// skybox/environment shader `Scripts/levels.txt` names by path rather than by level name --
    /// unlike [`Self::level_shader_bytes`], which is keyed to `Shaders/<level>.shader`.
    pub fn environment_shader_bytes(&self, logical: &str) -> Result<Vec<u8>, AssetError> {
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
        let canvas = if decode_logical.ends_with(".dds") {
            dds::decode(&bytes).map_err(|source| AssetError::DecodeDds { logical, source })?
        } else {
            skin_ui::tga::decode(&bytes)
                .map_err(|source| AssetError::DecodeTexture { logical, source })?
        };
        DecodedTexture::from_canvas(canvas)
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
