//! `Scripts/Effects/3DEffects.txt` — разделённая табуляцией таблица, отображающая имя системы эффекта в классы, материалы и параметры (recon `HALO-EFFECTS.md`).
//!
//! Параметры ПОЗИЦИОННЫЕ: префиксы `Name=` в шипнутом файле — документация (строки имён параметров нет нигде в `kdgame.exe`, конструкторы читают блок параметров по фиксированным смещениям в порядке колонок); парсер хранит значения в порядке источника и выдаёт по индексу, текст `Name=` использует лишь для срезания.
//!
//! Порт строит из таблицы системы ореолов ([`HaloSystem`]) и частиц ([`EffectTable::particle_effects`]); остальные — взрывы, оружейные VFX и инертные остатки редактора `light(...)` (recon `0x41E660`) — разбираются и считаются, чтобы их отсутствие было отчётом, а не молчаливой невидимостью, но ничего из них не строится.

use std::collections::{BTreeMap, BTreeSet};

use super::halo::HaloResponse;
use super::particles::ParticleSystem;

/// Индексы колонок шипнутой таблицы — названы здесь, чтобы раскладка была записана один раз: имя системы, описание (CP1251, не используется), число эффектов (не используется: авторитетна группировка строк), класс, материал, звуковой файл, флаг sound-movie (не используется), затем параметры с [`FIRST_PARAM_COLUMN`].
const SYSTEM_COLUMN: usize = 0;
const CLASS_COLUMN: usize = 3;
const MATERIAL_COLUMN: usize = 4;
const SOUND_COLUMN: usize = 5;
const SOUND_MOVES_COLUMN: usize = 6;
const FIRST_PARAM_COLUMN: usize = 7;

/// Один реализующий эффект одной системы: имя класса, материал рисования и позиционные параметры со срезанным префиксом `Name=`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EffectDef {
    pub class: String,
    pub material: String,
    /// Колонка `Sound File`: имя для [`crate::logic::sound::variant_path`], а не путь с расширением (`crush/wood_crash_01`). Пуста на большинстве строк, и пустая решающа: конструктор эффекта (например `sub_4D2A50`) сравнивает строку с пустой и строит `EmptySound`, вообще не трогая `ISound`.
    pub sound: String,
    /// Колонка `SndMov`, как её читают конструкторы эффектов: байт `+24` дескриптора эффекта. Ненулевой строит `ActiveSound` (`sub_4FA660`, группа `looping`, перепозиционируется вслед за эффектом); нулевой — `FixedSound` (`sub_4FA810`, группа `amb_onetime`, один раз в точке создания).
    pub sound_moves: bool,
    pub params: Vec<String>,
    /// Имена параметров параллельно [`Self::params`]: префикс `Key=` каждой ячейки, пустая строка у флага без `=` (`constmark`). Позиционное чтение ([`Self::param`]) не тронуто; именованное — [`Self::param_named`].
    ///
    /// Это не отказ от «параметры позиционны» (шапка модуля): конструкторы оригинала читают блок по СМЕЩЕНИЯМ, и парсер обязан держать порядок. Имена нужны читателю данных: `wood_destruct` (`GlassDestruct`) несёт восемь именованных чисел, и разбор позиционными индексами дублировал бы их список с {ДАН}-комментарием. В шипнутой таблице имена уникальны внутри строки, «найти по имени» однозначно.
    pub param_keys: Vec<String>,
}

impl EffectDef {
    /// `index`-й позиционный параметр числом, если он есть и разбирается.
    #[must_use]
    pub fn param(&self, index: usize) -> Option<f32> {
        self.params.get(index)?.parse::<f32>().ok()
    }

    /// Значения именованного параметра — ячейка `Key=v[,v2,v3]`, разбитая по запятым (`Accel=0, 0, -8` → `[0.0, 0.0, -8.0]`; пробелы после запятой шипнутая таблица ставит). `None` — параметра с таким именем в строке нет или значения не числа; одиночное число вернётся списком из одного.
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

/// Разобранная таблица: имя системы → её эффекты, внутри системы в порядке файла.
#[derive(Clone, Debug, Default)]
pub struct EffectTable {
    systems: BTreeMap<String, Vec<EffectDef>>,
}

impl EffectTable {
    /// Разбирает таблицу. Не падает: битая или усечённая строка пропускается, как крейт обходится с шипнутыми данными, которые не может использовать (оригинал поставляет ровно один такой файл, порт не должен отказываться стартовать из-за случайной строки).
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let mut systems: BTreeMap<String, Vec<EffectDef>> = BTreeMap::new();
        let mut current: Option<String> = None;
        for line in text.lines() {
            if line.trim().is_empty() {
                continue;
            }
            let columns: Vec<&str> = line.split('\t').collect();
            // Непустая первая колонка открывает систему и ничего больше не несёт; каждая следующая строка с пустой первой колонкой реализует открытую выше систему. Замер по шипнутому файлу: из 756 непустых строк ровно одна несёт и имя системы, и класс — человекочитаемый заголовок (`System Name` / `Effect names`); принять открывающую строку за эффект сделало бы из заголовка фантомную систему.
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
                // Открывающая систему строка сама класса не несёт; только её дети.
                continue;
            }
            let material = columns
                .get(MATERIAL_COLUMN)
                .map_or("", |cell| cell.trim())
                .to_owned();
            // Значения и имена снимаются одним проходом, чтобы оба списка были параллельны и обрывались на ТОЙ ЖЕ ячейке (первая пустая).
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
            // Любая непустая ячейка, не `0`: оригинал проверяет байт на ноль, а шипнутый файл пишет только `0`, `1` или ничего.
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

