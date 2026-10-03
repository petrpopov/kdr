//! Загрузка и размещение skybox.
//!
//! Recon `MULTIPASS-AND-SKY.md` Q4: у `kdgame.exe` нет подсистемы неба вовсе — ни кода неба, ни токена грамматики `T_SKY`. Небо — обычная геометрия из шести квадов с материалами `env/front|left|back|right|up|down`, рисуемая тем же пайплайном по материалам, что всё остальное. Как уровень ссылается на эту геометрию, Q4 оставил ОТКРЫТЫМ (секция файла уровня, которую крейт не читает, или то, что движок строит сам); ограниченный проход IDA решил: конструктор `PoLGameLevel` (обе перегрузки, `sub_41BE60`/`sub_41C090`) безусловно встраивает один член `LongShot` (`sub_4133C0`, имя класса подтверждено RTTI), который конструирует ровно шесть `SimpleTexturedObject` с именами `env/down`, `env/up`, `env/right`, `env/left`, `env/front`, `env/back` — литералами в декомпилированном конструкторе, не из секции `.mllev`. Шесть граней никогда не были данными файла уровня, которые порт мог пропустить: это порождаемый движком, всегда присутствующий объект уровня, гейтимый только проверкой конфига `game.environment` (`sub_48F550`) в том же конструкторе. Разрешение колонки `Longshot` из `Scripts/levels.txt` в `.shader` (ниже) — собственный аналог порта той же проводки по подтверждённой recon половине данных уровня.
//!
//! Покадровая половина восстановлена: `sub_413E40` @ `0x413E40` через слот 15 vtable `PoLGameLevel` (`sub_41E260`) каждый кадр переписывает все 36 позиций вершин, прибавляя к каждой позицию камеры, — куб ЦЕНТРИРОВАН на камере, и конвенция порта была верна. Его полуребро — `far_clip / sqrt(3) * 0.99` (`0.99` — литерал по `0x682F1C`, `3.0` под `sqrtpd` по `0x682F20`), `far_clip` читает `sub_4B12D0` из `far-clip-plane` в `Scripts/camera.txt` — 600.0 в КДР, 420.0 по умолчанию движка. Это конечный куб, вписанный во фрустум, а не бесконечный фон; порт читает ТОТ ЖЕ файл через `crate::level::camera::ClipPlanes` и размеряет куб [`half_extent`] (спека `2026-09-24-script-coverage`, 5b): куб следует far оригинала на любой карте. Прежнее «вывести из собственной far порта по габаритам» ушло.
//!
//! Всё ещё не восстановлено, записано в `oracle/KNOWN_DIVERGENCES.md`: где в кадре рисуются шесть граней и какое состояние глубины они используют — оригинал считает их обычной геометрией мира с обычным тестом глубины, порт принудительно выключает запись глубины. Ориентации граней, восстановленные тем же проходом, — [`Face`].
//!
//! У `Scripts/levels.txt` по колонке `Longshot` на строку уровня, называющей `.shader` (относительно `kdr_textures/`, без расширения), который задаёт шесть граней уровня, например `shaders.sys/environment_new/down_city`. Замер по 32 шипнутым картам: 31 разрешается в настоящий полностью текстурированный `.shader`; у `suburbia_night` в `levels.txt` строки нет вовсе, и неба у неё нет (`oracle/KNOWN_DIVERGENCES.md`, M2.5 часть 2). Каждый сбой модуля (`levels.txt` не читается, нет строки, пустая/`none` ячейка, `.shader` не разбирается) терпится: `None`/декодируемая ошибка, которую вызывающий логирует и пропускает — уровень обязан грузиться без неба.

use super::assets::AssetError;
use super::shader::{Directive, ShaderError, ShaderFile};
use crate::shell::Assets;
use std::fmt;
use vis::algebra::{Matrix3, Point2, Point3, Vector3};
use vis_mesh::RenderPiece;

