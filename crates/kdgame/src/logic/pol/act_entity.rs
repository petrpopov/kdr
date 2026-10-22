//! Глаголы, касающиеся ТЕЛ, ДВЕРЕЙ и ОТРЯДА: `spawnz`, `disappear`, `destruct`, `open`, `close`,
//! `add_hero`, `force_add_hero`, `remove_hero`. Каждый глагол — один КЛАСС акта оригинала, а модуль
//! — тела этих классов: решает, что и когда просить у мира ([`super::world::ScriptWorld`]). Пока
//! игра передаёт [`super::world::NoWorld`], эти глаголы видны только через журнал актов и мир
//! теста.
//!
//! | verb | class | address | shape |
//! |---|---|---|---|
//! | `spawnz(X)` | `PoL::SpawnAct` | `0x630730` | instant |
//! | `disappear(X)` | `PoL::DisappearAct` | `0x633460` | instant |
//! | `destruct(X)` | `PoL::DestructAct` | `0x630D10` | instant |
//! | `open(X)` / `close(X)` | `PoL::DoorAct` | `0x62FFA0` / `0x630040` | **lasting** |
//! | `add_hero` / `force_add_hero` / `remove_hero` | `PoL::HeroAct` | `0x5D11E0` | instant |
//!
//! # Двери — единственные длительные акты группы; из-за них шов устроен так
//!
//! `{ПСК}` `PoL::DoorAct::start` `0x62FFA0` находит объект уровня (`sub_4315D0(objects, name)`),
//! проверяет свойство двери (`*(obj + 384) != 0`) и берёт ДЛИТЕЛЬНОСТЬ у самой двери: `t =
//! sub_4367F0(obj, {now, flag ? 1.0f : 0.0f})`, `remaining = t − now`; `update` `0x630040`
//! отсчитывает остаток, как `wait`. Дверь не найдена — `remaining` остаётся `0.0`, акт кончается на
//! первом `update` без краха и диагностики. Число, выданное акту в кадре старта, из журнала не
//! достать — потому [`super::act::ActCtx`] несёт мир, а `PolRuntime` не читает эффекты из
//! [`super::act::ActLog`].
//!
//! ОТСТУПЛЕНИЕ: двери порта двигаются мгновенно: `sub_4367F0` — максимум смеси по суставам двери, а
//! у порта нет ни анимации двери, ни `UseActivity`, что её ждёт
//! ([`crate::logic::doors::Doors::toggle`]). `door()` отвечает `0.0` и для найденной, и для
//! ненайденной двери; сцена после открытия идёт быстрее оригинала. Механизм воспроизведён, значение
//! не измерено и не выдумано.
//!
//! # `die(X)` здесь нет
//!
//! Класс — вероятно `PoL::ShootDieAct`, не разбирался; в кампании 0 раз. В
//! [`super::world::ScriptWorld`] метода нет намеренно (реализация — [`super::act_shoot`]).

use super::act::ActCtx;
use super::ast::{ActVerbKind, Arg};
use super::world::RecruitAsk;

/// Урон `destruct(X)`: `{ДИЗ}` `PoL::DestructAct` `0x630D10` кладёт `1176256512` = `0x461C4000` =
/// **10000.0f** в `dword_70BDF4->vtbl[6](X, damage)`. ⛔ Ничего его не применяет: разрушаемых
/// объектов в порту нет (`crate::logic::objects::is_destructible` — предикат без потребителя).
/// Константа остаётся, чтобы не потерять единственный установленный об этом глаголе факт. `{ДАН}` в
/// `.act` глагол 0 раз.
pub const DESTRUCT_DAMAGE: f32 = 10_000.0;

/// `sys_id` однородового глагола сущности; `None`, если вызов его не несёт.
/// Все классы модуля открываются `if (name.empty()) { done; return; }` — пустой случай родной, не
/// добавленная охрана.
fn subject(args: &[Arg]) -> Option<&str> {
    args.first()
        .and_then(Arg::as_ident)
        .filter(|name| !name.is_empty())
}

