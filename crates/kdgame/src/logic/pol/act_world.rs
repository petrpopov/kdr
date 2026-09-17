//! Task C1: the four verbs that hand out rewards and set faction relations —
//! `exp`, `give`, `money`, `alignment`.
//!
//! Contract: `docs/superpowers/specs/2026-08-19-script-engine-session-c-seam.md`, decisions 1, 2
//! and 4. Recon: `docs/audit/recon-script-06-campaign.md` §Вопрос 6. All four verbs are INSTANT
//! (`docs/audit/recon-script-04-acts.md` §Q3) — they do their whole job inside the single `update`
//! in which [`super::act::LeafAct`] logs them, and nothing here can make an act last longer.
//!
//! # Where this is called from
//!
//! [`super::act::LeafAct::update`], on the first `update` of a leaf, right after the act writes its
//! own [`ActEvent`](super::act::ActEvent). That is the frame the original's instant acts do their
//! work in: their `update` bodies end in an unconditional `done = 1`. [`perform`] matches on the
//! four verbs below and ignores every other one, so the verbs tasks C2 and C3 own stay stubs until
//! their own dispatcher lands beside this one.
//!
//! # ⛔ What is deliberately NOT here
//!
//! `inc`/`dec`/`add`/`reset`/`pulse`, `addrec`/`eraserec`/`add_news` and `qsend`. Their addressee
//! is the registry, the quest log and the news pool — not the level — and
//! [`PolRuntime::apply_new_effects`](super::runtime::PolRuntime) keeps applying them off the act
//! log (contract §1). Moving them here for the sake of symmetry is expressly forbidden.

use super::act::ActCtx;
use super::ast::{ActVerbKind, Arg};
use crate::logic::alignment::Relation;

/// Run the world-side effect of one leaf verb, if this module owns it.
///
/// Silently ignores every verb it does not own, and every call whose arguments the parser could
/// not have produced (a `give` with no name, an `alignment` with a third word the original does not
/// know). The original is equally quiet: `PoL::GiveItemsAct` writes a line to the log and returns,
/// and the acts here have no error channel of their own.
pub fn perform(verb: ActVerbKind, args: &[Arg], ctx: &mut ActCtx<'_>) {
    match verb {
        ActVerbKind::Exp => perform_exp(args, ctx),
        ActVerbKind::Give => perform_give(args, ctx),
        ActVerbKind::Money => perform_money(args, ctx),
        ActVerbKind::Alignment => perform_alignment(args, ctx),
        // ⭐ TD-L05 ≙ `PoL::PrintAct 630110`: непустая строка → лента (`56E350`);
        // ведущий `$` снимается и остаток разрешается через `sub_6300E0`.
        ActVerbKind::Print => perform_print(args, ctx),
        _ => {}
    }
}

/// `print(...)` — ≙ `PoL::PrintAct`, whose whole body is one `sub_56E350(text)` when the
/// string is non-empty. The `$`-prefix is the act's OWN resolution step (`sub_6300E0`):
/// the key looks up the localized sentence, and a key with no row prints nothing at all
/// (an empty `56E350` writes no line).
fn perform_print(args: &[Arg], ctx: &mut ActCtx<'_>) {
    let Some(text) = args.first().and_then(|arg| match arg {
        Arg::Str(text) => Some(text.as_str()),
        _ => None,
    }) else {
        return;
    };
    let line = match text.strip_prefix('$') {
        Some(key) => ctx.world().str_res(key),
        None => text.to_owned(),
    };
    if !line.is_empty() {
        ctx.world().post_feed_line(&line);
    }
}

// ---------------------------------------------------------------------------
// exp(N)
// ---------------------------------------------------------------------------

/// `exp(N)` — ≙ `PoL::GiveExpAct` `0x630B40`, whose body is `sub_526A20(total, 4)` followed by a
/// statistics counter.
///
/// The squad is counted first (`sub_526A20`'s own first loop walks the entity registry with
/// kind `256` / filter `4` and counts what it gets), then [`split_experience`] divides `N` over it,
/// then every member is handed its share.
fn perform_exp(args: &[Arg], ctx: &mut ActCtx<'_>) {
    let total = int_arg(args.first());
    let squad = ctx.world().squad_size();
    let per_member = split_experience(total, squad);
    ctx.world().grant_experience(&per_member);
    // ⭐ **KDR-91** — вторая половина `GiveExpAct::Do` (`[ДИЗ 0x630B40]`): raw `N` из скрипта
    // в открытый отчёт награды (`sub_6244B0`), поверх разделённой на отряд раздачи. Пустого
    // отчёта молчание — то же, что у оригинала на пустом списке `dword_7115C4`.
    ctx.report_experience(total);
}