/// Построчное тождество: квады неба порождаются прямо в мировом пространстве, трансформ каждого куска — no-op (как `BASIS_WORLD` в `scene.rs` по той же причине).
const IDENTITY: Matrix3 = Matrix3([
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
]);

/// Одна грань куба: шипнутый суффикс имени материала (`env/<suffix>`), мировое направление, куда она смотрит (`view`, внешняя нормаль), и базис (`right`, `up`), в котором нарисовано её изображение.
///
/// Восстановлено из оригинала, а не реконструировано. Покадровый `sub_413E40` @ `0x413E40` пишет все 36 позиций вершин, конструктор `sub_4133C0` — таблицу UV `0x70BF28..0x70C044`; обе прочитаны дизассемблером, а не Hex-Rays: порядок компонент — ровно то место, где проект уже обманывался. 108 констант позиций и 72 UV сошлись сами с собой: у каждой грани ровно одна постоянная координата, противоположные грани зеркальны, у всех четырёх боковых `v = (1 - Z) / 2`. Отображение при полуребре `s`:
///
/// | name | plane | u | v |
/// |---|---|---|---|
/// | `env/down`  | `Z = -s` | `(1 - X) / 2` | `(1 + Y) / 2` |
/// | `env/up`    | `Z = +s` | `(1 - Y) / 2` | `(1 + X) / 2` |
/// | `env/right` | `Y = -s` | `(1 - X) / 2` | `(1 - Z) / 2` |
/// | `env/left`  | `Y = +s` | `(1 + X) / 2` | `(1 - Z) / 2` |
/// | `env/front` | `X = -s` | `(1 + Y) / 2` | `(1 - Z) / 2` |
/// | `env/back`  | `X = +s` | `(1 - Y) / 2` | `(1 - Z) / 2` |
///
/// Два следствия, которые порт держал неверно. Вся панорама стояла на 90° не там: по `+Y` (yaw ноль) оригинал показывает `env/left`, а его `env/front` лежит на `-X`, слева от игрока; четыре боковые грани были верны геометрией и UV — не так стояло ИМЯ на оси (поэтому конкретный нарисованный ориентир находился поворотом камеры влево, а не там, где его ставит оригинал). И `up`/`down` действительно повёрнуты относительно боковых (`up` на 90°, `down` на 180°) — допущение порта, что все грани делят одну конвенцию, тоже было неверно. У всех четырёх боковых `up = +Z`, поэтому горизонт ровный и непрерывный на `front`/`right`/`back`/`left` — эта часть прежней реконструкции пережила встречу с оригиналом. Обход — списки треугольников, обращённые наружу, видны изнутри при `cull back` с лицевой `Cw` (конвенция порта).
struct Face {
    suffix: &'static str,
    view: [f32; 3],
    right: [f32; 3],
    up: [f32; 3],
}

const FACES: [Face; 6] = [
    Face {
        suffix: "front",
        view: [1.0, 0.0, 0.0],
        right: [0.0, -1.0, 0.0],
        up: [0.0, 0.0, 1.0],
    },
    Face {
        suffix: "back",
        view: [-1.0, 0.0, 0.0],
        right: [0.0, 1.0, 0.0],
        up: [0.0, 0.0, 1.0],
    },
    Face {
        suffix: "right",
        view: [0.0, 1.0, 0.0],
        right: [1.0, 0.0, 0.0],
        up: [0.0, 0.0, 1.0],
    },
    Face {
        suffix: "left",
        view: [0.0, -1.0, 0.0],
        right: [-1.0, 0.0, 0.0],
        up: [0.0, 0.0, 1.0],
    },
    // Два полюса НЕ делят авторскую конвенцию боковых: `up` повёрнут на 90° против них, `down` на 180° — прямо из таблицы UV оригинала.
    Face {
        suffix: "up",
        view: [0.0, 0.0, 1.0],
        right: [0.0, 1.0, 0.0],
        up: [1.0, 0.0, 0.0],
    },
    Face {
        suffix: "down",
        view: [0.0, 0.0, -1.0],
        right: [1.0, 0.0, 0.0],
        up: [0.0, 1.0, 0.0],
    },
];

