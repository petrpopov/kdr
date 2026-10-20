//! Вопрос о выходе в меню: открытие и обработка ответа.

use super::*;
use crate::level::assets::LevelAssets;

impl MenuScene {
    /// Открыть вопрос выхода `mm_quit` и догрузить его картинки/гарнитуры в [`Self::question_resources`] — тем же догрузом, что `GameScene::ensure_picture`/`ensure_font` для своего вопроса. Нет `QuestionBox.txt` — вопроса нет, и кнопка «выход» не делает ничего: игрока нельзя вывести за спиной у его собственного ответа, если спросить нельзя (та же конвенция, что у выхода `GameScene` и `gf_can_exit_level`).
    pub(super) fn open_exit_question(&mut self) {
        self.question = QuestionBox::open(
            &self.assets,
            &self.strings,
            MENU_EXIT_QUESTION_KEY,
            (crate::shell::SCREEN_WIDTH, crate::shell::SCREEN_HEIGHT),
        );
        let Some(question) = self.question.as_ref() else {
            return;
        };
        let assets = question.assets();
        for picture in assets.pictures {
            if self.question_resources.picture(&picture).is_none() {
                if let Ok(image) = self.assets.texture_rgba(&picture) {
                    self.question_resources.insert_picture(&picture, image);
                }
            }
        }
        for face in assets.fonts {
            if self.question_resources.font(&face).is_none() {
                let path = self
                    .assets
                    .asset(&crate::model::font_mgr::FontMgr::path(&face));
                if let Ok(bytes) = std::fs::read(&path) {
                    if let Ok(font) = crate::model::font::Font::parse(&face, &bytes) {
                        self.question_resources.insert_font(&face, font);
                    }
                }
            }
        }
    }

    /// Один вход окна, пока вопрос выхода открыт. `Some(cmd)` = событие съедено: вопрос модален, под ним нет живых кнопок — тот же строй, что `GameScene::pump_ingame_menu` для вопроса OptionsDlg. События окна (размер/фокус/закрытие) принадлежат окну и проходят насквозь; потеря фокуса уже сбросила нажатие кнопки вопроса в защёлке `Self::on_event` выше.
    pub(super) fn pump_exit_question(&mut self, event: UiEvent) -> Option<SceneCmd> {
        let answer = match event {
            UiEvent::MouseMove { x, y } => {
                self.mouse = (x, y);
                return Some(SceneCmd::Redraw);
            }
            UiEvent::MouseDown => {
                if let Some(question) = self.question.as_mut() {
                    question.on_mouse_down(self.mouse.0, self.mouse.1);
                }
                return Some(SceneCmd::Redraw);
            }
            UiEvent::MouseUp => self
                .question
                .as_mut()
                .map(|question| question.on_mouse_up(self.mouse.0, self.mouse.1))
                .unwrap_or(Answer::Pending),
            UiEvent::Key { .. } => self
                .question
                .as_mut()
                .map(|question| question.on_event(&event))
                .unwrap_or(Answer::Pending),
            UiEvent::Resized { .. }
            | UiEvent::ScaleFactorChanged { .. }
            | UiEvent::Focused(_)
            | UiEvent::Close
            | UiEvent::CursorPosition { .. } => return None,
            _ => return Some(SceneCmd::Redraw),
        };
        Some(match answer {
            // «да» ≙ `479A93 mov [eax+0xC],1` — только теперь флаг завершения ставится.
            Answer::Yes => {
                self.question = None;
                SceneCmd::Quit
            }
            Answer::No => {
                self.question = None;
                SceneCmd::Redraw
            }
            Answer::Pending => SceneCmd::Redraw,
        })
    }

    /// Шов headless-прогона: открыт ли вопрос выхода — клик по `exit` обязан поднять его ДО какого-либо `Quit`, и харнессу нужен способ это увидеть без окна.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn exit_question_pending(&self) -> bool {
        self.question.is_some()
    }
}