    /// Все эффекты одной системы или пустой срез, если системы в таблице нет.
    #[must_use]
    pub fn effects(&self, system: &str) -> &[EffectDef] {
        self.systems.get(system).map_or(&[], Vec::as_slice)
    }

    /// Объявлена ли система ВООБЩЕ (парсер регистрирует и открывающую строку без имён слоёв — `hit_medikit` с Number=2 при пустой колонке Effect names): отличает «система есть, слои фиксированные» от «системы нет».
    #[must_use]
    pub fn has_system(&self, system: &str) -> bool {
        self.systems.contains_key(system)
    }

    /// Пара `(group, variant)`, которую названная система эффекта играет при создании, или `None`, если ни одна строка системы не называет звук. Система — несколько строк, у каждой своя ячейка звука; оригинал строит звуковой объект на строку (`sub_4D2A50` и 28 его собратьев каждый сам выбирает `EmptySound`/`FixedSound`/`ActiveSound`), порт играет первую, называющую звук. Замер по шипнутой таблице: ни одна система не называет звук более чем на одной строке, «первая» и «единственная» совпадают.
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

    /// Сколько систем определяет таблица, ореольных или нет.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn system_count(&self) -> usize {
        self.systems.len()
    }

    /// Разрешает имя системы в ореол или `None`, когда системы нет или её реализует то, что порт не рисует. Система с несколькими эффектами даёт первый ореольный: у шипнутых ореольных систем эффект один, и смешение ореола с частицами в одной системе в корпусе не встречается.
    #[must_use]
    pub fn halo_system(&self, system: &str) -> Option<HaloSystem> {
        self.effects(system).iter().find_map(HaloSystem::from_def)
    }

    /// Все строки эффектов `system`, которые порт моделирует как систему частиц, в порядке файла. В отличие от [`Self::halo_system`] возвращает ВСЕ подходящие, а не первую: оригинал запускает каждый эффект системы вместе (имя — один авторский эффект, реализованный одним или несколькими классами), и шипнутые `explosion*` действительно несут несколько строк. Пять систем, которые ставят карты — `small_flame`, `firefly`, `vapour_1`, `vapour_2`, `heavy_smoke_1` — несут по одной, поэтому сегодня выходит ноль или один; взятие всех не даёт многострочной системе нарисоваться наполовину.
    ///
    /// Вызывающий всё равно строит каждое определение ([`super::particles::ParticleSystem::from_def`]): система осмысленна лишь в размещении — origin, общая плотность качества эффектов и зерно приходят от уровня, а не из таблицы.
    #[must_use]
    pub fn particle_effects(&self, system: &str) -> Vec<&EffectDef> {
        self.effects(system)
            .iter()
            .filter(|def| ParticleSystem::implements_class(&def.class))
            .collect()
    }

