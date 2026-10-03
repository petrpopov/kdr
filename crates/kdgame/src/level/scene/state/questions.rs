use crate::level::scene::*;

/// Модальные вопросы: меню, выход, найм, увольнение, доставка.
pub(in crate::level::scene) struct Questions {
    /// Вопрос поверх внутриигрового меню: подтверждение `exit` или перезаписи слота ([`MenuQuestion`]). Рядом с меню, потому что у оригинала это вложенный `ModalLoop`, а порт блокирует ввод флагом.
    pub(in crate::level::scene) menu: Option<MenuQuestion>,
    /// «Вы действительно хотите выйти на уровень %s?» — второе место, где оригинал поднимает окно да/нет.
    /// [ДАН] фраза `gf_can_exit_level` в `Scripts/Logic/str_res.txt:105`; [ДИЗ] состояние `6` `sub_569F30` (`0x569F30`, единственный xref ключа)
    /// форматирует её с `LevelName` назначения и отдаёт `sub_550A90` → `sub_46B260` → `sub_47A9C0`.
    /// Отдельное поле, а не второй пользователь [`GameScene::question`]: тот отвечает в [`GameScene::pump_ingame_menu`], который идёт только при поднятом [`ShellState::options`],
    /// а этот вопрос задаётся без меню; две ветки `yes` (выход в меню / переход на карту) не должны путаться.
    pub(in crate::level::scene) exit: Option<ExitQuestion>,
    /// Окно `gqs_add_hero` «Взять %s в команду?» — третье модальное окно уровня, у каждого свой «да».
    /// Здесь «да» лишь кладёт ответ, вступление выполняет акт `add_hero`, держащий очередь ([`crate::logic::pol::act_entity::recruit_update`]);
    /// у оригинала окно показывает `sub_5C71E0` изнутри `sub_5C62E0`, вступление — следующей строкой.
    pub(in crate::level::scene) recruit: Option<RecruitQuestion>,
    /// Висящий вопрос увольнения из экрана героя ([`DismissQuestion`]); модален — ест весь ввод ([`GameScene::pump_dismiss_question`]).
    pub(in crate::level::scene) dismiss: Option<DismissQuestion>,
    /// «Вы желаете отдать предметы?» (`qqs_want_give_item`) — модальная форма тракта «принеси предмет» (`sub_629330` → `sub_550A90`), четвёртое окно со своим «да».
    /// Поднимает кампания из кадра ([`crate::logic::pol::world::ScriptWorld::bring_ask`]); ответ ждёт [`crate::logic::pol::world::ScriptWorld::bring_answer`].
    pub(in crate::level::scene) bring: Option<BringQuestion>,
}

/// Вопрос меню и «чей он»: `resave` — перезапись занятого слота (`mm_resaving`), `None` — вопрос выхода
/// ([`OptionsOutcome::ConfirmExit`]). Ставятся и гасятся вместе, поэтому живут в одном значении.
pub(in crate::level::scene) struct MenuQuestion {
    pub(in crate::level::scene) question: crate::shell::question_box::QuestionBox,
    pub(in crate::level::scene) resave: Option<crate::logic::saves::SaveSlot>,
}
