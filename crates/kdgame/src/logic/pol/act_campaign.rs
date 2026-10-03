//! Шесть глаголов кампании, повешенные на шов мира.
//!
//! Каждый — тонкая обёртка над виртуальным слотом спавнера
//! ([`Campaign`](crate::logic::campaign::Campaign)) плюс, где эффект выходит на уровень, один вызов
//! [`ScriptWorld`](super::world::ScriptWorld):
//!
//! | verb | act, VA | slot | campaign | world |
//! |---|---|---|---|---|
//! | `enable_level(X)` | `EnableLevelAct` `0x633D60` | 10 | `set_level_enabled(X, true)` | `refresh_exit_mask()` |
//! | `disable_level(X)` | the same, flag 0 | 10 | `set_level_enabled(X, false)` | `refresh_exit_mask()` |
//! | `phase(N)` | `PhaseAct` `0x630210` | 3 | `set_phase(N)` | — |
//! | `level(X)` | `ChangeLevelAct` `0x634050` | 8 | `change_level(X, None)` | `request_level(X)` |
//! | `movie(X[,L])` | `MovieAct` `0x630350` | 7 | `change_level(L, Some(here))` | `play_movie(X)` (+ `request_level(L)`) |
//! | `wingame` | `WinGameAct` `0x630BA0` | — | — | `end_game(true)` on the SECOND takt |
//! | `loosegame` | `LooseGameAct` `0x6332F0` | — | — | `end_game(false)` |
//!
//! # `enable_level`/`disable_level` — ДВА действия, оба обязательны
//!
//! `sub_549CF0` правит глобальный список запрещённых уровней И сразу пересчитывает битовую маску
//! активных зон выхода текущей карты. Порт делит их (список глобален,
//! маска принадлежит уровню); вторая половина —
//! [`ScriptWorld::refresh_exit_mask`](super::world::ScriptWorld::refresh_exit_mask). Без неё шлюз в
//! `_monorail.act`
//! (`context(gigamarket) & monorail_turns = 2 : … & disable_level(police_dept) &
//! disable_level(suburbia)`) не закрылся бы до перезагрузки карты.
//!
//! # ⚠️ `level(X)` не проверяет НИЧЕГО
//!
//! Обычный выход с уровня (`sub_569F30` → `sub_566740` → экран перехода) требует трёх проверок — не
//! в бою, весь отряд на одной зоне выхода, зона разрешена — а **`level(X)` не проходит ни одной**:
//! «ни боя, ни зон, ни списка запретов, ни `levels.txt` — увозит куда сказано и откуда угодно».
//! `[ДАН]` Кампания зовёт его один раз, в `_bartolomiu.act`: сцена кончается
//! `addrec(bartolomiu_1q,…) & level(china_town)`.

use super::act::ActCtx;
use super::ast::{ActVerbKind, Arg};
use crate::logic::campaign;

/// Состояние двух многотактных глаголов: `WinGameAct+12` (счётчик тактов) и `MovieAct+34` («ещё не играли»).
/// Лежит на [`super::act::LeafAct`], как у оригинала на объекте акта
/// (второй `wingame` во втором скрипте получит свой счётчик).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CampaignState {
    /// ≙ `WinGameAct+12`, `[ПСК]` `v = this[12]++`: 0 на первом `update`, 1 на втором.
    takt: i32,
    /// ≙ обратное `MovieAct+34` (конструктор держит 1 = «не играли»): истинно с кадра, когда фильм поднят.
    movie_started: bool,
    /// ≙ `MovieAct+33`, флаг done самого акта: оригинал ставит его на ПОВТОРНОМ вызове (`if
    /// (!this[34]) { this[33] = 1; return; }`), хвост здесь — так же.
    movie_done: bool,
}

/// Выполнить эффект кампании и ответить, может ли акт завершиться сейчас.
/// Зовётся из [`super::act::LeafAct::update`] для КАЖДОГО глагола; чужой отвечает `true` и ничего
/// не меняет.
/// Возврат нужен одному случаю: `wingame` — **двухтактный акт** (единственный разобранный), и
/// `movie(X, level)` требует второго такта по той же причине. `false` — «ещё не закончил».
pub fn perform(
    verb: ActVerbKind,
    args: &[Arg],
    state: &mut CampaignState,
    ctx: &mut ActCtx<'_>,
) -> bool {
    match verb {
        ActVerbKind::EnableLevel => set_level_enabled(args, true, ctx),
        ActVerbKind::DisableLevel => set_level_enabled(args, false, ctx),
        ActVerbKind::Phase => phase(args),
        ActVerbKind::Level => level(args, ctx),
        ActVerbKind::Movie => return movie(args, state, ctx),
        ActVerbKind::WinGame => return win_game(state, ctx),
        ActVerbKind::LooseGame => loose_game(ctx),
        _ => {}
    }
    true
}

