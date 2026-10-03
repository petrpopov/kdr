//! Глаголы среды сценариев: счётчики, герои, журнал.

use super::*;

/// The five verbs that write a counter — the whole of what task A5 takes out of stub state.
///
/// ⚠️ `enable_counter`/`disable_counter` are deliberately NOT here: they move a counter's GATE, the
/// gate is a condition, and which condition `enable_counter(x)` names was never established (the
/// gates the port builds come from `counter x = <cond> : inc` clauses, not from a name). Session C
/// owns that; guessing it here would put a live node under a reader that does not exist.
pub(super) fn apply_counter_verb(registry: &mut Registry, verb: ActVerbKind, args: &[Arg]) {
    let Some(target) = counter_argument(registry, args) else {
        return;
    };
    #[allow(clippy::cast_possible_truncation)]
    let delta = || args.get(1).and_then(Arg::as_number).unwrap_or(0.0) as i32;
    match verb {
        ActVerbKind::Inc => registry.counter_inc(target),
        ActVerbKind::Dec => registry.counter_dec(target),
        ActVerbKind::Add => registry.counter_add(target, delta()),
        ActVerbKind::Reset => registry.counter_reset(target),
        ActVerbKind::Pulse => registry.counter_pulse(target, delta()),
        _ => {}
    }
}

/// **Сцена спасения Томаса (`__sys.act:121-137`).** Три глагола отряда из `PoL::HeroAct`
/// (`0x5D11E0`), читающих/пишущих hero-состояние реестра — то, что `hero(X)`/`nohero(X)`
/// задают условием ([`Registry::set_hero`]). До этого applier'а состояние синхронизировалось
/// ТОЛЬКО при входе на уровень ([`PolRuntime::enter_level`]): скриптовые глаголы писали
/// ростер и отряд (`ScriptWorld::roster_set`/`squad_add`/`squad_remove`), а реестр не
/// уведомляли, поэтому `hero(X)` оставался на загрузочном значении до перезахода на карту.
///
/// Симптом: после `remove_hero(moru)` внутри freezone условие `nohero(moru)` триггеров
/// `moru_disappear`/`tomas_disappear` оставалось ложным навсегда — Мору и Томас не
/// исчезали никогда. Тот же класс дыры держал мёртвыми `_rejoining.act` (ветки на
/// `hero(...)`), `samlee___9/9a` (`nohero`/`hero(katrin)`) и `kill_lil`.
///
/// # Почему `AddHero` ставит бит ПО СОБЫТИЮ СТАРТА акта, а не по ответу игрока
///
/// `[ДИЗ]` `PoL::HeroAct` инкрементирует roster-счётчик (`sub_5CA090`) ДО вопроса
/// `sub_5C71E0`, и отказ вопроса счётчик НЕ откатывает: `hero(X)` у оригинала читает
/// «допущен ростером», а не «вступил» (рекон UNRESOLVED-5 в `super::cond` — «X is in the
/// player's squad» так и не закрыта по телу класса). Событие в журнале актов появляется
/// на первом `update` акта — ровно в тот момент, когда `super::act_entity::recruit_update`
/// делает свой шаг 1 (`roster_set`), то есть порядок «реестр → вопрос» воспроизводится
/// сам собой. `RemoveHero` и `ForceAddHero` — мгновенные глаголы, их событие и есть акт
/// применения.
///
/// Повторное применение безопасно: [`Registry::set_hero`] пересчитывает только hero-листья,
/// а взвод триггеров идёт по фронту условия, а не по факту записи.
pub(super) fn apply_hero_verb(registry: &mut Registry, verb: ActVerbKind, args: &[Arg]) {
    let Some(name) = args.first().and_then(Arg::as_ident) else {
        return;
    };
    match verb {
        ActVerbKind::AddHero | ActVerbKind::ForceAddHero => registry.set_hero(name, true),
        ActVerbKind::RemoveHero => registry.set_hero(name, false),
        _ => {}
    }
}

/// The three verbs that write the quest log or the news feed. ≙ `PoL::JournalAct::Do`
/// (`sub_630AD0`, vtable `0x69A860`) and `PoL::AddNewsAct::Do` (`sub_6308C0`).
///
/// **The locale is asked HERE, twice, and the journal is handed TEXT** — see this module's own
/// doc and `[ДИЗ]` `sub_630A00` `0x630a31`/`0x630a47`. Getting that boundary wrong is invisible in
/// a unit test of either half and glaring on screen.
///
/// Returns whether the QUEST LOG actually grew — only `addrec` on a new key does, and that is
/// what moves [`PolRuntime::journal_stamp`] (≙ `Diary::Add`'s `sub_57CBF0`).
pub(super) fn apply_journal_verb(
    journal: &mut QuestLog,
    news: &mut NewsPool,
    data: &ScriptData,
    verb: ActVerbKind,
    args: &[Arg],
) -> bool {
    match verb {
        // `[ДИЗ]` `sub_630A00`: `addrec(<key>, <header key>, <entry key>)`. A key already in the
        // index makes the whole call a no-op (`0x5cb7f2`/`0x5cb7f9`), which shipped data leans on.
        ActVerbKind::AddRec => {
            let (Some(key), Some(header), Some(entry)) = (
                args.first().and_then(Arg::as_ident),
                args.get(1).and_then(Arg::as_ident),
                args.get(2).and_then(Arg::as_ident),
            ) else {
                return false;
            };
            let header_text = data.locale.string(header);
            let entry_text = data.locale.string(entry);
            if journal
                .add_rec(key, header_text.clone(), entry_text)
                .is_some()
            {
                eprintln!("kdr pol: journal + {key} -- {header_text}");
                true
            } else {
                false
            }
        }
        // `[ДИЗ]` `sub_5CBCA0`: a miss does nothing whatsoever, no diagnostic and no throw.
        // A hit removes records but runs no `Diary::Add`, so the change stamp stays put
        // (`sub_529770` has no `sub_57CBF0`) and the pane says nothing.
        ActVerbKind::EraseRec => {
            let Some(key) = args.first().and_then(Arg::as_ident) else {
                return false;
            };
            if journal.erase_rec(key) {
                eprintln!("kdr pol: journal - {key}");
            }
            false
        }
        // `[ДИЗ]` `sub_6308C0` `0x6308c9`/`0x6308d1`: the EMPTY name is filtered by the act, before
        // the pool is touched at all. The pool itself has no duplicate check (`sub_52EA50`), so
        // `add_news(x)` twice really does file `x` twice.
        ActVerbKind::AddNews => {
            let Some(name) = args.first().and_then(Arg::as_ident) else {
                return false;
            };
            if name.is_empty() {
                return false;
            }
            let Some(table) = data.news.as_ref() else {
                eprintln!("kdr pol: add_news({name}) with no news.txt loaded");
                return false;
            };
            match news.add(table, &data.locale2, name) {
                Ok(item) => eprintln!("kdr pol: news + {} ({})", item.sys_name, item.channel),
                Err(error) => eprintln!("kdr pol: {error}"),
            }
            false
        }
        _ => false,
    }
}

/// The counter an `inc`/`dec`/`add`/`reset`/`pulse` names, or `None` when it names nothing the
/// campaign declared — which [`Registry::unresolved`] has already recorded at load.
pub(super) fn counter_argument(registry: &Registry, args: &[Arg]) -> Option<CounterId> {
    registry.counter_by_name(args.first()?.as_ident()?)
}
