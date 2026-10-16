use crate::level::scene::*;

/// Связь с оболочкой: окно настроек, признак конца игры, отложенные переходы, каталог сейвов и сюжетный ролик.
pub(in crate::level::scene) struct ShellState {
    /// Уровень, запрошенный скриптом `level(X)`, переключение — в конце кадра.
    /// У оригинала `sub_523B10` отдаёт имя менеджеру экранов (`dword_70D3F4`); у порта сцена заменяет себя
    /// через [`SceneCmd::Switch`] из `tick`, поэтому имя паркуется здесь и обрабатывается в хвосте [`GpuScene::tick`].
    /// Из [`GameScene::pump_campaign`] нельзя: кампания там занята, а сцена — её мир.
    pub(in crate::level::scene) pending_level_change: Option<String>,
    /// Сюжетный ролик от `movie()` ([`ScriptWorld::play_movie`](crate::logic::pol::world::ScriptWorld::play_movie)): полноэкранный проигрыватель ПОВЕРХ живого уровня.
    /// ≙ вложенный цикл `sub_46BCE0` внутри `PoL::MovieAct` (`0x630350`): пока он идёт, ни ввода, ни камеры, ни хода.
    /// Это оверлей, а не [`SceneCmd::Switch`]: пересборка сбросила бы живое состояние (трупы, двери, спавн),
    /// а поднимается он изнутри [`GameScene::pump_campaign`], где сцена себя заменить не может.
    pub(in crate::level::scene) movie: Option<FilmScene>,
    /// Уход на карту-заглушку, отложенный до конца её ролика ([`crate::level::scene::transit_map`]): ролик играет над ЭТОЙ картой, уход — в кадре, где он кончился.
    pub(in crate::level::scene) transit_departure:
        Option<super::super::transit_map::TransitDeparture>,
    /// Ролик заглушки, уже показанный над этой картой: повторный уход на заглушку его не поднимает, а перешагивает её ([`crate::level::scene::transit_map::TransitStep::Skip`]).
    pub(in crate::level::scene) prefilmed: Option<String>,
    /// Экран загрузки, ещё не снятый с прибывшего уровня ([`crate::shell::loading_screen::LoadingHold`]): у оригинала он висит поверх мира два кадра после загрузки, и первые такты очереди актов идут под ним.
    /// Ставит только тот, кто показывал экран ([`GameScene::hold_loading_screen`]); уровень, открытый без экрана (тесты), его не имеет.
    pub(in crate::level::scene) loading_hold: Option<crate::shell::loading_screen::LoadingHold>,
    /// ≙ собственный `OptionsScreen` у `GameScreen`: `sub_465160` создаёт его (`operator new(0xA8)` → `sub_47CCC0`) и сразу переводит в **режим 1** (`0x4651E6 push 1; call 0x4807E0`).
    /// Открывают `M` (DIK `0x32`) и кнопка HUD 8 (`sub_56B350`); пока он открыт, `FormMgr::pump` (`sub_54F6E0`) форму игры не тикает — пауза [`GameScene::tick`].
    /// ОТСТУПЛЕНИЕ: у оригинала это дочерний экран `GameScreen` (место в [`IN_GAME_SCREENS`]), порт держит отдельным оверлеем: [`crate::shell::options_screen::OptionsScreenView`]
    /// — виджет со своим состоянием (25 правок, живой `OptionsWrapper`, перетаскивание), а табличный рендерер закрасил бы пустой лист поверх него.
    pub(in crate::level::scene) options: Option<crate::shell::options_screen::OptionsScreenView>,
    /// Тот же диалог, что [`Self::options`], пока он закрыт: `sub_465160` строит ребёнка один раз, `back` лишь гасит флаг активности — правки, `dirtyNew`, вкладка и совет дня переживают закрытие.
    /// Два поля, а не объект с флагом: `self.options.is_some()` уже значит «меню открыто» у десятка читателей (в том числе пауза [`GameScene::tick`]).
    pub(in crate::level::scene) parked_options:
        Option<crate::shell::options_screen::OptionsScreenView>,
    /// ≙ байт `+18` синглтона `dword_7112EC` — «игра кончена» (читает `sub_5C37F0`). `None` — идёт; `Some(win)` — флаг поднят (`true` — `wingame`, `false` — `loosegame`).
    /// Пишут только акты конца игры; четыре места записи по побайтовому скану оригинала: `0x5C32B1` (ctor, 0), `0x5C3AC3` (0 — сброс новой игры), `0x630BCB` (`WinGameAct`, 1), `0x63331C` (`LooseGameAct`, 1).
    /// ОТСТУПЛЕНИЕ: лежит на сцене, а не в `PolRuntime`: читатель — кадровый цикл УРОВНЯ ([`GpuScene::tick`] ≙ ветка флага `sub_46B900`, `{ДИЗ 0x46bb21: test al,al; jne 0x46bb2c}`);
    /// оригинал держит флаг до сброса новой игры (`sub_5C3AC0`), порт сносит сцену сменой сцены, новая игра строит её с флагом вниз.
    pub(in crate::level::scene) game_ended: Option<bool>,
    /// Отложенная смена сцены на ФОРМУ МЕНЮ — победный путь `wingame` (`sub_47B240(sub_403D20(), off_6F28AC)`, `off_6F28AC` = `CreditsMenu`).
    /// Как [`Self::pending_level_change`]: `end_game` зовётся из тика очереди актов ([`GameScene::pump_campaign`]), где сцена себя не заменит.
    pub(in crate::level::scene) pending_menu: Option<&'static str>,
    /// Каталог сейвов `<игра>/saves`; по умолчанию рядом с корнем ассетов, тесты подменяют [`GameScene::debug_set_saves_dir`].
    pub(in crate::level::scene) saves_dir: std::path::PathBuf,
}