/// `enable_level(X)` / `disable_level(X)` — `PoL::EnableLevelAct` `0x633D60`, слот 10 спавнера.
/// `[ПСК]` всё тело: `(*(spawner_vt + 40))(dword_70FD74, this + 8, this[20]); this[21] = 1;` — один
/// вызов слота 10 с именем и флагом; сам слот — два действия из дока модуля.
fn set_level_enabled(args: &[Arg], on: bool, ctx: &mut ActCtx<'_>) {
    let Some(name) = args.first().and_then(Arg::as_ident) else {
        return;
    };
    campaign::with(|campaign| campaign.set_level_enabled(name, on));
    eprintln!(
        "kdr campaign: {} {name}",
        if on {
            "level allowed"
        } else {
            "LEVEL FORBIDDEN"
        }
    );
    // Вторая половина `sub_549CF0`: маска зон выхода текущей карты пересчитывается сразу.
    ctx.world().refresh_exit_mask();
}

/// `phase(N)` — `PoL::PhaseAct` `0x630210`, слот 3 спавнера `sub_54BFD0`.
/// `[ПСК]` `(*(spawner_vt + 12))(dword_70FD74, *(int*)(this + 12)); this[9] = 1;` — число из
/// скрипта кладётся в слот 3, который его ЗАПОМИНАЕТ (`dword_70FD68 = n`).
/// ⚠️ Присваивание, не приращение. `[ДАН]` 16 вызовов в кампании, значения 1..5.
fn phase(args: &[Arg]) {
    let Some(value) = args.first().and_then(Arg::as_int) else {
        return;
    };
    #[allow(clippy::cast_possible_truncation)]
    let value = value as i32;
    campaign::with(|campaign| campaign.set_phase(value));
    // ≙ событие 2 наблюдателя спавнера (хвост слота 3 `sub_54BFD0` — `sub_50F660(&dword_70FD78,
    // spawner, 2, 0)`): смена фазы перечитывает пул новостей по новому фильтру.
    crate::logic::pol::runtime::refresh_news_if_loaded();
    eprintln!("kdr campaign: phase = {value}");
}

/// `level(X)` — `PoL::ChangeLevelAct` `0x634050`, слот 8 спавнера `sub_549ED0`.
///
/// `[ПСК]` всё тело:
///
/// ```text
/// (*(spawner_vt + 32))(dword_70FD74, this + 8);   // slot 8
/// this[21] = 1;                                    // done AT ONCE, in the same takt
/// ```
///
/// Почему здесь нет проверок — в доке модуля.
fn level(args: &[Arg], ctx: &mut ActCtx<'_>) {
    let Some(destination) = args.first().and_then(Arg::as_ident) else {
        return;
    };
    campaign::with(|campaign| campaign.change_level(destination, None));
    ctx.world().request_level(destination);
}

