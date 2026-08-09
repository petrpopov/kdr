//! M5.9 corpus gate: the LIVE stance axis (`GameScene::set_stance`, the original's `sub_545FC0`
//! with its `sub_527F40` pre-check) driven through real shipped maps and real
//! `Scripts/pol/unit_inv.txt` constants -- the crouch price, the per-hex reprice, the shrunken move
//! range, the `Sit` block's own clips and speed, the two mutually exclusive toggles, and the
//! `can_run` recomputation the crouch block forces.
//!
//! Mirrors `logic_movement.rs`/`logic_movepoints.rs`'s own style: `KDR_GAME_DIR`/`KDR_MAPS`
//! overrides, silent skip when the corpus is not mounted. CPU-only throughout --
//! `GameScene::load_from_bytes` never touches a GPU.

use kdgame::level::scene::{GameScene, PopulationPlacement};
use kdgame::logic::hex::SealedGrid;
use kdgame::logic::hold;
use kdgame::logic::movement::walking_speed;
use kdgame::logic::movepoints::{self, Gait, Stance, StanceRefusal};
use kdgame::logic::path::PassField;
use kdgame::logic::people::PeopleTables;
use kdgame::logic::spawn::Section;
use kdgame::logic::unit_inv::{self, UnitInv};
use kdgame::model::pose::{Clip, DEFAULT_ANISPEED};
use kdgame::model::skel::Skel;
use kdgame::model::skin_mesh::clip_logical_path;
use kdgame::model::species::{Action, Species, Stance as SpeciesStance, WeaponClass};
use kdgame::shell::Assets;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";
const DEFAULT_MAPS: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/kdr_maps/Maps";

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_GAME_DIR))
}

fn maps_dir() -> PathBuf {
    std::env::var_os("KDR_MAPS")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_MAPS))
}

fn corpus_available() -> bool {
    let base = game_dir();
    let maps = maps_dir();
    if base.is_dir() && maps.is_dir() {
        return true;
    }
    if std::env::var_os("KDR_GAME_DIR").is_some() {
        panic!(
            "KDR_GAME_DIR was set explicitly to {:?} but it does not look like a game install",
            base
        );
    }
    false
}

fn load(level: &str) -> Option<GameScene> {
    let bytes = std::fs::read(maps_dir().join(format!("{level}.mllev"))).ok()?;
    let assets = Rc::new(Assets::new(game_dir()));
    GameScene::load_from_bytes(assets, level, &bytes).ok()
}

fn shipped_unit_inv() -> UnitInv {
    unit_inv::load(&Assets::new(game_dir()))
        .expect("unit_inv.txt must parse")
        .inv
}

/// The first placed `Section::People` body this port resolved everything a crouch test needs for:
/// a movement snapshot, a measured standing walk speed, AND a non-empty `Sit`/`Walk` cell. Whole
/// shipped species leave the entire `Sit` block blank (`civilian.txt`), so "the first routable
/// body" is NOT automatically a crouchable-and-measurable one.
fn first_crouchable(scene: &GameScene) -> Option<(usize, usize)> {
    scene
        .population_placements()
        .iter()
        .enumerate()
        .find(|(_, placement)| {
            placement.section == Section::People
                && placement.movement.is_some()
                && placement.walk_speed.is_some()
                && placement.crouch_walk_speed.is_some()
                && placement.can_crouch()
        })
        .map(|(index, placement)| (index, placement.hex))
}

/// [`first_crouchable`], but the candidate with the most hexes actually REACHABLE from where it
/// stands rather than the lowest-indexed one -- for the tests that need a move range wide enough to
/// observe changing, not merely a body that can crouch.
///
/// The distinction only started to matter with `c8a016e`, which wired `Doors::seal_all`
/// (`sub_436100`'s tail) and so shut the shipped levels' doors for the first time. `h_house`'s first
/// crouchable body is `loris` on hex `2567`, inside a room whose single door is now closed: it
/// reaches 46 of the map's 4389 hexes, and BOTH its standing (26 hexes) and crouched (13 hexes)
/// budgets already cover that room whole, so the drawn border is identical in both stances and a
/// shrink test has nothing to measure. That is the level being read correctly, not the overlay being
/// broken -- so the test needs a roomier body, not a weaker assertion.
fn crouchable_with_room_to_move(scene: &GameScene) -> Option<(usize, usize)> {
    let sealed = scene.debug_sealed_grid()?;
    scene
        .population_placements()
        .iter()
        .enumerate()
        .filter(|(_, placement)| {
            placement.section == Section::People
                && placement.movement.is_some()
                && placement.walk_speed.is_some()
                && placement.crouch_walk_speed.is_some()
                && placement.can_crouch()
        })
        .map(|(index, placement)| {
            let field = PassField::compute(sealed, placement.hex, |_| None);
            let reachable = (0..sealed.hexes.len())
                .filter(|&hex| field.distance(hex).is_some())
                .count();
            (reachable, std::cmp::Reverse(index), placement.hex)
        })
        .max()
        .map(|(_, index, hex)| (index.0, hex))
}

/// The EXACT complement of [`first_crouchable`]: the first placed `Section::People` body this port
/// resolved a standing walk speed for but NO crouched one, i.e. a body whose own
/// `Sit`/`<weapon class>`/`Walk` cell is blank in the shipped data. `first_crouchable` skips these
/// by construction (it requires `crouch_walk_speed.is_some()`), so every crouch test above is blind
/// to them -- which is how "crouching freezes this body where it stands" survived M5.9's whole
/// corpus gate. Measured over all 32 shipped maps: 31 of the 718 routable bodies are in this set,
/// 25 `prostitute.txt` under `Freehands` and 6 `space.txt` under `Cannon`, on 11 maps.
fn first_without_a_crouch_walk_clip(scene: &GameScene) -> Option<(usize, usize)> {
    scene
        .population_placements()
        .iter()
        .enumerate()
        .find(|(_, placement)| {
            placement.section == Section::People
                && placement.movement.is_some()
                && placement.walk_speed.is_some()
                && placement.crouch_walk_speed.is_none()
                && placement.can_crouch()
        })
        .map(|(index, placement)| (index, placement.hex))
}

