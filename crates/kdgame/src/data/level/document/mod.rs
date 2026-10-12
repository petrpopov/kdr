//! Точный читатель внешнего рекурсивного архива `.mllev`.
//!
//! `root/general/shared/mesh/<n>` хранит переиспользуемые репозитории ассетов. Рисуемая статичная геометрия вместо этого приходит из объявленных нагрузок `root/transient/floors/*/basis/mesh`; ни один из классов репозиториев не обнаруживается сканированием охватывающего файла уровня на магический тег.

use super::basis::BasisGeometry;
use super::lightmap::LightmapAtlas;
use mll_core::io::IbinStream;
use mll_core::text::decode_cp1251;
use std::error::Error;
use std::fmt;
use std::ops::Range;
use storage::registry::Registry;
use storage::{Repository, StorageError};
use vis::algebra::Matrix3;
use vis_mesh::mesh::{Mesh, MASCE_TAG};

mod budget;
mod error;
mod helpers;
mod parser;
mod placements;

use self::budget::*;
pub use self::error::*;
use self::helpers::*;
use self::parser::*;
pub use self::placements::*;

/// Обе версии внешнего архива, которые несёт стоковая поставка. 1.0 — пять карт эры КДР (`c_road44`, `pd_5floor*`); 1.1 — двенадцать карт ВЗ:ПИ (`academy`, `metro`, …). Разбор показал: фрейминг (имя-CStr, kind, payload, count — рекурсивно) у обеих версий ИДЕНТИЧЕН (оба представителя проходятся ровно до EOF), внутренний формат `general/basis` тоже; единственное ФОРМАТНОЕ различие — 1.1 не пишет `root/transient` вовсе.
const ARCHIVE_VERSIONS: [(u32, u32); 2] = [(1, 0), (1, 1)];

const MAX_DEPTH: usize = 256;

/// Максимум в корпусе — 788 узлов архива на карту; 8192 даёт запас больше чем в десять раз.
const MAX_ENTRIES: usize = 8_192;

/// Имена в поставочных картах коротки; 4 КиБ допускают модифицированные имена без неограниченных аллокаций.
const MAX_NAME_BYTES: usize = 4 * 1024;

/// Сумма отображаемых путей по всем SectionRecords; 8 МиБ намного выше поставочного корпуса.
const MAX_TOTAL_PATH_BYTES: usize = 8 * 1024 * 1024;

const MIN_ENTRY_BYTES: usize = 13; // empty name + kind + payload_size + child_count
const MAX_OBJECT_PROPERTIES: usize = 4 * 1024;

/// Лист архива с основной геометрией рендера уровня (шаг загрузки 7, `sub_418890`).
const BASIS_PATH: &str = "root/general/basis/dat";

/// Лист архива с запечённым атласом лайтмапа (шаг загрузки 14, `sub_41E040`).
const LIGHTMAP_PATH: &str = "root/general/lightmap/dat";

/// Наименьшая хвостовая запись, способная вместить статичный префикс: индекс меша `u32`, матрица 4×4 и 44 байта за ней в самой узкой поставочной форме. Корпусный замер, по которому это МИНИМУМ, а не точный размер, — в доке [`ObjectPlacement`].
const STATIC_OBJECT_MIN_REMAINDER_BYTES: usize = 112;

/// Разобранная именованная запись, включая общие/отложенные секции, которые порт намеренно не активирует.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SectionRecord {
    /// Отображаемый путь с потерями, с корнем `root`; для точной идентичности — `name_bytes`.
    pub path: String,
    /// Точные сырые байты C-строки имени записи (без завершающего NUL).
    pub name_bytes: Vec<u8>,
    /// Версия внешнего архива, унаследованная записью.
    pub version: (u32, u32),
    /// Заявленное число прямых детей.
    pub count: u32,
    /// Полный байтовый диапазон записи, включая её рекурсивно обрамлённых детей.
    pub range: Range<usize>,
}

/// Полностью обрамлённый документ `.mllev`.
#[derive(Debug)]
pub struct LevelDocument {
    /// Переиспользуемые репозитории мешей из `root/general/shared/mesh/<n>`. Порт их удерживает для будущего инстансинга объектов, но намеренно не рисует как геометрию уровня.
    pub shared_meshes: Vec<Mesh>,
    /// Статичная мировая геометрия из `root/transient/floors/*/basis/mesh` в порядке этажей архива.
    pub static_meshes: Vec<Mesh>,
    /// Безопасные экземпляры статичных объектов из `root/general/floors/*/object/*`.
    pub object_placements: Vec<ObjectPlacement>,
    /// Экземпляры эффектов из `root/general/floors/*/effect/*` в порядке архива.
    pub effect_placements: Vec<EffectPlacement>,
    /// По записи на каждую запись `general/floors/*/effect/*`, которую порт прочитать не смог, с числом хвостовых байт. Попадает в сводку загрузки по той же причине, что [`Self::deferred_object_placements`]: бесследно пропавший эффект — свет, который оригинал рисует, а порт нет.
    pub deferred_effect_placements: Vec<usize>,
    /// Источники звука `root/general/floors/*/sound/*`, в порядке архива — вектор уровня `+0x8E0`.
    pub sound_placements: Vec<SoundPlacement>,
    /// По записи на каждый узел `sound`, который порт прочитать не смог, с числом хвостовых байт. Считаются, а не выбрасываются молча, по той же причине, что и [`Self::deferred_effect_placements`]: пропавший источник — это тишина там, где у оригинала звук.
    pub deferred_sound_placements: Vec<usize>,
    /// Размер хвостовой записи каждого `general/floors/*/object/*`, слишком короткой для статичного префикса, по записи на пропущенное размещение. Пусто на всех 32 поставочных картах.
    ///
    /// Сохраняется, потому что пропущенное размещение — геометрия, которую оригинал рисует, а порт нет, и этот разрыв раньше был невидим: счёт попадает в сводку загрузки уровня, а не отбрасывается, так что модифицированная или будущая карта, которая на это наткнётся, скажет об этом, а не молча нарисует меньше. Во что обошлось прежнее правило точного размера — в доке [`ObjectPlacement`].
    pub deferred_object_placements: Vec<usize>,
    /// Основная геометрия рендера уровня из `root/general/basis/dat` — единственный поток, несущий второй (лайтмап) набор UV. `None`, когда карта такого листа не объявляет.
    pub basis: Option<BasisGeometry>,
    /// Запечённый атлас лайтмапа уровня из `root/general/lightmap/dat`, развёрнутый в RGBA. `None`, когда карта такого листа не объявляет, — тогда рисуется только базовой текстурой.
    pub lightmap: Option<LightmapAtlas>,
    /// Пути секции `LVLSPL` карты доремастера `.bsp` (≙ `sub_4A57D0` из загрузки уровня
    /// `sub_4A3FC0`, [`super::bsp::routes`]); у `.mllev` секции нет — пусто.
    pub routes: Vec<super::bsp::Route>,
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub sections: Vec<SectionRecord>,
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub consumed: usize,
}

impl LevelDocument {
    /// Разбирает один полный буфер `.mllev`, включая неактивные отложенные секции архива.
    /// Буфер с магией MSAV — карта доремастера `.bsp` ([`super::bsp`]), остальное — `.mllev`.
    pub fn parse(level: &str, bytes: &[u8]) -> Result<Self, LevelError> {
        if super::bsp::is_bsp(bytes) {
            return super::bsp::parse(level, bytes);
        }
        Parser::new(level, bytes).parse()
    }
}
