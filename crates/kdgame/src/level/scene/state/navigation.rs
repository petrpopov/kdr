use crate::level::scene::*;

/// Навигация: режим карты, эпизод, карта, флаги и посещённые уровни.
pub(in crate::level::scene) struct Navigation {
    /// Модальное описание флага (`FlagDescScreen`, `sub_45DCF0`); `None`, пока игрок не кликнул по маркеру карты. Пока висит — ест весь ввод (`45F7E0`).
    pub(in crate::level::scene) flag_desc: Option<FlagDescWindow>,
    /// Нажатие на `ok` модального окна; закрывает только отпускание над той же кнопкой (`sub_45EA50`, фаза 3).
    pub(in crate::level::scene) flag_desc_ok_pressed: bool,
    /// Режим карты NavigationSheet: `sub_471BB0` кнопки `localmap`/`citymap`, показ `sub_472980(0|1)`; конструктор `sub_46F5B0` зажигает `localmap` (`this+124 = 1`), поэтому старт — 0.
    pub(in crate::level::scene) mode: usize,
    /// Карта эпизода (`MapEpisode<эпизод+1>`, runtime-диалог `sub_471FB0`), разобранная в виджеты для рисования и кликов по меткам уровней.
    pub(in crate::level::scene) episode: Option<EpisodeMap>,
    /// Реестр карт — имена уровней, где побывал игрок ≙ список синглтона `0x70FC14` (`sub_52B920`).
    /// `sub_52C870` наполняет его на КАЖДОМ входе в уровень (`UsualLevelEnter`, `0x510A51`): имя в списке — no-op, новое — push_back и `sub_57CBF0()`.
    /// Переезжает между уровнями в [`Incoming::maps`]; новая игра сносит (`sub_50E530`).
    pub(in crate::level::scene) visited_levels: Vec<String>,
    /// «Появилась новая карта» ≙ `byte_70FC20`: взводится новым именем ([`Self::visited_levels`]), гасится активацией листа navigation кликом по вкладке (`sub_591650`);
    /// от него `navigation_update_lit` (индикатор navigation_update в `sync_in_game_screens`) (предикат `sub_58D9E0` → `sub_52D190`).
    pub(in crate::level::scene) dirty: bool,
    /// Локальная карта вкладки navigation — `Levels/<уровень>.tga`, считает [`GameScene::sync_in_game_screens`], рисуется в `level_map` (`sub_472980`, ветка localmap).
    pub(in crate::level::scene) map: Option<String>,
    /// Точки [`NAVIGATION_FLAG_TABLE`] текущего уровня — маркеры `Levels/Flags/<цвет>_n.tga` в координатах картинки карты [ДАН].
    pub(in crate::level::scene) flags: Vec<NavigationFlag>,
    /// Полная таблица [`NAVIGATION_FLAG_TABLE`], прочитанная лениво один раз.
    pub(in crate::level::scene) flag_rows: Option<Vec<NavigationFlagRow>>,
}

impl Navigation {
    /// Таблица точек карт ([`NAVIGATION_FLAG_TABLE`]) — лениво, как [`Database::ensure_catalog`]. Нечитаемый файл — карта без точек, как у оригинала без таблицы.
    pub(in crate::level::scene) fn ensure_flags(&mut self, level: &LevelData) {
        if self.flag_rows.is_some() {
            return;
        }
        let rows = load_navigation_flag_rows(&level.assets);
        self.flag_rows = Some(rows);
    }

