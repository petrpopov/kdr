//! Причины, по которым строка сценария не разобралась. Текст каждой причины — то, что
//! видит автор сценария в отчёте, поэтому формулировки закреплены тестами парсера.
use winit::keyboard::KeyCode;

/// Почему не разобралась команда или условие сценария.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SyntaxError {
    /// Не хватает слова или аргумента; текст — готовая подсказка («жду …»).
    #[error("{0}")]
    Expected(&'static str),
    /// Токен должен был быть числом.
    #[error("`{0}` — не число")]
    NotANumber(String),
    /// Токен должен был быть «оператор+число» (`>=3`).
    #[error("`{0}` — не `оператор+число`")]
    NotOperatorAndNumber(String),
    /// Неизвестное имя клавиши.
    #[error("неизвестная клавиша `{0}`")]
    UnknownKey(String),
    /// Неизвестная команда сценария.
    #[error("неизвестная команда `{0}`")]
    UnknownCommand(String),
    /// Неизвестный вид клика.
    #[error("неизвестный вид клика `{0}` (ui|world|body|object|icon|screen)")]
    UnknownClick(String),
    /// Неизвестный вид ожидания.
    #[error("неизвестный вид ожидания `{0}` (ticks|screen|until)")]
    UnknownWait(String),
    /// Неизвестная `sandbox`-команда.
    #[error(
        "неизвестная sandbox-команда `{0}` \
         (god|teleport|teleport_near|teleport_exit|spawn|relation|mp|hp|kill|wisdom|\
         use_object|take_from_box|take_shelf|put_backpack|freeze_ai|select|board|\
         team|hack|use_body|open_trade|open_trade_with|seam_click|rounds|watch|first_phrase_said)"
    )]
    UnknownSandbox(String),
    /// Неизвестный вид `dump`.
    #[error("неизвестный dump `{0}` (bodies|trade|exits|trace tail <n>)")]
    UnknownDump(String),
    /// Неизвестное условие.
    #[error(
        "неизвестное условие `{0}` \
         (screen|bodies|trace|hp|camera|trade|say|turn|level|exit_question|bring_question|script_holds|quest|money|icons|game_ended|consistent)"
    )]
    UnknownCondition(String),
    /// Неизвестный предикат условия `bodies`.
    #[error("неизвестный предикат `{0}`")]
    UnknownPredicate(String),
    /// Лишний токен в условии `trace has`.
    #[error("лишний токен условия `{0}`")]
    ExtraConditionToken(String),
    /// После `press <клавиша>` стоит не `down`/`up`.
    #[error("после `press {code:?}` жду `down`/`up` или ничего, а не `{other}`")]
    PressSuffix { code: KeyCode, other: String },
    /// После `hover` стоит не `world`.
    #[error("hover жду `world <hex>`, а не `{0}`")]
    HoverKind(String),
    /// В хвосте ожидания не `timeout <n>`.
    #[error("лишние токены `{0:?}` — жду `timeout <n>`")]
    TrailingTokens(Vec<String>),
    /// Условие-счётчик: второй токен не `count<CMP><n>`.
    #[error("второй токен {cond} жду `count<CMP><n>`, а не `{got}`")]
    CountToken { cond: &'static str, got: String },
    /// Условие-счётчик: нет второго токена.
    #[error("жду `{cond} <подстрока> count<CMP><n>`")]
    CountUsage { cond: &'static str },
    /// После слова-вопроса стоит не `no`.
    #[error("после {question} жду `no` или ничего, а не `{other}`")]
    AfterQuestion {
        question: &'static str,
        other: String,
    },
    /// После `door … moving` стоит не `no`.
    #[error("после `door … moving` жду `no` или ничего, а не `{0}`")]
    DoorMovingSuffix(String),
    /// После `door <имя>` стоит не состояние двери.
    #[error("после door <имя> жду open|shut|moving|phase<CMP><n>, а не `{0}`")]
    DoorState(String),
    /// После `game_ended` стоит не `win`/`lose`/`no`.
    #[error("после game_ended жду `win`, `lose`, `no` или ничего, а не `{0}`")]
    GameEndedSuffix(String),
    /// Фильтр тел без `=`/`~=`.
    #[error("фильтр `{0}` без `=` или `~=`")]
    FilterWithoutEquals(String),
}
