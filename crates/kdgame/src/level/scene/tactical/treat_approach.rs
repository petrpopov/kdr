//! Тактика: лечение другого бойца — подход к пациенту и само лечение.

use crate::level::scene::*;

impl GameScene {
    /// Клик `TreatmentCursorMgr` (`sub_569350`: наполнить `TreatmentManager`, `sub_56AE20`). Гейты — те, что оригинал считает на наведении (`sub_5658F0`), в его порядке: аптечка (`gf_no_medikit`), пациент (`gf_no_ent_4_treat`), досягаемость (`gf_out_of_rng`, `sub_52CBC0`), «не ранен» (`aiu_not_ill`, здоровье ≥ максимума), цена МП `активация + (волна−1)·mp_per_hex` против остатка в бою (`aiu_no_mps_for_treat`). Дальше `sub_56AE20` состояние `2`: слот 4 (`sub_56DA70`, [`crate::logic::hack::needs_approach`]) — не вплотную, значит слот 1 (`sub_5683A0`) строит ходьбу к клетке рядом, лечение (слот 2) ждёт прибытия; вплотную или сам себя — лечит сразу.
    /// ОТСТУПЛЕНИЕ: поворот к пациенту (состояние `3`, слоты 5/3 `sub_56DBF0`/`sub_5687D0`) не воспроизведён — тот же пробел, что у подхода взлома. Фраз и анимации лечения у оригинала нет: `treatment` в `sounds.txt` — реплика «замечен враг» по сумме опасности, к лечению не относится; слышно только `hit_medikit` ([`Self::announce_healing`]). `true` — клик съеден (лечение сделано или начат подход).
    pub(in crate::level::scene) fn treat_order(&mut self, healer: usize, patient: usize) -> bool {
        self.treat_order_inner(healer, patient, true)
    }

    fn treat_order_inner(&mut self, healer: usize, patient: usize, allow_approach: bool) -> bool {
        if self.player_input_locked() && allow_approach {
            return false;
        }
        let price = match self.treatment_verdict(healer) {
            TreatmentVerdict::NoMedikit => {
                self.post_str_res("gf_no_medikit");
                return false;
            }
            // Нехватка МП проверяется в оригинале ПОСЛЕДНЕЙ (после досягаемости и «не ранен»): здесь только запоминается.
            TreatmentVerdict::OutOfMovePoints => None,
            TreatmentVerdict::Dose { price, .. } => Some(price),
        };
        let Some(patient_body) = self.try_body(patient) else {
            self.post_str_res("gf_no_ent_4_treat");
            return false;
        };
        // `sub_52CBC0`: себя лечить можно всегда, чужого — только достижимого.
        if healer != patient && !self.hack_reachable(Some(healer), Some(patient)) {
            self.post_str_res("gf_out_of_rng");
            return false;
        }
        if !patient_body
            .health
            .is_some_and(|health| health.current < health.max)
        {
            let name = if patient_body.display_name.trim().is_empty() {
                patient_body.sys_name.clone()
            } else {
                patient_body.display_name.clone()
            };
            let line = str_res::format1(self.level.strings.get("aiu_not_ill"), &name);
            self.post_message(line);
            return false;
        }
        let Some(price) = price else {
            self.post_str_res("aiu_no_mps_for_treat");
            return false;
        };
        let healer_hex = self.try_body(healer).map_or(0, |body| body.hex);
        let blocker = self.blocker_toward(healer_hex, patient);
        let needs_walk = healer != patient
            && hack::needs_approach(healer, patient, blocker.map(|entry| entry.cost));
        // Цена «с дорогой» — только до подхода: на прибытии ходьба уже оплачена движением.
        let full_price = if needs_walk {
            self.action_price_with_approach(healer, patient, price)
        } else {
            price
        };
        let short_of_mp = self
            .try_body(healer)
            .and_then(|body| body.current_mp)
            .is_some_and(|mp| mp < full_price);
        if self.combat_mode() && short_of_mp {
            self.post_str_res("aiu_no_mps_for_treat");
            return false;
        }
        if needs_walk {
            if !allow_approach {
                eprintln!(
                    "kdrport level {}: body #{healer} did not reach #{patient} -- the treatment is \
                     cancelled (sub_570460)",
                    self.level.name
                );
                return false;
            }
            return self.start_treat_approach(healer, patient, healer_hex, blocker);
        }
        if let Some(done) = self.apply_treatment(healer, patient) {
            self.tech_note(format!("лечение: +{} ОЗ", done.restored));
        }
        true
    }

    /// Слот 1 `TreatmentManager` (`sub_5683A0`) — тот же построитель, что у взлома ([`Self::start_hack_approach`]): клетка из записи волны рядом с пациентом, маска пути `0x8FBB`.
    fn start_treat_approach(
        &mut self,
        healer: usize,
        patient: usize,
        healer_hex: usize,
        blocker: Option<crate::logic::path::Blocker>,
    ) -> bool {
        let Some(goal_hex) = blocker.map(|entry| entry.from) else {
            self.post_str_res("gf_out_of_rng");
            return false;
        };
        let route = self.world.sealed_grid.as_ref().and_then(|sealed| {
            let occupancy = self.occupancy_by_hex();
            let field = PassField::compute(sealed, healer_hex, occupant_lookup(&occupancy));
            field.path_to(sealed, goal_hex)
        });
        let Some(route) = route else {
            self.post_str_res("gf_out_of_rng");
            return false;
        };
        if route.is_empty() {
            return self.treat_order_inner(healer, patient, false);
        }
        if !self.start_move_along(healer, &route, activity::MASK_MOVE_PLAYER) {
            return false;
        }
        eprintln!(
            "kdrport level {}: body #{healer} walks {} hexes to treat #{patient} (goal hex {goal_hex})",
            self.level.name,
            route.len()
        );
        self.approaches.treatment = Some(PendingTreatment {
            healer,
            patient,
            goal_hex,
        });
        true
    }

    /// Подход кончился (`sub_570460`, состояние `2`): дошёл до намеченной клетки — слот 4 спрашивается заново, и лечение идёт; не дошёл — отмена.
    pub(in crate::level::scene) fn finish_treat_approach(&mut self, pending: PendingTreatment) {
        let reached = self.try_body(pending.healer).map(|body| body.hex);
        if reached != Some(pending.goal_hex) {
            eprintln!(
                "kdrport level {}: body #{} stopped short of hex {} -- no treatment",
                self.level.name, pending.healer, pending.goal_hex
            );
            return;
        }
        self.treat_order_inner(pending.healer, pending.patient, false);
    }
}

/// Отложенное ЛЕЧЕНИЕ — близнец [`PendingHack`](super::PendingHack): кто к кому идёт и в какую клетку.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::level::scene) struct PendingTreatment {
    pub(in crate::level::scene) healer: usize,
    pub(in crate::level::scene) patient: usize,
    /// Клетка из записи волны рядом с пациентом ([`crate::logic::path::Blocker::from`]).
    pub(in crate::level::scene) goal_hex: usize,
}
