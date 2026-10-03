//! Куда ходит ГРАЖДАНСКИЙ: `CheckPoints` и два его поставляемых подкласса.
//!
//! Гражданский узел не патрулирует, как враг. `CivilianNode` строится фабрикой гражданских (`sub_5526E0`, заметка разведки по адресу) с объектом `CheckPoints`, отвечающим «следующее место, где встать»; подкласс решает ячейка `type` в `ai.txt`:
//!
//! | ячейка `ai.txt` | объект | строит |
//! |---|---|---|
//! | `setednpc(<name>)` | `SimpleCheckPoints` | `sub_522150` |
//! | `randomNPC(<n>)` | `CircleCheckPoints` | `sub_5221F0` |
//! | `bus(<name>)` | `SimpleBusRoute` | `sub_5220D0` |
//!
//! ⚠️ **Это исправляет давнюю заметку проекта.** Заметка по `0x5A13D0` говорила, что `SimpleCheckPoints`/`CircleCheckPoints` строятся «из аргумента `bus(<name>)`». Нет: `bus` строит `SimpleBusRoute`, третий класс. `CircleCheckPoints` — это `randomNPC(<n>)`, а аргумент, который пишут поставляемые строки `h_house` (`randomNPC(4)`), — это `n`.
//!
//! Смоделирован только круг. `setednpc` называет маршрут, написанный где-то ещё в данных, и ни одна поставляемая строка `h_house` его не использует; `bus` — маршрут машины. Оба оставлены, а не угаданы.

use serde::{Deserialize, Serialize};

use super::rng::Lehmer;

/// Что заполняет слот 3 `CheckPoints` (`vtable +12`): **ЧЕТЫРЕ поля, не два**.
///
/// ДОКАЗАНО ДИЗАССЕМБЛЕРОМ по раскладке стека единственного вызывающего, читающего все, `sub_598A00` (`CivilianNode`, состояние `5`):
///
/// ```asm
/// 0x00598a25  mov  byte ptr [ebp - 0xc], 0     ; the wait flag, zeroed BEFORE the call
/// 0x00598a2f  call dword ptr [edx + 0xc]       ; CheckPoints slot 3, handed [ebp-0x18]
/// ...          [ebp-0x18] = x, [ebp-0x14] = y, [ebp-0x10] = facing, [ebp-0xc] = wait
/// 0x00598a69  cmp  byte ptr [ebp - 0xc], 0     ; ...and read back afterwards
/// ```
///
/// ⚠️ **`wait` решает, остановится ли гражданский по прибытии вообще**, а [`CirclePoints`] его не ставит: `sub_522F60`, собственный слот 3 круга, — три dword-записи в `[ebp-0x18]`, `[ebp-0x14]` и `[ebp-0x10]`, до `[ebp-0xc]` не доходит. Поэтому код паузы `CivilianNode` в состояниях `5` и `2` живой и верный,
/// а на 144 поставляемых размещениях `randomNPC(<n>)` сработать не может. Его включает МАРШРУТ (`setednpc`, `bus`), а не узел.
///
/// Это исправляет раннее чтение проекта, где счётчик паузы «стоял за невозможным условием»: про поставляемое поведение верно, про причину нет, а значит неверно для любой карты с авторским маршрутом.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CheckPoint {
    /// `[ebp-0x18]` / `[ebp-0x14]`: клетка, на которую встать, как INDEX гекса, на котором говорит весь порт, а не пара `(x, y)` движка. Конверсия — дело владельца сетки; узел только передаёт.
    pub cell: usize,
    /// `[ebp-0x10]`: курс, в который надо встать лицом, передаётся прямо в `sub_5AE170`.
    pub facing_radians: f32,
    /// `[ebp-0xc]`: «остановись, когда придёшь». Для [`CirclePoints`] всегда `false` (док типа).
    pub wait: bool,
}

/// `CircleCheckPoints`: объект за `randomNPC(<n>)`.
///
/// В оригинале тридцать два байта (`sub_5221F0` выделяет `0x20`): `+4` курс, `+8/+12` текущая точка, `+16/+20` базовая клетка, `+24` непрочитанный скаляр, `+28` `n` из токена.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CirclePoints {
    /// `+16/+20`: клетка, на которой создано тело. Каждая точка берётся относительно ЕЁ, а не того места, куда тело дошло: это держит гражданского у собственного дома.
    pub base: (usize, usize),
    /// `+28`: аргумент токена. `randomNPC(4)` даёт `4`.
    pub spread: i32,
}

/// Что дал один розыгрыш: клетка и курс.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CirclePoint {
    pub cell: (usize, usize),
    /// `+4`: свежий равномерный угол в `[0, 2pi]`. Движок разыгрывает курс вместе с точкой: гражданский не идёт куда-то и не продолжает глядеть назад, откуда пришёл.
    pub facing_radians: f32,
}

