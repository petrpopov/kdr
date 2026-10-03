//! ВЗЛОМ робота: фирменное действие героини, от липкого бита режима до строки в панели сообщений.
//!
//! Механику несут два класса: `GameFormDetail::HackCursorMgr` (vtable `0x694160`) проверяет курсор и считает шанс, `GameFormDetail::EntityHackManager` (vtable `0x693C60`) исполняет. `GameScreen::HackVehicleMgr` — не логика: измерено, 3080 из 3320 байт это общий виджет,
//! строка панели «мои взломанные боты», и принадлежит движку виджетов.
//!
//! # Цепочка от начала до конца
//!
//! ```text
//! H (sticky bit GameForm+40 bit 2, sub_56B700: *(this+10) ^= 4)
//!   -> cursor manager 3 = HackCursorMgr, OVER the whole sub_56ED30 chain
//!      test  (sub_562040): six gates, then chance = sub_527440(actor, target)
//!      click (sub_568FB0): clears the bit, fills the EntityHackManager singleton with
//!                          {hacker, robot, chance}, GameForm::runManager
//!   -> EntityHackManager
//!      slot 4 (sub_56DA70): approach first when the two are in different cells AND the
//!                           target's cell count is not 1
//!      slot 6 (sub_56FBF0): roll = sub_510BE0(); `chance <= roll` is the FAILURE test
//!         always:  event 0x30/0x31, **-10 MP**, one str_res line (sub_567AD0)
//!         success: force := 4 (Side::Player) FOREVER, hacker += tech.txt::expirience_for_hack,
//!                  the robot becomes the selected unit
//! ```
//!
//! # Три константы, от которых зависит правильность, каждая снята с инструкций
//!
//! * **Гейт мудрости НЕ строгий.** `0x562769`: `cmp esi, eax; jge`: равная мудрость проходит. Соседняя механика дверей ([`super::doors`]) использует СТРОГОЕ `wisdom > usewisdom` из `sub_566F50`: разные операторы соседних функций, делить нельзя.
//!   Следствие: гейт пускает только `wisdom_eff >= intelligence`, поэтому шанс никогда не ниже `30 %`, и [`success_chance`] нижнего зажима не нужен: зажим и есть гейт;
//! * **Успех — СТРОГОЕ `roll < chance`.** `sub_56FBF0` сравнивает `chance <= roll` и считает это провалом, так что шанс `1.0` всё равно проваливается на броске `1.0`, который [`super::rng::Lehmer::next_f32`] действительно может выдать (верх диапазона закрыт);
//! * **Цена — плоские 10 MP, платится и при ПРОВАЛЕ.** `sub_567AD0` зовёт `sub_518DF0(stats, -10)` на общем хвосте обоих исходов. Большее число на курсоре (`(cells - 1) * mp_per_hex + 10`, `0x5625DD`) — цена пути туда плюс это; сам взлом списывает только десять.

use super::people::TechKind;
use super::turn::Side;

/// `sub_567AD0` (`0x567AD0` → `sub_518DF0(stats, -10)`): цена одной попытки взлома, выиграл или проиграл.
pub const MP_COST: i32 = 10;

/// `[0x6822EC]` = `0.009999999776482582`: тот же множитель `0.01f`, что у `sub_52E700` для точности. **Умножение, а не деление на `100.0f`**: `100 * 0.01f` ровно `1.0f`, а `99 * 0.01f` не `0.99`, и золотая таблица `hack_chance.tsv` держит порт по битам, а не по десятичной записи.
pub const PERCENT: f32 = f32::from_bits(0x3C23_D70A);

/// `[0x682300]` = `2.0f`: сколько процентов стоит одно очко преимущества в мудрости.
pub const PER_WISDOM_POINT: f32 = 2.0;

/// `[0x68B6E0]` = `30.0f`: шанс при равной мудрости и (раз гейт ниже `jge`) наименьший шанс, который игра может предложить.
pub const BASE_PERCENT: f32 = 30.0;

/// Id события, которое `sub_518BA0` получает при успешном взломе (вызывающий `sub_567AD0`). `0x31` совпадает и с cue «замок открылся» у [`super::doors`]: столкновение настоящее, оба идут через один диспетчер событий сущности.
pub const EVENT_SUCCESS: u32 = 0x31;

/// Id события провала взлома.
pub const EVENT_FAILURE: u32 = 0x30;

