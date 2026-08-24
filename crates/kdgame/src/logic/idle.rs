//! `Person::update`'s idle-body clip-finish dispatcher (`sub_44AF50` calling `sub_443880`) and its
//! own throttle -- the mechanism that decides what a STANDING body plays next once its current
//! clip runs out, and how often that decision is even allowed to be made. Pure logic: nothing here
//! touches a GPU resource or a species/clip file; `crate::level::skin_pass` is the only caller,
//! feeding it real per-body clip pools.
//!
//! # Why a body's action is a bitmask, not just an enum
//!
//! The original packs a body's current action as a bitmask whose bit position is the action's row
//! index in a `species/*.txt` stance block (`crate::model::species::Action`'s own doc: `0 Lazy,
//! 1 Stay, 2 Hurt, ..., 14 AimShootRecoil` -- this module's [`bit`] is exactly `1 << discriminant`).
//! `sub_443880`/`sub_448B40` both branch on bitwise-AND against small constants covering SEVERAL
//! actions at once (`0x1E07`, `0x118`, `0x1C052`), not a single `match` arm per action -- reproduced
//! below as [`ONE_SHOT_MASK`]/[`LOOPING_MASK`]/[`RETRIGGERABLE_MASK`], each measured directly off
//! the disassembly (see this module's own recon notes: `sub_443880`, `sub_448B40`, `sub_44AF50`).
//!
//! # The dispatcher (`sub_443880`)
//!
//! Once a body's current clip's own end time has passed, exactly one of three things happens,
//! keyed on which GROUP the current action's single bit falls in -- never a per-action special
//! case:
//!
//! * **One-shot** ([`ONE_SHOT_MASK`]: `Lazy`, `Stay`, `Hurt`, `Fall`, `Use`, `Knockout`, `Reload`):
//!   the body always ends up on [`crate::model::species::Action::Stay`], EXCEPT when it was already
//!   `Stay` -- in which case a `rand() < 2000` (out of `32768`, ~6.1%) roll instead sends it to
//!   `Lazy`. This is why **`Lazy -> Lazy` can never happen**: `Lazy` finishing always resolves to
//!   `Stay` (the roll only fires FROM `Stay`), so the next `Lazy` visit, if any, is always preceded
//!   by at least one `Stay` clip. See [`dispatch`].
//! * **Looping** ([`LOOPING_MASK`]: `Walk`, `Turn`, `Run`): the SAME action keeps playing, just a
//!   freshly re-picked variant, with a near-instant `0.01`s blend (measured: `sub_443880`'s float
//!   arg `1008981770` bit-decodes to `0.009999999776...`) -- this goes through a different vtable
//!   slot than the one-shot branch (`set_animation`, not `set_action`), so [`should_restart`]'s
//!   guard does not apply to it at all.
//! * **Everything else** (`Shoot`, `ShootRecoil`, `Death`, `AimShoot`, `AimShootRecoil`, and any
//!   action outside these 15 slots): nothing happens; the body freezes on the finished clip's last
//!   pose. No shipped idle body reaches this branch today (nothing in this crate transitions a
//!   standing body into combat yet) -- kept as a real, tested outcome rather than an
//!   `unreachable!()` because M5 will make it reachable.
//!
//! # `set_action`'s early exit (`sub_448B40`)
//!
//! A request for the SAME action the body is already playing is normally a no-op (the clip is left
//! alone) -- UNLESS the current action's bit is in [`RETRIGGERABLE_MASK`] (`Stay`, `Turn`,
//! `ShootRecoil`, `AimShootRecoil`; the measured constant `0x1C052` also sets two more bits with no
//! counterpart among this crate's 15 [`crate::model::species::Action`] variants, omitted here since
//! `current`'s bit can never be one of them). A request for a genuinely DIFFERENT action always
//! restarts, regardless of this mask -- see [`should_restart`]. This is why `set_action(Stay)` on
//! top of an already-playing `Stay` clip restarts it (picks a fresh variant, plays from `0`), while
//! the same request on top of `Lazy` would not (never observed today: [`dispatch`] never requests
//! `Lazy` while `Lazy` is already current).
//!
//! The original also clears a per-body "action locked" flag (`this + 596`) on the `Stay -> Lazy`
//! transition specifically; this crate has no analogous lock anywhere yet (nothing currently
//! prevents an idle body's action from being pre-empted), so there is nothing to clear -- see
//! `oracle/KNOWN_DIVERGENCES.md`.
//!
//! # `Person::update`'s own throttle (`sub_44AF50`)
//!
//! The clip-finished CHECK above only runs at most 3 times a second per body, not every frame:
//! `sub_44AF50` gates its whole heavy per-body block behind `now - last >= `[`UPDATE_THROTTLE_SECONDS`]`
//! (measured `0.33333299`, not a rounder `1.0 / 3.0`), and every time that gate opens -- regardless
//! of whether a clip actually finished underneath it -- reschedules `last` to `now +` a per-body
//! jitter ([`throttle_jitter_seconds`]) so a crowd of otherwise-identical bodies does not all
//! re-evaluate on the same frame. Sampling the CURRENT pose for rendering is not gated by any of
//! this (`crate::level::skin_pass::Instance::update`'s own split) -- only the "is it time to pick
//! the next clip" decision is.
use crate::logic::rng::Lehmer;
use crate::model::species::Action;

