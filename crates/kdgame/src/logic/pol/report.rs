//! `PoL::QuestReporterDetails::QuestReport` — отчёт о награде, который открывает хук квеста, и одна
//! строка в панель
//! сообщений при его закрытии.
//!
//! # Механизм оригинала [ДИЗ]
//!
//! * Отчёт — запись в куче `{+0 id, +4 опыт, +8 деньги, +12 снаряжение}`; создаёт `sub_624540`
//!   (`*v0 = ++dword_7115C0; v0[1] = 0; v0[2] = 0; v0[3] = 0`), кладёт в ГЛОБАЛЬНЫЙ список
//!   `dword_7115C4` (переживает смену уровня).
//! * `PoL::QuestReportAct`: start (слот 5, `0x61C8E0`) открывает отчёт, tick (слот 6, `0x61C900`)
//!   снимает его (`sub_624460`)
//!   в кадр, когда обёрнутый акт закончился; снятие роняет ссылку, dispose `sp_counted_base_impl`
//!   (слот 1 @ `0x69A020` = `0x624440`) печатает.
//! * Пока отчёт открыт, награды суммируются в ПОСЛЕДНЮЮ запись; при ПУСТОМ списке молча игнорируются:
//!   `GiveExpAct::Do` `0x630B40` → `sub_6244B0` (`last->+4 += N`, сырое число из скрипта),
//!   `GiveMoneyAct::Do` `0x631A90` →
//!   `sub_624520` (`last->+8 += n`), каждый `ThingsGiver` слот `0x632A50`… → `sub_624500` (`++last->+12`).
//! * Печать `0x624080` говорит ТОЛЬКО если хоть одно поле не ноль.
//!
//! Порт хранит список в [`super::sched::ActQueue`] и отдаёт актам через [`super::act::ActCtx`];
//! `ReportAct` открывает/закрывает,
//! [`super::act_world`] накапливает.

use crate::logic::str_res::format1;

/// Один открытый отчёт ≙ поля `+4/+8/+12` (`+0` id нужен оригиналу для удаления из общего списка,
/// порту — нет).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct QuestReport {
    /// `+4` — сумма СЫРЫХ `N` всех `exp(N)` под отчётом, со знаком (≙ `sub_6244B0`).
    pub experience: i32,
    /// `+8` — сумма `N` всех `money(N)` (≙ `sub_624520`).
    pub money: i32,
    /// `+12` — сколько раз сработал слот выдачи (`sub_624500`); в тексте числа нет.
    pub equipment: i32,
}

impl QuestReport {
    /// Печатал бы `sub_624080` что-нибудь: его условие `if (exp != 0 || money != 0 || equip != 0)`.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.experience == 0 && self.money == 0 && self.equipment == 0
    }
}

/// Строка, которую собирает `sub_624080`, по ключам.
///
/// `[ДИЗ 0x624080]` порядок: деньги, опыт, снаряжение; запятая перед каждой частью, кроме первой,
/// пробел перед каждой:
///
/// ```text
/// out = str_res["gqs_got_bonus"];
/// if (money != 0)  { out += ' ' + fmt(str_res["gqs_got_money"],      money); }
/// if (exp   != 0)  { if (money != 0) out += ','; out += ' ' + fmt(str_res["gqs_got_experience"], exp); }
/// if (equip != 0)  { if (money != 0 || exp != 0) out += ','; out += ' ' + str_res["gqs_got_equipment"]; }
/// ```
///
/// `resolve` — поиск в `str_res` (`sub_5230E0`): отсутствующий ключ даёт ПУСТУЮ строку, запятые и
/// пробелы вокруг дыры остаются
/// (как у оригинала). `fmt` подставляет единственный `%i` ([`format1`]); отрицательные суммы со
/// знаком (`exp(-500)` → «-500 опыта»).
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

    /// Тексты `str_res.txt` из данных (`[ДАН]`, cp1251).
    fn resolve(key: &str) -> String {
        match key {
            "gqs_got_bonus" => "Команда получила:".to_owned(),
            "gqs_got_money" => "%i денег".to_owned(),
            "gqs_got_experience" => "%i опыта".to_owned(),
            "gqs_got_equipment" => "снаряжение".to_owned(),
            _ => String::new(),
        }
    }

    /// `samlee___0`: сдача платит `exp(100)` и три `give`.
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

    /// Порядок частей: деньги, опыт, снаряжение.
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

    /// Отрицательная сумма со знаком: `exp(-500)` из `on failure` в `_bartolomiu.act`.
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

    /// Отсутствующий ключ даёт пустую строку, пунктуация вокруг остаётся (`sub_5230E0`).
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

    /// Нулевой опыт — дыра в оплаченной строке: печатаются только части `!= 0`.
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
