//! Силовой экран (щит): пул поставленных щитов и пересечение пули с их цилиндром.
//!
//! Щит — предмет класса `512` (`ShieldInfo`, `0x535160: push 0x200`). Его бросают тем же путём, что гранату и камеру
//! (`ThingThrowManager` `sub_5AE600`: класс `4` → `GrenadeThrowManager`, класс `& 0x300` → `CameraShieldThrowManager`
//! `sub_5BEBD0`), но он не взрывается: по прилёту `sub_5BEEE0` кладёт запись в пул щитов (`sub_52C8B0`), а предмет уничтожается.
//! Запись пула — `0x24` байта {ДИЗ `0x52C8B0`}: точка (`+0..8`), ходы жизни (`+12`, колонка `charge`), радиус (`+16`, колонка `range`),
//! ключ живого эффекта (`+20`, `sub_546DA0(effects_visuals, точка)`), имя эффекта (`+24`). Ход игрока уменьшает счётчик (`sub_52C4C0`),
//! `<= 0` — запись и эффект исчезают ([`ShieldPool::tick_turn`]). Пуля, чей трассировщик не несёт бита `4`, ловится цилиндром `sub_4B0260`
//! ([`ShieldPool::ray_hit`]) и получает исход `5` (`hit_shield`, `sub_5B9D60`).

/// Высота цилиндра щита: `v69 = 3.0` в `sub_5208F0` {ПСК sub_5208F0}.
pub const CYLINDER_HEIGHT: f32 = 3.0;

/// Попадание луча в цилиндр щита.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CylinderHit {
    /// Расстояние от начала луча до точки входа (луч единичный).
    pub distance: f32,
    /// Точка пересечения.
    pub point: [f32; 3],
    /// Нормаль: от оси-основания цилиндра к точке, нормированная (так её считает оригинал, а не радиальная).
    pub normal: [f32; 3],
}

/// `sub_4B0260`: вертикальный цилиндр `(центр x, y, основание z, высота, радиус)` против луча `origin + t * direction`.
/// Перенос дизассемблера буквально, включая два отступления оригинала от «настоящей» геометрии:
/// проекция центра на луч берётся по НЕнормированному горизонтальному направлению (точна лишь для горизонтального луча),
/// а `t` входа делится на горизонтальную длину. Берётся сначала ближний корень, затем дальний; корень принимается, когда `t > 0`
/// и точка по высоте строго внутри `(основание, основание + высота)`.
#[must_use]
pub fn ray_cylinder(
    centre: [f32; 3],
    height: f32,
    radius: f32,
    origin: [f32; 3],
    direction: [f32; 3],
) -> Option<CylinderHit> {
    let length =
        (direction[0] * direction[0] + direction[1] * direction[1] + direction[2] * direction[2])
            .sqrt();
    let scale = 1.0 / length;
    let (dx, dy, dz) = (
        direction[0] * scale,
        direction[1] * scale,
        direction[2] * scale,
    );
    let horizontal = (dx * dx + dy * dy).sqrt();
    // Проекция центра на горизонтальную часть луча (нормирована НЕ на `horizontal`: `{ДИЗ 0x4B02E0..0x4B030E}`).
    let along = (centre[0] - origin[0]) * dx + (centre[1] - origin[1]) * dy;
    let off_x = centre[0] - (origin[0] + dx * along);
    let off_y = centre[1] - (origin[1] + dy * along);
    let miss = (off_y * off_y + off_x * off_x).sqrt();
    if miss > radius {
        return None;
    }
    let along = along / horizontal;
    let half = (radius * radius - miss * miss).sqrt();
    let inside_height = |z: f32| z > centre[2] && centre[2] + height > z;
    let accept = |t: f32| -> Option<CylinderHit> {
        let point = [origin[0] + t * dx, origin[1] + t * dy, origin[2] + t * dz];
        if !(t > 0.0 && inside_height(point[2])) {
            return None;
        }
        let normal = [
            point[0] - centre[0],
            point[1] - centre[1],
            point[2] - centre[2],
        ];
        let norm = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
        let inv = 1.0 / norm;
        Some(CylinderHit {
            distance: t / length,
            point,
            normal: [normal[0] * inv, normal[1] * inv, normal[2] * inv],
        })
    };
    accept(along - half).or_else(|| accept(along + half))
}

/// Запись пула — один поставленный щит (`0x24` байта оригинала).
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedShield<V> {
    /// Точка, куда щит упал (`+0..8`): основание цилиндра.
    pub position: [f32; 3],
    /// Сколько ходов игрока осталось жить (`+12`, колонка `charge`).
    pub turns_left: i32,
    /// Радиус цилиндра (`+16`, колонка `range`).
    pub radius: f32,
    /// Имя системы эффекта (`+24`, колонка `effects_visuals`): им же отвечает исход `5`.
    pub effect: String,
    /// Ключ живого эффекта щита (`+20`).
    pub visual: V,
}