/// `1 << action`'s row index (module doc's "bitmask" section) -- the SAME numbering
/// [`crate::model::species::Action`]'s own doc states the shipped `species/*.txt` row order uses.
const fn bit(action: Action) -> u32 {
    1 << action as u32
}

/// `sub_443880`'s `0x1E07` (measured): every action whose finished clip goes through the
/// `Stay`-or-`Lazy` one-shot resolution (module doc).
const ONE_SHOT_MASK: u32 = bit(Action::Lazy)
    | bit(Action::Stay)
    | bit(Action::Hurt)
    | bit(Action::Fall)
    | bit(Action::Use)
    | bit(Action::Knockout)
    | bit(Action::Reload);

/// `sub_443880`'s `0x118` (measured): every action that re-picks a variant of ITSELF with a
/// near-instant blend, rather than switching action at all.
const LOOPING_MASK: u32 = bit(Action::Walk) | bit(Action::Turn) | bit(Action::Run);

/// `sub_448B40`'s `0x1C052` (measured), restricted to bits this crate's 15 [`Action`] variants can
/// actually produce -- see [`should_restart`]'s doc for the two omitted bits.
const RETRIGGERABLE_MASK: u32 =
    bit(Action::Stay) | bit(Action::Turn) | bit(Action::ShootRecoil) | bit(Action::AimShootRecoil);

/// `sub_443880`'s `rand() < 2000` roll (module doc): the numerator...
const STAY_TO_LAZY_ROLL_NUMERATOR: u32 = 2_000;
/// ...out of this denominator -- both measured directly off the disassembly's `cmp eax, 7D0h`
/// (`0x7D0 == 2000`) against a plain `rand()` draw, whose original range this crate approximates as
/// `0..32768` (`crate::logic::rng::Lehmer::next_below`'s own doc: this port cannot reproduce
/// `sub_50B750`'s exact bit pattern, only an honestly uniform draw of the same range).
const STAY_TO_LAZY_ROLL_DENOMINATOR: u32 = 32_768;

/// `sub_443880`'s float arg to the looping branch's `set_animation` call, bit-decoded
/// (`1008981770` -> `0.009999999776...`): a near-instant blend, not a true cut, so a looping
/// variant swap (module doc) still eases rather than pops.
pub const LOOP_REROLL_BLEND_SECONDS: f32 = 0.01;

