//! Два глагола, двигающие КАМЕРУ: `camfocus(X)` и `camfollow(X)`.
//!
//! | verb | class | `start` | `update` | shape |
//! |---|---|---|---|---|
//! | `camfocus(X)` | `PoL::CameraFocusAct` | `0x633E20` | `0x633F20` | lasts **exactly 0.5 s** |
//! | `camfollow(X)` | `PoL::CamFollowAct` | `0x631E70` | `0x631EA0` | **never finishes, never counts** |
//!
//! Оба кончаются примитивом `Cameraman::MoveTo` (`sub_494300`), порт достаёт его через
//! [`super::world::ScriptWorld::camera_move_to`]; отличаются поиском цели, константой сглаживания и
//! частотой вызова.
//!
//! # `camfocus` — ПОЛЁТ фиксированной длины, не прыжок и не расстояние
//!
//! `{ДИЗ}` `0x633F20`, всё тело `update`:
//!
//! ```asm
//! 0x633f27  call 0x5c6a00                              ; now
//! 0x633f34  subss xmm0, dword ptr [esi + 0x24]         ; now - startTime
//! 0x633f39  comiss xmm0, dword ptr [0x682ab4]          ; the .rdata constant
//! 0x633f40  jb 0x633f46                                ; not yet -- keep going
//! 0x633f42  mov byte ptr [esi + 0x22], 1               ; done
//! ```
//!
//! `0x682AB4` — `00 00 00 3F` = `0.5f`. Акт кончается через полсекунды после старта, что бы ни
//! делала камера, поэтому `(camfocus(X) | wait(1))` даёт группу в одну секунду, а не `max(flight,
//! 1)`. ⚠️ Настоящий полёт — `0.5 + `[`crate::level::camera::Camera::FLIGHT_START_KEY_SECONDS`]` =
//! 0.6 с` (аргумент `MoveTo` — ВРЕМЯ конечного ключа на треке, начинающемся с `-0.1`); акт его не
//! ждёт, а считает свои полсекунды по часам уровня — десятая доля перекрытия от оригинала.
//!
//! # Ветка промаха
//!
//! `{ДИЗ}` два хвоста `0x633E20`. Цель найдена:
//!
//! ```asm
//! 0x633ec6  call 0x5c6a00                   ; now
//! 0x633ecb  fstp dword ptr [esi + 0x24]     ; startTime = now
//! 0x633ed8  mov dword ptr [esp], 0x3f000000 ; 0.5f
//! 0x633ee5  call 0x494300                   ; Cameraman::MoveTo
//! 0x633eeb  mov byte ptr [esi + 0x21], 1    ; started
//! ```
//!
//! Цель НЕ найдена:
//!
//! ```asm
//! 0x633ef5  call 0x5c6a00                            ; now
//! 0x633f02  subss xmm0, dword ptr [0x682ab4]         ; now - 0.5
//! 0x633f0b  mov byte ptr [esi + 0x21], 1             ; started
//! 0x633f0f  movss dword ptr [esi + 0x24], xmm0       ; startTime = now - 0.5
//! ```
//!
//! Часы сдвигаются назад на длительность акта, `update` видит `>= 0.5` сразу, и акт кончается за
//! кадр, не тронув камеру.
//!
//! # Три способа найти цель `camfocus` — в порядке оригинала
//!
//! 1. **Тело** — `sub_5C6A50(name)` по реестру сущностей, затем `sub_546990` за позицией.
//! 2. **Место смерти** — `sub_5C6A10(name)` = `sub_5CF450` по карте `PoL::TaskDatabase + 0x3C`; её
//!    пишет ОДИН писатель, эмиттер смерти ([`super::death_place`]): `camfocus(motty)` после смерти
//!    `motty` летит к месту, где он упал.
//! 3. **Объект уровня** — `sub_4315D0(objects, name)`, позиция по `+372/+376/+380`. `{ДАН}` нужно
//!    кампании: `camfocus(door_entrance02)` 12 раз, `camfocus(door_entr_01)` 6,
//!    `camfocus(super_door_a)` 3.
//!
//! ⚠️ У `camfollow` только шаг 1 (`{ПСК}` `0x631E70` зовёт `sub_5C6A50`), и он делается ОДИН раз в
//! `start`; `0x631EA0` перечитывает СОХРАНЁННЫЙ указатель (`if (*(this + 24) != nullptr)`), а не
//! имя. `camfollow`, чьего тела не было при старте акта, не наводится никогда.
//!
//! # `camspline(N[, t])` / `cam(N[, t])` — пролёт по ключам `.cameras`
//!
//! Оба слова — узел 42, класс `PoL::CamSplineAct` (vtable `0x69AA2C`; `start` `sub_631F90`,
//! `update` `sub_632150`). `{ПСК sub_631F90}`: камера берётся у уровня по имени (слот `+88`
//! уровня — карта `sub_41E3F0`, [`crate::data::level::cameras`]); `t == 0` — оба трека целиком,
//! иначе трек из двух ключей НАЧАЛЬНОЙ позы пролёта на `0` и `t`; трек — оператору
//! (`sub_494740` → `sub_4C65B0`, [`crate::level::camera::Camera::play_spline`]); конец акта = `now +
//! max(последние времена двух треков)`; `update` — `now − end >= 0`. Камеры нет — конец остаётся
//! нулём конструктора, акт кончается на первом `update`. Объект `sub_403F60()+32` — уровень
//! (`PoLGameLevel`, слот 32 мира), его слоты 72/76 — `sub_41E3E0`/`sub_420A40`, чтение и запись
//! байта `byte_70C048` «все этажи» (`{ДИЗ}`), того же, что переключает `Home`; лимит этажа рисовки
//! `(byte != 0) + 1` (`sub_420F30` → `oct_tree_drawer` `sub_417F40`: грань рисуется, если её этаж
//! `+12` не выше лимита). `start` запоминает байт в `+32` акта и ставит `1` — на время пролёта видны
//! крыши; `update` на конце возвращает запомненное (`sub_632150`). У порта — `floor_visibility`
//! ([`super::world::ScriptWorld::show_all_floors`]).
//! `{ДАН}` в актах ремастера и ВЗ 0 вхождений, файлов `.cameras` нет; живой пролёт — `prison`
//! `Camera01` доремастера 1.8 (сцена `Episode2::Scene1`, `kdrport_update/pc18`).
//!
//! `camset` — зарегистрированное слово без класса `PoL::*Act` и без вхождений: заглушка.

