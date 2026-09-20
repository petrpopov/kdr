//! KDR-9: опыт за убийство, повышение уровня и штраф морали при смерти.
//!
//! Разведка+спека: `docs/audit/recon-experience-for-kill.md` (каждый пункт несёт `[ДИЗ]`).
//!
//! # Устройство оригинала одной страницей
//!
//! * **Момент.** Путь гибели `sub_518BC0` шлёт оповещение `3` по шине менеджера с грузом
//!   `{жертва, убийца, 0}` (`[ДИЗ 0x518BE3..0x518BFF]`); обработчик `sub_5106A0` (тип `3`)
//!   зовёт `sub_50F7F0`, а тот — штраф морали (§4 спеки) и, если сторона убийцы равна 4,
//!   `sub_526770` — раздачу опыта.
//! * **Величина** — колонка `experience` строки убитого человека (`people.txt`,
//!   `[HumanInfo+0x30]`, геттер `sub_581850`) или `expirience_for_kill` строки техники
//!   (`tech.txt`, геттер `sub_516430`). Отрицательная у героев — убийство своего наказывается.
//! * **Раздача** (`sub_526770`): один член стороны — весь опыт ему; иначе убийце 70 %
//!   (float-арифметика, `[ДАН 0x684B14 = 0.7f]`), остаток — обрезанный в float результат
//!   вычитания — делится на остальных поровну, минимум 1; сам убийца при раздаче
//!   пропускается. Убийца-техника без водителя даёт делёж поровну на всех.
//! * **Начисление** (`sub_514190`, `__thiscall(this, дельта)`, псевдокод врёт сигнатурой):
//!   опыт зажимается нулём, уровень берётся из таблицы порогов, при росте уровня
//!   `free_points += levelup_rise × Δ` (`sub_527530`).
//! * **Пороги** (`sub_524FB0`/`sub_52BA60`/`sub_52B570`): файл
//!   `scripts/logic/levelups.txt` (`[ДАН 0x703800 → 0x690BBC]`), 19 порогов;
//!   уровень = (число порогов ≤ опыта) − 1.
//! * **Штраф при смерти** (`sub_5274C0`): морали умершего
//!   `trunc((1 − fibre) × (−40))` (`[ДАН 0x703F10 = 40]`, `fibre` — колонка `people.txt`,
//!   `[ДИЗ 0x519D93..0x519D9D]`), зажим `[0, morale_max]` (`sub_514480`, `morale_max` =
//!   стартовая колонка `morale` — блок B, `sub_511B70`).
//! * **Спавн** (`sub_511DF0` + `[ДИЗ 0x511EF3..0x511F07]`): не-герой с `base_levelup > 0`
//!   стартует с опытом `порог[base_levelup − 1]` (уровень `base_levelup − 1`) и НУЛЁВЫМИ
//!   очками (затираются после начисления); мораль — стартовая колонка `morale`.
//!
//! # Чего здесь нет (долги, §7 спеки)
//!
//! Скриптовые сигналы `team_got_exp`/`lgc_death` (нет потребителей в шипнутых данных),
//! события `0x32`/`9`/`0x12` на шине владельца (нет подписчиков — лист персонажа KDR-47),
//! сторож бита `0x100000` (писателя бита нет, скан .text 2026-08-24 — ветка недостижима),
//! постоянная запись героя между картами (`sub_57C200`, нет сохранений).

use serde::{Deserialize, Serialize};

use super::people::PersonInfo;

/// Числитель раздачи: `mulss xmm0, [0x684B14]` перед `cvttss2si` — доля убийцы
/// (`[ДАН 0x684B14 = 0.69999999f32]`).
const KILLER_SHARE: f32 = 0.7;

/// Множитель штрафа морали: `[ДАН 0x703F10 = 40]` (`sub_5274C0`, правится модами).
const DEATH_PENALTY: f32 = -40.0;

