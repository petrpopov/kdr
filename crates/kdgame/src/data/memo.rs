//! Кеш на весь запуск при [`super::Assets`]: разобранное один раз раздаётся через `Arc` всем загрузкам уровней и рабочим потокам.
//!
//! Кеш живёт внутри `Assets`, а `Assets` пересоздаётся при смене мода и игры, поэтому отдельного сброса нет: новый `Assets` — пустой кеш. Значение кладётся по паре «тип + ключ» (ключ — нормализованный путь файла или имя таблицы); один и тот же путь, прочитанный как разные типы, не путается.
//!
//! Замок на время вычисления НЕ держится: вычисление может само ходить в кеш (разбор шейдера просит текстуру), а два потока, запросившие один ключ одновременно, просто посчитают дважды — побеждает первый вставленный, второй получает его же `Arc`.

use std::any::{Any, TypeId};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

type Key = (TypeId, String);
type Erased = Arc<dyn Any + Send + Sync>;
type HeavyFlight = Arc<OnceLock<Option<Erased>>>;

/// Потолок веса «тяжёлых» записей (декодированные текстуры), байты: за запуск их набирается больше, чем стоит держать.
const HEAVY_BUDGET: usize = 512 * 1024 * 1024;

/// Типизированный кеш «ключ → `Arc<T>`».
#[derive(Default)]
pub struct Memo {
    entries: Mutex<HashMap<Key, Erased>>,
    heavy: Mutex<Heavy>,
    heavy_pending: Mutex<HashMap<Key, HeavyFlight>>,
}

/// Тяжёлые записи с общим потолком веса. Прочитанные записи получают второй шанс
/// при вытеснении: очередь обходится лишь при переполнении, на попадании меняется один бит.
#[derive(Default)]
struct Heavy {
    bytes: usize,
    entries: HashMap<Key, HeavyEntry>,
    eviction: VecDeque<Key>,
}

