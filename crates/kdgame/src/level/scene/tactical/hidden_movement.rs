//! Тактика: скрытое движение и занавес.

use crate::level::scene::*;

impl GameScene {
    /// The checkbox word this level is running on ([`Self::hidden_movement_checkboxes`]) — the
    /// registry-fed half of [`Self::refresh_live_settings`], readable so a wiring test can prove a
    /// change made in the options screen reached the level rather than only the file.
    #[must_use]
    pub fn hidden_movement_word(&self) -> u32 {
        self.hidden_movement_checkboxes
    }

    /// What the hidden-movement matcher sees when it looks at this body.
    ///
    /// (вторая разведка 09.09,
    /// `docs/audit/2026-09-09-kdr144-vehicle-stop-and-camera.md` §2): классификация идёт по
    /// СТОРОНЕ СЛОВА записи (`sub_516670` = `byte [entity+8]`), а не по строке расстановки —
    /// носитель, принявший сторону севшего бойца словом (`sub_515A30`/`sub_518F80`), для камеры
    /// «свой». Сторона 8 делится по КЛАССУ тела: техника → бит `civilian_vehicles`
    /// (`0x4000`), живые → `civilian_humans_traders` (`0x10000`); ветка `+0x1C` в `sub_5284D0`
    /// — это vtable-маркер «я техника», экипаж там не читается вовсе. Сторона 1 («ничья»,
    /// скриптовый трамвай до посадки) — класс нейтралов; сторона 2 закреплена за классом врага
    /// (оригинал берёт её из AI-групп `sub_576130`, порт пинит k=1).
    #[must_use]
    pub(in crate::level::scene) fn hidden_movement_candidate(
        &self,
        body: usize,
    ) -> hidden_movement::Candidate {
        use hidden_movement::Category;
        let Some(placement) = self.try_body(body) else {
            return hidden_movement::Candidate::Body(Category::Other(-1));
        };
        let word_team = self
            .entities
            .entry(body)
            .map_or(0u8, |entry| entry.word().team());
        let category = match word_team {
            registry::TEAM_CIVILIAN => {
                if placement.section == Section::Vehicles {
                    Category::CivilianVehicle
                } else {
                    Category::CivilianHuman
                }
            }
            registry::TEAM_ENEMY => Category::Enemy,
            registry::TEAM_PLAYER_SQUAD => Category::Friend,
            // Сторона 1 «ничья» и всё нечитаемое — нейтральный класс k=0.
            _ => Category::Neutral,
        };
        hidden_movement::Candidate::Body(category)
    }

    /// May this body's move be WATCHED, or does it happen off screen?
    #[must_use]
    pub(in crate::level::scene) fn shows_move_of(&self, body: usize) -> bool {
        self.camera_mask.shows(
            hidden_movement::Slot::Move,
            self.hidden_movement_candidate(body),
        )
    }

    /// КОГО смотрит камера на выстреле — `CameramanImp` слот 7, `sub_52AD60`, целиком.
    ///
    /// Это НЕ ходовый вопрос [`Self::shows_move_of`] (слот 3): у выстрела свой слот и своё правило.
    /// Его зовёт фабрика выстрела `sub_5AE2E0` (`v17 = slot7(стрелок, цель)`), а ответ — take на
    /// выбранное тело или `nullptr` — едет в `ShootActivity` (`sub_5BBA80`, поле `+16`).
    ///
    /// ```text
    /// watched = цель, если она есть и жива; иначе стрелок (если он не «тип 4»)
    /// if (стрелок типа 4 и с оружием)  ⇒ камера на СТРЕЛКА, маску не спрашиваем
    /// else if (маска & 0x4) {                        ; SHOT_GATE -- бит из базы 255
    ///     if (team(watched) != team(стрелок))  ⇒ камера на watched   ; ЧУЖОЙ -- всегда
    ///     else if (shoot-матчер sub_5285A0 по стрелку) ⇒ камера на watched
    /// }
    /// else ⇒ nullptr
    /// ```
    ///
    /// * «тип 4» — всегда показываемая сущность; кандидат порта такой не даёт
    ///   ([`Self::hidden_movement_candidate`] классифицирует по стороне), ветка держится ради
    ///   структуры. Оружейная половина условия оригинала на этом пути верна всегда: без оружия
    ///   фабрика не стреляет.
    /// * «своя команда» — сравнение ИДЕНТИФИКАТОРОВ команды (`sub_59C750` = `*(this+1)`), то есть
    ///   строк [`PopulationPlacement::team`], а НЕ сторон: два разных враждебных игроку отряда
    ///   показывают стрельбу друг в друга безусловно.
    /// * Гейт `0x4` входит в базу 255 (`sub_50DC20`), поэтому на чужом ходу выстрел по отряду
    ///   показывается ВСЕГДА, даже при выключенных чекбоксах; на ходу игрока маска 0
    ///   (`sub_5104A0`) — не показывается ничего.
    #[must_use]
    pub(in crate::level::scene) fn shot_camera_watched(
        &self,
        shooter: usize,
        target: Option<usize>,
    ) -> Option<usize> {
        let shooter_always_shown = matches!(
            self.hidden_movement_candidate(shooter),
            hidden_movement::Candidate::AlwaysShown
        );
        let watched = match target {
            Some(index) if self.try_body(index).is_some() => Some(index),
            _ if !shooter_always_shown => Some(shooter),
            _ => None,
        };
        if shooter_always_shown {
            return Some(shooter);
        }
        if self.camera_mask.0 & hidden_movement::SHOT_GATE == 0 {
            return None;
        }
        let watched = watched?;
        let same_team = match (self.try_body(watched), self.try_body(shooter)) {
            (Some(watched), Some(shooter)) => watched.team == shooter.team,
            _ => true,
        };
        if !same_team {
            return Some(watched);
        }
        self.camera_mask
            .matches_shoot(self.hidden_movement_candidate(shooter))
            .then_some(watched)
    }

    /// M8 block 9: is the curtain on the frame this instant — both halves of slot 15's own gate
    /// (`Screens::show(8)` is up AND the screen's `+20` byte is set).
    #[must_use]
    pub fn hidden_movement_curtain_up(&self) -> bool {
        self.forms.curtain_up(self.screens)
    }
}

/// One of the cutscene's two black bars as [`GameScene::debug_scene_curtains`] hands it out:
/// `(left, top, right, bottom)` in device pixels, the same shape
/// [`crate::logic::interface::Region::bounds`] answers in.
pub type CurtainBox = (i32, i32, i32, i32);
