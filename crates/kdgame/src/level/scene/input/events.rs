//! Разбор событий ввода уровня: защёлки, модальные слои, клавиши, мышь, колесо, потеря фокуса.
//!
//! Куски `GpuScene::on_event` по порядку: защёлки ([`GameScene::latch_input`]), насос модальных
//! слоёв ([`GameScene::pump_modals`]), затем один из обработчиков по виду события.

use crate::level::scene::*;

/// Горячая клавиша мира: что нажата, а не какой код; гарды (`!repeat`, `-freelook`) разобраны в [`HotKey::from_key`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::level::scene) enum HotKey {
    EndTurn,
    Run,
    /// `C` (DIK 0x2E): довести выбранного недошедшего до цели (`sub_56A420` -> `sub_568180`).
    BringWalker,
    Crouch,
    StandUp,
    Reload,
    Aimshot,
    Snapshot,
    Autoshot,
    Roofs,
    ExpandMessages,
    CollapseMessages,
    NextSquad,
    Journal,
    Menu,
    QuickSave,
    QuickLoad,
    Inventory,
    FastAccess,
    PreviousItem,
    NextItem,
    CenterCamera,
    ResetCamera,
    TacticalCursor,
    PossessAny,
    PersonCamera,
    Medikit,
    PickUp,
    /// YOLO (E4): отменить последний приказ идти выбранного ([`GameScene::undo_last_move`]).
    UndoMove,
    SelectAll,
    /// YOLO «сортировка клавишей» (Ctrl/Cmd+S): уплотнить инвентарь выбранного; действует только под открытым экраном инвентаря ([`GameScene::sort_inventory_hotkey`]).
    SortInventory,
    /// YOLO «Отряд больше шести»: свернуть или показать столбики аватарок сверх шести.
    SquadColumnsShow,
    /// YOLO «Отряд больше шести»: свернуть столбики аватарок сверх шести (клавиша «−»).
    SquadColumnsHide,
    GodSquad,
    CheatHealth,
    CheatMp,
    /// `X`: инспектор гекса под курсором (режим разработчика, [`crate::core::dev_mode`]).
    HexInspector,
}

impl HotKey {
    /// Отладочная добавка порта (у оригинала клавиши нет): работает только в режиме разработчика ([`crate::core::dev_mode::enabled`]).
    pub(in crate::level::scene) fn is_developer_only(self) -> bool {
        matches!(
            self,
            Self::PossessAny
                | Self::GodSquad
                | Self::CheatHealth
                | Self::CheatMp
                | Self::HexInspector
        )
    }

    /// Действие реестра ([`options::keymap`]) → горячая клавиша; `None` — действие не из горячих клавиш мира (состояния, цифры, окна).
    pub(in crate::level::scene) fn from_id(id: &str) -> Option<Self> {
        Some(match id {
            "end_turn" => Self::EndTurn,
            "run" => Self::Run,
            "bring_walker" => Self::BringWalker,
            "crouch" => Self::Crouch,
            "stand_up" => Self::StandUp,
            "reload" => Self::Reload,
            "aimshot" => Self::Aimshot,
            "snapshot" => Self::Snapshot,
            "autoshot" => Self::Autoshot,
            "roofs" => Self::Roofs,
            "messages_expand" => Self::ExpandMessages,
            "messages_collapse" => Self::CollapseMessages,
            "next_squad" => Self::NextSquad,
            "journal" => Self::Journal,
            "menu" => Self::Menu,
            "quick_save" => Self::QuickSave,
            "quick_load" => Self::QuickLoad,
            "inventory" => Self::Inventory,
            "fast_access" => Self::FastAccess,
            "prev_item" => Self::PreviousItem,
            "next_item" => Self::NextItem,
            "center_camera" => Self::CenterCamera,
            "reset_camera" => Self::ResetCamera,
            "tactical_cursor" => Self::TacticalCursor,
            "possess_any" => Self::PossessAny,
            "person_camera" => Self::PersonCamera,
            // `hack_mode` — не горячая клавиша: `H` у оригинала только УДЕРЖИВАЕТСЯ (`byte_70DCAB`, предикат `hack()` адвайзера, защёлка в [`GameScene::latch_input`]); липкий бит `4` взводит кнопка HUD (`sub_56DEE0`, команда `2` → `sub_56B700`), а `sub_56A420` его только СНИМАЕТ по отпусканию Esc.
            "medikit" => Self::Medikit,
            "pick_up" => Self::PickUp,
            "undo_move" => Self::UndoMove,
            "select_all" => Self::SelectAll,
            "sort_inventory" => Self::SortInventory,
            "squad_columns_show" => Self::SquadColumnsShow,
            "squad_columns_hide" => Self::SquadColumnsHide,
            "god_squad" => Self::GodSquad,
            "cheat_health" => Self::CheatHealth,
            "cheat_mp" => Self::CheatMp,
            "hex_inspector" => Self::HexInspector,
            _ => return None,
        })
    }

    /// Клавиша → горячая клавиша по раскладке ([`SceneKeymap`]); `None`, если клавиша не привязана или гард (автоповтор у действий режима «нажатие», `-freelook` у `T`) не пускает. При споре двух действий на одной клавише выигрывает стоящее раньше в реестре.
    pub(in crate::level::scene) fn from_key(
        keymap: &SceneKeymap,
        code: KeyCode,
        repeat: bool,
        free_look: bool,
        ctrl: bool,
    ) -> Option<Self> {
        let ids = keymap.ids_for(code);
        // Действия «только с Ctrl» (отмена хода): без Ctrl не срабатывают; с Ctrl берутся первыми, а если на клавише их нет — прежний разбор.
        let is_ctrl = |id: &str| options::keymap::find(id).is_some_and(|def| def.ctrl);
        let with_ctrl: Vec<&str> = ids.iter().copied().filter(|id| is_ctrl(id)).collect();
        let wanted: Vec<&str> = if ctrl && !with_ctrl.is_empty() {
            with_ctrl
        } else {
            ids.iter().copied().filter(|id| !is_ctrl(id)).collect()
        };
        wanted.into_iter().find_map(|id| {
            let hotkey = Self::from_id(id)?;
            let mode = options::keymap::find(id)?.mode;
            let repeat_blocked = repeat && mode == options::keymap::Mode::Press;
            let needs_free_look = hotkey == Self::TacticalCursor && !free_look;
            (!repeat_blocked && !needs_free_look).then_some(hotkey)
        })
    }
}