fn placement(scene: &GameScene, index: usize) -> &PopulationPlacement {
    &scene.population_placements()[index]
}

// ---------------------------------------------------------------------------------------------
// The per-hex price -- `sub_583730` re-run with the live stance
// ---------------------------------------------------------------------------------------------

/// Requirement 1: crouching reprices the body's hex to exactly
/// `mp_per_hex(dexterity, Crouch, gait, unit_inv)` -- `sub_583730`, whose crouch branch multiplies
/// by `hex_cost_crouch_factor` (`2.0`) FIRST. Asserted against the pure function on the SAME
/// shipped constants, so this pins the wiring (does the live setter reprice at all, and with the
/// live stance) rather than re-deriving the arithmetic, which `movepoints`' own unit tests already
/// pin against the task brief's worked numbers.
#[test]
fn crouching_reprices_the_hex_exactly_as_mp_per_hex_says() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let level = "h_house";
    let Some(mut scene) = load(level) else {
        eprintln!("skip: {level} failed to load");
        return;
    };
    let Some((index, _)) = first_crouchable(&scene) else {
        eprintln!("skip: {level} has no crouchable body");
        return;
    };
    let inv = shipped_unit_inv();
    let dexterity = placement(&scene, index)
        .movement
        .as_ref()
        .unwrap()
        .dexterity;
    let standing_price = placement(&scene, index)
        .movement
        .as_ref()
        .unwrap()
        .mp_per_hex;
    assert_eq!(
        standing_price,
        movepoints::mp_per_hex(dexterity, Stance::SimpleStand, Gait::Walk, &inv),
        "a freshly loaded body is priced standing and walking"
    );

    let change = scene.set_stance(index, Stance::Crouch).expect("in range");
    assert!(change.changed);
    let crouched = placement(&scene, index)
        .movement
        .as_ref()
        .unwrap()
        .mp_per_hex;
    assert_eq!(
        crouched,
        movepoints::mp_per_hex(dexterity, Stance::Crouch, Gait::Walk, &inv),
        "crouching must reprice the hex through sub_583730's own formula"
    );
    assert!(
        crouched > standing_price,
        "on the shipped hex_cost_crouch_factor = {} a crouch must cost MORE per hex, not less \
         ({standing_price} -> {crouched})",
        inv.hex_cost_crouch_factor
    );
    eprintln!(
        "{level}: body #{index} (dexterity {dexterity}) mp_per_hex standing {standing_price} -> \
         crouched {crouched}"
    );

    // And back up again, to the number it started on -- the reprice is not one-way.
    scene.set_stance(index, Stance::SimpleStand);
    assert_eq!(
        placement(&scene, index)
            .movement
            .as_ref()
            .unwrap()
            .mp_per_hex,
        standing_price
    );
}

// ---------------------------------------------------------------------------------------------
// The price of the change itself -- `mps_for_pose_change`, billed through `spend_mp`
// ---------------------------------------------------------------------------------------------

/// Requirement 2: a real standing<->crouching flip takes exactly `mps_for_pose_change` (`7`) off
/// the LIVE balance, through the one deduction seam (`spend_mp`/`sub_518DF0`); asking for the
/// stance the body is already in takes nothing and is not a change at all.
#[test]
fn a_real_flip_costs_seven_mp_and_a_repeat_request_costs_nothing() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let level = "h_house";
    let Some(mut scene) = load(level) else {
        eprintln!("skip: {level} failed to load");
        return;
    };
    let Some((index, _)) = first_crouchable(&scene) else {
        eprintln!("skip: {level} has no crouchable body");
        return;
    };
    let expected_cost = shipped_unit_inv().mps_for_pose_change;
    // `sub_518DF0` deducts nothing at all out of combat, so MP accounting has to be ON for the
    // billing to be observable -- the same gate a walked hex goes through.
    scene.debug_pin_combat_mode(Some(true));

    let before = placement(&scene, index)
        .current_mp
        .expect("a person has MP");
    let sit = scene.set_stance(index, Stance::Crouch).expect("in range");
    assert!(sit.changed);
    assert_eq!(sit.cost, expected_cost);
    assert_eq!(sit.refused, None);
    let after_sit = placement(&scene, index).current_mp.unwrap();
    assert_eq!(
        before - after_sit,
        expected_cost,
        "crouching must bill exactly mps_for_pose_change"
    );

    // The SAME request again: already crouching, so nothing happens and nothing is billed.
    let again = scene.set_stance(index, Stance::Crouch).expect("in range");
    assert!(!again.changed);
    assert_eq!(again.cost, 0);
    assert_eq!(again.refused, None);
    assert_eq!(placement(&scene, index).current_mp.unwrap(), after_sit);

    // Standing back up is a real flip too, and costs the same 7.
    let stand = scene
        .set_stance(index, Stance::SimpleStand)
        .expect("in range");
    assert!(stand.changed);
    assert_eq!(stand.cost, expected_cost);
    assert_eq!(
        placement(&scene, index).current_mp.unwrap(),
        after_sit - expected_cost
    );
    eprintln!(
        "{level}: body #{index} MP {before} -> {after_sit} -> {}",
        after_sit - expected_cost
    );
}

