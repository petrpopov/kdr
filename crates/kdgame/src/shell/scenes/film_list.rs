//! Список роликов в меню: запуск ролика, выбор строки, вход по ролику.

use super::*;

impl MenuScene {
    /// Feed one input event to the film-list dialog, if it is open.
    ///
    /// `None` means "the dialog does not consume this event".
    ///
    /// В отличие от [`Self::pump_options`], клавиши сюда ВХОДЯТ, и это не вольность: слот 34
    /// (`onKey`) у `VideoMenuImp` СВОЙ (`sub_476E90`), тогда как `Dialog` держит там `sub_45CF30`
    /// `[ДИЗ vtables `0x687D24` слот 34 против `Dialog`'s `0x684F54`]`. Пять клавиш и их адреса
    /// разобраны в доке [`crate::shell::video_menu::VideoMenuImpView::on_key`].
    ///
    /// ⚠️ Это НЕ противоречит соседнему замечанию про `VideoMenu` в [`Self::on_event`]: там речь о
    /// слоте 37 (покадровый тик) самой ФОРМЫ, который у неё унаследованный и пустой.
    ///
    /// Ключ реестра диалог не трогает вовсе — ни на `ok`, ни на `cancel`, — поэтому, в отличие от
    /// настроек, замок`registry()` здесь не берётся ни разу.
    pub(super) fn pump_video(&mut self, event: UiEvent) -> Option<SceneCmd> {
        let outcome = match event {
            UiEvent::MouseMove { x, y } => {
                let down = self.mouse_down;
                self.mouse = (x, y);
                self.video.as_mut()?.on_mouse_move(x, y, down)
            }
            UiEvent::MouseDown => {
                let (x, y) = self.mouse;
                let doubled = self.double_click_now;
                self.video.as_mut()?.on_mouse_down(x, y, doubled)
            }
            UiEvent::MouseUp => {
                let (x, y) = self.mouse;
                self.video.as_mut()?.on_mouse_up(x, y)
            }
            UiEvent::Focused(false) => {
                let (x, y) = self.mouse;
                self.video.as_mut()?.on_focus_lost(x, y)
            }
            // `repeat: false` — оригинал опрашивает массив ФРОНТА («нажата с прошлого опроса»,
            // `docs/audit/recon-keyboard-bindings.md` §1), так что одно физическое нажатие — одно
            // действие, сколько бы клавишу ни держали.
            UiEvent::Key {
                code,
                state: UiElementState::Pressed,
                repeat: false,
            } => self.video.as_mut()?.on_key(code),
            _ => return None,
        };
        Some(match outcome {
            // ≙ `VideoMenu::VMIObserver::slot1` (`sub_476E30`) = `form->slot7()->slot12(form)`,
            // который `sub_479E10` безусловно уводит на `MainMenu` — тот же край, что у титров.
            VideoOutcome::Close => self.act(MenuAction::Back),
            VideoOutcome::Redraw => SceneCmd::Redraw,
            VideoOutcome::Idle => SceneCmd::Continue,
            VideoOutcome::Play(file) => self.play_film(&file),
        })
    }

    /// ≙ `sub_46AF10(имя)`: поставить ролик в очередь проигрывателя и вернуться СЮДА ЖЕ.
    ///
    /// ⚠️ **Отступление порта, названное явно.** Оригинал играет шипнутый `.bik` через Bink; порт
    /// умеет только офлайн-перекодированные `.h264` рядом с ним (`Assets::film`). Для записей без
    /// перекодировки `ok` не делает ничего — вместо чёрного экрана на месте ролика. Это **дефект
    /// конвейера данных**, а не решение о поведении: появится `episode1.h264` — заиграет и он, без
    /// правки кода.
    ///
    /// Бит `game.movies` взводится ЗДЕСЬ, до всякой попытки открыть файл — ≙ верхний цикл
    /// `sub_46BCE0`, куда `sub_46AF10` входит первым делом
    /// ([`crate::logic::movies::mark_watched`]). Со стороны меню он и так уже стоял (иначе строки
    /// в списке не было бы), но пометка сидит в проигрывателе, а не в вызывающем, и порт держит
    /// её там же — тогда четвёртому месту проигрывания не придётся вспоминать про маску.
    ///
    /// **≙ `47B240` не заменяет объекты.** Оригинальный проигрыватель — вложенный цикл
    /// внутри вызова из ЖИВУЩЕГО диалога: по выходе управление продолжается в том же
    /// `VideoMenuImp` с той же строкой выбора. Порт раньше строил на возврат НОВЫЙ
    /// `MenuScene::open(.., "VideoMenu", ..)`: выбранная строка и паркованные дочерние диалоги
    /// терялись, а жизненный цикл музыки оболочки исполнялся заново. Теперь плёнка поднимается
    /// оверлеем ([`FilmScene::overlay`]) НАД этой сценой: [`Self::tick`] тикает только её,
    /// [`Self::on_event`] отдаёт ей весь ввод (политика TD-V01), [`Self::render`] кладёт её кадр
    /// поверх всего, а `load_active` не вызывается вовсе — ни строка, ни тема меню не трогаются.
    pub(super) fn play_film(&mut self, file: &str) -> SceneCmd {
        crate::logic::movies::mark_watched([file]);
        let stem = file
            .strip_suffix(".bik")
            .or_else(|| file.strip_suffix(".BIK"))
            .unwrap_or(file);
        let Some(source) = Openh264Source::open(&self.assets.film(stem)) else {
            // §A10 (п. R4): оригинал бросает исключение `mainmenu_no_film`
            // (`sub_46BCE0` → `sub_5230E0` → CasusImprovisus); порт показывает карточку с той
            // же локализованной строкой и ждёт Space/Esc — не падение (решение владельца).
            eprintln!("kdr: нет перекодированного ролика для {file}");
            self.film = Some(FilmScene::overlay(vec![FilmClip::error_card(
                self.strings.get("mainmenu_no_film").to_owned(),
                stem,
                crate::shell::loading_screen::load_font(
                    &self.assets,
                    crate::shell::loading_screen::TITLE_FONT,
                ),
            )]));
            return SceneCmd::Redraw;
        };
        self.film = Some(FilmScene::overlay(vec![FilmClip::playing(
            Box::new(source),
            Some(self.assets.film_audio(stem)),
        )]));
        SceneCmd::Redraw
    }

