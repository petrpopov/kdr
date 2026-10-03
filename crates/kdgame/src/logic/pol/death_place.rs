//! Где погибло каждое именованное тело — четвёртая хеш-карта `PoL::TaskDatabase` по `+0x3C`.
//!
//! # Что это закрывает
//!
//! `camfocus(X)` разрешает цель тремя способами, второй (`sub_5C6A10` → `sub_5CF450`) читает карту
//! `имя → три float`, писателя которой рекон не находил (искали файл данных; `sscene_obj.txt`
//! исключён). Это не файл: **это реестр мест смерти, и пишет его только эмиттер смерти.** ДОКАЗАНО
//! ДИЗАССЕМБЛЕРОМ, оба конца одного поля:
//!
//! ```asm
//! ; the reader -- PoL::CameraFocusAct::start's second resolution step, sub_5CF450
//! 0x5cf456  83c13c        add ecx, 0x3c                  ; the map at TaskDatabase + 0x3C
//! 0x5cf459  e852bfffff    call 0x5cb3b0                  ; hash-find by the act's argument
//! 0x5cf46a  8b4210        mov eax, dword ptr [edx + 0x10] ; node+16/+20/+24 = the three floats
//!
//! ; the writer -- sub_5D0020, the death emitter, the SAME field
//! 0x5d00e9  e8a268f7ff    call 0x546990                  ; the victim's position
//! 0x5d00f4  e897d1ffff    call 0x5cd290                  ; pair{victim sys_id, position}
//! 0x5d0143  8d4b3c        lea ecx, [ebx + 0x3c]          ; the map at TaskDatabase + 0x3C
//! 0x5d0146  e885f7ffff    call 0x5cf8d0                  ; insert it
//! ```
//!
//! `[ПСК]` форма вокруг: узел 28 байт (`sub_5CEBE0`: `allocate(28)` = `next` + 12-байтный ключ
//! `basic_string` + три float), ключ — третья строка записи, `sys_id` ЖЕРТВЫ (тот же ключ у
//! `on_kill` и `on_dead`), позиция — `sub_546990` сущности жертвы. ⇒ **`camfocus(motty)` после
//! смерти `motty` летит к месту, где он упал**: первый шаг спрашивает реестр сущностей, а там его
//! уже нет.
//!
//! # Две легко теряемые детали оригинала
//!
//! * **Побеждает ПЕРВАЯ смерть под именем.** `sub_5CF8D0` — вставка-если-нет: если цепочка уже
//!   держит ключ, возвращает тот узел и пишет `0` в `bool` пары, float не трогает. Два тела с одним
//!   `sys_id` оставляют РАНЬШЕ упавшее место.
//! * **Смерть без имени жертвы ничего не пишет**: вставка внутри `if (!record.victim.empty())`
//!   (`[ПСК]` `sub_5D0020`).
//!
//! # Почему свой thread-local, а не поле `PolRuntime`
//!
//! В оригинале эта карта и шина сигналов — один объект (`dword_711344`). В порту нельзя:
//! [`super::runtime::with`] держит свой `RefCell` занятым весь тик, а читатель —
//! [`crate::level::scene::GameScene`] — достигается ИЗНУТРИ этого тика (там работает `camfocus`);
//! второй `borrow` той же ячейки — паника (тот же приём, что в [`crate::logic::campaign`]). ⚠️
//! **Никто её не чистит, и это поведение оригинала**: синглтон живёт весь запуск, точка с одной
//! карты отвечает и на следующей. [`reset`] — для «новой игры» и тестов.

use std::cell::RefCell;
use std::collections::HashMap;

/// Карта `sys_id` → где тело погибло (мировые координаты) ≙ `PoL::TaskDatabase + 0x3C`,
/// `hash_map<string, vector3>` на 100 корзин (`sub_5CDE30`: `sub_5CD360(this + 60, 100, …)`).
#[derive(Debug, Clone, Default)]
pub struct DeathPlaces {
    by_sys_id: HashMap<String, [f32; 3]>,
}

