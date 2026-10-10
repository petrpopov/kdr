use crate::level::scene::*;

/// Модальные вопросы: меню, выход, найм, увольнение, доставка.
pub(in crate::level::scene) struct Questions {
    /// Вопрос поверх внутриигрового меню: подтверждение `exit` или перезаписи слота ([`MenuQuestion`]). Рядом с меню, потому что у оригинала это вложенный `ModalLoop`, а порт блокирует ввод флагом.
    pub(in crate::level::scene) menu: Option<MenuQuestion>,
    /// «Вы действительно хотите выйти на уровень %s?» — второе место, где оригинал поднимает окно да/нет.
    /// {ДАН} фраза `gf_can_exit_level` в `Scripts/Logic/str_res.txt:105`; {ДИЗ} состояние `6` `sub_569F30` (`0x569F30`, единственный xref ключа)
    /// форматирует её с `LevelName` назначения и отдаёт `sub_550A90` → `sub_46B260` → `sub_47A9C0`.
    /// Отдельное поле, а не второй пользователь [`Questions::menu`]: тот отвечает в [`GameScene::pump_ingame_menu`], который идёт только при поднятом [`ShellState::options`],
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
    /// YOLO «извлечение имплантов»: «Вы действительно хотите удалить имплант?» ([`ImplantQuestion`]); модален, ест весь ввод. Появляется только при включённой опции; у оригинала окна нет.
    pub(in crate::level::scene) implant: Option<ImplantQuestion>,
}

impl Questions {
    /// Открыт ли какой-нибудь из пяти вопросов (меню, выход, вербовка, выдача, увольнение). Вопрос удаления дневника ([`JournalUi::question`]) сюда НЕ входит.
    #[must_use]
    pub(in crate::level::scene) fn any_open(&self) -> bool {
        self.menu.is_some()
            || self.exit.is_some()
            || self.recruit.is_some()
            || self.bring.is_some()
            || self.dismiss.is_some()
            || self.implant.is_some()
    }

    /// Центрирует все открытые вопросы в окне `width`×`height`, как [`crate::level::hud::Hud::layout`] ставит панели HUD. Все пять — одна и та же модальная форма вопроса; вопрос удаления дневника перецентрирует его владелец.
    pub(in crate::level::scene) fn layout_all(&mut self, width: i32, height: i32) {
        if let Some(menu) = self.menu.as_mut() {
            menu.question.layout(width, height);
        }
        if let Some(pending) = self.exit.as_mut() {
            pending.question.layout(width, height);
        }
        if let Some(pending) = self.recruit.as_mut() {
            pending.question.layout(width, height);
        }
        if let Some(pending) = self.bring.as_mut() {
            pending.question.layout(width, height);
        }
        if let Some(pending) = self.dismiss.as_mut() {
            pending.question.layout(width, height);
        }
        if let Some(pending) = self.implant.as_mut() {
            pending.question.layout(width, height);
        }
    }
}

/// Вопрос меню и «чей он»: `resave` — перезапись занятого слота (`mm_resaving`), `None` — вопрос выхода
/// ([`OptionsOutcome::ConfirmExit`](crate::shell::options_screen::OptionsOutcome::ConfirmExit)). Ставятся и гасятся вместе, поэтому живут в одном значении.
pub(in crate::level::scene) struct MenuQuestion {
    pub(in crate::level::scene) question: crate::shell::question_box::QuestionBox,
    pub(in crate::level::scene) resave: Option<crate::logic::saves::SaveSlot>,
}
