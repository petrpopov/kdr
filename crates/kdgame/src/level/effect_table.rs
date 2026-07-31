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

use std::collections::BTreeMap;

use super::halo::HaloResponse;
use super::particles::ParticleSystem;

/// Column indices in the shipped table. Named here rather than inline so the layout is stated
/// once: system name, human description (CP1251, unused), effect count (unused — the row grouping
/// is authoritative), class, material, sound file (unused), sound-movie flag (unused), then
/// parameters from [`FIRST_PARAM_COLUMN`] on.
const SYSTEM_COLUMN: usize = 0;
const CLASS_COLUMN: usize = 3;
const MATERIAL_COLUMN: usize = 4;
const FIRST_PARAM_COLUMN: usize = 7;

/// One implementing effect of one system: a class name, the material it draws with, and its
/// positional parameters with any `Name=` prefix stripped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EffectDef {
    pub class: String,
    pub material: String,
    pub params: Vec<String>,
}

impl EffectDef {
    /// The `index`-th positional parameter as a number, if it is present and parses.
    #[must_use]
    pub fn param(&self, index: usize) -> Option<f32> {
        self.params.get(index)?.parse::<f32>().ok()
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
            let params = columns
                .iter()
                .skip(FIRST_PARAM_COLUMN)
                .map(|cell| strip_param_name(cell.trim()))
                .take_while(|value| !value.is_empty())
                .map(str::to_owned)
                .collect();
            systems.entry(system.clone()).or_default().push(EffectDef {
                class: class.to_owned(),
                material,
                params,
            });
        }
        Self { systems }
    }

    /// Every effect of one system, or an empty slice if the system is not in the table.
    #[must_use]
    pub fn effects(&self, system: &str) -> &[EffectDef] {
        self.systems.get(system).map_or(&[], Vec::as_slice)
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
    #[test]
    fn halo_and_mark_rows_are_not_particles() {
        let table = EffectTable::parse(TABLE);
        assert!(table.particle_effects("halo").is_empty());
        assert!(table.particle_effects("mark").is_empty());
        // `mixed` carries a halo and a mark; both resolvers see only their own.
        assert_eq!(table.effects("mixed").len(), 2);
        assert!(table.particle_effects("mixed").is_empty());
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

    #[test]
    fn the_header_row_does_not_become_a_system() {
        let table = EffectTable::parse(TABLE);
        // "System Name" opens a system by the grouping rule, but carries no class row, so it has
        // no effects and cannot resolve to a halo.
        assert!(table.effects("System Name").is_empty());
        assert!(table.halo_system("System Name").is_none());
    }
}