/// Requirement 3: `sub_527F40` -- a body that cannot afford `mps_for_pose_change` does not change
/// stance AT ALL (the field keeps its old value, unlike `set_gait`'s refuse-by-substitution), and
/// the refusal carries reason code `3`.
#[test]
fn a_body_that_cannot_afford_the_pose_change_stays_standing() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let level = "h_house";
    let Some(mut scene) = load(level) else {
        eprintln!("skip: {level} failed to load");
        return;
    };
    let Some((index, _)) = first_crouchable(&scene) else {
        eprintln!("skip: {level} has no crouchable body");
        return;
    };
    let cost = shipped_unit_inv().mps_for_pose_change;
    scene.debug_pin_combat_mode(Some(true));
    let priced_standing = placement(&scene, index)
        .movement
        .as_ref()
        .unwrap()
        .mp_per_hex;

    scene.debug_set_current_mp(index, cost - 1);
    let refused = scene.set_stance(index, Stance::Crouch).expect("in range");
    assert_eq!(refused.refused, Some(StanceRefusal::NotEnoughMovePoints));
    assert_eq!(
        refused.refused.and_then(StanceRefusal::reason_code),
        Some(StanceRefusal::REASON_NOT_ENOUGH_MP)
    );
    assert!(!refused.changed);
    assert_eq!(refused.cost, 0);
    assert_eq!(
        placement(&scene, index).stance,
        Stance::SimpleStand,
        "a refused change must leave the stance alone"
    );
    assert_eq!(
        placement(&scene, index).current_mp.unwrap(),
        cost - 1,
        "a refused change must not spend anything"
    );
    assert_eq!(
        placement(&scene, index)
            .movement
            .as_ref()
            .unwrap()
            .mp_per_hex,
        priced_standing,
        "a refused change must not reprice the hex either"
    );

    // Exactly `mps_for_pose_change` is enough: the gate tests `>=`, not `>`.
    scene.debug_set_current_mp(index, cost);
    let allowed = scene.set_stance(index, Stance::Crouch).expect("in range");
    assert!(
        allowed.changed,
        "{cost} MP must buy a {cost}-MP pose change"
    );
    assert_eq!(placement(&scene, index).current_mp.unwrap(), 0);
}

/// Requirement 4: `sub_514AF0` (`canCrouch`) -- a body wearing a `suit = scuba` armour cannot
/// crouch at all, on real shipped data. Driven over the two maps that actually place one
/// (`spacemarine` on `crossroad`/`energy`, `armor_5` = `armor (mars_dril_m2)`), so this is a
/// corpus fact and not a synthetic one.
#[test]
fn a_scuba_suited_body_cannot_crouch_on_the_maps_that_ship_one() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let mut suited = 0usize;
    for level in ["crossroad", "energy"] {
        let Some(mut scene) = load(level) else {
            eprintln!("skip: {level} failed to load");
            continue;
        };
        let indices: Vec<usize> = scene
            .population_placements()
            .iter()
            .enumerate()
            .filter(|(_, placement)| placement.section == Section::People && placement.wears_scuba)
            .map(|(index, _)| index)
            .collect();
        for index in indices {
            suited += 1;
            let sys_name = placement(&scene, index).sys_name.clone();
            assert!(
                !placement(&scene, index).can_crouch(),
                "{level}: {sys_name:?} wears scuba, so canCrouch must be false"
            );
            let refused = scene.set_stance(index, Stance::Crouch).expect("in range");
            assert_eq!(
                refused.refused,
                Some(StanceRefusal::SuitForbidsCrouching),
                "{level}: {sys_name:?} must be refused the crouch by the suit, not by MP"
            );
            assert_eq!(placement(&scene, index).stance, Stance::SimpleStand);
        }
    }
    assert!(
        suited > 0,
        "the shipped corpus must still place at least one scuba-suited body on crossroad/energy \
         -- if it does not, this test is asserting nothing and the scuba term is unmeasured"
    );
    eprintln!("crossroad+energy: {suited} scuba-suited bodies, all refused the crouch");
}

// ---------------------------------------------------------------------------------------------
// The clips and the speed -- `sub_449800`'s matrix row
// ---------------------------------------------------------------------------------------------

/// Requirement 5: a crouched body walks on its OWN `Sit` block -- the clip pools handed to the
/// renderer are the `Sit` ones (checked by measuring the queued `walk` pool's root motion against
/// the body's own `crouch_walk_speed`), and the speed `start_move_to_cursor` hands `MovingBody` is
/// that number rather than the standing one.
#[test]
fn a_crouched_body_walks_on_the_sit_blocks_own_clips_and_speed() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let level = "h_house";
    let Some(mut scene) = load(level) else {
        eprintln!("skip: {level} failed to load");
        return;
    };
    let Some((index, _)) = first_crouchable(&scene) else {
        eprintln!("skip: {level} has no crouchable body");
        return;
    };
    let stand_speed = placement(&scene, index).walk_speed.unwrap();
    let crouch_speed = placement(&scene, index).crouch_walk_speed.unwrap();
    assert_eq!(
        placement(&scene, index).move_speed(),
        Some(stand_speed),
        "a standing, walking body moves at its standing walk clip's speed"
    );

    assert!(scene.set_stance(index, Stance::Crouch).unwrap().changed);
    assert_eq!(
        placement(&scene, index).move_speed(),
        Some(crouch_speed),
        "a crouched, walking body moves at its Sit/Walk clip's speed"
    );

    // `sub_449800`: the renderer is handed the OTHER stance block's five pools.
    let queued = scene.debug_pending_stance_pools();
    assert_eq!(queued.len(), 1, "exactly one stance swap must be queued");
    assert_eq!(queued[0].0, index);
    let queued_walk = queued[0]
        .1
        .walk
        .first()
        .expect("this body's Sit/Walk cell resolved a clip -- first_crouchable required it");
    let queued_speed = walking_speed(queued_walk, DEFAULT_ANISPEED);
    assert!(
        (queued_speed - crouch_speed).abs() <= f32::EPSILON * 8.0,
        "the pools queued for the renderer must be the CROUCH block's own ({crouch_speed} u/s), \
         not the standing one's ({stand_speed} u/s) -- measured {queued_speed}"
    );

    // ...and an INDEPENDENT anchor for what "the crouch block" means: the `Sit`/`class`/`Walk`
    // cell of this body's own `species/*.txt`, read straight off the shipped file. Without this the
    // assertion above only says `crouch_walk_speed` agrees with the pools it was measured from --
    // both would move together if the loader read the wrong stance block (verified by mutation:
    // pointing the crouch resolver at `Stance::SimpleStand` leaves that assertion passing).
    let assets = Assets::new(game_dir());
    let people = PeopleTables::load(&assets).expect("people.txt must parse");
    let person = people
        .people
        .get(&placement(&scene, index).sys_name)
        .expect("a placed body's person row exists");
    let species_bytes = assets
        .asset_bytes(&person.animations)
        .expect("this body's species file is shipped");
    let species =
        Species::parse(&person.animations, &species_bytes).expect("its species file parses");
    let class = placement(&scene, index)
        .weapon_class
        .expect("a drawn body resolved a weapon class");
    let sit_walk = species
        .clips(SpeciesStance::Sit, class, Action::Walk)
        .first()
        .expect("first_crouchable required a resolvable Sit/Walk clip")
        .clone();
    let logical = clip_logical_path(&sit_walk);
    let clip_bytes = assets.asset_bytes(&logical).expect("that clip is shipped");
    let clip = Clip::from_skel(Skel::parse(&logical, &clip_bytes).expect("it parses"));
    let from_data = walking_speed(&clip, DEFAULT_ANISPEED);
    assert!(
        (from_data - crouch_speed).abs() <= f32::EPSILON * 8.0,
        "crouch_walk_speed must be the shipped Sit/{class:?}/Walk clip {sit_walk:?}'s own root \
         motion ({from_data} u/s), measured {crouch_speed}"
    );
    assert_ne!(
        sit_walk,
        species
            .clips(SpeciesStance::SimpleStand, class, Action::Walk)
            .first()
            .expect("and a standing one")
            .clone(),
        "this body's two Walk cells must name DIFFERENT clips, or neither assertion above can tell \
         the two stance blocks apart -- pick another map/body if the data changes"
    );
    eprintln!(
        "{level}: body #{index} ({:?}) walk speed standing {stand_speed:.3} u/s, crouched \
         {crouch_speed:.3} u/s",
        placement(&scene, index).sys_name
    );
}

