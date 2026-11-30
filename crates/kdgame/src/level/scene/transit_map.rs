//! Карта-заглушка смены эпизода: ролик ДО загрузки, сама заглушка не грузится.
//!
//! `{ДАН}` смена эпизода в данных идёт через карту-заглушку: выход из `cityhall` ведёт в
//! `lift_temp`, у которой единственное дело — триггер `go_highcity = context(lift_temp,0) :
//! movie(episode2,lift)` (`__sys.act`); так же `hall_temp` → `episode3` → `hall`. Все материалы
//! заглушек пустые (`lift_temp.shader`: `Name { }`, ни одного `map`), окружение
//! `shaders.sys/environment/black`.
//!
//! Решение порта (у оригинала такого шага нет, владелец 2026-10-16): игрок видит «ход отдан →
//! ролик → одна загрузка → новая карта». Буквальный путь давал загрузку заглушки, ~0.7 с её
//! кадров, ролик и вторую загрузку. Заглушка не грузится вовсе: `{ДАН}` кроме этого триггера на
//! `lift_temp`/`hall_temp` в сценариях не ссылается ничто (ни `context`, ни `on_leave_level`);
//! всё, что срабатывает на ней (`reset_all_angry`, `inc_nturns` — по `nturns`, на любой карте),
//! срабатывает и на следующей; эпизод (стирание `levels.dat`) — колонка следующей карты. От
//! заглушки берётся одно — точка высадки: `levels.txt` объявляет вход в `lift` из `lift_temp`
//! (точка 4) и в `hall` из `hall_temp` (точка 1), поэтому отряд прибывает «из заглушки».
//!
//! Отличие от буквального пути — счётчик ходов: заглушка не входит в списки `clear_nturns_*`, и
//! через неё отряд приезжал на `lift` с `nturns = 1` (на `lift` не срабатывали `reset_all_angry` и
//! `clear_prison_enter`, а `lift_mhdoor_open` открывалась ходом раньше). Напрямую `lift` получает
//! обычный вход с `nturns = 0`, как любая карта.

use crate::level::assets::LevelAssets;
use crate::level::scene::*;

/// Как отряд уходит со старой карты, пока перед заглушкой играет ролик.
pub(in crate::level::scene) enum TransitDeparture {
    /// Конец хода на зоне выхода — [`GameScene::go_through_exit`].
    Exit(u8),
    /// Скриптовый `level(X)` — [`GameScene::go_to_named_level`].
    Named(String),
}

/// Что делать с назначением ухода — [`GameScene::transit_step`].
pub(in crate::level::scene) enum TransitStep {
    /// Обычная карта: грузить её.
    Plain,
    /// Заглушка, её ролик поднят над ЭТОЙ картой: уход — после него.
    Deferred,
    /// Заглушка, ролик уже показан (или выключен): ехать сразу на `next`, точка высадки — как «из заглушки».
    Skip { next: String },
}

impl GameScene {
    /// Ролик и конечная карта заглушки, без запуска ролика. Один разбор для
    /// подтверждения выхода и самого переезда.
    pub(in crate::level::scene) fn transit_route(
        &self,
        destination: &str,
    ) -> Option<(String, String)> {
        let assets = &self.level.assets;
        crate::logic::pol::runtime::with(assets, |campaign| {
            campaign.registry().transit_film(destination)
        })
        .filter(|(_, next)| assets.has_level(next))
    }

    /// Разобрать назначение `destination`: обычная карта, заглушка с роликом впереди или заглушка,
    /// которую пора перешагнуть ([`crate::logic::pol::registry::Registry::transit_film`]).
    /// Следующая карта, не поставленная в данных, превращает заглушку в обычную карту.
    pub(in crate::level::scene) fn transit_step(
        &mut self,
        destination: &str,
        departure: TransitDeparture,
    ) -> TransitStep {
        let Some((film, next)) = self.transit_route(destination) else {
            return TransitStep::Plain;
        };
        let shown = self
            .shell
            .prefilmed
            .as_deref()
            .is_some_and(|shown| shown.eq_ignore_ascii_case(&film));
        if !shown && self.raise_transit_film(&film) {
            self.shell.transit_departure = Some(departure);
            return TransitStep::Deferred;
        }
        eprintln!(
            "kdrport level {}: заглушка {destination} не грузится -> сразу {next}",
            self.level.name
        );
        TransitStep::Skip { next }
    }