impl GameScene {
    /// Защёлки состояния ввода: рёбра кнопок мыши, клавиши и модификаторы; идут ДО оверлеев и модальных слоёв.
    pub(in crate::level::scene) fn latch_input(&mut self, event: &UiEvent) {
        // Рёбра кнопок мыши защёлкиваются для жестов `sub_402CF0` ДО match: жесты камеры и тактический клик — два прочтения одного события.
        if let UiEvent::MouseButton { state, button } = event {
            let pressed = *state == UiElementState::Pressed;
            match button {
                UiMouseButton::Left => self.input.mouse.left = pressed,
                UiMouseButton::Right => self.input.mouse.right = pressed,
                UiMouseButton::Middle => self.input.mouse.middle = pressed,
                _ => {}
            }
        }
        // ⛔ Клавиши-состояния защёлкиваются ЗДЕСЬ, выше оверлеев. Замер (`a_shift_release_under_the_exit_question_does_not_stick`): отпускание `Shift` под модальным вопросом
        // (`Self::pump_exit_question`, `_ => Some(SceneCmd::Continue)`) съедалось, флаг оставался `true`: стрелки вращали камеру вместо панорамы. То же окно даёт меню (`Self::pump_ingame_menu`).
        // У оригинала окна нет: `sub_56A420` читает `byte_70DC88[DIK]`, который DirectInput держит сам независимо от формы; порт собирает массив из событий там же, где устройство.
        if let UiEvent::Key { code, state, .. } = event {
            let pressed = *state == UiElementState::Pressed;
            self.input.pressed.set(&self.input.keymap, *code, pressed);
            // Пять модификаторов, которые оригинал читает из массива УДЕРЖАНИЯ; `repeat` игнорируется.
            match code {
                KeyCode::AltLeft | KeyCode::AltRight => self.input.held_keys.alt = pressed,
                // Cmd — второй физический источник use_ (`HeldKeys::logo`): на macOS владелец привык к Cmd+клику из Wine-запусков (mac-драйвер шлёт Cmd как VK_MENU). Alt — родной модификатор (sub_56DCE0).
                KeyCode::SuperLeft | KeyCode::SuperRight => self.input.held_keys.logo = pressed,
                KeyCode::ControlLeft | KeyCode::ControlRight => self.input.held_keys.ctrl = pressed,
                KeyCode::ShiftLeft | KeyCode::ShiftRight => self.input.held_keys.shift = pressed,
                _ => {}
            }
            // Удерживаемые клавиши курсора идут через раскладку (`hack_mode`, `swap_modifier`).
            if self.input.keymap.is(*code, "hack_mode") {
                self.input.held_keys.hack = pressed;
            }
            if self.input.keymap.is(*code, "swap_modifier") {
                self.input.held_keys.swap = pressed;
            }
            // YOLO «подвинуть» (E5): защёлка клавиши; действует, только пока включена галка ([`GameScene::push_mode_on`]).
            if self.input.keymap.is(*code, "push_aside") {
                self.input.push_held = pressed;
            }
        }
        // `Shift` из рёбер «нажал/отпустил» терял отпускание (`Cmd`+`Tab`, системные комбинации, окно поверх) и флаг `Rotate` (`{ДИЗ}` `sub_56DCB0`: `byte_70DCB2` / `byte_70DCBE`)
        // залипал: каждый клик по карте становился поворотом. Структурная причина: у оригинала нет рёбер, `sub_56A420` читает массив `byte_70DC88[DIK]`.
        // Аналог на winit — `WindowEvent::ModifiersChanged` с ПОЛНЫМ состоянием (в том числе при возврате фокуса): три модификатора перезаписываются им, рёбра остаются для `H`/`G`.
        if let UiEvent::Modifiers {
            shift,
            ctrl,
            alt,
            logo,
            ..
        } = event
        {
            self.input.held_keys.shift = *shift;
            self.input.held_keys.ctrl = *ctrl;
            self.input.held_keys.alt = *alt;
            // Второй источник use_: полное состояние платформы не протухает при возврате фокуса.
            self.input.held_keys.logo = *logo;
            // `Self::pressed` держит ту же защёлку `Shift` для камеры (`PressedKeys::shift`); расходиться им нельзя.
            self.input.pressed.shift = *shift;
        }
    }

    /// Держит ли игрок «командную» клавишу Ctrl-действий: Ctrl, а на macOS ещё и Cmd ({ВЫВ решение порта}: на Mac сочетания с Cmd привычнее; Cmd с мышью по-прежнему «использовать», `HeldKeys::use_`).
    fn command_modifier_held(&self) -> bool {
        self.input.held_keys.ctrl || (cfg!(target_os = "macos") && self.input.held_keys.logo)
    }

    /// Относительное движение мыши: позиция собственного курсора и накопитель камеры.
    ///
    /// При захваченной мыши поворот камеры — `camera.mouse_look_radians_per_count` ([`crate::core::tuning`]) радиан на единицу сдвига.
    pub(in crate::level::scene) fn on_relative_motion(&mut self, delta: (f64, f64)) -> SceneCmd {
        let (x, y) = delta;
        if x.is_finite() && y.is_finite() {
            let overlay = self.shell.options.is_some() || self.console_open();
            if self.input.captured {
                if !overlay {
                    // Игрок держит камеру — `Self::suspend_camera_take`.
                    self.suspend_camera_take();
                    let look = crate::core::tuning::tuning()
                        .camera
                        .mouse_look_radians_per_count;
                    self.rig.camera.look((x as f32) * look, -(y as f32) * look);
                }
            } else {
                // HiDPI: шаг курсора и накопитель камеры делятся на [`InputState::ui_scale`]: позиция
                // зажимается в ЛОГИЧЕСКОМ холсте ([`Self::advance_own_cursor`]), камера делит
                // накопитель на тот же холст ([`Self::drive_camera_input`]) — «проход мышью на
                // всю ось» один и тот же поворот при любом DPI.
                let k = self.input.ui_scale as f32;
                let scaled = (
                    (x as f32) * self.input.mouse_sensitivity / k,
                    (y as f32) * self.input.mouse_sensitivity / k,
                );
                // Позиция зажата в `[-1, W] × [-1, H]` ({ДИЗ} `0x46AE56`): мышь за краем
                // насыщает её и остаётся в полосе краевого скролла (`Self::cursor_screen`). При
                // зажатой правой/средней кнопке позиция НЕ ДВИГАЕТСЯ ≙ `CMouse+0x64` ({ДИЗ}
                // `0x402E4A` пишет байт, `0x4AD1D8 jne` перескакивает зажим): точка вращения
                // стоит. ⛔ Накопитель камеры копится всегда: `CMouse+0x18` пишется ДО `jne`
                // ({ДИЗ} `0x4AD1BF` против `0x4AD1D8`) — заморозка обездвижила бы орбиту.
                // ⚠️ Морозить копию позиции ОС-указателя нельзя (он ехал дальше, клик целился в
                // доорбитную точку): на жест указатель ЗАПИРАЕТСЯ (`Self::cursor_mode`),
                // единственный писатель — `Self::place_own_cursor` (сторож
                // `a_click_after_an_orbit_walks_to_the_hex_under_the_cursor_now`); вне жеста
                // позицию кладёт ОС (иначе курсор едет вдвое), а замок на весь уровень ломал
                // macOS (нет свободного `MouseMoved`, курсор прилипал к центру).
                let camera_button_held = self.input.mouse.camera_gesture();
                let pointer_locked = self.cursor_mode() == CursorMode::Captured;
                if pointer_locked && !camera_button_held {
                    if let Some(position) = self.advance_own_cursor(scaled) {
                        self.place_own_cursor(position);
                    }
                }
                if !overlay {
                    // Источник движения камеры ≙ `CMouse::poll` ({ДИЗ} `0x4AD1AA..0x4AD1BF`): сырые счётчики устройства, домноженные на чувствительность, в накопитель, который кадровый `sub_402CF0` вычерпывает. Копится независимо от кнопки, как в устройстве.
                    self.input.cursor_delta.0 += scaled.0;
                    self.input.cursor_delta.1 += scaled.1;
                }
            }
        }
        SceneCmd::Redraw
    }