/// `sub_44AF50`'s per-body update throttle, in seconds (measured `0.33333299`, kept bit-for-bit
/// rather than rounded to a cleaner `1.0 / 3.0` -- module doc's "own throttle" section). Written as
/// `0.333_333` (not `0.333_332_99`) only because `f32`'s precision maps both literals to the exact
/// same bit pattern (checked independently in Python before writing this) -- `clippy::
/// excessive_precision` would otherwise flag the extra digits as meaningless for this width.
pub const UPDATE_THROTTLE_SECONDS: f32 = 0.333_333;

/// `sub_44AF50`'s per-body throttle-jitter divisor field (`this + 592`, read as `k` in the module
/// doc's formula) -- the original reads it per body; this port has not traced where it is set, so
/// every body uses the shipped default of `1.0` (`oracle/KNOWN_DIVERGENCES.md`).
const PERSON_K: f32 = 1.0;

/// What [`dispatch`] decided a body's finished clip should do next -- see the module doc's
/// "dispatcher" section for what each variant corresponds to in the original.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DispatchOutcome {
    /// One-shot group: play `action` next, from a freshly re-picked variant of ITS pool, blending
    /// in over [`requested_blend_seconds`]`(action)` (capped, as always, by
    /// [`crate::model::pose::Clip::blend_duration`]).
    Switch { action: Action },
    /// Looping group: keep playing the SAME action, just a freshly re-picked variant, blending in
    /// over [`LOOP_REROLL_BLEND_SECONDS`].
    Reroll,
    /// Every other action: do nothing -- the body freezes on the finished clip's last pose. Not
    /// reachable through this crate's dispatch table today (module doc); kept real rather than
    /// `unreachable!()` for M5.
    Freeze,
}

/// ⭐ `R4d`: which of `sub_443880`'s THREE groups an action's bit falls in — the classification
/// [`dispatch`] itself branches on, named separately so a caller that needs only the group (and has
/// no clip to finish and no `rng` to draw from) can ask for it without pretending a clip ended.
///
/// The port's one such caller is `crate::level::scene::PlayingAction::loops`: the original stores no
/// "is this clip looped" flag on the entity at all (the entity's animation fields are `+0x150`,
/// `+0x154`, `+0x158`, `+0x15C`, `+0x160` — that method's own doc), it re-derives the answer from
/// the action mask every time a clip runs out, which is exactly this.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    /// [`ONE_SHOT_MASK`] — resolves to `Stay` (or, from `Stay`, rolls for `Lazy`).
    OneShot,
    /// [`LOOPING_MASK`] — the same action keeps playing, a freshly re-picked variant.
    Looping,
    /// Neither mask: the body freezes on the finished clip's last pose.
    Freezing,
}

/// [`Group`] of `action`, read off the same two measured constants [`dispatch`] uses.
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

/// `sub_443880`: decides what a body currently playing `current` does now that its clip has
/// finished. `rng` is drawn from exactly once, and only for the `Stay -> Lazy` roll (module doc) --
/// the SEPARATE draw that picks WHICH variant of the resolved action's pool plays next is the
/// caller's own job (`crate::level::skin_pass::Instance::update`), exactly as the original's roll
/// and its later variant-pick are two independent `rand()` calls.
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

/// `sub_448B40`'s early exit (module doc): whether a `set_action(requested)` call against a body
/// currently playing `current` should actually restart the clip. Always `true` when the two differ
/// (the original's own guard is `current != requested`, bypassing the mask check entirely); when
/// they are the SAME action, only `true` if `current`'s bit is in [`RETRIGGERABLE_MASK`].
#[must_use]
pub fn should_restart(current: Action, requested: Action) -> bool {
    current != requested || bit(current) & RETRIGGERABLE_MASK != 0
}

