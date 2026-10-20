//! Откуда стартует луч выстрела, какую маску несёт и что стоит на пути — половина `ShotTracer`
//! оригинала, отвечающая за линию огня.
//!
//! # Тот же трассировщик, что у курсора, но с другой маской
//!
//! У оригинала ОДИН класс трассировки и шесть мест, где его строят (`sub_4993C0`); курсор и линия
//! огня различаются ТОЛЬКО маской. Маска курсора `103` (заметка `0x55D980`, на ней
//! [`crate::logic::pick`]); у выстрела `128` — с места построения `sub_4993C0(tracer, node, origin, dir,
//! 0, 128)` в `sub_5BDE90` (заметка `0x5BDE90`). Побитно они почти противоположны, поэтому
//! [`TracerMask`], а не голый `u32` (`sub_4993C0` распаковывает маску в `+96..+101`):
//!
//! | бит | смысл | курсор `103` | выстрел `128` |
//! |---|---|---|---|
//! | `0x01` | считать крышу | да | **нет** |
//! | `0x02` | только тела, ФИГУРА которых показана в мире | да | **нет** |
//! | `0x04` | НЕ трассировать спрайты | да | **нет** |
//! | `0x20` | пропустить тело, из глаз которого смотрит камера | да | **нет** |
//!
//! У маски выстрела все распакованные булевы СНЯТЫ: пуля замечает тела, которые курсор игнорирует,
//! и игнорирует крышу, которую курсор считает. Две строки были названы НЕВЕРНО: бит `0x02`
//! (`TracerMask::only_visible_bodies`) читали как «тела с ненулевой стороной», но сторона живёт в
//! младшем байте слова признаков записи, а трассировщик читает байт её НАГЛЯДНОГО двойника —
//! «показана ли фигура». Бит `0x20` ([`TracerMask::skips_camera_body`]) — «тело, из глаз которого
//! смотрит камера» (`crate::level::scene::GameScene::update_cursor_pick`). Обход (`sub_5208F0`)
//! читает СЫРУЮ маску второй раз из `+104` и строит отдельное слово флагов для запроса геометрии:
//! `0x10 -> 1`, `0x40 -> 8`, `0x80 -> 2` — третий независимый канал
//! ([`TracerMask::level_query_flags`]): `0x80` выстрела и `0x40` курсора среди булевых `+96..+101`
//! нет.
//!
//! # Откуда стартует луч
//!
//! Слот 5 vtable `Person` (`sub_444CB0`) находит кость `Bip01 R Hand` и прогоняет локальную точку
//! через ДВЕ матрицы: локальную матрицу кости, затем мировую тела (`sub_4B6890` — преобразование
//! точки 4x4 с делением на `w`); [`muzzle_world`] — эта цепочка. Локальная точка — столбец `barrel`
//! из `weapons.txt`: `sub_5BA800` кладёт его (`mgr+0x38`) первым аргументом слота 5 и пишет ответ в
//! `mgr+12` на КАЖДОЙ пуле {ДИЗ 0x5BA843..0x5BA852}; `mgr+12` — начало и проверки линии, и трассы пули
//! (`sub_5BDE90`), и трассера. У техники слот 5 — `sub_444DC0` (кость `Bone one`/`Bone two` из `vehicle.txt`,
//! точка ноль). Зовёт это `GameScene::bullet_muzzle`.
//!
//! # Куда целится луч
//!
//! [`line_of_fire`] берёт точку прицеливания ПАРАМЕТРОМ. Потребитель `shot_bone` найден: `sub_5BDB10`
//! на первой пуле очереди перебирает кости цели (`sub_546AA0(тело, i)`, число — `sub_546A70`) и берёт
//! ПЕРВУЮ, к которой `sub_5B9540` находит линию; точка запоминается как прицел очереди. Список — через запятую
//! (`Bip01 Spine2,Bip01 Head` у 164 из 166 строк `people.txt`). Если ни к одной кости линии нет — отказ
//! «нет линии стрельбы» (`GameScene::aim_candidates`, `GameScene::fire_one_bullet`).

use glam::{Mat4, Vec3};

use crate::logic::accuracy::FireMode;
use crate::logic::items::WeaponInfo;
use crate::logic::pick::{body_ray_distance, BodyCandidate};
use crate::logic::unit_inv::UnitInvExtra;
use crate::logic::world_trace::RayCast;
#[cfg(test)]
use crate::logic::world_trace::WorldTrace;

/// Значение образа делителя снапа (`snapshot_mps_factor`, `dword_703F20` = `2.5f`).
/// Рабочее значение — [`UnitInvExtra::snapshot_mps_factor`], его читает [`mp_cost`]. Константа
/// осталась только для карточки предмета `crate::logic::item_card` (тултип `sub_53AFE0`, тот же
/// глобал), которую эта правка не переводила.
pub const SNAPSHOT_MP_FACTOR: f32 = UnitInvExtra::IMAGE.snapshot_mps_factor;

