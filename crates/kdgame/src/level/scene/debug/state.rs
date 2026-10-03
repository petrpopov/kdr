//! Отладочные доступы: загрузка, настройки, камера, реестр тел.

use crate::level::scene::*;

impl GameScene {
    /// C4 test/capture seam: the level `level(X)` asked for and this frame has not yet acted on --
    /// [`Self::pending_level_change`]. `None` on every ordinary frame.
    ///
    /// A seam rather than a private field alone because the alternative is unobservable: the switch
    /// itself comes back as a [`SceneCmd::Switch`], which is opaque from outside, so without this a
    /// test could not tell "the act asked and the scene obeyed" from "the scene switched for some
    /// other reason". The same argument [`Self::arrive_through_exit`] is split out on.
    #[must_use]
    pub fn debug_pending_level_change(&self) -> Option<&str> {
        self.pending_level_change.as_deref()
    }

    /// Test seam: plays a story film (`movie()`) over the level right now — the
    /// port's spelling of `sub_46BCE0`'s nested playback loop. The acceptance test holds
    /// the act queue and measures «карта не сменилась до конца фильма» by this.
    #[must_use]
    pub fn debug_movie_playing(&self) -> bool {
        self.movie.is_some()
    }

    /// Test seam: how many film frames really landed while the movie is up —
    /// «фильм ПОКАЗАН (кадры пошли)», not merely opened. Frames are counted by the
    /// [`FilmScene`] overlay itself ([`FilmScene::frames_shown`]).
    #[must_use]
    pub fn debug_movie_frames(&self) -> u64 {
        self.movie
            .as_ref()
            .map(FilmScene::frames_shown)
            .unwrap_or(0)
    }

    /// Test seam: играет ли дорожка текущего клипа сюжетного ролика (
    /// «звук в роликах»): приёмка мерит им, что `.ogg` фильма действительно заведён, а не
    /// только передан конструктору.
    #[must_use]
    pub fn debug_movie_audio_playing(&self) -> bool {
        self.movie
            .as_ref()
            .map(FilmScene::film_audio_playing)
            .unwrap_or(false)
    }

    /// D3 test/capture seam: `dword_711688`, how many `sscene` locks are alive right now.
    ///
    /// See also [`Self::debug_scene_curtains`], whose pair of boxes is [`CurtainBox`].
    /// `0` is «no cutscene», and anything above `1` is a nested one.
    #[must_use]
    pub fn debug_scene_depth(&self) -> u32 {
        self.scene_mode.depth()
    }

    /// D3 test/capture seam: the two black bars, `(top, bottom)` as `(l, t, r, b)`, or `None`
    /// when no cutscene is running. They are measured against the size
    /// [`Self::interface_overlay`] last drew at ([`Self::scene_mode_size`]).
    #[must_use]
    pub fn debug_scene_curtains(&self) -> Option<(CurtainBox, CurtainBox)> {
        let screen = self.scene_mode.screen()?;
        Some((
            screen.curtain(crate::logic::script_scene::CURTAIN_TOP)?,
            screen.curtain(crate::logic::script_scene::CURTAIN_BOTTOM)?,
        ))
    }

    /// D3 test/capture seam: the live `game.anispeed` — forced for as long as a cutscene runs
    /// and the player's own value otherwise. [`Self::set_anispeed`] carries the addresses.
    #[must_use]
    pub fn debug_anispeed(&self) -> f32 {
        self.anispeed
    }

    /// D3 test/capture seam: is this HUD row showing? `None` when the level has no interface.
    /// The cutscene hides every row by name and puts each back the way it found it.
    #[must_use]
    pub fn debug_hud_row_visible(&self, name: &str) -> Option<bool> {
        let hud = self.hud.as_ref()?;
        hud.screen.widget(name).map(|widget| widget.visible)
    }

    /// C4 test/capture seam: what this level's faction table says right now — including whatever
    /// `alignment(a,b,rel)` the campaign has written into it
    /// ([`crate::logic::pol::world::ScriptWorld::set_alignment`]) and whatever
    /// [`Self::replay_alignment_overrides`] put back on top of `alignment.txt` at load.
    ///
    /// The relation is symmetric, so the argument order does not matter — see
    /// [`alignment::Alignment::set_relation`].
    #[must_use]
    pub fn debug_alignment_relation(&self, a: &str, b: &str) -> alignment::Relation {
        self.alignment.relation(a, b)
    }

