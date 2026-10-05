//! Тактика: скрытое движение и занавес.

use crate::level::scene::*;

impl GameScene {
    /// Слово чекбоксов, на котором идёт этот уровень (`TurnState::hidden_movement_checkboxes`): половина `Self::refresh_live_settings` из реестра. Читаемо, чтобы тест проводки доказал: изменение в окне опций дошло до уровня, а не только до файла.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn hidden_movement_word(&self) -> u32 {
        self.turn.hidden_movement_checkboxes
    }

    /// Что видит матчер скрытого движения, глядя на это тело. Классификация идёт по СТОРОНЕ СЛОВА записи (`sub_516670` = `byte [entity+8]`), а не по строке расстановки: носитель, принявший сторону севшего бойца словом (`sub_515A30`/`sub_518F80`), для камеры «свой». Сторона 8 делится по КЛАССУ тела: техника → бит `civilian_vehicles` (`0x4000`), живые → `civilian_humans_traders` (`0x10000`); ветка `+0x1C` в `sub_5284D0` — vtable-маркер «я техника», экипаж там не читается. Сторона 1 («ничья», скриптовый трамвай до посадки) — нейтралы; сторона 2 закреплена за классом врага (оригинал берёт её из AI-групп `sub_576130`, порт пинит k=1).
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
            .world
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

    /// Играет ли сейчас форма скрытого движения без ничего поверх неё (реплики, диалога): тогда мир игроку не отвечает.
    /// {ПСК sub_54F6E0} `FormMgr::pump` зовёт слот 2 только ТЕКУЩЕЙ формы (`*this`; `sub_550550` ставит ею `HMForm`): пока это она, ввод `GameForm` (`UsualInputManager`, клик по карте `sub_570DA0`, панель, клавиши, меню `Esc`) не тикается вовсе, а сама `HMForm` из ввода читает только событие стороны.
    /// Окно реплики и диалог крутят свой вложенный цикл поверх формы и ввод получают, поэтому с ними гейт открыт.
    #[must_use]
    pub(in crate::level::scene) fn world_input_dead_under_curtain(&self) -> bool {
        self.ui.forms.hidden_movement_form_active()
            && self.ui.screens.current() == crate::logic::screens::GameScreenState::HiddenMovement
            && self.say.window.is_none()
    }

    /// Можно ли СМОТРЕТЬ ход этого тела или он идёт за кадром.
    #[must_use]
    pub(in crate::level::scene) fn shows_move_of(&self, body: usize) -> bool {
        self.turn.camera_mask.shows(
            hidden_movement::Slot::Move,
            self.hidden_movement_candidate(body),
        )
    }

    /// КОГО смотрит камера на выстреле — `CameramanImp` слот 7, `sub_52AD60`, целиком; не ходовый
    /// вопрос [`Self::shows_move_of`] (слот 3). Зовёт фабрика выстрела `sub_5AE2E0` (`v17 =
    /// slot7(стрелок, цель)`), take на выбранное тело или `nullptr` едет в `ShootActivity`
    /// (`sub_5BBA80`, `+16`):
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
    /// «Тип 4» — всегда показываемая сущность; кандидат порта такой не даёт
    /// ([`Self::hidden_movement_candidate`] — по стороне), ветка ради структуры; оружейная половина
    /// верна всегда (без оружия фабрика не стреляет). «Своя команда» — сравнение ИДЕНТИФИКАТОРОВ
    /// команды (`sub_59C750` = `*(this+1)`), строк [`PopulationPlacement::team`](crate::logic::placement::PopulationPlacement::team), НЕ сторон: два
    /// враждебных игроку отряда показывают стрельбу друг в друга безусловно. Бит `0x4` — в базе 255
    /// (`sub_50DC20`): на чужом ходу выстрел по отряду показывается ВСЕГДА (даже при выключенных
    /// чекбоксах), на ходу игрока маска 0 (`sub_5104A0`) — ничего.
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
        if self.turn.camera_mask.0 & hidden_movement::SHOT_GATE == 0 {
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
        self.turn
            .camera_mask
            .matches_shoot(self.hidden_movement_candidate(shooter))
            .then_some(watched)
    }

    /// Опущена ли занавеска на кадр прямо сейчас — обе половины условия слота 15 (`Screens::show(8)` поднят И байт `+20` экрана взведён).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn hidden_movement_curtain_up(&self) -> bool {
        self.ui.forms.curtain_up(self.ui.screens)
    }
}

/// Одна из двух чёрных полос катсцены, как её отдаёт [`GameScene::debug_scene_curtains`]: `(left, top, right, bottom)` в пикселях устройства, той же формы, что отвечает [`crate::logic::interface::Region::bounds`].
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub type CurtainBox = (i32, i32, i32, i32);