/// Значение образа делителя очереди (`autoshot_mps_factor`, `dword_703F24` = `1.5f`); как
/// [`SNAPSHOT_MP_FACTOR`], рабочее значение — [`UnitInvExtra::autoshot_mps_factor`].
pub const AUTOSHOT_MP_FACTOR: f32 = UnitInvExtra::IMAGE.autoshot_mps_factor;

/// Маска, с которой `sub_5BDE90` строит трассировщик линии огня — таблица в модульном доке.
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
pub const LINE_OF_FIRE_MASK: u32 = 128;

/// Маска, с которой `sub_55D980` строит трассировщик КУРСОРА; лежит рядом для сравнения и проверки,
/// реализация — [`crate::logic::pick`].
pub const CURSOR_MASK: u32 = 103;

/// Одна маска построения `ShotTracer`: `sub_4993C0` распаковывает младшие биты в булевы `+96..+101`
/// и ЕЩЁ хранит сырое значение в `+104`, которое обход читает для другого
/// ([`Self::level_query_flags`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TracerMask(pub u32);

impl TracerMask {
    /// `+96` (`mask & 1`): считаются ли крыши кандидатами.
    #[must_use]
    #[cfg(test)]
    pub const fn counts_roof(self) -> bool {
        self.0 & 0x01 != 0
    }

    /// `+97` (`mask & 2`): оставить в кандидатах только тела, ФИГУРА которых показана в мире. ⛔
    /// Прежнее имя `only_teamed_bodies` («тела с ненулевой стороной») было выдумкой — разбор в
    /// шапке модуля. ⛔ Подключить предикат нечем, и это долг. Похожее поле у порта ЕСТЬ —
    /// `Body::drawn` ([`crate::level::scene::GameScene::drawn_body`]), и подключать надо НЕ его:
    /// его `None` значит «фигуры в списке рисуемых нет» (торговец без модели, несобравшийся скин),
    /// а у оригинала байт значит «фигуру СПРЯТАЛИ» (пишет «показать/скрыть», по умолчанию
    /// «показана») — у порта артефакт сборки, у оригинала намеренное действие; расходятся молча.
    /// Привязка к `drawn` вернёт пойманный дефект: торговец исключался из луча наведения по
    /// признаку «не рисуется», и курсор над Сам-Ли не менялся (разбор —
    /// [`crate::level::scene::GameScene::update_cursor_pick`]). Адреса здесь нарочно не повторены:
    /// у функции нет вызывающих, и цитата завела бы в реестре запись без вызывающего. ⇒ функция
    /// отвечает про БИТ маски и только про него; ни один вызывающий порта на неё не смотрит.
    #[must_use]
    #[cfg(test)]
    pub const fn only_visible_bodies(self) -> bool {
        self.0 & 0x02 != 0
    }

    /// `+98` (`mask & 4`): смысл ИНВЕРТИРОВАН, как у оригинала — взведённый бит значит «спрайты НЕ
    /// трассируются».
    #[must_use]
    #[cfg(test)]
    pub const fn skips_sprites(self) -> bool {
        self.0 & 0x04 != 0
    }

    /// `+101` (`mask & 0x20`): выбросить из кандидатов ТЕЛО, ИЗ ГЛАЗ КОТОРОГО СМОТРИТ КАМЕРА.
    /// Адреса и применение — у единственного вызывающего
    /// (`crate::level::scene::GameScene::update_cursor_pick`); здесь адрес нарочно не повторён
    /// (цитата у акцессора заводит в реестре запись без вызывающих). ⚠️ Взведён у курсора (`103`) и
    /// СНЯТ у пули (`128`): пуля бьёт и по телу, из глаз которого смотрят.
    #[must_use]
    pub const fn skips_camera_body(self) -> bool {
        self.0 & 0x20 != 0
    }

    /// ОТДЕЛЬНОЕ слово флагов, которое `sub_5208F0` выводит из сырой маски для запроса геометрии:
    /// `0x10 -> 1`, `0x40 -> 8`, `0x80 -> 2`; от булевых выше не зависит. Один условный член НЕ
    /// воспроизведён: при `mask & 1` может добавляться `4` по запросу времени выполнения
    /// (`sub_403F60`), которого разведка не разрешила; ни одна из двух масок модуля до него с
    /// известным ответом не доходит, а угадывание вписало бы бит без доказательства.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub const fn level_query_flags(self) -> u32 {
        let mut flags = 0;
        if self.0 & 0x10 != 0 {
            flags |= 1;
        }
        if self.0 & 0x40 != 0 {
            flags |= 8;
        }
        if self.0 & 0x80 != 0 {
            flags |= 2;
        }
        flags
    }
}