/// МГНОВЕННАЯ половина: зовётся из `super::act::LeafAct::update` рядом с записью журнала — в
/// кадр, где мгновенные акты оригинала делают работу и ставят `done = 1`.
/// Чужой глагол проходит мимо без изменений, так что другие модули вешают свои применители на ту же строку.
pub fn perform(verb: ActVerbKind, args: &[Arg], ctx: &mut ActCtx<'_>) {
    let Some(name) = subject(args) else {
        return;
    };
    match verb {
        // `PoL::SpawnAct::execute` `0x630730`: собрать список из одного правила
        // `SpawnOnlyWithSysId(X)`, отдать слоту 12 спавнера (`sub_54B490`), поднять событие 25
        // «состав уровня изменился». Имя вне таблицы ничего не ставит и не ошибка.
        // `spawn` — тот же акт: правило `sub_6183B0` берёт оба токена (202 `spawn`, 203 `spawnz`) и
        // ставит узлу тип 44 (`{ПСК 0x6183B0}`: `setType(44)`). {ДАН} ВЗ: `spawn(pilot)` в `aqua.act`
        // и `m_ship.act` — пилот подводной станции и корабля, без него ордер отдать некому.
        ActVerbKind::Spawn | ActVerbKind::SpawnZ => {
            let placed = ctx.world().spawn_by_sys_id(name);
            let keyword = if verb == ActVerbKind::Spawn {
                "spawn"
            } else {
                "spawnz"
            };
            eprintln!("kdrport pol: {keyword}({name}) -> {placed} body(ies)");
            // Обиды забываются на скриптовом спавн-акте: акт (`sub_630350`; его `execute` —
            // 0x630730) зовёт эмиттер произвольного кода спавнера `sub_54B1B0`, уведомление
            // `sub_5752B0` стирает контейнеры обид (`sub_575CD0`) — как построение уровня и
            // SetPhase. Контракт единый: любое событие спавнера прощает.
            crate::logic::campaign::with(|campaign| {
                campaign.enemy_detector_mut().clear();
            });
        }
        // `PoL::DisappearAct::execute` `0x633460`: `while (e = sub_5C6A50(X)) sub_5C6960(e);` —
        // ЦИКЛ, уходят все тела с этим `sys_id` (на `h_house` `disappear(controller)` берёт и
        // лёгкого, и среднего). Не нашлось — ничего. ⚠️ Это не смерть.
        ActVerbKind::Disappear => {
            let removed = ctx.world().disappear(name);
            eprintln!("kdrport pol: disappear({name}) -> {removed} body(ies)");
        }
        // `PoL::AddRankAct` `0x630C60` {ДИЗ}: `sub_5C6A50(+12)`, слот `+0x14` (человек), `sub_538050`,
        // `sub_514510`; `mov byte [esi+9], 1` — акт мгновенный. Работа — `ScriptWorld::add_rank`.
        ActVerbKind::AddRank => {
            let rank = ctx.world().add_rank(name);
            eprintln!("kdrport pol: add_rank({name}) -> {rank:?}");
        }
        // `PoL::DestructAct` `0x630D10`, см. `DESTRUCT_DAMAGE`. Мир принял глагол
        // (`ScriptWorld::destruct` -> `GameScene::destroy_object`); разрушение безусловное (радиус
        // дескриптора нулевой), число никуда не идёт.
        ActVerbKind::Destruct => {
            ctx.world().destruct(name);
            eprintln!(
                "kdrport pol: destruct({name}) -- radius 0: безусловно, {DESTRUCT_DAMAGE} damage декоративен"
            );
        }
        // `PoL::HeroAct` `0x5D11E0` — ОДИН класс за тремя глаголами, и запись в реестр допущенных
        // НЕ зависит от приставки `force_`. `{ДИЗ}` запись гейтится полем `+9`, а `+9` равно `1` в
        // обеих фабриках класса:
        //
        // ```text
        // 0x5D11F8  cmp byte ptr [esi + 9], 0      ; add branch
        // 0x5D11FD  call 0x5CA090 / 0x5C9640       ; counter += 1
        // 0x62A2F5  push 1                         ; factory sub_62A2B0: arg4 -> +9
        // 0x5D1183  mov dword ptr [esi + 8], 0x101 ; factory sub_62A4F0: +8 = +9 = 1
        // ```
        //
        // Поэтому порядок «реестр, затем вступление» верен и для `add_hero`: вступление
        // (`sub_5C62E0`) начинается с `sub_5CA0A0(name)` и отказывает имени с неположительным
        // счётчиком — писать вторым значило бы отказывать всегда. Приставка `force_` выбирает поле
        // `+8` «спросить игрока» (окно `gqs_add_hero` «Взять %s в команду?»); это `{ВЫВ}`, а не
        // `{ДИЗ}` (у обеих фабрик нет прямых вызовов, адреса лежат в ANTLR-таблице указателей
        // парсера), и запись в реестр от вывода не зависит. ⛔ Если `add_hero` не пишет реестр, все
        // двенадцать вербуемых героев кампании навсегда не вступают
        // (`crate::logic::squad::HeroRoster`).
        ActVerbKind::ForceAddHero => {
            ctx.world().roster_set(name, true);
            let joined = ctx.world().squad_add(name);
            eprintln!("kdrport pol: force_add_hero({name}) -> joined={joined}");
        }
        // `add_hero` не мгновенный: он спрашивает игрока и живёт в [`recruit_update`] под
        // `Timing::Recruit`; сюда не доходит.
        ActVerbKind::AddHero => {}
        // Ветка удаления симметрична и несёт тот же гейт `+9`, уменьшая тот же счётчик — `{ДИЗ}`
        // `0x5D1234 cmp byte ptr [esi + 9], al`, `0x5D123B call 0x5CA090`, `0x5D1242 call
        // 0x5CA730`. `remove_hero` в кампании 35 раз, ветка достижима.
        ActVerbKind::RemoveHero => {
            ctx.world().roster_set(name, false);
            let left = ctx.world().squad_remove(name);
            eprintln!("kdrport pol: remove_hero({name}) -> left={left}");
        }
        _ => {}
    }
}

