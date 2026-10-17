//! Отладочные доступы: загрузка, настройки, камера, реестр тел.

use crate::level::scene::*;

impl GameScene {
    /// Шов: уровень, который запросил `level(X)` и на который кадр ещё не отреагировал — `ShellState::pending_level_change`; `None` в любой обычный кадр. Шов, а не просто приватное поле, потому что иначе ненаблюдаемо: сама смена приходит как [`SceneCmd::Switch`], снаружи непрозрачный, и без шва тест не отличил бы «акт попросил, сцена послушалась» от «сцена сменилась по другой причине» (тот же довод, что выделил `Self::arrive_through_exit`).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_pending_level_change(&self) -> Option<&str> {
        self.shell.pending_level_change.as_deref()
    }

    /// Шов: играет ли сюжетный ролик (`movie()`) поверх уровня прямо сейчас — формулировка порта вложенного цикла воспроизведения `sub_46BCE0`. Им приёмочный тест держит очередь актов и меряет «карта не сменилась до конца фильма».
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn debug_movie_playing(&self) -> bool {
        self.shell.movie.is_some()
    }

    /// Шов: висит ли над уровнем экран загрузки, который его грузил ([`crate::shell::loading_screen::LoadingHold`]).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_loading_screen_held(&self) -> bool {
        self.shell.loading_hold.is_some()
    }

    /// Шов: выбросит ли следующий кадр мир целиком (плёнка, экран загрузки, чистящая форма) — то, что видит игрок, без GPU: «мелькнул ли уровень» меряется им.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_level_frame_hidden(&self) -> bool {
        self.level_frame_hidden()
    }

    /// Шов: сколько кадров фильма реально легло, пока ролик поднят, — «фильм ПОКАЗАН (кадры пошли)», а не просто открыт. Кадры считает сам оверлей [`FilmScene`] ([`FilmScene::frames_shown`]).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_movie_frames(&self) -> u64 {
        self.shell
            .movie
            .as_ref()
            .map(FilmScene::frames_shown)
            .unwrap_or(0)
    }

    /// Шов: играет ли дорожка текущего клипа сюжетного ролика («звук в роликах»): приёмка мерит им, что `.ogg` фильма действительно заведён, а не только передан конструктору.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_movie_audio_playing(&self) -> bool {
        self.shell
            .movie
            .as_ref()
            .map(FilmScene::film_audio_playing)
            .unwrap_or(false)
    }

    /// Шов: `dword_711688` — сколько замков `sscene` живо сейчас; пара — [`Self::debug_scene_curtains`] с боксами [`CurtainBox`]. `0` — «катсцены нет», выше `1` — вложенная.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_scene_depth(&self) -> u32 {
        self.ui.scene_mode.depth()
    }

    /// Шов: две чёрные полосы, `(top, bottom)` как `(l, t, r, b)`, или `None`, когда катсцены нет. Меряются против размера, на котором `Self::interface_overlay` рисовал в последний раз (`UiRoot::scene_mode_size`).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_scene_curtains(&self) -> Option<(CurtainBox, CurtainBox)> {
        let screen = self.ui.scene_mode.screen()?;
        Some((
            screen.curtain(crate::logic::script_scene::CURTAIN_TOP)?,
            screen.curtain(crate::logic::script_scene::CURTAIN_BOTTOM)?,
        ))
    }

    /// Шов: живой `game.world.anispeed` — принудительный, пока идёт катсцена, и значение игрока в остальное время; адреса — в `Self::set_anispeed`.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_anispeed(&self) -> f32 {
        self.world.anispeed
    }

    /// Шов: показывается ли эта строка HUD; `None`, когда у уровня нет интерфейса. Катсцена скрывает каждую строку по имени и возвращает ровно как нашла.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_hud_row_visible(&self, name: &str) -> Option<bool> {
        let hud = self.ui.hud.as_ref()?;
        hud.screen.widget(name).map(|widget| widget.visible)
    }

    /// Шов: что таблица фракций уровня говорит сейчас — включая то, что записал в неё `alignment(a,b,rel)` кампании ([`crate::logic::pol::world::ScriptWorld::set_alignment`]) и что `Self::replay_alignment_overrides` вернул поверх `alignment.txt` при загрузке. Отношение симметрично, порядок аргументов не важен ([`alignment::Alignment::set_relation`]).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_alignment_relation(&self, a: &str, b: &str) -> alignment::Relation {
        self.world.alignment.relation(a, b)
    }

    /// Шов: какие слоты точек перехода этой карты сейчас куда-то ведут — `Self::open_exit_slots`: собственные зоны карты, пересечённые со списком запрещённых уровней кампании. Что закрывает `disable_level(X)` и что [`crate::logic::pol::world::ScriptWorld::refresh_exit_mask`] объявляет в терминале.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_open_exit_slots(&self) -> Vec<u8> {
        self.open_exit_slots()
    }

    /// Шов: `Self::party_exit` — слот, через который отряд мог бы уйти сейчас, и отображаемое имя назначения, ровно как спрашивает обработчик клавиши `Enter` (`Self::request_end_turn`).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_party_exit(&self) -> Option<(u8, String)> {
        self.party_exit()
    }

    /// Шов: достроить участки выхода до `target` гексов путём YOLO «Отряд больше шести» ([`Self::widen_exits_to`]); без галки — ничего.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_widen_exits_to(&mut self, target: usize) {
        self.widen_exits_to(target);
    }

    // Швы приёмочного сценария выхода с уровня (`crates/harness/scenarios/kdr8_exit.kdr`). У каждого живой вызывающий — DSL-команда харнесса; перечень — в доке команд `crates/harness/README.md`.

    /// Шов headless-прогона: имя текущей карты ([`LevelData::name`]) — «expect level».
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_level_name(&self) -> &str {
        &self.level.name
    }

    /// Шов: ответ «да» на «выйти на уровень?» для слота `slot` — [`Self::go_through_exit`] без вопроса и без экрана. Им тест заглушки смены эпизода проходит путь игрока (конец хода на зоне выхода мэрии), а не скриптовый `level(X)`.
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_go_through_exit(&mut self, slot: u8) -> SceneCmd {
        self.go_through_exit(slot, None)
    }

    /// Шов: какую технику увёз бы отряд, уходя через участок `slot` ([`Self::transport_to_carry`], `None` — уход скриптом).
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_transport_to_carry(&self, slot: Option<u8>) -> Vec<usize> {
        self.transport_to_carry(slot)
    }

    /// Шов headless-прогона: поднят ли модальный вопрос «выйти на уровень?» ([`Questions::exit`]) — «expect exit_question». Само окно с кнопками шву не нужно: сценарий отвечает клавишами `Y`/`N` ([`Self::pump_exit_question`], слот 37 оригинала), как живой игрок.
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_exit_question_pending(&self) -> bool {
        self.questions.exit.is_some()
    }

    /// Шов headless-прогона: поднят ли вопрос выдачи «Вы желаете отдать предметы?» ([`Questions::bring`]) — «expect bring_question». Отвечает сценарий клавишами `Y`/`N` ([`Self::pump_bring_question`]), как живой игрок.
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_bring_question_pending(&self) -> bool {
        self.questions.bring.is_some()
    }

    /// Шов headless-прогона: флаг «игра кончена» — «expect game_ended [win|lose]». `None` — игра идёт; `Some(true)` — победа (`wingame`), `Some(false)` — поражение (`loosegame`). Это [`ShellState::game_ended`], байт `+18` синглтона `dword_7112EC` оригинала.
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_game_ended(&self) -> Option<bool> {
        self.shell.game_ended
    }

    /// Шов headless-прогона: режим открытого окна опций, если оно открыто ([`ShellState::options`]) — «expect screen options2» различает режим 1 (меню игрока, [`OptionsMode::InGame`]) и режим 2 (окно конца игры, [`OptionsMode::LoadOnly`]).
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_options_mode(&self) -> Option<crate::shell::options_screen::OptionsMode> {
        self.shell.options.as_ref().map(|view| view.mode())
    }

    /// Шов headless-прогона: форма меню, на которую победа запросила отложенную смену сцены ([`ShellState::pending_menu`]), ещё не исполненную хвостом тика.
    #[doc(hidden)]
    #[must_use]
    #[cfg(test)]
    pub fn debug_pending_menu(&self) -> Option<&'static str> {
        self.shell.pending_menu
    }

    /// Шов headless-прогона: подменить каталог сейвов (тестам — чтобы не писать в настоящий профиль игры).
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_set_saves_dir(&mut self, dir: std::path::PathBuf) {
        self.shell.saves_dir = dir;
    }

    /// Шов headless-прогона: прямоугольник строки слота ОТКРЫТОЙ панели сейвов при окне `width × height` — куда рисуется `selection` и куда кликает игрок.
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_save_slot_rect(
        &mut self,
        index: usize,
        width: i32,
        height: i32,
    ) -> Option<[i32; 4]> {
        self.shell
            .options
            .as_mut()?
            .slot_row_rect(index, width, height)
    }

    /// Шов headless-прогона: подпись строки `index` ОТКРЫТОЙ панели сейвов (имя слева) — то, что видит игрок.
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_save_row_name(&self, index: usize) -> Option<String> {
        self.shell
            .options
            .as_ref()?
            .save_row_name(index)
            .map(str::to_owned)
    }

    /// Шов headless-прогона: висит ли вопрос перезаписи занятого слота (`mm_resaving`).
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_save_question_pending(&self) -> bool {
        self.questions
            .menu
            .as_ref()
            .is_some_and(|menu| menu.resave.is_some())
    }

    /// Шов headless-прогона: строка `str_res` уровня — для сообщений, которые тест ищет в ленте по НАСТОЯЩЕЙ локализованной строке, а не по жёсткому литералу.
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_str_res(&self, key: &str) -> String {
        self.level.strings.get(key).to_owned()
    }

    // Для «sandbox board <пассажир> <носитель>» шов УЖЕ ЕСТЬ — [`Self::debug_board_carrier`] (порядок аргументов `(carrier, passenger)`); второй не заводится, DSL зовёт его.

    /// Шов headless-прогона: гексы зон выхода текущей карты — «dump exits» и «sandbox teleport_exit». Тот же пересчёт [`CrossingPoints::from_grid`], что у [`Self::open_exit_slots`] (`{ДИЗ}` `Joint`-маски клеток); номер слота — 1..=8, тот же, что задаёт вопрос выхода.
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_exit_hexes(&self) -> Vec<(u8, Vec<usize>)> {
        let Some(grid) = self.world.grid.as_ref() else {
            return Vec::new();
        };
        let points = CrossingPoints::from_grid(grid);
        points
            .numbers()
            .map(|slot| (slot, points.hexes(slot).to_vec()))
            .collect()
    }

    /// Шов headless-прогона: переписать КОМАНДУ тела («sandbox team») той же операцией, которой
    /// оригинал вербует. ⚠️ Кроме слова переписывает и строку [`PopulationPlacement::team`]
    /// НАРОЧНО: слово и строка — два хозяина, половина потребителей ([`Self::hostile_between`],
    /// фильтры sandbox) читает строку. Адреса оригинала не цитируются: шов — инструмент прогона, не
    /// перенос вербовки (цитата завела бы запись без вызывающих).
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_set_body_team(&mut self, number: usize, team: u8) -> bool {
        if self.world.entities.entry(number).is_none() {
            return false;
        }
        self.world.entities.set_team(number, team);
        // Строка-двойник: значение байта переводится в каноническое имя стороны.
        let name = match team {
            registry::TEAM_PLAYER_SQUAD => crate::logic::squad::PLAYER_TEAM,
            registry::TEAM_ENEMY => "enemy",
            registry::TEAM_CIVILIAN => "civilian",
            _ => "",
        };
        if let Some(placement) = self.try_body_mut(number) {
            placement.team = name.to_owned();
        }
        true
    }

    /// Шов headless-прогона: вернуть тело НА КАРТУ — «sandbox unboard <имя>».
    /// Гасит поле «носитель» и бит места `0x20000` ([`Registry::set_place_in_carrier`], писатель пары — у [`Self::board_carrier`]) даже при пустом поле: сценарий встречает пассажира, чей носитель не переехал, а бит места при переезде пережил.
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_leave_carrier(&mut self, number: usize) -> bool {
        if self.try_body(number).is_none() {
            return false;
        }
        if self.carrier_of(number).is_some() {
            self.leave_any_carrier(number);
        } else {
            // Поля «носитель» нет, а бит места мог пережить переезд — гасим в лоб.
            self.world.entities.set_place_in_carrier(number, false);
        }
        true
    }

    /// Шов headless-прогона: живое HP тела ([`PopulationPlacement::health`]) — «sandbox hp <имя> <n>». Пишет ТОЛЬКО текущее значение, максимум не трогает; кламп в `0..=max` как у [`crate::logic::health::Health::apply_delta`]. Нужен, чтобы ранить бойца и увидеть лечение при выходе из боя (шаг и адреса — у [`Self::combat_exit_recalc`]).
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_set_body_health(&mut self, number: usize, current: i32) -> bool {
        let Some(placement) = self.try_body_mut(number) else {
            return false;
        };
        match placement.health {
            Some(mut health) => {
                health.current = current.clamp(0, health.max);
                placement.health = Some(health);
                true
            }
            None => false,
        }
    }
}