    /// C4 test/capture seam: which crossing-point slots of this map currently lead anywhere —
    /// [`Self::open_exit_slots`], i.e. the map's own zones crossed with the campaign's list of
    /// forbidden levels. What `disable_level(X)` shuts, and what
    /// [`crate::logic::pol::world::ScriptWorld::refresh_exit_mask`] announces in the terminal.
    #[must_use]
    pub fn debug_open_exit_slots(&self) -> Vec<u8> {
        self.open_exit_slots()
    }

    /// C4 test/capture seam: [`Self::party_exit`] — the slot the party could leave through right
    /// now and the destination's display name, exactly as the `Enter` key's own handler
    /// ([`Self::request_end_turn`]) asks it.
    #[must_use]
    pub fn debug_party_exit(&self) -> Option<(u8, String)> {
        self.party_exit()
    }

    // `R9`: швы приёмочного сценария выхода с уровня (`crates/harness/scenarios/kdr8_exit.kdr`).
    // У каждого живой вызывающий — DSL-команда харнесса; перечисление швов живёт в доке команд
    // `crates/harness/README.md`.

    /// `R9` шов headless-прогона: имя текущей карты ([`Self::level_name`]) — «expect level».
    #[doc(hidden)]
    #[must_use]
    pub fn debug_level_name(&self) -> &str {
        &self.level_name
    }

    /// `R9` шов headless-прогона: поднят ли модальный вопрос «выйти на уровень?»
    /// ([`Self::exit_question`]) — «expect exit_question». Само окно с его кнопками шву не
    /// нужно: сценарий отвечает клавишами `Y`/`N` ([`Self::pump_exit_question`], слот 37
    /// оригинала), как живой игрок.
    #[doc(hidden)]
    #[must_use]
    pub fn debug_exit_question_pending(&self) -> bool {
        self.exit_question.is_some()
    }

    /// `N5` шов headless-прогона: поднят ли вопрос выдачи «Вы желаете отдать предметы?»
    /// ([`Self::bring_question`]) — «expect bring_question». Отвечает сценарий клавишами
    /// `Y`/`N` ([`Self::pump_bring_question`]), как живой игрок.
    #[doc(hidden)]
    #[must_use]
    pub fn debug_bring_question_pending(&self) -> bool {
        self.bring_question.is_some()
    }

    /// Шов headless-прогона: флаг «игра кончена» — «expect game_ended [win|lose]».
    /// `None` — игра идёт; `Some(true)` — победа (`wingame`), `Some(false)` — поражение
    /// (`loosegame`). Это [`Self::game_ended`], байт `+18` синглтона `dword_7112EC` оригинала.
    #[doc(hidden)]
    #[must_use]
    pub fn debug_game_ended(&self) -> Option<bool> {
        self.game_ended
    }

    /// Шов headless-прогона: режим открытого окна опций, если оно открыто
    /// ([`Self::options`]) — «expect screen options2» различает режим 1 (меню игрока,
    /// [`OptionsMode::InGame`]) и режим 2 (окно конца игры, [`OptionsMode::LoadOnly`]).
    #[doc(hidden)]
    #[must_use]
    pub fn debug_options_mode(&self) -> Option<crate::shell::options_screen::OptionsMode> {
        self.options.as_ref().map(|view| view.mode())
    }

