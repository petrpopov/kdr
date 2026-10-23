//! Какой ствол машины стреляет: флаг двух костей дула `Vehicle+0x3E0`.
//!
//! Слот 5 модели машины `sub_444DC0` {ДИЗ 0x444DEB..0x444E2E} берёт имя кости
//! `this + 0x3B0 + 12·this[0x3E0]` (две строки `Bone one`/`Bone two` её строки `vehicle.txt`),
//! ищет кость в скелете (`sub_4557A0`) и, ТОЛЬКО если она нашлась, переключает флаг
//! `xor [esi+3E0h], 1`. Состояние живёт на модели машины всю её жизнь на карте, не на очереди.
//!
//! Слот 5 зовут по пуле три места {ДИЗ}:
//! 1. `sub_5BA800` — начало пули (`mgr+12`), на КАЖДОЙ пуле (`0x5BA852 call sub_5466E0`);
//! 2. `sub_5BA440` (слот 2 игрока эффектов) — точка вспышки. `sub_5BA230` зовёт слот 2 при
//!    `++rec[14] == 1`, а запись свежая на каждой пуле (`sub_5B9AA0` обнуляет `+0x38`,
//!    `0x5B9ADA`), и только при поднятом мире (`sub_4037C0`, `0x5BA327`). Ветка машины — `0x5BA555`;
//! 3. `sub_5BA3B0` из того же `sub_5BA440` (`0x5BA5C3`) — точка гильзы: при колонке `shell` не
//!    по умолчанию (`sub_516E20`, у всех строк поставки `0.1;0.1;0.1` {ДАН}) и непустом
//!    `shells_effect`, отличном от `-` (`0x5BA3BC..0x5BA3FD`).
//!
//! Отсюда у ракетного танка (`shells_effect = -` {ДАН}) два вызова на пулю: все ракеты выходят из
//! `Bone one` (`RTank_gun02`), вспышка — на `Bone two` (`RTank_gun03`). У паука (`shell_1_8`) вызовов
//! три, и стволы чередуются по пулям. Под опущенным миром вызов один — стволы чередуются у всех.

/// Две кости дула машины и третий вызов слота 5 на пулю (гильза).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VehicleMuzzles {
    /// `Bone one`, `Bone two` строки `vehicle.txt` (соединение с `tech.txt` по `skin`: `GraphVehicle`
    /// `sub_5458F0` отдаёт модели `tech+176`, это колонка `skin` {ПСК sub_51D3F0/sub_51A610}).
    pub bones: [String; 2],
    /// Колонка `shells_effect` непуста и не `-`: `sub_5BA3B0` зовёт слот 5 ещё раз.
    pub shell_call: bool,
}

/// Флаг `Vehicle+0x3E0`: какая из двух костей дула ответит на следующий вызов слота 5.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MuzzleCycle(pub bool);

impl VehicleMuzzles {
    /// Строка машины из её колонок (`Bone one`, `Bone two`, `shells_effect`).
    #[must_use]
    pub fn new(bone_one: &str, bone_two: &str, shells_effect: &str) -> Self {
        Self {
            bones: [bone_one.to_owned(), bone_two.to_owned()],
            shell_call: !shells_effect.is_empty() && shells_effect != "-",
        }
    }

