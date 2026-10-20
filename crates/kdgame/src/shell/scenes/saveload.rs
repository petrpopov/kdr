//! Экран сохранения и загрузки в меню: ряды слотов, загрузка из слота.

use super::*;

impl MenuScene {
    /// Один вход окна, пока открыт экран списка сейвов ([`Self::saveload`], порт-эквивалент формы `LoadingMenu`). Модален над активной формой — её живые кнопки ввод не получают.
    ///
    /// Клавиши — только клавиши панели (стрелки, `Enter`; по отпусканию, {ДИЗ} `sub_47FC00`). `Esc` экран НЕ закрывает: {ДИЗ} ни `LoadingMenu` (слот 37 = `sub_630B80`, `return 1`), ни `LoadingMenuController` (`sub_476990`), ни `OptionsScreen` (слот 34 = `sub_4DC160`) клавишу `Esc` не читают; уход — кнопкой `cancel`.
    pub(super) fn pump_saveload(&mut self, event: UiEvent) -> Option<SceneCmd> {
        let outcome = match event {
            UiEvent::MouseMove { x, y } => {
                self.mouse = (x, y);
                let down = self.mouse_down;
                let config = registry().lock().unwrap_or_else(|error| error.into_inner());
                let outcome = self.saveload.as_mut()?.on_mouse_move(x, y, down, &config);
                drop(config);
                outcome
            }
            UiEvent::Focused(false) => {
                let (x, y) = self.mouse;
                let config = registry().lock().unwrap_or_else(|error| error.into_inner());
                let outcome = self.saveload.as_mut()?.on_focus_lost(x, y, &config);
                drop(config);
                outcome
            }
            UiEvent::MouseDown => {
                let (x, y) = self.mouse;
                let mut config = registry().lock().unwrap_or_else(|error| error.into_inner());
                let outcome = self.saveload.as_mut()?.on_mouse_down(x, y, &mut config);
                drop(config);
                outcome
            }
            UiEvent::MouseUp => {
                let (x, y) = self.mouse;
                let mut config = registry().lock().unwrap_or_else(|error| error.into_inner());
                let outcome = self.saveload.as_mut()?.on_mouse_up(x, y, &mut config);
                drop(config);
                outcome
            }
            UiEvent::Key { code, state, .. } => self.saveload.as_mut()?.on_key(code, state),
            _ => return None,
        };
        Some(match outcome {
            // `cancel`/`Esc` — возврат в `GameMenu`: форма не менялась, экран просто снят.
            OptionsOutcome::Close => {
                self.saveload = None;
                SceneCmd::Redraw
            }
            // Панель открыта заново — строки перечитываются: файлы могли измениться.
            OptionsOutcome::SaveLoadOpened => {
                self.refresh_saveload_rows();
                SceneCmd::Redraw
            }
            // Стратегия записи главному меню недоступна (панель у него открыта в загрузке).
            OptionsOutcome::SaveSlot(_) => SceneCmd::Continue,
            // `ok` ≙ `47A4F0`-результат: читаем файл; отказ остаётся сообщением на экране, успех уводит в загрузку уровня.
            OptionsOutcome::LoadSlot(slot) => self.load_from_slot(slot),
            OptionsOutcome::Redraw => SceneCmd::Redraw,
            OptionsOutcome::Idle | OptionsOutcome::ConfirmExit | OptionsOutcome::Load => {
                SceneCmd::Continue
            }
        })
    }

    /// Перечитать строки слотов в открытый экран. Отдельная функция — её зовут и при открытии ([`Self::act`]), и при возврате на панель после чужих операций.
    pub(super) fn refresh_saveload_rows(&mut self) {
        if let Some(view) = self.saveload.as_mut() {
            let rows = saves::slot_rows(&self.saves_dir, &self.assets);
            view.refresh_save_slots(rows.to_vec());
        }
    }

    /// Загрузить выбранный слот: файл читается ЗДЕСЬ, чтобы отказ (`Wrong save version`-класс, мусор, пустой слот) остался СООБЩЕНИЕМ на экране загрузки — процесс жив, менеджер «различает результат/возврат» (`47A4F0`). Успех — смена сцены на [`LoadingScene`].
    pub(super) fn load_from_slot(&mut self, slot: saves::SaveSlot) -> SceneCmd {
        let path = saves::slot_read_path(&self.saves_dir, slot);
        match crate::level::scene::load_save_file(&path, &self.assets) {
            Ok(data) => {
                self.saveload = None;
                SceneCmd::Switch(LoadingScene::saved_node(
                    self.assets.clone(),
                    data,
                    DebugOptions::session(),
                    registry_snapshot(),
                ))
            }
            Err(error) => {
                if let Some(view) = self.saveload.as_mut() {
                    view.set_saveload_error(error.to_string());
                }
                SceneCmd::Redraw
            }
        }
    }

    /// Шов headless-прогона: подменить каталог сейвов, из которого экран списка читает строки. Тестам — чтобы не писать в настоящий профиль игры.
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn set_saves_dir(&mut self, dir: PathBuf) {
        self.saves_dir = dir;
    }

    /// Шов headless-прогона: прямоугольник строки слота на открытом экране списка (холст 800×600) — то, куда рисуется `selection` и куда кликает игрок.
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn save_slot_rect(&mut self, index: usize) -> Option<[i32; 4]> {
        self.saveload.as_mut()?.slot_row_rect(
            index,
            crate::shell::SCREEN_WIDTH,
            crate::shell::SCREEN_HEIGHT,
        )
    }

    /// Шов headless-прогона: подпись строки `index` экрана списка (имя слева) — то, что видит игрок.
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn saveload_row_name(&self, index: usize) -> Option<String> {
        self.saveload
            .as_ref()?
            .save_row_name(index)
            .map(str::to_owned)
    }

    /// Шов headless-прогона: прямоугольник видимой кнопки экрана списка (`ok`/`cancel`).
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn saveload_button_rect(&mut self, name: &str) -> Option<[i32; 4]> {
        self.saveload.as_mut()?.visible_button_rect(
            name,
            crate::shell::SCREEN_WIDTH,
            crate::shell::SCREEN_HEIGHT,
        )
    }

    /// Шов headless-прогона: отказ последней операции на экране списка — то «сообщение», которое обязан оставить битый файл или чужая версия.
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn saveload_error(&self) -> Option<&str> {
        self.saveload
            .as_ref()
            .and_then(OptionsScreenView::saveload_error)
    }
}