/// Ключ `str_res.txt` строки успеха: `%s: робот %s взломан` (актёр, затем цель).
pub const SUCCESS_KEY: &str = "gf_hack_succeed";

/// Ключ `str_res.txt` строки провала: `%s: не могу взломать %s`.
pub const FAILURE_KEY: &str = "gf_hack_failed";

/// `sub_516C50`: ЭФФЕКТИВНАЯ мудрость тела: `mov eax, [ecx+0x48]; add eax, [ecx+0x20]`, то есть табличная база (`people.txt::wisdom`, dword 8 пула статов) ПЛЮС живой модификатор снаряжения (dword 18, [`super::implants::Bonuses::wisdom`]).
/// `wrapping_add`, потому что `add` оригинала заворачивается; поставляемое к краю не подходит, но золотая таблица `hack_wisdom_eff.tsv` исполняет оригинал на паре, которая подходит, и порт держится того же ответа, а не паники отладочной сборки.
/// `tech.txt` зовёт тот же стат `intelligence`, интерфейс «Интеллект» (`str_res.txt::tip_wisdom`): один параметр, три написания.
#[must_use]
pub fn wisdom_eff(base: i32, bonus: i32) -> i32 {
    base.wrapping_add(bonus)
}

/// `sub_517300`: строка `tech.txt` — РОБОТ (`cmp dword ptr [ecx+0x34], 1; sete al`, код колонки `type`): гейт 2 [`test`]. 37 строк `type = tech` (машины, автобусы, танки, ворота) отказываются здесь и до арифметики не доходят; измерено, у всех `intelligence = 0` и `expirience_for_hack = 0`,
/// отказом ничего не теряется. Независимо подтверждено другой подсистемой: ветка «нужен водитель» (`gf_no_driver`) отказывает роботу и требует [`is_tech`]: два предиката читают один код `type` и исключают друг друга. Та ветка принадлежит приказу ХОДЬБЫ, не клику (`GameScene::warn_if_the_move_order_has_no_driver`).
#[must_use]
pub fn is_robot(kind: TechKind) -> bool {
    kind == TechKind::Robot
}

/// `sub_517340`: «это ТЕХНИКА», парная к [`is_robot`] по тому же полю.
///
/// ```text
/// 0x517300  xor eax, eax; cmp dword ptr [ecx + 0x34], 1;   sete al; ret   ; sub_517300 «робот»
/// 0x517340  xor eax, eax; cmp dword ptr [ecx + 0x34], eax; sete al; ret   ; sub_517340 «техника»
/// ```
///
/// Один и тот же `прототип+0x34`, код колонки `type`, сравнивается с `1` и с `0`: `robot` даёт код `1`, `tech` код `0`. Читают три места: четвёртый проход выхода с уровня (`[ДИЗ 0x566920]`), щелчок по машине без водителя (`[ДИЗ 0x56BB99]`, `[ДИЗ 0x56BBD5]`) и курсор
/// (`CarrierTarget::is_shipment`); порт называл предикат нерасшифрованным и по этой ссылке исключал технику отряда из проверки выхода.
#[must_use]
pub fn is_tech(kind: TechKind) -> bool {
    kind == TechKind::Tech
}

/// `0x562769` (`cmp esi, eax; jge 0x5628A3`): гейт 6 [`test`]: может ли актёр вообще попытаться взломать этого робота. **Не строгий**, в отличие от теста мудрости [`super::doors::use_permission`].
#[must_use]
pub fn wisdom_gate(wisdom_eff: i32, intelligence: i32) -> bool {
    wisdom_eff >= intelligence
}

