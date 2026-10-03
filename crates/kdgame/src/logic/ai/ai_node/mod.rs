//! Лист дерева поведения: узел и ЕСТЬ автомат состояний, `sub_59CCE0`.
//!
//! Ход стороны ИИ — один тик корня дерева (`sub_557040`, корень в `ComputerPlayer+12`); тик
//! возвращает долю завершения для полосы прогресса (лист весит `1.0`, `SubteamNode` — сумму детей).
//!
//! # Контракт драйвера
//!
//! ```text
//! done = 0.0
//! if previous action is still playing (sub_5B8750): return done      -- no switch at all
//! if NOT in combat (sub_5C3800 != 0): report the turn played out, return 1.0
//! loop:
//!     match state:                                   -- the node's own field, +0x28
//!         0..=5 -> keep = handler()                  -- handler returns a bool
//!         7     -> if the sub-machine finished, state = 3; leave the loop IMMEDIATELY,
//!                  without consulting `keep`
//!         _     -> leave the loop, `keep` unchanged
//!     if keep { continue }                           -- a true answer re-dispatches THIS FRAME
//! finish: sub_5B8160 decides the fraction, return it
//! ```
//!
//! * **Доля бинарна**: `sub_5B8160` даёт `1.0`, когда фаза узла `3` или источник списка исчерпан,
//!   иначе `0.0`;
//! * **только `thinkAttack` возвращает true**: атака разрешается и в том же кадре продолжает
//!   машину;
//! * вне боя лист не думает вовсе, объявляет ход потраченным и возвращает `1.0`.
//!
//! # Шесть состояний и куда они ведут
//!
//! Имена движка: он их печатает (`|F|thinkBase:` и так далее).
//!
//! | состояние | идёт в | когда |
//! |---|---|---|
//! | `thinkBase` | `WeaponSearch` | нет пригодного оружия |
//! | | `Attack` | цель найдена |
//! | | `KitTake` (7) | на узле припаркована клетка предмета (строки обработчика `sub_5B8230` называют аптечку) |
//! | | само себя | иначе, просит повтор |
//! | `thinkLookRound` | `Attack` | цель найдена |
//! | | `Base` | трёхшаговый обзор кончен |
//! | | само себя | обзор идёт |
//! | `thinkAttack` | `WeaponSearch` | оружие перестало быть пригодным |
//! | | `Return2Base` | цели нет («врагов нет - на базу») и БОЛЬШЕ НИЧЕГО |
//! | | само себя | сработало прерывание: код решает фазу, не состояние |
//! | | само себя | ещё поворачивается на цель: ЕДИНСТВЕННЫЙ обработчик, перезапускающий диспетч |
//! | `thinkReturn2Base` | `Base` | дошёл домой или не осталось маршрута |
//! | | само себя | ещё идёт |
//! | `thinkWeaponSearch` | `WeaponTake` | место оружия известно И маршрут построен |
//! | | само себя | иначе |
//! | `thinkWeaponTake` | `Return2Base` | взял, потерял или нет маршрута |
//! | | само себя | ещё подходит |
//!
//! Поле ПРЕРЫВАНИЯ (`+0x24`) несёт КОД, а не флаг; `thinkAttack` ветвится по нему: `7` кончает ход
//! там, где стоит тело, `4`/`5` ретейкают ход с начала, `1` кладёт цель в список игнора и решает
//! заново в том же кадре ([`crate::logic::activity::Interrupt`], `tick_attack`; `sub_59CEB0`). Это
//! не поле состояния (`+0x28`): общая `7` — совпадение, смешать значило бы слить две машины.
//!
//! # Что делает модуль и чего нет
//!
//! Воспроизведены ДИСПЕТЧ и ПЕРЕХОДЫ; тела состояний — заглушки с условиями переходов как входами
//! (что состояние делает с миром, лезет в подсистемы, которых у порта нет или не связанных с ИИ).
//! Уровень доказательства: псевдокод декомпилятора, не дизассемблер: заметка по `0x59CCE0` имеет
//! статус `partial` (шесть тел прочитаны, ни одно не сверено с потоком инструкций, углы обзора
//! тоже); писатель значения `7` поля состояния не найден.

use crate::logic::activity::{Interrupt, TurnPhase};
use crate::logic::movepoints::Gait;
use serde::{Deserialize, Serialize};

