//! Глаголы среды сценариев: счётчики, герои, журнал.

use super::*;

/// Пять глаголов, пишущих счётчик.
///
/// `enable_counter`/`disable_counter` здесь НЕТ намеренно: они двигают ГЕЙТ счётчика, а какое
/// условие называет
/// `enable_counter(x)`, не установлено (гейты порта берутся из `counter x = <cond> : inc`, не из имени).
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

/// Три глагола отряда из `PoL::HeroAct` (`0x5D11E0`), пишущие hero-состояние реестра
/// ([`Registry::set_hero`]); нужны сцене спасения Томаса (`__sys.act:121-137`) и всем веткам на
/// `hero(...)`/`nohero(...)` (без них `hero(X)` оставался на значении входа на уровень, и
/// `nohero(moru)` был ложен вечно).
///
/// # Почему `add_hero` поднимает бит событием ВСТУПЛЕНИЯ, а не старта акта
///
/// `{ДИЗ}` `PoL::HeroCondition::Update` (`sub_62D510`) перечитывает мир: истина = сторона тела X
/// `sub_516670 == 4`; приходит оно по событию состава (`sub_556470`, kind 8/9), а ростер-счётчик
/// `sub_5D11E0` → `sub_5C9640` к нему не относится. Поэтому отказ игрока `hero(X)` не поднимает
/// (иначе `nohero(jerom) & hero(job)` в `prison_*_trigger` ломался): бит ставит
/// [`ActVerbKind::HeroJoined`], который пишет `super::act_entity::recruit_update` после
/// вступления. `RemoveHero` и `ForceAddHero` мгновенные. Повторное применение безопасно:
/// [`Registry::set_hero`] пересчитывает только hero-листья.
pub(super) fn apply_hero_verb(registry: &mut Registry, verb: ActVerbKind, args: &[Arg]) {
    let Some(name) = args.first().and_then(Arg::as_ident) else {
        return;
    };
    match verb {
        ActVerbKind::HeroJoined | ActVerbKind::ForceAddHero => registry.set_hero(name, true),
        ActVerbKind::RemoveHero => registry.set_hero(name, false),
        _ => {}
    }
}

/// `phase(N)`: кампания запоминает фазу в `act_campaign`, а условия `context(L, фаза)` узнают о ней
/// здесь ([`Registry::change_phase`], ≙ событие шины kind 13).
pub(super) fn apply_phase_verb(registry: &mut Registry, verb: ActVerbKind, args: &[Arg]) {
    if verb != ActVerbKind::Phase {
        return;
    }
    let Some(value) = args.first().and_then(Arg::as_int) else {
        return;
    };
    #[allow(clippy::cast_possible_truncation)]
    registry.change_phase(value as i32);
}

/// Три глагола журнала и новостей ≙ `PoL::JournalAct::Do` (`sub_630AD0`, vtable `0x69A860`) и
/// `PoL::AddNewsAct::Do` (`sub_6308C0`). Локаль спрашивается ЗДЕСЬ (дважды), журналу отдаётся ТЕКСТ
/// — `{ДИЗ}` `sub_630A00` `0x630a31`/`0x630a47`. Возвращает, вырос ли журнал заданий (только
/// `addrec` с новым ключом): от этого зависит [`PolRuntime::journal_stamp`] (≙ `Diary::Add`,
/// `sub_57CBF0`).
pub(super) fn apply_journal_verb(
    journal: &mut QuestLog,
    news: &mut NewsPool,
    data: &ScriptData,
    verb: ActVerbKind,
    args: &[Arg],
) -> bool {
    match verb {
        // `{ДИЗ}` `sub_630A00`: `addrec(<key>, <header key>, <entry key>)`; уже известный ключ —
        // вся команда no-op (`0x5cb7f2`/`0x5cb7f9`), данные на это рассчитывают.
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
                eprintln!("kdrport pol: journal + {key} -- {header_text}");
                true
            } else {
                false
            }
        }
        // `{ДИЗ}` `sub_5CBCA0`: промах ничего не делает; попадание убирает записи без `Diary::Add`,
        // штамп не меняется (в `sub_529770` нет `sub_57CBF0`).
        ActVerbKind::EraseRec => {
            let Some(key) = args.first().and_then(Arg::as_ident) else {
                return false;
            };
            if journal.erase_rec(key) {
                eprintln!("kdrport pol: journal - {key}");
            }
            false
        }
        // `{ДИЗ}` `sub_6308C0` `0x6308c9`/`0x6308d1`: ПУСТОЕ имя отфильтровано актом до пула; пул
        // дублей не проверяет (`sub_52EA50`) — `add_news(x)` дважды кладёт `x` дважды.
        ActVerbKind::AddNews => {
            let Some(name) = args.first().and_then(Arg::as_ident) else {
                return false;
            };
            if name.is_empty() {
                return false;
            }
            let Some(table) = data.news.as_ref() else {
                eprintln!("kdrport pol: add_news({name}) with no news.txt loaded");
                return false;
            };
            match news.add(table, &data.locale2, name) {
                Ok(item) => eprintln!("kdrport pol: news + {} ({})", item.sys_name, item.channel),
                Err(error) => eprintln!("kdrport pol: {error}"),
            }
            false
        }
        _ => false,
    }
}

/// Счётчик, названный в `inc`/`dec`/`add`/`reset`/`pulse`; `None`, если такого нет в кампании (это
/// уже записано в [`Registry::unresolved`]).
pub(super) fn counter_argument(registry: &Registry, args: &[Arg]) -> Option<CounterId> {
    registry.counter_by_name(args.first()?.as_ident()?)
}