/// `sub_527440`: вероятность успеха взлома, `0.0..=1.0`.
///
/// ```text
/// 0x52746C  sub  esi, eax                  ; INTEGER difference, wisdom_eff - intelligence
/// 0x52746E  movd xmm0, esi / cvtdq2ps      ; ...then converted to float
/// 0x527476  mulss xmm0, [0x682300]         ; * 2.0f
/// 0x52747E  addss xmm0, [0x68B6E0]         ; + 30.0f
/// 0x527486  cvttss2si eax, xmm0            ; TRUNCATION toward zero, not rounding
/// 0x52748A  cmp  eax, 0x64 / jle           ; > 100 -> exactly 1.0f
/// 0x5274A4  mulss xmm0, [0x6822EC]         ; else percent * 0.01f
/// ```
///
/// Hex-Rays объявляет `double`, но возврат — `fld dword ptr [ebp-4]`: это **f32** (ловушка №4 брифа разведки). `cvttss2si` воспроизведён буквально, включая ответ вне диапазона (`0x80000000`), который собственный насыщающий `as i32` Rust скрыл бы. Достичь его может лишь синтетический вход
/// (`|wisdom_eff - intelligence|` за ~1e9); золотая таблица несёт такую строку всё равно: «порт и оригинал расходятся только там, куда никто не смотрит» — класс утверждений, ради которого оракул.
#[must_use]
pub fn success_chance(wisdom_eff: i32, intelligence: i32) -> f32 {
    let advantage = wisdom_eff.wrapping_sub(intelligence);
    let percent = truncate_to_i32(advantage as f32 * PER_WISDOM_POINT + BASE_PERCENT);
    if percent > 100 {
        1.0
    } else {
        percent as f32 * PERCENT
    }
}

/// `cvttss2si`: усечение к нулю и ответ «integer indefinite» `i32::MIN` для всего, что приёмник вместить не может (включая NaN); `as` Rust насыщает, а это другая функция ровно на входах, которые проверяет золотая таблица [`success_chance`].
#[must_use]
fn truncate_to_i32(value: f32) -> i32 {
    if (-2_147_483_648.0..2_147_483_648.0).contains(&value) {
        value as i32
    } else {
        i32::MIN
    }
}

/// Почему `HackCursorMgr::test` (`sub_562040`) отказал, в порядке гейтов оригинала; каждый несёт ключ `str_res`, который эта функция постит.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HackRefusal {
    /// Гейт 1: никто не выбран (`GameForm+48`).
    NobodySelected,
    /// Гейт 2: под курсором нет сущности или `sub_517300` говорит, что это не робот.
    NotHackable,
    /// Гейт 3: цель уже на стороне актёра; на практике уже взломана.
    SameForce,
    /// Гейт 4: `sub_52CBC0` (`AIUtilsDetail::AccessibilityCalcer`) до неё не доходит.
    OutOfRange,
    /// Гейт 5: меньше [`MP_COST`] очков хода при включённом учёте очков.
    NotEnoughMovePoints,
    /// Гейт 6: `wisdom_eff < intelligence` (`0x562769`).
    NotEnoughWisdom,
}

impl HackRefusal {
    /// Ключ `str_res.txt`, который `sub_562040` постит для этого отказа; сверено с поставляемой таблицей, существуют все шесть.
    #[must_use]
    pub fn str_res_key(self) -> &'static str {
        match self {
            HackRefusal::NobodySelected => "gf_no_hum",
            HackRefusal::NotHackable => "gf_no_ent_4_hack",
            // «Уже взломан.»: не ошибка перевода: гейт 3 стоит ДО дальности и мудрости, так что увидеть свою сторону под курсором взлома можно только на уже взятом боте.
            HackRefusal::SameForce => "gf_can_not_hack_teammate",
            HackRefusal::OutOfRange => "gf_out_of_rng",
            HackRefusal::NotEnoughMovePoints => "gf_no_mps",
            HackRefusal::NotEnoughWisdom => "gf_no_wisdom_4_hack",
        }
    }
}

/// Всё, по чему ветвится `sub_562040`, уже разрешённое вызывающим: та же форма, что у [`super::doors::use_permission`], по той же причине: гейты и есть механика, и их надо проверять без окна.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HackAttempt {
    /// Гейт 1: `GameForm+48`, выбран ли кто-то, кто действует.
    pub has_actor: bool,
    /// Гейт 2: `sub_517300(target->data)`.
    pub target_is_robot: bool,
    /// Гейт 3: `sub_516670(target) == sub_516670(actor)`.
    pub same_force: bool,
    /// Гейт 4: `sub_52CBC0(actor, target)`.
    pub reachable: bool,
    /// Гейт 5: ЖИВОЙ баланс актёра. `None` (порт не ведёт MP этого тела) читается нулём, что держало бы `stats[+0x0C]` оригинала для тела без пула.
    pub current_mp: Option<i32>,
    /// Лазейка гейта 5: `sub_5C3800() != 0` пропускает тест MP целиком. Это `combat_mode` порта, то есть **учёт MP ВКЛЮЧЁН** (та же инверсия, что у [`super::movepoints::spend_mp`]).
    pub mp_accounting: bool,
    /// `sub_516C50(actor)` ([`wisdom_eff`]).
    pub wisdom_eff: i32,
    /// `tech.txt::intelligence` цели (`sub_516C60`).
    pub intelligence: i32,
}

