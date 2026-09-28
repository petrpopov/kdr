//! The boot plan and menu-transition rules — pure logic for the port's boot branching.
//!
//! ⭐ Аудит §B (docs/archive/audit/2026-09-28-port-vs-original-audit.md): у оригинала ветвление
//! бута НЕ ЧИТАЕТ флаги — их проверка `sub_43D2D0` = `xor al,al; ret` [ДИЗ 0x43D2D0] всегда
//! отвечает «нет», так что `sub_46B020` ВСЕГДА играет [pub_logo, mist_logo, intro] и ВСЕГДА
//! уходит в меню. Уважение `-nointro`/`-nofilms`/`-level`/`-load` здесь — осознанное удобство
//! порта (решение владельца 2026-09-28), а не верность оригиналу. Kept side-effect-free so it
//! is unit- and oracle-testable.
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
///
/// In the original these are not actions but small ints: a form's slot 41 maps the pressed
/// button's NAME to a code `1..5` stored at form `+84`, and the menu-state handler maps that code
/// to the name of the next form.  `MainMenu`'s slot 41 `sub_476B40` is disassembled, down to the
/// `strcmp` literal each code compares against, and feeds `sub_47A5E0`; `GameMenu`'s slot 41
/// `sub_4769C0` feeding `sub_47A1F0` is recon's INFERENCE from the same shape, not disassembled.
/// See `docs/audit/recon-menu-graph.md` §1.1, §2.2.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuAction {
    /// `MainMenu`'s `game` button (code 1) — opens the `GameMenu` form, it does NOT start a level.
    Game,
    /// `GameMenu`'s `new` button (code 1) — the one that actually starts a game.
    NewGame,
    /// `GameMenu`'s `load` button (code 2).
    Load,
    /// `GameMenu`'s `multiplayer` button (code 3).
    Multiplayer,
    /// `GameMenu`'s `training` button (code 4).
    Training,
    Options,
    Cinematic,
    Credits,
    Exit,
    Back,
}

/// What the menu scene does with an action given the currently-active screen.
///
/// Forms are child widgets of `MenuMgr`, and switching between them is `MenuMgr::SetActiveForm`
/// (`sub_47B240`), always by name.  What IS disassembled is `mov ecx, [ecx+4]` before each of the
/// five calls in `sub_47A5E0` -- i.e. the receiver and the call sites; that `sub_47B240`'s body
/// merely selects one active child, and therefore that no form STACK exists at all, is recon's
/// INFERENCE (`docs/audit/recon-menu-graph.md` §1.6).  `Goto` models that call, which is why
/// "back" here is not a pop but just another `Goto`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transition {
    /// Make the form with this name active (`MenuMgr::SetActiveForm`).  The name doubles as the
    /// base name of the form's `Scripts/interface/<name>.txt` table.
    Goto(&'static str),
    IntoGame,
    /// ⭐ KDR-147 P9 волна 3 (TD-M02): `GameMenu`'s `load` (code 2) opens the SAVE SLOT LIST —
    /// the `LoadingMenu` form (`47A1F0` code-2 branch). Not a `Goto`: the shipped tree has NO
    /// `LoadingMenu.txt` (the form is built in code, per recon's INFERENCE reusing
    /// `OptionsScreen`'s constructor `sub_47CCC0` — `sub_475660`), so there is no table for
    /// [`crate::shell::scenes::MenuScene`]'s data-driven loader to read. The host scene opens
    /// its code-built slot list over the still-active `GameMenu` form instead — which is also
    /// what `47A4F0`'s "return" half needs: a refusal (empty slot, `Wrong save version`) lands
    /// back in `GameMenu`, not in `MainMenu`.
    LoadMenu,
    Quit,
    None,
}

