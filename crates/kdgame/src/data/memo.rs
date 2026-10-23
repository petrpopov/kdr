//! Кеш на весь запуск при [`super::Assets`]: разобранное один раз раздаётся через `Arc` всем загрузкам уровней и рабочим потокам.
//!
//! Кеш живёт внутри `Assets`, а `Assets` пересоздаётся при смене мода и игры, поэтому отдельного сброса нет: новый `Assets` — пустой кеш. Значение кладётся по паре «тип + ключ» (ключ — нормализованный путь файла или имя таблицы); один и тот же путь, прочитанный как разные типы, не путается.
//!
//! Замок на время вычисления НЕ держится: вычисление может само ходить в кеш (разбор шейдера просит текстуру), а два потока, запросившие один ключ одновременно, просто посчитают дважды — побеждает первый вставленный, второй получает его же `Arc`.

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

/// Потолок веса «тяжёлых» записей (декодированные текстуры), байты: за запуск их набирается больше, чем стоит держать.
const HEAVY_BUDGET: usize = 512 * 1024 * 1024;

/// Типизированный кеш «ключ → `Arc<T>`».
#[derive(Default)]
pub struct Memo {
    entries: Mutex<HashMap<(TypeId, String), Arc<dyn Any + Send + Sync>>>,
    heavy: Mutex<Heavy>,
}

/// Тяжёлые записи с общим потолком веса: переполнение сбрасывает ВСЁ разом — просто и предсказуемо.
#[derive(Default)]
struct Heavy {
    bytes: usize,
    entries: HashMap<(TypeId, String), Arc<dyn Any + Send + Sync>>,
}

impl Memo {
    /// Значение типа `T` по ключу; нет — считает `make` вне замка и запоминает.
    pub fn get_or_make<T, F>(&self, key: &str, make: F) -> Arc<T>
    where
        T: Any + Send + Sync,
        F: FnOnce() -> T,
    {
        if let Some(found) = self.get::<T>(key) {
            return found;
        }
        let made: Arc<dyn Any + Send + Sync> = Arc::new(make());
        let mut entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        let slot = entries
            .entry((TypeId::of::<T>(), key.to_owned()))
            .or_insert(made);
        Arc::clone(slot)
            .downcast::<T>()
            .unwrap_or_else(|_| unreachable!("ключ включает TypeId"))
    }

    /// Тяжёлая запись по ключу (см. [`Self::put_heavy`]).
    pub fn get_heavy<T: Any + Send + Sync>(&self, key: &str) -> Option<Arc<T>> {
        let heavy = self.heavy.lock().unwrap_or_else(PoisonError::into_inner);
        heavy
            .entries
            .get(&(TypeId::of::<T>(), key.to_owned()))
            .map(|value| {
                Arc::clone(value)
                    .downcast::<T>()
                    .unwrap_or_else(|_| unreachable!("ключ включает TypeId"))
            })
    }

    /// Запоминает тяжёлую запись весом `weight` байт; не влезла в потолок — сначала выбрасывает все прежние тяжёлые. Лежащий ключ не перезаписывается.
    pub fn put_heavy<T: Any + Send + Sync>(&self, key: &str, value: Arc<T>, weight: usize) {
        let mut heavy = self.heavy.lock().unwrap_or_else(PoisonError::into_inner);
        let key = (TypeId::of::<T>(), key.to_owned());
        if heavy.entries.contains_key(&key) {
            return;
        }
        if heavy.bytes.saturating_add(weight) > HEAVY_BUDGET {
            heavy.entries.clear();
            heavy.bytes = 0;
        }
        heavy.bytes += weight;
        heavy.entries.insert(key, value);
    }

    /// Уже запомненное значение, без вычисления.
    pub fn get<T: Any + Send + Sync>(&self, key: &str) -> Option<Arc<T>> {
        let entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        entries
            .get(&(TypeId::of::<T>(), key.to_owned()))
            .map(|value| {
                Arc::clone(value)
                    .downcast::<T>()
                    .unwrap_or_else(|_| unreachable!("ключ включает TypeId"))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memo_computes_once_per_type_and_key() {
        let memo = Memo::default();
        let first = memo.get_or_make("a", || 5_u32);
        let second = memo.get_or_make("a", || 6_u32);
        assert!(Arc::ptr_eq(&first, &second));
        assert_eq!(*second, 5);
        // Другой тип под тем же ключом — отдельная запись.
        assert_eq!(*memo.get_or_make("a", || "x"), "x");
    }
}