    /// Каждый различный материал, названный строкой, которую порт моделирует как систему частиц, по ВСЕЙ таблице в порядке первого появления. Событийный эффект называет систему в момент попадания или взрыва, а не при загрузке карты, поэтому материалы под него разрешаются наперёд по всей таблице ([`crate::level::gpu::PreparedLevel::event_particle_materials`]); в шипнутом файле это ровно 7 имён на 25 систем (`fire`, `smoke`, `black_smoke`, `heavy_smoke`, `vapour`, `fountain`, `fire_fly`) — короткий список, а не расточительство.
    #[must_use]
    pub fn particle_materials(&self) -> Vec<&str> {
        let mut seen = BTreeSet::new();
        let mut order = Vec::new();
        for def in self.systems.values().flatten() {
            if !ParticleSystem::implements_class(&def.class) || def.material.is_empty() {
                continue;
            }
            // У моделей-трассеров ячейка материала — СКЕЛЕТ модели (`missile.skel`, ctor `sub_4DD260` грузит его из `Animations/anims/items/`), не материал шейдера: модель рисует проход скинов, спрайтового материала у слоя нет.
            if matches!(
                def.class.as_str(),
                "TracerLineModel" | "TracerParabolaModel"
            ) {
                continue;
            }
            // У много-кадровых декалей `MarkEffect` ячейка материала — СПИСОК кадров через запятую ({ДАН} `blackmark,blackmark1,...`). Кадр выбирает жребий при спавне ([`MarkSystem::frame_material`]), поэтому наперёд разрешаются ВСЕ кадры списка: иначе выпавший не-первый кадр остался бы без пайплайна и не нарисовался.
            let frames: Vec<&str> = if def.class == "MarkEffect" {
                super::particles::MarkSystem::frames(&def.material)
            } else if def.class == "LineDLightEffect" {
                // Материал динамического света — ЗАШИТАЯ строка `"dynlight"` слота 10 оригинала (`sub_4EB390`), НЕ колонка слоя (у 27 из 28 шипнутых строк пуста): разрешается по классу, а не по данным ячейки.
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

/// Система ореола, разрешённая из таблицы: как реагирует на расстояние и каким материалом рисуется её спрайт.
#[derive(Clone, Debug, PartialEq)]
pub struct HaloSystem {
    pub response: HaloResponse,
    pub material: String,
}

impl HaloSystem {
    /// Строит ореол из определения эффекта или `None`, если класс не ореольный или параметры не все. `BlinkingHaloEffect` намеренно отсутствует: он есть в бинаре и таблице, но ни одна шипнутая карта его не ставит — моделировать его синусоидальную пульсацию значило бы непроверяемую выдумку; уровень, который поставил бы такой, сообщил бы нерешённую систему, а не молча нарисовал ровный ореол.
    #[must_use]
    pub fn from_def(def: &EffectDef) -> Option<Self> {
        let response = match def.class.as_str() {
            // Порядок колонок (`sub_4E7F90`): SmallSize, LargeSize, NearDist, FarDist, NearColorFactor, FarColorFactor.
            "HaloEffect" => HaloResponse::Distance {
                small_size: def.param(0)?,
                large_size: def.param(1)?,
                near_dist: def.param(2)?,
                far_dist: def.param(3)?,
                near_color_factor: def.param(4)?,
                far_color_factor: def.param(5)?,
            },
            // `sub_4E81D0` читает один параметр и держит размер и цвет постоянными.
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

/// Срезает префикс `Name=` с ячейки параметра, оставляя значение. Ячейки без `=` — флаги (`constmark`, `splash`, `dmark` у эффектов меток), хранятся целиком: оригинал присваивает по позиции, и флаг всё равно занимает свой слот.
fn strip_param_name(cell: &str) -> &str {
    match cell.split_once('=') {
        Some((_, value)) => value.trim(),
        None => cell,
    }
}

/// Имя `Key=`-префикса ячейки параметра; пустая строка у флага без `=`.
fn param_name(cell: &str) -> &str {
    match cell.split_once('=') {
        Some((name, _)) => name.trim(),
        None => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Строки дословно из шипнутой `3DEffects.txt`, с табуляциями, колонка описания CP1251 заменена ASCII-заглушкой (порт её не читает).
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

    /// Пара `Sound File`/`SndMov` дословно из шипнутых систем `model_destruct` и `glass_destruct` (обе называют звук, у обеих `SndMov` сброшен) плюс синтетическая строка с выставленным флагом: шипнутая таблица их не сочетает.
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
        // `SndMov` сброшен → FixedSound → `amb_onetime`, один выстрел там, где создан.
        assert_eq!(
            table.system_sound("glass_destruct"),
            Some(("amb_onetime", "sounds/crush/glass_crash_04.wav".to_owned()))
        );
        // `SndMov` выставлен → ActiveSound → `looping`; две группы не должны схлопнуться в одну.
        assert_eq!(
            table.system_sound("engine"),
            Some(("looping", "sounds/technics/Engine_01.wav".to_owned()))
        );
        assert_ne!(
            table.system_sound("engine").map(|(group, _)| group),
            table.system_sound("glass_destruct").map(|(group, _)| group)
        );
        // Многострочная система берёт строку, называющую звук, а не строку 0.
        assert_eq!(
            table.system_sound("model_destruct"),
            Some(("amb_onetime", "sounds/crush/wood_crash_01.wav".to_owned()))
        );
        assert!(table.effects("model_destruct")[0].sound.is_empty());
        // Пустая ячейка решающа: конструктор строит `EmptySound` и не зовёт `ISound`.
        assert_eq!(table.system_sound("silent"), None);
        assert_eq!(table.system_sound("no such system"), None);
        // Путь — простой построитель: `Engine_01` сохраняет заглавную, в отличие от `variant_path`.
        assert_ne!(
            table.system_sound("engine").map(|(_, path)| path),
            Some("sounds/technics/engine_01.wav".to_owned())
        );
    }

    /// ШИПНУТАЯ таблица, не фикстура: системы, которые называют пуля и граната, обязаны разрешаться в звуковые файлы, действительно лежащие на диске. Тест ловит сдвиг на единицу в [`SOUND_COLUMN`]: соседние колонки — имя материала и `0`, ни одно из них не бывает `.wav` под `kdr_sounds`.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn the_shipped_table_gives_a_real_file_for_the_hit_and_explosion_systems() {
        let base = crate::test_support::paths::game_dir();
        let Some(bytes) =
            crate::data::Assets::new(base.clone()).read_bytes("scripts/effects/3deffects.txt")
        else {
            return;
        };
        let table = EffectTable::parse(&String::from_utf8_lossy(&bytes));
        let assets = crate::data::Assets::new(base);
        // `hit_effect` у `standart_shell` (что стартовое оружие играет при попадании), одна система взрыва гранаты и две системы разрушения: `wood_destruct` — система хруста стекла, через которую идёт РАЗБИТЫЙ стеклянный объект (строки `glass_destruct` в бинаре нет), `model_destruct` — хруст дерева ветки model_destruct.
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
            assert!(
                assets.read_bytes(&variant).is_some(),
                "{variant} missing from the VFS"
            );
        }
        // `spc_shield` — единственное шипнутое семейство с выставленным `SndMov`: зацикленный звук следует за эффектом; при неверно прочитанной колонке флага вышел бы `amb_onetime`.
        assert_eq!(
            table.system_sound("spc_shield"),
            Some(("looping", "sounds/effects/shield.wav".to_owned()))
        );
        // И система с пустой ячейкой остаётся беззвучной.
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
        // `halo` и `halo_middle` — оба HaloEffect с одним материалом, отличаются только числами: ровно тот случай, который схлопнул бы парсер, ключевавший по классу, а не по системе.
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
        // Есть в таблице...
        assert_eq!(table.effects("firefly").len(), 1);
        assert_eq!(table.effects("firefly")[0].class, "FlyEffect");
        // ...но не то, что порт рисует.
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

    /// Система — один авторский эффект, реализованный одной или несколькими строками классов. Ни одна шипнутая система частиц сегодня не несёт больше одной строки, но многострочная обязана вернуться целиком, а не наполовину нарисованной — этим `particle_effects` отличается от `halo_system`.
    #[test]
    fn a_multi_row_system_yields_every_particle_row_it_carries() {
        let table = EffectTable::parse(TABLE);
        let both = table.particle_effects("two_part");
        assert_eq!(both.len(), 2);
        assert_eq!(both[0].class, "FireEffect");
        assert_eq!(both[1].class, "HeavySmokeEffect");
        assert_eq!(both[1].material, "smoke");
    }

    /// Два разрешителя — независимые фильтры над одними строками: строка ореола не строка частицы, а нечастичная строка в системе не подавляет остальные. `mark` — декали `MarkEffect` — теперь ПАРТИКЛЬ-строка (шаг 3); ореола нет.
    #[test]
    fn halo_and_mark_rows_are_not_particles() {
        let table = EffectTable::parse(TABLE);
        assert!(table.particle_effects("halo").is_empty());
        assert_eq!(
            table.particle_effects("mark").len(),
            1,
            "MarkEffect рисуется"
        );
        // `mixed` несёт ореол и метку; каждый разрешитель видит только свою.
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
        // Флаг — не число, и запрос его числом говорит об этом, а не подставляет ноль.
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

    /// Именованное чтение — та же строка, что позиционное (`mark` несёт и именованный `Radius=1.0`, и флаг `constmark` без `=`); значение с запятыми читается списком, промах по имени — `None`, а не ноль.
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

    /// ШИПНУТАЯ таблица: восемь именованных чисел слоя `GlassDestruct` системы `wood_destruct` (параметры осколков стекла) и три слоя `ModelDestructEffect` системы `model_destruct` (параметры обломков) читаются по именам. Это тест данных, а не парсера: порвётся таблица — порт узнает здесь.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn the_shipped_destruct_layers_read_their_named_parameters() {
        let base = crate::test_support::paths::game_dir();
        let Some(bytes) =
            crate::data::Assets::new(base.clone()).read_bytes("scripts/effects/3deffects.txt")
        else {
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
        // "System Name" открывает систему по правилу группировки, но строки класса не несёт: эффектов нет, в ореол не разрешается.
        assert!(table.effects("System Name").is_empty());
        assert!(table.halo_system("System Name").is_none());
    }
}