/// How `sub_526A20` divides `total` over a squad of `squad` fighters, in squad order.
///
/// `[ДИЗ]` `0x526A9F`..`0x526B18`, and it is worth quoting because the shape of the arithmetic is
/// the whole behaviour:
///
/// ```text
/// 0x526a9f  test esi, esi          ; esi = how many fighters
/// 0x526aa1  je   0x526ab9          ; none at all -> per = 1, and the loop below runs zero times
/// 0x526aa3  mov  eax, ebx          ; ebx = the script's N
/// 0x526aa5  cdq
/// 0x526aa6  idiv esi               ; eax = N / n  (SIGNED, truncated toward zero), edx = N % n
/// 0x526aa8  mov  esi, eax          ; per
/// 0x526ab1  mov  [ebp+8], edx      ; rem
/// 0x526ab4  cmove esi, eax(=1)     ; per == 0 -> per = 1
/// ...
/// 0x526b10  cmp  ebx, [ebp+8]      ; i vs rem
/// 0x526b13  setl al                ; SIGNED less-than
/// 0x526b16  add  eax, esi          ; per + (i < rem)
/// 0x526b18  push eax               ; the ONE value handed to sub_514190
/// ```
///
/// ⚠️ Hex-Rays prints that last call as `sub_514190(sheet, detector, per, per + (i < rem))` — four
/// arguments, two of them experience values. `[ДИЗ]` shows a single `push` in the whole loop body,
/// so there is one value and it is the one with the remainder bonus. Fifth lie of the decompiler
/// to this project; the port hands out exactly one number per fighter.
///
/// ⚠️ **The shipped sign bug is reproduced, not repaired.** `per == 0 -> per = 1` was written for
/// a reward too small to go round, and it fires on the sign as readily as on the size: any `N`
/// with `|N| < n` lands on `per == 0`, so `exp(-5)` on a squad of six hands every fighter **+1**
/// instead of taking anything away, and `exp(5)` hands out eleven points instead of five. The
/// shipped campaign's own penalties (`exp(-50)`, `exp(-100)`, `exp(-500)`) are all far enough from
/// zero to miss the hole with a squad of six. `docs/superpowers/specs/2026-08-16-script-engine.md`
/// §8 keeps the decision: faithful first, and the owner decides whether to repair it.
///
/// ⚠️ A second consequence of the same signed comparison: for `N < 0` the remainder `idiv` returns
/// is NEGATIVE, so `i < rem` is false for every `i` and the leftover is never handed out at all.
/// `exp(-50)` over a squad of three takes 48 points, not 50. A reward, whose remainder is positive,
/// is handed out to the last point.
///
/// An empty squad yields an empty vector: the original computes `per = 1` and then iterates over
/// nothing.
#[must_use]
pub fn split_experience(total: i32, squad: usize) -> Vec<i32> {
    // A squad that does not fit in a signed 32-bit count cannot exist — the original's counter is
    // an `int`. Answering "nobody" is the port's own guard, not a branch of the original.
    let Ok(count) = i32::try_from(squad) else {
        return Vec::new();
    };
    if count == 0 {
        return Vec::new();
    }
    let remainder = total % count;
    let mut per = total / count;
    if per == 0 {
        per = 1;
    }
    (0..count)
        .map(|index| per + i32::from(index < remainder))
        .collect()
}

// ---------------------------------------------------------------------------
// give(item[, whom])
// ---------------------------------------------------------------------------

/// `give(item[, whom])` — ≙ `PoL::GiveItemsAct` `0x6331D0`. Two string fields: `+12` is what to
/// give, `+24` is whom to give it to and may be empty.
///
/// The original resolves the target three ways, in order: the explicit name (`sub_5C6A50(+24)`),
/// then the conversation's current interlocutor (`sub_6349C0()`), then the player (`sub_5C6B40()`).
/// **The port has no interlocutor** — the conversation tract is session E — so the middle step is
/// missing and an empty second argument means the player. Every shipped call but one has an empty
/// second argument (measured across the `.act` files: 191 `give(...)` calls, of which
/// `give(mutant_key,player)` is the only two-argument one), so the missing step costs nothing
/// today and will be added with the conversations.
///
/// The name is passed through untouched. `sub_5C6E70` resolves it with `sub_537C60` against the
/// item database and hands the description to `sub_53C890`; ⚠️ whether that same function also
/// resolves the SET names from `Scripts/item_sets.txt` is recorded UNRESOLVED
/// (`docs/audit/recon-script-06-campaign.md` §3 п.4), so nothing here tries to guess. Resolving the
/// name and putting the thing in an inventory is task C4's half of the seam.
fn perform_give(args: &[Arg], ctx: &mut ActCtx<'_>) {
    let Some(item) = args.first().and_then(Arg::as_ident) else {
        return;
    };
    let to = args.get(1).and_then(Arg::as_ident);
    ctx.world().give(item, to);
    // ⭐ **KDR-91** — хвост слотов `ThingsGiver` (`[ДИЗ 0x632A50` и девяти соседей`])`: +1 в
    // снаряжение-счётчик отчёта (`sub_624500`) на каждый исполненный give. Печатается словом
    // «снаряжение», без числа.
    ctx.report_equipment();
}