    /// Модальные слои по порядку; `Some` — событие обработано слоем (или проглочено), до уровня оно не доходит.
    pub(in crate::level::scene) fn pump_modals(
        &mut self,
        event: &UiEvent,
        ctx: &mut SceneCtx,
    ) -> Option<SceneCmd> {
        // Консоль (`~`, режим разработчика) — над всеми слоями: пока открыта, ввод уходит в неё, а не в игру.
        if let Some(command) = self.pump_console(event) {
            return Some(command);
        }
        // «Помощник»: F1 (`byte_6CAB8B`, массив отпусканий — см. `ui::helper_window`) читает менеджер на следующем кадре; событие дальше идёт как шло (клавишу «Помощник» не съедает).
        if let UiEvent::Key {
            code,
            state: UiElementState::Released,
            ..
        } = event
        {
            // Под открытым окном менеджер не тикает (вложенный цикл), F1 до него не доходит.
            if self.helper_ui.window.is_none() && self.input.keymap.is(*code, "helper_hint") {
                self.helper_ui.f1 = true;
            }
        }
        // Окно подсказки — вложенный модальный цикл `sub_4BA970`: над всем, ест весь ввод.
        if self.helper_ui.window.is_some() {
            if let Some(command) = self.pump_helper_window(event) {
                return Some(command);
            }
        }
        // Внутриигровое меню — ОТЛОЖЕННАЯ форма (`sub_54F6E0`): пока оно открыто, менеджер ввода уровня не тикает; каждое событие сначала идёт оверлею, до уровня доходят только оконные (размер, фокус, закрытие).
        if self.shell.options.is_some() {
            if let Some(command) = self.pump_ingame_menu(event) {
                return Some(command);
            }
        }
        // Под флагом конца игры менеджер ввода уровня не тикается: `sub_402CF0` мёртв ([`GpuScene::tick`], ветка флага). Всё, что не событие ОКНА, глотается (ни клавиша, ни клик, ни `Esc`-каскад).
        // Окно режима 2 обслужено насосом выше; после `cancel` этот же гейт держит замерший уровень, как ветка флага `sub_46B900`.
        // События окна идут дальше: `Focused(false)` снимает залипшие защёлки (массив held-клавиш строится из событий, у оригинала его держит DirectInput), `Close` — `Quit`, `CursorPosition` ведёт собственный курсор.
        if self.shell.game_ended.is_some() {
            match event {
                UiEvent::Resized { .. }
                | UiEvent::ScaleFactorChanged { .. }
                | UiEvent::Focused(_)
                | UiEvent::Close
                | UiEvent::CursorPosition { .. } => {}
                _ => return Some(SceneCmd::Continue),
            }
        }
        // «Вы действительно хотите выйти на уровень %s?» — тот же модальный слой со своим `да`. Ниже меню: вопрос задаётся только при закрытом меню (`Self::request_end_turn` зовётся из мира).
        if self.questions.exit.is_some() {
            if let Some(command) = self.pump_exit_question(event, ctx.present.as_deref_mut()) {
                return Some(command);
            }
        }
        // «Взять %s в команду?» — тот же модальный слой; рядом с вопросом выхода, а не внутри: «да» у них разные ([`Questions::recruit`]).
        if self.questions.recruit.is_some() {
            if let Some(command) = self.pump_recruit_question(event) {
                return Some(command);
            }
        }
        // «Вы желаете отдать предметы?» — тот же слой и ответ-в-поле, что у вербовки; ответ забирает кампания в следующем кадре.
        if self.questions.bring.is_some() {
            if let Some(command) = self.pump_bring_question(event) {
                return Some(command);
            }
        }
        // «Вы действительно хотите уволить %s?» — тот же модальный слой, рядом с вербовкой (экран героя уже закрыт для ввода самим вопросом).
        if self.questions.dismiss.is_some() {
            if let Some(command) = self.pump_dismiss_question(event) {
                return Some(command);
            }
        }
        // YOLO «извлечение имплантов»: «удалить имплант?» — тот же модальный слой.
        if self.questions.implant.is_some() {
            if let Some(command) = self.pump_implant_question(event) {
                return Some(command);
            }
        }
        // Модальное описание флага поверх журнала: `sub_45DCF0` крутит свой цикл, выпускает ввод только через ok/четыре клавиши. Выше журнала, иначе Esc закрыл бы журнал из-под окна.
        if self.navigation.flag_desc.is_some() {
            if let Some(command) = self.pump_flag_desc(event) {
                return Some(command);
            }
        }
        // Вопрос удаления дневника — свой модальный слой ([`JournalUi::question`]); клавиатура редактора — `sub_471CC0`: Esc отменяет РЕДАКТОР, не журнал, буквы печатаются.
        if self.journal.question.is_some() {
            if let Some(command) = self.pump_journal_question(event) {
                return Some(command);
            }
        }
        if self.journal.editor.is_some() {
            if let Some(command) = self.pump_journal_editor(event) {
                return Some(command);
            }
        }
        None
    }