/// Дульный срез в мире: `barrel_local` через ЛОКАЛЬНУЮ матрицу кости оружия, затем МИРОВУЮ матрицу
/// тела — два вызова `sub_4B6890` у `sub_444CB0`.
/// Обе матрицы параметрами: модуль не зависит от слоя скиннинга/рендера (`logic` не импортирует
/// `level`, а матрица кости живёт там).
#[must_use]
pub fn muzzle_world(body_world: Mat4, weapon_bone_local: Mat4, barrel_local: Vec3) -> Vec3 {
    body_world.transform_point3(weapon_bone_local.transform_point3(barrel_local))
}

/// Цена выстрела в очках хода.
///
/// # `mp_to_shot` — ПРИЦЕЛЬНАЯ цена, а не по режимам
///
/// Колонка на вид неверна: `mp_to_shot` лежит в `10..112`, а ход тела — `1.5*strength - 1.1*weight`
/// при медианной силе `18` (около 27 очков); 44 из 49 стволов стоили бы дороже ВСЕГО хода.
/// `mp_to_shot` — цена самого дорогого режима, прицельного; два дешёвых — то же число, ДЕЛЁННОЕ на
/// `snapshot_mps_factor` и `autoshot_mps_factor` из `unit_inv.txt` ([`UnitInvExtra`]; в поставках
/// строк нет, значения образа 2.5 и 1.5). Винтовка в 90: 90 прицельно, 36 снапом, 60 очередью.
///
/// `{ДИЗ 0x537F0B divss xmm0, [0x703F20]}`, `{ДИЗ 0x537F27 divss xmm0, [0x703F24]}`: делители —
/// глобалы, которые пишет читатель `unit_inv.txt` (`sub_531020`).
///
/// # Цена отвечает любому стволу в любом режиме
///
/// **Отказа «режим недоступен» у функции цены НЕТ.** `sub_537EF0` (`0x537EF0`-`0x537F34`, прочитан
/// целиком) делит `mp_to_shot` на `autoshot_mps_factor` для режима `2` БЕЗ проверки
/// `qty_in_auto_shot` (пуль за спуск всё равно `min(qty_in_auto_shot, loaded)` = 1,
/// [`rounds_per_pull`]). `None` для `qty_in_auto_shot <= 1` был домыслом по тултипу (`sub_53AFE0`
/// печатает в третьей цене `"-"`) и дал живой баг «взял винтовку — shot rejected: ModeUnavailable».
/// Доступность очереди живёт ОТДЕЛЬНО, на КНОПКЕ ([`burst_available`], `sub_573180` →
/// `sub_53BBB0`). Поле — `WeaponInfo+0x90`, обычный `int`: `sub_5401D0` читает его целочисленным
/// `operator>>` (`0x68195C`) в `[ebx+0x90]`, без масштаба (Hex-Rays теряет приёмник для этой
/// колонки, как у шести соседей). Усечение к нулю (`cvttss2si`), как
/// [`crate::logic::accuracy::percent_as_int`].
#[must_use]
pub fn mp_cost(weapon: &WeaponInfo, mode: FireMode, extra: &UnitInvExtra) -> i32 {
    let aimed = weapon.mp_to_shot;
    match mode {
        FireMode::Aimed => aimed,
        FireMode::Snapshot => (aimed as f32 / extra.snapshot_mps_factor).trunc() as i32,
        FireMode::Autoshot => (aimed as f32 / extra.autoshot_mps_factor).trunc() as i32,
    }
}

/// КНОПОЧНЫЙ гейт очереди, `sub_573180` → `sub_53BBB0`: можно ли ПОСТАВИТЬ ствол в режим очереди —
/// `qty_in_auto_shot > 1`.
/// Это не цена ([`mp_cost`] отвечает любому стволу) и не стрельба (`rounds_per_pull` у
/// однозарядного в очереди даёт одну пулю): единственное место, где спрашивается `qty_in_auto_shot > 1`, — кнопка Autoshot нижней панели; этим же числом тултип `sub_53AFE0` подменяет цену очереди
/// на `"-"`.
#[must_use]
pub const fn burst_available(weapon: &WeaponInfo) -> bool {
    weapon.qty_in_auto_shot > 1
}