// ---------------------------------------------------------------------------
// money(N)
// ---------------------------------------------------------------------------

/// `money(N)` — ≙ `PoL::GiveMoneyAct` `0x631A90`: `sub_52C360(n)` adds `n` to the global purse
/// through the `"money"` catalogue entry, and `sub_624520(n)` moves a statistics counter.
///
/// ⚠️ The recon reports zero calls in the 19 LIVE `.act` files; the keyword is nevertheless spelled
/// 19 times across the whole directory (`money(-50)`, `money(10)`, `money(2000)`, …), so a file
/// promoted to live later would find the verb working rather than silently doing nothing.
fn perform_money(args: &[Arg], ctx: &mut ActCtx<'_>) {
    let amount = int_arg(args.first());
    ctx.world().give_money(amount);
    // ⭐ **KDR-91** — вторая половина `GiveMoneyAct::Do` (`[ДИЗ 0x631A90]`): сумма в открытый
    // отчёт (`sub_624520`), частью строки «%i денег» на закрытии.
    ctx.report_money(amount);
}

// ---------------------------------------------------------------------------
// alignment(a, b, relation)
// ---------------------------------------------------------------------------

/// `alignment(a, b, relation)` — ≙ `PoL::AlignmentAct` `0x631CD0`, whose body fetches the faction
/// manager (`sub_576080`) and calls the writer `sub_577D30` TWICE, as `(A,B,rel)` and as
/// `(B,A,rel)`. The relation is therefore symmetric, which is why the shipped campaign writes both
/// `alignment(police,player,neutral)` and `alignment(player,syndicate,neutral)` with no difference
/// in effect. The symmetry lives in [`Alignment::set_relation`](crate::logic::alignment::Alignment)
/// so that a future writer of relations gets it for free.
fn perform_alignment(args: &[Arg], ctx: &mut ActCtx<'_>) {
    let (Some(a), Some(b), Some(word)) = (
        args.first().and_then(Arg::as_ident),
        args.get(1).and_then(Arg::as_ident),
        args.get(2).and_then(Arg::as_ident),
    ) else {
        return;
    };
    let Some(relation) = relation_from_keyword(word) else {
        return;
    };
    ctx.world().set_alignment(a, b, relation);
}

