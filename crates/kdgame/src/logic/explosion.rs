//! Взрыв по площади: кого он достаёт и сколько его переживает расстояние.
//!
//! Взрыв оригинала живёт в `ParadiseExpMan`, конкретной реализации абстрактного интерфейса `ExplosionManager`. Его долго записывали «не найден», потому что vtable не попала в RTTI-скан: статический экземпляр на `0x6F154C`, указатель на vtable `0x682C44`, и класс называет только
//! complete-object locator перед этой таблицей (`0x682C40 -> 0x69C700 -> ".?AVParadiseExpMan@@"`). Глобал, через который игра диспетчеризует, — `dword_70BDF4`. Пять точек входа (`DamagerImp` слоты 1..5, тонкие обёртки, ставящие стратегию урона `DSBridge` и зовущие один слот `ParadiseExpMan`) сходятся в `sub_430BD0`:
//! это и есть взрыв: обходит сцену, решает, кто внутри, и отдаёт выживших машинерии эффектов и урона.
//!
//! | original                | this module                | what it answers                     |
//! |-------------------------|----------------------------|-------------------------------------|
//! | `0x430DE7..0x430E90`    | [`distance_to_box`]        | how far the blast point is from a body |
//! | `0x430E90`              | [`reaches`]                | is that body inside the blast at all   |
//! | `0x430E96..0x430EBA`    | [`falloff`]                | how much of the blast survives the gap |
//! | `0x430EBA..0x430EE3`    | [`breaks`]                 | does what is left beat the body's strength |
//! | `0x430BE8`              | [`MAX_CHAIN_DEPTH`]        | how deep blasts may set off blasts     |
//!
//! # Расстояние меряется до бокса, не до центра
//!
//! Каждый объект несёт выровненный по осям бокс в хвосте (`+0x91C..+0x924` нижний угол, `+0x928..+0x930` верхний). Оригинал берёт зазор по осям до бокса (ноль, пока точка взрыва между двумя углами по этой оси) и затем длину вектора зазора; взрыв внутри широкого объекта на расстоянии ноль от него, как бы ни был далёк центр.
//!
//! # Затухание — обратный КУБ
//!
//! ```text
//! factor = 1.0                     if distance <= 1.0
//! factor = 1.0 / (distance ** 3)   otherwise
//! ```
//!
//! `1.0` — одна константа, читаемая дважды с `0x68210C`: и порог, и числитель. Степень три, не два: `movaps xmm0, xmm1; mulss xmm0, xmm1; mulss xmm0, xmm1` по `0x430EA3`, затем `divss`. Урон гаснет очень быстро: на четырёх метрах остаётся одна шестьдесят четвёртая.
//! Обе проверены против ОРИГИНАЛА, а не против этого чтения: таблицы `oracle/gold/explosion_distance.tsv` и `explosion_falloff.tsv` — результат ИСПОЛНЕНИЯ этих диапазонов байтов из `kdgame.exe` (`tools/gen_gold_explosion.py`), и `tests/oracle_m6_math.rs` сверяет их с модулем бит в бит.
//!
//! # Тела — не объекты
//!
//! Декорации и живые принимают один взрыв через два разных затухания. `sub_430BD0` обходит сцену и решает, какие ОБЪЕКТЫ поддаются; живых достаёт `sub_401760`, цикл, зовущий слот 1 стратегии урона `DSBridge` на сущность, и он масштабирует три суммы урона [`body_falloff`]: плато в треть радиуса взрыва, затем обратный куб расстояния за плато.
//!
//! # Чего здесь намеренно нет
//!
//! За слотом 1 `DSBridge` урон вливается в обычный путь одного попадания (`sub_522470` -> `EntityDamager` -> броня и затухание дальности), который уже моделирует `logic::damage`. Проводка к живым телам ждёт рантайма; модуль отвечает только за геометрию и арифметику.

/// Записей урона у взрыва. Блок параметров оригинала держит ровно три пары `(kind, amount)` на `+0x1C`, `+0x24` и `+0x2C`.
pub const DAMAGE_ENTRIES: usize = 3;

