//! ОДИН выстрел целиком: от «может ли тело стрелять вообще» до «пул HP цели после».
//!
//! Каждый шаг арифметики уже есть и здесь НЕ переписан; модуль — ПОРЯДОК, в котором они идут, и развилки между ними:
//!
//! ```text
//! shot::mp_cost        -- what does this mode cost? (answers for ANY weapon;
//!                         burst AVAILABILITY is the button's own gate, shot::burst_available)
//! shot::line_of_fire   -- what stands in the way? (KDR-113: geometry no longer refuses the pull)
//! accuracy::shot_accuracy -- what are the odds, after the cone gate?
//! rng::Lehmer          -- the draw
//! damage::shot_slots + apply_block -- what the hit is worth, three slots of it
//! health::Health::apply_delta -- where it lands
//! ```
//!
//! Намеренно без `level::scene`: входы — небольшие структуры, так что весь путь проверяется без уровня, GPU и идущей игры (та же дисциплина, что у [`super::pick`] с [`super::pick::BodyCandidate`]).
//! Модуль ничего не решает про то, КТО стреляет в КОГО: выбор цели принадлежит ИИ и курсору игрока, а это резолвер, который зовут оба.

use super::accuracy::{self, FireMode, ShotInputs};
use super::damage::{self, BlockOutcome, HitReaction, HitZone, Resistances};
use super::health::Health;
use super::hit_zone;
use super::items::{AmmoInfo, ArmorInfo, WeaponInfo};
use super::pick::BodyCandidate;
use super::rng::Lehmer;
use super::shot::{self, LineOfFire};
use super::unit_inv::UnitInv;
use super::world_trace::WorldTrace;
use glam::Vec3;

/// Кто стреляет: всё, что формула читает у стрелка.
pub struct Shooter<'a> {
    pub muzzle: Vec3,
    pub weapon: &'a WeaponInfo,
    /// Патрон, заряженный в оружие. По смыслу не опционален: базовый слот урона берёт ТИП отсюда, и выстрел без патрона не наносит базового урона ([`damage::shot_slots`]).
    pub ammo: Option<&'a AmmoInfo>,
    /// Колонка `accuracy` строки `people.txt` стрелка.
    pub unit_accuracy: f32,
    pub sitting: bool,
    /// Живые очки хода. Модуль их НЕ списывает, а проверяет; списывает вызывающий через `ShotResolved::mp_spent`.
    pub current_mp: i32,
}

/// В кого стреляют.
pub struct Target<'a> {
    pub aim: Vec3,
    pub armor: Option<&'a ArmorInfo>,
    pub from_rear: bool,
    pub resistances: Resistances,
    /// Копия по значению; изменённый пул возвращается в `ShotResolved::health_after`.
    pub health: Health,
}

/// Почему выстрела не было. НИ одна ветка не тратит очки хода и не трогает ГПСЧ.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ShotRejected {
    NotEnoughMovePoints {
        needed: i32,
        have: i32,
    },
    /// Линия огня закрыта; исход трассы приложен как есть.
    Blocked(LineOfFire),
}

/// Что случилось. Промах тоже результат, не ошибка: на него потрачены очки хода.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShotResolved {
    pub mp_spent: i32,
    pub distance: f32,
    /// Результат `accuracy::shot_accuracy` в целых процентах.
    pub accuracy_percent: i32,
    /// Бросок ГПСЧ, с которым сравнена вероятность, или `None`, когда выстрел был верным и оригинал не бросал вовсе ([`hits`]).
    pub roll: Option<f32>,
    pub hit: bool,
    /// Куда попал выстрел: [`super::hit_zone::roll_zone`] на попадании, `None` на промахе (оригинал доходит до броска зоны, только когда попадание установлено).
    pub zone: Option<HitZone>,
    /// Чего стоило попадание, все три слота урона; `None` на промахе.
    pub damage: Option<BlockOutcome>,
    /// Пул HP цели после выстрела; на промахе равен входному.
    pub health_after: Health,
    /// `None` на промахе или если цель погибла.
    pub reaction: Option<HitReaction>,
    pub died: bool,
}

/// `sub_52E700`: целый процент формулы точности превращается в вероятность, с которой сравнивается решение о выстреле: `percent * 0.01f`, один `cvtdq2ps` и один `mulss` на константу одинарной точности `[0x6822EC]` = `0x3C23D70A`
/// (разведка `0x5BDF90`, доказано дизассемблером). `100` даёт ровно `1.0f`, и только поэтому достижимо короткое замыкание в [`hits`].
#[must_use]
pub fn hit_probability(accuracy_percent: i32) -> f32 {
    accuracy_percent as f32 * 0.01_f32
}

