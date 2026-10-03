//! Диспетчер окончания клипа у СТОЯЩЕГО тела из `Person::update` (`sub_44AF50` зовёт `sub_443880`) и его собственный регулятор частоты: что играет стоящее тело дальше, когда текущий клип кончился, и как часто это решение вообще позволено принимать. Чистая логика: ни ресурсов GPU, ни файлов видов/клипов;
//! единственный вызывающий — `crate::level::skin_pass`, подающий настоящие пулы клипов тел.
//!
//! # Почему действие тела — битовая маска
//!
//! Оригинал упаковывает текущее действие тела как маску, где позиция бита — индекс строки действия в блоке стойки `species/*.txt` (`crate::model::species::Action`: `0 Lazy, 1 Stay, 2 Hurt, ..., 14 AimShootRecoil`; [`bit`] — ровно `1 << discriminant`). `sub_443880`/`sub_448B40` ветвятся по побитовому AND
//! с малыми константами, покрывающими НЕСКОЛЬКО действий сразу (`0x1E07`, `0x118`, `0x1C052`), а не по одной ветке `match` на действие: [`ONE_SHOT_MASK`]/[`LOOPING_MASK`]/[`RETRIGGERABLE_MASK`], каждая измерена по дизассемблеру (`sub_443880`, `sub_448B40`, `sub_44AF50`).
//!
//! # Диспетчер (`sub_443880`)
//!
//! Когда прошло время конца текущего клипа, происходит ровно одно из трёх по ГРУППЕ, в которую попадает единственный бит текущего действия (особых случаев на действие нет):
//!
//! * **Одноразовые** ([`ONE_SHOT_MASK`]: `Lazy`, `Stay`, `Hurt`, `Fall`, `Use`, `Knockout`, `Reload`): тело всегда заканчивает на [`crate::model::species::Action::Stay`], КРОМЕ случая, когда уже `Stay`: тогда бросок `rand() < 2000` (из `32768`, ~6.1%) отправляет его в `Lazy`.
//!   Поэтому **`Lazy -> Lazy` невозможен**: конец `Lazy` всегда даёт `Stay` (бросок срабатывает только ИЗ `Stay`), и перед следующим `Lazy` всегда хотя бы один клип `Stay` ([`dispatch`]);
//! * **Циклические** ([`LOOPING_MASK`]: `Walk`, `Turn`, `Run`): играет то же действие, лишь заново выбранный вариант, с почти мгновенным смешиванием `0.01`с (измерено: float-аргумент `sub_443880` `1008981770` декодируется в `0.009999999776...`); идёт через другой слот vtable, чем одноразовая ветка (`set_animation`, не `set_action`), так что охрана [`should_restart`] к нему не применяется;
//! * **Остальное** (`Shoot`, `ShootRecoil`, `Death`, `AimShoot`, `AimShootRecoil` и любое действие вне этих 15): ничего; тело замирает на последней позе кончившегося клипа. Ни одно стоящее тело данных сюда сегодня не доходит (боевых переходов стоящего тела пока нет); оставлено настоящим проверяемым исходом, а не `unreachable!()`, потому что боевой слой сделает ветку достижимой.
//!
//! # Ранний выход `set_action` (`sub_448B40`)
//!
//! Запрос ТОГО ЖЕ действия, что тело уже играет, обычно no-op (клип не трогается), ЕСЛИ только бит текущего действия не в [`RETRIGGERABLE_MASK`] (`Stay`, `Turn`, `ShootRecoil`, `AimShootRecoil`; измеренная константа `0x1C052` ставит ещё два бита без аналога среди 15 вариантов [`crate::model::species::Action`], здесь опущены,
//! потому что бит `current` не может быть ими). Запрос действительно ДРУГОГО действия всегда перезапускает, независимо от маски ([`should_restart`]). Поэтому `set_action(Stay)` поверх играющего `Stay` перезапускает его (свежий вариант, с нуля), а тот же запрос поверх `Lazy` нет (не наблюдается: [`dispatch`] не просит `Lazy` при текущем `Lazy`).
//! Оригинал на переходе `Stay -> Lazy` ещё сбрасывает пер-телесный флаг «действие заблокировано» (`this + 596`); аналогичной блокировки в крейте нет (ничто не вытесняет действие стоящего тела), сбрасывать нечего.
//!
//! # Собственный регулятор `Person::update` (`sub_44AF50`)
//!
//! ПРОВЕРКА «клип кончился» идёт не чаще 3 раз в секунду на тело, а не каждый кадр: `sub_44AF50` гейтит весь тяжёлый блок тела по `now - last >= `[`UPDATE_THROTTLE_SECONDS`] (измерено `0.33333299`, не круглое `1.0 / 3.0`) и при каждом открытии гейта (независимо от того, кончился ли клип)
//! переназначает `last` в `now +` пер-телесный джиттер ([`throttle_jitter_seconds`]), чтобы толпа одинаковых тел не пересчитывалась в один кадр. Выборка ТЕКУЩЕЙ позы для отрисовки этим не гейтится (`crate::level::skin_pass::Instance::update`): гейтится лишь решение «пора выбрать следующий клип».
use crate::logic::rng::Lehmer;
use crate::model::species::Action;

