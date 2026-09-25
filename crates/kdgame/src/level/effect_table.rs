//! `Scripts/Effects/3DEffects.txt` — the tab-separated table that maps an effect-system name to
//! the classes, materials and parameters that implement it (recon `HALO-EFFECTS.md`).
//!
//! **Parameters are positional.** The `Name=` prefixes in the shipped file are documentation:
//! no parameter-name string exists anywhere in `kdgame.exe`, and the constructors read their
//! parameter block at fixed offsets in column order. This parser therefore keeps the values in
//! source order and hands them out by index; it uses the `Name=` text for nothing but stripping.
//!
//! The port builds halo systems ([`HaloSystem`]) and particle systems
//! ([`EffectTable::particle_effects`]) out of this table. The remaining systems — explosions,
//! weapon VFX, and the inert `light(...)` editor leftovers (recon `0x41E660`) — are parsed and counted so their
//! absence is reported rather than silently invisible, but nothing is built from them.

use std::collections::{BTreeMap, BTreeSet};

use super::halo::HaloResponse;
use super::particles::ParticleSystem;

/// Column indices in the shipped table. Named here rather than inline so the layout is stated
/// once: system name, human description (CP1251, unused), effect count (unused — the row grouping
/// is authoritative), class, material, sound file (unused), sound-movie flag (unused), then
/// parameters from [`FIRST_PARAM_COLUMN`] on.
const SYSTEM_COLUMN: usize = 0;
const CLASS_COLUMN: usize = 3;
const MATERIAL_COLUMN: usize = 4;
const SOUND_COLUMN: usize = 5;
const SOUND_MOVES_COLUMN: usize = 6;
const FIRST_PARAM_COLUMN: usize = 7;

/// One implementing effect of one system: a class name, the material it draws with, and its
/// positional parameters with any `Name=` prefix stripped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EffectDef {
    pub class: String,
    pub material: String,
    /// The `Sound File` column: a name for [`crate::logic::sound::variant_path`], not a path with
    /// an extension (`crush/wood_crash_01`). Empty on most rows, and an empty one is decisive —
    /// the effect constructor (e.g. `sub_4D2A50`) compares this string against the empty string
    /// and builds an `EmptySound` when it matches, instead of touching `ISound` at all.
    pub sound: String,
    /// The `SndMov` column, as the effect constructors read it: byte `+24` of the effect
    /// descriptor. Non-zero builds an `ActiveSound` (`sub_4FA660`, group `looping`, repositioned
    /// as the effect moves); zero builds a `FixedSound` (`sub_4FA810`, group `amb_onetime`, one
    /// shot at the point it was created at).
    pub sound_moves: bool,
    pub params: Vec<String>,
    /// ⭐ KDR-146: имена параметров, параллельно [`Self::params`] — префикс `Key=` каждой
    /// ячейки, пустая строка у флага без `=` (`constmark`). Позиционное чтение
    /// ([`Self::param`]) не тронуто; именованное — [`Self::param_named`] — живёт рядом.
    ///
    /// ⚠️ Это НЕ отказ от «параметры позиционны» (заголовок модуля): конструкторы оригинала
    /// читают блок параметров по СМЕЩЕНИЯМ, и парсер обязан держать порядок. Имена нужны
    /// только читателю данных — система `wood_destruct` (`GlassDestruct`, KDR-146) несёт
    /// восемь именованных чисел, и разбирать их позиционными индексами значило бы
    /// дублировать их список с [ДАН]-комментарием. У шипнутой таблицы имена уникальны
    /// внутри своей строки, поэтому «найти по имени» здесь однозначно.
    pub param_keys: Vec<String>,
}

impl EffectDef {
    /// The `index`-th positional parameter as a number, if it is present and parses.
    #[must_use]
    pub fn param(&self, index: usize) -> Option<f32> {
        self.params.get(index)?.parse::<f32>().ok()
    }