    /// Один вызов слота 5 (`sub_444DC0`): кость под флагом; флаг переключается, только если кость
    /// нашлась (`found`). `None` — кости нет: у оригинала ответ нулевой и флаг стоит.
    pub fn call<'a>(
        &'a self,
        cycle: &mut MuzzleCycle,
        found: impl Fn(&str) -> bool,
    ) -> Option<&'a str> {
        let name = self.bones[usize::from(cycle.0)].as_str();
        if name.is_empty() || !found(name) {
            return None;
        }
        cycle.0 = !cycle.0;
        Some(name)
    }

    /// Вызовы слота 2 игрока эффектов (`sub_5BA440`, только под поднятым миром): кость вспышки, затем
    /// вызов гильзы `sub_5BA3B0`, если он есть. Ответ — кость вспышки.
    pub fn effect_calls<'a>(
        &'a self,
        cycle: &mut MuzzleCycle,
        found: impl Fn(&str) -> bool,
    ) -> Option<&'a str> {
        let flash = self.call(cycle, &found);
        if self.shell_call {
            let _shell_point = self.call(cycle, &found);
        }
        flash
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Строка `rtank` `vehicle.txt` + `shells_effect = -` строки `rocket_tank_police` `tech.txt` {ДАН}.
    fn rtank() -> VehicleMuzzles {
        VehicleMuzzles::new("RTank_gun02", "RTank_gun03", "-")
    }

    /// Строка `cyber_spider` {ДАН}: две кости, `shells_effect = shell_1_8`.
    fn spider() -> VehicleMuzzles {
        VehicleMuzzles::new(
            "Cyber_spider_gun_end01",
            "Cyber_spider_gun_end02",
            "shell_1_8",
        )
    }

    /// Очередь в порядке оригинала: на пулю `sub_5BA800`, затем (мир поднят) `sub_5BA440`.
    fn burst(
        row: &VehicleMuzzles,
        cycle: &mut MuzzleCycle,
        drawn: bool,
        n: usize,
    ) -> Vec<(String, Option<String>)> {
        (0..n)
            .map(|_| {
                let bullet = row.call(cycle, |_| true).expect("кость есть").to_owned();
                let flash = drawn.then(|| {
                    row.effect_calls(cycle, |_| true)
                        .expect("кость есть")
                        .to_owned()
                });
                (bullet, flash)
            })
            .collect()
    }

    #[test]
    fn the_rocket_tank_fires_every_rocket_from_bone_one_and_flashes_on_bone_two() {
        let row = rtank();
        let mut cycle = MuzzleCycle::default();
        let shots = burst(&row, &mut cycle, true, 3);
        for (bullet, flash) in &shots {
            assert_eq!(bullet, "RTank_gun02");
            assert_eq!(flash.as_deref(), Some("RTank_gun03"));
        }
        assert_eq!(
            cycle,
            MuzzleCycle(false),
            "два вызова на пулю: флаг вернулся"
        );
    }

    #[test]
    fn the_spider_alternates_barrels_because_of_its_shell_call() {
        let row = spider();
        let mut cycle = MuzzleCycle::default();
        let bullets: Vec<String> = burst(&row, &mut cycle, true, 4)
            .into_iter()
            .map(|(b, _)| b)
            .collect();
        assert_eq!(
            bullets,
            [
                "Cyber_spider_gun_end01",
                "Cyber_spider_gun_end02",
                "Cyber_spider_gun_end01",
                "Cyber_spider_gun_end02"
            ]
        );
    }

    /// Под опущенным миром слот 2 молчит: один вызов на пулю, стволы чередуются, а флаг переживает
    /// очередь — следующая видимая очередь танка начнётся со ВТОРОЙ кости после нечётной скрытой.
    #[test]
    fn hidden_bullets_toggle_once_and_the_flag_outlives_the_burst() {
        let row = rtank();
        let mut cycle = MuzzleCycle::default();
        let hidden: Vec<String> = burst(&row, &mut cycle, false, 3)
            .into_iter()
            .map(|(b, _)| b)
            .collect();
        assert_eq!(hidden, ["RTank_gun02", "RTank_gun03", "RTank_gun02"]);
        let shown = burst(&row, &mut cycle, true, 1);
        assert_eq!(shown[0].0, "RTank_gun03");
        assert_eq!(shown[0].1.as_deref(), Some("RTank_gun02"));
    }

    /// Кость не нашлась — ответ пуст и флаг стоит (`js loc_444E5D` обходит `xor`).
    #[test]
    fn a_missing_bone_neither_answers_nor_toggles() {
        let row = VehicleMuzzles::new("Bone09", "Bone12", "-");
        let mut cycle = MuzzleCycle::default();
        assert_eq!(row.call(&mut cycle, |_| false), None);
        assert_eq!(cycle, MuzzleCycle(false));
        let empty = VehicleMuzzles::new("", "", "-");
        assert_eq!(empty.call(&mut cycle, |_| true), None);
        assert_eq!(cycle, MuzzleCycle(false));
    }

    /// Третий вызов (гильза) есть только у настоящего `shells_effect`: без него видимая очередь бьёт
    /// всегда из первой кости, с ним стволы чередуются.
    #[test]
    fn only_a_real_shells_effect_adds_the_third_call() {
        for (effect, alternates) in [("-", false), ("", false), ("shell_2_4", true)] {
            let row = VehicleMuzzles::new("a", "b", effect);
            let mut cycle = MuzzleCycle::default();
            let bullets: Vec<String> = burst(&row, &mut cycle, true, 2)
                .into_iter()
                .map(|(b, _)| b)
                .collect();
            let want: [&str; 2] = if alternates { ["a", "b"] } else { ["a", "a"] };
            assert_eq!(bullets, want, "shells_effect {effect:?}");
        }
    }
}
