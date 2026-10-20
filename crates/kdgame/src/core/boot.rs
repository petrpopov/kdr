//! План загрузки и правила переходов меню — чистая логика ветвления запуска порта.
//!
//! У оригинала ветвление запуска НЕ ЧИТАЕТ флаги: их проверка `sub_43D2D0` = `xor al,al; ret` {ДИЗ 0x43D2D0} всегда отвечает «нет», так что `sub_46B020` ВСЕГДА играет [pub_logo, mist_logo, intro] и ВСЕГДА уходит в меню. Уважение `-nointro`/`-nofilms`/`-level`/`-load` здесь — осознанное удобство порта (решение владельца), а не верность оригиналу. Модуль без побочных эффектов, чтобы его можно было проверять юнит- и оракул-тестами.
use crate::core::cli::LaunchOptions;

/// Последовательность роликов kdgame (логические имена; оболочка отображает имя в файл `Video/<имя>.bik`, `Assets::film`). План берёт заставки игры запуска — `crate::logic::movies::boot_films` (у 1.8 свои).
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub const FILM_SEQUENCE: [&str; 3] = ["pub_logo", "mist_logo", "intro"];

/// Запрошенная цель входа в игру. Восстановление из сейва остаётся намеренно отдельным от обычного прямого уровня: его реализация принадлежит отдельному механизму сейвов, и его нельзя принять за загруженную карту.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GameRoute {
    DirectLevel(String),
    DeferredLoad(String),
}