struct HeavyEntry {
    value: Erased,
    weight: usize,
    used: bool,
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
        let mut heavy = self.heavy.lock().unwrap_or_else(PoisonError::into_inner);
        heavy
            .entries
            .get_mut(&(TypeId::of::<T>(), key.to_owned()))
            .map(|entry| {
                entry.used = true;
                Arc::clone(&entry.value)
                    .downcast::<T>()
                    .unwrap_or_else(|_| unreachable!("ключ включает TypeId"))
            })
    }

    /// Запоминает тяжёлую запись и при необходимости освобождает вес старых. Сверхбюджетную
    /// запись не удерживает; лежащий ключ не перезаписывает.
    pub fn put_heavy<T: Any + Send + Sync>(&self, key: &str, value: Arc<T>, weight: usize) {
        if weight > HEAVY_BUDGET {
            return;
        }
        // Освобождение крупных буферов может быть дорогим; делаем его без замка.
        let mut evicted = Vec::new();
        let mut heavy = self.heavy.lock().unwrap_or_else(PoisonError::into_inner);
        let key = (TypeId::of::<T>(), key.to_owned());
        if heavy.entries.contains_key(&key) {
            return;
        }
        while heavy.bytes > HEAVY_BUDGET - weight {
            let oldest = heavy
                .eviction
                .pop_front()
                .expect("в очереди есть ненулевой вес");
            let entry = heavy
                .entries
                .get_mut(&oldest)
                .expect("в очереди только записи кеша");
            if std::mem::take(&mut entry.used) {
                heavy.eviction.push_back(oldest);
            } else {
                heavy.bytes -= entry.weight;
                evicted.push(heavy.entries.remove(&oldest).expect("запись в кеше").value);
            }
        }
        heavy.bytes += weight;
        if weight != 0 {
            heavy.eviction.push_back(key.clone());
        }
        heavy.entries.insert(
            key,
            HeavyEntry {
                value,
                weight,
                used: false,
            },
        );
    }

    /// Совмещает конкурентные промахи тяжёлого кеша до публикации одного Arc. Только для
    /// конечного вычисления: `make` не должен запрашивать этот ключ или поручать работу тому же пулу.
    /// Ошибку получает её вычисливший; ожидающие разбужены и могут повторить попытку.
    pub(crate) fn try_get_or_make_heavy<T, E>(
        &self,
        key: &str,
        make: impl FnOnce() -> Result<(T, usize), E>,
    ) -> Result<Arc<T>, E>
    where
        T: Any + Send + Sync,
    {
        if let Some(hit) = self.get_heavy(key) {
            return Ok(hit);
        }
        let typed_key = (TypeId::of::<T>(), key.to_owned());
        let mut make = Some(make);
        loop {
            let flight = {
                let mut pending = self
                    .heavy_pending
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                Arc::clone(pending.entry(typed_key.clone()).or_default())
            };
            let mut failed = None;
            let value = flight.get_or_init(|| {
                if let Some(hit) = self.get_heavy::<T>(key) {
                    return Some(hit);
                }
                match make.take().expect("каждый вызов вычисляет не больше раза")()
                {
                    Ok((made, weight)) => {
                        let made = Arc::new(made);
                        self.put_heavy(key, Arc::clone(&made), weight);
                        Some(made)
                    }
                    Err(error) => {
                        failed = Some(error);
                        None
                    }
                }
            });
            {
                let mut pending = self
                    .heavy_pending
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                if pending
                    .get(&typed_key)
                    .is_some_and(|entry| Arc::ptr_eq(entry, &flight))
                {
                    pending.remove(&typed_key);
                }
            }
            if let Some(hit) = value {
                return Ok(Arc::clone(hit)
                    .downcast::<T>()
                    .unwrap_or_else(|_| unreachable!("ключ включает TypeId")));
            }
            if let Some(error) = failed {
                return Err(error);
            }
        }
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

    #[test]
    fn oversized_heavy_entry_is_not_retained_or_allowed_to_clear_the_cache() {
        let memo = Memo::default();
        let hot = Arc::new(1_u32);
        memo.put_heavy("hot", Arc::clone(&hot), 1);
        let oversized = Arc::new(2_u32);
        memo.put_heavy("oversized", Arc::clone(&oversized), HEAVY_BUDGET + 1);
        assert!(
            memo.get_heavy::<u32>("oversized").is_none(),
            "a single entry exceeded the retained-weight budget"
        );
        assert!(Arc::ptr_eq(&hot, &memo.get_heavy::<u32>("hot").unwrap()));
        assert_eq!(*oversized, 2, "the caller still owns the oversized value");
    }

    #[test]
    fn heavy_budget_pressure_evicts_the_cold_key_not_the_recently_used_key() {
        let memo = Memo::default();
        let hot = Arc::new(1_u32);
        let cold = Arc::new(2_u32);
        memo.put_heavy("hot", Arc::clone(&hot), HEAVY_BUDGET / 2);
        memo.put_heavy("cold", Arc::clone(&cold), HEAVY_BUDGET / 2);
        assert!(Arc::ptr_eq(&hot, &memo.get_heavy::<u32>("hot").unwrap()));

        memo.put_heavy("new", Arc::new(3_u32), HEAVY_BUDGET / 2);
        let still_hot = memo
            .get_heavy::<u32>("hot")
            .expect("pressure cleared the hot key");
        assert!(Arc::ptr_eq(&hot, &still_hot));
        assert!(memo.get_heavy::<u32>("cold").is_none());
        assert_eq!(*cold, 2, "eviction cannot invalidate a live caller");
        assert_eq!(*memo.get_heavy::<u32>("new").unwrap(), 3);
    }

    #[test]
    fn heavy_flight_shares_an_oversized_value_without_retaining_it() {
        const READERS: usize = 4;
        let memo = Memo::default();
        let start = std::sync::Barrier::new(READERS);
        let typed_key = (TypeId::of::<u32>(), "oversized".to_owned());
        let copies: Vec<_> = std::thread::scope(|scope| {
            let workers: Vec<_> = (0..READERS)
                .map(|_| {
                    let (memo, start, typed_key) = (&memo, &start, &typed_key);
                    scope.spawn(move || {
                        start.wait();
                        memo.try_get_or_make_heavy("oversized", || -> Result<_, ()> {
                            let until =
                                std::time::Instant::now() + std::time::Duration::from_secs(2);
                            loop {
                                let waiting = Arc::strong_count(
                                    &memo.heavy_pending.lock().unwrap()[typed_key],
                                );
                                if waiting == READERS + 1 {
                                    break;
                                }
                                assert!(
                                    std::time::Instant::now() < until,
                                    "all readers should join the flight"
                                );
                                std::thread::yield_now();
                            }
                            Ok((42_u32, HEAVY_BUDGET + 1))
                        })
                        .unwrap()
                    })
                })
                .collect();
            workers
                .into_iter()
                .map(|worker| worker.join().unwrap())
                .collect()
        });
        assert!(copies.iter().all(|other| Arc::ptr_eq(&copies[0], other)));
        assert!(memo.get_heavy::<u32>("oversized").is_none());
    }

    #[test]
    fn zero_weight_and_duplicate_keys_do_not_distort_the_heavy_budget() {
        let memo = Memo::default();
        memo.put_heavy("zero", Arc::new(0_u32), 0);
        memo.put_heavy("full", Arc::new(1_u32), HEAVY_BUDGET);
        memo.put_heavy("full", Arc::new(2_u32), HEAVY_BUDGET);
        assert_eq!(*memo.get_heavy::<u32>("full").unwrap(), 1);
        assert_eq!(*memo.get_heavy::<u32>("zero").unwrap(), 0);
        memo.put_heavy("next", Arc::new(3_u32), 1);
        assert!(memo.get_heavy::<u32>("full").is_none());
        assert_eq!(*memo.get_heavy::<u32>("zero").unwrap(), 0);
        assert_eq!(memo.heavy.lock().unwrap().bytes, 1);
    }
}