/// The observable half of requirement 5: the same body over the same route, standing and then
/// crouched, really is driven at two different speeds -- i.e. `start_move_to_cursor` read
/// `move_speed()` and not `walk_speed`. MP accounting is pinned OFF so both runs walk the whole
/// route and the only difference left is the speed.
#[test]
fn the_same_route_takes_a_different_number_of_ticks_crouched() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let level = "h_house";
    let tick = Duration::from_secs_f32(1.0 / 30.0);
    let mut measured: Vec<(Stance, usize, f32)> = Vec::new();
    for stance in [Stance::SimpleStand, Stance::Crouch] {
        let Some(mut scene) = load(level) else {
            eprintln!("skip: {level} failed to load");
            return;
        };
        let Some((index, start_hex)) = first_crouchable(&scene) else {
            eprintln!("skip: {level} has no crouchable body");
            return;
        };
        // `debug_sealed_grid`, never `SealedGrid::seal(debug_grid())`: only the former carries the
        // post-load door pass this scene actually routes on (`GameScene::debug_sealed_grid`'s doc,
        // and `logic_movement.rs`'s
        // `the_target_a_test_picks_must_come_from_the_scenes_own_grid_not_a_re_seal`).
        let sealed = scene
            .debug_sealed_grid()
            .expect("h_house has a grid")
            .clone();
        let field = PassField::compute(&sealed, start_hex, |_| None);
        let Some(target_hex) = (0..sealed.hexes.len())
            .filter_map(|hex| field.distance(hex).map(|distance| (distance, hex)))
            .max_by_key(|&(distance, hex)| (distance, hex))
            .map(|(_, hex)| hex)
        else {
            eprintln!("skip: {level} body #{index} reaches nothing");
            return;
        };
        scene.debug_pin_combat_mode(Some(false));
        scene.set_possess_any(true);
        assert!(scene.debug_select_by_hex(start_hex));
        if stance.is_crouching() {
            assert!(scene.set_stance(index, stance).unwrap().changed);
        }
        let speed = placement(&scene, index).move_speed().expect("measurable");
        scene.debug_set_cursor_hex(Some(target_hex));
        scene.debug_start_move();
        assert!(
            scene.is_moving(),
            "{level}: {stance:?} body must start moving"
        );
        let mut ticks = 0usize;
        while scene.is_moving() && ticks < 100_000 {
            scene.debug_advance_movement(tick);
            ticks += 1;
        }
        assert!(!scene.is_moving());
        measured.push((stance, ticks, speed));
    }
    let (_, standing_ticks, standing_speed) = measured[0];
    let (_, crouched_ticks, crouched_speed) = measured[1];
    eprintln!(
        "{level}: the same route took {standing_ticks} ticks standing ({standing_speed:.3} u/s) \
         and {crouched_ticks} crouched ({crouched_speed:.3} u/s)"
    );
    assert_ne!(
        standing_speed, crouched_speed,
        "this body's Sit/Walk clip must differ in speed from its standing one, or this test \
         measures nothing -- pick another map/body if the data changes"
    );
    assert_ne!(
        standing_ticks, crouched_ticks,
        "two different speeds over one route must take two different tick counts"
    );
    // The direction follows the DATA (which clip is faster), not an invented crouch multiplier --
    // the original has none (`PopulationPlacement::move_speed`'s own doc).
    assert_eq!(
        standing_ticks > crouched_ticks,
        standing_speed < crouched_speed,
        "the slower clip must be the one that takes more ticks"
    );
}