    /// Шов headless-прогона: играет ли сейчас полноэкранный ролик видеотеки.
    /// Приёмка мерит им, что `ok` поднял оверлей, а не переключил сцену.
    #[must_use]
    pub fn film_playing(&self) -> bool {
        self.film.is_some()
    }

    /// Шов headless-прогона: выбранная строка списка роликов — то, что обязан
    /// пережить проигрывание и возврат.
    #[must_use]
    pub fn film_list_selection(&self) -> Option<usize> {
        self.video.as_ref().map(VideoMenuImpView::selected)
    }

    /// ≙ `sub_477A90`, `0x477B4C..0x477BB8`: ролик `episode1.bik` перед входом в НОВУЮ игру.
    ///
    /// Ctor состояния `Internal` (переход «меню → игра») читает почтовый ящик
    /// `MenuMgr::ic_LoadLevelModifier`, и если запрошенный уровень совпал со стартовым
    /// (`stricmp` с глобалом, который `sub_478300` наполнил из `scripts/startlevel.txt`) — крутит
    /// `episode1.bik` через `sub_4028F0()` + `sub_46AF10("episode1.bik")`, и лишь ПОТОМ строит
    /// `GameScreen`/`LoadingScreen`. Отсюда и порядок здесь: ролик, затем [`LoadingScene`].
    /// Условие целиком разобрано в [`crate::logic::movies::plays_on_entering`].
    ///
    /// ⇒ переход между картами кампании (`GameScene::go_through_exit`) сюда не заходит вовсе, и
    /// ролика там нет — это устройство оригинала, а не упрощение порта.
    ///
    /// `sub_4028F0` — ленивый геттер синглтона `Interface` (`operator new(8)` -> `sub_46A720`,
    /// vtable `Interface::`vftable`` `0x6862DC`; поле объекта — пара `{0, 1.0f}`)
    /// `[ВЫВ по псевдокоду 0x4028F0/0x46A720]`. Наблюдаемого поведения у него нет — это «поднять
    /// видеоподсистему, если она ещё не поднята», — и переносить в порт из него нечего.
    ///
    /// ⚠️ **Дефект данных, а не кода:** `ls <KDR_GAME_DIR>/Video/`
    /// `[ДАН]` показывает `episode1.bik` (63.7 МБ) и НЕ показывает `episode1.h264` — офлайн
    /// перекодированы только три стартовые заставки. Пока файла нет, эта функция честно уходит на
    /// загрузку без ролика; появится `Video/episode1.h264` — ролик заиграет без правки кода.
    /// Подставлять на его место другой ролик нельзя.
    pub(super) fn entry_film(&self, requested_level: &str, target: SceneNode) -> SceneNode {
        let Ok(start_level) = self.assets.start_level() else {
            return target;
        };
        if !crate::logic::movies::plays_on_entering(requested_level, &start_level) {
            return target;
        }
        // ≙ `sub_46AF10(имя)` -> `sub_46BCE0`: сперва пометка, потом открытие файла. Порядок
        // важен -- см. [`crate::logic::movies::mark_watched`], следствие 2.
        crate::logic::movies::mark_watched([crate::logic::movies::NEW_GAME_FILM]);
        let stem = crate::logic::movies::NEW_GAME_FILM
            .strip_suffix(".bik")
            .unwrap_or(crate::logic::movies::NEW_GAME_FILM);
        match Openh264Source::open(&self.assets.film(stem)) {
            Some(source) => SceneNode::Canvas(Box::new(FilmScene::from_clips(
                vec![FilmClip::playing(
                    Box::new(source),
                    Some(self.assets.film_audio(stem)),
                )],
                target,
            ))),
            None => {
                // ⛔ Документированный ДЕФЕКТ ДАННЫХ (см. док функции): `episode1.h264` в
                // поставке НЕТ, и показывать «Вставьте диск Б» на КАЖДОЙ новой игре до
                // появления перекодировки хуже молчаливого пропуска — оригинал этот файл
                // ИМЕЛ, его `mainmenu_no_film`-исключение стреляло по-настоящему
                // отсутствующему диску. Карточка ошибки §A10 живёт там, где отсутствие
                // ненормально: бут-заставки и видеотека.
                eprintln!(
                    "kdr: нет перекодированного ролика Video/{stem}.h264 -- новая игра начинается без него"
                );
                target
            }
        }
    }
}