/// `1 << action`: индекс строки (то же нумерование, что `crate::model::species::Action` заявляет для порядка строк `species/*.txt`).
const fn bit(action: Action) -> u32 {
    1 << action as u32
}

/// `0x1E07` из `sub_443880` (измерено): все действия, чей кончившийся клип идёт через одноразовое разрешение `Stay`-или-`Lazy`.
const ONE_SHOT_MASK: u32 = bit(Action::Lazy)
    | bit(Action::Stay)
    | bit(Action::Hurt)
    | bit(Action::Fall)
    | bit(Action::Use)
    | bit(Action::Knockout)
    | bit(Action::Reload);

/// `0x118` из `sub_443880` (измерено): все действия, заново выбирающие вариант СЕБЯ с почти мгновенным смешиванием, а не меняющие действие.
const LOOPING_MASK: u32 = bit(Action::Walk) | bit(Action::Turn) | bit(Action::Run);

/// `0x1C052` из `sub_448B40` (измерено), ограниченное битами, которые дают 15 вариантов [`Action`] крейта (два опущенных бита, [`should_restart`]).
const RETRIGGERABLE_MASK: u32 =
    bit(Action::Stay) | bit(Action::Turn) | bit(Action::ShootRecoil) | bit(Action::AimShootRecoil);

/// Бросок `rand() < 2000` из `sub_443880`: числитель...
const STAY_TO_LAZY_ROLL_NUMERATOR: u32 = 2_000;
/// ...из этого знаменателя: оба измерены по `cmp eax, 7D0h` (`0x7D0 == 2000`) против голого `rand()`, чей диапазон оригинала крейт приближает как `0..32768` (`crate::logic::rng::Lehmer::next_below`: точный битовый шаблон `sub_50B750` порт воспроизвести не может, только честно равномерную выборку того же диапазона).
const STAY_TO_LAZY_ROLL_DENOMINATOR: u32 = 32_768;

/// Float-аргумент `sub_443880` в `set_animation` циклической ветки, декодированный (`1008981770` -> `0.009999999776...`): почти мгновенное смешивание, а не жёсткий разрез, так что смена циклического варианта сглаживается, а не прыгает.
pub const LOOP_REROLL_BLEND_SECONDS: f32 = 0.01;

/// Регулятор обновления тела `sub_44AF50` в секундах (измерено `0.33333299`, сохранено бит в бит, не округлено до `1.0 / 3.0`). Записано `0.333_333` лишь потому, что точность `f32` отображает оба литерала в один битовый шаблон; `clippy::excessive_precision` иначе отметил бы лишние цифры.
pub const UPDATE_THROTTLE_SECONDS: f32 = 0.333_333;

/// Делитель джиттера регулятора на теле в `sub_44AF50` (`this + 592`, `k` в формуле дока): оригинал читает его на теле; порт не проследил, где он ставится, все тела берут поставляемое умолчание `1.0`.
const PERSON_K: f32 = 1.0;