/// `HackCursorMgr::test` (`sub_562040`), сведённый к вердикту: шесть гейтов в порядке оригинала, затем шанс, который он пишет в `this+4` и отдаёт менеджеру на клике.
/// Шанс считается В МОМЕНТ НАВЕДЕНИЯ и сохраняется (`sub_568FB0`: `sub_56BA40(mgr, actor, target, this+4)`), так что бросок идёт против того самого числа, что показали игроку; порт сохраняет это, возвращая его здесь и неся до [`resolve`].
/// # Errors: первый отказавший гейт, [`HackRefusal`].
pub fn test(attempt: &HackAttempt) -> Result<f32, HackRefusal> {
    if !attempt.has_actor {
        return Err(HackRefusal::NobodySelected);
    }
    if !attempt.target_is_robot {
        return Err(HackRefusal::NotHackable);
    }
    if attempt.same_force {
        return Err(HackRefusal::SameForce);
    }
    if !attempt.reachable {
        return Err(HackRefusal::OutOfRange);
    }
    if attempt.mp_accounting && attempt.current_mp.unwrap_or(0) < MP_COST {
        return Err(HackRefusal::NotEnoughMovePoints);
    }
    if !wisdom_gate(attempt.wisdom_eff, attempt.intelligence) {
        return Err(HackRefusal::NotEnoughWisdom);
    }
    Ok(success_chance(attempt.wisdom_eff, attempt.intelligence))
}

/// Слот 4 `EntityHackManager` (`sub_56DA70`): нужно ли актёру идти к роботу до броска?
///
/// `[ДИЗ 0x56DA70]`, инструкция в инструкцию:
///
/// ```asm
/// 0x0056da74  mov  ebx, [edi+0Ch]      ; the actor
/// 0x0056da7b  mov  ecx, [edi+14h]      ; the target; either null -> `false`
/// 0x0056da83  call sub_59C750          ; …their REGISTRY NUMBERS
/// 0x0056da91  cmp  eax, esi
/// 0x0056da94  jz   short loc_56DABA    ; same entity -> `false`
/// 0x0056da96  push 3 / push 0 / push 0 / push [edi+0Ch]
/// 0x0056da9f  call sub_55C270          ; flood the actor's PASS FIELD
/// 0x0056daa4  push [edi+14h]
/// 0x0056daa7  call sub_55CAA0          ; &dword_70FFD0[3 * number(target)]
/// 0x0056dab1  cmp  dword ptr [eax], 1
/// 0x0056dab5  setnz al                 ; NOT one hop away -> walk there first
/// ```
///
/// Это заменяет неверное чтение. Таблицу принимали за «сколько клеток занимает тело цели» (`1 / 7 / 19`), и 18 из 22 поставляемых роботов (каждый `tiny`, то есть каждый дрон) оказывались взламываемы с другого конца карты. Но `sub_55C270` — `PathUtilsDetail::PassFieldCalcer`,
/// `dword_70FFD0` её выходная таблица (`0x70FFD0`…`0x710BD0` = 3 dword × **256**, число слотов реестра), три dword — `{cost, x, y}`, ровно [`super::path::Blocker`]. `sub_55CC20` читает первый dword против `-1` для «встретила ли волна сущность вообще», а слот 1 (`sub_5683A0`) кормит
/// `[1]`/`[2]` в `sub_55C2E0` как гекс, КУДА ИДТИ. Размер тела не входит вовсе: подход пропускается, только когда цель уже в одном шаге.
/// `blocker_cost` — [`super::path::Blocker::cost`] цели из поля, залитого от гекса актёра; `None`, когда волна её не достигла (оригинал пишет `-1`), что тоже «не в одном шаге».
#[must_use]
pub fn needs_approach(actor: usize, target: usize, blocker_cost: Option<u32>) -> bool {
    actor != target && blocker_cost != Some(1)
}