    /// ⭐ KDR-146: значения именованного параметра — ячейка `Key=v[,v2,v3]`, разбитая по
    /// запятым (`Accel=0, 0, -8` → `[0.0, 0.0, -8.0]`; пробелы после запятой шипнутая
    /// таблица ставит). `None` — параметра с этим именем в строке нет или его значения не
    /// читаются числами; одиночное число вернётся списком из одного.
    #[must_use]
    pub fn param_named(&self, name: &str) -> Option<Vec<f32>> {
        let raw = self
            .param_keys
            .iter()
            .zip(&self.params)
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value)?;
        raw.split(',')
            .map(|part| part.trim().parse::<f32>().ok())
            .collect()
    }
}

/// The parsed table: system name to its effects, in file order within each system.
#[derive(Clone, Debug, Default)]
pub struct EffectTable {
    systems: BTreeMap<String, Vec<EffectDef>>,
}

impl EffectTable {
    /// Parses the table. Never fails: a malformed or truncated row is skipped, matching the way
    /// the rest of this crate treats shipped data it cannot use (the original ships exactly one
    /// such file and the port must not refuse to start over a stray line).
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let mut systems: BTreeMap<String, Vec<EffectDef>> = BTreeMap::new();
        let mut current: Option<String> = None;
        for line in text.lines() {
            if line.trim().is_empty() {
                continue;
            }
            let columns: Vec<&str> = line.split('\t').collect();
            // A non-empty first column opens a system and carries nothing else; every following
            // row with an empty first column implements the system opened above it. Measured over
            // the shipped file: of its 756 non-empty rows, exactly one has both a system name and
            // a class, and that one is the human-readable header (`System Name` / `Effect names`).
            // Treating an opening row as an effect would turn that header into a phantom system.
            if let Some(name) = columns.get(SYSTEM_COLUMN).map(|cell| cell.trim()) {
                if !name.is_empty() {
                    current = Some(name.to_owned());
                    systems.entry(name.to_owned()).or_default();
                    continue;
                }
            }
            let Some(system) = current.as_ref() else {
                continue;
            };
            let class = columns.get(CLASS_COLUMN).map_or("", |cell| cell.trim());
            if class.is_empty() {
                // The system-opening row itself carries no class; only its children do.
                continue;
            }
            let material = columns
                .get(MATERIAL_COLUMN)
                .map_or("", |cell| cell.trim())
                .to_owned();
            // ⭐ KDR-146: значения и имена снимаются одним проходом, чтобы оба списка были
            // параллельны и обрывались на ТОЙ ЖЕ ячейке, что и раньше (первая пустая).
            let mut cells: Vec<(String, String)> = Vec::new();
            for cell in columns.iter().skip(FIRST_PARAM_COLUMN) {
                let value = strip_param_name(cell.trim());
                if value.is_empty() {
                    break;
                }
                cells.push((param_name(cell.trim()).to_owned(), value.to_owned()));
            }
            let params: Vec<String> = cells.iter().map(|(_, value)| value.clone()).collect();
            let param_keys: Vec<String> = cells.into_iter().map(|(key, _)| key).collect();
            let sound = columns
                .get(SOUND_COLUMN)
                .map_or("", |cell| cell.trim())
                .to_owned();
            // Any non-empty, non-`0` cell counts: the original tests a byte for zero, and the
            // shipped file only ever writes `0`, `1` or nothing at all.
            let sound_moves = matches!(
                columns.get(SOUND_MOVES_COLUMN).map(|cell| cell.trim()),
                Some(flag) if !flag.is_empty() && flag != "0"
            );
            systems.entry(system.clone()).or_default().push(EffectDef {
                class: class.to_owned(),
                material,
                sound,
                sound_moves,
                params,
                param_keys,
            });
        }
        Self { systems }
    }

    /// Every effect of one system, or an empty slice if the system is not in the table.
    #[must_use]
    pub fn effects(&self, system: &str) -> &[EffectDef] {
        self.systems.get(system).map_or(&[], Vec::as_slice)
    }

    /// ⭐ TD-E01: объявлена ли система ВООБЩЕ (парсер регистрирует и открывающую
    /// строку без имён слоёв — `hit_medikit`'s Number=2 при пустой колонке Effect names).
    /// Отличает «система есть, слои фиксированные» от «системы нет».
    #[must_use]
    pub fn has_system(&self, system: &str) -> bool {
        self.systems.contains_key(system)
    }

    /// The `(group, variant)` pair a named effect system plays when it is created, or `None` if
    /// no row of the system names a sound.
    ///
    /// One system is several rows and each row carries its own sound cell; the original builds a
    /// sound object per row (`sub_4D2A50` and its 28 siblings each do their own
    /// `EmptySound`/`FixedSound`/`ActiveSound` choice), so the first row that names one is the one
    /// this port plays. Measured over the shipped table, no system names a sound on more than one
    /// row, so "first" and "only" coincide today.
    #[must_use]
    pub fn system_sound(&self, system: &str) -> Option<(&'static str, String)> {
        let def = self
            .effects(system)
            .iter()
            .find(|def| !def.sound.is_empty())?;
        let group = if def.sound_moves {
            crate::logic::sound::GROUP_LOOPING
        } else {
            crate::logic::sound::GROUP_AMB_ONETIME
        };
        Some((group, crate::logic::sound::plain_variant_path(&def.sound)))
    }

    /// How many systems the table defines, halo or not.
    #[must_use]
    pub fn system_count(&self) -> usize {
        self.systems.len()
    }

    /// Resolves a system name to a halo, or `None` when the system is absent or implemented by
    /// something this port does not draw.
    ///
    /// A system with several effects contributes its first halo one; no shipped halo system has
    /// more than one effect, and mixing a halo with particles in one system is not something the
    /// corpus does.
    #[must_use]
    pub fn halo_system(&self, system: &str) -> Option<HaloSystem> {
        self.effects(system).iter().find_map(HaloSystem::from_def)
    }

    /// Every effect row of `system` that this port models as a particle system, in file order.
    ///
    /// Unlike [`Self::halo_system`] this returns ALL matching rows rather than the first: the
    /// original runs every effect of a system together (a name is one authored effect, implemented
    /// by one or more classes), and the shipped `explosion*` systems really do carry several rows.
    /// The five systems the maps place — `small_flame`, `firefly`, `vapour_1`, `vapour_2`,
    /// `heavy_smoke_1` — each have exactly one, so today this always yields zero or one; taking
    /// them all is what keeps a multi-row system from being silently half-drawn.
    ///
    /// The caller still has to build each definition ([`super::particles::ParticleSystem::from_def`]),
    /// because a system is only meaningful at a placement: its origin, the global effect-quality
    /// density and its seed all come from the level, not from the table.
    #[must_use]
    pub fn particle_effects(&self, system: &str) -> Vec<&EffectDef> {
        self.effects(system)
            .iter()
            .filter(|def| ParticleSystem::implements_class(&def.class))
            .collect()
    }

    /// Every distinct material named by a row this port models as a particle system, over the
    /// WHOLE table, in first-seen order.
    ///
    /// Блок D: событийный эффект называет систему в момент попадания или взрыва, а не при загрузке
    /// карты, поэтому материалы под него разрешаются наперёд по всей таблице —
    /// [`crate::level::gpu::PreparedLevel::event_particle_materials`]. В шипнутом файле это ровно
    /// 7 имён на 25 систем (`fire`, `smoke`, `black_smoke`, `heavy_smoke`, `vapour`, `fountain`,
    /// `fire_fly`), так что «наперёд по всей таблице» здесь не расточительство, а короткий список.
    #[must_use]
    pub fn particle_materials(&self) -> Vec<&str> {
        let mut seen = BTreeSet::new();
        let mut order = Vec::new();
        for def in self.systems.values().flatten() {
            if !ParticleSystem::implements_class(&def.class) || def.material.is_empty() {
                continue;
            }
            // ⭐ KDR-48: у много-кадровых декалей `MarkEffect` ячейка материала -- СПИСОК кадров
            // через запятую ([ДАН] `blackmark,blackmark1,...`). ⭐ Жребий кадра: конкретный кадр
            // выбирается при спавне ([`MarkSystem::frame_material`]), так что наперёд
            // разрешаются ВСЕ кадры списка -- иначе выпавший не-первый кадр остался бы без
            // пайплайна и не нарисовался бы вовсе.
            let frames: Vec<&str> = if def.class == "MarkEffect" {
                super::particles::MarkSystem::frames(&def.material)
            } else if def.class == "LineDLightEffect" {
                // ⭐ W3.3: материал динамического света -- ЗАШИТАЯ строка `"dynlight"` слота 10
                // оригинала (`sub_4EB390`), НЕ колонка слоя (у 27 из 28 шипнутых строк она
                // пуста): разрешается по классу, а не по данным ячейки.
                vec!["dynlight"]
            } else {
                vec![def.material.as_str()]
            };
            for name in frames {
                if name.is_empty() {
                    continue;
                }
                if seen.insert(name) {
                    order.push(name);
                }
            }
        }
        order
    }
}