/// The third argument of `alignment(...)`, as the original's own constructor spells it.
///
/// `[ДИЗ]` `0x631AB0` — `PoL::AlignmentAct::AlignmentAct` stores its vftable and then compares the
/// third string against nine literals, three per relation:
///
/// | words | field `+12` | here |
/// |---|---|---|
/// | `friends`, `friend`, `friendly` | `2` | [`Relation::Friend`] |
/// | `enemy`, `enemies`, `hostile` | `1` | [`Relation::Enemy`] |
/// | `neutral`, `neutrals`, `neutrally` | `0` | [`Relation::Neutral`] |
///
/// The comparisons are `char_traits::compare` over an exact length — case-sensitive, no prefixes.
/// The shipped campaign uses four of the nine: `enemy` (112 calls), `neutral` (53), `friends` (19)
/// and `friend` (10).
///
/// ⚠️ **A tenth word is undefined in the original.** The constructor never initialises `+12`
/// before the chain, so an unrecognised keyword leaves the act carrying whatever was on the heap
/// and the writer sets a relation nobody asked for. Undefined behaviour cannot be ported, so this
/// answers `None` and [`perform_alignment`] does nothing — the port's own decision, and the only
/// one available. No shipped file exercises it.
#[must_use]
pub fn relation_from_keyword(word: &str) -> Option<Relation> {
    match word {
        "friends" | "friend" | "friendly" => Some(Relation::Friend),
        "enemy" | "enemies" | "hostile" => Some(Relation::Enemy),
        "neutral" | "neutrals" | "neutrally" => Some(Relation::Neutral),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// shared
// ---------------------------------------------------------------------------

/// One `INTTYPE` argument as the original's `int` field. `exp` and `money` both declare exactly one
/// (`parse::ACT_VERBS`), and the parser cannot hand over anything else; the saturation and the `0`
/// are for a hand-built [`Arg`] list, not for anything a `.act` file can spell.
fn int_arg(arg: Option<&Arg>) -> i32 {
    let value = arg.and_then(Arg::as_int).unwrap_or(0);
    i32::try_from(value).unwrap_or(if value < 0 { i32::MIN } else { i32::MAX })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The golden table of `sub_526A20`'s arithmetic.
    ///
    /// ⚠️ Two of the four rows `docs/audit/recon-script-06-campaign.md` §5 п.5 lists are wrong, and
    /// both are wrong in a way that is visible without a binary:
    ///
    /// * `(1500, 7) → [215,215,215,215,214,214,214]` adds up to **1502**, not 1500. `1500 = 7·214
    ///   + 2`, so exactly TWO fighters get the extra point.
    /// * `(-50, 6) → [1,1,1,1,1,1]` claims the sign hole, but `-50 / 6 = -8`, which is not `0`, so
    ///   the `per = 1` branch never runs. The report's own prose says the hole needs `|N| < n`.
    ///
    /// The formula is `[ДИЗ]`-confirmed at `0x526A9F`; the two rows are the report's arithmetic,
    /// not the engine's. The corrected values are here, and the real sign hole has a test of its
    /// own below.
    #[test]
    fn experience_is_split_the_way_the_original_splits_it() {
        assert_eq!(split_experience(1500, 4), vec![375, 375, 375, 375]);
        assert_eq!(
            split_experience(1500, 7),
            vec![215, 215, 214, 214, 214, 214, 214]
        );
        assert_eq!(split_experience(100, 6), vec![17, 17, 17, 17, 16, 16]);
        assert_eq!(split_experience(-50, 6), vec![-8, -8, -8, -8, -8, -8]);
    }

    /// A REWARD is handed out to the last point; a PENALTY loses its remainder.
    ///
    /// `[ДИЗ]` `0x526B13 setl al` is a SIGNED comparison against a remainder that `idiv` gives the
    /// sign of the dividend. For `N > 0` the remainder is positive and the first `rem` fighters
    /// each take one extra point, so the shares add up to `N` exactly. For `N < 0` the remainder is
    /// negative, `i < rem` is false for every `i`, and the leftover simply evaporates: `exp(-50)`
    /// over three fighters takes 48 points, not 50. Both halves are the original's; neither is
    /// rounded off here.
    #[test]
    fn a_reward_is_exact_and_a_penalty_loses_its_remainder() {
        for squad in 1..=8usize {
            let count = i32::try_from(squad).unwrap();
            for total in [1500, 100, 3000, 14500, 1, 7] {
                let shares = split_experience(total, squad);
                assert_eq!(shares.len(), squad);
                if total / count != 0 {
                    assert_eq!(
                        shares.iter().sum::<i32>(),
                        total,
                        "exp({total}) over {squad} fighters"
                    );
                }
            }
            for total in [-50, -100, -500, -14500] {
                let shares = split_experience(total, squad);
                assert_eq!(shares.len(), squad);
                if total / count != 0 {
                    assert_eq!(
                        shares.iter().sum::<i32>(),
                        total - total % count,
                        "exp({total}) over {squad} fighters loses the remainder"
                    );
                }
            }
        }
    }

    /// The shipped sign bug, reproduced deliberately: a penalty smaller than the squad becomes a
    /// reward, and a reward smaller than the squad more than doubles.
    #[test]
    fn a_penalty_smaller_than_the_squad_turns_into_a_reward() {
        assert_eq!(split_experience(-5, 6), vec![1, 1, 1, 1, 1, 1]);
        assert_eq!(split_experience(-1, 2), vec![1, 1]);
        assert_eq!(split_experience(5, 6), vec![2, 2, 2, 2, 2, 1]);
    }

    /// An empty squad gets nothing at all — the original's loop over the registry runs zero times.
    #[test]
    fn nobody_in_the_squad_gets_nothing() {
        assert!(split_experience(1500, 0).is_empty());
        assert!(split_experience(-1500, 0).is_empty());
    }

    /// A squad of one gets the lot, penalties included.
    #[test]
    fn a_squad_of_one_gets_the_whole_sum() {
        assert_eq!(split_experience(1500, 1), vec![1500]);
        assert_eq!(split_experience(-500, 1), vec![-500]);
    }

    #[test]
    fn every_keyword_of_the_original_maps_to_its_code() {
        for word in ["friends", "friend", "friendly"] {
            assert_eq!(relation_from_keyword(word), Some(Relation::Friend));
            assert_eq!(relation_from_keyword(word).unwrap().code(), 2);
        }
        for word in ["enemy", "enemies", "hostile"] {
            assert_eq!(relation_from_keyword(word), Some(Relation::Enemy));
            assert_eq!(relation_from_keyword(word).unwrap().code(), 1);
        }
        for word in ["neutral", "neutrals", "neutrally"] {
            assert_eq!(relation_from_keyword(word), Some(Relation::Neutral));
            assert_eq!(relation_from_keyword(word).unwrap().code(), 0);
        }
        assert_eq!(relation_from_keyword("Enemy"), None, "compare is exact");
        assert_eq!(relation_from_keyword("enem"), None);
        assert_eq!(relation_from_keyword(""), None);
    }
}
