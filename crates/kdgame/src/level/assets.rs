//! Типизированный доступ к уровням, шейдерам и текстурам поверх общих оверлеев игровых данных.
use crate::data::normalize_logical;
use crate::data::Assets;
use crate::level::dds;
use skin_ui::raster::Canvas;
use std::fmt;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;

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

/// Нейтральная к рендереру текстура RGBA8, плотно упакованная, строки сверху вниз.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodedTexture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    /// Во сколько раз текстура плотнее своего оригинала: `1` у всего, что шло из игры, [`crate::data::hd::HD_SCALE`] у HD-картинки интерфейса (настоящая альфа, ключа нет). Раскладка интерфейса идёт в ЛОГИЧЕСКИХ пикселях ([`Self::logical_width`]), `width`/`height` — текселей.
    pub scale: u32,
    /// Собственные поставочные mip-уровни этой текстуры сверх уровня 0, по порядку, декодированные как есть из встроенной цепочки исходного DDS — порт их НИКОГДА не пересэмплирует (поставочные mip-уровни предпочтительнее сгенерированных там, где они есть). Всегда пусто для текстуры из TGA, шахматного отката и DDS с единственным уровнем; загрузка текстуры в `gpu.rs` генерирует собственную цепочку вручную только когда это поле пусто (и материал не говорит `nomipmap`).
    pub shipped_mips: Vec<MipLevel>,
    /// Цепочка, которую порт строит сам, когда поставочных уровней нет ([`Self::generated_mips`]): считается один раз (при декодировании, параллельно) и живёт вместе с текстурой в кеше запуска, поэтому повторный заход на карту её не пересчитывает.
    #[doc(hidden)]
    pub generated_cache: std::sync::OnceLock<Vec<MipLevel>>,
}

/// Один поставочный mip-уровень DDS сверх уровня 0 у [`DecodedTexture`]. См. [`DecodedTexture::shipped_mips`].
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
            scale: 1,
            shipped_mips: Vec::new(),
            generated_cache: std::sync::OnceLock::new(),
        })
    }

    /// Ширина в логических пикселях раскладки: `width / scale` (у обычной текстуры — `width`).
    #[must_use]
    pub fn logical_width(&self) -> u32 {
        self.width / self.scale.max(1)
    }

    /// Высота в логических пикселях раскладки: `height / scale`.
    #[must_use]
    pub fn logical_height(&self) -> u32 {
        self.height / self.scale.max(1)
    }

    /// Mip-уровни ПОСЛЕ нулевого, сгенерированные портом по формуле оригинала ([`crate::level::mipmap`]) и сведённые к тому, что принимает wgpu (обрыв на первом расхождении размера). Пусто, когда у текстуры есть поставочные уровни DDS (они предпочтительнее). Считается лениво один раз; `rgba` после первого вызова менять нельзя.
    /// У HD-текстуры интерфейса ([`Self::scale`] больше 1) цепочка другая: полная, до 1×1, по премультиплицированным линейным цветам ([`crate::level::ui_mips`]) — под трилинейную выборку.
    #[must_use]
    pub fn generated_mips(&self) -> &[MipLevel] {
        self.generated_cache.get_or_init(|| {
            if self.scale > 1 {
                crate::level::ui_mips::hd_mip_chain(self.width, self.height, &self.rgba)
            } else if self.shipped_mips.is_empty() {
                crate::level::mipmap::wgpu_mip_chain(self.width, self.height, &self.rgba)
            } else {
                Vec::new()
            }
        })
    }

    /// Сбросить посчитанную цепочку после правки `rgba` (ключ прозрачности интерфейса).
    pub fn reset_generated_mips(&mut self) {
        self.generated_cache = std::sync::OnceLock::new();
    }

    /// Прикрепляет собственные поставочные mip-уровни DDS этой текстуры, заменяя всё, что было (раньше ничего не было: каждый конструктор стартует с пустым [`Self::shipped_mips`]).
    #[must_use]
    pub fn with_shipped_mips(mut self, shipped_mips: Vec<MipLevel>) -> Self {
        self.shipped_mips = shipped_mips;
        self
    }

    /// Откат на уровне материала: пиксели RGBA8 2×2, чередующиеся пурпурный/чёрный.
    pub fn checkerboard() -> Self {
        Self {
            width: 2,
            height: 2,
            rgba: vec![
                255, 0, 255, 255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 0, 255, 255,
            ],
            scale: 1,
            shipped_mips: Vec::new(),
            generated_cache: std::sync::OnceLock::new(),
        }
    }

    fn from_canvas(canvas: Canvas) -> Result<Self, AssetError> {
        let scale = canvas.scale.max(1);
        let mut texture = Self::new(canvas.w, canvas.h, canvas_to_rgba(&canvas))?;
        texture.scale = scale;
        Ok(texture)
    }
}