/// Терпимый сбой загрузки разрешённой ссылки на skybox: вызывающий логирует и рисует уровень без неба, а не валит загрузку.
#[derive(Debug)]
pub enum SkyboxError {
    Asset(AssetError),
    Shader(ShaderError),
}

impl fmt::Display for SkyboxError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Asset(error) => error.fmt(formatter),
            Self::Shader(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for SkyboxError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Asset(error) => Some(error),
            Self::Shader(error) => Some(error),
        }
    }
}

/// Ищет ссылку на `.shader` неба для `level_name` в уже прочитанном `Scripts/levels.txt` (колонка `Longshot`, по имени заголовка колонки `level`, а не по зашитому индексу, чтобы переупорядоченный TSV не прочитал молча другую колонку). `None` для каждого случая, где перепись нашла ссылку законно отсутствующей: нет строки для уровня (`suburbia_night`, единственная такая шипнутая карта) или `Longshot` пуст либо `none`; вызывающий считает `None` «у уровня нет неба», а не ошибкой.
#[must_use]
pub fn environment_shader_name(levels_txt: &str, level_name: &str) -> Option<String> {
    let mut lines = levels_txt.lines().filter(|line| !line.trim().is_empty());
    let header = lines.next()?;
    let columns: Vec<&str> = header.split('\t').map(str::trim).collect();
    let level_column = columns
        .iter()
        .position(|column| column.eq_ignore_ascii_case("level"))?;
    let longshot_column = columns
        .iter()
        .position(|column| column.eq_ignore_ascii_case("longshot"))?;
    for line in lines {
        let row: Vec<&str> = line.split('\t').collect();
        if !row
            .get(level_column)
            .is_some_and(|name| name.trim().eq_ignore_ascii_case(level_name))
        {
            continue;
        }
        let value = row
            .get(longshot_column)
            .map(|value| value.trim())
            .unwrap_or("");
        return (!value.is_empty() && !value.eq_ignore_ascii_case("none"))
            .then(|| value.to_owned());
    }
    None
}

/// Загружает и разбирает `.shader` неба, названный `environment` (например `shaders.sys/environment_new/down_city`, написание из `Scripts/levels.txt`, без расширения).
///
/// Сперва ставит `surfaceParam nolightmap` каждому определению, если его там нет: сознательная задокументированная поправка к несоответствию шипнутых данных и одностадийной модели лайтмапа порта, а не факт recon. Каждый шипнутый материал неба — ОДНА стадия (непрозрачный `clampmap`, стадии `$lightmap` нет), поэтому оригинал не умножает на ambient-лайтмап — механизм fold/умножения есть только у материала с настоящей второй стадией `$lightmap`. Но `MaterialState::lightmapped` по умолчанию «вкл.» для любого одностадийного материала без явного `nolightmap` (допущение «обычные шипнутые материалы уровня сочетают их согласованно» было всегда верным: замер по смонтированному корпусу — каждый одностадийный материал без `$lightmap` в 32 картах уже несёт `nolightmap`, например `STLLamp_1Shad` в `h_house.shader`). Файлы неба — первые данные, нарушающие это (у них нет причины задавать флаг, важный только материалу с лайтмапом), и без поправки каждая грань неба на карте с лайтмапом сэмплировала бы атлас лайтмапов в UV (0,0) (запасной UV куска неба) и умножала его в текстуру неба — заметно неверно (`oracle/KNOWN_DIVERGENCES.md`, M2.5 часть 2).
///
/// # Errors
/// [`SkyboxError`], если `.shader` не читается или не разбирается; ВЫЗЫВАЮЩИЙ обязан считать это терпимым (залогировать и пропустить), а не сбоем загрузки уровня.
pub fn load_environment_shader(
    assets: &Assets,
    environment: &str,
) -> Result<ShaderFile, SkyboxError> {
    let logical = format!("{environment}.shader");
    let bytes = assets
        .environment_shader_bytes(&logical)
        .map_err(SkyboxError::Asset)?;
    let mut shader = ShaderFile::parse_bytes(&bytes).map_err(SkyboxError::Shader)?;
    for definition in &mut shader.definitions {
        let already_unlit = definition.directives.iter().any(is_nolightmap_directive);
        if !already_unlit {
            definition.directives.push(Directive {
                name: "surfaceParam".to_owned(),
                arguments: vec!["nolightmap".to_owned()],
            });
        }
    }
    Ok(shader)
}