/// Сколько патронов из магазина берёт ОДИН спуск — `sub_537FF0` и пошаговое списание `sub_5BA800`.
///
/// # Вся цепочка дизассемблирована
///
/// Стрельбу собирает `ShootManagerDetails::Initializer` (`sub_5BA9C0`): пишет ЧИСЛО выстрелов в
/// `+60`, затем `sub_5B9E60` копирует его в `+0x44` менеджера. Число даёт `sub_537FF0(weaponState,
/// mode)`:
///
/// ```text
/// if (mode == 2) result = weaponInfo[+0x88]; else result = weaponInfo[+0x7C];
/// if (result > magazine[+0x18]) result = magazine[+0x18];   // clamped by what is LOADED
/// ```
///
/// Колонки закреплены тултипом `sub_53AFE0`: `0x53B802 mov edi,[esi+0x7c]` — число для прицельной И
/// снап-строки, `0x53B83B mov eax,[esi+0x88]` / `0x53B841 cmp eax,1` — число очереди, которое
/// тултип при `<= 1` заменяет на `"-"`. Значит `+0x7C` — `qty_in_aim_shot`, `+0x88` —
/// `qty_in_auto_shot`, режим `2` — очередь. `sub_5BA800` (одно событие выстрела) открывается `cmp
/// dword ptr [edi+0x44], 0` / `jne` — при нуле ОТКАЗЫВАЕТ, а `0x5BA857 dec dword ptr [edi+0x44]`
/// тратит один. После вылета пули на стеке строится `ShootManagerDetails::AmmoDec` (`0x5BA8C6 mov
/// [ebp-0x6c], 0x697e28` — vtable, `0x5BA8D0 mov [ebp-0x68], 1` — количество) и передаётся в слот
/// `accept` сущности; тело `sub_5BA990` — `set(count(item) - this->amount)`. Итого **ровно один
/// патрон на событие выстрела, и при попадании, и при промахе**: списание стоит после вылета пули и
/// до того, как что-то известно о цели. ⇒ спуск тратит `min(qty_for_mode, loaded)` и не зависит от
/// попадания.
///
/// # `None` значит «порт не ведёт магазин», а не «пуст»
///
/// `rounds` у [`crate::logic::carried::Carried::Weapon`] — `None`, если спелл спавна не дал счёта
/// ([`crate::logic::things::ThingSpec::Weapon`], третий аргумент); так же различает
/// [`crate::level::scene::PopulationPlacement::health`](crate::logic::units::placement::PopulationPlacement::health). Неотслеживаемый ствол берёт полный счёт
/// режима, а не отказ.
#[must_use]
pub fn rounds_per_pull(weapon: &WeaponInfo, mode: FireMode, loaded: Option<i32>) -> i32 {
    let by_mode = match mode {
        FireMode::Autoshot => weapon.qty_in_auto_shot,
        FireMode::Aimed | FireMode::Snapshot => weapon.qty_in_aim_shot,
    };
    match loaded {
        Some(rounds) => by_mode.min(rounds).max(0),
        None => by_mode,
    }
}

/// Начало `sub_5BA800`: `cmp dword ptr [edi+0x44], 0` — пустой магазин не стреляет, что бы ни
/// говорил счёт режима. `None` ([`rounds_per_pull`]) — не пустой и не отказывает.
///
/// # Пустой магазин — простой отказ, автоперезарядки нет
///
/// **Доказано декомпилятором** (современный шутер сделал бы наоборот). `sub_528330` («может ли тело
/// стрелять») открывается `if (sub_538050(weapon) != 0)` — заряжено ли; в `else` пишет код `1` и
/// возвращает false. `sub_52F380` отображает `1` в ключ `aiu_no_ammo` (`Scripts/Logic/str_res.txt`
/// — «Магазин пуст»). Ни `sub_528330`, ни её вызывающий `sub_5B6E20` не доходят до
/// `sub_568A90`/`sub_566AD0`: **путь огня и путь перезарядки ([`crate::logic::carried::reload`]) у
/// оригинала не соединены**, осушенное тело надо отдельным действием отправлять перезаряжаться.
/// Порт так же, поэтому здесь перезарядку никто не зовёт.
#[must_use]
pub const fn has_rounds(loaded: Option<i32>) -> bool {
    match loaded {
        Some(rounds) => rounds > 0,
        None => true,
    }
}

/// Что стоит между дулом и точкой прицеливания.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LineOfFire {
    /// Ничего: `distance` — вся длина отрезка.
    Clear { distance: f32 },
    /// Первым пересечён цилиндр другого тела; `id` — [`BodyCandidate::id`] вызывающего.
    BlockedByBody { id: u32, point: Vec3, distance: f32 },
    /// Первой пересечена статическая геометрия уровня.
    BlockedByGeometry { point: Vec3, distance: f32 },
}

impl LineOfFire {
    /// Достигает ли выстрел точки прицеливания.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub const fn is_clear(&self) -> bool {
        matches!(self, LineOfFire::Clear { .. })
    }
}