    /// Локальная карта вкладки navigation (`Levels/<уровень>.tga`) и точки [`NAVIGATION_FLAG_TABLE`] текущего уровня; возвращает путь картинки карты.
    pub(in crate::level::scene) fn refresh_local_map(&mut self, level: &LevelData) -> String {
        self.ensure_flags(level);
        let navigation_map = format!("pictures/interface/JournalScreen/Levels/{}.tga", level.name);
        self.map = Some(navigation_map.clone());
        self.flags = self
            .flag_rows
            .as_ref()
            .map(|rows| {
                rows.iter()
                    .filter(|row| row.level == level.name)
                    .map(|row| NavigationFlag {
                        picture: format!(
                            "pictures/interface/JournalScreen/Levels/Flags/{}_n.tga",
                            row.color
                        ),
                        x: row.x,
                        y: row.y,
                        description: row.description.clone(),
                        image: row.image.clone(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        navigation_map
    }

    /// Подпись `name` листа navigation по режиму карты.
    pub(in crate::level::scene) fn sheet_name(&self, level: &LevelData) -> String {
        // `sub_472980`, ветки 0/1: localmap — имя ТЕКУЩЕГО уровня; citymap — заголовок ЭПИЗОДА (`sub_470F80`: ключ `str_res` `js_episode<N>` по эпизоду кампании). После клика по активной кнопке режима (`usize::MAX`) имя гаснет — в байтах ветку «снять зажатие» контроллер не вызывает.
        match self.mode {
            0 => level.name.clone(),
            1 => crate::logic::pol::runtime::peek(|runtime| {
                let episode = runtime.registry().episode();
                Some(
                    level
                        .strings
                        .get(&format!("js_episode{episode}"))
                        .to_owned(),
                )
            })
            .flatten()
            .unwrap_or_default(),
            _ => String::new(),
        }
    }

    /// Ввод модального окна — `sub_45F7E0` (клавиши) + `sub_45EA50` (ok).
    /// Видимый диалог принимает Esc/Enter/Space/NumEnter (DIK 01/1C/39/9C) и съедает их флаги; `ok` закрывает по отпусканию (фаза 3); колесо передаётся текстбоксу, когда курсор над `content` — порт колесо только съедает (скролл-смещение текстбокса нигде не рисуется). Всё остальное — Continue (съедено). `cursor` — позиция курсора на экране.
    pub(in crate::level::scene) fn pump_flag_desc(
        &mut self,
        event: &UiEvent,
        cursor: Option<(f32, f32)>,
    ) -> Option<SceneCmd> {
        use winit::keyboard::KeyCode;
        match event {
            UiEvent::Key {
                code,
                state: UiElementState::Pressed,
                repeat: false,
            } => match code {
                KeyCode::Escape | KeyCode::Enter | KeyCode::Space | KeyCode::NumpadEnter => {
                    self.flag_desc = None;
                    Some(SceneCmd::Redraw)
                }
                _ => Some(SceneCmd::Continue),
            },
            UiEvent::Wheel(_) => Some(SceneCmd::Continue),
            UiEvent::MouseButton {
                button: UiMouseButton::Left,
                state,
            } => {
                let Some(window) = self.flag_desc.as_ref() else {
                    return Some(SceneCmd::Continue);
                };
                let Some(cursor) = cursor else {
                    return Some(SceneCmd::Continue);
                };
                let (x, y) = (cursor.0 as i32, cursor.1 as i32);
                let hit = window
                    .screen
                    .hit_test(x - window.offset.0, y - window.offset.1)
                    .map(|widget| widget.name.clone());
                if *state == UiElementState::Pressed {
                    // Фаза 1: вдавливание (картинку статики не меняет — как в байтах).
                    self.flag_desc_ok_pressed = hit.as_deref() == Some("ok");
                    return Some(SceneCmd::Redraw);
                }
                // Фаза 3: закрыть, если нажатие и отпускание оба по `ok` (`sub_45EA50`: `a2[20] == 3` → `this+92 = 1`).
                if self.flag_desc_ok_pressed && hit.as_deref() == Some("ok") {
                    self.flag_desc = None;
                    self.flag_desc_ok_pressed = false;
                    return Some(SceneCmd::Redraw);
                }
                if hit.is_none() {
                    self.flag_desc_ok_pressed = false;
                }
                Some(SceneCmd::Continue)
            }
            _ => None,
        }
    }
}