use super::act::ActCtx;
use super::ast::Arg;

/// `PoL::CamSplineAct::start` `0x631F90`: имя пролёта и необязательное время стоянки; ответ — длина
/// поставленного трека в секундах, `None` — пролёта у уровня нет.
pub fn spline_start(args: &[Arg], ctx: &mut ActCtx<'_>) -> Option<f32> {
    let name = subject(args)?;
    #[allow(clippy::cast_possible_truncation)]
    let hold = args.get(1).and_then(Arg::as_number).unwrap_or(0.0) as f32;
    let seconds = ctx.world().camera_spline(name, hold);
    if seconds.is_none() {
        eprintln!(
            "kdrport pol: camspline({name}) -- the level has no such camera; the act ends at once"
        );
    }
    seconds
}

/// `sys_id`/имя точки/имя объекта, которое несёт камерный глагол.
/// Пустая строка не находится ни в реестре, ни в карте, ни среди объектов — отдельной ветки не
/// нужно.
fn subject(args: &[Arg]) -> Option<&str> {
    args.first()
        .and_then(Arg::as_ident)
        .filter(|name| !name.is_empty())
}

/// `PoL::CameraFocusAct::start` `0x633E20`: разрешить цель тремя способами и при попадании
/// попросить камеру лететь [`super::act::CAMFOCUS_SECONDS`]. Отвечает, **найдена ли цель** —
/// единственный бит, нужный `super::act::LeafAct::start`: на `false` он сдвигает часы акта назад
/// на полсекунды (как `0x633F0F`), и акт кончается на первом `update`. Зовётся из `start`, в своём
/// кадре.
pub fn focus_start(args: &[Arg], ctx: &mut ActCtx<'_>) -> bool {
    let Some(name) = subject(args) else {
        eprintln!("kdrport pol: camfocus() -- no target named; the act ends at once");
        return false;
    };
    // Порядок оригинала несущий: имя, отвечающее в двух пространствах, разрешается в РАННЕЕ — тело
    // главнее места смерти, оба главнее объекта уровня. `{ДАН}` пространства пересекаются:
    // `police_car` и `mini_truck` — строки `Scripts/Spawn/*.txt` и одновременно аргументы
    // `camfocus` рядом с дверями вроде `door_entrance02`.
    let (source, point) = if let Some(point) = ctx.world().entity_position(name) {
        ("body", Some(point))
    } else if let Some(point) = super::death_place::of(name) {
        ("death place", Some(point))
    } else if let Some(point) = ctx.world().object_position(name) {
        ("object", Some(point))
    } else {
        ("nothing", None)
    };
    let Some(point) = point else {
        eprintln!(
            "kdrport pol: camfocus({name}) -- no body, no death place, no object; the act ends at once"
        );
        return false;
    };
    ctx.world()
        .camera_move_to(point, super::act::CAMFOCUS_SECONDS);
    eprintln!(
        "kdrport pol: camfocus({name}) -> {source} at {point:?}, flying for {}s",
        super::act::CAMFOCUS_SECONDS
    );
    true
}