    /// Шов headless-прогона: форма меню, на которую победа запросила отложенную смену
    /// сцены ([`Self::pending_shell_menu`]) — ещё не исполненную хвостом тика.
    #[doc(hidden)]
    #[must_use]
    pub fn debug_pending_menu(&self) -> Option<&'static str> {
        self.pending_shell_menu
    }

    /// Шов headless-прогона: подменить каталог сейвов. Тестам — чтобы
    /// не писать в настоящий профиль игры.
    #[doc(hidden)]
    pub fn debug_set_saves_dir(&mut self, dir: std::path::PathBuf) {
        self.saves_dir = dir;
    }

    /// Шов headless-прогона: прямоугольник строки слота ОТКРЫТОЙ панели сейвов при окне
    /// `width × height` — куда рисуется `selection` и куда кликает игрок.
    #[doc(hidden)]
    pub fn debug_save_slot_rect(
        &mut self,
        index: usize,
        width: i32,
        height: i32,
    ) -> Option<[i32; 4]> {
        self.options.as_mut()?.slot_row_rect(index, width, height)
    }

    /// Шов headless-прогона: висит ли вопрос перезаписи занятого слота (`mm_resaving`).
    #[doc(hidden)]
    #[must_use]
    pub fn debug_save_question_pending(&self) -> bool {
        self.resave_question.is_some() && self.question.is_some()
    }

    /// Шов headless-прогона: строка `str_res` уровня — для сообщений, которые тест
    /// ищет в ленте по НАСТОЯЩЕЙ локализованной строке, а не по жесткому литералу.
    #[doc(hidden)]
    #[must_use]
    pub fn debug_str_res(&self, key: &str) -> String {
        self.strings.get(key).to_owned()
    }

    // `R9`: для «sandbox board <пассажир> <носитель>» шов УЖЕ ЕСТЬ —
    // [`Self::debug_board_carrier`] (заведён задачей `N2`, порядок аргументов там
    // `(carrier, passenger)`); второй не заводится, DSL зовёт его.

    /// `R9` шов headless-прогона: гексы зон выхода текущей карты — «dump exits» и
    /// «sandbox teleport_exit». Тот же пересчёт [`CrossingPoints::from_grid`], что у
    /// [`Self::open_exit_slots`] (`[ДИЗ]` `Joint`-маски клеток); номер слота — 1..=8, тот же,
    /// что задаёт вопрос выхода.
    #[doc(hidden)]
    #[must_use]
    pub fn debug_exit_hexes(&self) -> Vec<(u8, Vec<usize>)> {
        let Some(grid) = self.grid.as_ref() else {
            return Vec::new();
        };
        let points = CrossingPoints::from_grid(grid);
        points
            .numbers()
            .map(|slot| (slot, points.hexes(slot).to_vec()))
            .collect()
    }

    /// `R9` шов headless-прогона: переписать КОМАНДУ тела — «sandbox team». Слово
    /// переписывается той же операцией, которой оригинал вербует (адреса вербовки — в доке
    /// `R5f` выше, где оригинальный перезаписывающий узел процитирован у его
    /// ПОРТ-владельца). ⚠️ Кроме слова шов переписывает и строку
    /// [`PopulationPlacement::team`] — и это НАРОЧНО: у порта слово и строка команды — два
    /// хозяина (запись в `KNOWN_DIVERGENCES`), и половина потребителей (бой по
    /// [`Self::hostile_between`], фильтры sandbox) читает СТРОКУ. Игровой вербовке такое не
    /// нужно, а sandbox-шов — инструмент прогона, не перенос узла; шов и называет оба письма.
    /// ⛔ Адреса оригинала здесь нарочно НЕ цитируются: соответствие «адрес → шов» было бы
    /// ложным (шов — не перенос вербовки), а цитата завела бы запись без вызывающих.
    #[doc(hidden)]
    pub fn debug_set_body_team(&mut self, number: usize, team: u8) -> bool {
        if self.entities.entry(number).is_none() {
            return false;
        }
        self.entities.set_team(number, team);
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

    /// `R9` шов headless-прогона: вернуть тело НА КАРТУ — «sandbox unboard <имя>».
    /// Гасит поле «носитель» и бит места `0x20000` ([`Registry::set_place_in_carrier`], пара
    /// взаимоисключающих битов — писатель пары процитирован у [`Self::board_carrier`]), даже
    /// если поле «носитель» уже пусто: приёмочный сценарий встречает пассажира, чей носитель
    /// не переехал, а бит места при переезде пережил.
    #[doc(hidden)]
    pub fn debug_leave_carrier(&mut self, number: usize) -> bool {
        if self.try_body(number).is_none() {
            return false;
        }
        if self.carrier_of(number).is_some() {
            self.leave_any_carrier(number);
        } else {
            // Поля «носитель» нет, а бит места мог пережить переезд -- гасим в лоб.
            self.entities.set_place_in_carrier(number, false);
        }
        true
    }

    /// `R9` шов headless-прогона: живое HP тела ([`PopulationPlacement::health`]) —
    /// «sandbox hp <имя> <n>». Пишет ТОЛЬКО текущее значение, максимум не трогает; кламп в
    /// `0..=max` — тот же, что у [`crate::logic::health::Health::apply_delta`]. Нужен приёмочному
    /// сценарию: ранить бойца, чтобы ВЫХОД из боя мог показать лечение до полного (что это за
    /// шаг узла и его адреса — в доке [`Self::combat_exit_recalc`], не здесь).
    #[doc(hidden)]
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