/// The M5.9 review's second blocking finding: a body whose own `Sit`/`<class>`/`Walk` cell is blank
/// used to become IMMOBILE the moment it crouched -- `move_speed()` returned `None` and
/// `start_move_to_cursor` refuses to route a body it has no speed for. That is a tactical veto the
/// original does not have (movement while crouched is ungated, recon note `0x527930`) and it
/// contradicts this port's own stated rule that a blank `Sit` block is a RENDER fallback only.
/// `PopulationPlacement::move_speed` now falls back to the standing cell's measured speed.
///
/// Deliberately driven from `first_without_a_crouch_walk_clip`, the exact set every other test in
/// this file skips. `redhot` is used because it places 11 of the 31 such bodies in the corpus; the
/// test FAILS rather than skips if none is found, so a data/loader change that empties the set is
/// reported instead of silently disarming the assertion.
#[test]
fn a_crouched_body_with_no_sit_walk_clip_still_moves_at_its_standing_rate() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let level = "redhot";
    let Some(mut scene) = load(level) else {
        eprintln!("skip: {level} failed to load");
        return;
    };
    let (index, start_hex) = first_without_a_crouch_walk_clip(&scene).expect(
        "redhot must still place a body whose Sit/<class>/Walk cell is blank (25 prostitutes and \
         6 spacemarines are such bodies corpus-wide) -- without one this test asserts nothing",
    );
    let standing_speed = placement(&scene, index).walk_speed.expect("measured");
    assert!(
        placement(&scene, index).crouch_walk_speed.is_none(),
        "the whole point of this body is that its own Sit/Walk cell resolved no clip"
    );

    // The scene's OWN grid -- see the sibling test above for why a re-seal is a different grid.
    let sealed = scene
        .debug_sealed_grid()
        .expect("redhot has a grid")
        .clone();
    let field = PassField::compute(&sealed, start_hex, |_| None);
    let Some(target_hex) = (0..sealed.hexes.len())
        .filter_map(|hex| field.distance(hex).map(|distance| (distance, hex)))
        .filter(|&(distance, _)| distance > 0)
        .min_by_key(|&(distance, hex)| (distance, hex))
        .map(|(_, hex)| hex)
    else {
        panic!("{level}: body #{index} reaches no hex at all");
    };

    scene.debug_pin_combat_mode(Some(false));
    scene.set_possess_any(true);
    assert!(scene.debug_select_by_hex(start_hex));
    let sit = scene.set_stance(index, Stance::Crouch).expect("in range");
    assert!(
        sit.changed,
        "this body must actually crouch -- the blank clip cell is not a tactical veto"
    );
    assert_eq!(
        placement(&scene, index).move_speed(),
        Some(standing_speed),
        "a crouched body with no Sit/Walk clip keeps its STANDING measured speed, because the \
         standing block's clips are what the renderer falls back to"
    );

    scene.debug_set_cursor_hex(Some(target_hex));
    scene.debug_start_move();
    assert!(
        scene.is_moving(),
        "{level}: body #{index} ({:?}) must still be routable while crouched",
        placement(&scene, index).sys_name
    );
    let tick = Duration::from_secs_f32(1.0 / 30.0);
    let mut ticks = 0usize;
    while scene.is_moving() && ticks < 100_000 {
        scene.debug_advance_movement(tick);
        ticks += 1;
    }
    assert!(!scene.is_moving());
    assert_eq!(
        placement(&scene, index).hex,
        target_hex,
        "and it must actually arrive"
    );
    eprintln!(
        "{level}: crouched body #{index} ({:?}) with a blank Sit/Walk cell walked hex {start_hex} \
         -> {target_hex} in {ticks} ticks at its standing {standing_speed:.3} u/s",
        placement(&scene, index).sys_name
    );
}

// ---------------------------------------------------------------------------------------------
// The two mutually exclusive toggles -- `Switch2Run` / `Switch2Sit` / `Switch2Stand`
// ---------------------------------------------------------------------------------------------

/// Requirement 6: `Switch2Sit` (`sub_573240`) forces a WALK and `Switch2Run` (`sub_5731D0`) forces
/// STANDING -- which is exactly why crouch+run is unreachable from the original's UI, and is
/// unreachable here.
#[test]
fn sitting_forces_a_walk_and_running_forces_standing() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let level = "h_house";
    let Some(mut scene) = load(level) else {
        eprintln!("skip: {level} failed to load");
        return;
    };
    let Some((index, _)) = first_crouchable(&scene) else {
        eprintln!("skip: {level} has no crouchable body");
        return;
    };
    if !placement(&scene, index).can_run {
        eprintln!("skip: {level}'s first crouchable body may not run standing");
        return;
    }
    // Plenty of MP for several flips, so nothing below is refused for price.
    scene.debug_pin_combat_mode(Some(false));

    scene.switch_to_run(index);
    assert_eq!(placement(&scene, index).gait, Gait::Run);
    assert_eq!(placement(&scene, index).stance, Stance::SimpleStand);

    // Sitting down out of a run: the gait must come back to Walk.
    scene.switch_to_sit(index);
    assert_eq!(placement(&scene, index).stance, Stance::Crouch);
    assert_eq!(
        placement(&scene, index).gait,
        Gait::Walk,
        "Switch2Sit writes gait = 2 as well as stance = 1"
    );

    // Running out of a crouch: the stance must come back to standing.
    scene.switch_to_run(index);
    assert_eq!(
        placement(&scene, index).stance,
        Stance::SimpleStand,
        "Switch2Run writes stance = 2 as well as gait = 1"
    );
    assert_eq!(placement(&scene, index).gait, Gait::Run);

    // And `Switch2Stand` is the "neither button pressed" state.
    scene.switch_to_stand(index);
    assert_eq!(placement(&scene, index).stance, Stance::SimpleStand);
    assert_eq!(placement(&scene, index).gait, Gait::Walk);
}