/// Пул щитов — `dword_70FBD8` (`sub_52BC60`): вектор указателей с пустыми гнёздами; новая запись садится в ПЕРВОЕ пустое.
#[derive(Debug, Clone, PartialEq)]
pub struct ShieldPool<V> {
    slots: Vec<Option<PlacedShield<V>>>,
}

impl<V> Default for ShieldPool<V> {
    fn default() -> Self {
        Self { slots: Vec::new() }
    }
}

impl<V> ShieldPool<V> {
    /// Поставить щит: первое пустое гнездо, иначе вектор растёт (`sub_52C8B0`, хвост `sub_578450` + повтор).
    pub fn place(&mut self, shield: PlacedShield<V>) {
        if let Some(free) = self.slots.iter_mut().find(|slot| slot.is_none()) {
            *free = Some(shield);
        } else {
            self.slots.push(Some(shield));
        }
    }

    /// Ход игрока (`sub_52C4C0`): счётчик каждой записи `-1`, дошедшая до нуля уходит; ключи ушедших — наружу (эффект надо остановить, `sub_546470`).
    pub fn tick_turn(&mut self) -> Vec<V> {
        let mut gone = Vec::new();
        for slot in &mut self.slots {
            let Some(shield) = slot.as_mut() else {
                continue;
            };
            shield.turns_left -= 1;
            if shield.turns_left <= 0 {
                if let Some(shield) = slot.take() {
                    gone.push(shield.visual);
                }
            }
        }
        gone
    }

    /// Убрать все записи (загрузка перезаписывает пул): ключи эффектов — наружу.
    pub fn clear(&mut self) -> Vec<V> {
        self.slots
            .drain(..)
            .flatten()
            .map(|shield| shield.visual)
            .collect()
    }

    /// Поставленные щиты в порядке гнёзд.
    pub fn iter(&self) -> impl Iterator<Item = &PlacedShield<V>> {
        self.slots.iter().flatten()
    }

    /// Сколько щитов стоит.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn len(&self) -> usize {
        self.iter().count()
    }

    /// Нет ни одного щита.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.iter().next().is_none()
    }

    /// Хвост `sub_5208F0` {ПСК sub_5208F0}: пуля, не несущая бита `4`, проверяется против КАЖДОГО щита по порядку гнёзд;
    /// попавший ПЕРЕЗАПИСЫВАЕТ исход без сравнения с расстоянием до других попаданий и без предела длины луча — побеждает последний.
    /// Ответ — попадание и щит, который его дал.
    #[must_use]
    pub fn ray_hit(
        &self,
        origin: [f32; 3],
        direction: [f32; 3],
    ) -> Option<(CylinderHit, &PlacedShield<V>)> {
        let mut found = None;
        for shield in self.iter() {
            if let Some(hit) = ray_cylinder(
                shield.position,
                CYLINDER_HEIGHT,
                shield.radius,
                origin,
                direction,
            ) {
                found = Some((hit, shield));
            }
        }
        found
    }
}

/// Запись пула брошенных камер — `AIUtilsDetail::CameraSpectator` (`sub_524950`, `0x34` байта): точка (`+12..20`), ходы жизни (`+24`, колонка `charge`),
/// радиус обзора (`+28`, колонка `range`), ключ живого эффекта (`+32`), имя эффекта (`+36`), сторона бросившего (`+48`).
#[derive(Debug, Clone, PartialEq)]
pub struct ThrownCamera<V> {
    /// Куда камера упала.
    pub position: [f32; 3],
    /// Сколько ходов игрока осталось жить.
    pub turns_left: i32,
    /// Радиус обзора по горизонтали.
    pub range: f32,
    /// Имя системы эффекта (`effects_visuals`).
    pub effect: String,
    /// Команда бросившего: камера не видит своих ({ПСК sub_527D20} слот 6: сторона цели равна `+48` — «не вижу»).
    pub team: String,
    /// Ключ живого эффекта (`+32`).
    pub visual: V,
}

impl<V> ThrownCamera<V> {
    /// Горизонтальная часть проверки `sub_527D20`: точка видна, пока `range² > dx² + dy²` (равенство — уже мимо).
    #[must_use]
    pub fn reaches(&self, point: [f32; 3]) -> bool {
        let (dx, dy) = (point[0] - self.position[0], point[1] - self.position[1]);
        self.range * self.range > dy * dy + dx * dx
    }

    /// Камера не смотрит на тело своей стороны.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn watches(&self, team: &str) -> bool {
        self.team != team
    }
}

/// Пул брошенных камер — `sub_52B800` (`logic_camera_pool`): гнёзда как у пула щитов, новая запись садится в первое пустое (`sub_52C680`).
#[derive(Debug, Clone, PartialEq)]
pub struct CameraPool<V> {
    slots: Vec<Option<ThrownCamera<V>>>,
}

impl<V> Default for CameraPool<V> {
    fn default() -> Self {
        Self { slots: Vec::new() }
    }
}

