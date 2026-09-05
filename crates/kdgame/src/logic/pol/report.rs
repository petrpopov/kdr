//! `PoL::QuestReporterDetails::QuestReport` — the reward report a quest hook opens, and the
//! one line it prints into the message pane when it closes.
//!
//! Recon: `docs/audit/2026-09-05-kdr91-quest-reward-reporters.md`. Spec:
//! `docs/superpowers/specs/2026-09-05-kdr91-quest-reward-feed.md`.
//!
//! # The original mechanism, in four [ДИЗ] facts
//!
//! * The report is a heap record `{+0 id, +4 experience, +8 money, +12 equipment}` allocated by
//!   `sub_624540` (`*v0 = ++dword_7115C0; v0[1] = 0; v0[2] = 0; v0[3] = 0`) and appended to the
//!   GLOBAL list `dword_7115C4`, which survives level changes.
//! * `PoL::QuestReportAct`'s start (slot 5, `0x61C8E0`) opens one; its tick (slot 6, `0x61C900`)
//!   removes it (`sub_624460`) the frame the wrapped act finishes; removing drops the list node's
//!   reference and the `sp_counted_base_impl` vtable's dispose (slot 1 @ `0x69A020` = `0x624440`)
//!   prints the record.
//! * While the report is open, the reward acts sum into the LAST list entry, and an EMPTY list
//!   silently ignores them: `GiveExpAct::Do` `0x630B40` → `sub_6244B0` (`last->+4 += N`, the raw
//!   script integer), `GiveMoneyAct::Do` `0x631A90` → `sub_624520` (`last->+8 += n`), each
//!   `ThingsGiver` slot `0x632A50`… → `sub_624500` (`++last->+12`).
//! * The printer `0x624080` speaks ONLY when at least one field is nonzero — a hook that paid
//!   nothing stays silent.
//!
//! The port keeps the list in [`super::sched::ActQueue`] (its own stand-in for the global) and
//! hands it to the acts through [`super::act::ActCtx`]; `ReportAct` is the open/close side and
//! [`super::act_world`] the accumulate side.

use crate::logic::str_res::format1;

/// One open reward report. ≙ `PoL::QuestReporterDetails::QuestReport` fields `+4/+8/+12`
/// (the `+0` id exists only because the original removes by id out of a shared list; the port
/// pops a stack, so it has nothing to name).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct QuestReport {
    /// `+4` — the sum of every `exp(N)`'s RAW `N` under this report, sign included.
    /// ≙ `sub_6244B0`.
    pub experience: i32,
    /// `+8` — the sum of every `money(N)`'s `N`. ≙ `sub_624520`.
    pub money: i32,
    /// `+12` — how many reward acts handed things out; +1 per executed `give`-side slot.
    /// ≙ `sub_624500`. The printed word carries no number.
    pub equipment: i32,
}

impl QuestReport {
    /// Would `sub_624080` print anything? Its own gate: the whole ostringstream sits inside
    /// `if (exp != 0 || money != 0 || equip != 0)`.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.experience == 0 && self.money == 0 && self.equipment == 0
    }
}

/// The one line `sub_624080` composes, key by key.
///
/// `[ДИЗ 0x624080]`, order read straight off the body — money, then experience, then
/// equipment, with a comma before every part but the first and a space before every part:
///
/// ```text
/// out = str_res["gqs_got_bonus"];
/// if (money != 0)  { out += ' ' + fmt(str_res["gqs_got_money"],      money); }
/// if (exp   != 0)  { if (money != 0) out += ','; out += ' ' + fmt(str_res["gqs_got_experience"], exp); }
/// if (equip != 0)  { if (money != 0 || exp != 0) out += ','; out += ' ' + str_res["gqs_got_equipment"]; }
/// ```
///
/// `resolve` is the `str_res` lookup (`sub_5230E0`): a key the table does not have comes back
/// as the EMPTY string, and the line keeps its commas and spaces around the hole — that is
/// what the original prints too. `fmt` fills the one `%i` of the shipped templates
/// ([`format1`]); negative sums print with their sign (`exp(-500)` → «-500 опыта»).
#[must_use]
pub fn compose_quest_reward_line(
    report: &QuestReport,
    mut resolve: impl FnMut(&str) -> String,
) -> String {
    let mut out = resolve("gqs_got_bonus");
    if report.money != 0 {
        out.push(' ');
        out.push_str(&format1(
            &resolve("gqs_got_money"),
            &report.money.to_string(),
        ));
    }
    if report.experience != 0 {
        if report.money != 0 {
            out.push(',');
        }
        out.push(' ');
        out.push_str(&format1(
            &resolve("gqs_got_experience"),
            &report.experience.to_string(),
        ));
    }
    if report.equipment != 0 {
        if report.money != 0 || report.experience != 0 {
            out.push(',');
        }
        out.push(' ');
        out.push_str(&resolve("gqs_got_equipment"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shipped `str_res.txt` texts (`[ДАН]`, cp1251) — what the original prints.
    fn resolve(key: &str) -> String {
        match key {
            "gqs_got_bonus" => "Команда получила:".to_owned(),
            "gqs_got_money" => "%i денег".to_owned(),
            "gqs_got_experience" => "%i опыта".to_owned(),
            "gqs_got_equipment" => "снаряжение".to_owned(),
            _ => String::new(),
        }
    }

    /// `samlee___0`'s hand-in pays `exp(100)` and three `give`s — the owner's scenario line.
    #[test]
    fn the_shipped_hand_in_composes_the_shipped_line() {
        let report = QuestReport {
            experience: 100,
            money: 0,
            equipment: 3,
        };
        assert_eq!(
            compose_quest_reward_line(&report, resolve),
            "Команда получила: 100 опыта, снаряжение"
        );
    }

    /// All three parts, in the body's own order: money, experience, equipment.
    #[test]
    fn three_parts_come_out_in_the_disasm_order_with_commas() {
        let report = QuestReport {
            experience: 100,
            money: 700,
            equipment: 1,
        };
        assert_eq!(
            compose_quest_reward_line(&report, resolve),
            "Команда получила: 700 денег, 100 опыта, снаряжение"
        );
    }

    /// A negative sum prints with its sign — `exp(-500)` of `_bartolomiu.act`'s `on failure`.
    #[test]
    fn a_penalty_prints_its_sign() {
        let report = QuestReport {
            experience: -500,
            money: 0,
            equipment: 0,
        };
        assert_eq!(
            compose_quest_reward_line(&report, resolve),
            "Команда получила: -500 опыта"
        );
    }

    /// A key the table lacks comes back empty, and the punctuation AROUND it stays —
    /// `sub_5230E0`'s own miss is the empty string.
    #[test]
    fn a_missing_key_leaves_a_hole_with_its_punctuation() {
        let report = QuestReport {
            experience: 100,
            money: 700,
            equipment: 0,
        };
        let resolve = |key: &str| {
            if key == "gqs_got_experience" {
                String::new()
            } else {
                resolve(key)
            }
        };
        assert_eq!(
            compose_quest_reward_line(&report, resolve),
            "Команда получила: 700 денег, "
        );
    }

    /// Zero experience is a hole in an otherwise-paid line: only `!= 0` parts print.
    #[test]
    fn a_zero_part_is_skipped_between_paid_parts() {
        let report = QuestReport {
            experience: 0,
            money: 700,
            equipment: 1,
        };
        assert_eq!(
            compose_quest_reward_line(&report, resolve),
            "Команда получила: 700 денег, снаряжение"
        );
    }
}