/// Слот затухания точности для выстрела БЕЗ патрона. Оригинал в этот случай не попадает (`sub_528330` отказывает пустому магазину до формулы), нейтральное значение лишь сохраняет формулу осмысленной; значение из данных — [`accuracy_falloff`].
pub const NO_AMMO_ACCURACY_FALLOFF: f32 = 1.0;

/// Слот затухания точности формулы выстрела из ПАТРОНА: цепочка `sub_527930` `sub_537B50(sub_5164E0(sub_538050(weapon)))`: `sub_538050` — заряженный магазин, `sub_5164E0` его запись, `sub_537B50` читает `info+0x7C`, которое загрузчик `ammunition.txt`
/// (`sub_53DE10`, `0x53E195 lea eax,[esi+0x7c]`) заполняет из колонки `falloff_level`. Патроны данных 1..7 (миномётные 18), значение масштабирует весь штраф дальности.
#[must_use]
pub fn accuracy_falloff(ammo: Option<&AmmoInfo>) -> f32 {
    ammo.map_or(NO_AMMO_ACCURACY_FALLOFF, |ammo| ammo.falloff_level as f32)
}

/// Коэффициент затухания урона формулы выстрела: у оригинала это код ТИПА дополнительного урона патрона, едущий как float: пара `sub_537780(info) = info+0x6C` — `(ammo.additional_damage, ammo.additional_type)` (загрузчик `sub_53DE10`: `0x53E0C8 lea eax,[esi+0x6c]`, тип через `sub_52FB70` на `+0x70`),
/// `sub_5BA9C0` паркует его в manager+52, запись пули и дескриптор `sub_521550` несут без изменений, `sub_584980` копирует в damager, `sub_584750` умножает на него дистанцию (`sub_527130`: `amount − dist·coef/10`). У патрона `none` дальностного затухания НЕТ, у `flame` (6) 0.6 очка на единицу.
#[must_use]
pub fn damage_falloff(ammo: Option<&AmmoInfo>) -> f32 {
    ammo.map_or(0.0, |ammo| {
        ammo.additional_damage_type.code().unwrap_or(0) as f32
    })
}

/// Угол конуса, по которому гейт точности оценивает выстрел: собственная колонка оружия `max_scatter`: `sub_527930` читает его из `WeaponInfo+0x98` (`0x527985 movss xmm0,[eax+0x98]`, затем `×π/180` и `tanf`), загрузчик (`sub_5401D0`) заполняет `+0x98` из `max_scatter` (по умолчанию `10.0f`). В данных 5..20 градусов.
#[must_use]
pub fn cone_angle_degrees(weapon: &WeaponInfo) -> f32 {
    weapon.max_scatter as f32
}

/// Попадает ли выстрел. Бросок делает сама, потому что **наличие броска вообще — часть восстановленного поведения**.
///
/// Восстановлено из `sub_5BDF90` по `0x5BDFFD..0x5BE028` (разведка `0x5BDF90`, уровень дизассемблера):
///
/// ```text
/// movss   xmm0, [esi+0x58]     ; p = percent * 0.01f
/// ucomiss xmm0, 1.0f
/// jnp     hit                  ; p == 1.0f -> HIT, and the PRNG is NOT touched
/// call    sub_510BE0           ; roll, the FLOAT generator, range [0, 1] closed
/// comiss  xmm0, roll
/// jb      miss                 ; p <  roll -> MISS
/// hit:                         ; p >= roll -> HIT
/// ```
///
/// Три вещи, в которых прежнее допущение порта было неверным (доказано): бросок — FLOAT на `[0, 1]` (оба конца включены, [`Lehmer::next_f32`]), не целое на `0..100`; сравнение `p >= roll`, НЕ строгое, вероятность левый операнд;
/// на `100` оригинал замыкает накоротко БЕЗ броска, а порт, бросающий безусловно, рассинхронизирует весь поток ГПСЧ с этого выстрела (возврат `Option` — `None` ровно для этого замыкания).
/// Отрицательный процент из [`accuracy::shot_accuracy`] не придёт (зажим `[0, 100]`, проверено эмуляторным оракулом), а если придёт, просто не попадёт. ПОПАВШИЙ выстрел тратит ВТОРОЙ бросок на зону (`sub_584AF0`), его делает [`resolve_shot`]: форма «два броска на попадание / один на промах» воспроизведена целиком.
/// Вынесена из [`resolve_shot`], чтобы решение проверялось на точных границах без вождения формулы к выбранному значению (конусный гейт делает это невозможным как раз для интересных концов).
pub fn hits(accuracy_percent: i32, rng: &mut Lehmer) -> (bool, Option<f32>) {
    let probability = hit_probability(accuracy_percent);
    if probability == 1.0 {
        // `ucomiss`/`jnp`: на верном попадании оригинал генератор не трогает.
        return (true, None);
    }
    let roll = rng.next_f32();
    (lands(probability, roll), Some(roll))
}