/// `PoL::DoorAct::start` `0x62FFA0` — попросить дверь двигаться и вернуть её длительность в
/// СЕКУНДАХ. Зовётся из `super::act::LeafAct::start` на кадр раньше первого `update`. `open` —
/// ветка `flag = 1` (второй аргумент `sub_4367F0` — `1.0f`), `close` — `flag = 0`. `0.0` =
/// «кончиться на первом `update`»: так оригинал делает для имени, не являющегося дверью, а порт — и
/// для настоящей двери (док модуля).
pub fn door_start(verb: ActVerbKind, args: &[Arg], ctx: &mut ActCtx<'_>) -> f32 {
    let open = match verb {
        ActVerbKind::Open => true,
        ActVerbKind::Close => false,
        // Не дверной глагол: вызывающий строит `Timing::Door` только для двух выше, так что это
        // недостижимо, а не запасной путь.
        _ => return 0.0,
    };
    let Some(name) = subject(args) else {
        return 0.0;
    };
    let seconds = ctx.world().door(name, open);
    eprintln!(
        "kdrport pol: {}({name}) -> {seconds}s",
        if open { "open" } else { "close" }
    );
    seconds
}

/// Состояние акта `add_hero`, пока он ждёт игрока.
/// Та же форма, что [`super::act_say::SayState`], по той же причине: у оригинала это ОДИН вызов
/// (`sub_5C62E0`), показывающий окно и
/// не возвращающийся до ответа (`sub_5C71E0`); порт разворачивает его в два кадровых шага.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RecruitState {
    #[default]
    NotAsked,
    /// Окно открыто, игрок решает; очередь актов стоит.
    Waiting,
}

/// `add_hero(X)` целиком, включая вопрос игроку; `true` — акт готов. Порядок шагов оригинала
/// переставлять нельзя:
/// 1. **запись в реестр допущенных** (`{ДИЗ}` поле `+9`) — ДО вопроса, отказом не отменяется:
///    реестр пишет сам акт, а спрашивает вступление. «Нет» оставляет героя вербуемым — предложение
///    повторяется на каждом следующем разговоре (`sub_5C6BF0`);
/// 2. **вопрос**; если спросить не на чем ([`super::world::NoWorld`]) — вступаем сразу, как
///    `force_add_hero`;
/// 3. **вступление** — только по «Да».
pub fn recruit_update(args: &[Arg], state: &mut RecruitState, ctx: &mut ActCtx<'_>) -> bool {
    let Some(name) = subject(args) else {
        return true;
    };
    let name = name.to_owned();
    match *state {
        RecruitState::NotAsked => {
            ctx.world().roster_set(&name, true);
            let asked = ctx.world().recruit_ask(&name);
            if asked == RecruitAsk::Asked {
                *state = RecruitState::Waiting;
                ctx.hold_queue();
                return false;
            }
            let joined = ctx.world().squad_add(&name);
            eprintln!("kdrport pol: add_hero({name}) -> joined={joined} (без вопроса)");
            // Спрашивать не на чем (мир без окон): вступление считается состоявшимся, как у
            // `force_add_hero` — иначе `hero(X)` без мира не поднять никогда. На уровне без
            // вопроса (`+108 == 0` или проверки не пройдены) — только по факту вступления.
            if joined || asked == RecruitAsk::NoWindow {
                record_joined(&name, ctx);
            }
            true
        }
        RecruitState::Waiting => match ctx.world().recruit_answer() {
            None => {
                ctx.hold_queue();
                false
            }
            Some(true) => {
                let joined = ctx.world().squad_add(&name);
                eprintln!("kdrport pol: add_hero({name}) -> игрок согласился, joined={joined}");
                if joined {
                    record_joined(&name, ctx);
                }
                true
            }
            Some(false) => {
                eprintln!("kdrport pol: add_hero({name}) -> игрок отказался; вступления нет");
                true
            }
        },
    }
}

/// Событие состава «X вступил» для условия `hero(X)` (`sub_556470` kind 9 → `sub_62D510`).
fn record_joined(name: &str, ctx: &mut ActCtx<'_>) {
    ctx.record_call(
        ActVerbKind::HeroJoined,
        format!("hero_joined({name})"),
        vec![Arg::Ident(name.to_owned())],
    );
}