/// Пороги уровней `Scripts/Logic/levelups.txt` ≙ ленивый синглтон `sub_52BA60`,
/// заполненный `sub_524FB0`.
///
/// У оригинала каждая строка файла парсится в `int` (`istringstream >> int`,
/// `[ПСК 0x524FB0]`) — здесь то же: построчно, пробелы по краям обрезаются. Пустая таблица
/// — ошибка: у оригинала она дала бы уровень −1 на всякий опыт, что ни одна строка данных
/// не допускает (`[ДАН]`: 19 порогов, первый 0).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LevelThresholds {
    thresholds: Vec<i32>,
}

impl LevelThresholds {
    /// Прочитать файл порогов.
    pub fn parse(bytes: &[u8]) -> Result<LevelThresholds, String> {
        let text = std::str::from_utf8(bytes).map_err(|_| "levelups.txt: не UTF-8".to_owned())?;
        let mut thresholds = Vec::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let value: i32 = line
                .parse()
                .map_err(|_| format!("levelups.txt: строка \"{line}\" не является целым числом"))?;
            thresholds.push(value);
        }
        if thresholds.is_empty() {
            return Err("levelups.txt: ни одного порога".to_owned());
        }
        Ok(LevelThresholds { thresholds })
    }

    /// ≙ `sub_52B570`: уровень = (число порогов ≤ опыта) − 1.
    ///
    /// `[ДИЗ 0x52B587..0x52B59B]`: проход по таблице, пока опыт >= порога; исчерпана —
    /// последний индекс. Опыт ниже первого порога даёт −1 — на данных недостижимо
    /// (первый порог 0, а опыт зажат нулём снизу), ветка сохранена как есть.
    #[must_use]
    pub fn level_for(&self, exp: i32) -> i32 {
        let crossed = self.thresholds.iter().filter(|&&t| exp >= t).count();
        crossed as i32 - 1
    }

    /// ≙ `sub_52BCB0`: порог по индексу, за концом — последний.
    #[must_use]
    pub fn threshold_at(&self, index: i32) -> i32 {
        let last = self.thresholds.len() as i32 - 1;
        let index = index.min(last).max(0);
        self.thresholds[index as usize]
    }

    /// Сколько порогов — тестовый шов.
    #[doc(hidden)]
    #[must_use]
    pub fn debug_len(&self) -> usize {
        self.thresholds.len()
    }
}

/// Опыт, уровень, свободные очки и мораль живого тела ≙ блок A живой сущности
/// (`sub_516680`): `+0x10` уровень, `+0x14` опыт, `+0x18` свободные очки, `+0x24` мораль.
///
/// Заводится только людям (`people.txt`): техника опыт не получает вовсе — фильтр раздачи
/// `sub_5205F0(..., 0x100, …)` берёт kind `0x100` (`[ДИЗ 0x52687C: push 0x100]`), и штраф
/// смерти её не трогает (`sub_5274C0` выходит при непустом слоте 7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Experience {
    /// `+0x10` — уровень.
    pub level: i32,
    /// `+0x14` — накопленный опыт, зажат нулём снизу (`[ДИЗ 0x5141B6: cmovs]`).
    pub exp: i32,
    /// `+0x18` — свободные очки характеристик (`[ДИЗ 0x514224: add [ebx+0x18], eax]`).
    pub free_points: i32,
    /// `+0x24` — мораль; максимум — та же стартовая колонка `morale` (блок B, `sub_511B70`).
    pub morale: i32,
    pub morale_max: i32,
}

impl Experience {
    /// Стартовое состояние спавна ≙ `sub_511DF0` (`a1[4]=0; a1[5]=0; a1[6]=0; a1[9]=morale`)
    /// плюс `[ДИЗ 0x511EF3..0x511F07]`: не-герой с `base_levelup > 0` получает опыт
    /// `порог[base_levelup − 1]` (уровень выходит `base_levelup − 1`), а очки затираются
    /// нулём ПОСЛЕ начисления (`[ДИЗ 0x511F07: mov dword ptr [esi+0x18], 0]`).
    #[must_use]
    pub fn at_spawn(person: &PersonInfo, thresholds: &LevelThresholds) -> Experience {
        let base_levelup = person.base_levelup;
        let (level, exp) = if base_levelup > 0 {
            let level = base_levelup - 1;
            (level, thresholds.threshold_at(level))
        } else {
            (0, 0)
        };
        Experience {
            level,
            exp,
            free_points: 0,
            morale: person.morale,
            morale_max: person.morale,
        }
    }