/// Что сделала одна попытка: весь ответ [`resolve`], чтобы вызывающий применял его, а не решал заново.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HackOutcome {
    pub success: bool,
    /// Шанс, против которого брошен бросок, перенесённый из [`test`].
    pub chance: f32,
    /// Выборка `sub_510BE0`.
    pub roll: f32,
    /// Ключ `str_res.txt` строки, которую постит `sub_56E350`: [`SUCCESS_KEY`]/[`FAILURE_KEY`].
    pub message_key: &'static str,
    /// Событие сущности, которое поднимает `sub_518BA0`: [`EVENT_SUCCESS`]/[`EVENT_FAILURE`].
    pub event: u32,
    /// Всегда [`MP_COST`]: `sub_567AD0` идёт на общем хвосте обеих ветвей.
    pub mp_cost: i32,
    /// `tech.txt::expirience_for_hack` при успехе, иначе `0` (`sub_537FB0` → `sub_526650`). Опечатка в написании колонки принадлежит оригиналу; порт её хранит (`expirience_for_hack` в `people.rs`) и здесь тоже не «чинит».
    pub experience: i32,
    /// Сторона, к которой робот присоединяется при успехе: `sub_5287F0(target, 4)` и [`super::turn::Side::Player`]`.code() == 4` — одно число. **Необратимо**: у `sub_5287F0` три вызывающих во всём образе, ни один не таймер и не хук конца хода, и ничто не восстанавливает прежнюю силу.
    pub joins: Option<Side>,
    /// `sub_56B0E0(GameForm(), target, 0)`: взломанный робот сразу становится ВЫБРАННЫМ юнитом.
    pub select_target: bool,
}

/// Сравнение `sub_56FBF0`: оригинал проверяет `chance <= roll` и называет это ПРОВАЛОМ, так что успех — строгое `roll < chance`. Отдельный предикат, потому что ошибка в обратную сторону в игре невидима (взлом чуть чаще проходит), а шанс `1.0` действительно может провалиться (док модуля).
#[must_use]
pub fn succeeds(chance: f32, roll: f32) -> bool {
    roll < chance
}

/// Слот 6 `EntityHackManager` (`sub_56FBF0`) и его хвост логирования (`sub_567AD0`): что делает одна попытка взлома при шансе, посчитанном [`test`], и одной выборке [`super::rng::Lehmer::next_f32`] (`sub_510BE0`, побитно покрыта `oracle/gold/rng_real_draw.tsv`).
#[must_use]
pub fn resolve(chance: f32, roll: f32, experience_for_hack: i32) -> HackOutcome {
    let success = succeeds(chance, roll);
    HackOutcome {
        success,
        chance,
        roll,
        message_key: if success { SUCCESS_KEY } else { FAILURE_KEY },
        event: if success {
            EVENT_SUCCESS
        } else {
            EVENT_FAILURE
        },
        // Обе ветви падают в `sub_567AD0`, и она списывает безусловно: ПРОВАЛЕННЫЙ взлом стоит полные десять очков.
        mp_cost: MP_COST,
        experience: if success { experience_for_hack } else { 0 },
        joins: success.then_some(Side::Player),
        select_target: success,
    }
}

/// `sub_56B700`: липкий бит режима, `*(GameForm + 40) ^= 4`. XOR, не установка: клавиша переключает, а `HackCursorMgr::onClick` (`sub_568FB0`) зовёт ту же функцию, чтобы СНЯТЬ режим после клика: одно нажатие взводит ровно один взлом.
#[must_use]
pub fn toggle_hack_mode(mode: bool) -> bool {
    !mode
}

#[cfg(test)]
mod tests {

    /// `sub_517300` и `sub_517340` читают ОДНО поле `прототип+0x34` (`== 1` против `== 0`) и потому исключают друг друга: робот не «техника», техника не робот, а неизвестное слово колонки `type` ни то ни другое.
    #[test]
    fn the_robot_and_the_tech_predicates_read_one_field_and_exclude_each_other() {
        for kind in [TechKind::Robot, TechKind::Tech, TechKind::Unknown] {
            assert!(
                !(is_robot(kind) && is_tech(kind)),
                "{kind:?} прошёл оба предиката сразу"
            );
        }
        assert!(is_robot(TechKind::Robot) && !is_tech(TechKind::Robot));
        assert!(is_tech(TechKind::Tech) && !is_robot(TechKind::Tech));
        assert!(!is_robot(TechKind::Unknown) && !is_tech(TechKind::Unknown));
    }
    use super::*;