    /// Клавиатура: реплика, `Esc`-каскад, экран, горячие клавиши мира, цифровой ряд.
    pub(in crate::level::scene) fn on_key(
        &mut self,
        code: KeyCode,
        state: UiElementState,
        repeat: bool,
    ) -> SceneCmd {
        let pressed = state == UiElementState::Pressed;
        // ⛔ `Self::pressed` и `Self::held_keys` защёлкиваются ВЫШЕ, до модальных оверлеев
        // (иначе отпускание, съеденное вопросом/меню, залипает модификатор); здесь нельзя —
        // доходит не всякое событие. ≙ `UsualInputManager::update` (`sub_56A420`,
        // `0x56A420`): `sub_56A420` индексирует `byte_70DB88[256]` (нажато) и
        // `byte_70DC88[256]` (удержано) по DIK; таблица сверена с
        // `Scripts/Logic/str_res.txt` (`gs_tip_*`: «Бежать (R)», «Сидеть (S)»,
        // «Перезарядить (E)», «Крыши (Home)», «Передать ход (Enter)», «Журнал (J)», «Зоны
        // видимости (Заж. L)», «Использовать (заж. Alt)», «Оружие в руках (заж. Ctrl)»);
        // полная — в [`GpuScene::on_event`].
        // ⚠️ `gs_tip_backpack` «Рюкзак (B)» (виджет 13) — ошибка подсказки: `sub_56B780`
        // переключает `+72` хранилища и ничего не открывает (группа 8 = рюкзак + надетое);
        // инвентарь открывает только `I` (DIK 0x17, `sub_56B270` → `sub_550850`).
        // `alternate-sit-key` (`sub_55D7B0`) поменял бы `S`↔`C`, `/`↔`,`; файла нет, флаг
        // не моделируется.

        // ⛔ `L` (DIK 0x26) здесь НЕ обрабатывается — чтение оригинала: {ДИЗ} пролог
        // `sub_56A420` складывает удержание L (`0x70DC88+0x26`) с липким битом кнопки 9
        // (`GameForm+40` бит 2) и каждый кадр пишет `sub_547CC0(0, …)` — флаг БЕЛЫХ
        // КОНТУРОВ ОБЗОРА (слот 22 сущности `sub_443FA0`: дуга поля зрения материалом
        // `purewhite`, «Зоны видимости (Заж. L)», str_res:297). К слоям-меткам («сетка
        // хексов») L не относится. Состояние — [`PressedKeys::l`] в прологе `on_event`;
        // рисует [`Self::visibility_cone_contours`], липкая половина —
        // [`Sighting::zones_sticky`].

        if let Some(command) = self.key_under_say_window(code, pressed) {
            return command;
        }
        if let Some(command) = self.key_under_hero_info(code, pressed) {
            return command;
        }
        // Под занавесом `GameForm` не тикается: ни горячие клавиши, ни `Esc`-каскад, ни меню (`sub_56A420` не вызывается).
        if self.world_input_dead_under_curtain() {
            self.note_swallowed_key(code, state, repeat, "занавес чужого хода");
            return SceneCmd::Redraw;
        }
        // Пока игру ведёт скрипт (катсцена, вступление), `UsualInputManager` не тикается вовсе: `sub_510260` отдаёт кадр скрипту вместо кольца с формой игрока ([`Self::game_form_held_by_script`]). Окно реплики обслужено выше — его ведёт виджет, не форма.
        if self.game_form_held_by_script() {
            self.note_swallowed_key(
                code,
                state,
                repeat,
                "скрипт ведёт игру (очередь актов непуста)",
            );
            return SceneCmd::Redraw;
        }
        if pressed && code == KeyCode::Escape {
            return self.escape_cascade();
        }
        if !pressed {
            return SceneCmd::Redraw;
        }
        // Пока открыт экран, клавиши мира мертвы: оригинал подменяет весь менеджер ввода (`EmptyInputManager`, vtable `0x693D30`), а не проверяет каждую клавишу.
        // Клавиши КАМЕРЫ гаснут отдельно через `sub_522510(0)` ([`crate::logic::screens::Gates::camera_input`]); мир под экраном идёт.
        if self.ui.screens.current().screen_name().is_some() {
            // YOLO «сортировка клавишей» — единственная клавиша порта, живая ПОД экраном: уплотняет инвентарь, пока он открыт.
            if HotKey::from_key(
                &self.input.keymap,
                code,
                repeat,
                self.rig.free_look_enabled,
                self.command_modifier_held(),
            ) == Some(HotKey::SortInventory)
            {
                self.sort_inventory_hotkey();
                return SceneCmd::Redraw;
            }
            self.note_swallowed_key(code, state, repeat, "открыт экран");
            return SceneCmd::Redraw;
        }
        if let Some(hotkey) = HotKey::from_key(
            &self.input.keymap,
            code,
            repeat,
            self.rig.free_look_enabled,
            self.command_modifier_held(),
        ) {
            if let Some(command) = self.run_hotkey(hotkey) {
                return command;
            }
        }
        self.digit_key(code);
        SceneCmd::Redraw
    }

    /// Пока висит реплика, четыре клавиши закрывают ЕЁ и дальше не идут; `Some` — клавиша съедена.
    fn key_under_say_window(&mut self, code: KeyCode, pressed: bool) -> Option<SceneCmd> {
        // `{ПСК}` `sub_45F6F0` гасит сработавший флаг, нажатие «съедается»: иначе `Пробел` увёл бы камеру, а `Enter` сдал бы ход из-под окна.
        // Перед веткой `Esc` и перед «при открытом экране клавиши мира мертвы»: `DialogScreen` снимает акт, а не игрок ([`Self::handle_screen_widget`]).
        if pressed && self.say.window.is_some() {
            if let Some(dik) = Self::say_closing_key(code) {
                eprintln!(
                    "kdrport level {}: реплика закрыта клавишей DIK {dik:#04x}",
                    self.level.name
                );
                self.close_say_window();
                return Some(SceneCmd::Redraw);
            }
            // Остальное под открытым окном ничего не делает.
            return Some(SceneCmd::Continue);
        }
        None
    }

    /// `Esc`: сначала закрывается открытый экран (`is_tip_back` — «Закрыть (Esc)»), затем сбрасывается выбор, затем отпускается мышь, и лишь четвёртое нажатие выходит с уровня.
    fn escape_cascade(&mut self) -> SceneCmd {
        // Занавес скрытого движения закрыть нельзя: форму меняют только `FormMgr::enter_game`/`enter_panic`, ни одна недостижима с клавиши; иначе игрок смотрел бы ход, который движок скрывает.
        if self.ui.forms.curtain_up(self.ui.screens) {
            return SceneCmd::Continue;
        }
        // `Esc` под окном описания гасит только его: `DescDlg` слот 0 (`sub_54F770`) ловит `byte_70DB89` сам, форма торговли/инвентаря под ним в этот кадр не тикается.
        if self.close_description() {
            return SceneCmd::Redraw;
        }
        if self.ui.screens.current().screen_name().is_some() {
            // (D22/`5B0770`) Esc закрытия торговли (`587BA0`) начинается с того же гейта, что кнопка (`587B70`): `5B0770 != 0` (активный drag) — выход запрещён, каскад отмен не идёт.
            if self.ui.screens.current() == crate::logic::screens::GameScreenState::Trade
                && self.inventory.held.is_some()
            {
                return SceneCmd::Redraw;
            }
            self.open_screen(crate::logic::screens::GameScreenState::None);
            return SceneCmd::Redraw;
        }
        // `sub_56A420` (`byte_70DB89`): при выбранном бойце сначала снимается липкий взлом (бит `4` → `sub_56B700`), и только следующий `Esc` снимает выбор.
        if self.world.selected.is_some() && self.world.hack_mode {
            self.toggle_hack_mode();
            return SceneCmd::Redraw;
        }
        // YOLO «группа отряда»: при группе `selected` пуст, `Esc` снимает группу той же ступенью, что и выбор.
        if self.world.selected.is_some() || !self.world.group.is_empty() {
            self.deselect();
            return SceneCmd::Redraw;
        }
        let was_captured = self.input.captured;
        self.input.captured = false;
        self.input.pressed.clear();
        if was_captured {
            return SceneCmd::Redraw;
        }
        // Последняя ступень — родная: `Esc` без чего отменять запускает `sub_56B350`, как `M` и кнопка HUD 8 (меню, «`0x01` `Esc` — cascade of cancels, ending in that same menu»).
        // Выход с уровня — только `exit` с подтверждением, без безусловного `Switch(MenuScene)`.
        self.open_ingame_menu();
        SceneCmd::Redraw
    }

