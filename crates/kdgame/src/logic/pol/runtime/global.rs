//! Единственная среда на поток: `init`, `with`, `peek`, `restore`, `install`, `reset`.

use super::*;

// the singleton

thread_local! {
    /// ≙ `dword_711328` + `dword_7112C0`. See this module's doc for why per-thread.
    pub(super) static RUNTIME: RefCell<Option<PolRuntime>> = const { RefCell::new(None) };
}

/// Load the campaign now. ≙ the script load in the `Shell` constructor.
///
/// Called from [`crate::shell::app::run`] before any route is built, i.e. before the game can
/// possibly announce a level. Loading a SECOND time would throw away every counter and every
/// `strigger` mark, so this is a one-shot: a runtime that already exists is left alone.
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

/// Do something with the campaign, loading it first if nobody has yet.
///
/// The lazy branch is the second half of the ordering guarantee this module's doc describes: a
/// caller that never went through `Shell` — every test, and `GameScene::load` — still gets a
/// registry that finished building before its own closure ran.
///
/// # Panics
/// If called re-entrantly (a closure that calls `with` again). Nothing does; the closures at the
/// call sites are one statement each.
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
        // Исполняем отложенный refresh новостей (см. `refresh_news_if_loaded`):
        // сейчас borrow свободен, а эпизод/фаза уже досчитаны телом вызова.
        flush_pending_news_refresh();
        result
    })
}

/// Read something out of the campaign without being able to change it. `None` before it is loaded —
/// this one never loads, so a reader cannot accidentally be the thing that decides the load order.
pub fn peek<R>(body: impl FnOnce(&PolRuntime) -> R) -> Option<R> {
    RUNTIME.with(|cell| cell.borrow().as_ref().map(body))
}

/// Перечитать пул новостей по (episode, phase) кампании — если кампания УЖЕ
/// загружена. ≙ нотификация наблюдателя спавнера `sub_52E960`: в оригинале её отправитель —
/// события 1 (вход на уровень, `UsualLevelEnter` `sub_5107C0`) и 2 (смена фазы, слот 3
/// `sub_54BFD0`) существующего спавнера `dword_70FD74`; эпизод и фаза читаются из него же
/// (слоты 2 и 4). Если скриптовая кампания ещё не поднята, нотификации нет и здесь делать
/// нечего — лениво создавать рантайм ради очистки пустого пула было бы выдумкой.
pub fn refresh_news_if_loaded() {
    // Re-entrancy: акт `phase` (act_campaign) зовёт нас ИЗНУТРИ исполняемых актов,
    // пока `with` держит `borrow_mut` — прямой вызов здесь паниковал «RefCell already
    // borrowed» (краш живой игры при смерти Стрим: dead_stream → phase → refresh).
    // Если borrow занят — запоминаем просьбу, её исполняет хвост `with` уже со
    // свободным borrow и досчитанными эпизодом/фазой.
    let immediate = RUNTIME.with(|cell| cell.try_borrow_mut().is_ok());
    if immediate {
        news_refresh_now();
    } else {
        NEWS_REFRESH_PENDING.with(|pending| pending.set(true));
    }
}

// Отложенная половина `refresh_news_if_loaded`: флаг «просили, но borrow был занят».
thread_local! {
    pub(super) static NEWS_REFRESH_PENDING: Cell<bool> = const { Cell::new(false) };
}

/// Сам refresh, вынесенный отдельно, чтобы отложенный и прямой пути не разошлись.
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

/// Хвост [`with`]: исполнить отложенный [`refresh_news_if_loaded`], если он случился.
pub(super) fn flush_pending_news_refresh() {
    if NEWS_REFRESH_PENDING.replace(false) {
        news_refresh_now();
    }
}

/// (решение (а) проекта §5): загрузить состояние кампании из
/// сейва в живой рантайм. Реестр пересобирается ОБЫЧНЫМ ПУТЁМ — ленивой загрузкой [`with`]
/// из исходников `Scripts/acts/` — и затем живые поля перезаписываются из `save`
/// ([`PolRuntime::apply_save`]). `reset` здесь не живёт никогда: сброс живой игры означал бы
/// потерю состояния (и порядка загрузки) между «пересобрать» и «перезаписать» — то самое
/// «не заменять загрузку созданием новой карты» TD-M02.
///
/// # Errors
/// [`PolSaveError`], когда поиндексные куски сейва не сходятся со свежесобранным реестром.
pub fn restore(assets: &Assets, save: &SavePol) -> Result<(), PolSaveError> {
    with(assets, |runtime| runtime.apply_save(save))
}

/// Put `runtime` in place of whatever campaign is loaded.
///
/// The seam an integration test needs to watch a REAL game event reach a script: the shipped
/// campaign subscribes to `on_kill`/`on_dead` by NAME, and to `on_end_turn` not at all (0
/// occurrences across all 53 `.act` files), so a test that ends a turn or kills a body on a real
/// map has to bring its own subscriber for the signal to be visible at all.
///
/// The game never calls this — [`init`] is a one-shot and [`with`] loads lazily.
pub fn install(runtime: PolRuntime) {
    RUNTIME.with(|cell| {
        *cell.borrow_mut() = Some(runtime);
    });
}

/// Throw the campaign away, so the next [`with`] loads a fresh one.
///
/// For tests that need to measure the load itself. The game never calls it: a campaign is loaded
/// once per run, and "new game" does not re-read the scripts in the original either.
pub fn reset() {
    RUNTIME.with(|cell| {
        *cell.borrow_mut() = None;
    });
}