/// Насколько глубоко взрыв может вызвать взрыв. `sub_430BD0` открывается приращением `dword_70C2E8` и, если счётчик стал ВЫШЕ трёх, откатывает приращение и возвращается, ничего не сделав: три взрыва могут идти одновременно, четвёртый молча отбрасывается (не откладывается и не ставится в очередь).
pub const MAX_CHAIN_DEPTH: u32 = 3;

/// Расстояние, на котором и ниже взрыв не слабеет, и числитель затухания: одна константа с `0x68210C` для обеих ролей.
pub const FALLOFF_UNIT: f32 = 1.0;

/// Виды урона, которые взрыв реально доставляет: `sub_430BD0` переписывает каждую запись, чей вид не из этих, в ноль до всего остального (`0x430C9A`: `if (kind != 1 && kind != 6 && kind != 5) kind = 0`), так что запись другого вида инертна: не разрушает и не передаётся дальше.
pub const DELIVERED_KINDS: [i32; 3] = [1, 5, 6];

/// Доставляет ли взрыв этот вид урона.
pub fn delivers_kind(kind: i32) -> bool {
    DELIVERED_KINDS.contains(&kind)
}

/// Расстояние от точки взрыва до выровненного по осям бокса, ноль внутри. Порядок умножения-сложения как у оригинала (`y`, затем `x`, затем `z`): оракул сверяет битовые шаблоны, а сложение f32 не ассоциативно.
pub fn distance_to_box(point: [f32; 3], low: [f32; 3], high: [f32; 3]) -> f32 {
    let gap = |p: f32, lo: f32, hi: f32| {
        if lo > p {
            lo - p
        } else if p > hi {
            p - hi
        } else {
            0.0
        }
    };
    let x = gap(point[0], low[0], high[0]);
    let y = gap(point[1], low[1], high[1]);
    let z = gap(point[2], low[2], high[2]);
    (y * y + x * x + z * z).sqrt()
}

/// Внутри ли взрыва тело на этом расстоянии: `comiss xmm1, [ebx+0x18]; ja` по `0x430E90`: строго дальше радиуса вне, ровно на радиусе внутри.
pub fn reaches(distance: f32, radius: f32) -> bool {
    distance <= radius
}

/// Сколько взрыва переживает зазор до разрушаемого ОБЪЕКТА. Тела берут [`body_falloff`], другая формула.
pub fn falloff(distance: f32) -> f32 {
    if distance <= FALLOFF_UNIT {
        FALLOFF_UNIT
    } else {
        FALLOFF_UNIT / (distance * distance * distance)
    }
}

/// Доля радиуса взрыва, внутри которой тело принимает взрыв без ослабления. Из `0x682108` — `0.3333333432674408`: f32, ближайший к трети, а не треть; используется множителем, и порт обязан нести ту же округлённую константу.
pub const BODY_PLATEAU_SHARE: f32 = 0.333_333_34;

/// Сколько взрыва переживает зазор до ТЕЛА. Другая формула, чем у объектов ([`falloff`]), дизассемблирована по `0x4018A6..0x4018E9` внутри `sub_401760`, цикла по сущностям, реально доставляющего урон взрыва живым:
///
/// ```text
/// plateau = radius * 0.33333334
/// factor  = 1.0                                  while distance < plateau
/// factor  = 1.0 / ((distance - plateau + 1) ** 3) from there on
/// ```
///
/// Два отличия от формулы объектов, оба важны: плоская зона — ТРЕТЬ РАДИУСА ВЗРЫВА, а не фиксированный метр, так что более широкий взрыв без ослабления дальше; а куб берётся от расстояния, ОТСЧИТАННОГО от края плато, плюс один, так что спад начинается мягко, а не обрывом:
/// тело в метре за плато сохраняет восьмую, тогда как объект в метре от взрыва сохраняет всё. Числитель — та же `1.0` с `0x68210C` (`movaps xmm1, xmm2` по `0x4018E2`, поэтому это единица, а не скобка).
pub fn body_falloff(distance: f32, radius: f32) -> f32 {
    let plateau = radius * BODY_PLATEAU_SHARE;
    if plateau > distance {
        FALLOFF_UNIT
    } else {
        let reach = distance - plateau + FALLOFF_UNIT;
        FALLOFF_UNIT / (reach * reach * reach)
    }
}