/// A halo-drawing system resolved out of the table: how it responds to distance, and the material
/// its sprite draws with.
#[derive(Clone, Debug, PartialEq)]
pub struct HaloSystem {
    pub response: HaloResponse,
    pub material: String,
}

impl HaloSystem {
    /// Builds a halo out of an effect definition, or `None` if the class is not one of the halo
    /// classes or its parameters are not all present.
    ///
    /// `BlinkingHaloEffect` is deliberately absent: it exists in the binary and in the table, but
    /// no shipped map places it, so modelling its sine-driven pulse would be untestable
    /// invention. A level that did place one would be reported as an unresolved system rather
    /// than silently drawn as a steady halo.
    #[must_use]
    pub fn from_def(def: &EffectDef) -> Option<Self> {
        let response = match def.class.as_str() {
            // Column order (`sub_4E7F90`): SmallSize, LargeSize, NearDist, FarDist,
            // NearColorFactor, FarColorFactor.
            "HaloEffect" => HaloResponse::Distance {
                small_size: def.param(0)?,
                large_size: def.param(1)?,
                near_dist: def.param(2)?,
                far_dist: def.param(3)?,
                near_color_factor: def.param(4)?,
                far_color_factor: def.param(5)?,
            },
            // `sub_4E81D0` reads one parameter and holds size and colour constant.
            "SimpleHaloEffect" => HaloResponse::Fixed {
                size: def.param(0)?,
            },
            _ => return None,
        };
        Some(Self {
            response,
            material: def.material.clone(),
        })
    }
}