/// The original's menu graph, keyed by the PAIR (active form, pressed button).
///
/// * `MainMenu` — `sub_47A5E0`, jump table `0x47A64C`: game/options/cinematic/credits become
///   `GameMenu`/`OptionsMenu`/`VideoMenu`/`CreditsMenu`.  `exit` calls `sub_4799F0`, which recon
///   read only by call site -- its body was never looked at, so "quit, not a form" is how it is
///   USED, not what it was proven to do.
/// * `GameMenu` — `sub_47A1F0`, which decodes ONLY codes 1, 2 and 5.
/// * `VideoMenu`/`CreditsMenu`/`OptionsMenu` — `sub_479E10`, the "which form finished" router.
///   That its `strcmp` table gives these three no exit logic of their own, so that whatever ends
///   them returns to `MainMenu`, is recon's INFERENCE rather than a disassembled branch.
///
/// Recon: `docs/audit/recon-menu-graph.md` (§1.5, §2.1, §2.2, and §3 for what stayed open).
pub fn next_menu(current: &str, action: MenuAction) -> Transition {
    match (current, action) {
        ("MainMenu", MenuAction::Game) => Transition::Goto("GameMenu"),
        ("MainMenu", MenuAction::Options) => Transition::Goto("OptionsMenu"),
        ("MainMenu", MenuAction::Cinematic) => Transition::Goto("VideoMenu"),
        ("MainMenu", MenuAction::Credits) => Transition::Goto("CreditsMenu"),
        ("MainMenu", MenuAction::Exit) => Transition::Quit,

        ("GameMenu", MenuAction::NewGame) => Transition::IntoGame,
        // ⭐ KDR-147 P9 волна 3: code 2 opens the save-slot list — the `LoadingMenu` form
        // (`47A1F0`'s code-2 branch). The shipped tree ships no `LoadingMenu.txt`; the form is
        // built in code (recon's INFERENCE: it reuses `OptionsScreen`'s constructor
        // `sub_47CCC0` — `sub_475660`), so the host scene raises its own code-built slot list
        // over `GameMenu` — see [`Transition::LoadMenu`] and `shell::scenes`. WHICH panel and
        // load strategy the original's own list shows stays UNRESOLVED (`sub_47A4F0`'s branch
        // was never examined, `recon-menu-graph.md` §1.3/§3); the port shows the load list,
        // which is what the button says.
        ("GameMenu", MenuAction::Load) => Transition::LoadMenu,
        // Codes 3 and 4 fall through `sub_47A1F0`'s `sub eax,3 / jne` into an empty return: the
        // ORIGINAL does nothing for these two either, so this `None` is faithful and not a port
        // shortcut.  Both must stay real buttons -- see `shell::scenes::action_for`.
        ("GameMenu", MenuAction::Multiplayer | MenuAction::Training) => Transition::None,
        ("GameMenu", MenuAction::Back) => Transition::Goto("MainMenu"),

        ("VideoMenu" | "CreditsMenu" | "OptionsMenu", MenuAction::Back) => {
            Transition::Goto("MainMenu")
        }

        _ => Transition::None,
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
    /// `sub_47A5E0`'s jump table `0x47A64C`, all five codes.
    #[test]
    fn main_menu_maps_all_five_codes() {
        assert_eq!(
            next_menu("MainMenu", MenuAction::Game),
            Transition::Goto("GameMenu")
        );
        assert_eq!(
            next_menu("MainMenu", MenuAction::Options),
            Transition::Goto("OptionsMenu")
        );
        assert_eq!(
            next_menu("MainMenu", MenuAction::Cinematic),
            Transition::Goto("VideoMenu")
        );
        assert_eq!(
            next_menu("MainMenu", MenuAction::Credits),
            Transition::Goto("CreditsMenu")
        );
        assert_eq!(next_menu("MainMenu", MenuAction::Exit), Transition::Quit);
    }

    /// `sub_47A1F0` decodes codes 1, 2 and 5 only; 3 and 4 hit `sub eax,3 / jne` and return.
    #[test]
    fn game_menu_starts_a_game_loads_and_leaves_three_buttons_inert() {
        assert_eq!(
            next_menu("GameMenu", MenuAction::NewGame),
            Transition::IntoGame
        );
        assert_eq!(
            next_menu("GameMenu", MenuAction::Back),
            Transition::Goto("MainMenu")
        );
        // ⭐ KDR-147 P9 волна 3: code 2 is the save-slot list, not `None` any more.
        assert_eq!(
            next_menu("GameMenu", MenuAction::Load),
            Transition::LoadMenu
        );
        assert_eq!(
            next_menu("GameMenu", MenuAction::Multiplayer),
            Transition::None
        );
        assert_eq!(
            next_menu("GameMenu", MenuAction::Training),
            Transition::None
        );
        // Rejected hypothesis: "multiplayer must lead somewhere, probably into a game".
        assert_ne!(
            next_menu("GameMenu", MenuAction::Multiplayer),
            Transition::IntoGame
        );
    }

    /// `sub_479E10`: these three forms have no exit logic of their own.
    #[test]
    fn leaf_forms_all_return_to_main_menu() {
        assert_eq!(
            next_menu("VideoMenu", MenuAction::Back),
            Transition::Goto("MainMenu")
        );
        assert_eq!(
            next_menu("CreditsMenu", MenuAction::Back),
            Transition::Goto("MainMenu")
        );
        assert_eq!(
            next_menu("OptionsMenu", MenuAction::Back),
            Transition::Goto("MainMenu")
        );
    }

    #[test]
    fn the_active_form_decides_not_the_action_alone() {
        // `game` exists only on MainMenu; on GameMenu the same action means nothing.
        assert_eq!(next_menu("GameMenu", MenuAction::Game), Transition::None);
        // ...and on MainMenu it opens a form rather than starting a level, which is the whole
        // point of GameMenu existing (the port used to route `game` straight into the game).
        assert_ne!(
            next_menu("MainMenu", MenuAction::Game),
            Transition::IntoGame
        );
        // Symmetrically, `new` belongs to GameMenu only.
        assert_eq!(next_menu("MainMenu", MenuAction::NewGame), Transition::None);
    }

    #[test]
    fn unknown_form_does_nothing() {
        assert_eq!(next_menu("Nonesuch", MenuAction::Back), Transition::None);
    }
}