/// The M5.9 review's blocking finding: the `sub_527F40` gate the three button handlers run sits in
/// FRONT of both field writes (`je ret` jumps over `sub_545F70` AND `sub_545FC0` -- disassembled,
/// recon note `0x573240`), so a body that cannot afford `mps_for_pose_change` has NOTHING applied
/// to it. The port used to apply the gait half of a refused click, which walked a running body that
/// was refused the crouch and put a crouched body into the crouch+run combination this port's own
/// docs call unreachable.
#[test]
fn a_gated_posture_button_writes_neither_field() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let level = "h_house";
    let Some(mut scene) = load(level) else {
        eprintln!("skip: {level} failed to load");
        return;
    };
    let Some((index, _)) = first_crouchable(&scene) else {
        eprintln!("skip: {level} has no crouchable body");
        return;
    };
    if !placement(&scene, index).can_run {
        eprintln!("skip: {level}'s first crouchable body may not run standing");
        return;
    }
    let cost = shipped_unit_inv().mps_for_pose_change;
    scene.debug_pin_combat_mode(Some(true));

    // ---- a RUNNING body, too poor, presses "sit": stance AND gait must both survive.
    scene.switch_to_run(index);
    assert_eq!(placement(&scene, index).gait, Gait::Run);
    assert_eq!(placement(&scene, index).stance, Stance::SimpleStand);
    let priced = placement(&scene, index)
        .movement
        .as_ref()
        .unwrap()
        .mp_per_hex;
    scene.debug_set_current_mp(index, cost - 1);
    let (stance, gait) = scene.switch_to_sit(index);
    assert_eq!(
        stance.expect("in range").refused,
        Some(StanceRefusal::NotEnoughMovePoints)
    );
    assert!(!gait.expect("in range").changed);
    assert_eq!(
        placement(&scene, index).stance,
        Stance::SimpleStand,
        "a gated Switch2Sit must not write the stance"
    );
    assert_eq!(
        placement(&scene, index).gait,
        Gait::Run,
        "a gated Switch2Sit must not write the GAIT either -- `je ret` jumps over both writes"
    );
    assert_eq!(
        placement(&scene, index).current_mp.unwrap(),
        cost - 1,
        "a gated click spends nothing"
    );
    assert_eq!(
        placement(&scene, index)
            .movement
            .as_ref()
            .unwrap()
            .mp_per_hex,
        priced,
        "a gated click reprices nothing"
    );

    // ---- a CROUCHING body, too poor, presses "run": same, in the other direction.
    scene.debug_set_current_mp(index, cost);
    scene.switch_to_sit(index);
    assert_eq!(placement(&scene, index).stance, Stance::Crouch);
    assert_eq!(placement(&scene, index).gait, Gait::Walk);
    scene.debug_set_current_mp(index, cost - 1);
    let (stance, gait) = scene.switch_to_run(index);
    assert_eq!(
        stance.expect("in range").refused,
        Some(StanceRefusal::NotEnoughMovePoints)
    );
    assert!(!gait.expect("in range").changed);
    assert_eq!(
        placement(&scene, index).stance,
        Stance::Crouch,
        "a gated Switch2Run must not stand the body up"
    );
    assert_eq!(
        placement(&scene, index).gait,
        Gait::Walk,
        "a gated Switch2Run must not write the gait -- crouch+run is unreachable, gate or no gate"
    );

    // ---- `Switch2Stand` is gated the same way, out of a crouch.
    let (stance, gait) = scene.switch_to_stand(index);
    assert_eq!(
        stance.expect("in range").refused,
        Some(StanceRefusal::NotEnoughMovePoints)
    );
    assert!(!gait.expect("in range").changed);
    assert_eq!(placement(&scene, index).stance, Stance::Crouch);

    // ---- and the `jne skip_gate` half: an ALREADY standing body is not gated at all, because the
    // button flips nothing it has to pay for. `Switch2Run` at ZERO MP still writes the gait.
    scene.debug_set_current_mp(index, cost);
    scene.switch_to_stand(index);
    assert_eq!(placement(&scene, index).stance, Stance::SimpleStand);
    scene.debug_set_current_mp(index, 0);
    let (stance, gait) = scene.switch_to_run(index);
    assert_eq!(
        stance.expect("in range").refused,
        None,
        "a standing body's Switch2Run never reaches sub_527F40 -- `jne skip_gate`"
    );
    assert!(gait.expect("in range").changed);
    assert_eq!(placement(&scene, index).gait, Gait::Run);
    assert_eq!(placement(&scene, index).current_mp.unwrap(), 0);

    // ---- the `je ret` half: "sit" on an already crouching body returns before `sub_545F70`, so it
    // writes NOTHING, not even the gait -- unlike the other two handlers, whose head test is
    // `jne skip_gate`. **Mutation-tested and NOT killed, deliberately reported as such:** through
    // the three buttons alone, a crouching body is always already walking, so falling through to
    // the writes produces the identical state. The distinction is only observable through the
    // `GameScene::set_stance`/`set_gait` seams, which can assemble crouch+run; it is reproduced
    // because the disassembly says so, not because anything reachable depends on it.
    scene.debug_set_current_mp(index, 100);
    scene.switch_to_sit(index);
    assert_eq!(placement(&scene, index).stance, Stance::Crouch);
    let before = placement(&scene, index).current_mp.unwrap();
    let (stance, gait) = scene.switch_to_sit(index);
    assert!(!stance.expect("in range").changed);
    assert!(!gait.expect("in range").changed);
    assert_eq!(placement(&scene, index).stance, Stance::Crouch);
    assert_eq!(placement(&scene, index).gait, Gait::Walk);
    assert_eq!(placement(&scene, index).current_mp.unwrap(), before);
}

/// The same exclusion through the two keys' own toggles, which is what a player actually drives:
/// `KeyC` -> `toggle_selected_stance`, `KeyB` -> `toggle_selected_gait`.
#[test]
fn the_two_key_toggles_are_mutually_exclusive_the_way_the_buttons_are() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let level = "h_house";
    let Some(mut scene) = load(level) else {
        eprintln!("skip: {level} failed to load");
        return;
    };
    let Some((index, start_hex)) = first_crouchable(&scene) else {
        eprintln!("skip: {level} has no crouchable body");
        return;
    };
    if !placement(&scene, index).can_run {
        eprintln!("skip: {level}'s first crouchable body may not run standing");
        return;
    }
    scene.debug_pin_combat_mode(Some(false));
    scene.set_possess_any(true);
    assert!(scene.debug_select_by_hex(start_hex));

    scene.toggle_selected_stance().expect("a body is selected");
    assert_eq!(placement(&scene, index).stance, Stance::Crouch);
    assert_eq!(placement(&scene, index).gait, Gait::Walk);

    scene.toggle_selected_gait().expect("a body is selected");
    assert_eq!(
        placement(&scene, index).stance,
        Stance::SimpleStand,
        "pressing the run toggle must stand the body up"
    );
    assert_eq!(placement(&scene, index).gait, Gait::Run);

    scene.toggle_selected_stance().expect("a body is selected");
    assert_eq!(placement(&scene, index).stance, Stance::Crouch);
    assert_eq!(
        placement(&scene, index).gait,
        Gait::Walk,
        "pressing the sit toggle must walk the body"
    );
}

