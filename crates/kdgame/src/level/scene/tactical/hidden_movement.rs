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
        // Голова обоих матчеров (`sub_5284D0`/`sub_5285A0`, {ДИЗ 0x5284D0..0x528508}): паникующий боец отряда показывается безусловно.
        if self.armed4(body) {
            return hidden_movement::Candidate::AlwaysShown;
        }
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

    /// Рисуется ли мир кадром — `byte_70BC94` (`sub_4037C0`), которого читателей 17 (мувер, поворот, анимации, трассеры, звук эффектов): опущен ли занавес скрытого движения (или иное открытие экрана).
    #[must_use]
    pub(in crate::level::scene) fn world_is_drawn(&self) -> bool {
        self.ui.screens.gates().world_render
    }

    /// Заканчиваются ли действия тела сразу, без проигрыша клипа: `sub_448B40` (`Person::SetAction`) при `!+0x249 || !+0x248 || !byte_70BC94` ставит клип без смешивания и срок = переданное `now`, а при опущенном мире `if (!byte_70BC94) return now` отвечает так на ЛЮБОЕ действие.
    /// То же правило у поворота на месте `sub_4492B0` (курс сразу, конец = `now`): `{ДИЗ 0x4492B9..0x4492DA}` `+0x249`, `+0x248` ([`Self::body_in_frame`]), `sub_4037C0`: видимое, но внеэкранное тело проходит действия мгновенно, как невидимое.
    #[must_use]
    pub(in crate::level::scene) fn body_acts_instantly(&self, body: usize) -> bool {
        !self.world_is_drawn() || self.fog_hides_body(body) || !self.body_in_frame(body)
    }

    /// Один шаг поворота на месте `body` к `target`: у мгновенного тела ([`Self::body_acts_instantly`]) курс ставится сразу — `{ДИЗ 0x449400}` ветка `sub_4492B0` без анимации — иначе тот же [`movement::step_turn`] со скоростью `anispeed`. `(курс, дошёл)`.
    #[must_use]
    pub(in crate::level::scene) fn turn_step(
        &mut self,
        body: usize,
        current: f32,
        target: f32,
        dt: f32,
    ) -> (f32, bool) {
        self.turn_step_as(body, current, target, dt, false)
    }

    /// [`Self::turn_step`], но `instant` делает поворот мгновенным и у нарисованного тела в кадре — YOLO «не показывать бой ИИ с ИИ» ([`Self::ai_brawl_hidden_walk`]).
    #[must_use]
    pub(in crate::level::scene) fn turn_step_as(
        &mut self,
        body: usize,
        current: f32,
        target: f32,
        dt: f32,
        instant: bool,
    ) -> (f32, bool) {
        if instant || self.body_acts_instantly(body) {
            // Шаг с запасом: короткая дуга проходится целиком, `дошёл` ставится силой.
            let (next, _) = movement::step_turn(current, target, 1.0e6, 1.0);
            (next, true)
        } else {
            // {ДИЗ sub_44AF50 0x44B1xx} `dt` доворота — `now − stamp`, а `stamp` оригинал сдвигает на случайные `(r − 0.5)/(62·animaquality)` секунд: тело обновляется с неровным `dt`.
            let dt = self.world.anim_jitter.adjust(body, dt);
            movement::step_turn(current, target, dt, self.world.anispeed)
        }
    }

    /// `armed4(e)` у `CameramanImp` (слоты 3, 4, 7, 8, матчеры): `{ДИЗ 0x52AB84..0x52ABA9}` — `side(e) == 4` (`sub_516670`) И человек (`e.vt[5]`, `AsHuman`) И `sub_516650(sub_538050(h)) != 0`.
    /// `sub_516650(P)` = `(*(P+0x120))->vt[4](*(P+0x114))` или `0` без объекта {ДИЗ 0x516650..0x51666A}: это ТЕКУЩЕЕ СОСТОЯНИЕ ПАНИКИ бойца. Выведено по трём читателям: `sub_5ACFE0`/`sub_5AD010` индексируют им одиночку `PanicPlayerImp` (`dword_7111B8`: слоты `+8..+0x14` — обычная паника, шок, берсерк, слот 0 пуст), `sub_5AD080` скармливает его `sub_5AD0F0`, чей `switch` печатает `aiu_usual_panic`/`aiu_shock_panic`/`aiu_berserk_panic`;
    /// слот 4 селектора — геттер: `sub_5834E0` читает его до и после слота 5 (запись). Не «вооружён»: прежнее чтение `armed4` как «оружие с патронами» было гипотезой `[ПСК]` и неверно. Значит `armed4` — «паникующий боец отряда» (его ход ведёт компьютер, камера показывает его без маски).
    #[must_use]
    pub(in crate::level::scene) fn armed4(&self, body: usize) -> bool {
        self.in_squad_word(body)
            && self.try_body(body).is_some_and(|placement| {
                placement.section == Section::People
                    && placement.panic.state() != crate::logic::panic::PanicState::Normal
            })
    }

    /// Можно ли СМОТРЕТЬ ход этого тела или он идёт за кадром: слот 3 `CameramanImp` (`sub_52AB50`), гейт маски `0x2`. Решает лишь, строится ли объект слежения; показывает ли он (наводит ли камеру) — решает его кадр по видимости ([`Self::advance_camera_take`]).
    #[must_use]
    pub(in crate::level::scene) fn shows_move_of(&self, body: usize) -> bool {
        // {ДИЗ 0x52AB7C} `(mask & 2) || armed4(e)`, затем матчер.
        self.armed4(body)
            || self.turn.camera_mask.shows(
                hidden_movement::Slot::Move,
                self.hidden_movement_candidate(body),
            )
    }

    /// То же для ПОВОРОТА: слот 4 `CameramanImp` (`sub_52AC50`), гейт маски `0x10` — не ходовой `0x2` ({ДИЗ 0x52AC7C}).
    #[must_use]
    pub(in crate::level::scene) fn shows_rotate_of(&self, body: usize) -> bool {
        // {ДИЗ 0x52AC7C} `(mask & 0x10) || armed4(e)`, затем матчер.
        self.armed4(body)
            || self.turn.camera_mask.shows(
                hidden_movement::Slot::Rotate,
                self.hidden_movement_candidate(body),
            )
    }

    /// Тело стоит в стороне 4 (отряд) по СЛОВУ записи — `sub_516670 == 4` в слотах 7/8.
    pub(in crate::level::scene) fn in_squad_word(&self, body: usize) -> bool {
        self.world
            .entities
            .entry(body)
            .is_some_and(|entry| entry.word().team() == registry::TEAM_PLAYER_SQUAD)
    }

    /// Кого смотрит камера на выстреле или броске — общая часть слотов 7 и 8 `CameramanImp` (`{ДИЗ 0x52AD91..0x52ADC1}`, `{ДИЗ 0x52AEF1..0x52AF2C}`):
    /// ```text
    /// watched = цель,    если цель есть и НАРИСОВАНА (graph+8)
    ///         = стрелок, если стрелок нарисован и его сторона не 4
    ///         = нет
    /// ```
    /// Прежнее «цель жива» не спрашивало видимости: выстрел невидимого по невидимому наводил камеру. Цель из отряда нарисована всегда, поэтому выстрел ИЗ ТУМАНА по бойцу берёт цель, а невидимый по невидимому — никого.
    fn camera_watched_body(&self, shooter: usize, target: Option<usize>) -> Option<usize> {
        let drawn = |body: usize| self.try_body(body).is_some() && !self.fog_hides_body(body);
        match target {
            Some(index) if drawn(index) => Some(index),
            _ if drawn(shooter) && !self.in_squad_word(shooter) => Some(shooter),
            _ => None,
        }
    }

    /// Ветка «тот же» обоих слотов: бит гейта выстрела/броска уже пройден; чужая команда — всегда, своя — через матчер SHOOT по стрелку ({ДИЗ 0x52AE38..0x52AE57}).
    fn camera_takes_watched(&self, shooter: usize, watched: usize) -> bool {
        let same_team = match (self.try_body(watched), self.try_body(shooter)) {
            (Some(watched), Some(shooter)) => watched.team == shooter.team,
            _ => true,
        };
        !same_team
            || self
                .turn
                .camera_mask
                .matches_shoot(self.hidden_movement_candidate(shooter))
    }

    /// КОГО смотрит камера на выстреле — `CameramanImp` слот 7, `sub_52AD60`, целиком; не ходовый вопрос [`Self::shows_move_of`] (слот 3). Зовёт фабрика выстрела `sub_5AE2E0` (`v17 = slot7(стрелок, цель)`), take на выбранное тело или `nullptr` едет в `ShootActivity` (`sub_5BBA80`, `+16`):
    ///
    /// ```text
    /// watched = [`Self::camera_watched_body`]
    /// if (стрелок стороны 4 и вооружён)  ⇒ take на СТРЕЛКА, маску не спрашиваем   ; armed4
    /// else if (маска & 0x4) {
    ///     if (team(watched) != team(стрелок))  ⇒ take на watched   ; ЧУЖОЙ — всегда
    ///     else if (shoot-матчер sub_5285A0 по стрелку) ⇒ take на watched
    /// }
    /// else ⇒ nullptr
    /// ```
    ///
    /// «Своя команда» — сравнение ИДЕНТИФИКАТОРОВ команды (`sub_59C750` = `*(this+1)`), строк [`PopulationPlacement::team`](crate::logic::placement::PopulationPlacement::team), НЕ сторон: два враждебных игроку отряда показывают стрельбу друг в друга безусловно.
    /// Бит `0x4` — в базе 255 (`sub_50DC20`): на чужом ходу выстрел по отряду берёт take ВСЕГДА (даже при выключенных чекбоксах), на ходу игрока маска 0 (`sub_5104A0`) — ничего.
    #[must_use]
    pub(in crate::level::scene) fn shot_camera_watched(
        &self,
        shooter: usize,
        target: Option<usize>,
    ) -> Option<usize> {
        // {ДИЗ 0x52ADC7..0x52AE15}: паникующий боец отряда за спуском — take на САМОГО стрелка, маски не спрашиваем.
        if self.armed4(shooter) {
            return Some(shooter);
        }
        let watched = self.camera_watched_body(shooter, target);
        if self.turn.camera_mask.0 & hidden_movement::SHOT_GATE == 0 {
            return None;
        }
        let watched = watched?;
        self.camera_takes_watched(shooter, watched)
            .then_some(watched)
    }

    /// То же для БРОСКА: слот 8 `CameramanImp` (`sub_52AEC0`), гейт маски `0x8`, затем та же развилка ([`Self::shot_camera_watched`]). Обёртку `DamageTake` (`mask & 0x80`) строит вызывающий.
    #[must_use]
    pub(in crate::level::scene) fn throw_camera_watched(
        &self,
        thrower: usize,
        target: Option<usize>,
    ) -> Option<usize> {
        let watched = self.camera_watched_body(thrower, target);
        // {ДИЗ 0x52AF3D..0x52AF72}: `(mask & 8) || armed4(thrower)` — паника заменяет только гейт, take остаётся на `watched`.
        if self.turn.camera_mask.0 & hidden_movement::THROW_SLOT_GATE == 0 && !self.armed4(thrower)
        {
            return None;
        }
        let watched = watched?;
        self.camera_takes_watched(thrower, watched)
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