    /// ≙ `sub_514190` (`__thiscall(this, дельта)`, `[ДИЗ 0x514190..0x514256]`).
    ///
    /// Опыт зажимается нулём; уровень пересчитывается по [`LevelThresholds`]; при росте
    /// уровня очки `rise × Δ` прибавляются с тем же зажимом. Возвращает `(старый, новый)`
    /// уровням повышения — единственное, что у порта наблюдаемо (события `0x32`/`9`/`0x12`
    /// не переносятся: подписчиков нет, §7 спеки).
    pub fn give(
        &mut self,
        thresholds: &LevelThresholds,
        delta: i32,
        rise: i32,
    ) -> Option<(i32, i32)> {
        // `[ДИЗ 0x5141AB: add [ebx+0x14], eax]` и `[ДИЗ 0x5141B6: cmovs eax, 0]` —
        // зажим нулём, ниже которого опыт не опускается.
        self.exp = (self.exp + delta).max(0);
        let old_level = self.level;
        // `[ДИЗ 0x5141C4..0x5141CB]`: уровень всегда пересчитывается из таблицы порогов.
        let new_level = thresholds.level_for(self.exp);
        if new_level > old_level {
            // `[ДИЗ 0x5141E3: mov [ebx+0x10], eax]`.
            self.level = new_level;
            // `[ДИЗ 0x514224: add [ebx+0x18], eax]` с тем же зажимом нулём
            // (`[ДИЗ 0x514230: cmovs]`); величина — `sub_527530`.
            self.free_points =
                (self.free_points + levelup_points(rise, new_level, old_level)).max(0);
            Some((old_level, new_level))
        } else {
            None
        }
    }

    /// ≙ `sub_514480` — зажим `[0, morale_max]` и запись (`[ДИЗ 0x51449C..0x5144B5]`).
    pub fn apply_morale_delta(&mut self, delta: i32) {
        self.morale = (self.morale + delta).clamp(0, self.morale_max);
    }
}

/// ≙ `sub_5274C0`: величина штрафа морали при смерти —
/// `trunc((1.0f − fibre) × (−40))`, обрезание к нулю (`cvttss2si`).
///
/// `fibre` — колонка `people.txt` (`[ДИЗ 0x519D93..0x519D9D]`), `[ДАН 0x703F10 = 40]`.
/// Зажим к `[0, morale_max]` делает [`Experience::apply_morale_delta`], как у оригинала
/// `sub_514480` отделяет зажим от вычисления величины.
#[must_use]
pub fn morale_penalty(fibre: f32) -> i32 {
    // Порядок операций — из `[ДИЗ 0x5274C0]`: `1.0f − f`, потом умножение на
    // `(float)(−40)`; перевод в int — обрезание к нулю.
    ((1.0 - fibre) * DEATH_PENALTY) as i32
}

/// ≙ `sub_527530`: очки за повышение уровня — `rise × (новый − старый)`, и ноль, если
/// новый не больше старого (`[ДИЗ 0x527551..0x527561]`).
#[must_use]
pub fn levelup_points(rise: i32, new_level: i32, old_level: i32) -> i32 {
    if old_level + 1 > new_level {
        // `[ДИЗ 0x52755C: jg 0x527566 -> xor eax, eax]`.
        0
    } else {
        rise * (new_level - old_level)
    }
}

/// Одна выдача раздачи: кому (номер тела) и сколько.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Share {
    pub body: usize,
    pub delta: i32,
}