/// `movie(X)` / `movie(X, level)` — `PoL::MovieAct` `0x630350`.
///
/// `[ПСК]` тело с полями, названными реконом (`+8` фильм, `+20` уровень после, `+34` «не играли»):
///
/// ```text
/// if (!this[34]) { this[33] = 1; return; }     // a repeat call only marks it done
/// from = string(sub_522AE0());                 // the name of the CURRENT level
/// sub_46AF10( string(this+8).c_str() );        // ← the movie starts AND PLAYS TO THE END
/// this[34] = 0;
/// if (string(this+20).empty())  this[33] = 1;                  // a movie and nothing else
/// else (*(spawner_vt + 28))(spawner, this + 20, from);          // slot 7 = ChangeLevel(to, from)
/// ```
///
/// **Имя фильма передаётся без пути и расширения**: `sub_46AF10` строит `std::vector<std::string>`
/// из одной строки и отдаёт проигрывателю плейлиста `sub_46BCE0`.
/// Порт сохраняет шов: [`ScriptWorld::play_movie`](super::world::ScriptWorld::play_movie) получает голое имя.
///
/// **Акт ДЕРЖИТ ОЧЕРЕДЬ, пока идёт фильм.** `sub_46BCE0` крутит воспроизведение вложенным циклом
/// ВНУТРИ вызова start: ни один `update` этого акта и всего за ним не идёт, пока фильм
/// не кончился или его законно не пропустили; смена уровня хвоста — только после фильма. У порта
/// вложенного цикла нет: `play_movie` поднимает проигрыватель, акт спрашивает
/// [`ScriptWorld::movie_playing`](super::world::ScriptWorld::movie_playing):
///
/// * `true` — держим акт (и очередь за ним) кадр за кадром до конца фильма — запись вложенного
///   цикла у [`GameScene`](crate::level::scene::GameScene);
/// * `false` — СИНХРОННЫЙ проигрыватель оригинала (`play_movie` возвращается по окончании) — падаем
///   в хвост В ТОМ ЖЕ вызове: `movie(X)` ставит `+33` сразу (start + такт),
///   `movie(X, level)` зовёт слот 7 и оставляет `+33` повторному вызову (start + два такта).
///
/// Хвост — один-два вызова: `movie(X)` помечает готовность, как только фильм кончился; `movie(X,
/// level)` делает `change_level(L, Some(here))` + `request_level(L)` и помечает готовность
/// на следующем вызове (слот 7 `+33` не трогает).
///
/// ⚠️ СЕРЕДИНА `sub_630350` НЕ РАЗОБРАНА: Hex-Rays показывает пару `sub_54B1B0`/`sub_523B10` до
/// старта фильма с явно потерянными аргументами, дизассемблером не читали.
/// Хвост — фильм, затем слот 7 — однозначен, его и воспроизводим.
///
/// `[ДАН]` все четыре вызова: `movie(episode2,lift)`, `movie(episode3,hall)`,
/// `movie(episode4,dock)` (смены эпизодов) и `movie(add_final)` перед `wingame`.
/// Тело — `sub_630350` (середина не разобрана, см. выше).
fn movie(args: &[Arg], state: &mut CampaignState, ctx: &mut ActCtx<'_>) -> bool {
    // Повторный вызов после хвоста: только помечает акт готовым (`this[33] = 1`).
    if state.movie_done {
        return true;
    }
    // Поднять фильм один раз; пока проигрыватель мира держит его на экране (а в настоящей сцене это
    // КАЖДЫЙ `update`) — акт и вся очередь за ним стоят.
    if !state.movie_started {
        let Some(name) = args.first().and_then(Arg::as_ident) else {
            return true;
        };
        state.movie_started = true;
        ctx.world().play_movie(name);
    }
    if ctx.world().movie_playing() {
        return false;
    }
    // Фильм кончился (или проигрыватель синхронный и уже кончил): хвост.
    state.movie_done = true;
    let Some(destination) = args.get(1).and_then(Arg::as_ident) else {
        // `this[33] = 1` прямо в start: только фильм.
        return true;
    };
    // Слот 7 `sub_549EB0(to, from)`: в отличие от слота 8 точка входа названа прямо, и это `from =
    // sub_522AE0()` — уровень, откуда смотрят фильм.
    campaign::with(|campaign| {
        let from = campaign.current_level().to_owned();
        campaign.change_level(destination, Some(&from));
    });
    ctx.world().request_level(destination);
    false
}

/// `wingame` — `PoL::WinGameAct` `0x630BA0`. **Два такта, единственный такой разобранный акт.**
///
/// `[ПСК]`:
///
/// ```text
/// v = this[12]++;
/// if (v == 0)      { sub_54F5D0(); sub_550A10(); }            // takt 1 — does NOT mark done
/// else if (v == 1) { sub_47B240(sub_403D20(), off_6F28AC);    // takt 2 — the victory screen
///                    *(sub_5C3960() + 18) = 1;                //          "the game is over"
///                    this[9] = 1; }                            //          done
/// ```
///
/// Двухтактная форма воспроизведена буквально, она наблюдаема: акт держит очередь лишний кадр, и
/// всё за ним ждёт.
/// ⚠️ Что делает такт 1, НЕ установлено (`sub_54F5D0` и `sub_550A10` в рекон не опознаны, гадать
/// нельзя): порт тратит такт и ничего не трогает.
/// `off_6F28AC` — экран победы (тот же id у `sub_475270` и `sub_478FD0`); флаг и переход —
/// [`ScriptWorld::end_game`](super::world::ScriptWorld::end_game), картинка на стороне мира.
/// `[ДАН]` `__sys.act:792` — `context(final) & completed(eliminate(...)) : wait(3) &
/// movie(add_final) & wingame`.
fn win_game(state: &mut CampaignState, ctx: &mut ActCtx<'_>) -> bool {
    let takt = state.takt;
    state.takt += 1;
    match takt {
        0 => false,
        1 => {
            ctx.world().end_game(true);
            true
        }
        _ => true,
    }
}

/// `loosegame` — `PoL::LooseGameAct` `0x6332F0`, один такт.
/// `[ПСК]` поднимает тот же флаг `*(sub_5C3960() + 18) = 1`, находит ГЛАВНЫЙ экран игры
/// (`off_6F20F4`) и виджет в нём (`off_6F27E4`), прячет виджет и поднимает модальное окно:
/// поражение не уходит на свой экран, как победа. Рисует мир; флаг —
/// [`ScriptWorld::end_game`](super::world::ScriptWorld::end_game).
/// `[ДАН]` Кампания его не зовёт: проигрыш — дело движка, не скрипта.
fn loose_game(ctx: &mut ActCtx<'_>) {
    ctx.world().end_game(false);
}