    /// Горячая клавиша мира; `Some` — команда сцене (быстрая загрузка меняет сцену прямо из обработчика).
    fn run_hotkey(&mut self, hotkey: HotKey) -> Option<SceneCmd> {
        // Отладочные клавиши порта — только в режиме разработчика (`port.debug.enabled` или отладочный флаг запуска): случайное нажатие обычного игрока не включает чит {ОТСТ решение владельца}.
        if hotkey.is_developer_only() && !crate::core::dev_mode::enabled() {
            return None;
        }
        match hotkey {
            HotKey::QuickLoad => Some(self.quickload()),
            HotKey::ResetCamera
            | HotKey::TacticalCursor
            | HotKey::PossessAny
            | HotKey::PersonCamera
            | HotKey::Medikit
            | HotKey::PickUp
            | HotKey::UndoMove
            | HotKey::SelectAll
            | HotKey::SortInventory
            | HotKey::SquadColumnsShow
            | HotKey::SquadColumnsHide => {
                self.run_port_hotkey(hotkey);
                None
            }
            HotKey::HexInspector => {
                self.toggle_hex_inspector();
                None
            }
            HotKey::GodSquad | HotKey::CheatHealth | HotKey::CheatMp => {
                self.run_cheat_hotkey(hotkey);
                None
            }
            _ => {
                self.run_native_hotkey(hotkey);
                None
            }
        }
    }

    /// Родные привязки оригинала (всё, кроме быстрой загрузки, которая меняет сцену).
    fn run_native_hotkey(&mut self, hotkey: HotKey) {
        // YOLO «группа отряда»: стойки — всей группе.
        if matches!(hotkey, HotKey::Run | HotKey::Crouch | HotKey::StandUp)
            && self.group_stance_key(hotkey)
        {
            return;
        }
        match hotkey {
            // Родные привязки. `Enter`/`NumpadEnter` (DIK 0x1C / 0x9C, `byte_70DBA4` + `byte_70DC24`): передать ход, пока виден `endturn_hot`.
            // Через [`Self::request_end_turn`], не прямо в кольцо: `sub_56A420` тоже поднимает состояние `6`, а передать ход или увести отряд решает `sub_569F30`.
            HotKey::EndTurn => {
                // YOLO «приказы нескольким бойцам»: посреди ходьб конец хода откладывается ([`Self::press_end_turn`]); выключено — как раньше.
                self.press_end_turn();
            }
            // `R` (0x13): бег ⇄ стойка — `Switch2Run`/`Switch2Stand`, k = 0 HUD.
            HotKey::Run => {
                if !self.player_input_locked() {
                    self.run_hud_action(crate::level::hud::HudAction::ToggleRun);
                }
            }
            // `C` (0x2E): `sub_568180` -> `sub_568070` -> `sub_56AE20` -- недошедший выбранный идёт к своей цели дальше.
            HotKey::BringWalker => {
                self.bring_selected_walker();
            }
            // `S` (0x1F): присесть ⇄ встать, k = 1 HUD.
            HotKey::Crouch => {
                self.run_hud_action(crate::level::hud::HudAction::ToggleCrouch);
            }
            // `W` (0x11): встать БЕЗУСЛОВНО — отдельная клавиша в `sub_56A420`, не тот же переключатель.
            HotKey::StandUp => {
                if !self.player_input_locked() {
                    self.stand_selected_up();
                }
            }
            // `E` (0x12): перезарядка — `sub_566AD0` -> `sub_568A90`.
            HotKey::Reload => {
                self.run_hud_action(crate::level::hud::HudAction::Reload);
            }
            // `/` (0x35), `.` (0x34), `,` (0x33): три режима огня; в панели это кнопки, здесь одиночные клавиши.
            HotKey::Aimshot => {
                self.run_hud_action(crate::level::hud::HudAction::SelectAimshot);
            }
            HotKey::Snapshot => {
                self.run_hud_action(crate::level::hud::HudAction::SelectSnapshot);
            }
            HotKey::Autoshot => {
                self.run_hud_action(crate::level::hud::HudAction::SelectAutoshot);
            }
            // `Home` (0xC7): крыши — `sub_570080`, тот же код, что у виджета `roof`.
            HotKey::Roofs => {
                self.run_hud_action(crate::level::hud::HudAction::ToggleRoof);
            }
            // `Num +` (0x4E, `0x70DBD6`) / `Num −` (0x4A, `0x70DBD2`) — пара `sub_56A420`: размер ЛЕНТЫ, а не этаж и не страничный скролл — обе ветки зовут `sub_464BA0`/`sub_4647A0` (полушаг цели выдвижения окна сообщений).
            // Автоповтор не гасится (`sub_56A420` читает флаг кадра, автоповтор DI даёт удержание): удержание ведёт ленту ступень за ступенью.
            HotKey::ExpandMessages => {
                self.run_hud_action(crate::level::hud::HudAction::ExpandMessages);
            }
            HotKey::CollapseMessages => {
                self.run_hud_action(crate::level::hud::HudAction::CollapseMessages);
            }
            // `N` (0x31): следующий боец — `GameFormHeroScroller` -> `sub_56B0E0`.
            HotKey::NextSquad => {
                if !self.selection_input_locked() {
                    self.cycle_squad_selection(true);
                    // Перебор шлёт `sub_56B0E0(тело, 0)` и затем код `0x29` явно (`{ДИЗ 0x56ABA9}`).
                    if let Some(selected) = self.world.selected {
                        self.announce_selection(selected);
                    }
                }
            }
            // `J` (0x24) журнал, `M` (0x32) меню.
            HotKey::Journal => {
                self.run_hud_action(crate::level::hud::HudAction::OpenJournal);
            }
            HotKey::Menu => {
                self.run_hud_action(crate::level::hud::HudAction::OpenMenu);
            }
            // F5 (0x3F, `0x70DBC7`) быстрое сохранение, F9 (0x43, `0x70DBCB`) быстрая загрузка.
            // F5 пишет БЕЗ гейта в более старый из `save0`/`save1` (ротация `sub_465200`/`sub_4649F0`), F9 читает более свежий; быстрого слота-файла у оригинала нет.
            // F9 сносит уровень и строит заново из сейва — смена сцены прямо из обработчика, как у «да» в вопросах.
            HotKey::QuickSave => {
                self.quicksave();
            }
            // `I` (0x17): инвентарь, единственная клавиша, которая его открывает — `sub_56B270` -> `sub_550850`.
            // Гейт `sub_56A420` (`byte_70DB9F`): `sel && sel->vtable[5]()` — слот 5 = `AsHuman()` (`sub_514BB0` `return this` у человека, `sub_4ED350` `return 0` у `VehicleEntity`) ⇒ у машины и робота инвентаря нет.
            HotKey::Inventory => {
                if self.selected_person().is_some() {
                    self.open_screen(crate::logic::screens::GameScreenState::Inventory);
                }
            }
            // `B` (0x30): руки ⇄ быстрый доступ, НЕ инвентарь: ветка `0x56A59D` открывателя не зовёт вовсе {ДИЗ §3.1}; что это та же цепочка, что кнопка HUD `13` (`sub_56B780`) — §3.2 {ВЫВ}, см. `Self::toggle_fast_access`.
            HotKey::FastAccess => {
                self.run_hud_action(crate::level::hud::HudAction::ToggleFastAccess);
            }
            // `[` (0x1A) / `]` (0x1B): предмет быстрого доступа — тот же `sub_56EFF0`, что две стрелки HUD, под тем же гейтом «флаг поднят».
            HotKey::PreviousItem => {
                self.run_hud_action(crate::level::hud::HudAction::PreviousItem);
            }
            HotKey::NextItem => {
                self.run_hud_action(crate::level::hud::HudAction::NextItem);
            }
            // `Space` (0x39): камера к выбранному бойцу за родные 0.2 с (`0x3E4CCCCD`), посадка на `Camera::FOCUS_DISTANCE` = 11 под 45° (`sub_494300` + `sub_4939E0`).
            // Без выбора камера стоит: ветка зовёт `sub_494300` только при `GameForm+48 != 0` (`Self::focus_subject_position`).
            HotKey::CenterCamera => {
                if let Some(position) = self.focus_subject_position() {
                    self.center_camera_on_body(position);
                }
            }
            _ => {}
        }
    }