mod assault;
mod civilian;
#[cfg(test)]
#[path = "tests/civilian_tests.rs"]
mod civilian_tests;
mod hex_comparator;
mod inputs;
mod leaf;
mod patrol;
#[cfg(test)]
mod tests;

pub use self::assault::*;
pub use self::civilian::*;
pub use self::hex_comparator::*;
pub use self::inputs::*;
pub use self::leaf::*;
pub use self::patrol::*;

/// Значение прерывания, с которым оригинал сверяет собственное поле прерывания.
pub const INTERRUPT_VALUE: i32 = 7;

/// Сколько раз `Base` повторяет, прежде чем сдаться и оглядеться.
///
/// `FixedEnemyNode::thinkBase` (`sub_59D950`), дизассемблер:
///
/// ```asm
/// 0x0059df68  inc  dword ptr [edi + 0x38]
/// 0x0059df6b  mov  eax, dword ptr [edi + 0x38]
/// 0x0059df71  cmp  eax, dword ptr [0x697c28]
/// 0x0059df77  jge  0x59dfcb
/// ```
///
/// dword в `0x697c28` — `03 00 00 00`: операнд памяти, не непосредственное, как печатает Hex-Rays;
/// [`ASSAULT_RETRY_LIMIT`] — ДРУГОЙ dword с ДРУГИМ значением.
pub const RETRY_LIMIT: u32 = 3;

/// Тот же счётчик для `AssaultEnemyNode::thinkFixed` (`sub_5A6650`), и это **не то же число**.
///
/// ```asm
/// 0x005a6931  inc  dword ptr [esi + 0x2c]
/// 0x005a6934  mov  eax, dword ptr [esi + 0x2c]
/// 0x005a693a  cmp  eax, dword ptr [0x697c40]
/// 0x005a6940  jge  0x5a6990
/// ```
///
/// dword в `0x697c40` — `02 00 00 00`. Оба сначала инкрементируют и сравнивают новое значение:
/// `fixed` стоит два хода и обозревает на третьем, `assault` стоит ОДИН и обозревает на втором.
/// Hex-Rays печатает оба порога непосредственными (`>= 3`, `>= 2`) и прячет, что каждый — отдельный
/// dword `.rdata`.
pub const ASSAULT_RETRY_LIMIT: u32 = 2;

/// Значение шага, на котором обзор кончен. Поле идёт `0 -> 1 -> 2` и уходит в `Base`, прочитав `2`: обзор стоит три тика, а не четыре.
pub const LOOK_STEPS: u32 = 2;

/// СОБСТВЕННАЯ граница порта на число перезапусков диспетча за кадр. У оригинала её нет.
pub const MAX_STEPS_PER_FRAME: u32 = 32;

/// Сколько клеток может держать список игнора одного узла. У оригинала список — `std::set` (`this+88` у `FixedEnemyNode`, `this+120` у `AssaultEnemyNode`) без границы; сторона не увидит врагов больше, чем породил уровень, так что граница про память, а не про поведение.
pub const IGNORED_TARGETS_CAP: usize = 16;

/// Дальность «слуха» группы в `sub_596A40(group, self, 0, &enemy, range)`: на сколько юнитов расходится «я увидел врага!». У КАЖДОГО класса своя константа в своём обработчике, это не один общий параметр:
///
/// * `34.0` — `FixedEnemyNode::thinkBase`, `[ДИЗ 0x697c20: movss xmm0, [0x697c20]]`, байты `00 00 08 42` = `34.0f` (кэш-аннотация 5A13D0, обе константы сверены байтами образа);
/// * [`AI_ALERT_RANGE_ASSAULT`] (`22.0`) — штурмовик и патруль.
pub const AI_ALERT_RANGE_FIXED: f32 = 34.0;

/// `22.0` у штурмового класса (`0x697c3c`, `00 00 b0 41`: thinkFixed/thinkLookRound/thinkPursuit) и у патрульного (`0x697c30`: thinkPatrol, а также ветки «я увидел врага!» thinkThingTake/thinkCure/thinkPursuit). Гвардия слышит дальше всех: стоит на посту и потому держит большую связь.
pub const AI_ALERT_RANGE_ASSAULT: f32 = 22.0;