/// `sub_448B40`'s per-action blend-duration table (module doc point 5, measured float constants
/// `0.9`/`0.5`/`1.5`) for a [`DispatchOutcome::Switch`]'s `action`. [`LOOP_REROLL_BLEND_SECONDS`] is
/// the separate constant the [`DispatchOutcome::Reroll`] branch uses instead -- this table is never
/// consulted for it.
#[must_use]
pub const fn requested_blend_seconds(action: Action) -> f32 {
    match action {
        Action::Lazy | Action::Stay => 0.9,
        Action::Walk | Action::Turn | Action::Run => 0.5,
        // M13 (P1-16): the RECOIL rows are a near-instant cut, not a blend.
        //
        // PROVED BY DISASSEMBLER, `sub_448B40` at `0x448BE7..0x448C30`: the action mask is tested
        // `cmp ebx, 0x40; je 0x448c0e` (`ShootRecoil`, bit 6) and `cmp ebx, 0x4000; je 0x448c0e`
        // (`AimShootRecoil`, bit 14), and `0x448C0E` is `movss xmm0, [0x6822ec]`. The bytes at
        // `0x6822EC` are `0a d7 23 3c` = `0.009999999776`. Everything else really is the `1.5` of
        // `[0x6849EC]`.
        //
        // It matters visually: a recoil clip is a fraction of a second, so requesting a `1.5 s`
        // blend into it (capped by the clip's own length, `crate::model::pose::Clip::blend_duration`)
        // turned the whole shot into a cross-fade from the previous pose and swallowed it.
        Action::ShootRecoil | Action::AimShootRecoil => LOOP_REROLL_BLEND_SECONDS,
        _ => 1.5,
    }
}

