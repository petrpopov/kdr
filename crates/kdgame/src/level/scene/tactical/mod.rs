//! Тактический слой сцены: выбор, видимость, движение, ходы, режимы боя.

mod activity;
mod ai_brawl;
mod boarding;
mod body_skin;
mod body_transforms;
mod campaign;
pub(in crate::level::scene) use self::campaign::watched_by_eliminate;
mod click;
mod combat_mode;
mod concurrent_orders;
mod fast_access;
mod first_phrase;
mod hidden_movement;
mod hostility;
mod item_actions;
mod level_up;
mod movement;
mod occupancy;
mod push_ally;
mod scanner;
mod selection;
mod sight_batch;
mod squad_group;
mod stall_watch;
mod stance;
mod story_exit;
mod treat_approach;
mod turns;
mod undo_move;
mod use_approach;
#[cfg(test)]
pub(in crate::level::scene) use sight_batch::SIGHT_TIMING;
pub(in crate::level::scene) use sight_batch::{SightMode, SightObserver};
mod vision;
pub(in crate::level::scene) use vision::part_poses;
#[cfg(test)]
pub(in crate::level::scene) use vision::LIVE_POSE_CALLS;
mod walkers;
mod yolo_gate;

pub(in crate::level::scene) use self::boarding::*;
pub(in crate::level::scene) use self::body_skin::worn_suit;
pub(in crate::level::scene) use self::body_transforms::CharacterPushes;
#[cfg(test)]
pub(in crate::level::scene) use self::combat_mode::*;
pub(in crate::level::scene) use self::first_phrase::*;
pub use self::hidden_movement::*;
pub(in crate::level::scene) use self::hostility::*;
pub use self::item_actions::*;
pub(in crate::level::scene) use self::level_up::{apply_trait_gains, TRAIT_EDIT_MAX};
pub(in crate::level::scene) use self::movement::*;
#[cfg(test)]
pub(in crate::level::scene) use self::push_ally::PushRefusal;
pub(in crate::level::scene) use self::stall_watch::*;
pub(in crate::level::scene) use self::treat_approach::*;
pub(in crate::level::scene) use self::turns::*;
pub(in crate::level::scene) use self::undo_move::MoveUndo;
pub(in crate::level::scene) use self::use_approach::*;
#[cfg(test)]
pub(in crate::level::scene) use self::yolo_gate::set_test_flag;
pub(in crate::level::scene) use self::yolo_gate::yolo_on;