    /// Поставляемая пара, вокруг которой сбалансирована механика: `people.txt::player` `wisdom 70`, `tech.txt::patrol_drone` `intelligence 60`.
    const PLAYER_WISDOM: i32 = 70;
    const DRONE_INTELLIGENCE: i32 = 60;

    fn attempt() -> HackAttempt {
        HackAttempt {
            has_actor: true,
            target_is_robot: true,
            same_force: false,
            reachable: true,
            current_mp: Some(30),
            mp_accounting: true,
            wisdom_eff: PLAYER_WISDOM,
            intelligence: DRONE_INTELLIGENCE,
        }
    }

    #[test]
    fn the_chance_is_two_percent_a_point_over_thirty() {
        // (70 - 60) * 2 + 30 = 50
        assert_eq!(success_chance(70, 60), 50.0 * PERCENT);
        // Равная мудрость — пол, который оставляет гейт: ровно 30 %.
        assert_eq!(success_chance(60, 60), 30.0 * PERCENT);
        // 35 очков преимущества ровно 100, и `100 * 0.01f` ровно 1.0f...
        assert_eq!(success_chance(95, 60).to_bits(), 1.0_f32.to_bits());
        // ...а 36 пересекает `cmp eax, 0x64` и берёт литеральную ветку `1.0f`. То же значение, другая инструкция: таблица доказывает обе.
        assert_eq!(success_chance(96, 60).to_bits(), 1.0_f32.to_bits());
        // 99 процентов НЕ 0.99: оригинал умножает на 0.01f.
        assert_ne!(success_chance(94, 60), 0.99);
    }

    #[test]
    fn the_wisdom_gate_is_not_strict_unlike_the_door_one() {
        assert!(wisdom_gate(60, 60), "0x56276B is `jge`, not `jg`");
        assert!(!wisdom_gate(59, 60));
        // ...и из-за гейта шанс никогда не предлагается ниже 30 %.
        for intelligence in 0..300 {
            for advantage in 0..80 {
                let chance = success_chance(intelligence + advantage, intelligence);
                assert!(chance >= 30.0 * PERCENT, "{chance} at +{advantage}");
            }
        }
    }

    #[test]
    fn the_gates_refuse_in_the_originals_own_order() {
        assert_eq!(test(&attempt()), Ok(success_chance(70, 60)));

        // Гейт 1 побеждает всё остальное неверное.
        let mut broken = attempt();
        broken.has_actor = false;
        broken.target_is_robot = false;
        broken.same_force = true;
        assert_eq!(test(&broken), Err(HackRefusal::NobodySelected));

        let mut not_a_robot = attempt();
        not_a_robot.target_is_robot = false;
        not_a_robot.same_force = true;
        assert_eq!(test(&not_a_robot), Err(HackRefusal::NotHackable));

        // Гейт 3 стоит ДО дальности и мудрости: уже взломанный бот говорит «Уже взломан.», а не «Вне пределов досягаемости».
        let mut ours = attempt();
        ours.same_force = true;
        ours.reachable = false;
        ours.wisdom_eff = 0;
        assert_eq!(test(&ours), Err(HackRefusal::SameForce));

        let mut far = attempt();
        far.reachable = false;
        far.current_mp = Some(0);
        assert_eq!(test(&far), Err(HackRefusal::OutOfRange));

        let mut broke = attempt();
        broke.current_mp = Some(MP_COST - 1);
        broke.wisdom_eff = 0;
        assert_eq!(test(&broke), Err(HackRefusal::NotEnoughMovePoints));

        let mut dim = attempt();
        dim.wisdom_eff = DRONE_INTELLIGENCE - 1;
        assert_eq!(test(&dim), Err(HackRefusal::NotEnoughWisdom));
    }

    #[test]
    fn out_of_combat_the_move_points_are_not_checked_at_all() {
        let mut broke = attempt();
        broke.current_mp = Some(0);
        broke.mp_accounting = false;
        assert!(test(&broke).is_ok(), "sub_5C3800 skips gate 5 entirely");
        broke.mp_accounting = true;
        assert_eq!(test(&broke), Err(HackRefusal::NotEnoughMovePoints));
        // Тело, MP которого порт не ведёт, читается нулём, а не «без предела».
        let mut untracked = attempt();
        untracked.current_mp = None;
        assert_eq!(test(&untracked), Err(HackRefusal::NotEnoughMovePoints));
    }