/// ≙ `sub_526770` — правило раздачи опыта за убийство.
///
/// * величина 0 — никому и ничего: гейт стоит до всего тела (`[ДИЗ 0x526798: mov esi,
///   [ebp+8]; test esi, esi; je 0x52690a]`), поэтому «`per == 0` → 1» на нулевой величине
///   не срабатывает. На данных достижимо: `speaker`/`roby_soul` (`experience 0`),
///   `gate_1..3` (`expirience_for_kill 0`);
/// * членов нет — никому (`[ДИЗ 0x5268BD: test esi, esi; je]`);
/// * член один — весь опыт ему (`[ДИЗ 0x5268C6..0x526905]`);
/// * иначе (персона убийцы есть): доля убийцы `trunc(величина×0.7)` в float, остаток —
///   `trunc(float(величина) − float(доля))` — делится на остальных (`[ДИЗ
///   0x526920..0x52697D]`); `per == 0` принудительно превращается в **1** — в том числе
///   при отрицательной величине, где это баг оригинала «штраф стал наградой»
///   (`[ДИЗ 0x526975: cmove eax, ecx]`); убийца при раздаче пропускается
///   (`[ДИЗ 0x5269EE: cmp esi, eax; je]`);
/// * персоны нет (убийца-техника без водителя): весь опыт делится на ПОЛНОЕ число членов
///   (`dec esi` в этой ветке не выполняется, `[ДИЗ 0x526965..0x526969]`), минимум 1.
///
/// `members` — номера живых людей стороны убийцы в порядке реестра, `killer` — тело
/// убийцы, `killer_has_person` — «слот 5 непуст» (человек, либо техника с водителем).
#[must_use]
pub fn share_kill_exp(
    kill_exp: i32,
    killer: usize,
    killer_has_person: bool,
    members: &[usize],
) -> Vec<Share> {
    if kill_exp == 0 {
        // `[ДИЗ 0x526798..0x52679D]` — нулевая величина до всего тела.
        return Vec::new();
    }
    let Some(&first) = members.first() else {
        // `[ДИЗ 0x5268BF: je 0x52690a]` — счётчик обошёл пустую сторону, выхода нет.
        return Vec::new();
    };
    if members.len() == 1 {
        return vec![Share {
            body: first,
            delta: kill_exp,
        }];
    }

    let per;
    if killer_has_person {
        // `[ДИЗ 0x526920..0x52693B]`: `cvtdq2ps; mulss 0.7f; cvttss2si`.
        // Произведение живёт в float-регистре ([ebp-0x14]): обрезание — только
        // для доли убийцы, остаток вычитает НЕобрезанное произведение.
        let killer_float = kill_exp as f32 * KILLER_SHARE;
        let killer_share = killer_float as i32;
        // `[ДИЗ 0x526954..0x52695F]`: `subss xmm0, [ebp-0x14]` — остаток =
        // float(величина) − float(произведение), затем обрезание: на 101 даёт
        // 30 (101 − 70.699997), а не 31.
        let remainder = (kill_exp as f32 - killer_float) as i32;
        // `dec esi` — убийца из дележа исключён.
        per = share_per(remainder, members.len() - 1);
        let mut shares = vec![Share {
            body: killer,
            delta: killer_share,
        }];
        shares.extend(
            members
                .iter()
                .copied()
                .filter(|&body| body != killer)
                .map(|body| Share { body, delta: per }),
        );
        shares
    } else {
        // Ветка `edi == 0`: делитель — ПОЛНЫЙ счёт (`[ДИЗ 0x526965..0x526969]`).
        per = share_per(kill_exp, members.len());
        members
            .iter()
            .copied()
            .map(|body| Share { body, delta: per })
            .collect()
    }
}