    /// Поднять ролик заглушки над этой картой. `false` — ролика не будет (`-nofilms` или файл не
    /// открылся): переход из-за ролика не держим.
    fn raise_transit_film(&mut self, film: &str) -> bool {
        self.shell.prefilmed = Some(film.to_owned());
        if crate::logic::movies::skip_story_films() {
            return false;
        }
        if let Err(error) = self.raise_story_film(film) {
            eprintln!(
                "kdrport level {}: {error}; переход без ролика",
                self.level.name
            );
            return false;
        }
        eprintln!(
            "kdrport level {}: movie({film}) -- ролик заглушки над уходящей картой, загрузка после него",
            self.level.name
        );
        true
    }

    /// Ролик перед заглушкой кончился: уйти так, как просили до него. Тема старой карты не
    /// возвращается и кадр её логики не идёт — отряд уже уходит.
    pub(in crate::level::scene) fn depart_after_transit_film(
        &mut self,
        departure: TransitDeparture,
        present: Option<&mut (dyn Presenter + '_)>,
    ) -> SceneCmd {
        match departure {
            TransitDeparture::Exit(slot) => self.go_through_exit(slot, present),
            TransitDeparture::Named(destination) => self.go_to_named_level(&destination, present),
        }
    }

    /// Поднять полноэкранный сюжетный ролик `name` над уровнем: пометка просмотренности, тема
    /// уровня глохнет, плёнка — оверлей [`ShellState::movie`]. Общая половина `movie()`
    /// ([`crate::logic::pol::world::ScriptWorld::play_movie`]) и ролика перед заглушкой. `Err` —
    /// ролик не открылся (текст для журнала).
    pub(in crate::level::scene) fn raise_story_film(&mut self, name: &str) -> Result<(), String> {
        // ≙ верхний цикл `sub_46BCE0`: пометка просмотренности — до открытия файла, из КОПИИ имени с расширением, как в таблице роликов (`episode2.bik`).
        crate::logic::movies::mark_watched([format!("{name}.bik")]);
        let Some(source) = crate::data::clip::ClipSource::open_film(&self.level.assets, name)
        else {
            return Err(format!("movie({name}): ролик {name}.bik не открылся"));
        };
        // Тема уровня глохнет на время плёнки (`stop_theme`) + знание плеера о перерыве, чтобы после фильма она вернулась.
        crate::sound_with(|sound| sound.stop_theme());
        self.audio.music.film_cut_theme();
        self.shell.movie = Some(FilmScene::overlay(vec![FilmClip::from_film(
            source,
            &self.level.assets,
            name,
        )]));
        Ok(())
    }
}

/// Собрать карту прибытия под экраном загрузки; вторая половина [`GameScene::arrive_through_exit`]
/// и [`GameScene::arrive_at_named_level`]. Возвращает итог и последний кадр экрана.
pub(in crate::level::scene) fn open_arrival(
    assets: &std::rc::Rc<Assets>,
    destination: &str,
    incoming: Incoming,
    debug: Option<&DebugOptions>,
    system_config: &SystemConfig,
    present: Option<&mut (dyn Presenter + '_)>,
) -> (Result<GameScene, GameLoadError>, Canvas) {
    crate::shell::loading_screen::with_loading_screen_held(
        assets,
        destination,
        present,
        |progress| {
            let mut request = LoadRequest::new(LevelSource::Name(destination))
                .incoming(incoming)
                .config(system_config)
                .progress(progress);
            if let Some(debug) = debug {
                request = request.debug(debug);
            }
            GameScene::open(assets.clone(), request)
        },
    )
}