/// Что решил [`dispatch`] для следующего шага кончившегося клипа тела (док модуля: соответствие вариантов оригиналу).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DispatchOutcome {
    /// Одноразовая группа: играть `action` дальше со свежевыбранным вариантом ЕГО пула, смешиваясь за [`requested_blend_seconds`]`(action)` (с обычным ограничением [`crate::model::pose::Clip::blend_duration`]).
    Switch { action: Action },
    /// Циклическая группа: то же действие, свежевыбранный вариант, смешивание за [`LOOP_REROLL_BLEND_SECONDS`].
    Reroll,
    /// Остальные действия: ничего, тело замирает на последней позе клипа. Через таблицу диспетчера крейта сегодня недостижимо; оставлено настоящим, а не `unreachable!()`, для боевого слоя.
    Freeze,
}

/// В какую из ТРЁХ групп `sub_443880` попадает бит действия: классификация, по которой ветвится сам [`dispatch`]; вынесена, чтобы вызывающий, которому нужна только группа (без клипа и без `rng`), мог спросить, не делая вид, что клип кончился.
/// Единственный такой вызывающий — `crate::level::scene::PlayingAction::loops`: оригинал вообще не хранит флаг «клип зациклен» на сущности (поля анимации сущности `+0x150`, `+0x154`, `+0x158`, `+0x15C`, `+0x160`), а выводит ответ из маски действия каждый раз, когда клип кончается, то есть это и есть.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    /// [`ONE_SHOT_MASK`]: разрешается в `Stay` (или из `Stay` бросает на `Lazy`).
    OneShot,
    /// [`LOOPING_MASK`]: то же действие, свежевыбранный вариант.
    Looping,
    /// Ни та, ни другая маска: тело замирает на последней позе клипа.
    Freezing,
}

/// [`Group`] действия по тем же двум измеренным константам, что у [`dispatch`].
#[must_use]
pub const fn dispatch_group(action: Action) -> Group {
    let action_bit = bit(action);
    if action_bit & ONE_SHOT_MASK != 0 {
        Group::OneShot
    } else if action_bit & LOOPING_MASK != 0 {
        Group::Looping
    } else {
        Group::Freezing
    }
}

/// `sub_443880`: что делает тело, играющее `current`, когда клип кончился. `rng` берётся ровно один раз, только для броска `Stay -> Lazy`; ОТДЕЛЬНАЯ выборка, ЧТО играть из пула разрешённого действия, дело вызывающего (`crate::level::skin_pass::Instance::update`), как у оригинала бросок и последующий выбор варианта — два независимых `rand()`.
#[must_use]
pub fn dispatch(current: Action, rng: &mut Lehmer) -> DispatchOutcome {
    match dispatch_group(current) {
        Group::OneShot => {
            let next = if current == Action::Stay
                && rng.next_below(STAY_TO_LAZY_ROLL_DENOMINATOR) < STAY_TO_LAZY_ROLL_NUMERATOR
            {
                Action::Lazy
            } else {
                Action::Stay
            };
            DispatchOutcome::Switch { action: next }
        }
        Group::Looping => DispatchOutcome::Reroll,
        Group::Freezing => DispatchOutcome::Freeze,
    }
}

/// Ранний выход `sub_448B40`: перезапустит ли клип `set_action(requested)` у тела, играющего `current`. Всегда `true`, когда они различаются (собственная охрана оригинала `current != requested` обходит проверку маски целиком); когда ТО ЖЕ действие, только если бит `current` в [`RETRIGGERABLE_MASK`].
#[must_use]
pub fn should_restart(current: Action, requested: Action) -> bool {
    current != requested || bit(current) & RETRIGGERABLE_MASK != 0
}