/// `PoL::CamFollowAct::start` `0x631E70` — найти тело ОДИН раз и запомнить.
///
/// ```text
/// entity = sub_5C6A50(name);      ; this+24
/// if (entity) sub_514900(entity, this+8, 1);   ; subscribe as an observer
/// this+28 = 1;                    ; started -- unconditionally
/// ```
///
/// У порта нет указателя на сущность, запоминается ИМЯ; подписки наблюдателя нет: оригиналу она
/// нужна лишь чтобы сбросить указатель при смерти тела (`0x631E30` на втором vtable чистит `+16`),
/// а пропавшее имя здесь и так даёт `None`. ⚠️ Следствие «один раз» воспроизведено: ответ «было ли
/// тело» берётся сейчас, и если `false`, [`follow_update`] не делает ничего никогда.
pub fn follow_start(args: &[Arg], ctx: &mut ActCtx<'_>) -> bool {
    let Some(name) = subject(args) else {
        eprintln!("kdrport pol: camfollow() -- no target named; nothing will be followed");
        return false;
    };
    let found = ctx.world().entity_position(name).is_some();
    eprintln!("kdrport pol: camfollow({name}) -> found={found}");
    found
}

/// `PoL::CamFollowAct::update` `0x631EA0` — наводиться на тело заново КАЖДЫЙ кадр.
///
/// ```asm
/// 0x631ebe  mov dword ptr [esp], 0x3e4ccccd   ; = 0.2f
/// 0x631edc  call 0x494300                     ; Cameraman::MoveTo
/// ```
///
/// `attached` — ответ [`follow_start`]; охрана оригинала — сохранённый указатель (`if (*(this + 24)
/// != nullptr)`), здесь тот же тест по имени. **Константа сглаживания равна интервалу между
/// вызовами** (0.2 и там и там), поэтому слежение непрерывно: каждый новый полёт ключуется по
/// текущей позе камеры ([`crate::level::camera::Camera::fly_to`]) и заменяет прежний на лету; то же
/// у [`crate::logic::camera_take::EntityTake`]. ⚠️ Здесь интервал — ЛОГИЧЕСКИЙ КАДР, а не 0.2 с
/// (`0x631EA0` — обычный слот `update` без таймера): наведение переиздаётся чаще, чем у
/// `EntityTake`; безвредно по той же причине.
pub fn follow_update(args: &[Arg], attached: bool, ctx: &mut ActCtx<'_>) {
    if !attached {
        return;
    }
    let Some(name) = subject(args) else {
        return;
    };
    let Some(point) = ctx.world().entity_position(name) else {
        return;
    };
    ctx.world().camera_move_to(point, CAMFOLLOW_SMOOTHING);
}

/// Сглаживание `camfollow` в секундах — то же число, что [`super::act::CAMFOLLOW_SMOOTHING`];
/// `{ДИЗ}` непосредственное `0x3E4CCCCD` по `0x631EBE` = `0.2f`.
pub const CAMFOLLOW_SMOOTHING: f32 = super::act::CAMFOLLOW_SMOOTHING;