    /// Добавки порта: клавиш у оригинала нет или она переназначена.
    fn run_port_hotkey(&mut self, hotkey: HotKey) {
        match hotkey {
            // Добавки порта. `F`: сброс камеры; перенесён с `R`, где родной бег.
            HotKey::ResetCamera => {
                self.rig.camera.reset();
                // Сброс камеры — смена позы, которой сравнение до/после в `Self::tick` не видит (идёт в `on_event`).
                self.cursor.pick_dirty = true;
            }
            // `G` — модификатор курсора `swap` (защёлкнут выше), слоями меток не управляет: у оригинала переключателя нет, метки включены с входа на уровень.
            // `T`: свободная камера ⇄ тактический курсор; у оригинала свободной камеры нет, переключатель существует только при `-freelook`, иначе `T` инертна.
            HotKey::TacticalCursor => {
                self.rig.tactical_cursor = !self.rig.tactical_cursor;
                if self.rig.tactical_cursor {
                    self.input.captured = false;
                    self.input.pressed.clear();
                    self.cursor.pick_dirty = true;
                    self.refresh_cursor_pick_if_dirty();
                } else {
                    self.cursor.pick = None;
                    self.cursor.pick_dirty = false;
                }
            }
            // `Ctrl+P`: отладочный флаг `-possess-any`.
            HotKey::PossessAny => {
                self.debug.possess_any = !self.debug.possess_any;
                eprintln!(
                    "kdrport level {}: possess_any = {}",
                    self.level.name, self.debug.possess_any
                );
            }
            // `Y` — вид из глаз, и эта клавиша У ОРИГИНАЛА ЕСТЬ: `[ДИЗ 0x403435: cmp byte ptr [ebp-9], 0]` в хвосте кадра камеры (`sub_402CF0`),
            // `[ebp-9]` = `byte_70DA9D` = DIK `0x15` (`0x70DA9D - 0x70DA88`), физическая позиция `Y`. Узел — `Self::toggle_person_camera`.
            // Тот же байт читает окно «Взять %s в команду?» как «да» (`shell::question_box`): конфликта нет — вопрос модален и ест ввод, экран вопроса перехватывает событие раньше сцены.
            HotKey::PersonCamera => self.toggle_person_camera(),
            // `K`: аптечка. У оригинала горячей клавиши нет (это действие инвентаря).
            HotKey::Medikit => {
                if let Some(index) = self.world.selected {
                    match self.use_medikit(index) {
                        Some(done) => eprintln!(
                            "kdrport level {}: body #{index} treated: +{}",
                            self.level.name, done.restored
                        ),
                        None => eprintln!(
                            "kdrport level {}: body #{index} has no usable medikit",
                            self.level.name
                        ),
                    }
                }
            }
            // `Z`: подобрать предмет с земли под ногами выбранного бойца. У оригинала это перетаскивание из слота `S_GROUND` экрана инвентаря, экрана у порта пока нет; без клавиши `sub_527F80` и `sub_5275C0` в игре не исполнялись бы ни разу, и всё упавшее с убитого лежало бы на земле навсегда. Буква произвольна: мнемоничные заняты, а `U` НЕЛЬЗЯ — Alt-клик уже разрешает `CursorManager::Use`.
            HotKey::PickUp => {
                if let Some(index) = self.world.selected {
                    self.pick_up_from_ground(index);
                }
            }
            // `Backspace`: YOLO «отмена хода» (E4). Работает и посреди ходьбы: форма игрока заперта для приказов, но не для отмены.
            HotKey::UndoMove => {
                self.undo_last_move();
            }
            // Ctrl/Cmd+A: YOLO «группа отряда» — весь отряд; без галки клавиша инертна.
            HotKey::SelectAll => self.select_whole_squad(),
            // Ctrl/Cmd+S: YOLO «сортировка клавишей»; без открытого инвентаря клавиша инертна.
            HotKey::SortInventory => self.sort_inventory_hotkey(),
            // `D`: свернуть или показать столбики аватарок сверх шести (YOLO «Отряд больше шести»; без опции клавиша инертна).
            HotKey::SquadColumnsShow => {
                self.set_squad_columns_folded(false);
            }
            HotKey::SquadColumnsHide => {
                self.set_squad_columns_folded(true);
            }
            _ => {}
        }
    }

    /// Отладочные читы порта.
    fn run_cheat_hotkey(&mut self, hotkey: HotKey) {
        match hotkey {
            // Отладочные читы ПОРТА (у оригинала таких клавиш нет). Буквы владельца `G`/`H`/`M` заняты (`G` — защёлка swap-курсора выше оверлеев, `H` — взлом, `M` — меню), `I` — единственная клавиша инвентаря, поэтому выбраны свободные `Q`/`A`/`O`/`D`. Двери те же, что у sandbox харнесса (`god`/`mp`) и скриптового `give`: одна дверь, два входа. Ветка стоит ПОСЛЕ проверок «реплика», «открытый экран», «модальный вопрос», поэтому в меню, роликах и под окнами клавиши мертвы, как и весь мир.
            // `Q` — тумблер неуязвимости отряда (и под чужим ходом: это глобальный флаг, а не приказ).
            HotKey::GodSquad => {
                let on = self.debug_god_squad_toggle();
                eprintln!(
                    "kdrport level {}: god (отряд) = {}",
                    self.level.name,
                    if on {
                        "ВКЛ -- отряд и его техника не погибают ни от какого урона (ОЗ не ниже 1)"
                    } else {
                        "выкл"
                    }
                );
            }
            // `A` -- здоровье всех живых бойцов отряда в 999 (родной максимум не
            // трогается). Гейт как у аптечки `K`: приём игрока, в чужой ход молчит.
            HotKey::CheatHealth => {
                if !self.player_input_locked() {
                    let touched = self.debug_cheat_squad_health(CHEAT_HP);
                    eprintln!(
                        "kdrport level {}: здоровье отряда = {CHEAT_HP} у {touched} бойца(ов) \
                                 (до первой раненой отметки; мёртвые не тронуты)",
                        self.level.name
                    );
                }
            }
            // `O` -- очки действия всех живых бойцов отряда в 999, «на ход»:
            // следующее начало хода стороны перепишет их по-родному.
            HotKey::CheatMp if self.player_input_locked() => {
                self.note_swallowed_input(
                    "чит ОД",
                    "ввод игрока заперт (действие, чужой ход, разговор или дверь)",
                );
            }
            HotKey::CheatMp => {
                let touched = self.debug_cheat_squad_mp(CHEAT_MP);
                eprintln!(
                    "kdrport level {}: очки действия = {CHEAT_MP} у {touched} бойца(ов) \
                                 (до конца хода)",
                    self.level.name
                );
            }
            _ => {}
        }
    }