/// Результат разового декодирования набора текстур: по нормализованному логическому пути (см. [`decode_textures`]).
pub type DecodedTextures =
    std::collections::HashMap<String, Result<Arc<DecodedTexture>, AssetError>>;

/// Декодирует КАЖДУЮ уникальную текстуру из `names` ровно один раз, параллельно (rayon), и раздаёт через `Arc`. Ключ результата — [`normalize_logical`] от запрошенного пути (так же нормализует сам [`LevelAssets::texture_rgba`]). Диагностика отсутствующих/подменённых текстур копится в [`Assets`] под замком и отдаётся отсортированной, поэтому порядок потоков на неё не влияет. Вызывать из главного потока: состояние потока (кампания, подмены) рабочие потоки не трогают.
pub fn decode_textures<I, S>(assets: &Assets, names: I) -> DecodedTextures
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    decode_textures_noting(assets, names, true)
}

/// [`decode_textures`] для фонового прогрева: в диагностику ничего не пишет — прогрев не знает, понадобится ли текстура уровню; отметит настоящее использование ([`Assets::note_texture_use`]).
pub fn decode_textures_quiet<I, S>(assets: &Assets, names: I) -> DecodedTextures
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    decode_textures_noting(assets, names, false)
}

fn decode_textures_noting<I, S>(assets: &Assets, names: I, note: bool) -> DecodedTextures
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    use rayon::prelude::*;
    let unique: std::collections::BTreeSet<String> = names
        .into_iter()
        .map(|name| normalize_logical(name.as_ref()))
        .collect();
    let unique: Vec<String> = unique.into_iter().collect();
    unique
        .into_par_iter()
        .map(|name| {
            let texture = cached_texture(assets, &name, note);
            (name, texture)
        })
        .collect()
}

/// Текстура из кеша запуска ([`Assets::memo`]): декодируется один раз на запуск и раздаётся через `Arc` (потолок кеша — в [`crate::data::memo`]). `logical` нормализуется здесь. Зовётся и из рабочих потоков.
pub fn texture_shared(assets: &Assets, logical: &str) -> Result<Arc<DecodedTexture>, AssetError> {
    cached_texture(assets, &normalize_logical(logical), true)
}