/// Само сравнение, `comiss`/`jb`: выстрел попадает, если вероятность не СТРОГО ниже броска. Вынесено, чтобы границу проверять на точных значениях ([`hits`] бросает сам).
#[must_use]
pub fn lands(probability: f32, roll: f32) -> bool {
    probability >= roll
}

/// Что сделала ОДНА пуля нажатия. Факты нажатия (`mp_spent`, `distance`, `accuracy_percent`) здесь не повторяются, они на [`PullResolved`]: оригинал считает их раз на нажатие, каждая пуля очереди использует их же.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BulletResolved {
    /// СОБСТВЕННЫЙ бросок этой пули, или `None`, когда выстрел верный и оригинал не бросал ([`hits`]).
    pub roll: Option<f32>,
    /// Вероятность, против которой брошена пуля, в целых процентах: `+0x58` shoot manager оригинала; `sub_5BA9C0` считает раз на нажатие, и каждая `sub_5BA800` сравнивает с тем же словом, так что значение едет с пулей, а не выводится заново при прилёте.
    pub accuracy_percent: i32,
    /// Дистанция, на которой разрешена пуля (длина `line_of_fire`). Оригинал держит её тоже: затухание damager (вектор `sub_584750` на `+68..76`) строится от того же отрезка дуло-цель, и `apply_bullet_arrival` берёт её для лога трассы.
    pub distance: f32,
    pub hit: bool,
    /// [`super::hit_zone::roll_zone`] на попадании, `None` на промахе.
    pub zone: Option<HitZone>,
    /// СОБСТВЕННЫЙ блок урона пули; `None` на промахе.
    pub damage: Option<BlockOutcome>,
    /// `None` на промахе или когда цель уже лежит.
    pub reaction: Option<HitReaction>,
}

/// ≙ хвост трейса первой пули: пуля, чей подобранный `sub_5BDF90`-кандидат упёрся лучом в тело, попадает в него БЕЗ броска точности: исход пишет сам трейс (`sub_5BA080` switch по `rec+80`), а не `hits`. Зона (шаг 7a) и урон (7b–7e) обычные, по ЗАДЕТОМУ:
/// его броня, его сопротивления, дистанция его цилиндра. `roll = None`: броска не было, в трейсе прилёта это читается как «certain».
#[must_use]
pub fn resolve_certain_hit(
    shooter: &Shooter,
    target: &Target,
    accuracy_percent: i32,
    distance: f32,
    rng: &mut Lehmer,
) -> BulletResolved {
    let zone = hit_zone::roll_zone(rng);
    let block = damage::apply_block(
        damage::shot_slots(shooter.weapon, shooter.ammo),
        target.armor,
        zone,
        target.from_rear,
        distance,
        damage_falloff(shooter.ammo),
        target.resistances,
    );
    let total = block.total;
    let mut health_after = target.health;
    health_after.apply_delta(-block.health_lost);
    let died = health_after.is_dead();
    BulletResolved {
        roll: None,
        accuracy_percent,
        distance,
        hit: true,
        zone: Some(zone),
        damage: Some(block),
        reaction: (!died).then(|| damage::hit_reaction(total)),
    }
}

/// Что сделало одно НАЖАТИЕ СПУСКА: по записи на каждую пулю.
#[derive(Debug, Clone, PartialEq)]
pub struct PullResolved {
    /// Списывается ОДИН раз за нажатие при любой длине очереди: `shot::mp_cost` оценивает РЕЖИМ, а не патрон.
    pub mp_spent: i32,
    pub distance: f32,
    /// Результат `accuracy::shot_accuracy` в целых процентах, одно значение на нажатие: оригинал считает вероятность раз (в `+0x58` shoot manager), и каждая `sub_5BA800` сравнивает с тем же словом.
    pub accuracy_percent: i32,
    /// По записи на пулю в порядке вылета.
    pub bullets: Vec<BulletResolved>,
    /// Пул HP цели после ВСЕХ пуль.
    pub health_after: Health,
    /// Кончался ли пул в любой момент нажатия.
    pub died: bool,
    /// Что шаг «линия огня» нашёл на отрезке «дуло → прицел». `Clear`: чисто; `BlockedByGeometry`: СТЕНА, которая больше НЕ отказывает выстрелу (у оригинала предпроверки чистой линии перед фабрикой нет, стену разбирает полёт пули) и едет с очередью как её исход:
    /// каждая пуля такой очереди — пуля в стену (`hit == false`, бросков не тратит). `BlockedByBody` по-прежнему отказывает всей очереди: правило «сквозь кого можно стрелять» не перенесено, и чужое не-враждебное тело на линии отказывает там же, где отказывал прежний гейт.
    pub line: LineOfFire,
}