/// Побеждает ли остаток взрыва прочность тела: `comiss xmm3, xmm7; jb` по `0x430EC2`: тело поддаётся, только когда прочность СТРОГО ниже пережившего урона; равная держит. Оригинал переводит поле прочности (`object + 0x64`) из int через `cvtdq2ps`, поэтому здесь `i32`.
pub fn breaks(strength: i32, amount: f32, falloff: f32) -> bool {
    (strength as f32) < amount * falloff
}

/// Всё, что взрыву надо знать об одном теле, которое он может достать.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blast {
    /// Где взорвалось.
    pub point: [f32; 3],
    /// Дальше этого расстояния ничего не затрагивается.
    pub radius: f32,
    /// `(kind, amount)` в порядке оригинала.
    pub damage: [(i32, f32); DAMAGE_ENTRIES],
}

impl Blast {
    /// Взрыв, который делает одна поставляемая граната, когда срабатывает в `point`.
    ///
    /// # Радиус — колонка `range`
    ///
    /// `grenade.rs` записывал радиус взрыва как НЕРАЗРЕШЁННЫЙ («у `grenades.txt` нет колонки `damage_radius`»). Она есть под другим именем, и три независимых чтения согласны:
    ///
    /// * **загрузчик**: `sub_541E70` привязывает имена колонок таблицы гранат к индексным глобалам; `range` получает `dword_704184`. `sub_53FA70` затем (по `0x5400E1..0x54011F`) `mov eax, [0x704184]` -> `str()` -> `clear()` -> `lea eax, [ebx+0x80]` / `call [0x681844]`,
    ///   то есть `operator>>(float&)` в поле `+0x80`: `range` хранится FLOAT на `+128`;
    /// * **потребитель**: `sub_537850` — `fld dword ptr [ecx + 0x80]; ret`, и `sub_5BE9C0` (слот детонации `GrenadeThrowManager`) передаёт ровно его результат в `sub_5BE550` как `a4`, которая пишет его `movss dword ptr [esi + 0x18]` (`0x5BE585`); `+0x18` — слово, с которым сравнивает [`reaches`] (`comiss xmm1, [ebx+0x18]` по `0x430E90`);
    /// * **подсказка**: `sub_539BE0` — собственная подсказка гранаты, печатает `+128` под подписью `tp_dmg_radius`, «радиус урона» словарём самих разработчиков.
    ///
    /// Значения `4..7` (`4` ручная граната, `7` плазменная бомба): правильный порядок для взрыва и слишком мало для дальности броска (тело с прочностью `30` бросает на `30 / 3.3 = 9.09`, [`super::grenade::max_throw_distance`]).
    ///
    /// # Пары при входе МЕНЯЮТСЯ МЕСТАМИ, и это дело самого оригинала
    ///
    /// Запись предмета хранит каждую запись урона как `(amount, type)`: `+0x64`/`+0x68` базовая пара и `+0x6C`/`+0x70` дополнительная (`sub_53FA70`: `operator>>(int&)` в `+0x64`, затем код типа `sub_52FB70` в `+0x68`). `sub_5BE9C0` копирует обе пары как есть в блок параметров броска,
    /// так что блок на миг держит `(amount, type)`, а [`Blast::damage`] ждёт `(kind, amount)`. Меняет их местами `sub_521550`: `this[8] = (float)*((int *)a2 + 7)` (сумма, `int -> float`) и `this[7] = sub_523950(*((_DWORD *)a2 + 8))` (тип, тождественное отображение для `1..=6`, иначе ноль);
    /// конструктор берёт порядок предмета и даёт порядок взрыва: вся цепочка свёрнута. Третья пара `(0, 0.0)`: `sub_5BE9C0` обнуляет `v43[4]`/`v43[5]` до заполнения двух других, граната третий слот не использует; здесь он не выброшен, потому что [`DAMAGE_ENTRIES`] — ширина блока ОРИГИНАЛА, а `0` инертный вид ([`delivers_kind`]).
    /// [`super::items::DamageType::Unknown`] кода не имеет, и ячейка, которую парсер оригинала не узнаёт, попадает в `else` `sub_52FB70` и становится `0`: тот же инертный вид, поэтому запас здесь `0`, а не паника.
    #[must_use]
    pub fn from_grenade(grenade: &super::items::GrenadeInfo, point: [f32; 3]) -> Blast {
        let code = |damage_type: super::items::DamageType| damage_type.code().unwrap_or(0);
        Blast {
            point,
            radius: grenade.range as f32,
            damage: [
                (code(grenade.basic_damage_type), grenade.basic_damage as f32),
                (
                    code(grenade.additional_damage_type),
                    grenade.additional_damage as f32,
                ),
                (0, 0.0),
            ],
        }
    }