/// Трассирует отрезок `muzzle -> aim` и сообщает ПЕРВОЕ пересечённое. `bodies` обязаны исключать и
/// стреляющего, и цель: маска выстрела не фильтрует тела по команде (модульный док), и функция не
/// отличит «цель» от прочих — цилиндр стрелка блокировал бы каждый его выстрел, а цилиндр цели —
/// сам себя. `world_trace` необязателен, ПУСТАЯ трасса считается отсутствующей, как у
/// [`crate::logic::vision::body_visible`] (уровень с незагруженным `general/basis` — реальный случай;
/// «чисто» по телам лучше паники). Запасного пути по сетке нет: путь пули — не вопрос «гекс-гекс».
/// Вырожденный отрезок (aim == muzzle) — [`LineOfFire::Clear`] с дистанцией `0`.
#[must_use]
pub fn line_of_fire(
    muzzle: Vec3,
    aim: Vec3,
    world_trace: Option<&dyn RayCast>,
    bodies: &[BodyCandidate],
) -> LineOfFire {
    let offset = aim - muzzle;
    let distance = offset.length();
    if distance <= f32::EPSILON {
        return LineOfFire::Clear { distance: 0.0 };
    }
    let direction = offset / distance;

    let body_hit = bodies
        .iter()
        .filter_map(|body| {
            // Объём тела — треугольники позы, ящик или цилиндр ({ДИЗ 0x51FFD0}: трасса идёт по мешу сущности, `sub_547DA0`).
            body_ray_distance(body, muzzle, direction)
                .filter(|t| *t < distance)
                .map(|t| (body.id, t))
        })
        .min_by(|(_, a), (_, b)| a.total_cmp(b));

    let geometry_hit = world_trace
        .filter(|trace| !trace.has_no_geometry())
        .and_then(|trace| trace.cast_ray(muzzle.to_array(), direction.to_array(), distance))
        .map(|hit| hit.distance)
        .filter(|t| *t < distance);

    match (body_hit, geometry_hit) {
        (Some((id, body_t)), Some(geometry_t)) if body_t <= geometry_t => {
            LineOfFire::BlockedByBody {
                id,
                point: muzzle + direction * body_t,
                distance: body_t,
            }
        }
        (_, Some(geometry_t)) => LineOfFire::BlockedByGeometry {
            point: muzzle + direction * geometry_t,
            distance: geometry_t,
        },
        (Some((id, body_t)), None) => LineOfFire::BlockedByBody {
            id,
            point: muzzle + direction * body_t,
            distance: body_t,
        },
        (None, None) => LineOfFire::Clear { distance },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const IMAGE: UnitInvExtra = UnitInvExtra::IMAGE;

    /// Две маски, разобранные по полям: `128` — не «маска курсора с поправкой», а её
    /// противоположность по каждому распакованному биту.
    #[test]
    fn the_shot_mask_is_the_cursors_opposite_on_every_unpacked_bit() {
        let cursor = TracerMask(CURSOR_MASK);
        let shot = TracerMask(LINE_OF_FIRE_MASK);

        assert!(cursor.counts_roof());
        assert!(cursor.only_visible_bodies());
        assert!(cursor.skips_sprites());
        assert!(cursor.skips_camera_body());

        assert!(!shot.counts_roof());
        assert!(!shot.only_visible_bodies());
        assert!(!shot.skips_sprites());
        assert!(!shot.skips_camera_body());
    }

    /// Третий канал: `0x40` (курсор) и `0x80` (выстрел) не входят в распакованные булевы и дают
    /// разные флаги запроса геометрии.
    #[test]
    fn the_level_query_flags_are_a_separate_channel() {
        assert_eq!(TracerMask(CURSOR_MASK).level_query_flags(), 8);
        assert_eq!(TracerMask(LINE_OF_FIRE_MASK).level_query_flags(), 2);
        // `0x10` — единственный другой член, который воспроизводит порт; ни одна из двух масок его
        // не взводит.
        assert_eq!(TracerMask(0x10).level_query_flags(), 1);
        assert_eq!(TracerMask(0).level_query_flags(), 0);
    }

    fn body(id: u32, base: [f32; 3]) -> BodyCandidate {
        BodyCandidate {
            id,
            base,
            lying: false,
            posed: None,
            mesh: None,
        }
    }

    /// Тело с известным габаритом позы (машина) ловит пулю СВОИМ ящиком, а не стоячим цилиндром 0.5: оригинал трассирует меш сущности ({ДИЗ 0x51FFD0} → `sub_547DA0`, слот `+0x2C` меша). Луч в 1.5 от центра проходит мимо цилиндра, но упирается в ящик шириной 6.
    #[test]
    fn a_body_with_a_posed_box_stops_the_bullet_by_the_box_not_by_the_cylinder() {
        let muzzle = Vec3::new(0.0, 1.5, 1.0);
        let aim = Vec3::new(10.0, 1.5, 1.0);
        let cylinder = body(7, [5.0, 0.0, 0.0]);
        assert!(line_of_fire(muzzle, aim, None, std::slice::from_ref(&cylinder)).is_clear());
        let tank = BodyCandidate {
            posed: Some(([2.0, -3.0, 0.0], [8.0, 3.0, 2.5])),
            ..cylinder.clone()
        };
        match line_of_fire(muzzle, aim, None, &[tank]) {
            LineOfFire::BlockedByBody { id, distance, .. } => {
                assert_eq!(id, 7);
                assert!(
                    (distance - 2.0).abs() < 1e-4,
                    "вход в ящик на x=2, {distance}"
                );
            }
            other => panic!("ящик машины обязан поймать луч, получили {other:?}"),
        }
    }

    /// Оружие только с двумя колонками, которые читает [`mp_cost`]; остальное — заполнитель.
    fn weapon(mp_to_shot: i32, qty_in_auto_shot: i32) -> WeaponInfo {
        WeaponInfo {
            common: crate::logic::items::ItemCommon {
                sys_name: "test".to_owned(),
                name: "Test".to_owned(),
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
            caliber: 0.0,
            qty_in_aim_shot: 1,
            qty_in_auto_shot,
            mp_to_shot,
            mp_to_reload: 0,
            basic_damage: 0,
            additional_damage: 0,
            basic_damage_type: crate::logic::items::DamageType::None,
            additional_damage_type: crate::logic::items::DamageType::None,
            range: 0,
            basic_quality: 0,
            basic_accuracy_percent: 0,
            shot_sound: String::new(),
            autoshot_sound: String::new(),
            ammo_load_sound: String::new(),
            hold_model: String::new(),
            flash_effect_name: String::new(),
            barrel: None,
            shell: None,
            max_scatter: 0,
        }
    }

    /// Ветка `sub_537FF0`: очередь читает `qty_in_auto_shot`, ОБА остальных режима —
    /// `qty_in_aim_shot` (тултип печатает прицельную колонку дважды по этой причине,
    /// `0x53B802`/`0x53B81D`). Числа различны и ни одно не `1`: константа или чтение авто-колонки
    /// для снапа здесь упадут.
    #[test]
    fn the_burst_reads_its_own_column_and_the_other_two_modes_share_the_aim_one() {
        let mut rifle = weapon(90, 7);
        rifle.qty_in_aim_shot = 3;
        assert_eq!(rounds_per_pull(&rifle, FireMode::Aimed, None), 3);
        assert_eq!(rounds_per_pull(&rifle, FireMode::Snapshot, None), 3);
        assert_eq!(rounds_per_pull(&rifle, FireMode::Autoshot, None), 7);
        // Отвергаемая гипотеза: «снап — одна пуля».
        assert_ne!(rounds_per_pull(&rifle, FireMode::Snapshot, None), 1);
    }

    /// Зажим `if (result > magazine[+0x18]) result = magazine[+0x18]` по обе стороны границы:
    /// магазин на патрон меньше очереди даёт на один меньше, ровно очередь — целиком, на один
    /// больше — без изменений.
    #[test]
    fn a_short_magazine_clamps_the_burst_to_what_is_actually_loaded() {
        let rifle = weapon(90, 7);
        assert_eq!(rounds_per_pull(&rifle, FireMode::Autoshot, Some(6)), 6);
        assert_eq!(rounds_per_pull(&rifle, FireMode::Autoshot, Some(7)), 7);
        assert_eq!(rounds_per_pull(&rifle, FireMode::Autoshot, Some(8)), 7);
        assert_eq!(rounds_per_pull(&rifle, FireMode::Autoshot, Some(0)), 0);
    }

    /// Неотслеживаемый магазин НЕ пуст: берёт полный счёт режима и стреляет.
    #[test]
    fn an_untracked_magazine_is_not_an_empty_one() {
        let rifle = weapon(90, 7);
        assert_eq!(rounds_per_pull(&rifle, FireMode::Autoshot, None), 7);
        assert!(has_rounds(None));
        assert!(!has_rounds(Some(0)));
        assert!(has_rounds(Some(1)));
        // Отрицательный счёт не может получиться из `spend_rounds`, но не должен воскрешать
        // потраченное оружие.
        assert!(!has_rounds(Some(-1)));
        assert_eq!(rounds_per_pull(&rifle, FireMode::Autoshot, Some(-1)), 0);
    }

    /// Три цены одной винтовки: прицельная — колонка как есть, две другие — её деление.
    #[test]
    fn aimed_fire_costs_the_column_and_the_other_modes_divide_it() {
        let rifle = weapon(90, 3);
        assert_eq!(mp_cost(&rifle, FireMode::Aimed, &IMAGE), 90);
        assert_eq!(mp_cost(&rifle, FireMode::Snapshot, &IMAGE), 36);
        assert_eq!(mp_cost(&rifle, FireMode::Autoshot, &IMAGE), 60);
    }

    /// Очередь ДОРОЖЕ снапа: делители стоят не в том порядке, что подсказывают имена режимов;
    /// обратный порядок сделал бы наименее точный режим и самым дешёвым.
    #[test]
    fn a_burst_costs_more_than_a_snap_shot() {
        let rifle = weapon(90, 3);
        let snap = mp_cost(&rifle, FireMode::Snapshot, &IMAGE);
        let burst = mp_cost(&rifle, FireMode::Autoshot, &IMAGE);
        assert!(
            burst > snap,
            "burst {burst} must cost more than snap {snap}"
        );
        assert!(mp_cost(&rifle, FireMode::Aimed, &IMAGE) > burst);
    }

    /// Цена отвечает ЛЮБОМУ стволу и в очереди тоже — `sub_537EF0` не знает проверки `qty_in_auto_shot`.
    /// Прежний `None` закреплял живой баг «ModeUnavailable».
    #[test]
    fn mp_cost_prices_autoshot_even_without_a_burst() {
        let pistol = weapon(20, 1);
        assert_eq!(
            mp_cost(&pistol, FireMode::Autoshot, &IMAGE),
            13,
            "trunc(20 / 1.5) — та же цена, что у любого другого ствола"
        );
        // Остальные два режима не затронуты.
        assert_eq!(mp_cost(&pistol, FireMode::Aimed, &IMAGE), 20);
        assert_eq!(mp_cost(&pistol, FireMode::Snapshot, &IMAGE), 8);
    }

    /// Кнопочный гейт `sub_573180` → `sub_53BBB0` — ровно `qty_in_auto_shot > 1`: им отсечены 21 из
    /// 49 стволов, и это ЕДИНСТВЕННОЕ место отсечения.
    #[test]
    fn burst_availability_matches_the_original() {
        assert!(!burst_available(&weapon(20, 0)));
        assert!(
            !burst_available(&weapon(20, 1)),
            "однозарядный — не очередь"
        );
        assert!(burst_available(&weapon(20, 2)));
        assert!(burst_available(&weapon(90, 7)));
    }

    /// Усечение к нулю, а не округление: `10 / 2.5` точно, `17 / 2.5 = 6.8` → `6`.
    #[test]
    fn the_divided_price_truncates_rather_than_rounding() {
        assert_eq!(mp_cost(&weapon(10, 1), FireMode::Snapshot, &IMAGE), 4);
        assert_eq!(mp_cost(&weapon(17, 1), FireMode::Snapshot, &IMAGE), 6);
        assert_eq!(mp_cost(&weapon(112, 4), FireMode::Autoshot, &IMAGE), 74);
    }

    /// Делители — строки `unit_inv.txt` (`snapshot_mps_factor`/`autoshot_mps_factor`), а не
    /// константы: оверлей данных с другими делителями меняет цену. ⛔ Краснеет на зашитых 2.5/1.5.
    #[test]
    fn the_mode_divisors_come_from_unit_inv() {
        assert_eq!(SNAPSHOT_MP_FACTOR, 2.5);
        assert_eq!(AUTOSHOT_MP_FACTOR, 1.5);
        let modded = UnitInvExtra {
            snapshot_mps_factor: 4.0,
            autoshot_mps_factor: 3.0,
            ..IMAGE
        };
        let rifle = weapon(90, 3);
        assert_eq!(mp_cost(&rifle, FireMode::Aimed, &modded), 90);
        assert_eq!(mp_cost(&rifle, FireMode::Snapshot, &modded), 22);
        assert_eq!(mp_cost(&rifle, FireMode::Autoshot, &modded), 30);
    }

    #[test]
    fn an_empty_field_of_fire_is_clear_at_the_full_distance() {
        let shot = line_of_fire(Vec3::ZERO, Vec3::new(10.0, 0.0, 0.0), None, &[]);
        match shot {
            LineOfFire::Clear { distance } => assert!((distance - 10.0).abs() < 1e-5),
            other => panic!("expected a clear shot, got {other:?}"),
        }
        assert!(shot.is_clear());
    }

    /// Тело на линии блокирует её, точка — на БЛИЖНЕЙ стороне цилиндра, не в центре.
    #[test]
    fn a_body_on_the_line_blocks_the_shot() {
        // Радиус цилиндра 0.5 вокруг x = 4: ближняя стенка на x = 3.5.
        let bodies = [body(7, [4.0, 0.0, -0.5])];
        match line_of_fire(Vec3::ZERO, Vec3::new(10.0, 0.0, 0.0), None, &bodies) {
            LineOfFire::BlockedByBody { id, distance, .. } => {
                assert_eq!(id, 7);
                assert!(
                    (distance - 3.5).abs() < 1e-3,
                    "expected the near wall at 3.5, got {distance}"
                );
            }
            other => panic!("expected a body block, got {other:?}"),
        }
    }

    /// Тело ЗА точкой прицеливания не мешает: трасса — отрезок, а не бесконечный луч.
    #[test]
    fn a_body_past_the_aim_point_does_not_block() {
        let bodies = [body(7, [20.0, 0.0, -0.5])];
        assert!(line_of_fire(Vec3::ZERO, Vec3::new(10.0, 0.0, 0.0), None, &bodies).is_clear());
    }

    /// Два тела на линии: сообщается БЛИЖНЕЕ, а не первое в списке вызывающего.
    #[test]
    fn the_nearest_of_several_bodies_is_the_one_reported() {
        let bodies = [body(1, [8.0, 0.0, -0.5]), body(2, [3.0, 0.0, -0.5])];
        match line_of_fire(Vec3::ZERO, Vec3::new(12.0, 0.0, 0.0), None, &bodies) {
            LineOfFire::BlockedByBody { id, .. } => assert_eq!(id, 2),
            other => panic!("expected a body block, got {other:?}"),
        }
    }

    /// Тело сбоку от линии тоже не мешает.
    #[test]
    fn a_body_beside_the_line_does_not_block() {
        let bodies = [body(7, [4.0, 3.0, -0.5])];
        assert!(line_of_fire(Vec3::ZERO, Vec3::new(10.0, 0.0, 0.0), None, &bodies).is_clear());
    }

    /// Выстрел в собственную позицию чист при нулевой дистанции, без деления на ноль.
    #[test]
    fn a_degenerate_segment_is_clear_at_zero_distance() {
        let at = Vec3::new(3.0, 4.0, 5.0);
        assert_eq!(
            line_of_fire(at, at, None, &[]),
            LineOfFire::Clear { distance: 0.0 }
        );
    }

    /// Пустая трасса — «геометрии нет», а не «всё твёрдое».
    #[test]
    fn an_empty_world_trace_is_treated_as_absent() {
        let empty = WorldTrace::default();
        assert!(empty.is_empty());
        assert!(line_of_fire(Vec3::ZERO, Vec3::new(10.0, 0.0, 0.0), Some(&empty), &[]).is_clear());
    }

    /// `muzzle_world` складывает в порядке оригинала: локальная точка сперва через матрицу КОСТИ,
    /// затем через мировую матрицу тела; обратный порядок даёт другой ответ при любом повороте.
    #[test]
    fn the_muzzle_goes_through_the_bone_matrix_before_the_body_matrix() {
        let body_world = Mat4::from_translation(Vec3::new(100.0, 0.0, 0.0));
        let bone = Mat4::from_rotation_z(std::f32::consts::FRAC_PI_2);
        let barrel = Vec3::new(1.0, 0.0, 0.0);

        // Сначала кость: `(1,0,0)` поворачивается в `(0,1,0)`, затем сдвигается в `(100,1,0)`.
        let muzzle = muzzle_world(body_world, bone, barrel);
        assert!(
            (muzzle - Vec3::new(100.0, 1.0, 0.0)).length() < 1e-5,
            "got {muzzle}"
        );

        // Неверный порядок сдвинул бы сначала, а потом повернул все 101 единицу вокруг Z.
        let reversed = bone.transform_point3(body_world.transform_point3(barrel));
        assert!(
            (muzzle - reversed).length() > 1.0,
            "the two orders must not agree, or this test proves nothing"
        );
    }

    /// Нулевое смещение дула — просто начало кости в мире; к этому вырождалось бы оружие с `barrel`
    /// равным `-` (`None` в `logic::items`), подставь вызывающий нулевой вектор.
    #[test]
    fn a_zero_barrel_offset_is_the_bones_own_origin() {
        let body_world = Mat4::from_translation(Vec3::new(5.0, 6.0, 7.0));
        let bone = Mat4::from_translation(Vec3::new(0.0, 0.0, 1.5));
        let muzzle = muzzle_world(body_world, bone, Vec3::ZERO);
        assert!(
            (muzzle - Vec3::new(5.0, 6.0, 8.5)).length() < 1e-5,
            "got {muzzle}"
        );
    }
}