/// Пер-действенная таблица длительностей смешивания `sub_448B40` (измеренные float-константы `0.9`/`0.5`/`1.5`) для `action` [`DispatchOutcome::Switch`]. Для [`DispatchOutcome::Reroll`] берётся отдельная [`LOOP_REROLL_BLEND_SECONDS`], эта таблица не спрашивается.
#[must_use]
pub const fn requested_blend_seconds(action: Action) -> f32 {
    match action {
        Action::Lazy | Action::Stay => 0.9,
        Action::Walk | Action::Turn | Action::Run => 0.5,
        // Строки ОТДАЧИ — почти мгновенный разрез, а не смешивание. Доказано дизассемблером, `sub_448B40` по `0x448BE7..0x448C30`: маска действия проверяется `cmp ebx, 0x40; je 0x448c0e` (`ShootRecoil`, бит 6) и `cmp ebx, 0x4000; je 0x448c0e`
        // (`AimShootRecoil`, бит 14), а `0x448C0E` — `movss xmm0, [0x6822ec]`; байты по `0x6822EC` `0a d7 23 3c` = `0.009999999776`. Остальное действительно `1.5` из `[0x6849EC]`. Зримо важно: клип отдачи длится долю секунды, и запрос смешивания в `1.5` с (с ограничением длиной клипа, `crate::model::pose::Clip::blend_duration`)
        // превращал выстрел в перекрёстное затухание от прежней позы и проглатывал его.
        Action::ShootRecoil | Action::AimShootRecoil => LOOP_REROLL_BLEND_SECONDS,
        _ => 1.5,
    }
}