/// Разрешить одну ПУЛЮ от начала до конца: однопатронная форма [`resolve_pull`], которую хочет большинство вызывающих (и каждый тест, закрепляющий один бросок). Конус и оба затухания читаются у оружия и патрона стрелка
/// ([`cone_angle_degrees`], [`accuracy_falloff`], [`damage_falloff`]): те же поля тех же записей, что читает процедура точности оригинала, поэтому не параметры.
pub fn resolve_shot(
    inv: &UnitInv,
    shooter: &Shooter,
    target: &Target,
    mode: FireMode,
    world_trace: Option<&WorldTrace>,
    bystanders: &[BodyCandidate],
    rng: &mut Lehmer,
) -> Result<ShotResolved, ShotRejected> {
    let pull = resolve_pull(
        inv,
        shooter,
        target,
        mode,
        1,
        true,
        world_trace,
        bystanders,
        rng,
    )?;
    // `rounds == 1` всегда даёт ровно одну запись (цикл `resolve_pull`).
    let bullet = pull.bullets[0];
    Ok(ShotResolved {
        mp_spent: pull.mp_spent,
        distance: pull.distance,
        accuracy_percent: pull.accuracy_percent,
        roll: bullet.roll,
        hit: bullet.hit,
        zone: bullet.zone,
        damage: bullet.damage,
        health_after: pull.health_after,
        reaction: bullet.reaction,
        died: pull.died,
    })
}