    /// Ломает ли этот взрыв тело с боксом `low..high` и прочностью `strength`. Повторяет весь гейт `sub_430BD0`: расстояние до бокса, тест радиуса, затухание и затем любая одна доставленная запись, побеждающая прочность.
    /// Оригинал гонит то же сравнение прочности дважды: по `0x430D95` без затухания и по `0x430EBA` с ним; первый проход чистый ранний выход и ответ изменить не может (затухание не больше `1.0`), не моделируется.
    /// Потребитель: `GameScene::smash_destructibles` прогоняет этот предикат по AABB каждой разрушаемой записи уровня в фазе 1 взрыва.
    pub fn breaks_body(&self, low: [f32; 3], high: [f32; 3], strength: i32) -> bool {
        let distance = distance_to_box(self.point, low, high);
        if !reaches(distance, self.radius) {
            return false;
        }
        let factor = falloff(distance);
        self.damage
            .iter()
            .any(|&(kind, amount)| delivers_kind(kind) && breaks(strength, amount, factor))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_inside_the_box_is_at_distance_zero() {
        let low = [-1.5, 2.0, 0.25];
        let high = [0.5, 6.0, 2.25];
        assert_eq!(distance_to_box([-0.5, 4.0, 1.0], low, high), 0.0);
        // И точка ровно на углу тоже.
        assert_eq!(distance_to_box(low, low, high), 0.0);
        assert_eq!(distance_to_box(high, low, high), 0.0);
    }

    #[test]
    fn distance_is_measured_to_the_nearest_face_not_to_the_centre() {
        let low = [0.0, 0.0, 0.0];
        let high = [10.0, 1.0, 1.0];
        // Центр в пяти по x, но бокс доходит до x = 10, так что точка при x = 13 в трёх, а не в восьми.
        assert_eq!(distance_to_box([13.0, 0.5, 0.5], low, high), 3.0);
        // Вклад дают только оси снаружи: x в 3 за гранью, y в 4, z внутри и ничего не добавляет.
        assert_eq!(distance_to_box([13.0, 5.0, 0.5], low, high), 5.0);
    }

    #[test]
    fn the_falloff_is_flat_up_to_one_and_an_inverse_cube_after() {
        assert_eq!(falloff(0.0), 1.0);
        assert_eq!(falloff(1.0), 1.0);
        assert_eq!(falloff(2.0), 0.125);
        assert_eq!(falloff(4.0), 0.015625);
        // Обратный КВАДРАТ дал бы здесь 0.25 и 0.0625; не даёт.
        assert_ne!(falloff(2.0), 0.25);
        assert_ne!(falloff(4.0), 0.0625);
    }

    #[test]
    fn both_sides_of_the_falloff_threshold() {
        let just_under = 1.0_f32 - f32::EPSILON;
        let just_over = 1.0_f32 + f32::EPSILON;
        assert_eq!(falloff(just_under), 1.0);
        assert_eq!(falloff(1.0), 1.0);
        assert!(falloff(just_over) < 1.0);
    }

    #[test]
    fn the_radius_includes_its_own_edge() {
        assert!(reaches(5.0, 5.0));
        assert!(reaches(4.999, 5.0));
        assert!(!reaches(5.001, 5.0));
    }

    #[test]
    fn equal_strength_holds_and_one_point_more_damage_breaks() {
        // Затухание 1.0 оставляет арифметику на самом сравнении.
        assert!(!breaks(70, 70.0, 1.0));
        assert!(breaks(70, 70.001, 1.0));
        assert!(!breaks(70, 69.999, 1.0));
    }

    #[test]
    fn only_kinds_one_five_and_six_are_delivered() {
        assert!(delivers_kind(1));
        assert!(delivers_kind(5));
        assert!(delivers_kind(6));
        for kind in [0, 2, 3, 4, 7, 8, -1] {
            assert!(!delivers_kind(kind), "kind {kind} must be inert");
        }
    }

    #[test]
    fn an_undelivered_kind_cannot_break_a_body_however_big_it_is() {
        let blast = Blast {
            point: [0.0, 0.0, 0.0],
            radius: 100.0,
            damage: [(2, 1.0e6), (0, 1.0e6), (7, 1.0e6)],
        };
        assert!(!blast.breaks_body([0.0; 3], [1.0; 3], 1));
    }

    #[test]
    fn distance_kills_the_blast_long_before_the_radius_does() {
        let blast = Blast {
            point: [0.0, 0.0, 0.0],
            radius: 20.0,
            damage: [(1, 100.0), (0, 0.0), (0, 0.0)],
        };
        let body = |x: f32| ([x, 0.0, 0.0], [x, 0.0, 0.0]);
        // Расстояние 4 оставляет 100/64 = 1.5625: побеждает прочность 1, но не 2.
        let (low, high) = body(4.0);
        assert!(blast.breaks_body(low, high, 1));
        assert!(!blast.breaks_body(low, high, 2));
        // На 10, ещё глубоко внутри радиуса, остаётся лишь 0.1 от сотни: уже не побеждает и прочность 1.
        let (low, high) = body(10.0);
        assert!(!blast.breaks_body(low, high, 1));
    }

    #[test]
    fn the_chain_depth_is_three() {
        assert_eq!(MAX_CHAIN_DEPTH, 3);
    }

    #[test]
    fn a_body_keeps_the_whole_blast_inside_a_third_of_the_radius() {
        // Радиус 9 ставит плато в 3.
        assert_eq!(body_falloff(0.0, 9.0), 1.0);
        assert_eq!(body_falloff(2.999, 9.0), 1.0);
        // На самом краю плато берёт ветка спада, и её первое значение всё ещё ровно 1.0: ветки сходятся без ступеньки.
        assert_eq!(body_falloff(3.0, 9.0), 1.0);
        assert!(body_falloff(3.001, 9.0) < 1.0);
    }

    #[test]
    fn a_body_decays_from_the_plateau_edge_not_from_the_blast() {
        // Радиус 9, плато 3: метр за плато оставляет 1/2^3.
        assert_eq!(body_falloff(4.0, 9.0), 0.125);
        // То же абсолютное расстояние, более широкий взрыв: радиус 12 ставит плато в 4, и тело нетронуто там, где узкий взрыв уже срезал до восьмой.
        assert_eq!(body_falloff(4.0, 12.0), 1.0);
    }

    #[test]
    fn bodies_and_objects_do_not_share_a_falloff() {
        // В двух метрах от взрыва радиуса 9: объект сохраняет восьмую, тело всё.
        assert_eq!(falloff(2.0), 0.125);
        assert_eq!(body_falloff(2.0, 9.0), 1.0);
        assert_ne!(falloff(2.0), body_falloff(2.0, 9.0));
        // А вдали тело сохраняет БОЛЬШЕ, потому что его куб считается от плато.
        assert!(body_falloff(10.0, 9.0) > falloff(10.0));
    }

    /// Собственная строка `handy_grenade` из `grenades.txt`, выписанная и превращённая во взрыв. Значения поставляемые (`iconv -f cp1251 Scripts/Logic/grenades.txt`: `range 4`, `basic_dmg 30 strike`, `additional_dmg 0 none`), выписаны, а не загружены, чтобы юнит-тесту не нужен каталог игры; настоящую таблицу проверяет корпусной гейт.
    #[test]
    fn a_shipped_grenade_becomes_its_range_and_its_two_damage_entries() {
        let grenade = super::super::items::GrenadeInfo {
            common: super::super::items::ItemCommon {
                sys_name: "handy_grenade".to_owned(),
                name: String::new(),
                basic_cost: 260,
                item_model: String::new(),
                item_shader: String::new(),
                item_width: 2,
                item_height: 3,
                description: String::new(),
            },
            weight: 0.6,
            min_rank: 0,
            strength: 20,
            wisdom: 10,
            mp_to_activate: 15,
            range: 4,
            basic_damage: 30,
            additional_damage: 0,
            basic_damage_type: super::super::items::DamageType::Strike,
            additional_damage_type: super::super::items::DamageType::None,
            hold_model: String::new(),
            trace_effect: String::new(),
            hit_effect: String::new(),
        };
        let blast = Blast::from_grenade(&grenade, [1.0, 2.0, 3.0]);
        assert_eq!(blast.point, [1.0, 2.0, 3.0]);
        // `range`, а НЕ `mp_to_activate` (15) или `strength` (20): три целые колонки, которые мог бы взять неверным чтением, на этой строке намеренно разные числа.
        assert_eq!(blast.radius, 4.0);
        assert_ne!(blast.radius, 15.0);
        assert_ne!(blast.radius, 20.0);
        // СНАЧАЛА вид, потом сумма: `sub_521550` меняет порядок `(amount, type)` предмета.
        assert_eq!(blast.damage[0], (1, 30.0));
        assert_ne!(
            blast.damage[0],
            (30, 1.0),
            "the pair must be (kind, amount), not the item record's (amount, type)"
        );
        assert_eq!(blast.damage[1], (0, 0.0));
        // Третий слот всегда инертен: `sub_5BE9C0` обнуляет его до заполнения двух других.
        assert_eq!(blast.damage[2], (0, 0.0));
    }

    /// Граната, чья дополнительная запись — настоящий доставляемый вид, сохраняет обе; а вид, которого парсер не знает, падает в инертный `0`, а не в сентинел.
    #[test]
    fn both_entries_survive_and_an_unknown_flavour_is_inert() {
        let mut grenade = super::super::items::GrenadeInfo {
            common: super::super::items::ItemCommon {
                sys_name: "army_grenade".to_owned(),
                name: String::new(),
                basic_cost: 700,
                item_model: String::new(),
                item_shader: String::new(),
                item_width: 2,
                item_height: 3,
                description: String::new(),
            },
            weight: 2.0,
            min_rank: 0,
            strength: 30,
            wisdom: 0,
            mp_to_activate: 33,
            range: 5,
            basic_damage: 90,
            additional_damage: 5,
            basic_damage_type: super::super::items::DamageType::Strike,
            additional_damage_type: super::super::items::DamageType::Flame,
            hold_model: String::new(),
            trace_effect: String::new(),
            hit_effect: String::new(),
        };
        let blast = Blast::from_grenade(&grenade, [0.0; 3]);
        assert_eq!(blast.radius, 5.0);
        assert_eq!(blast.damage[0], (1, 90.0));
        assert_eq!(blast.damage[1], (6, 5.0));
        assert!(delivers_kind(blast.damage[0].0));
        assert!(delivers_kind(blast.damage[1].0));

        grenade.additional_damage_type = super::super::items::DamageType::Unknown;
        let blast = Blast::from_grenade(&grenade, [0.0; 3]);
        assert_eq!(blast.damage[1], (0, 5.0));
        assert!(!delivers_kind(blast.damage[1].0));
    }

    #[test]
    fn the_plateau_constant_is_the_rounded_third_the_original_carries() {
        // Точное слово, на которое оригинал умножает, из `0x682108`.
        assert_eq!(BODY_PLATEAU_SHARE.to_bits(), 0x3eaa_aaab);
        // f32 не вмещает треть, и это слово округлено ВВЕРХ: плато чуть ШИРЕ трети радиуса; поэтому порт несёт константу, а не делит с большей точностью (`1.0 / 3.0` в f64 поставило бы край плато чуть ближе).
        assert!(f64::from(BODY_PLATEAU_SHARE) > 1.0 / 3.0);
    }
}