/// Декодированная текстура с отметкой отката расширения: что запомнить в кеше запуска.
struct CachedTexture {
    texture: Arc<DecodedTexture>,
    /// Подменный логический путь, если сработал откат расширения; отметку ставит каждый немолчаливый вызывающий.
    fallback: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concurrent_texture_decode_shares_the_arc_and_keeps_fallback_diagnostics() {
        let dir = std::env::temp_dir().join(format!("kdr-texture-race-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut tga = vec![0_u8; 18 + 1024 * 1024 * 3];
        tga[2] = 2; // Uncompressed true colour.
        tga[12..14].copy_from_slice(&1024_u16.to_le_bytes());
        tga[14..16].copy_from_slice(&1024_u16.to_le_bytes());
        tga[16] = 24;
        std::fs::write(dir.join("race.tga"), &tga).unwrap();
        std::fs::write(dir.join("broken.tga"), b"broken TGA").unwrap();
        let assets = Assets::with_mod(dir.clone(), "");
        let start = std::sync::Barrier::new(8);
        let copies = std::thread::scope(|scope| {
            let workers: Vec<_> = (0..8)
                .map(|at| {
                    let (start, assets) = (&start, &assets);
                    scope.spawn(move || {
                        start.wait();
                        if at % 2 == 0 {
                            cached_texture(assets, "race.dds", false).unwrap()
                        } else {
                            texture_shared(assets, "RACE.DDS").unwrap()
                        }
                    })
                })
                .collect();
            workers
                .into_iter()
                .map(|worker| worker.join().unwrap())
                .collect::<Vec<_>>()
        });
        let distinct = copies
            .iter()
            .map(Arc::as_ptr)
            .collect::<std::collections::HashSet<_>>();
        assert_eq!(
            distinct.len(),
            1,
            "concurrent readers decoded {} copies",
            distinct.len()
        );
        assert_eq!(
            assets.drain_texture_fallback_diagnostics(),
            [(String::from("race.dds"), String::from("race.tga"))]
        );
        let warm = cached_texture(&assets, "race.dds", false).unwrap();
        assert!(Arc::ptr_eq(&warm, &copies[0]));
        assert!(assets.texture_fallback_diagnostics().is_empty());
        assert!(matches!(
            cached_texture(&assets, "broken.dds", false),
            Err(AssetError::DecodeTexture { .. })
        ));
        assert!(assets.texture_fallback_diagnostics().is_empty());
        assert!(matches!(
            texture_shared(&assets, "broken.dds"),
            Err(AssetError::DecodeTexture { .. })
        ));
        assert_eq!(
            assets.texture_fallback_diagnostics(),
            [(String::from("broken.dds"), String::from("broken.tga"))]
        );
        std::fs::write(dir.join("broken.tga"), tga).unwrap();
        assert!(texture_shared(&assets, "broken.dds").is_ok());
        std::fs::remove_dir_all(dir).unwrap();
    }
}

/// Текстура из кеша запуска ([`Assets::memo`]) либо декодированная и запомненная. `name` нормализован. Ошибки не кешируются (редкий путь, диагностика отсутствия ставится при каждом промахе).
fn cached_texture(
    assets: &Assets,
    name: &str,
    note: bool,
) -> Result<Arc<DecodedTexture>, AssetError> {
    let note_fallback = |fallback: Option<&str>| {
        if let (true, Some(resolved)) = (note, fallback) {
            assets.note_texture_fallback(name.to_owned(), resolved.to_owned());
        }
    };
    match assets.memo().try_get_or_make_heavy(name, || {
        let Some((path, fallback)) = assets.resolve_texture_path_quiet(name) else {
            return Err((
                AssetError::Missing {
                    logical: name.to_owned(),
                },
                None,
            ));
        };
        let texture = match decode_texture_at(path, name.to_owned(), fallback.as_deref()) {
            Ok(texture) => Arc::new(texture),
            Err(error) => return Err((error, fallback)),
        };
        // Собственная цепочка готова к `GpuLevel::create` и считается только раз вместе с декодом.
        let weight = texture
            .generated_mips()
            .iter()
            .chain(&texture.shipped_mips)
            .map(|mip| mip.rgba.len())
            .sum::<usize>()
            + texture.rgba.len();
        Ok((CachedTexture { texture, fallback }, weight))
    }) {
        Ok(cached) => {
            note_fallback(cached.fallback.as_deref());
            Ok(Arc::clone(&cached.texture))
        }
        Err((error, fallback)) => {
            if note && matches!(error, AssetError::Missing { .. }) {
                assets.note_missing_texture(name.to_owned());
            }
            note_fallback(fallback.as_deref());
            Err(error)
        }
    }
}

/// Проверка длины байтов RGBA8, общая для [`DecodedTexture::new`] и построения [`MipLevel`] (путь цепочки mip-уровней DDS в `Assets::texture_rgba`).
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

/// Пиксели [`Canvas`] движка `0xAARRGGBB`, переупакованные в плотные байты RGBA8 по строкам сверху вниз — то же преобразование, что всегда применял [`DecodedTexture::from_canvas`], вынесенное, чтобы поставочные mip-уровни DDS могли его переиспользовать без целой второй [`DecodedTexture`].
fn canvas_to_rgba(canvas: &Canvas) -> Vec<u8> {
    // Один проход без роста буфера: `0xAARRGGBB` → байты R, G, B, A (перестановка слова целиком).
    let mut rgba = vec![0u8; canvas.px.len().saturating_mul(4)];
    for (out, &pixel) in rgba.chunks_exact_mut(4).zip(&canvas.px) {
        let abgr = (pixel & 0xFF00_FF00) | (pixel & 0xFF) << 16 | (pixel >> 16 & 0xFF);
        out.copy_from_slice(&abgr.to_le_bytes());
    }
    rgba
}

/// Чтение уровней, шейдеров и текстур поверх оверлеев [`Assets`]: расширение слоя `data` типами уровня (`AssetError`, `DecodedTexture`), поэтому лежит здесь, а не в `data::vfs`.
pub trait LevelAssets {
    /// Загружает `Maps/<name>.mllev` из первого подходящего оверлея, а без него — карту доремастера `Models/<name>.bsp`.
    fn level_bytes(&self, name: &str) -> Result<Vec<u8>, AssetError>;

    /// Одна ли `Maps/<name>.mllev` из поставочных карт — отвечает по стартовому индексу, не трогая диск.
    ///
    /// Нужна потому, что проводка смены карты (`crate::level::scene::GameScene::go_through_exit`) обязана спрашивать это о цели перехода на каждое нажатие клавиши, а поставочные карты достигают 5.6 МБ (`stone_park.mllev`): ответ через `level_bytes(name).is_ok()` читает всю карту в буфер, чтобы тут же выбросить, а затем читает тот же файл второй раз при загрузке, которая сразу следует.
    ///
    /// Индекс — источник истины о том, что игра поставила. Карта, удалённая после построения индекса, поэтому всё ещё считается присутствующей, и попытка входа в неё падает по собственному пути ошибки загрузки — это и есть правильное место, а не молчаливая переклассификация в уровень, которого игра не поставляла.
    #[must_use]
    fn has_level(&self, name: &str) -> bool;

    /// Загружает `Models/<name>.grid` из первого подходящего оверлея. Нужна `-entry N` (`GameScene::aim_camera_at_entry`), чтобы найти гексы точки перехода без отдельного пути разрешения ассетов.
    fn grid_bytes(&self, name: &str) -> Result<Vec<u8>, AssetError>;

    /// Загружает сырые байты шейдера, чтобы парсер шейдеров мог безопасно пропускать комментарии CP1251.
    fn level_shader_bytes(&self, name: &str) -> Result<Vec<u8>, AssetError>;

    /// Загружает текст шейдера с детерминированным декодированием с потерями. Комментарии настоящих шейдеров могут быть CP1251; когда важна точная работа с байтами, предпочтителен [`crate::level::shader::ShaderFile::parse_bytes`].
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    fn level_shader_text(&self, name: &str) -> Result<String, AssetError>;

    /// Байты `Scripts/levels.txt` с декодированием с потерями: порт читает только колонки `level`/`Longshot` (ASCII), которые каждая поставочная строка пишет одинаково независимо от колонки `LevelName` в CP1251.
    fn levels_table_text(&self) -> Result<String, AssetError>;

    /// Байты `Scripts/Effects/3DEffects.txt` с декодированием с потерями по той же причине, что у [`Self::levels_table_text`]: порт читает колонки имени системы, класса, шейдера и параметров — ASCII в каждой поставочной строке, — а колонка описания для человека рядом с ними — русский CP1251.
    fn effects_table_text(&self) -> Result<String, AssetError>;

    /// Загружает байты шейдера по полному логическому пути (уже с `.shader`), для шейдера skybox/окружения, который `Scripts/levels.txt` называет путём, а не именем уровня — в отличие от [`Self::level_shader_bytes`], привязанного к `Shaders/<level>.shader`. Поиск байт в байт тот же, что у [`Self::asset_bytes`] (оба — просто `Self::read_logical`); оставлен отдельным методом, потому что вызывающие тянутся к нему с другой ментальной моделью (путь шейдера, а не произвольные символьные данные), а [`Self::asset_bytes`] несёт документ о контракте «без паники при промахе», общем для обоих.
    fn environment_shader_bytes(&self, logical: &str) -> Result<Vec<u8>, AssetError>;

    /// Читает произвольные байты ассета по полному логическому пути, с настоящей ошибкой при промахе (данные персонажей `species/*.txt`, `.SKIN` и `.SKEL`). Намеренно НЕ [`crate::data::Assets::asset`]: тот разрешает тот же индекс, но при промахе молча возвращает несуществующий путь (док `Assets::asset`), и вызывающий, читающий бинарные `.SKIN`/`.SKEL` по такому пути, увидел бы общий `io::Error` вместо собственной [`AssetError::Missing`] крейта.
    fn asset_bytes(&self, logical: &str) -> Result<Vec<u8>, AssetError>;

    /// Читает и проверяет единственное логическое имя уровня в `Scripts/startlevel.txt`.
    fn start_level(&self) -> Result<String, AssetError>;

    /// Декодирует текстуру (TGA или DDS) в RGBA8. Запрошенный логический путь разрешается через упорядоченный откат в `Assets::resolve_texture_path`, прежде чем сдаться; отсутствующие и битые ассеты сообщаются вызывающему, а подстановка шахматки намеренно принадлежит сборке материала, а не этому месту.
    fn texture_rgba(&self, logical: &str) -> Result<DecodedTexture, AssetError>;

    /// [`Self::texture_rgba`] для картинки ИНТЕРФЕЙСА: при включённой опции HD ([`crate::data::hd::hd_art_enabled`]) сперва HD-версия из `kdrport_hd/` с общей проверкой [`crate::data::hd::load_checked`] (опись, сумма оригинала, ровно 4×) — текстура с [`DecodedTexture::scale`] = [`crate::data::hd::HD_SCALE`] и настоящей альфой. Нет HD, опция выключена или проверка не прошла — оригинал, как и раньше.
    fn interface_texture(&self, logical: &str) -> Result<DecodedTexture, AssetError> {
        self.interface_texture_with(logical, crate::data::hd::hd_art_enabled())
    }

    /// [`Self::interface_texture`] с явным значением опции: рабочие потоки rayon не видят принудительного значения главного потока (тесты), поэтому вызывающий читает опцию сам и передаёт её.
    fn interface_texture_with(
        &self,
        logical: &str,
        hd_enabled: bool,
    ) -> Result<DecodedTexture, AssetError>;
}

/// В каком формате у игры карты.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LevelFormats {
    /// Ремастеры и ВЗ: `Maps/<карта>.mllev`.
    Mllev,
    /// 1.8: `models/<карта>.bsp`.
    Bsp,
    /// Игра не узнана: `.mllev`, иначе `.bsp`.
    Either,
}

fn level_formats(game: crate::core::game_dir::GameKind) -> LevelFormats {
    use crate::core::game_dir::GameKind;
    match game {
        GameKind::PreRemaster18 => LevelFormats::Bsp,
        GameKind::KdrRemaster | GameKind::PowerOfLaw => LevelFormats::Mllev,
        GameKind::Unknown => LevelFormats::Either,
    }
}

impl LevelAssets for Assets {
    fn level_bytes(&self, name: &str) -> Result<Vec<u8>, AssetError> {
        let mllev = level_path(name, "Maps", "mllev")?;
        let bsp = level_path(name, "Models", "bsp")?;
        match level_formats(self.game()) {
            // 1.8: карта `models/<карта>.bsp` (`data::level::bsp`).
            LevelFormats::Bsp => read_logical(self, &bsp),
            LevelFormats::Mllev => read_logical(self, &mllev),
            // Игра не узнана (фикстура, частичные данные): `.mllev`, а нет его — `.bsp`; ошибка — о `.mllev`.
            LevelFormats::Either => match read_logical(self, &mllev) {
                Err(AssetError::Missing { .. }) if self.indexed_path(&bsp).is_some() => {
                    read_logical(self, &bsp)
                }
                other => other,
            },
        }
    }