/// Пер-телесный джиттер регулятора `sub_44AF50` (формула дока): `((rand() / 32768) - 0.5) / (2 * 31 * k)`, `k` = [`PERSON_K`]. Прибавляется к `now`, чтобы назначить СЛЕДУЮЩИЙ момент, когда проверка диспетчера тела вообще позволена: толпа тел с одним ритмом не пересчитывается в один кадр.
#[must_use]
pub fn throttle_jitter_seconds(rng: &mut Lehmer) -> f32 {
    let draw =
        rng.next_below(STAY_TO_LAZY_ROLL_DENOMINATOR) as f32 / STAY_TO_LAZY_ROLL_DENOMINATOR as f32;
    (draw - 0.5) / (2.0 * 31.0 * PERSON_K)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Мутационное покрытие: мутация, убирающая охрану `current == Action::Stay` (бросок на КАЖДОМ одноразовом, а не только на `Stay`), оставляет тест красным: конец `Lazy` всегда разрешается в `Stay` независимо от состояния ГСЧ; несколько зёрен, чтобы ни одно «случайно не бросило в `Lazy`» иначе.
    #[test]
    fn lazy_always_resolves_to_stay_never_back_to_lazy() {
        for seed in [1, 2, 3, 42, 12_345, 999_999] {
            let mut rng = Lehmer::new(seed);
            let outcome = dispatch(Action::Lazy, &mut rng);
            assert_eq!(
                outcome,
                DispatchOutcome::Switch {
                    action: Action::Stay
                },
                "Lazy finishing must always switch to Stay (seed {seed})"
            );
        }
    }

    /// Любое другое одноразовое действие кроме `Stay` тоже всегда разрешается в `Stay`: бросает только сам `Stay`. Мутация, расширяющая условие броска (например `current != Action::Walk`), отправила бы `Hurt`/`Fall`/... хотя бы иногда в `Lazy`, что ловится по многим зёрнам.
    #[test]
    fn every_other_one_shot_action_always_resolves_to_stay() {
        for action in [
            Action::Hurt,
            Action::Fall,
            Action::Use,
            Action::Knockout,
            Action::Reload,
        ] {
            for seed in [1, 7, 2024, 500_000] {
                let mut rng = Lehmer::new(seed);
                assert_eq!(
                    dispatch(action, &mut rng),
                    DispatchOutcome::Switch {
                        action: Action::Stay
                    },
                    "{action:?} finishing must resolve to Stay (seed {seed})"
                );
            }
        }
    }

    /// Статистическое покрытие ровно `2000/32768` (~6.1%), а не «на глаз»: фиксированное зерно, много независимых окончаний `Stay` (пересев нового генератора на каждую выборку: проводки «прокрутить клип тела тысячу раз» у крейта нет, а пересев со счётчиком — честная замена независимых потоков множества тел),
    /// и доля `Lazy` должна лечь рядом с литералом `2000.0 / 32768.0`, а НЕ с [`STAY_TO_LAZY_ROLL_NUMERATOR`]/[`STAY_TO_LAZY_ROLL_DENOMINATOR`]: «ожидаемое» из тех же констант под тестом было бы тавтологией (мутация любой сдвинула бы `observed` и `expected` вместе; проверено мутацией числителя на прежней версии с константами).
    /// Биномиальное стандартное отклонение при `p=0.061`, `n=200_000` около `0.00054` (`0.054` п.п.), с запасом внутри допуска `0.5` п.п., так что не мигает; сдвиг числителя на пару сотен (`2000 -> 2400`) виден, сдвиг на `+-1` от шума при этой выборке не отличить и не заявляется.
    #[test]
    fn stay_to_lazy_roll_matches_the_measured_2000_of_32768_probability() {
        let trials = 200_000u32;
        let mut lazy_count = 0u32;
        for seed in 1..=trials {
            let mut rng = Lehmer::new(seed);
            if dispatch(Action::Stay, &mut rng)
                == (DispatchOutcome::Switch {
                    action: Action::Lazy,
                })
            {
                lazy_count += 1;
            }
        }
        let observed = f64::from(lazy_count) / f64::from(trials);
        let expected = 2000.0 / 32768.0;
        assert!(
            (observed - expected).abs() < 0.005,
            "observed Lazy fraction {observed} too far from the measured {expected} (2000/32768)"
        );
    }

    /// Мутация, отправляющая `Walk`/`Turn`/`Run` в [`DispatchOutcome::Switch`] вместо [`DispatchOutcome::Reroll`] (слияние циклической группы с одноразовой), ловится здесь.
    #[test]
    fn looping_actions_reroll_the_same_action_not_switch() {
        for action in [Action::Walk, Action::Turn, Action::Run] {
            let mut rng = Lehmer::new(1);
            assert_eq!(dispatch(action, &mut rng), DispatchOutcome::Reroll);
        }
    }

    /// Мутация, пропускающая боевые действия в [`DispatchOutcome::Reroll`] или `Switch` (вместо замирания), видимо перезапускала бы позу посреди отдачи; закрепляет замирание для всей оставшейся группы из дока модуля.
    #[test]
    fn every_remaining_action_freezes() {
        for action in [
            Action::Shoot,
            Action::ShootRecoil,
            Action::Death,
            Action::AimShoot,
            Action::AimShootRecoil,
        ] {
            let mut rng = Lehmer::new(1);
            assert_eq!(dispatch(action, &mut rng), DispatchOutcome::Freeze);
        }
    }

    /// `dispatch` не должен брать `rng` для тела, не стоящего в `Stay` (бросок только у `Stay`): проверяется тем, что состояние генератора не тронуто для каждого одноразового кроме `Stay` и для каждого циклического/замирающего действия.
    #[test]
    fn dispatch_only_draws_rng_when_current_action_is_stay() {
        for action in Action::ALL {
            if action == Action::Stay {
                continue;
            }
            let mut rng = Lehmer::new(2024);
            let before = rng;
            let _ = dispatch(action, &mut rng);
            assert_eq!(
                rng, before,
                "{action:?} must not consume any RNG draw, only Stay does"
            );
        }
    }

    /// Запрос того же действия против ретриггерного текущего перезапускает.
    #[test]
    fn same_action_request_restarts_when_current_is_retriggerable() {
        for action in [
            Action::Stay,
            Action::Turn,
            Action::ShootRecoil,
            Action::AimShootRecoil,
        ] {
            assert!(
                should_restart(action, action),
                "{action:?} playing on top of itself must restart"
            );
        }
    }

    /// Запрос того же действия против НЕ ретриггерного текущего НЕ перезапускает: тот самый случай («Lazy поверх Lazy ничего не делает»).
    #[test]
    fn same_action_request_does_not_restart_when_current_is_not_retriggerable() {
        for action in [
            Action::Lazy,
            Action::Hurt,
            Action::Walk,
            Action::Shoot,
            Action::Death,
            Action::Run,
            Action::Fall,
            Action::Use,
            Action::Knockout,
            Action::Reload,
            Action::AimShoot,
        ] {
            assert!(
                !should_restart(action, action),
                "{action:?} playing on top of itself must NOT restart"
            );
        }
    }

    /// Мутация, проверяющая маску у `should_restart` ДАЖЕ для действительно другого действия (убрав замыкание `current != requested`), ошибочно подавила бы настоящую смену действия, когда бит СТАРОГО не в ретриггерном наборе: например `Lazy -> Stay` (самый частый переход крейта) перестал бы перезапускаться.
    #[test]
    fn a_genuinely_different_action_request_always_restarts() {
        assert!(should_restart(Action::Lazy, Action::Stay));
        assert!(should_restart(Action::Hurt, Action::Stay));
        assert!(should_restart(Action::Stay, Action::Lazy));
    }

    /// Мутация, меняющая местами ветки `0.9`/`0.5` или сворачивающая `_ => 1.5` в одну из них, меняет хотя бы одну из пяти проверок.
    #[test]
    fn requested_blend_seconds_matches_the_measured_table() {
        assert_eq!(requested_blend_seconds(Action::Lazy), 0.9);
        assert_eq!(requested_blend_seconds(Action::Stay), 0.9);
        assert_eq!(requested_blend_seconds(Action::Walk), 0.5);
        assert_eq!(requested_blend_seconds(Action::Turn), 0.5);
        assert_eq!(requested_blend_seconds(Action::Run), 0.5);
        assert_eq!(requested_blend_seconds(Action::Hurt), 1.5);
        assert_eq!(requested_blend_seconds(Action::Shoot), 1.5);
        assert_eq!(requested_blend_seconds(Action::Death), 1.5);
        // Две строки ОТДАЧИ — `[0x6822EC]` = `0.01`, а не проваливание в `1.5`: по собственным веткам `cmp ebx, 0x40` / `cmp ebx, 0x4000` `sub_448B40`. Закреплены обе стороны, чтобы «упрощение» обратно в проваливание падало здесь.
        assert_eq!(requested_blend_seconds(Action::ShootRecoil), 0.01);
        assert_eq!(requested_blend_seconds(Action::AimShootRecoil), 0.01);
        assert_eq!(
            requested_blend_seconds(Action::ShootRecoil).to_bits(),
            0x3C23_D70A
        );
    }

    /// Интервал регулятора — измеренное `0.33333299`, а не круглое `1.0 / 3.0`: защита от будущей «причёски» константы.
    #[test]
    fn update_throttle_is_the_measured_constant_not_a_rounder_third() {
        assert_eq!(UPDATE_THROTTLE_SECONDS, 0.333_333);
        assert_ne!(UPDATE_THROTTLE_SECONDS, 1.0 / 3.0);
    }

    /// Граница формулы джиттера: `((draw/32768) - 0.5) / 62`, `draw` в `0..32768`, результат всегда в `(-0.5/62, 0.5/62)`. Мутация, убирающая центрирование `- 0.5` (все джиттеры неотрицательны) или меняющая делитель `2.0 * 31.0`, ловится проверкой границы по многим зёрнам; убранное центрирование ловится и проверкой среднего (нецентрированное среднее около `+0.004`, не `~0.0`).
    #[test]
    fn throttle_jitter_stays_within_its_measured_bound_and_is_centered_on_zero() {
        let bound = 0.5 / 62.0;
        let mut total = 0.0f64;
        let trials = 20_000;
        for seed in 1..=trials {
            let mut rng = Lehmer::new(seed);
            let jitter = throttle_jitter_seconds(&mut rng);
            assert!(
                (-bound..bound).contains(&jitter),
                "jitter {jitter} out of the measured +/-{bound} bound"
            );
            total += f64::from(jitter);
        }
        let mean = total / f64::from(trials);
        assert!(
            mean.abs() < 0.0005,
            "jitter must average out near zero over {trials} draws, got {mean}"
        );
    }
}