    /// Цифровой ряд: выбор бойцов отряда (`1`..`8`) и значки (`9`, `0`).
    fn digit_key(&mut self, code: KeyCode) {
        if let Some(slot) = self.input.keymap.hero_slot(code) {
            if self.selection_input_locked() {
                self.note_swallowed_input(
                    &format!("цифра {slot}"),
                    "ввод игрока заперт (действие, чужой ход, разговор или дверь)",
                );
            } else {
                // YOLO «группа отряда»: Shift+цифра добавляет бойца в группу или убирает из неё.
                if self.input.held_keys.shift && self.squad_group_on() && slot <= 8 {
                    self.toggle_squad_slot_in_group(slot as usize);
                    return;
                }
                let (ctrl, alt) = (self.input.held_keys.ctrl, self.input.held_keys.alt);
                if !self.digit_icon_key(slot as usize, ctrl, alt) {
                    // {ДИЗ 0x56A420}: цифра БЕЗ модификатора идёт в отряд только при `v26 < 8` (`sub_56B8F0`) — клавиши `1`..`8`; `9` и `0` нужны лишь двум спискам значков выше.
                    if slot <= 8 {
                        self.select_squad_slot(slot as usize);
                    }
                }
            }
        }
    }

    /// Кнопка мыши: тактический клик, отпускание левой, ПКМ интерфейса, захват свободной камеры.
    pub(in crate::level::scene) fn on_mouse_button(
        &mut self,
        state: UiElementState,
        button: UiMouseButton,
    ) -> SceneCmd {
        // Под занавесом клик не доходит ни до карты, ни до панели: форма одна, `GameForm` не тикается. Отпускание левой пропускается: оно лишь снимает нажатую кнопку, поднятую до занавеса.
        if self.world_input_dead_under_curtain()
            && !matches!(
                (state, button),
                (UiElementState::Released, UiMouseButton::Left)
            )
        {
            if (state, button) == (UiElementState::Pressed, UiMouseButton::Left) {
                self.note_swallowed_input("ЛКМ", "занавес чужого хода");
            }
            return SceneCmd::Continue;
        }
        // Инспектор гекса: `Ctrl`+клик пишет сводку в лог и клик дальше не идёт (режим разработчика, [`crate::core::dev_mode`]).
        if (state, button) == (UiElementState::Pressed, UiMouseButton::Left)
            && self.input.held_keys.ctrl
            && crate::core::dev_mode::inspector_on()
        {
            self.log_hex_inspector();
            return SceneCmd::Redraw;
        }
        match (state, button) {
            (UiElementState::Pressed, UiMouseButton::Left) if self.rig.tactical_cursor => {
                // Тактический клик курсора: выбор, мышь не захватывается (смысл режима, `Self::tactical_cursor`).
                // Интерфейс получает клик первым, как `Widget::OnMouseButton` (слот 28) оригинала, прежде чем `GameForm` о нём узнает; «проглочен ли» питает `over_ui`.
                let (x, y) = self
                    .input
                    .cursor_screen
                    .map_or((-1, -1), |(x, y)| (x as i32, y as i32));
                let (width, height) = self.ui_canvas_i32();
                // Клик по открытому окну описания закрывает его (слово владельца о поведении оригинала) и дальше не идёт: у `DescriptionScreen` кнопок нет, а мир под закрытым окном клик не получает.
                if self.close_description() {
                    return SceneCmd::Redraw;
                }
                // Детектор пары ≙ `CMouse`: флаг мыши, не виджета (`sub_4AD130` считает пары на уровне мыши); обновляется на КАЖДОЕ нажатие левой ветки до разбора.
                let was_double = self.input.double_click.on_left_press(
                    self.world.clock_seconds,
                    x as f32,
                    y as f32,
                );
                // Идущая активность читает снимок мыши (`ActivityInputManager`): двойной клик доигрывает ходьбу мгновенно.
                // `ActivityInputManager` тоже живёт в `GameFormImp::Do` (`sub_569F30`) — под скриптом молчит.
                if !self.game_form_held_by_script() {
                    self.activity_input_press(was_double);
                }
                // Ответ `screen_click` в цепочку не подаётся: «мышь над интерфейсом» спрашивается кадрово (`Self::cursor_over_ui`), как `device->widget` в `sub_56ED30`. Вызов — ради ДЕЙСТВИЯ: нажатия виджета.
                let _swallowed = self.screen_click(x, y, width, height, was_double);
                // Клик по карте — `sub_570DA0` внутри `UsualInputManager`, снимок мыши активности — `GameFormImp::Do` тоже: пока игру ведёт скрипт, форма игрока не тикается ([`Self::game_form_held_by_script`]). Виджеты (кнопка окна реплики) клик выше уже получили.
                if self.game_form_held_by_script() {
                    self.note_swallowed_input("ЛКМ", "скрипт ведёт игру (очередь актов непуста)");
                    return SceneCmd::Redraw;
                }
                self.handle_tactical_click();
                SceneCmd::Redraw
            }
            // Отпускание левой кнопки — это и есть «нажали кнопку» (`{ДИЗ}` `sub_4BD3E0`): иначе кнопка не покажет нажатую картинку и не отработает по правилам оригинала.
            (UiElementState::Released, UiMouseButton::Left) => {
                self.release_scroll_arrow();
                self.release_ground_arrow();
                let (x, y) = self
                    .input
                    .cursor_screen
                    .map_or((-1, -1), |(x, y)| (x as i32, y as i32));
                self.screen_release(x, y);
                SceneCmd::Redraw
            }
            // Обе грани ПКМ в тактическом режиме уходят в интерфейс ([`Self::handle_hud_right_click`]): инвентарь бойца по отпущенной ПКМ над его панелью, описание предмета по нажатию над `weapon_icon`.
            (state, UiMouseButton::Right) if self.rig.tactical_cursor => {
                self.handle_hud_right_click(state == UiElementState::Pressed)
            }
            (UiElementState::Pressed, _) if self.rig.tactical_cursor => {
                // Не-левый клик в тактическом режиме ни к чему не привязан и НЕ проваливается в захват свободной камеры (случайный ПКМ не крадёт мышь). ПКМ исключена веткой выше; здесь СКМ и прочие.
                SceneCmd::Continue
            }
            (UiElementState::Pressed, _) if self.rig.free_look_enabled => {
                self.input.captured = true;
                SceneCmd::Redraw
            }
            (UiElementState::Pressed, _) => {
                // Свободная камера выключена (по умолчанию): мышь камеру не захватывает.
                SceneCmd::Continue
            }
            _ => SceneCmd::Continue,
        }
    }