impl<V> CameraPool<V> {
    /// Поставить камеру: первое пустое гнездо, иначе вектор растёт (`sub_52C680`).
    pub fn place(&mut self, camera: ThrownCamera<V>) {
        if let Some(free) = self.slots.iter_mut().find(|slot| slot.is_none()) {
            *free = Some(camera);
        } else {
            self.slots.push(Some(camera));
        }
    }

    /// Ход игрока (`sub_52C460`): счётчик каждой записи `-1`, дошедшая до нуля уходит; ключи ушедших — наружу (эффект надо остановить).
    pub fn tick_turn(&mut self) -> Vec<V> {
        let mut gone = Vec::new();
        for slot in &mut self.slots {
            let Some(camera) = slot.as_mut() else {
                continue;
            };
            camera.turns_left -= 1;
            if camera.turns_left <= 0 {
                if let Some(camera) = slot.take() {
                    gone.push(camera.visual);
                }
            }
        }
        gone
    }

    /// Поставленные камеры в порядке гнёзд.
    pub fn iter(&self) -> impl Iterator<Item = &ThrownCamera<V>> {
        self.slots.iter().flatten()
    }

    /// Сколько камер лежит.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn len(&self) -> usize {
        self.iter().count()
    }

    /// Нет ни одной камеры.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.iter().next().is_none()
    }

    /// Убрать все записи (загрузка перезаписывает пул): ключи эффектов — наружу.
    pub fn clear(&mut self) -> Vec<V> {
        self.slots
            .drain(..)
            .flatten()
            .map(|camera| camera.visual)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shield(turns: i32, radius: f32, at: [f32; 3]) -> PlacedShield<u32> {
        PlacedShield {
            position: at,
            turns_left: turns,
            radius,
            effect: "spc_shield".to_owned(),
            visual: 7,
        }
    }

    #[test]
    fn a_horizontal_ray_enters_the_near_wall_of_the_cylinder() {
        let hit = ray_cylinder([10.0, 0.0, 0.0], 3.0, 1.0, [0.0, 0.0, 1.0], [1.0, 0.0, 0.0])
            .expect("hit");
        assert!((hit.distance - 9.0).abs() < 1e-4, "{hit:?}");
        assert!((hit.point[0] - 9.0).abs() < 1e-4);
        // Нормаль идёт от основания оси к точке: x отрицателен, z смотрит вверх (точка выше основания).
        assert!(hit.normal[0] < 0.0 && hit.normal[2] > 0.0);
    }

    #[test]
    fn a_ray_above_the_cylinder_or_wide_of_it_misses() {
        // Выше `основание + 3.0`.
        assert!(
            ray_cylinder([10.0, 0.0, 0.0], 3.0, 1.0, [0.0, 0.0, 3.5], [1.0, 0.0, 0.0]).is_none()
        );
        // Мимо по горизонтали.
        assert!(
            ray_cylinder([10.0, 2.0, 0.0], 3.0, 1.0, [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]).is_none()
        );
    }

    #[test]
    fn a_cylinder_behind_the_origin_is_not_hit() {
        assert!(ray_cylinder(
            [-10.0, 0.0, 0.0],
            3.0,
            1.0,
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 0.0]
        )
        .is_none());
    }

    #[test]
    fn a_ray_starting_inside_leaves_through_the_far_wall() {
        let hit = ray_cylinder([0.0, 0.0, 0.0], 3.0, 1.0, [0.2, 0.0, 1.0], [1.0, 0.0, 0.0])
            .expect("exit root");
        assert!(hit.point[0] > 0.9, "{hit:?}");
    }

    #[test]
    fn a_new_shield_takes_the_first_empty_slot() {
        let mut pool = ShieldPool::default();
        pool.place(shield(1, 1.0, [0.0; 3]));
        pool.place(shield(3, 1.0, [1.0, 0.0, 0.0]));
        assert_eq!(pool.tick_turn(), vec![7]);
        pool.place(shield(3, 1.0, [2.0, 0.0, 0.0]));
        let order: Vec<f32> = pool.iter().map(|s| s.position[0]).collect();
        // Освободившееся первое гнездо занято новой записью, не хвост.
        assert_eq!(order, vec![2.0, 1.0]);
    }

    #[test]
    fn a_shield_lives_exactly_its_charge_in_player_turns() {
        let mut pool = ShieldPool::default();
        pool.place(shield(3, 1.0, [0.0; 3]));
        assert!(pool.tick_turn().is_empty());
        assert!(pool.tick_turn().is_empty());
        assert_eq!(pool.len(), 1);
        assert_eq!(pool.tick_turn(), vec![7]);
        assert!(pool.is_empty());
    }

    #[test]
    fn the_last_shield_hit_wins_not_the_nearest() {
        let mut pool = ShieldPool::default();
        pool.place(shield(3, 1.0, [4.0, 0.0, 0.0]));
        pool.place(shield(3, 1.0, [12.0, 0.0, 0.0]));
        let (_, shield) = pool
            .ray_hit([0.0, 0.0, 1.0], [1.0, 0.0, 0.0])
            .expect("both stand in line");
        assert!((shield.position[0] - 12.0).abs() < f32::EPSILON);
    }
}
