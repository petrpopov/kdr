//! Список роликов в меню: запуск ролика, выбор строки, вход по ролику.

use super::*;
use crate::level::assets::LevelAssets;

impl MenuScene {
    /// Отдаёт одно событие ввода диалогу списка роликов, если он открыт; `None` — «не потребляет».
    ///
    /// В отличие от [`Self::pump_options`], клавиши сюда ВХОДЯТ: слот 34 (`onKey`) у `VideoMenuImp`
    /// СВОЙ (`sub_476E90`), у `Dialog` `sub_45CF30` `[ДИЗ vtables `0x687D24` слот 34 против
    /// `Dialog`'s `0x684F54`]`; пять клавиш — в доке
    /// [`crate::shell::video_menu::VideoMenuImpView::on_key`]. Не противоречит замечанию про
    /// `VideoMenu` в [`Self::on_event`]: там слот 37 (покадровый тик) самой ФОРМЫ, унаследованный и
    /// пустой. Ключ реестра диалог не трогает (ни `ok`, ни `cancel`): замок `registry()` не
    /// берётся.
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
            // `repeat: false` — оригинал опрашивает массив ФРОНТА («нажата с прошлого опроса»), так что одно физическое нажатие — одно действие, сколько бы клавишу ни держали.
            UiEvent::Key {
                code,
                state: UiElementState::Pressed,
                repeat: false,
            } => self.video.as_mut()?.on_key(code),
            _ => return None,
        };
        Some(match outcome {
            // ≙ `VideoMenu::VMIObserver::slot1` (`sub_476E30`) = `form->slot7()->slot12(form)`, который `sub_479E10` безусловно уводит на `MainMenu` — тот же край, что у титров.
            VideoOutcome::Close => self.act(MenuAction::Back),
            VideoOutcome::Redraw => SceneCmd::Redraw,
            VideoOutcome::Idle => SceneCmd::Continue,
            VideoOutcome::Play(file) => self.play_film(&file),
        })
    }

    /// ≙ `sub_46AF10(имя)`: поставить ролик в очередь проигрывателя и вернуться СЮДА ЖЕ.
    ///
    /// ОТСТУПЛЕНИЕ: оригинал играет `.bik` через Bink; порт — только офлайн-перекодированные
    /// `.h264` рядом (`Assets::film`); без перекодировки `ok` ничего не делает (вместо чёрного
    /// экрана): дефект конвейера данных (появится `episode1.h264` — заиграет без правки кода). Бит
    /// `game.movies` взводится ЗДЕСЬ, до попытки открыть файл ≙ верхний цикл `sub_46BCE0`, куда
    /// `sub_46AF10` входит первым ([`crate::logic::movies::mark_watched`]); пометка в
    /// проигрывателе, не в вызывающем (четвёртому месту не вспоминать маску). ≙ `47B240` не
    /// заменяет объекты: проигрыватель оригинала — вложенный цикл внутри вызова из ЖИВУЩЕГО
    /// диалога, управление возвращается в тот же `VideoMenuImp` с той же строкой. Прежний
    /// `MenuScene::open(.., "VideoMenu", ..)` на возврат терял строку и паркованные диалоги и
    /// заново исполнял жизненный цикл музыки; теперь плёнка — оверлей ([`FilmScene::overlay`]) НАД
    /// сценой: [`Self::tick`] тикает её, [`Self::on_event`] отдаёт ей ввод, [`Self::render`] кладёт
    /// кадр поверх, `load_active` не зовётся.
    pub(super) fn play_film(&mut self, file: &str) -> SceneCmd {
        crate::logic::movies::mark_watched([file]);
        let stem = file
            .strip_suffix(".bik")
            .or_else(|| file.strip_suffix(".BIK"))
            .unwrap_or(file);
        let Some(source) = Openh264Source::open(&self.assets.film(stem)) else {
            // Оригинал бросает исключение `mainmenu_no_film` (`sub_46BCE0` → `sub_5230E0` → CasusImprovisus); порт показывает карточку с той же локализованной строкой и ждёт Space/Esc — не падение (решение владельца).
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

    /// Шов headless-прогона: играет ли сейчас полноэкранный ролик видеотеки. Приёмка мерит им, что `ok` поднял оверлей, а не переключил сцену.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn film_playing(&self) -> bool {
        self.film.is_some()
    }

    /// Шов headless-прогона: выбранная строка списка роликов — то, что обязано пережить проигрывание и возврат.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn film_list_selection(&self) -> Option<usize> {
        self.video.as_ref().map(VideoMenuImpView::selected)
    }

    /// ≙ `sub_477A90`, `0x477B4C..0x477BB8`: ролик `episode1.bik` перед НОВОЙ игрой.
    ///
    /// Ctor `Internal` (меню → игра) читает `MenuMgr::ic_LoadLevelModifier`; если уровень совпал со
    /// стартовым (`stricmp` с глобалом из `scripts/startlevel.txt`, `sub_478300`), крутит
    /// `episode1.bik` через `sub_4028F0()` + `sub_46AF10("episode1.bik")`, и лишь ПОТОМ строит
    /// `GameScreen`/`LoadingScreen`: ролик, затем [`LoadingScene`]; условие —
    /// [`crate::logic::movies::plays_on_entering`]. Переход между картами
    /// (`GameScene::go_through_exit`) сюда не заходит, ролика нет (устройство оригинала).
    /// `sub_4028F0` — ленивый геттер синглтона `Interface` (`operator new(8)` -> `sub_46A720`,
    /// vtable `Interface::`vftable`` `0x6862DC`, поле `{0, 1.0f}`) `[ВЫВ по псевдокоду
    /// 0x4028F0/0x46A720]`: «поднять видеоподсистему», наблюдаемого поведения нет. Дефект данных:
    /// `ls <KDR_GAME_DIR>/Video/` `{ДАН}` — `episode1.bik` (63.7 МБ) есть, `episode1.h264` нет
    /// (перекодированы три стартовые заставки): без файла загрузка идёт без ролика, подставлять
    /// другой ролик нельзя.
    pub(super) fn entry_film(&self, requested_level: &str, target: SceneNode) -> SceneNode {
        let Ok(start_level) = self.assets.start_level() else {
            return target;
        };
        if !crate::logic::movies::plays_on_entering(requested_level, &start_level) {
            return target;
        }
        // `-nofilms`: ролик входа в новую игру пропущен (и непросмотренным остаётся: плеер не звали).
        if crate::logic::movies::skip_story_films() {
            return target;
        }
        // ≙ `sub_46AF10(имя)` -> `sub_46BCE0`: сперва пометка, потом открытие файла. Порядок важен — см. [`crate::logic::movies::mark_watched`], следствие 2.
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
                // Документированный дефект данных (см. док функции): `episode1.h264` в поставке НЕТ, и показывать «Вставьте диск Б» на КАЖДОЙ новой игре до появления перекодировки хуже молчаливого пропуска — оригинал этот файл ИМЕЛ, его исключение `mainmenu_no_film` стреляло по-настоящему отсутствующему диску. Карточка ошибки живёт там, где отсутствие ненормально: бут-заставки и видеотека.
                eprintln!(
                    "kdr: нет перекодированного ролика Video/{stem}.h264 -- новая игра начинается без него"
                );
                target
            }
        }
    }
}