// ---------------------------------------------------------------------------------------------
// `can_run` is per stance, not per body
// ---------------------------------------------------------------------------------------------

/// Requirement 7, at the DATA level: `mortimer.txt` fills its `Sit`/`Run` cell under `Grenade` and
/// nowhere else, while its `Simple Stand`/`Run` row is filled under `Grenade` and nowhere else
/// either -- so a Mortimer's ability to run genuinely depends on which stance block is being read,
/// which is precisely why `can_run` cannot be a load-time property of the BODY.
#[test]
fn mortimer_can_only_run_crouched_with_a_grenade() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let assets = Assets::new(game_dir());
    let path = "Scripts/species/mortimer.txt";
    let bytes = assets
        .asset_bytes(path)
        .expect("mortimer.txt is shipped (datavz overlay)");
    let species = Species::parse(path, &bytes).expect("mortimer.txt parses");

    let mut crouched_with_run: Vec<WeaponClass> = Vec::new();
    for &class in &WeaponClass::ALL {
        if !species
            .clips(SpeciesStance::Sit, class, Action::Run)
            .is_empty()
        {
            crouched_with_run.push(class);
        }
    }
    assert_eq!(
        crouched_with_run,
        vec![WeaponClass::Grenade],
        "mortimer's Sit/Run row must be filled under Grenade and nothing else"
    );

    // The predicate itself, over both stances of the one column that differs -- with no scuba and
    // a class `sub_514A70` does not veto, `can_run` is the clip-count term alone.
    for &class in &WeaponClass::ALL {
        let standing = species
            .clips(SpeciesStance::SimpleStand, class, Action::Run)
            .len();
        let crouched = species.clips(SpeciesStance::Sit, class, Action::Run).len();
        assert_eq!(
            movepoints::can_run(false, class, crouched),
            class == WeaponClass::Grenade,
            "mortimer crouched may run only with a grenade ({class:?}: {crouched} clips)"
        );
        eprintln!("mortimer {class:?}: standing Run {standing} clips, crouched Run {crouched}");
    }
}

/// Requirement 7, live: `GameScene::set_stance` recomputes `PopulationPlacement::can_run` from the
/// stance the body just moved to. Driven over every shipped map until a body whose two stance
/// blocks actually DISAGREE is found -- and the count of such bodies is reported, so "no body
/// disagrees" is a visible measurement rather than a silently-passing test.
#[test]
fn can_run_is_recomputed_from_the_stance_the_body_moves_to() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let mut checked = 0usize;
    let mut disagreeing = 0usize;
    let mut levels: Vec<String> = std::fs::read_dir(maps_dir())
        .expect("maps dir readable")
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| {
            let path = entry.path();
            (path.extension()?.to_str()? == "mllev")
                .then(|| path.file_stem()?.to_str().map(str::to_owned))?
        })
        .collect();
    levels.sort();
    for level in &levels {
        let Some(mut scene) = load(level) else {
            continue;
        };
        scene.debug_pin_combat_mode(Some(false));
        let candidates: Vec<usize> = scene
            .population_placements()
            .iter()
            .enumerate()
            .filter(|(_, placement)| {
                placement.section == Section::People
                    && placement.movement.is_some()
                    && placement.can_crouch()
                    // The FULL predicate, both ways round -- not just "the clip counts differ".
                    // `police_dept`'s `bik14` resolves [1, 0] Run clips and still cannot run in
                    // EITHER stance, because `sub_514A70`'s class term (an autocannon) refuses it
                    // first; a candidate filter that only compared clip counts picked it up and
                    // then asserted a verdict flip that never happens.
                    && movepoints::can_run(
                        placement.wears_scuba,
                        placement.weapon_class.unwrap_or(hold::EMPTY_HANDS_CLASS),
                        placement.run_clips_by_stance[0],
                    ) != movepoints::can_run(
                        placement.wears_scuba,
                        placement.weapon_class.unwrap_or(hold::EMPTY_HANDS_CLASS),
                        placement.run_clips_by_stance[1],
                    )
            })
            .map(|(index, _)| index)
            .collect();
        for index in candidates {
            let standing_verdict = placement(&scene, index).can_run;
            let counts = placement(&scene, index).run_clips_by_stance;
            let sys_name = placement(&scene, index).sys_name.clone();
            // This test is about the `can_run` recomputation, not about `sub_527F40`'s price gate
            // -- and the corpus really does place bodies whose whole turn is worth less than
            // `mps_for_pose_change` (weak or overloaded ones), which would otherwise be refused
            // the flip here. Hand them enough to pay.
            scene.debug_set_current_mp(index, 1_000);
            assert!(scene.set_stance(index, Stance::Crouch).unwrap().changed);
            let crouched_verdict = placement(&scene, index).can_run;
            assert_ne!(
                standing_verdict, crouched_verdict,
                "{level}: {sys_name:?} resolves {counts:?} Run clips [standing, crouched] -- the \
                 can_run verdict must follow the stance"
            );
            if !crouched_verdict {
                assert_eq!(
                    placement(&scene, index).gait,
                    Gait::Walk,
                    "{level}: {sys_name:?} lost its Run clip by crouching, so sub_545F70's veto \
                     must have walked it"
                );
            }
            // Back up: the verdict must come back too.
            scene.debug_set_current_mp(index, 1_000);
            assert!(
                scene
                    .set_stance(index, Stance::SimpleStand)
                    .unwrap()
                    .changed
            );
            assert_eq!(placement(&scene, index).can_run, standing_verdict);
            disagreeing += 1;
        }
        checked += scene
            .population_placements()
            .iter()
            .filter(|placement| placement.section == Section::People)
            .count();
    }
    eprintln!(
        "{disagreeing} of {checked} placed people have a stance-dependent can_run verdict \
         (measured over {} shipped maps)",
        levels.len()
    );
}