impl GameRoute {
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn diagnostic(&self) -> String {
        match self {
            Self::DirectLevel(level) => format!("level {level:?} could not be loaded"),
            Self::DeferredLoad(save) => {
                format!("save loading (-load {save}) is not supported at boot yet")
            }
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
    /// `boot_films` — заставки игры (`logic::movies::boot_films`): `core` не знает таблицу роликов.
    pub fn from(o: &LaunchOptions, boot_films: &[&'static str]) -> BootPlan {
        let films = if o.no_intro || o.no_films {
            Vec::new()
        } else {
            boot_films.to_vec()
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

/// Действия, которые может запустить кнопка меню (привязываются по `name` виджета в оболочке).
///
/// У оригинала это не действия, а малые целые: слот 41 формы отображает ИМЯ нажатой кнопки в код `1..5`, сохраняемый в форме по `+84`, а обработчик состояния меню отображает этот код в имя следующей формы. Слот 41 `MainMenu` `sub_476B40` дизассемблирован вплоть до литерала `strcmp`, с которым сравнивается каждый код, и питает `sub_47A5E0`; слот 41 `GameMenu` `sub_4769C0`, питающий `sub_47A1F0`, — ВЫВОД разведки из той же формы, не дизассемблирован.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuAction {
    /// Кнопка `game` у `MainMenu` (код 1) — открывает форму `GameMenu`, уровень НЕ запускает.
    Game,
    /// Кнопка `new` у `GameMenu` (код 1) — единственная, которая реально запускает игру.
    NewGame,
    /// Кнопка `load` у `GameMenu` (код 2).
    Load,
    /// Кнопка `multiplayer` у `GameMenu` (код 3).
    Multiplayer,
    /// Кнопка `training` у `GameMenu` (код 4).
    Training,
    Options,
    Cinematic,
    Credits,
    Exit,
    Back,
}

/// Что сцена меню делает с действием при данном активном экране.
///
/// Формы — дочерние виджеты `MenuMgr`, и переключение между ними — `MenuMgr::SetActiveForm` (`sub_47B240`), всегда по имени. Дизассемблировано `mov ecx, [ecx+4]` перед каждым из пяти вызовов в `sub_47A5E0` — то есть получатель и места вызова; что тело `sub_47B240` лишь выбирает один активный дочерний элемент, а значит, СТЕКА форм нет вовсе, — ВЫВОД разведки. `Goto` моделирует этот вызов, поэтому «назад» здесь — не pop, а просто ещё один `Goto`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transition {
    /// Сделать активной форму с этим именем (`MenuMgr::SetActiveForm`). Имя служит и базовым именем таблицы формы `Scripts/interface/<name>.txt`.
    Goto(&'static str),
    IntoGame,
    /// `load` у `GameMenu` (код 2) открывает СПИСОК СЛОТОВ СОХРАНЕНИЯ — форму `LoadingMenu` (ветка кода 2 в `47A1F0`). Не `Goto`: в поставляемом дереве НЕТ `LoadingMenu.txt` (форма строится в коде, по ВЫВОДУ разведки — повторным использованием конструктора `OptionsScreen` `sub_47CCC0` — `sub_475660`), так что таблицы для data-driven загрузчика [`crate::shell::scenes::MenuScene`] нет. Хост-сцена вместо этого открывает свой построенный в коде список слотов поверх ещё активной формы `GameMenu` — чего требует и половина «возврата» у `47A4F0`: отказ (пустой слот, `Wrong save version`) приземляется обратно в `GameMenu`, а не в `MainMenu`.
    LoadMenu,
    Quit,
    None,
}

/// Граф меню оригинала, ключ — ПАРА (активная форма, нажатая кнопка).
///
/// * `MainMenu` — `sub_47A5E0`, таблица переходов `0x47A64C`: game/options/cinematic/credits становятся `GameMenu`/`OptionsMenu`/`VideoMenu`/`CreditsMenu`. `exit` зовёт `sub_4799F0`, который разведка прочла только по месту вызова, тело не смотрела, поэтому «выход, а не форма» — то, как он ИСПОЛЬЗУЕТСЯ, а не то, что доказано.
/// * `GameMenu` — `sub_47A1F0`, декодирующий ТОЛЬКО коды 1, 2 и 5.
/// * `VideoMenu`/`CreditsMenu`/`OptionsMenu` — `sub_479E10`, маршрутизатор «какая форма закончила». Что его таблица `strcmp` не даёт этим трём собственной логики выхода, так что всё, что их завершает, возвращает в `MainMenu`, — ВЫВОД разведки, а не дизассемблированная ветка.
pub fn next_menu(current: &str, action: MenuAction) -> Transition {
    match (current, action) {
        ("MainMenu", MenuAction::Game) => Transition::Goto("GameMenu"),
        ("MainMenu", MenuAction::Options) => Transition::Goto("OptionsMenu"),
        ("MainMenu", MenuAction::Cinematic) => Transition::Goto("VideoMenu"),
        ("MainMenu", MenuAction::Credits) => Transition::Goto("CreditsMenu"),
        ("MainMenu", MenuAction::Exit) => Transition::Quit,

        ("GameMenu", MenuAction::NewGame) => Transition::IntoGame,
        // Код 2 открывает список слотов — форму `LoadingMenu` (ветка кода 2 в `47A1F0`). Поставляемое дерево `LoadingMenu.txt` не содержит; форма строится в коде (ВЫВОД разведки: переиспользует конструктор `OptionsScreen` `sub_47CCC0` — `sub_475660`), поэтому хост-сцена поднимает свой построенный в коде список слотов поверх `GameMenu` — см. [`Transition::LoadMenu`] и `shell::scenes`. КАКУЮ панель и стратегию загрузки показывает список оригинала — не решено (ветку `sub_47A4F0` никто не разбирал); порт показывает список загрузки, чего и просит кнопка.
        ("GameMenu", MenuAction::Load) => Transition::LoadMenu,
        // Коды 3 и 4 проваливаются через `sub eax,3 / jne` в `sub_47A1F0` в пустой возврат: ОРИГИНАЛ для этих двух тоже ничего не делает, так что этот `None` верен, а не упрощение порта. Обе остаются настоящими кнопками — см. `shell::scenes::action_for`.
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
    const FILMS: [&str; 3] = ["pub_logo", "mist_logo", "intro"];
    use super::*;
    use crate::core::cli::LaunchOptions;
    fn opts() -> LaunchOptions {
        LaunchOptions::default()
    }

    #[test]
    fn films_play_in_faithful_order_by_default() {
        let p = BootPlan::from(&opts(), &FILMS);
        assert_eq!(p.films, vec!["pub_logo", "mist_logo", "intro"]);
    }
    #[test]
    fn nointro_skips_films() {
        let mut o = opts();
        o.no_intro = true;
        assert!(BootPlan::from(&o, &FILMS).films.is_empty());
    }
    #[test]
    fn nofilms_skips_films() {
        let mut o = opts();
        o.no_films = true;
        assert!(BootPlan::from(&o, &FILMS).films.is_empty());
    }
    #[test]
    fn level_or_load_routes_into_game() {
        let mut o = opts();
        o.level = Some("h_house".into());
        assert_eq!(
            BootPlan::from(&o, &FILMS).route,
            Route::IntoGame(GameRoute::DirectLevel("h_house".into()))
        );
        let mut o2 = opts();
        o2.load = Some("s1".into());
        assert_eq!(
            BootPlan::from(&o2, &FILMS).route,
            Route::IntoGame(GameRoute::DeferredLoad("s1".into()))
        );
    }
    #[test]
    fn default_routes_to_menu() {
        assert_eq!(BootPlan::from(&opts(), &FILMS).route, Route::MainMenu);
    }
    /// Таблица переходов `0x47A64C` у `sub_47A5E0`, все пять кодов.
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

    /// `sub_47A1F0` декодирует только коды 1, 2 и 5; 3 и 4 попадают в `sub eax,3 / jne` и возвращаются.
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
        // Код 2 теперь — список слотов сохранения, а не `None`.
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
        // Отвергнутая гипотеза: «multiplayer должен куда-то вести, вероятно, в игру».
        assert_ne!(
            next_menu("GameMenu", MenuAction::Multiplayer),
            Transition::IntoGame
        );
    }

    /// `sub_479E10`: у этих трёх форм нет собственной логики выхода.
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
        // `game` существует только на MainMenu; на GameMenu то же действие ничего не значит.
        assert_eq!(next_menu("GameMenu", MenuAction::Game), Transition::None);
        // ...а на MainMenu оно открывает форму, а не запускает уровень — в этом весь смысл существования GameMenu (раньше порт вёл `game` прямо в игру).
        assert_ne!(
            next_menu("MainMenu", MenuAction::Game),
            Transition::IntoGame
        );
        // Симметрично, `new` принадлежит только GameMenu.
        assert_eq!(next_menu("MainMenu", MenuAction::NewGame), Transition::None);
    }

    #[test]
    fn unknown_form_does_nothing() {
        assert_eq!(next_menu("Nonesuch", MenuAction::Back), Transition::None);
    }
}