impl DeathPlaces {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// ≙ `sub_5CF8D0(db + 0x3C, out, pair{sys_id, position})` — запомнить, где упал `sys_id`.
    /// Вставка-если-нет, как хеш-вставка оригинала: остаётся первая смерть под именем;
    /// пустое имя не пишет ничего (`if (!victim.empty())` в начале эмиттера). Отвечает, была ли
    /// запись именно этим вызовом (`bool` половина `pair<iterator, bool>`).
    pub fn record(&mut self, sys_id: &str, position: [f32; 3]) -> bool {
        if sys_id.is_empty() || !position.iter().all(|value| value.is_finite()) {
            return false;
        }
        let vacant = !self.by_sys_id.contains_key(sys_id);
        self.by_sys_id.entry(sys_id.to_owned()).or_insert(position);
        vacant
    }

    /// ≙ `sub_5CF450(db + 0x3C, name, out)` — три float узла `+16/+20/+24` или ничего.
    #[must_use]
    pub fn of(&self, sys_id: &str) -> Option<[f32; 3]> {
        self.by_sys_id.get(sys_id).copied()
    }

    #[must_use]
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.by_sys_id.len()
    }

    #[must_use]
    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.by_sys_id.is_empty()
    }
}

thread_local! {
    /// ≙ поле `+0x3C` синглтона `dword_711344`; на ПОТОК по причинам [`super::runtime`].
    static PLACES: RefCell<DeathPlaces> = RefCell::new(DeathPlaces::new());
}

/// Запомнить, где погиб `sys_id`; зовёт [`super::runtime::PolRuntime::body_died`] из того же
/// эмиттера, что `on_kill`/`on_dead` (там и пишет оригинал).
pub fn record(sys_id: &str, position: [f32; 3]) -> bool {
    PLACES.with(|cell| cell.borrow_mut().record(sys_id, position))
}

/// Где погиб `sys_id`, если погиб — второй из трёх шагов разрешения `camfocus`.
#[must_use]
pub fn of(sys_id: &str) -> Option<[f32; 3]> {
    PLACES.with(|cell| cell.borrow().of(sys_id))
}

/// Прочитать весь реестр — диагностический шов и опора тестов.
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub fn peek<R>(body: impl FnOnce(&DeathPlaces) -> R) -> R {
    PLACES.with(|cell| body(&cell.borrow()))
}

/// Забыть все места смерти — «новая игра» и старт тестов.
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub fn reset() {
    PLACES.with(|cell| *cell.borrow_mut() = DeathPlaces::new());
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Побеждает первая смерть под именем (`sub_5CF8D0` — вставка-если-нет): второй с тем же
    /// `sys_id` точку не двигает.
    #[test]
    fn the_first_death_under_a_name_wins() {
        let mut places = DeathPlaces::new();
        assert!(places.record("motty", [1.0, 2.0, 3.0]));
        assert!(!places.record("motty", [90.0, 90.0, 90.0]));
        assert_eq!(places.of("motty"), Some([1.0, 2.0, 3.0]));
        assert_eq!(places.len(), 1);
    }

    /// Смерть без имени жертвы ничего не пишет (`if (!record.victim.empty())`).
    #[test]
    fn a_nameless_death_records_nothing() {
        let mut places = DeathPlaces::new();
        assert!(!places.record("", [1.0, 2.0, 3.0]));
        assert!(places.is_empty());
    }

    /// Нефинитная позиция тела не должна отравить камеру NaN-целью (охраны у оригинала нет; иначе
    /// `Camera::focus_on` получил бы NaN и вид пропал бы).
    #[test]
    fn a_non_finite_position_is_refused() {
        let mut places = DeathPlaces::new();
        assert!(!places.record("lor", [f32::NAN, 0.0, 0.0]));
        assert_eq!(places.of("lor"), None);
    }

    #[test]
    fn a_name_that_never_died_has_no_place() {
        let places = DeathPlaces::new();
        assert_eq!(places.of("bartolomiu"), None);
    }
}