    #[test]
    fn every_refusal_names_a_key_the_shipped_table_carries() {
        let keys: Vec<&str> = [
            HackRefusal::NobodySelected,
            HackRefusal::NotHackable,
            HackRefusal::SameForce,
            HackRefusal::OutOfRange,
            HackRefusal::NotEnoughMovePoints,
            HackRefusal::NotEnoughWisdom,
        ]
        .into_iter()
        .map(HackRefusal::str_res_key)
        .collect();
        assert_eq!(
            keys,
            vec![
                "gf_no_hum",
                "gf_no_ent_4_hack",
                "gf_can_not_hack_teammate",
                "gf_out_of_rng",
                "gf_no_mps",
                "gf_no_wisdom_4_hack",
            ]
        );
    }

    #[test]
    fn success_is_the_strict_comparison_and_a_full_chance_can_still_fail() {
        assert!(succeeds(0.5, 0.499_999_97));
        // `chance <= roll` — ветка провала оригинала: равенство проваливается.
        assert!(!succeeds(0.5, 0.5));
        assert!(!succeeds(0.5, 0.5000001));
        // Причуда, которую надо сохранить: `Lehmer::next_f32` действительно может вернуть 1.0.
        assert!(!succeeds(1.0, 1.0));
        assert!(succeeds(1.0, 0.999_999_9));
        // ...и нулевой шанс не удаётся никогда: выборка не бывает отрицательной.
        assert!(!succeeds(0.0, 0.0));
    }

    #[test]
    fn a_failed_hack_still_costs_the_full_ten_points_and_gives_nothing() {
        let failed = resolve(0.5, 0.75, 300);
        assert!(!failed.success);
        assert_eq!(failed.mp_cost, MP_COST);
        assert_eq!(failed.experience, 0);
        assert_eq!(failed.joins, None);
        assert!(!failed.select_target);
        assert_eq!(failed.message_key, FAILURE_KEY);
        assert_eq!(failed.event, EVENT_FAILURE);
    }

    #[test]
    fn a_successful_hack_moves_the_robot_to_side_four_and_pays_the_experience() {
        let won = resolve(0.5, 0.25, 300);
        assert!(won.success);
        assert_eq!(won.mp_cost, MP_COST, "the ten is paid on BOTH branches");
        assert_eq!(won.experience, 300);
        assert_eq!(won.joins, Some(Side::Player));
        assert_eq!(won.joins.map(Side::code), Some(4), "sub_5287F0(target, 4)");
        assert!(won.select_target, "sub_56B0E0 selects the hacked robot");
        assert_eq!(won.message_key, SUCCESS_KEY);
        assert_eq!(won.event, EVENT_SUCCESS);
    }

    #[test]
    fn only_a_robot_row_is_hackable() {
        assert!(is_robot(TechKind::Robot));
        assert!(!is_robot(TechKind::Tech));
        assert!(!is_robot(TechKind::Unknown));
    }

    #[test]
    fn the_effective_wisdom_is_the_base_plus_the_worn_bonus() {
        assert_eq!(wisdom_eff(70, 0), 70);
        assert_eq!(wisdom_eff(70, 15), 85);
        // ...и `add` оригинала заворачивается, а не ловится.
        assert_eq!(wisdom_eff(i32::MAX, 1), i32::MIN);
    }

    #[test]
    fn an_approach_is_skipped_only_when_the_target_is_one_hop_away() {
        // `cmp dword [eax], 1; setnz al`; размер тела в нём нигде не участвует.
        assert!(!needs_approach(3, 40, Some(1)), "already next to the robot");
        assert!(needs_approach(3, 40, Some(2)), "two hops: walk there first");
        assert!(needs_approach(3, 40, Some(9)), "nine hops: same answer");
        assert!(
            needs_approach(3, 40, None),
            "the wave never met it -- the original's own `-1`"
        );
        assert!(
            !needs_approach(7, 7, None),
            "same entity: `cmp eax, esi; jz` answers before the field is ever flooded"
        );
    }

    #[test]
    fn the_mode_bit_toggles_rather_than_setting() {
        assert!(toggle_hack_mode(false));
        assert!(!toggle_hack_mode(true), "sub_56B700 is an XOR");
    }
}