fn is_nolightmap_directive(directive: &Directive) -> bool {
    directive.name.eq_ignore_ascii_case("surfaceparam")
        && directive
            .arguments
            .iter()
            .any(|argument| argument.eq_ignore_ascii_case("nolightmap"))
}

/// Полуребро skybox-куба ≙ `sub_413E40` (`LongShot::update`): `s = far_clip / sqrt(3) * 0.99` — литерал `0.99f` по `0x682F1C`, `double 3.0` под `sqrtpd` по `0x682F20`. `far_clip` — `far-clip-plane` из `Scripts/camera.txt` (аксессор `sub_4B1770`; шипнутый КДР — 600 ⇒ s ≈ 342.946, кодовый дефолт `sub_4B12D0` — 420 ⇒ s ≈ 240.594). Диагональ куба `s*sqrt(3) = far*0.99`: куб вписан во фрустум с запасом 1 %. Прежде порт выводил то же число из СВОЕЙ far по габаритам уровня (`(bounds*4).max(600)`); теперь оба конца оригинальные: файл даёт far, функция — ребро (спека script-coverage, 5b).
#[must_use]
pub fn half_extent(far_clip: f32) -> f32 {
    far_clip / 3.0_f32.sqrt() * 0.99
}

/// Строит шесть кусков-граней куба неба с центром `center` и полуребром `half_extent`, по [`RenderPiece`] на грань с материалом `env/<suffix>` по шипнутой конвенции `.shader`. Вызывающий ставит их в [`super::gpu::Floor::Sky`] (небо не привязано к этажу и не должно прятаться за переключателем этажей; `Floor::Sky` ещё и пере-центрирует `center` на камеру каждый кадр, поэтому для постоянного следующего за камерой неба уровня передавать `[0.0, 0.0, 0.0]` и дать рендереру сдвинуть, `load_skybox` в `scene.rs`). Нормаль каждой грани внутрь (к `center`): камера внутри куба, а геометрия `Floor::Unassigned` и `Floor::Sky` рисуется двусторонне независимо (`effective_cull` в `gpu.rs`), так что выбор косметический.
#[must_use]
pub fn skybox_pieces(center: [f32; 3], half_extent: f32) -> Vec<RenderPiece> {
    FACES
        .iter()
        .map(|face| face_piece(center, half_extent, face))
        .collect()
}

