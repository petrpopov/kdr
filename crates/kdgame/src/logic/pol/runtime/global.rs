//! Единственная среда на поток: `init`, `with`, `peek`, `restore`, `install`, `reset`.

use super::*;

thread_local! {
    /// ≙ `dword_711328` + `dword_7112C0`; на поток, а не на процесс — причины в доке модуля.
    pub(super) static RUNTIME: RefCell<Option<PolRuntime>> = const { RefCell::new(None) };
}

/// Загрузить кампанию (≙ загрузка скриптов в конструкторе `Shell`).
/// Зовётся из [`crate::shell::app::run`] до построения
/// любого маршрута, т.е. до объявления уровня. Повторная загрузка стёрла бы счётчики и отметки
/// `strigger`, поэтому второй вызов ничего не делает.
pub fn init(assets: &Assets) {
    RUNTIME.with(|cell| {
        let mut slot = cell.borrow_mut();
        if slot.is_some() {
            return;
        }
        let runtime = PolRuntime::load(assets);
        runtime.log_load();
        *slot = Some(runtime);
    });
}

/// Выполнить `body` над кампанией, загрузив её при первом обращении (вторая половина гарантии
/// порядка из дока модуля: вызов мимо `Shell` — тесты, `GameScene::load` — получает готовый
/// реестр).
///
/// # Panics
/// При повторном входе (замыкание, зовущее `with`); таких нет.
pub fn with<R>(assets: &Assets, body: impl FnOnce(&mut PolRuntime) -> R) -> R {
    RUNTIME.with(|cell| {
        let mut slot = cell.borrow_mut();
        let runtime = slot.get_or_insert_with(|| {
            let runtime = PolRuntime::load(assets);
            runtime.log_load();
            runtime
        });
        let result = body(runtime);
        drop(slot);
        // Отложенное обновление новостей (см. `refresh_news_if_loaded`): сейчас `borrow` свободен,
        // эпизод и фаза уже досчитаны.
        flush_pending_news_refresh();
        result
    })
}

/// Только чтение; до загрузки `None`. Сам не загружает, чтобы читатель не решал порядок загрузки.
pub fn peek<R>(body: impl FnOnce(&PolRuntime) -> R) -> Option<R> {
    RUNTIME.with(|cell| cell.borrow().as_ref().map(body))
}

/// Перечитать пул новостей по (episode, phase), если кампания УЖЕ загружена. ≙ нотификация
/// наблюдателя спавнера `sub_52E960`: события 1 (вход на уровень, `UsualLevelEnter` `sub_5107C0`) и
/// 2 (смена фазы, слот 3 `sub_54BFD0`) спавнера `dword_70FD74`; эпизод и фаза — его слоты 2 и 4.
/// Без кампании нотификации нет, рантайм ради пустого пула лениво не создаётся.
pub fn refresh_news_if_loaded() {
    // Повторный вход: акт `phase` зовёт нас изнутри исполняемых актов, пока `with` держит
    // `borrow_mut` (прямой вызов паниковал «RefCell already borrowed»: dead_stream → phase →
    // refresh). Занято — запоминаем просьбу, её исполняет хвост `with`.
    let immediate = RUNTIME.with(|cell| cell.try_borrow_mut().is_ok());
    if immediate {
        news_refresh_now();
    } else {
        NEWS_REFRESH_PENDING.with(|pending| pending.set(true));
    }
}

// Флаг «просили, но `borrow` был занят».
thread_local! {
    pub(super) static NEWS_REFRESH_PENDING: Cell<bool> = const { Cell::new(false) };
}

pub(super) fn news_refresh_now() {
    let episode =
        crate::logic::campaign::peek(crate::logic::campaign::Campaign::episode).unwrap_or(0);
    let phase = crate::logic::campaign::peek(crate::logic::campaign::Campaign::phase).unwrap_or(0);
    RUNTIME.with(|cell| {
        if let Some(runtime) = cell.borrow_mut().as_mut() {
            runtime.news_refresh(episode, phase);
        }
    });
}

pub(super) fn flush_pending_news_refresh() {
    if NEWS_REFRESH_PENDING.replace(false) {
        news_refresh_now();
    }
}

/// Загрузить состояние кампании из сейва: реестр пересобирается ОБЫЧНЫМ путём (лениво, [`with`]) и
/// поверх пишутся живые поля ([`PolRuntime::apply_save`]). `reset` здесь нельзя: сброс потерял бы
/// состояние между «пересобрать» и «перезаписать».
///
/// # Errors
/// [`PolSaveError`], когда поиндексные куски сейва не сходятся со свежим реестром.
pub fn restore(assets: &Assets, save: &SavePol) -> Result<(), PolSaveError> {
    with(assets, |runtime| runtime.apply_save(save))
}

/// Подменить загруженную кампанию на `runtime` — шов для интеграционных тестов: кампания подписана
/// на `on_kill`/`on_dead` по ИМЕНИ,
/// на `on_end_turn` — нигде (0 вхождений в 53 `.act`), так что тест со своим подписчиком иначе не
/// увидит сигнала. Игра этого не зовёт.
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub fn install(runtime: PolRuntime) {
    RUNTIME.with(|cell| {
        *cell.borrow_mut() = Some(runtime);
    });
}

/// Сбросить кампанию, чтобы следующий [`with`] загрузил свежую (для тестов загрузки; оригинал при
/// «новой игре» скрипты не перечитывает).
pub fn reset() {
    RUNTIME.with(|cell| {
        *cell.borrow_mut() = None;
    });
}
