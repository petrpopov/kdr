//! Загрузка сейва: хвост после сборки карты из файла.
//!
//! Тела и трупы без записи уже построены из сейва проходом видов
//! (`super::population::restore_population`, как чтение `logic_entities`/`CPOOL` оригинала): у
//! каждого тела своя фигура, номер — номер файла. Здесь остаётся то, что сборка сделать не может:
//! положить показ трупов (`CorpseDisplay`) и вернуть телам логику файла поверх того, что успел
//! раздать вход на карту (очки хода, боевые стойки).

use crate::level::scene::*;

/// На сколько секунд назад отодвинуть начало клипа смерти восстановленного трупа: труп лежит, а не
/// падает заново при загрузке ([`CorpseDisplay::playing`]). Любое число длиннее самого длинного
/// клипа смерти поставки.
const CORPSE_SETTLED_SECONDS: f32 = 600.0;

impl GameScene {
    /// Трупы без записи из сейва (`CPOOL`): показ с той же строкой клипов, вариантом смерти, моделью в
    /// руке и обликом, что были при смерти; сейвовая половина ([`CorpseRemains`]) — снова при трупе,
    /// чтобы следующий сейв записал его так же.
    pub(in crate::level::scene) fn lay_restored_corpses(
        &mut self,
        corpses: Vec<super::stages::RestoredCorpse>,
    ) {
        let count = corpses.len();
        for restored in corpses {
            let super::stages::RestoredCorpse {
                saved,
                drawn,
                pools,
            } = restored;
            let stance_pools = pools.map(|pools| {
                if saved.crouching {
                    pools.crouch.clone()
                } else {
                    pools.stand.clone()
                }
            });
            let display = self.corpse_display_from_save(&saved, drawn, stance_pools);
            self.objects.corpses.lay(saved.was_number, display);
        }
        if count > 0 {
            eprintln!(
                "kdrport level {}: save restore -- {count} corpse(s) laid from the save",
                self.level.name
            );
        }
    }

    /// Трупы с живой записью (стратегия гибели запись оставила): фигура — их тела; телу ставится
    /// движение «смерть», дом трупа кладётся как при смерти.
    pub(in crate::level::scene) fn lay_registered_corpses(
        &mut self,
        corpses: &[crate::logic::saves::SaveCorpse],
    ) {
        for saved in corpses.iter().filter(|corpse| !corpse.orphaned) {
            let number = saved.was_number;
            let Some(drawn) = self.drawn_body(number) else {
                continue;
            };
            let stance_pools = self.body_pools(number).map(|pools| {
                if saved.crouching {
                    pools.crouch.clone()
                } else {
                    pools.stand.clone()
                }
            });
            let display = self.corpse_display_from_save(saved, Some(drawn), stance_pools);
            if let Some(body) = self.world.entities.payload_mut(number) {
                body.playing = display.playing;
            }
            self.objects.corpses.lay(number, display);
        }
    }

    /// Показ трупа из куска сейва и его фигуры этой сборки.
    fn corpse_display_from_save(
        &self,
        saved: &crate::logic::saves::SaveCorpse,
        drawn: Option<usize>,
        stance_pools: Option<StancePools>,
    ) -> CorpseDisplay {
        // Вариант смерти — из файла, если строка клипов его ещё держит.
        let death_clip = saved.death_clip.filter(|&clip| {
            stance_pools
                .as_ref()
                .is_some_and(|pools| clip < pools.death.len())
        });
        let playing = drawn.and(shoot_activity::anim_action(shoot_activity::ANIM_DEATH).map(
            |action| PlayingAction {
                action,
                since_clock: self.world.clock_seconds - CORPSE_SETTLED_SECONDS,
                clip: death_clip,
                hidden_brawl: false,
            },
        ));
        let figure = drawn.and_then(|drawn| self.world.prepared.characters.get(drawn));
        CorpseDisplay {
            drawn,
            position: saved.position,
            facing_degrees: saved.facing_degrees,
            stance_pools,
            playing,
            death_clip,
            held_kind: figure.and_then(|figure| figure.held_kind),
            body_kind: figure.map(|figure| figure.kind),
            orphaned: saved.orphaned,
            remains: Some(CorpseRemains {
                person: saved.person.clone(),
                section: saved.section,
                team: saved.team.clone(),
                label: saved.label.clone(),
                zone: saved.zone.clone(),
                record: saved.record,
                crouching: saved.crouching,
                held: saved.held.clone(),
                armor: saved.armor.clone(),
            }),
        }
    }

    /// Вернуть телам логику файла: вход на карту после сборки раздаёт очки хода, боевые стойки и
    /// выделение ([`Self::enter_level`]), а у сейва они свои. Из этой сборки остаётся только номер
    /// вида модели в руке (номера видов у каждой сборки свои).
    pub(in crate::level::scene) fn reapply_saved_placements(
        &mut self,
        saved: &[crate::logic::saves::SaveBody],
    ) {
        for body in saved {
            let Some(live) = self.world.entities.payload_mut(body.number) else {
                continue;
            };
            let drawn_prop_kind = live.placement.drawn_prop_kind;
            live.placement = body.placement.clone();
            live.placement.drawn_prop_kind = drawn_prop_kind;
        }
        // Стойка и предмет в руке теперь файловые: пересборка возьмёт их из реестра.
        self.world.invalidate_gpu_population();
    }
}