fn face_piece(center: [f32; 3], half_extent: f32, face: &Face) -> RenderPiece {
    let mut positions = Vec::with_capacity(4);
    let mut normals = Vec::with_capacity(4);
    let mut tex_coords = Vec::with_capacity(4);
    let normal = [-face.view[0], -face.view[1], -face.view[2]];
    // Порядок углов задаёт UV (0,0)-(1,0)-(1,1)-(0,1): `u` идёт вдоль `face.right` (0 — левый край, 1 — правый), `v` вдоль `-face.up` (0 — верх, 1 — низ; у синтетической геометрии нет «начала V файла», в отличие от `general/basis` в `gpu.rs`, поэтому сверху вниз с ростом V — выбор модуля, согласованный на всех шести гранях общим выводом `Face`).
    for (u, v) in [(0.0_f32, 0.0_f32), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
        let s = u * 2.0 - 1.0;
        let t = 1.0 - v * 2.0;
        let mut position = [0.0_f32; 3];
        for axis in 0..3 {
            position[axis] = center[axis]
                + half_extent * (face.view[axis] + s * face.right[axis] + t * face.up[axis]);
        }
        positions.push(Point3(position));
        normals.push(Vector3(normal));
        tex_coords.push(Point2([u, v]));
    }
    RenderPiece {
        name: format!("env/{}", face.suffix),
        positions,
        normals,
        tex_coords,
        lightmap_uv: Vec::new(),
        indices: vec![0, 1, 2, 0, 2, 3],
        material_name: Some(format!("env/{}", face.suffix)),
        world: IDENTITY,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    const LEVELS_TXT_FIXTURE: &str = "level\tepisode\tLongshot\nh_house\t0\tshaders.sys/environment_new/down_city\nsuburbia\t1\tnone\n";

    static NEXT_FIXTURE: AtomicUsize = AtomicUsize::new(0);

    /// Одноразовый корень оверлея `Assets` ровно с одним настоящим файлом — текстом шейдера, который [`load_environment_shader`] читает через `Assets::environment_shader_bytes` (в отличие от остальных тестов модуля, этот обязан пройти настоящий путь чтения ассета, а не только логику директив в памяти — вывод ревью).
    struct ShaderFixture {
        base: std::path::PathBuf,
    }

    impl ShaderFixture {
        fn new(environment: &str, contents: &str) -> Self {
            let base = std::env::temp_dir().join(format!(
                "kdr-skybox-shader-fixture-{}-{}",
                std::process::id(),
                NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed)
            ));
            let path = base.join(format!("{environment}.shader"));
            std::fs::create_dir_all(path.parent().expect("fixture parent"))
                .expect("fixture parent dirs");
            std::fs::write(&path, contents).expect("fixture shader file");
            Self { base }
        }
    }

    impl Drop for ShaderFixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.base);
        }
    }

    #[test]
    fn resolves_the_longshot_column_by_header_name_case_insensitive_level_match() {
        assert_eq!(
            environment_shader_name(LEVELS_TXT_FIXTURE, "H_HOUSE"),
            Some("shaders.sys/environment_new/down_city".to_owned())
        );
    }

    /// ≙ `sub_413E40`: полуребро = `far/√3·0.99`, оба конца — оригинальные числа (шипнутый far 600 ⇒ 342.946…, дефолт `sub_4B12D0` 420 ⇒ 240.594…).
    #[test]
    fn the_half_extent_is_far_over_sqrt3_times_0_99() {
        assert!((half_extent(600.0) - 342.946_42).abs() < 1.0e-3);
        assert!((half_extent(420.0) - 240.062_24).abs() < 1.0e-3);
        // Диагональ куба = far·0.99 — «вписан во фрустум с запасом 1 %».
        assert!((half_extent(600.0) * 3.0_f32.sqrt() - 594.0).abs() < 1.0e-2);
        // Прежняя схема порта (far из габаритов уровня) дала бы ДРУГОЕ число на большой карте; теперь far приходит только из файла.
        assert!((half_extent(1200.0) - 2.0 * half_extent(600.0)).abs() < 1.0e-3);
    }

    #[test]
    fn a_none_cell_and_a_missing_row_both_resolve_to_none() {
        assert_eq!(
            environment_shader_name(LEVELS_TXT_FIXTURE, "suburbia"),
            None
        );
        assert_eq!(
            environment_shader_name(LEVELS_TXT_FIXTURE, "suburbia_night"),
            None
        );
    }

    #[test]
    fn empty_or_headerless_text_resolves_to_none_rather_than_panicking() {
        assert_eq!(environment_shader_name("", "h_house"), None);
        assert_eq!(environment_shader_name("just one line\n", "h_house"), None);
    }

    #[test]
    fn skybox_pieces_produces_six_inward_facing_quads_around_the_center() {
        let pieces = skybox_pieces([1.0, 2.0, 3.0], 10.0);
        assert_eq!(pieces.len(), 6);
        for piece in &pieces {
            assert_eq!(piece.positions.len(), 4);
            assert_eq!(piece.normals.len(), 4);
            assert_eq!(piece.tex_coords.len(), 4);
            assert_eq!(piece.indices, vec![0, 1, 2, 0, 2, 3]);
            assert!(piece.lightmap_uv.is_empty());
            assert_eq!(piece.material_name.as_deref(), Some(piece.name.as_str()));
            assert!(piece.name.starts_with("env/"));
            for position in &piece.positions {
                assert!(position.0.iter().all(|value| value.is_finite()));
            }
        }
        let names: std::collections::BTreeSet<&str> =
            pieces.iter().map(|piece| piece.name.as_str()).collect();
        assert_eq!(
            names,
            std::collections::BTreeSet::from([
                "env/front",
                "env/back",
                "env/left",
                "env/right",
                "env/up",
                "env/down"
            ])
        );
    }

    fn piece_by_suffix<'a>(pieces: &'a [RenderPiece], suffix: &str) -> &'a RenderPiece {
        pieces
            .iter()
            .find(|piece| piece.name == format!("env/{suffix}"))
            .unwrap_or_else(|| panic!("no env/{suffix} piece"))
    }

    /// Четыре боковые грани (`front`/`back`/`left`/`right`) обязаны делить ОДНУ опору «вверх» (мировой `+Z`), чтобы горизонт читался ровным и непрерывным по всем, а не повёрнутым или зеркальным относительно соседей (наблюдение ручного плейтеста «некоторые грани повёрнуты или перевёрнуты»).
    #[test]
    fn all_four_side_faces_share_a_level_horizon() {
        let pieces = skybox_pieces([0.0, 0.0, 0.0], 5.0);
        for suffix in ["front", "back", "left", "right"] {
            let piece = piece_by_suffix(&pieces, suffix);
            // Порядок углов (u,v) = (0,0),(1,0),(1,1),(0,1): индексы 0/1 — верхний край (v=0), 2/3 — нижний (v=1).
            for &top in &[0, 1] {
                assert_eq!(
                    piece.positions[top].0[2], 5.0,
                    "{suffix}: top-edge corner {top} is not at the shared horizon height"
                );
            }
            for &bottom in &[2, 3] {
                assert_eq!(
                    piece.positions[bottom].0[2], -5.0,
                    "{suffix}: bottom-edge corner {bottom} is not at the shared floor height"
                );
            }
        }
    }

    /// Закрепляет отображение, восстановленное из оригинала дизассемблером ([`Face`]: позиции из `sub_413E40` @ `0x413E40`, таблица UV из `sub_4133C0` @ `0x70BF28`): каждый сгенерированный угол обязан удовлетворять формуле оригинала для своей грани — это чинит повёрнутую на 90° панораму и неверно ориентированные полюса. Записано формулой, а не индексами углов, чтобы смена ПОРЯДКА углов не удовлетворила её молча, сдвинув картинку.
    #[test]
    fn every_face_reproduces_the_originals_uv_table() {
        let pieces = skybox_pieces([0.0, 0.0, 0.0], 1.0);
        // (суффикс, ожидаемые u, v) как функции мировой позиции угла.
        type UvRule = (&'static str, fn([f32; 3]) -> f32, fn([f32; 3]) -> f32);
        let table: [UvRule; 6] = [
            ("down", |p| (1.0 + p[0]) / 2.0, |p| (1.0 - p[1]) / 2.0),
            ("up", |p| (1.0 + p[1]) / 2.0, |p| (1.0 - p[0]) / 2.0),
            ("right", |p| (1.0 + p[0]) / 2.0, |p| (1.0 - p[2]) / 2.0),
            ("left", |p| (1.0 - p[0]) / 2.0, |p| (1.0 - p[2]) / 2.0),
            ("front", |p| (1.0 - p[1]) / 2.0, |p| (1.0 - p[2]) / 2.0),
            ("back", |p| (1.0 + p[1]) / 2.0, |p| (1.0 - p[2]) / 2.0),
        ];
        for (suffix, expect_u, expect_v) in table {
            let piece = piece_by_suffix(&pieces, suffix);
            for (corner, position) in piece.positions.iter().enumerate() {
                let uv = piece.tex_coords[corner].0;
                assert_eq!(
                    (uv[0], uv[1]),
                    (expect_u(position.0), expect_v(position.0)),
                    "env/{suffix} corner {corner} at {:?} does not match the original's UV table",
                    position.0
                );
            }
        }
    }

    /// Геометрическая непрерывность швов — единственным способом, переживающим поворот полюсов относительно боковых: две грани с общим физическим ребром обязаны дать для него ОДНУ пару концов. Сравнение индексов углов (как прежняя версия теста) закладывает допущение, которого у оригинала нет (`up` повёрнут на 90° против `front`), хотя куб без зазоров.
    #[test]
    fn adjacent_faces_share_their_cube_edge_without_a_gap() {
        let pieces = skybox_pieces([0.0, 0.0, 0.0], 5.0);
        let edge_points = |suffix: &str, other: &Face| -> Vec<[i32; 3]> {
            let piece = piece_by_suffix(&pieces, suffix);
            let mut shared: Vec<[i32; 3]> = piece
                .positions
                .iter()
                .filter(|position| {
                    // Угол лежит на плоскости соседа, когда он крайний вдоль внешней нормали соседа.
                    (0..3)
                        .map(|axis| position.0[axis] * other.view[axis])
                        .sum::<f32>()
                        > 4.9
                })
                .map(|position| {
                    [
                        position.0[0] as i32,
                        position.0[1] as i32,
                        position.0[2] as i32,
                    ]
                })
                .collect();
            shared.sort();
            shared
        };
        // Каждая упорядоченная пара не-противоположных граней делит ровно одно ребро, то есть два угла.
        for a in FACES.iter() {
            for b in FACES.iter() {
                let opposite: f32 = (0..3).map(|axis| a.view[axis] * b.view[axis]).sum();
                if opposite.abs() > 0.5 {
                    continue;
                }
                let from_a = edge_points(a.suffix, b);
                let from_b = edge_points(b.suffix, a);
                assert_eq!(from_a.len(), 2, "env/{} vs env/{}", a.suffix, b.suffix);
                assert_eq!(
                    from_a, from_b,
                    "env/{} and env/{} do not meet on the same cube edge",
                    a.suffix, b.suffix
                );
            }
        }
    }

    #[test]
    fn load_environment_shader_adds_nolightmap_only_when_absent() {
        // Вывод ревью: тест повторял цикл вставки директив `load_environment_shader` по месту на вручную собранном `ShaderFile` и не мог упасть при регрессии настоящей функции; теперь прогоняется настоящая функция целиком через настоящий оверлей `Assets` с ровно тем текстом шейдера, который она читает.
        let environment = "shaders.sys/environment_new/fixture_test";
        let fixture = ShaderFixture::new(
            environment,
            "env/front { cull back { clampmap textures.sys/env/front.tga } }\n\
             already_flagged { surfaceParam nolightmap { clampmap textures.sys/env/x.tga } }\n",
        );
        let assets = Assets::new(fixture.base.clone());
        let shader = load_environment_shader(&assets, environment).expect("fixture shader loads");

        let front = shader.definition("env/front").unwrap();
        assert_eq!(
            front
                .directives
                .iter()
                .filter(|directive| is_nolightmap_directive(directive))
                .count(),
            1
        );
        let already_flagged = shader.definition("already_flagged").unwrap();
        assert_eq!(
            already_flagged
                .directives
                .iter()
                .filter(|directive| is_nolightmap_directive(directive))
                .count(),
            1,
            "an existing nolightmap flag must not be duplicated"
        );
    }
}