// ---------------------------------------------------------------------------------------------
// The move range -- the `0x15` event's own consumer
// ---------------------------------------------------------------------------------------------

/// Requirement 8: the highlighted move range SHRINKS the moment a body crouches -- both the budget
/// in hexes and the drawn `front` border layer, which is the thing a player actually sees. The
/// border half is what pins `GameScene::set_stance`'s cache drop: `grid_overlay_layers`'s
/// `AnchoredOverlay` is keyed on the anchor HEX alone and is deliberately not keyed on the budget,
/// so without an explicit invalidation the border would keep its standing width until the body
/// moved.
#[test]
fn crouching_shrinks_the_highlighted_move_range() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let level = "h_house";
    let Some(mut scene) = load(level) else {
        eprintln!("skip: {level} failed to load");
        return;
    };
    // Not `first_crouchable`: that one is boxed into a 46-hex room by the level's own shut doors,
    // and a range that already covers the whole room cannot be seen to shrink -- see
    // `crouchable_with_room_to_move`.
    let Some((index, start_hex)) = crouchable_with_room_to_move(&scene) else {
        eprintln!("skip: {level} has no crouchable body");
        return;
    };
    // MP accounting ON: out of combat the original's own overlay short-circuits to an UNBOUNDED
    // range (`sub_530530`'s `sub_5C3800() || ...`), so there is no width to shrink at all until a
    // body is in combat.
    scene.debug_pin_combat_mode(Some(true));
    scene.set_possess_any(true);
    assert!(scene.debug_select_by_hex(start_hex));

    let standing_budget = scene.debug_move_budget_hexes();
    let standing_border = scene.grid_overlay_layers().front.len();
    assert!(
        standing_budget > 0 && standing_border > 0,
        "{level}: body #{index} must have a real move range to shrink ({standing_budget} hexes, \
         {standing_border} border hexes)"
    );

    assert!(scene.set_stance(index, Stance::Crouch).unwrap().changed);
    let crouched_budget = scene.debug_move_budget_hexes();
    let crouched_border = scene.grid_overlay_layers().front.len();
    eprintln!(
        "{level}: body #{index} move range {standing_budget} -> {crouched_budget} hexes, border \
         {standing_border} -> {crouched_border} hexes"
    );
    assert!(
        crouched_budget < standing_budget,
        "crouching doubles the per-hex price, so the budget in hexes must shrink"
    );
    assert!(
        crouched_border < standing_border,
        "the DRAWN border must shrink too, not just the number -- if this fails while the budget \
         assert passes, GameScene::set_stance stopped dropping the anchored-overlay cache"
    );
}

// ---------------------------------------------------------------------------------------------
// The M5.8 review's own corpus-gate correction
// ---------------------------------------------------------------------------------------------

/// M5.9 review fix: the M5.8 corpus gate counted `can_run`'s third term as
/// `species.clips(...).len()` -- the number of clip NAMES a cell spells -- while the live loader
/// counts `IdlePools::run.len()`, the number of names whose `.SKEL` actually opened
/// (`resolve_clip_pool` drops the rest, diagnosed). This test re-runs the verdict over the whole
/// corpus through the LIVE path (`GameScene::load_from_bytes` -> `PopulationPlacement::can_run`)
/// and reports the counts per refusal reason, so the number the gate pins is the number the game
/// actually uses.
#[test]
fn can_run_over_the_corpus_counts_resolved_clips_not_spelled_names() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let assets = Assets::new(game_dir());
    let people = PeopleTables::load(&assets).expect("people.txt must parse");
    let mut levels: Vec<String> = std::fs::read_dir(maps_dir())
        .expect("maps dir readable")
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| {
            let path = entry.path();
            (path.extension()?.to_str()? == "mllev")
                .then(|| path.file_stem()?.to_str().map(str::to_owned))?
        })
        .collect();
    levels.sort();

    let (mut total, mut may_run) = (0usize, 0usize);
    let (mut scuba, mut heavy, mut no_clip) = (0usize, 0usize, 0usize);
    // How often the two counting rules would disagree: a cell that SPELLS a name whose `.SKEL`
    // never resolved. This is the whole point of the fix, so it is reported as a number.
    let mut name_but_no_clip = 0usize;
    let mut species_cache: std::collections::BTreeMap<String, Option<Species>> =
        std::collections::BTreeMap::new();

    for level in &levels {
        let Some(scene) = load(level) else { continue };
        for placement in scene.population_placements() {
            if placement.section != Section::People {
                continue;
            }
            let Some(person) = people.people.get(&placement.sys_name) else {
                continue;
            };
            total += 1;
            if placement.can_run {
                may_run += 1;
            } else if placement.wears_scuba {
                scuba += 1;
            } else if matches!(
                placement.weapon_class,
                Some(WeaponClass::Autocannon | WeaponClass::Rocket)
            ) {
                heavy += 1;
            } else {
                no_clip += 1;
            }
            let class = placement.weapon_class.unwrap_or(hold::EMPTY_HANDS_CLASS);
            let species = species_cache
                .entry(person.animations.clone())
                .or_insert_with(|| {
                    assets
                        .asset_bytes(&person.animations)
                        .ok()
                        .and_then(|bytes| Species::parse(&person.animations, &bytes).ok())
                });
            let spelled = species.as_ref().map_or(0, |species| {
                species
                    .clips(SpeciesStance::SimpleStand, class, Action::Run)
                    .len()
            });
            if spelled > 0 && placement.run_clips_by_stance[0] == 0 {
                name_but_no_clip += 1;
            }
        }
    }
    assert!(total > 0, "the corpus must place some people");
    eprintln!(
        "can_run over {} shipped maps: {may_run} of {total} placed people may run ({scuba} refused \
         for a scuba suit, {heavy} for an autocannon/rocket, {no_clip} for no resolved Run clip); \
         {name_but_no_clip} bodies name a Run clip whose .SKEL does not resolve",
        levels.len()
    );
    assert_eq!(
        may_run + scuba + heavy + no_clip,
        total,
        "every body must fall into exactly one bucket"
    );
}