impl CirclePoint {
    /// Разыгранная точка четырьмя полями, что отдаёт слот 3 `CheckPoints` ([`CheckPoint`]). `cell` — [`Self::cell`], уже разрешённая против сетки её владельцем.
    ///
    /// `wait` равно `false`, и это ответ дизассемблера, а не заглушка: `sub_522F60` (слот 3 круга) пишет три dword и не трогает байт флага, обнулённый вызывающим.
    #[must_use]
    pub fn as_check_point(self, cell: usize) -> CheckPoint {
        CheckPoint {
            cell,
            facing_radians: self.facing_radians,
            wait: false,
        }
    }
}

/// `2 * pi` как пишет оригинал: литерал `6.2831855f` в `sub_523EF0`, ближайший к `2pi` `f32` (`std::f32::consts::TAU` дал бы те же биты; литерал оставлен, чтобы совпадать с воспроизводимым листингом).
pub const TWO_PI: f32 = 6.283_185_5;

impl CirclePoints {
    #[must_use]
    pub fn new(base: (usize, usize), spread: i32) -> Self {
        Self { base, spread }
    }

    /// Разыграть следующую точку: `sub_523EF0` (`CircleCheckPoints`, vtable `0x690AFC`, слот 5); всё тело:
    ///
    /// ```text
    /// while (1) {
    ///     dx = sub_510C20(n + 1);                  // integer draw over [0, n]
    ///     dy = sub_510C20(n + 1);
    ///     if (sub_510BE0() > 0.5) dx = -dx;        // a REAL draw decides each sign
    ///     x = base_x + dx;
    ///     if (sub_510BE0() > 0.5) dy = -dy;
    ///     y = base_y + dy;
    ///     if (0 <= x < width && 0 <= y < height) break;
    /// }
    /// facing = sub_510BE0() * 6.2831855;
    /// ```
    ///
    /// Три вещи легко потерять, и они воспроизведены буквально:
    ///
    /// * целый розыгрыш по `n + 1`, так что смещение достигает `n` ВКЛЮЧИТЕЛЬНО и `0` — законный розыгрыш: гражданскому можно выбрать клетку, на которой он уже стоит;
    /// * оба целых розыгрыша идут ДО обоих розыгрышей знака: порядок ГСЧ `int, int, real, real`, затем ещё один `real` на курс. Перемешивание дало бы столь же правдоподобные точки и рассинхронизировало бы поток с оригиналом;
    /// * цикл проверяет **только границы карты**, никогда проходимость. Непроходимая точка не отвергается здесь, а позже: маршрут возвращается пустым.
    ///
    /// `width`/`height` — сетки; тело с базой вне них зациклилось бы в оригинале навсегда, здесь возвращается `None` вместо зависания (на данных невозможно: база — клетка размещения, но зависанием стать не должно).
    #[must_use]
    pub fn draw(&self, width: usize, height: usize, rng: &mut Lehmer) -> Option<CirclePoint> {
        if width == 0 || height == 0 {
            return None;
        }
        // У `while (1)` оригинала на данных провала нет. Порт его ограничивает: база дальше `spread` за картой (через загрузчик недостижимо, через тест или будущий вызов возможно) сообщает неудачу, а не крутится вечно.
        const MAX_ATTEMPTS: u32 = 1024;

        let span = u32::try_from(self.spread.max(0)).unwrap_or(0) + 1;
        for _ in 0..MAX_ATTEMPTS {
            let dx = i64::from(rng.next_below(span));
            let dy = i64::from(rng.next_below(span));
            let dx = if rng.next_f32() > 0.5 { -dx } else { dx };
            let x = self.base.0 as i64 + dx;
            let dy = if rng.next_f32() > 0.5 { -dy } else { dy };
            let y = self.base.1 as i64 + dy;

            if x >= 0 && x < width as i64 && y >= 0 && y < height as i64 {
                return Some(CirclePoint {
                    #[expect(
                        clippy::cast_sign_loss,
                        reason = "both are bounds-checked non-negative just above"
                    )]
                    cell: (x as usize, y as usize),
                    facing_radians: rng.next_f32() * TWO_PI,
                });
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rng() -> Lehmer {
        Lehmer::new(1)
    }

    /// Каждая разыгранная клетка внутри квадрата `+-spread` вокруг базы: вся суть `randomNPC(<n>)` и причина, почему гражданский в оригинале держится у своего дома, а не пересекает карту.
    #[test]
    fn every_point_lands_inside_the_square_of_plus_minus_spread() {
        let points = CirclePoints::new((30, 30), 4);
        let mut rng = rng();
        for _ in 0..500 {
            let drawn = points.draw(57, 77, &mut rng).expect("a point");
            let dx = drawn.cell.0.abs_diff(30);
            let dy = drawn.cell.1.abs_diff(30);
            assert!(dx <= 4, "x offset {dx} escaped the square");
            assert!(dy <= 4, "y offset {dy} escaped the square");
        }
    }

    /// Целый розыгрыш по `n + 1`, так что смещение ДОСТИГАЕТ `n`. Розыгрыш по `n` обрезал бы квадрат на клетку в каждую сторону, и проверка границ этого не заметит.
    #[test]
    fn the_offset_reaches_spread_inclusive_and_can_also_be_zero() {
        let points = CirclePoints::new((30, 30), 4);
        let mut rng = rng();
        let mut saw_full_reach = false;
        let mut saw_zero = false;
        for _ in 0..2000 {
            let drawn = points.draw(57, 77, &mut rng).expect("a point");
            let dx = drawn.cell.0.abs_diff(30);
            if dx == 4 {
                saw_full_reach = true;
            }
            if drawn.cell == (30, 30) {
                saw_zero = true;
            }
        }
        assert!(saw_full_reach, "the offset never reached `spread` itself");
        assert!(
            saw_zero,
            "the body was never allowed to stay on its own cell"
        );
    }

    /// `spread` ноль: вырожденный случай, которого нет в данных, но парсер его принимает: тело может разыграть только свою клетку.
    #[test]
    fn a_spread_of_zero_pins_the_body_to_its_base() {
        let points = CirclePoints::new((10, 10), 0);
        let mut rng = rng();
        for _ in 0..50 {
            assert_eq!(
                points.draw(57, 77, &mut rng).expect("a point").cell,
                (10, 10)
            );
        }
    }

    /// База ровно в углу всё равно разыгрывает: смещения, выходящие за карту, отвергаются и перебрасываются, что делает `while (1)` оригинала.
    #[test]
    fn a_base_in_the_corner_only_ever_draws_cells_on_the_map() {
        let points = CirclePoints::new((0, 0), 4);
        let mut rng = rng();
        for _ in 0..300 {
            let drawn = points.draw(57, 77, &mut rng).expect("a point");
            assert!(drawn.cell.0 < 57 && drawn.cell.1 < 77);
        }
    }

    /// Курс — свежий равномерный угол по всему кругу, а не остаток ходьбы.
    #[test]
    fn the_facing_is_drawn_over_the_whole_circle() {
        let points = CirclePoints::new((30, 30), 4);
        let mut rng = rng();
        let mut lowest = f32::MAX;
        let mut highest = f32::MIN;
        for _ in 0..500 {
            let facing = points
                .draw(57, 77, &mut rng)
                .expect("a point")
                .facing_radians;
            assert!((0.0..=TWO_PI).contains(&facing), "{facing} left [0, 2pi]");
            lowest = lowest.min(facing);
            highest = highest.max(facing);
        }
        // Достигаются оба конца круга, так что это не константа и не четверть оборота, случайно остающаяся в диапазоне.
        assert!(lowest < 0.5, "never drew a small angle: {lowest}");
        assert!(
            highest > TWO_PI - 0.5,
            "never drew a large angle: {highest}"
        );
    }

    /// Порядок ГСЧ `int, int, real, real`, затем курс: пять розыгрышей на удачную попытку. Закреплён против ручного прогона того же генератора, чтобы правка, перемешивающая знаки с целыми розыгрышами (столь же правдоподобные точки), падала здесь.
    #[test]
    fn one_successful_draw_consumes_exactly_five_values_in_the_engines_order() {
        let points = CirclePoints::new((30, 30), 4);

        let mut rng = rng();
        let drawn = points.draw(57, 77, &mut rng).expect("a point");

        let mut hand = Lehmer::new(1);
        let dx = i64::from(hand.next_below(5));
        let dy = i64::from(hand.next_below(5));
        let dx = if hand.next_f32() > 0.5 { -dx } else { dx };
        let dy = if hand.next_f32() > 0.5 { -dy } else { dy };
        let facing = hand.next_f32() * TWO_PI;

        assert_eq!(
            drawn.cell,
            ((30 + dx) as usize, (30 + dy) as usize),
            "the two integer draws must both come before either sign draw"
        );
        assert_eq!(drawn.facing_radians, facing);
    }

    /// База далеко за картой не может повесить игру, чего не избежал бы неограниченный `while (1)` оригинала.
    #[test]
    fn an_unreachable_base_reports_failure_instead_of_spinning() {
        let points = CirclePoints::new((10_000, 10_000), 1);
        assert!(points.draw(57, 77, &mut rng()).is_none());
        // Нулевая сетка — другой путь внутрь.
        assert!(CirclePoints::new((0, 0), 4)
            .draw(0, 0, &mut rng())
            .is_none());
    }
}