/// `sub_44AF50`'s per-body throttle-jitter draw (module doc's formula): `((rand() / 32768) - 0.5) /
/// (2 * 31 * k)`, `k` = [`PERSON_K`]. Added to `now` to schedule the NEXT time this body's dispatch
/// check is even allowed to run, so a crowd of bodies sharing this same cadence does not all
/// re-evaluate on the same frame.
#[must_use]
pub fn throttle_jitter_seconds(rng: &mut Lehmer) -> f32 {
    let draw =
        rng.next_below(STAY_TO_LAZY_ROLL_DENOMINATOR) as f32 / STAY_TO_LAZY_ROLL_DENOMINATOR as f32;
    (draw - 0.5) / (2.0 * 31.0 * PERSON_K)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mutation coverage: a mutation that drops the `current == Action::Stay` guard (rolling on
    /// EVERY one-shot action, not just `Stay`) leaves this red -- `Lazy`'s own finish must always
    /// resolve to `Stay`, regardless of the RNG state, which this drives with several different
    /// seeds to make sure no seed accidentally "rolls into" `Lazy` some other way.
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

    /// Every other one-shot action besides `Stay` must also always resolve to `Stay` -- only `Stay`
    /// itself ever rolls (module doc). Mutation coverage: a mutation widening the roll condition to
    /// e.g. `current != Action::Walk` (any non-looping action) would send `Hurt`/`Fall`/etc to
    /// `Lazy` too, at least some of the time, which this catches across many seeds.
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

    /// Statistical coverage of the exact `2000/32768` roll (~6.1%), not "on the eye": a fixed seed,
    /// many independent one-shot `Stay` finishes (achieved by re-seeding a fresh generator each
    /// draw -- this crate has no "advance a body's clip a thousand times" harness, and re-seeding
    /// with a running counter is an honest stand-in for many different bodies' independent
    /// streams), and the observed fraction of `Lazy` outcomes must land close to a hardcoded
    /// `2000.0 / 32768.0` -- a literal, NOT [`STAY_TO_LAZY_ROLL_NUMERATOR`]/
    /// [`STAY_TO_LAZY_ROLL_DENOMINATOR`] themselves, since computing "expected" from the very
    /// constants under test would make this tautological (any mutation to either constant would
    /// shift `observed` and `expected` together, always agreeing -- caught in review by mutating
    /// the numerator and confirming the ORIGINAL, constant-based version of this assertion stayed
    /// green). Binomial standard deviation at `p=0.061`, `n=200_000` is about `0.00054` (`0.054`
    /// percentage points), comfortably inside the `0.5` percentage-point tolerance below, so this
    /// does not flake; a numerator shift of a few hundred (e.g. `2000 -> 2400`, checked directly) is
    /// easily resolved, though a shift of only `+-1` is not statistically distinguishable from noise
    /// at this sample size and is intentionally not claimed here.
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

    /// Mutation coverage: a mutation that made `Walk`/`Turn`/`Run` fall into [`DispatchOutcome::Switch`]
    /// instead of [`DispatchOutcome::Reroll`] (merging the looping group into the one-shot one) is
    /// caught here.
    #[test]
    fn looping_actions_reroll_the_same_action_not_switch() {
        for action in [Action::Walk, Action::Turn, Action::Run] {
            let mut rng = Lehmer::new(1);
            assert_eq!(dispatch(action, &mut rng), DispatchOutcome::Reroll);
        }
    }

    /// Mutation coverage: a mutation that let combat actions fall through to
    /// [`DispatchOutcome::Reroll`] or `Switch` (instead of freezing) would visibly restart a
    /// mid-recoil pose; this pins the freeze for the whole remaining group named in the module doc.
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

    /// `dispatch` must never draw from `rng` for a body that is not currently `Stay` (module doc:
    /// the roll is `Stay`-only) -- checked by observing the generator's own state is left untouched
    /// for every non-`Stay` one-shot action, and for every looping/freeze action.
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

    /// Mutation coverage (`should_restart`, point 4 of the follow-up task): a same-action request
    /// against a retriggerable current action must restart.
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

    /// Mutation coverage: a same-action request against a NON-retriggerable current action must NOT
    /// restart -- this is the exact case ("Lazy on top of Lazy does nothing") the task's own
    /// worked example calls out.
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

    /// Mutation coverage: a mutation that made `should_restart` check the mask EVEN for a genuinely
    /// different action (dropping the `current != requested` short-circuit) would wrongly suppress
    /// a real action change whenever the OLD action's bit was not in the retriggerable set --
    /// e.g. `Lazy -> Stay` (the most common transition in this crate) would stop restarting.
    #[test]
    fn a_genuinely_different_action_request_always_restarts() {
        assert!(should_restart(Action::Lazy, Action::Stay));
        assert!(should_restart(Action::Hurt, Action::Stay));
        assert!(should_restart(Action::Stay, Action::Lazy));
    }

    /// Mutation coverage: a mutation swapping the `0.9`/`0.5` arms, or collapsing the `_ => 1.5`
    /// fallthrough into one of them, changes at least one of these five checks.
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
        // M13 (P1-16): the two RECOIL rows are `[0x6822EC]` = `0.01`, not the `1.5` fallthrough --
        // read off `sub_448B40`'s own `cmp ebx, 0x40` / `cmp ebx, 0x4000` arms. Both sides are
        // pinned so a "simplification" back into the fallthrough fails here.
        assert_eq!(requested_blend_seconds(Action::ShootRecoil), 0.01);
        assert_eq!(requested_blend_seconds(Action::AimShootRecoil), 0.01);
        assert_eq!(
            requested_blend_seconds(Action::ShootRecoil).to_bits(),
            0x3C23_D70A
        );
    }

    /// The throttle interval is the measured `0.33333299`, not a rounder `1.0 / 3.0` -- mutation
    /// coverage for anyone "cleaning up" the constant later.
    #[test]
    fn update_throttle_is_the_measured_constant_not_a_rounder_third() {
        assert_eq!(UPDATE_THROTTLE_SECONDS, 0.333_333);
        assert_ne!(UPDATE_THROTTLE_SECONDS, 1.0 / 3.0);
    }

    /// The jitter formula's own bound: `((draw/32768) - 0.5) / 62` with `draw` in `0..32768`, so the
    /// result is always in `(-0.5/62, 0.5/62)`. Mutation coverage: a mutation dropping the `- 0.5`
    /// centering (making every jitter non-negative) or changing the `2.0 * 31.0` divisor is caught
    /// by the bound check across many seeds; a mutation dropping the centering specifically is also
    /// caught by the mean check (a non-centered jitter's mean would sit near `+0.004`, not `~0.0`).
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