    fn has_level(&self, name: &str) -> bool {
        let indexed = |dir: &str, ext: &str| {
            level_path(name, dir, ext)
                .ok()
                .and_then(|logical| self.indexed_path(&logical))
                .is_some()
        };
        match level_formats(self.game()) {
            LevelFormats::Bsp => indexed("Models", "bsp"),
            LevelFormats::Mllev => indexed("Maps", "mllev"),
            LevelFormats::Either => indexed("Maps", "mllev") || indexed("Models", "bsp"),
        }
    }

    fn grid_bytes(&self, name: &str) -> Result<Vec<u8>, AssetError> {
        let logical = level_path(name, "Models", "grid")?;
        read_logical(self, &logical)
    }

    fn level_shader_bytes(&self, name: &str) -> Result<Vec<u8>, AssetError> {
        let logical = level_path(name, "Shaders", "shader")?;
        read_logical(self, &logical)
    }

    fn level_shader_text(&self, name: &str) -> Result<String, AssetError> {
        Ok(String::from_utf8_lossy(&self.level_shader_bytes(name)?).into_owned())
    }

    fn levels_table_text(&self) -> Result<String, AssetError> {
        let bytes = read_logical(self, "scripts/levels.txt")?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    fn effects_table_text(&self) -> Result<String, AssetError> {
        let bytes = read_logical(self, "scripts/effects/3deffects.txt")?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    fn environment_shader_bytes(&self, logical: &str) -> Result<Vec<u8>, AssetError> {
        self.asset_bytes(logical)
    }

    fn asset_bytes(&self, logical: &str) -> Result<Vec<u8>, AssetError> {
        read_logical(self, logical)
    }

    fn start_level(&self) -> Result<String, AssetError> {
        let logical = "scripts/startlevel.txt";
        let bytes = read_logical(self, logical)?;
        let text = std::str::from_utf8(&bytes).map_err(|_| AssetError::InvalidText {
            logical: logical.to_owned(),
            context: "expected UTF-8 level name",
        })?;
        let name = text.trim_start_matches('\u{feff}').trim();
        validate_level_name(name)?;
        Ok(name.to_owned())
    }

    fn texture_rgba(&self, logical: &str) -> Result<DecodedTexture, AssetError> {
        decode_texture_file(self, logical)
    }

    fn interface_texture_with(
        &self,
        logical: &str,
        hd_enabled: bool,
    ) -> Result<DecodedTexture, AssetError> {
        if hd_enabled {
            if let Some(mut canvas) = crate::data::hd::load_checked(self, logical) {
                canvas.scale = crate::data::hd::HD_SCALE;
                return DecodedTexture::from_canvas(canvas);
            }
        }
        decode_texture_file(self, logical)
    }
}

/// Некешируемый путь `LevelAssets` и интерфейса всегда ведёт диагностику.
fn decode_texture_file(assets: &Assets, logical: &str) -> Result<DecodedTexture, AssetError> {
    let logical = normalize_logical(logical);
    let Some((path, resolved)) = assets.resolve_texture_path(&logical) else {
        assets.note_missing_texture(logical.clone());
        return Err(AssetError::Missing { logical });
    };
    decode_texture_at(path, logical, resolved.as_deref())
}

fn decode_texture_at(
    path: PathBuf,
    logical: String,
    resolved: Option<&str>,
) -> Result<DecodedTexture, AssetError> {
    // Декодируем по расширению, реально найденному на диске (попадание отката может его изменить, например ссылка `.tga`, разрешившаяся в поставочного соседа `.dds`).
    let is_dds = resolved.unwrap_or(&logical).ends_with(".dds");
    let bytes = std::fs::read(path).map_err(|source| AssetError::Io {
        logical: logical.clone(),
        context: "read texture",
        source,
    })?;
    // `.dds` получает декодер DDS; любое другое расширение (на практике всегда `.tga`, единственный другой формат, который понимает этот декодер) идёт через TGA. Несвязанный формат, разрешённый откатом (например, неподдерживаемый сосед `.jpg`/`.bmp`/`.pcx`), здесь чисто падает с типизированной `TgaError`, так как его заголовок не пройдёт проверку TGA, — никогда не паника и не молча декодированный мусор.
    if is_dds {
        // Читает СОБСТВЕННУЮ встроенную mip-цепочку файла (сначала уровень 0), а не только уровень 0: поставочные mip-уровни предпочтительнее сгенерированных там, где они есть. `dds::decode_mip_chain` всегда возвращает хотя бы один уровень, так что `mip_levels` не паникует на пустом результате.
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

fn read_logical(assets: &Assets, logical: &str) -> Result<Vec<u8>, AssetError> {
    let logical = normalize_logical(logical);
    let path = assets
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

/// Отдача запечённого атласа лайтмапа пути загрузки текстур: читатель атласа живёт в слое `data` и текстур не знает.
pub trait LightmapAtlasTexture {
    /// Отдаёт атлас пути загрузки текстур.
    ///
    /// # Errors
    /// Пробрасывает [`AssetError`], если буфер и размеры расходятся, что собственная проверка читателя уже исключает.
    fn into_texture(self) -> Result<DecodedTexture, AssetError>;
}

impl LightmapAtlasTexture for crate::data::level::lightmap::LightmapAtlas {
    fn into_texture(self) -> Result<DecodedTexture, AssetError> {
        DecodedTexture::new(self.width, self.height, self.rgba)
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