/// Strips a `Name=` prefix from a parameter cell, leaving the value.
///
/// Cells without `=` are flags (`constmark`, `splash`, `dmark` on the mark effects) and are kept
/// whole: the original assigns by position, so a flag still occupies its slot.
fn strip_param_name(cell: &str) -> &str {
    match cell.split_once('=') {
        Some((_, value)) => value.trim(),
        None => cell,
    }
}

/// ⭐ KDR-146: имя `Key=`-префикса ячейки параметра; пустая строка у флага без `=`.
fn param_name(cell: &str) -> &str {
    match cell.split_once('=') {
        Some((name, _)) => name.trim(),
        None => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rows copied verbatim from the shipped `3DEffects.txt`, tabs and all, with the CP1251
    /// description column replaced by an ASCII placeholder (this port never reads it).
    const TABLE: &str = "System Name\tName\tNumber\tEffect names\tShader\tSound File\tSndMov\tParams\n\
halo\tdescription\t1\n\
\t\t\tHaloEffect\thalo\t\t0\tSmallSize=0.2\tLargeSize=0.5\tNearDist=8.0\tFarDist=16.0\tNearColorFactor=1.0\tFarColorFactor=0.5\n\
halo_middle\tdescription\t1\n\
\t\t\tHaloEffect\thalo\t\t0\tSmallSize=0.13\tLargeSize=0.7\tNearDist=4.0\tFarDist=10.0\tNearColorFactor=1.0\tFarColorFactor=0.5\n\
halo_new\tdescription\t1\n\
\t\t\tSimpleHaloEffect\thalo\t\t0\tSize=0.2\n\
firefly\tdescription\t1\n\
\t\t\tFlyEffect\tfire_fly\t\t0\tSize=0.01\tSizeRnd=0.005\tMaxPartNum=20\tMinRadius=0.2\tRadiusRange=0.4\tMinVel=3.0, 3.0, 1.0\n\
small_flame\tdescription\t1\n\
\t\t\tFireEffect\tfire\t\t0\tVelXY=0.5\tVelZ=2.0\tSizeBegin=0.05\tSizeRnd=0.05\tSizeRange=0.04\tLifeTime=1.8\tTurnsNum=-1\tReduceTime=3.0\n\
two_part\tdescription\t2\n\
\t\t\tFireEffect\tfire\t\t0\tVelXY=0.5\tVelZ=2.0\tSizeBegin=0.05\tSizeRnd=0.05\tSizeRange=0.04\tLifeTime=1.8\n\
\t\t\tHeavySmokeEffect\tsmoke\t\t0\tBirthRange=0.2\tVel=0.2,0.2, 1.3\tAccel=-0.3, -0.3, 0.1\tSizeBegin=0.1\tSizeRnd=0.2\tSizeRange=0.4\tLifeTime=5.0\tMaxPartNum=30\n\
mixed\tdescription\t2\n\
\t\t\tHaloEffect\thalo\t\t0\tSmallSize=0.2\tLargeSize=0.5\tNearDist=8.0\tFarDist=16.0\tNearColorFactor=1.0\tFarColorFactor=0.5\n\
\t\t\tMarkEffect\tblackmark\t\t\tRadius=1.0\tconstmark\n\
mark\tdescription\t1\n\
\t\t\tMarkEffect\tblackmark,blackmark2\t\t\tRadius=1.0\tconstmark\n";

    /// The `Sound File`/`SndMov` pair, verbatim from the shipped `model_destruct` and
    /// `glass_destruct` systems (both name a sound, both with `SndMov` clear) plus a synthetic
    /// row with the flag set, since the shipped table never combines the two.
    const SOUND_TABLE: &str =
        "System Name\tName\tNumber\tEffect names\tShader\tSound File\tSndMov\tParams\n\
glass_destruct\tdescription\t1\n\
\t\t\tGlassDestruct\t\tcrush/glass_crash_04\t0\tMinVelFactor=1\tMaxVelFactor=10\n\
model_destruct\tdescription\t2\n\
\t\t\tSparkleEffect\thit_smoke_sparks\t\t\tVel=1.5, 1.5, 1.5\n\
\t\t\tGrenadeEffect\tsmoke\tcrush/wood_crash_01\t0\tVel=0.1, 0.1, 0.6\n\
engine\tdescription\t1\n\
\t\t\tSmokeEffect\tsmoke\ttechnics/Engine_01\t1\tBirthRange=0.02\n\
silent\tdescription\t1\n\
\t\t\tSmokeEffect\tsmoke\t\t0\tBirthRange=0.02\n";

    #[test]
    fn the_sound_columns_choose_the_group_the_effect_constructors_choose() {
        let table = EffectTable::parse(SOUND_TABLE);
        // `SndMov` clear -> FixedSound -> `amb_onetime`, one shot where it was created.
        assert_eq!(
            table.system_sound("glass_destruct"),
            Some(("amb_onetime", "sounds/crush/glass_crash_04.wav".to_owned()))
        );
        // `SndMov` set -> ActiveSound -> `looping`. The two must not collapse to one group.
        assert_eq!(
            table.system_sound("engine"),
            Some(("looping", "sounds/technics/Engine_01.wav".to_owned()))
        );
        assert_ne!(
            table.system_sound("engine").map(|(group, _)| group),
            table.system_sound("glass_destruct").map(|(group, _)| group)
        );
        // A multi-row system takes the row that names a sound, not row 0.
        assert_eq!(
            table.system_sound("model_destruct"),
            Some(("amb_onetime", "sounds/crush/wood_crash_01.wav".to_owned()))
        );
        assert!(table.effects("model_destruct")[0].sound.is_empty());
        // An empty cell is decisive: the constructor builds `EmptySound` and never calls `ISound`.
        assert_eq!(table.system_sound("silent"), None);
        assert_eq!(table.system_sound("no such system"), None);
        // The path is the plain builder: `Engine_01` keeps its capital, unlike `variant_path`.
        assert_ne!(
            table.system_sound("engine").map(|(_, path)| path),
            Some("sounds/technics/engine_01.wav".to_owned())
        );
    }

    /// The SHIPPED table, not a fixture: the systems a bullet and a grenade actually name have to
    /// resolve to sound files that are really on disk. This is the test that catches an off-by-one
    /// in [`SOUND_COLUMN`] — the neighbouring columns hold a material name and a `0`, and neither
    /// would ever be a `.wav` under `kdr_sounds`.
    #[test]
    fn the_shipped_table_gives_a_real_file_for_the_hit_and_explosion_systems() {
        let base = std::path::PathBuf::from(
            std::env::var_os("KDR_GAME_DIR")
                .unwrap_or_else(|| "/Volumes/T7/Games/ParadiseCrackedRemaster".into()),
        );
        let scripts = base.join("Data_unpacked/kdr_scripts/Scripts/Effects/3DEffects.txt");
        let Ok(bytes) = std::fs::read(&scripts) else {
            return;
        };
        let table = EffectTable::parse(&String::from_utf8_lossy(&bytes));
        let sounds = base.join("Data_unpacked/kdr_sounds");
        // `standart_shell`'s `hit_effect`, i.e. what the starting weapon plays on a hit, one
        // grenade explosion system, and (KDR-145) the two destruct systems: wood_destruct is
        // the glass-crash system a SMASHED GLASS object goes through (no `glass_destruct`
        // string in the binary), model_destruct -- the wood crash of the model_destruct branch.
        for (system, expected) in [
            ("hit_small_sparks", "sounds/stuff/ricoshot_00.wav"),
            ("hit_huge_g_explosion", "sounds/explodes/ex1.wav"),
            ("model_destruct", "sounds/crush/wood_crash_01.wav"),
            ("wood_destruct", "sounds/crush/glass_crash_04.wav"),
        ] {
            let (group, variant) = table
                .system_sound(system)
                .unwrap_or_else(|| panic!("{system} names no sound"));
            assert_eq!(variant, expected, "{system}");
            assert_eq!(
                group, "amb_onetime",
                "{system} does not move with the effect"
            );
            let on_disk = sounds.join(variant.replacen("sounds/", "Sounds/", 1));
            assert!(on_disk.is_file(), "{} missing", on_disk.display());
        }
        // `spc_shield` is the one shipped family with `SndMov` set: a looping sound that follows
        // the effect. If the flag column were misread, this would come back as `amb_onetime`.
        assert_eq!(
            table.system_sound("spc_shield"),
            Some(("looping", "sounds/effects/shield.wav".to_owned()))
        );
        // And a system with an empty cell stays silent.
        assert_eq!(table.system_sound("small_flame"), None);
    }

    #[test]
    fn a_distance_halo_takes_its_six_parameters_in_column_order() {
        let table = EffectTable::parse(TABLE);
        let halo = table.halo_system("halo_middle").expect("halo_middle");
        assert_eq!(halo.material, "halo");
        assert_eq!(
            halo.response,
            HaloResponse::Distance {
                small_size: 0.13,
                large_size: 0.7,
                near_dist: 4.0,
                far_dist: 10.0,
                near_color_factor: 1.0,
                far_color_factor: 0.5,
            }
        );
    }

    #[test]
    fn two_systems_sharing_a_class_keep_their_own_parameters() {
        // `halo` and `halo_middle` are both HaloEffect with the same material and differ only in
        // their numbers -- exactly the case a parser that keyed on class instead of system would
        // collapse.
        let table = EffectTable::parse(TABLE);
        let plain = table.halo_system("halo").expect("halo");
        let middle = table.halo_system("halo_middle").expect("halo_middle");
        assert_ne!(plain.response, middle.response);
        let HaloResponse::Distance { near_dist, .. } = plain.response else {
            panic!("expected a distance response, got {:?}", plain.response);
        };
        assert!((near_dist - 8.0).abs() < f32::EPSILON);
    }

    #[test]
    fn a_simple_halo_takes_one_parameter() {
        let table = EffectTable::parse(TABLE);
        let halo = table.halo_system("halo_new").expect("halo_new");
        assert_eq!(halo.response, HaloResponse::Fixed { size: 0.2 });
    }

    #[test]
    fn non_halo_systems_parse_but_resolve_to_nothing() {
        let table = EffectTable::parse(TABLE);
        // Present in the table...
        assert_eq!(table.effects("firefly").len(), 1);
        assert_eq!(table.effects("firefly")[0].class, "FlyEffect");
        // ...but not something this port draws.
        assert!(table.halo_system("firefly").is_none());
        assert!(table.halo_system("mark").is_none());
    }

    #[test]
    fn an_unknown_system_resolves_to_nothing_rather_than_panicking() {
        let table = EffectTable::parse(TABLE);
        assert!(table.halo_system("no_such_system").is_none());
        assert!(table.effects("no_such_system").is_empty());
        assert!(table.particle_effects("no_such_system").is_empty());
    }

    #[test]
    fn a_particle_system_hands_back_the_row_its_class_and_material_come_from() {
        let table = EffectTable::parse(TABLE);
        let flame = table.particle_effects("small_flame");
        assert_eq!(flame.len(), 1);
        assert_eq!(flame[0].class, "FireEffect");
        assert_eq!(flame[0].material, "fire");
        assert_eq!(flame[0].param(0), Some(0.5), "VelXY, positionally");

        let flies = table.particle_effects("firefly");
        assert_eq!(flies.len(), 1);
        assert_eq!(flies[0].material, "fire_fly");
    }

    /// A system is one authored effect implemented by one or more class rows. No shipped particle
    /// system has more than one row today, but a multi-row one must come back whole rather than
    /// half-drawn -- which is the difference between `particle_effects` and `halo_system`.
    #[test]
    fn a_multi_row_system_yields_every_particle_row_it_carries() {
        let table = EffectTable::parse(TABLE);
        let both = table.particle_effects("two_part");
        assert_eq!(both.len(), 2);
        assert_eq!(both[0].class, "FireEffect");
        assert_eq!(both[1].class, "HeavySmokeEffect");
        assert_eq!(both[1].material, "smoke");
    }

    /// The two resolvers are independent filters over the same rows: a halo row is not a particle
    /// row, and a non-particle row in a system does not suppress the rest.
    ///
    /// ⭐ KDR-48: `mark` -- декали `MarkEffect` -- теперь ПАРТИКЛЬ-строка (шаг 3); halo нет.
    #[test]
    fn halo_and_mark_rows_are_not_particles() {
        let table = EffectTable::parse(TABLE);
        assert!(table.particle_effects("halo").is_empty());
        assert_eq!(
            table.particle_effects("mark").len(),
            1,
            "MarkEffect рисуется"
        );
        // `mixed` carries a halo and a mark; both resolvers see only their own.
        assert_eq!(table.effects("mixed").len(), 2);
        assert_eq!(table.particle_effects("mixed").len(), 1);
        assert!(table.halo_system("mixed").is_some());
        assert!(table.halo_system("small_flame").is_none());
    }

    #[test]
    fn parameter_values_are_taken_after_the_equals_sign_and_flags_are_kept_whole() {
        let table = EffectTable::parse(TABLE);
        let mark = &table.effects("mark")[0];
        assert_eq!(mark.params, vec!["1.0".to_owned(), "constmark".to_owned()]);
        // A flag is not a number, and asking for it as one says so rather than defaulting to zero.
        assert_eq!(mark.param(0), Some(1.0));
        assert_eq!(mark.param(1), None);
    }

    #[test]
    fn a_halo_row_missing_a_parameter_resolves_to_nothing_instead_of_defaulting() {
        let truncated = "halo_broken\tdescription\t1\n\
\t\t\tHaloEffect\thalo\t\t0\tSmallSize=0.13\tLargeSize=0.7\n";
        let table = EffectTable::parse(truncated);
        assert_eq!(table.effects("halo_broken").len(), 1);
        assert!(table.halo_system("halo_broken").is_none());
    }

    /// ⭐ KDR-146: именованное чтение — та же строка, что и позиционное (`mark` несёт и
    /// именованный `Radius=1.0`, и флаг `constmark` без `=`); значение с запятыми читается
    /// списком, промах по имени — `None`, а не ноль.
    #[test]
    fn a_parameter_is_readable_by_name_as_a_number_list() {
        let table = EffectTable::parse(TABLE);
        let mark = &table.effects("mark")[0];
        assert_eq!(mark.param_named("Radius"), Some(vec![1.0]));
        assert_eq!(
            mark.param_named("radius"),
            Some(vec![1.0]),
            "регистр свободен"
        );
        assert_eq!(mark.param_named("constmark"), None, "флаг не число");
        assert_eq!(mark.param_named("Nope"), None, "нет имени -- нет значения");

        // Векторный параметр: запятые внутри значения, пробелы после запятой шипнутой таблицы.
        let smoke = &table.effects("two_part")[1];
        assert_eq!(smoke.param_named("Accel"), Some(vec![-0.3, -0.3, 0.1]));
        assert_eq!(smoke.param_named("Vel"), Some(vec![0.2, 0.2, 1.3]));
        // Позиционное чтение не сломалось: порядок ячеек прежний.
        assert_eq!(mark.param(0), Some(1.0));
    }

    /// ⭐ KDR-146: ШИПНУТАЯ таблица — восемь именованных чисел слоя `GlassDestruct` системы
    /// `wood_destruct` (параметры осколков стекла) и три слоя `ModelDestructEffect` системы
    /// `model_destruct` (параметры обломков) читаются по именам. Это тест данных, а не парсера:
    /// порви таблицу — порт узнает здесь.
    #[test]
    fn the_shipped_destruct_layers_read_their_named_parameters() {
        let base = std::path::PathBuf::from(
            std::env::var_os("KDR_GAME_DIR")
                .unwrap_or_else(|| "/Volumes/T7/Games/ParadiseCrackedRemaster".into()),
        );
        let scripts = base.join("Data_unpacked/kdr_scripts/Scripts/Effects/3DEffects.txt");
        let Ok(bytes) = std::fs::read(&scripts) else {
            return;
        };
        let table = EffectTable::parse(&String::from_utf8_lossy(&bytes));
        let glass = &table
            .effects("wood_destruct")
            .iter()
            .find(|def| def.class == "GlassDestruct")
            .expect("wood_destruct несёт слой GlassDestruct");
        assert_eq!(glass.param_named("MinVelFactor"), Some(vec![0.1]));
        assert_eq!(glass.param_named("MaxVelFactor"), Some(vec![2.0]));
        assert_eq!(glass.param_named("Accel"), Some(vec![0.0, 0.0, -8.0]));
        assert_eq!(glass.param_named("VelDisp"), Some(vec![1.0, 1.0, 10.0]));
        assert_eq!(glass.param_named("MaxAngleVel"), Some(vec![1.0]));
        assert_eq!(glass.param_named("FrictionFactor"), Some(vec![0.0]));
        assert_eq!(glass.param_named("MaxSquare"), Some(vec![0.1]));
        assert_eq!(glass.param_named("LifeTime"), Some(vec![3.5]));

        let model: Vec<&EffectDef> = table
            .effects("model_destruct")
            .iter()
            .filter(|def| def.class == "ModelDestructEffect")
            .collect();
        assert_eq!(
            model.len(),
            3,
            "три слоя ModelDestructEffect в шипнутой строке"
        );
        let layer1 = model[0];
        assert_eq!(layer1.param_named("MinVelFactor"), Some(vec![0.5]));
        assert_eq!(layer1.param_named("MaxVelFactor"), Some(vec![1.0]));
        assert_eq!(layer1.param_named("ExplVelFactor"), Some(vec![1.0]));
        assert_eq!(layer1.param_named("Accel"), Some(vec![0.0, 0.0, -3.0]));
        assert_eq!(layer1.param_named("MaxAngleVel"), Some(vec![1.0]));
        assert_eq!(layer1.param_named("Density"), Some(vec![50.0]));
        assert_eq!(layer1.param_named("ScaleFactor"), Some(vec![6.0]));
        assert_eq!(layer1.param_named("LifeTime"), Some(vec![10.0]));
        let lifetimes: Vec<f32> = model
            .iter()
            .filter_map(|def| def.param_named("LifeTime").and_then(|v| v.first().copied()))
            .collect();
        assert_eq!(lifetimes, [10.0, 7.0, 12.0], "три слоя -- три срока жизни");
    }

    #[test]
    fn the_header_row_does_not_become_a_system() {
        let table = EffectTable::parse(TABLE);
        // "System Name" opens a system by the grouping rule, but carries no class row, so it has
        // no effects and cannot resolve to a halo.
        assert!(table.effects("System Name").is_empty());
        assert!(table.halo_system("System Name").is_none());
    }
}