    /// Позиция системного курсора (физические пиксели).
    pub(in crate::level::scene) fn on_cursor_moved(&mut self, physical: (f64, f64)) -> SceneCmd {
        // `skin_ui::window::route_cursor` сообщает это для GPU-сцены независимо от `Self::cursor_mode`; ограничивает пикинг тактическим режимом свободной мыши охрана `tactical_cursor && !captured` в [`Self::refresh_cursor_pick_if_dirty`].
        // Только метит пикинг ГРЯЗНЫМ, а не пересчитывает сразу: иначе камера под неподвижным курсором оставляла бы устаревший выбор (`Self::cursor_pick_dirty`); обновляет `Self::render` или `Self::handle_tactical_click`.
        // HiDPI: событие приходит в ФИЗИЧЕСКИХ пикселях (`route_cursor`), [`InputState::cursor_screen`] живёт в ЛОГИЧЕСКОМ холсте ([`Self::ui_canvas`]), поэтому точка делится на [`InputState::ui_scale`]; обратно умножает только луч пикинга ([`Self::update_cursor_pick`]).
        let position = (
            physical.0 as f32 / self.input.ui_scale as f32,
            physical.1 as f32 / self.input.ui_scale as f32,
        );
        // ⛔ Движение камеры отсюда не берётся ([`InputState::cursor_delta`]): разность позиций ОС
        // меряет указатель ПОСЛЕ кривой ускорения. РЕЗЕРВНЫЙ вход: позицию своего курсора
        // копят относительные счётчики (`UiEvent::RelativeMouseMotion`), как `CMouse::poll`
        // ({ДИЗ} `0x4AD1F3`); под запертым указателем (`Self::cursor_mode`) их нет, нужен
        // там, где запереть не удалось; зажим `[-1, W]` — [`Self::place_own_cursor`]. ⛔⛔ НЕ
        // замораживать при зажатой кнопке камеры: оригинал замораживает (`CMouse[0x64]`,
        // {ДИЗ} `0x402E4A`, poll пропускает позицию, {ДИЗ} `0x4AD1A1`), но курсор там СВОЙ;
        // у порта это ломало ходьбу.
        self.place_own_cursor(position);
        SceneCmd::Redraw
    }

    /// Колесо: зум камеры или (с `Shift`) её скорость.
    pub(in crate::level::scene) fn on_wheel(&mut self, delta: UiWheelDelta) -> SceneCmd {
        // Над текстбоксом открытого экрана колесо листает ЕГО текст (`{ДИЗ}` `sub_4879E0`, слот 33 `TextBox`): виджет получает событие раньше камеры.
        let notches = match delta {
            UiWheelDelta::Lines(_, y) => y,
            UiWheelDelta::Pixels(_, y) => crate::logic::text_scroll::wheel_pixels_to_notches(y),
        };
        if self.wheel_over_textbox(notches) {
            return SceneCmd::Redraw;
        }
        // Над полкой земли колесо её листает (`SESlotView` слот 33, `sub_485A50`).
        if self.wheel_over_ground(notches) {
            return SceneCmd::Redraw;
        }
        // Колесо читает только тик ввода камеры (`dword_70DA50` в `sub_402CF0`), а он гасится воротами `byte_6F1001` ([`crate::logic::screens::Gates::camera_input`]); занавес закрывает их.
        if !self.ui.screens.gates().camera_input {
            return SceneCmd::Continue;
        }
        let units = notches;
        // Колесо — ЗУМ, как у оригинала: путь `dword_70DA50` в `sub_402CF0` питает `sub_4C63D0`, двигающий глаз по лучу вида с зажимом дистанции до оси в `[7, 40]`.
        // Скорость — на `Shift`+колесо (стрелкам нужен регулятор; у оригинала это ползунок настроек, `Scripts/interface/System.txt:6`).
        if self.input.pressed.shift {
            // `Shift`+колесо заменяет ползунок настроек: в `-freelook` масштабирует скорость полёта, иначе `game.camera_speed` (на него умножена каждая строка `sub_402CF0`).
            if self.rig.free_look_enabled {
                self.rig.camera.adjust_speed_from_wheel(units);
            } else {
                self.rig.camera.adjust_camera_speed_from_wheel(units);
            }
        } else {
            // Зум — тоже ручное управление камерой: слежение отпускает ([`Self::suspend_camera_take`]); ветка `Shift` лишь меняет скорость и не двигает.
            self.suspend_camera_take();
            self.rig.camera.zoom_from_wheel(units);
        }
        // Зум двигает глаз, гекс под неподвижным курсором меняется — та же инвалидация, что в `Self::tick` после `Camera::update`.
        self.cursor.pick_dirty = true;
        SceneCmd::Redraw
    }

    /// Потеря фокуса окна: снимаются все защёлки и зажатые нажатия.
    pub(in crate::level::scene) fn on_focus_lost(&mut self) -> SceneCmd {
        // Alt-Tab с зажатой кнопкой не должен оставить камеру орбитировать вечно.
        self.input.mouse = MouseButtons {
            left: false,
            right: false,
            middle: false,
        };
        self.input.cursor_delta = (0.0, 0.0);
        self.input.captured = false;
        self.input.pressed.clear();
        // И клавиши-состояния: выход из запертого указателя через `Cmd`+`Tab` отправляет отпускание `Shift` в чужое окно, флаг залипал, и каждый клик становился `Rotate`
        // (`{ДИЗ}` `sub_56DCB0`: поворот выбирается `Shift`ом и ничем иным), а поворот не подключён — боец переставал слушаться мыши.
        // У оригинала окна нет: `byte_70DC88[DIK]` держит DirectInput и сбрасывает массив при потере фокуса; порт строит массив из событий и обнуляет на том же событии, что остальные защёлки.
        self.input.held_keys = cursor_manager::HeldKeys::default();
        // И вдавленная кнопка открытого экрана: отпускание уйдёт в чужое окно, а `sub_4BD5F0` (`0x4BD5F0`) на потерю курсора возвращает кнопку в `Normal` без действия.
        self.ui.armed_screen_button = None;
        self.ui.scroll_hold = None;
        // ⛔ И оверлеи-диалоги со своим нажатием: `Released` уходит в окно, получившее фокус, и кнопка осталась бы вдавленной. `pump_ingame_menu` пропускает события фокуса сюда намеренно.
        if let Some((x, y)) = self.input.cursor_screen {
            if let Some(view) = self.shell.options.as_mut() {
                let config = crate::core::config::registry()
                    .lock()
                    .unwrap_or_else(|error| error.into_inner());
                view.on_focus_lost(x as i32, y as i32, &config);
            }
        }
        if let Some(menu) = self.questions.menu.as_mut() {
            menu.question.on_focus_lost();
        }
        if let Some(pending) = self.questions.exit.as_mut() {
            pending.question.on_focus_lost();
        }
        if let Some(pending) = self.questions.recruit.as_mut() {
            pending.question.on_focus_lost();
        }
        SceneCmd::Redraw
    }
}