/// Разрешить одно НАЖАТИЕ СПУСКА: `rounds` пуль, у каждой свой бросок точности и свой блок урона, оплачено ОДИН раз.
///
/// # Почему цикл здесь, а не у вызывающего
///
/// `sub_5BA800` — ОДНО событие выстрела: открывается `cmp dword ptr [edi+0x44], 0` (отказ при пустом счётчике), `0x5BA857 dec` тратит один, дальше вся цепочка попадание/зона/урон. Число в `+0x44` — ответ `sub_537FF0`, воспроизводимый [`super::shot::rounds_per_pull`],
/// а активность стрельбы гонит `sub_5BA800` столько раз. Очередь — N НЕЗАВИСИМЫХ разрешений одного прицела, а не одно с множителем (прежде порт списывал каждый патрон и разрешал один выстрел, из-за чего очередь наносила урон одного выстрела).
///
/// # Что на НАЖАТИЕ, что на ПУЛЮ
///
/// На нажатие, раз: цена режима в очках хода (`shot::mp_cost`: **цена за НАЖАТИЕ, не за патрон**, поэтому делитель очереди меньше делителя навскидку и не кратен длине очереди), линия огня и процент точности вместе с тремя данными членами формулы
/// ([`cone_angle_degrees`], [`accuracy_falloff`], [`damage_falloff`]); оригинал держит вероятность в `+0x58` shoot manager, и каждая `sub_5BDF90` сравнивает с тем же словом, пересчёт на пулю был бы выдумкой порта.
///
/// На пулю: бросок попадания (`sub_5BDF90`), бросок зоны на попадании (`sub_584AF0`) и блок урона. **Генератор продвигается раз на каждую пулю, не бывшую верной, плюс ещё раз на каждую попавшую**: форма из [`hits`], повторённая; бросок раз на всю очередь оставил бы поток на N-1 бросков позади оригинала.
/// Пуля на линии с ГЕОМЕТРИЕЙ не бросает вовсе: её исход принадлежит трейсу.
///
/// # Очередь не останавливается, когда цель упала
///
/// РЕШЕНИЕ ПОРТА, фактов ни за, ни против: ничто в `sub_5BA800` не проверяет здоровье цели до выстрела, пули оригинала — управляемые анимацией события, уже летящие. Поэтому разрешаются все `rounds`; пул зажат нулём [`Health::apply_delta`], `died` защёлкивается.
/// Остановка при смерти потратила бы МЕНЬШЕ бросков, чем пуль, а ошибиться тут нельзя. `rounds` зажат не ниже нуля; нулевое нажатие не разрешает ни одной пули (собственный отказ `cmp [edi+0x44], 0`), но сообщает цену, вызывающие гейтят по [`super::shot::has_rounds`].
#[allow(clippy::too_many_arguments)]
pub fn resolve_pull(
    inv: &UnitInv,
    shooter: &Shooter,
    target: &Target,
    mode: FireMode,
    rounds: i32,
    combat: bool,
    world_trace: Option<&WorldTrace>,
    bystanders: &[BodyCandidate],
    rng: &mut Lehmer,
) -> Result<PullResolved, ShotRejected> {
    // Шаг 1: цена режима. `sub_537EF0` отвечает ЛЮБОМУ стволу и в режиме очереди тоже (без `qty_in_auto_shot`, она живёт только на кнопке, `shot::burst_available`), поэтому отказа «режим недоступен» здесь быть не может: прежний `ShotRejected::ModeUnavailable` был лазейкой порта, через которую однозарядный ствол в очереди отказывал выстрел целиком.
    let needed = shot::mp_cost(shooter.weapon, mode);

    // Шаг 2: хватает ли очков хода. Гейт БОЕВОЙ: гейт фабрики `sub_528330` отказывает кодом `3` (`gf_no_mps`) РОВНО когда `ОЗ < цены И идёт бой` ([ПСК sub_528330]: допуск `mp >= sub_537EF0(режим) || sub_5C3800() != 0` → код 0; та же пара сравнений в готовности реакции `sub_528110`,
    // [ДИЗ 0x5281C9..0x5281D8], и в панельном `sub_568A90` → `aui_no_movepnts`). Вне боя выстрел ОЗ не спрашивает. `combat` — боевая ветка вызывающего (`GameScene::combat_mode`, инверсия `sub_5C3800`); `true` у `resolve_shot` сохраняет поведение его потребителей (AI-ход стреляет только в бою).
    if combat && needed > shooter.current_mp {
        return Err(ShotRejected::NotEnoughMovePoints {
            needed,
            have: shooter.current_mp,
        });
    }

    // Шаг 3: линия огня. Геометрия БОЛЬШЕ НЕ ОТКАЗЫВАЕТ: у оригинала предпроверки чистой линии перед фабрикой нет вовсе: после ценовых гейтов `sub_5B71A0` ставит очередь всегда, а «дойдёт ли пуля» решается ВНУТРИ полёта первой пули широким лучом (`sub_5BA230` → `sub_5B9540`, `sub_51FFD0` с маской `0x3B0000`).
    // Исход шага едет с очередью в [`PullResolved::line`], стену разбирает вызывающий (у порта полёт пули в `level::scene`); дистанция формулы остаётся ПОЛНОЙ дальностью «дуло → прицел»: у движка вероятность считается до всякой трассы и про стену не знает. Исключение — тело на линии:
    // правило «сквозь кого можно стрелять» не перенесено, не-враждебное тело отказывает очереди здесь, как прежний гейт.
    let line = shot::line_of_fire(shooter.muzzle, target.aim, world_trace, bystanders);
    if let LineOfFire::BlockedByBody { .. } = line {
        return Err(ShotRejected::Blocked(line));
    }

    let distance = (target.aim - shooter.muzzle).length();
    // Пуля очереди на линии со стеной до цели не долетает: исход пишет трейс, и ни броска точности (`sub_5BDF90` живёт в разбросе промаха, стене разброс не нужен), ни зоны, ни урона у такой пули нет.
    let blocked_by_geometry = matches!(line, LineOfFire::BlockedByGeometry { .. });

    // Шаг 4: точность, раз на нажатие. Конус и затухание точности берутся у оружия и патрона там, где их читает `sub_527930` (`+0x98` и `ammo+0x7C`).
    let weapon_accuracy = shooter.weapon.basic_accuracy_percent as f32;
    let inputs = ShotInputs {
        unit_accuracy: shooter.unit_accuracy,
        weapon_accuracy,
        falloff: accuracy_falloff(shooter.ammo),
        distance,
        sitting: shooter.sitting,
        mode,
    };
    let accuracy_percent = accuracy::shot_accuracy(inv, inputs, cone_angle_degrees(shooter.weapon));

    let count = rounds.max(0);
    let mut bullets: Vec<BulletResolved> = Vec::with_capacity(count.max(0) as usize);
    let mut health_after = target.health;
    let mut died = false;
    // Коэффициент затухания урона — код типа дополнительного урона патрона ([`damage_falloff`]); разрешается раз на нажатие, как любой данный член.
    let damage_falloff = damage_falloff(shooter.ammo);

    for _ in 0..count {
        // Пуля на геометрически блокированной линии умирает в стене ДО всяких бросков: генератор не трогается (шаг 3), урона цели нет.
        if blocked_by_geometry {
            bullets.push(BulletResolved {
                roll: None,
                accuracy_percent,
                distance,
                hit: false,
                zone: None,
                damage: None,
                reaction: None,
            });
            continue;
        }
        // Шаг 5: бросок этой пули, `sub_5BDF90`; может не состояться вовсе (`hits`).
        let (hit, roll) = hits(accuracy_percent, rng);

        // Шаг 6: промах: ни броска зоны, ни урона. Бросок зоны ТОЛЬКО на попадании держит генератор в ногу с оригиналом.
        if !hit {
            bullets.push(BulletResolved {
                roll,
                accuracy_percent,
                distance,
                hit: false,
                zone: None,
                damage: None,
                reaction: None,
            });
            continue;
        }

        // Шаг 7: попадание. 7a: ГДЕ попало: зона — второй независимый бросок (`sub_584AF0`) и только при установленном попадании; промах не должен его тратить, иначе генератор расходится с оригиналом со следующего выстрела.
        let zone = hit_zone::roll_zone(rng);

        // 7b: блок урона: ТРИ слота из оружия И патрона, каждый масштабируется бронёй и дальностью и применяется по своему типу (асимметрию слота 1 и двух других несёт `damage::apply_block`). Пересобирается на пулю: это половина очереди, которую порт пропускал.
        let block = damage::apply_block(
            damage::shot_slots(shooter.weapon, shooter.ammo),
            target.armor,
            zone,
            target.from_rear,
            distance,
            damage_falloff,
            target.resistances,
        );

        // 7c: применить дошедшее до пула HP; накопительно по очереди: вторая пуля бьёт пул, уже сниженный первой.
        health_after.apply_delta(-block.health_lost);

        // 7d: проверка смерти; защёлкивается: поздняя пуля не оживляет тело.
        died |= health_after.is_dead();

        // 7e: реакция на удар. Оригинал пушит состояние ДЛЯ КАЖДОЙ выжившей цели, по сумме блока, а не по одному слоту, так что попадание, не снявшее с пула ничего, всё равно играет лёгкую реакцию. Собственный гейт (бит `0x10` флагов damager) не моделируется (`damage::apply_block`).
        let reaction = if died {
            None
        } else {
            Some(damage::hit_reaction(block.total))
        };

        bullets.push(BulletResolved {
            roll,
            accuracy_percent,
            distance,
            hit: true,
            zone: Some(zone),
            damage: Some(block),
            reaction,
        });
    }

    Ok(PullResolved {
        mp_spent: needed,
        distance,
        accuracy_percent,
        bullets,
        health_after,
        died,
        line,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::items::{DamageType, ItemCommon};

    /// MP-гейт БОЕВОЙ. [ПСК sub_528330] допуск фабрики: `ОЗ >= sub_537EF0(режим) || sub_5C3800() != 0` (вне боя): нехватка очков отказывает выстрел ТОЛЬКО в бою; вне боя выстрел не спрашивает ОЗ вовсе. Та же пара сравнений — готовность реакции `sub_528110` ([ДИЗ 0x5281C9..0x5281D8]).
    #[test]
    fn the_move_points_gate_refuses_only_in_combat() {
        let inv = crate::logic::unit_inv::UnitInv {
            hex_cost_factor1: 10.0,
            hex_cost_factor2: 1.2,
            hex_cost_factor3: 100.0,
            hex_cost_run_factor: 1.31,
            hex_cost_crouch_factor: 2.0,
            turn_angle_for_1mp: 90.0,
            mps_for_pose_change: 7,
            max_weight_factor: 2.5,
            mps_for_turn_strength_factor: 1.5,
            mps_for_turn_weight_factor: 1.1,
            movepoints_for_use: 3,
            movepoints_for_shipment: 0,
            movepoints_for_landing: 0,
            accuracy_common_factor: 1.0,
            accuracy_unit_factor: 1.2,
            accuracy_ammo_factor: 1.0,
            accuracy_distance_factor: 1.0,
            accuracy_distance_power: 1.1,
            accuracy_weapon_value: 1.01,
            accuracy_weapon_factor: 100.0,
            accuracy_sit_factor: 0.25,
            snapshot_accuracy_factor: 2.0,
            autoshot_accuracy_factor: 2.5,
            accuracy_fall_factor: 1.0,
            accuracy_min_scatter: 0.3,
            accuracy_max_scatter: 0.6,
            grenade_max_bounce: 1,
            grenade_throw_factor1: 7.0,
            grenade_throw_factor2: 0.07,
            grenade_throw_factor3: 10.0,
            grenade_throw_factor4: 10.0,
            grenade_accuracy_factor: 90.0,
            grenade_distance_factor: 3.3,
            explosion_damage_base: 70.0,
            damage_fall_off_factor: 10.0,
            blood: 1.0,
        };
        let shooter = Shooter {
            muzzle: Vec3::ZERO,
            weapon: &weapon(14, 72),
            ammo: None,
            unit_accuracy: 50.0,
            sitting: false,
            current_mp: 0, // mp_to_shot = 10 (aimed): не хватает заведомо
        };
        let target = Target {
            aim: Vec3::new(10.0, 0.0, 0.0),
            armor: None,
            from_rear: false,
            resistances: Resistances::default(),
            health: Health::full(100),
        };
        let refused = resolve_pull(
            &inv,
            &shooter,
            &target,
            FireMode::Aimed,
            1,
            true,
            None,
            &[],
            &mut Lehmer::new(1),
        );
        assert!(
            matches!(
                refused,
                Err(ShotRejected::NotEnoughMovePoints {
                    needed: 10,
                    have: 0
                })
            ),
            "в бою нехватка ОЗ отказывает выстрел: {refused:?}"
        );
        let allowed = resolve_pull(
            &inv,
            &shooter,
            &target,
            FireMode::Aimed,
            1,
            false,
            None,
            &[],
            &mut Lehmer::new(1),
        );
        assert!(
            allowed.is_ok(),
            "вне боя гейт ОЗ не спрашивается (sub_5C3800()!=0): {allowed:?}"
        );
    }

    /// Данные члены формулы выстрела прямо из записей стрелка.
    fn weapon(max_scatter: i32, basic_accuracy_percent: i32) -> WeaponInfo {
        WeaponInfo {
            common: ItemCommon {
                sys_name: "test_weapon".to_owned(),
                name: String::new(),
                basic_cost: 0,
                item_model: String::new(),
                item_shader: String::new(),
                item_width: 0,
                item_height: 0,
                description: String::new(),
            },
            weight: 0.0,
            min_rank: 0,
            hold_type: "rifle".to_owned(),
            strength: 0,
            wisdom: 0,
            caliber: 0.4,
            qty_in_aim_shot: 1,
            qty_in_auto_shot: 1,
            mp_to_shot: 10,
            mp_to_reload: 2,
            basic_damage: 0,
            additional_damage: 0,
            basic_damage_type: DamageType::Strike,
            additional_damage_type: DamageType::None,
            range: 100,
            basic_quality: 0,
            basic_accuracy_percent,
            shot_sound: String::new(),
            autoshot_sound: String::new(),
            ammo_load_sound: String::new(),
            hold_model: String::new(),
            flash_effect_name: String::new(),
            barrel: None,
            shell: None,
            max_scatter,
        }
    }

    fn cartridge(falloff_level: i32, additional: DamageType) -> AmmoInfo {
        AmmoInfo {
            common: ItemCommon {
                sys_name: "test_ammo".to_owned(),
                name: String::new(),
                basic_cost: 0,
                item_model: String::new(),
                item_shader: String::new(),
                item_width: 0,
                item_height: 0,
                description: String::new(),
            },
            caliber: 0.4,
            shells_effect: String::new(),
            basic_damage: 10,
            additional_damage: 0,
            basic_damage_type: DamageType::Strike,
            additional_damage_type: additional,
            range: 20,
            falloff_level,
            damage_falloff: 0,
            basic_quality: 0,
            damage_radius: 0.0,
            trace_effect: String::new(),
            hit_effect: String::new(),
        }
    }

    /// Слоты затухания берутся у ПАТРОНА, а не из констант: `sub_527930` читает слот точности на `ammo+0x7C` (`sub_537B50`), слот урона — это код ТИПА дополнительного урона, едущий в `sub_584750` (flame 6, shock 2, electric 4).
    #[test]
    fn the_falloff_terms_come_from_the_cartridge() {
        let flame = cartridge(7, DamageType::Flame);
        let shock = cartridge(2, DamageType::Shock);
        let electric = cartridge(18, DamageType::Electric);

        assert_eq!(accuracy_falloff(Some(&flame)), 7.0);
        assert_eq!(damage_falloff(Some(&flame)), 6.0);
        assert_eq!(accuracy_falloff(Some(&shock)), 2.0);
        assert_eq!(damage_falloff(Some(&shock)), 2.0);
        assert_eq!(accuracy_falloff(Some(&electric)), 18.0);
        assert_eq!(damage_falloff(Some(&electric)), 4.0);
        // `none` несёт код 0: затухания урона нет, и обычный член точности.
        let plain = cartridge(5, DamageType::None);
        assert_eq!(damage_falloff(Some(&plain)), 0.0);
        // Оригинал случай без патрона не достигает (`sub_528330` отказывает раньше); нейтральная пара лишь сохраняет формулу осмысленной.
        assert_eq!(accuracy_falloff(None), NO_AMMO_ACCURACY_FALLOFF);
        assert_eq!(damage_falloff(None), 0.0);
    }

    /// Конус — собственная колонка оружия `max_scatter` (`movss xmm0, [eax+0x98]` в `sub_527930`), а НЕ константа порта: выстрел оружием с данным диапазоном конусов не должен оцениваться, будто конус в один градус.
    #[test]
    fn the_resolver_prices_accuracy_with_the_weapons_own_cone_and_cartridge_falloff() {
        let inv = crate::logic::unit_inv::UnitInv {
            hex_cost_factor1: 10.0,
            hex_cost_factor2: 1.2,
            hex_cost_factor3: 100.0,
            hex_cost_run_factor: 1.31,
            hex_cost_crouch_factor: 2.0,
            turn_angle_for_1mp: 90.0,
            mps_for_pose_change: 7,
            max_weight_factor: 2.5,
            mps_for_turn_strength_factor: 1.5,
            mps_for_turn_weight_factor: 1.1,
            movepoints_for_use: 3,
            movepoints_for_shipment: 0,
            movepoints_for_landing: 0,
            accuracy_common_factor: 1.0,
            accuracy_unit_factor: 1.2,
            accuracy_ammo_factor: 1.0,
            accuracy_distance_factor: 1.0,
            accuracy_distance_power: 1.1,
            accuracy_weapon_value: 1.01,
            accuracy_weapon_factor: 100.0,
            accuracy_sit_factor: 0.25,
            snapshot_accuracy_factor: 2.0,
            autoshot_accuracy_factor: 2.5,
            accuracy_fall_factor: 1.0,
            accuracy_min_scatter: 0.3,
            accuracy_max_scatter: 0.6,
            grenade_max_bounce: 1,
            grenade_throw_factor1: 7.0,
            grenade_throw_factor2: 0.07,
            grenade_throw_factor3: 10.0,
            grenade_throw_factor4: 10.0,
            grenade_accuracy_factor: 90.0,
            grenade_distance_factor: 3.3,
            explosion_damage_base: 70.0,
            damage_fall_off_factor: 10.0,
            blood: 1.0,
        };
        let distance = 10.0;

        // Тот же стрелок и дальность: конус в один градус замыкается на 100, собственные 14 градусов оружия (`k16` в данных) выводят цель далеко за гейт.
        let mut narrow = weapon(1, 72);
        narrow.max_scatter = 1;
        let wide = weapon(14, 72);
        let cartridge = cartridge(7, DamageType::None);

        fn make<'a>(weapon: &'a WeaponInfo, ammo: &'a AmmoInfo) -> Shooter<'a> {
            Shooter {
                muzzle: Vec3::ZERO,
                weapon,
                ammo: Some(ammo),
                unit_accuracy: 50.0,
                sitting: false,
                current_mp: 10_000,
            }
        }
        let target = Target {
            aim: Vec3::new(distance, 0.0, 0.0),
            armor: None,
            from_rear: false,
            resistances: Resistances::default(),
            health: Health::full(100),
        };

        let expected = |weapon: &WeaponInfo| {
            accuracy::shot_accuracy(
                &inv,
                ShotInputs {
                    unit_accuracy: 50.0,
                    weapon_accuracy: 72.0,
                    falloff: 7.0,
                    distance,
                    sitting: false,
                    mode: FireMode::Aimed,
                },
                cone_angle_degrees(weapon),
            )
        };

        let mut rng = Lehmer::new(7);
        let narrow_pull = resolve_pull(
            &inv,
            &make(&narrow, &cartridge),
            &target,
            FireMode::Aimed,
            1,
            true,
            None,
            &[],
            &mut rng,
        )
        .expect("the narrow shot resolves");
        let wide_pull = resolve_pull(
            &inv,
            &make(&wide, &cartridge),
            &target,
            FireMode::Aimed,
            1,
            true,
            None,
            &[],
            &mut rng,
        )
        .expect("the wide shot resolves");

        assert_eq!(narrow_pull.accuracy_percent, expected(&narrow));
        assert_eq!(wide_pull.accuracy_percent, expected(&wide));
        assert_eq!(narrow_pull.accuracy_percent, 100);
        assert!(
            wide_pull.accuracy_percent < 100,
            "the shipped 14-degree cone at 10 units must leave the gate, got {}",
            wide_pull.accuracy_percent
        );
    }
}
