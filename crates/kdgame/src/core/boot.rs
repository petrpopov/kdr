//! The boot plan and menu-transition rules — pure logic mirroring kdgame.exe's boot branching
//! (sub_46B020: play [pub_logo, mist_logo, intro] unless -nointro/-nofilms; then if -level/-load →
//! into game else → main menu). Kept side-effect-free so it is unit- and oracle-testable.
use crate::core::cli::LaunchOptions;

/// Faithful film sequence (logical names; the shell maps name → transcoded file).
pub const FILM_SEQUENCE: [&str; 3] = ["pub_logo", "mist_logo", "intro"];

/// The requested game-entry target.  Save-game restoration remains deliberately distinct from a
/// normal direct level: M8 owns its implementation and must never be mistaken for a loaded map.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GameRoute {
    DirectLevel(String),
    DeferredLoad(String),
}

impl GameRoute {
    #[must_use]
    pub fn diagnostic(&self) -> String {
        match self {
            Self::DirectLevel(level) => format!("level {level:?} could not be loaded"),
            Self::DeferredLoad(save) => format!("save loading (-load {save}) is deferred to M8"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    MainMenu,
    IntoGame(GameRoute),
}

#[derive(Clone, Debug, PartialEq)]
pub struct BootPlan {
    pub films: Vec<&'static str>,
    pub route: Route,
}

impl BootPlan {
    pub fn from(o: &LaunchOptions) -> BootPlan {
        let films = if o.no_intro || o.no_films {
            Vec::new()
        } else {
            FILM_SEQUENCE.to_vec()
        };
        let route = if let Some(level) = &o.level {
            Route::IntoGame(GameRoute::DirectLevel(level.clone()))
        } else if let Some(save) = &o.load {
            Route::IntoGame(GameRoute::DeferredLoad(save.clone()))
        } else {
            Route::MainMenu
        };
        BootPlan { films, route }
    }
}

/// Actions a menu button can fire (bound by widget `name` in the shell).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuAction {
    NewGame,
    Options,
    Cinematic,
    Credits,
    Exit,
    Back,
}

/// What the menu scene does with an action given the currently-active screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transition {
    Push(&'static str), // push a sub-screen by interface-file base name
    Pop,
    IntoGame,
    Quit,
    None,
}

/// Milestone-1 menu graph. `NewGame` routes into the game (a stub in the shell for now).
pub fn next_menu(_current: &str, action: MenuAction) -> Transition {
    match action {
        MenuAction::NewGame => Transition::IntoGame,
        MenuAction::Options => Transition::Push("OptionsMenu"),
        MenuAction::Cinematic => Transition::Push("VideoMenu"),
        MenuAction::Credits => Transition::Push("CreditsMenu"),
        MenuAction::Exit => Transition::Quit,
        MenuAction::Back => Transition::Pop,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::cli::LaunchOptions;
    fn opts() -> LaunchOptions {
        LaunchOptions::default()
    }

    #[test]
    fn films_play_in_faithful_order_by_default() {
        let p = BootPlan::from(&opts());
        assert_eq!(p.films, vec!["pub_logo", "mist_logo", "intro"]);
    }
    #[test]
    fn nointro_skips_films() {
        let mut o = opts();
        o.no_intro = true;
        assert!(BootPlan::from(&o).films.is_empty());
    }
    #[test]
    fn nofilms_skips_films() {
        let mut o = opts();
        o.no_films = true;
        assert!(BootPlan::from(&o).films.is_empty());
    }
    #[test]
    fn level_or_load_routes_into_game() {
        let mut o = opts();
        o.level = Some("h_house".into());
        assert_eq!(
            BootPlan::from(&o).route,
            Route::IntoGame(GameRoute::DirectLevel("h_house".into()))
        );
        let mut o2 = opts();
        o2.load = Some("s1".into());
        assert_eq!(
            BootPlan::from(&o2).route,
            Route::IntoGame(GameRoute::DeferredLoad("s1".into()))
        );
    }
    #[test]
    fn default_routes_to_menu() {
        assert_eq!(BootPlan::from(&opts()).route, Route::MainMenu);
    }
    #[test]
    fn menu_actions_transition() {
        assert_eq!(
            next_menu("MainMenu", MenuAction::Options),
            Transition::Push("OptionsMenu")
        );
        assert_eq!(
            next_menu("MainMenu", MenuAction::Credits),
            Transition::Push("CreditsMenu")
        );
        assert_eq!(next_menu("OptionsMenu", MenuAction::Back), Transition::Pop);
        assert_eq!(next_menu("MainMenu", MenuAction::Exit), Transition::Quit);
        assert_eq!(
            next_menu("MainMenu", MenuAction::NewGame),
            Transition::IntoGame
        );
    }
}