/// `cdq; idiv; cmove eax, 1` — целочисленное деление с принудительной единицей вместо
/// нуля; знак не проверяется, поэтому отрицательный остаток, сократившийся до нуля,
/// превращается в награду (`[ДИЗ 0x526968..0x526977]`).
fn share_per(total: i32, members: usize) -> i32 {
    let members = members.max(1) as i32;
    let per = total / members;
    if per == 0 {
        1
    } else {
        per
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Пороги `[ДАН] levelups.txt`, строка за строкой.
    const SHIPPED: &[i32] = &[
        0, 500, 3000, 7000, 12500, 20000, 29000, 41000, 55000, 75000, 100000, 150000, 200000,
        260000, 330000, 410000, 500000, 600000, 999998,
    ];

    fn shipped() -> LevelThresholds {
        let mut bytes = Vec::new();
        for (i, t) in SHIPPED.iter().enumerate() {
            if i > 0 {
                bytes.push(b'\n');
            }
            bytes.extend_from_slice(t.to_string().as_bytes());
        }
        LevelThresholds::parse(&bytes).expect("шипнутые пороги читаются")
    }

    // -- таблица порогов ----------------------------------------------------------------------

    /// `[ДАН]` 19 порогов читаются построчно; пустых строк в файле нет.
    #[test]
    fn shipped_thresholds_parse_line_by_line() {
        let thresholds = shipped();
        assert_eq!(thresholds.debug_len(), 19, "в файле 19 строк-порогов");
        assert_eq!(thresholds.threshold_at(0), 0);
        assert_eq!(thresholds.threshold_at(18), 999_998);
    }

    /// Уровень = (число порогов <= опыта) − 1: `[ДИЗ 0x52B587..0x52B59B]`.
    #[test]
    fn level_counts_thresholds_crossed() {
        let thresholds = shipped();
        assert_eq!(thresholds.level_for(0), 0, "первый порог 0");
        assert_eq!(thresholds.level_for(499), 0);
        assert_eq!(thresholds.level_for(500), 1);
        assert_eq!(thresholds.level_for(2_999), 1);
        assert_eq!(thresholds.level_for(3_000), 2);
        assert_eq!(thresholds.level_for(12_499), 3);
        assert_eq!(thresholds.level_for(12_500), 4);
        assert_eq!(thresholds.level_for(600_000), 17);
        assert_eq!(
            thresholds.level_for(999_997),
            17,
            "последний порог ещё не взят"
        );
        assert_eq!(thresholds.level_for(999_998), 18);
        assert_eq!(
            thresholds.level_for(i32::MAX),
            18,
            "за концом таблицы — последний уровень"
        );
    }

    /// `sub_52BCB0`: индекс за концом даёт последний порог.
    #[test]
    fn threshold_at_clamps_to_the_last_entry() {
        let thresholds = shipped();
        assert_eq!(thresholds.threshold_at(25), 999_998);
        assert_eq!(thresholds.threshold_at(-3), 0);
    }

    // -- спавн --------------------------------------------------------------------------------

    /// Рядовой (`base_levelup = 1`): уровень 0, опыта 0, очков 0, мораль полная.
    #[test]
    fn a_regular_spawn_starts_at_level_zero_with_full_morale() {
        let person = PersonInfo {
            base_levelup: 1,
            morale: 90,
            ..triweekly()
        };
        let exp = Experience::at_spawn(&person, &shipped());
        assert_eq!(exp.level, 0);
        assert_eq!(exp.exp, 0);
        assert_eq!(exp.free_points, 0, "очки затираются нулём: [ДИЗ 0x511F07]");
        assert_eq!(exp.morale, 90);
        assert_eq!(exp.morale_max, 90);
    }

    /// Ветеран (`base_levelup = 3`): старт с уровнем 2 и опытом порога 2 —
    /// `[ДИЗ 0x511EF3..0x511F02]`.
    #[test]
    fn a_base_levelup_above_one_starts_higher() {
        let person = PersonInfo {
            base_levelup: 3,
            morale: 70,
            ..triweekly()
        };
        let exp = Experience::at_spawn(&person, &shipped());
        assert_eq!(exp.level, 2, "base_levelup − 1");
        assert_eq!(exp.exp, 3_000, "порог[base_levelup − 1]");
        assert_eq!(exp.free_points, 0);
        assert_eq!(exp.morale, 70);
    }

    // -- начисление ----------------------------------------------------------------------------

    /// Начисление поднимает уровень ровно на взятых порогах, очки — `rise × Δ`:
    /// `[ДИЗ 0x5141AB..0x514224]`.
    #[test]
    fn giving_exp_raises_the_level_and_pays_points() {
        let mut exp = Experience {
            level: 0,
            exp: 0,
            free_points: 0,
            morale: 100,
            morale_max: 100,
        };
        let raised = exp.give(&shipped(), 600, 2).expect("уровень вырос");
        assert_eq!(raised, (0, 1));
        assert_eq!(exp.exp, 600);
        assert_eq!(exp.level, 1);
        assert_eq!(exp.free_points, 2, "rise × Δ = 2 × 1");
    }

    /// Перескок двух порогов сразу: очки за КАЖДЫЙ уровень — `[ДИЗ 0x52755E: imul]`.
    #[test]
    fn a_multi_level_jump_pays_for_every_level() {
        let mut exp = Experience {
            level: 0,
            exp: 0,
            free_points: 1,
            morale: 100,
            morale_max: 100,
        };
        let raised = exp.give(&shipped(), 3_500, 2).expect("уровень вырос");
        assert_eq!(raised, (0, 2));
        assert_eq!(exp.exp, 3_500);
        assert_eq!(exp.level, 2);
        assert_eq!(exp.free_points, 5, "1 + 2 × 2");
    }

    /// Уровень не вырос — очков нет: `[ДИЗ 0x5141D5: jle 0x514241]`.
    #[test]
    fn exp_without_a_new_level_pays_nothing() {
        let mut exp = Experience {
            level: 1,
            exp: 500,
            free_points: 0,
            morale: 100,
            morale_max: 100,
        };
        assert!(exp.give(&shipped(), 100, 2).is_none(), "уровень тот же");
        assert_eq!(exp.exp, 600);
        assert_eq!(exp.level, 1);
        assert_eq!(exp.free_points, 0);
    }

    /// Отрицательная дельта зажимает опыт нулём, но НИЖЕ уровня не опускает:
    /// `[ДИЗ 0x5141B6: cmovs]` + рост уровня — единственное событие начисления.
    #[test]
    fn a_negative_delta_clamps_exp_at_zero_and_never_lowers_the_level() {
        let mut exp = Experience {
            level: 4,
            exp: 12_500,
            free_points: 3,
            morale: 100,
            morale_max: 100,
        };
        assert!(exp.give(&shipped(), -20_000, 2).is_none());
        assert_eq!(exp.exp, 0);
        assert_eq!(exp.level, 4, "уровень только растёт");
        assert_eq!(exp.free_points, 3);
    }

    /// Дельта 0 — опыт не тронут, событий нет.
    #[test]
    fn a_zero_delta_changes_nothing() {
        let mut exp = Experience {
            level: 1,
            exp: 500,
            free_points: 2,
            morale: 100,
            morale_max: 100,
        };
        assert!(exp.give(&shipped(), 0, 2).is_none());
        assert_eq!(exp.exp, 500);
        assert_eq!(exp.free_points, 2);
    }

    // -- очки за уровень ----------------------------------------------------------------------

    /// `sub_527530`: `rise × Δ`, ноль без роста — `[ДИЗ 0x527551..0x527561]`.
    #[test]
    fn levelup_points_table() {
        assert_eq!(levelup_points(7, 1, 0), 7);
        assert_eq!(levelup_points(7, 5, 2), 21);
        assert_eq!(levelup_points(8, 3, 3), 0, "уровень тот же");
        assert_eq!(levelup_points(8, 2, 3), 0, "понижения не бывает");
        assert_eq!(levelup_points(0, 5, 1), 0, "у строки rise = 0 очков и нет");
    }

    // -- мораль --------------------------------------------------------------------------------

    /// `sub_5274C0`: `trunc((1 − fibre) × (−40))` — числа сняты с f32-арифметики.
    #[test]
    fn morale_penalty_table() {
        assert_eq!(morale_penalty(1.0), 0, "fibre 1.0 — штрафа нет");
        assert_eq!(morale_penalty(0.99), 0, "0.4 не дотягивает до единицы");
        assert_eq!(morale_penalty(0.9), -4, "player");
        assert_eq!(morale_penalty(0.8), -7);
        assert_eq!(morale_penalty(0.7), -12);
        assert_eq!(morale_penalty(0.6), -15);
        assert_eq!(morale_penalty(0.5), -20);
        assert_eq!(morale_penalty(0.0), -40);
    }

    /// Зажим `[0, morale_max]` — `sub_514480`, максимум не даёт подняться.
    #[test]
    fn morale_clamps_to_zero_and_max() {
        let mut exp = Experience {
            level: 0,
            exp: 0,
            free_points: 0,
            morale: 100,
            morale_max: 100,
        };
        exp.apply_morale_delta(-40);
        assert_eq!(exp.morale, 60);
        exp.apply_morale_delta(-40);
        assert_eq!(exp.morale, 20);
        exp.apply_morale_delta(-40);
        assert_eq!(exp.morale, 0, "ниже нуля не падает");
        exp.apply_morale_delta(999);
        assert_eq!(exp.morale, 100, "выше максимума не растёт");
    }

    // -- раздача -------------------------------------------------------------------------------

    /// Членов нет — опыта никто не получает: `[ДИЗ 0x5268BD: test esi, esi; je]`.
    #[test]
    fn an_empty_side_gets_nothing() {
        assert!(share_kill_exp(100, 7, true, &[]).is_empty());
    }

    /// Величина 0 — раздачи нет вовсе, гейт до всего тела: `[ДИЗ 0x526798..0x52679D]`.
    /// Наивная реализация без гейта выдала бы «per == 0 → 1» наблюдателям.
    #[test]
    fn a_zero_reward_is_not_handed_out_at_all() {
        assert!(share_kill_exp(0, 1, true, &[1, 2]).is_empty());
        assert!(share_kill_exp(0, 1, false, &[1, 2, 3]).is_empty());
        assert!(share_kill_exp(0, 1, true, &[1]).is_empty());
    }

    /// Один член стороны — весь опыт ему: `[ДИЗ 0x5268C6..0x526905]`.
    #[test]
    fn a_lone_member_takes_it_all() {
        assert_eq!(
            share_kill_exp(100, 5, true, &[5]),
            vec![Share {
                body: 5,
                delta: 100
            }]
        );
    }

    /// Убийца + двое: 70 % убийце, остаток поровну, убийца при раздаче пропущен.
    #[test]
    fn the_killer_takes_seventy_percent_and_the_rest_is_split() {
        let shares = share_kill_exp(100, 1, true, &[1, 2, 3]);
        assert_eq!(
            shares,
            vec![
                Share { body: 1, delta: 70 },
                Share { body: 2, delta: 15 },
                Share { body: 3, delta: 15 },
            ]
        );
    }

    /// Остаток считается В FLOAT: 101 × 0.7 = 70.699997, убийце trunc = 70, остаток
    /// `trunc(101.0 − 70.699997) = 30` (не 31).
    #[test]
    fn the_remainder_is_subtracted_in_float() {
        let shares = share_kill_exp(101, 0, true, &[0, 1, 2]);
        assert_eq!(shares[0].delta, 70);
        assert_eq!(shares[1].delta, 15, "30 / 2");
        assert_eq!(shares[2].delta, 15);

        // Один напарник: trunc(101.0 − 70.699997) = 30 — целочисленное
        // вычитание 101 − 70 дало бы 31.
        let pair = share_kill_exp(101, 0, true, &[0, 3]);
        assert_eq!(pair[1].delta, 30, "30 / 1, не 31");

        // Четверо: 97 × 0.7 = 67.899994, остаток 29 → 29 / 3 = 9
        // (целочисленный вариант: 97 − 67 = 30 → 10).
        let quad = share_kill_exp(97, 0, true, &[0, 4, 5, 6]);
        assert_eq!(quad[1].delta, 9, "29 / 3, не 10");
    }

    /// `per == 0` превращается в 1: `[ДИЗ 0x526975: cmove eax, ecx]`.
    #[test]
    fn a_zero_per_becomes_one() {
        let shares = share_kill_exp(3, 9, true, &[9, 8, 7]);
        assert_eq!(
            shares,
            vec![
                Share { body: 9, delta: 2 },
                Share { body: 8, delta: 1 },
                Share { body: 7, delta: 1 },
            ],
            "70% = 2, остаток 0, per = 0/2 -> 1"
        );
    }

    /// …в том числе когда и доля убийцы нулевая: опыт 1 на троих.
    #[test]
    fn a_tiny_reward_still_pays_one_to_the_bystanders() {
        let shares = share_kill_exp(1, 4, true, &[4, 5, 6]);
        assert_eq!(
            shares,
            vec![
                Share { body: 4, delta: 0 },
                Share { body: 5, delta: 1 },
                Share { body: 6, delta: 1 },
            ]
        );
    }

    /// Убийство своего: отрицательная величина делится честно, пока `idiv` не даёт ноль.
    #[test]
    fn a_negative_reward_is_shared_as_is() {
        let shares = share_kill_exp(-100, 2, true, &[2, 3, 4]);
        assert_eq!(
            shares,
            vec![
                Share {
                    body: 2,
                    delta: -70
                },
                Share {
                    body: 3,
                    delta: -15
                },
                Share {
                    body: 4,
                    delta: -15
                },
            ]
        );
    }

    /// ⚠️ Баг оригинала: `−1` даёт долю убийцы 0, остаток −1, `per = −1/2 = 0 -> +1` —
    /// штраф превращается в награду (`cmove eax, 1` не смотрит на знак).
    #[test]
    fn a_negative_remainder_rounded_to_zero_becomes_a_reward() {
        let shares = share_kill_exp(-1, 2, true, &[2, 3, 4]);
        assert_eq!(
            shares,
            vec![
                Share { body: 2, delta: 0 },
                Share { body: 3, delta: 1 },
                Share { body: 4, delta: 1 },
            ],
            "cmove eax, 1 знака не проверяет: [ДИЗ 0x526975]"
        );
    }

    /// Убийца-техника без водителя: делёж на ПОЛНОЕ число членов, минимум 1 —
    /// `[ДИЗ 0x526965..0x526969]` (ветка `edi == 0`, `dec esi` не выполняется).
    #[test]
    fn without_a_person_the_whole_reward_is_split_evenly() {
        let shares = share_kill_exp(100, 0, false, &[0, 1]);
        assert_eq!(
            shares,
            vec![Share { body: 0, delta: 50 }, Share { body: 1, delta: 50 },]
        );
        let tiny = share_kill_exp(1, 0, false, &[0, 1, 2]);
        assert_eq!(
            tiny,
            vec![
                Share { body: 0, delta: 1 },
                Share { body: 1, delta: 1 },
                Share { body: 2, delta: 1 },
            ],
            "1/3 = 0 -> 1 каждому"
        );
    }

    // -- фикстура -----------------------------------------------------------------------------

    /// Строка-болванка: тесты заполняют только те колонки, которые проверяют.
    fn triweekly() -> PersonInfo {
        use crate::logic::people::PersonRole;
        PersonInfo {
            sys_name: "triweekly".to_owned(),
            name: "Triweekly".to_owned(),
            role: PersonRole::Enemy,
            health: 20,
            strength: 40,
            dexterity: 75,
            reaction: 40,
            accuracy: 40,
            morale: 100,
            wisdom: 70,
            mechanics: 0,
            sight_radius: 20,
            sight_angle: 120,
            experience: 0,
            flame_res: 0,
            electric_res: 0,
            shock_res: 0,
            base_levelup: 1,
            levelup_rise: 1,
            fibre: 1.0,
            force: "army".to_owned(),
            description: None,
            animations: String::new(),
            skin: String::new(),
            suits: Default::default(),
            scuba: None,
            danger_points: 0,
            shot_bones: Vec::new(),
            view_bone: String::new(),
            rank: 0,
            cannot_dismiss: false,
            can_swap: false,
            can_use_scuba: false,
        }
    }
}
