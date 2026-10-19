//! YOLO «извлечение имплантов с последствиями» ([`crate::core::yolo_gear::implant_extraction`]): клик по установленному импланту, вопрос «да/нет», извлечение.
//!
//! {ДИЗ решение порта} У оригинала `ImplantSlotStrategy::Take` (`sub_5B1020`) установленный имплант не вынимает НИКОГДА, молча (см. [`crate::logic::slot_drag::take`]). Вынуть можно только при включённой опции YOLO и только через вопрос.
//! Последствия — [`crate::logic::implant_fade`]: прибавка канала снимается, тело без хода и стрельбы до начала своего следующего хода, три хода штрафа. Окно вопроса — та же форма `QuestionBox`, что у «уволить героя?» ([`GameScene::pump_dismiss_question`]).
//! Текста вопроса в `str_res.txt` нет (оригинал его не задаёт): фраза порта.
use crate::level::scene::*;

/// Фраза вопроса: у оригинала такого окна нет.
const EXTRACT_QUESTION: &str = "Вы действительно хотите удалить имплант?";

/// Висящий вопрос «удалить имплант?»; модален — ест весь ввод ([`GameScene::pump_implant_question`]).
pub(in crate::level::scene) struct ImplantQuestion {
    pub(in crate::level::scene) question: crate::shell::question_box::QuestionBox,
    /// Чей имплант: номер выбранного тела.
    pub(in crate::level::scene) body: usize,
    /// Где кликнули (точка в экранных пикселях): «да» повторяет клик по свежей раскладке, предмет под точкой не мог уйти (вопрос модален).
    pub(in crate::level::scene) at: (i32, i32),
    /// Вопрос поднят сбросом нового импланта поверх установленного: «да» после извлечения кладёт имплант с курсора в освободившийся слот.
    pub(in crate::level::scene) then_drop: bool,
}

impl GameScene {
    /// Канал и прибавка импланта `item` по `equipment.txt`; `None` — у импланта нет числового эффекта.
    pub(in crate::level::scene) fn implant_effect_of(
        &self,
        item: &carried::Carried,
    ) -> Option<(crate::logic::implants::EffectChannel, i32)> {
        let info = item.equipment(&self.level.item_tables)?;
        let channel = crate::logic::implants::effect_channel(&info.basic_effect_type)?;
        Some((channel, info.basic_effect?))
    }

    /// Клик по установленному импланту при включённой опции: поднять вопрос. `true` — клик обработан; `false` — это не наш случай, дальше идёт обычный путь.
    pub(in crate::level::scene) fn try_ask_implant_extraction(
        &mut self,
        layout: &crate::logic::slot_view::SlotLayout,
        index: usize,
        at: (i32, i32),
        then_drop: bool,
    ) -> bool {
        use crate::logic::slot_view::SlotHit;

        if !crate::core::yolo_gear::implant_extraction() {
            return false;
        }
        let Some(SlotHit::Item { group, item }) = layout.hit(at.0, at.1) else {
            return false;
        };
        if !Self::is_implant_slot_group(layout, group) {
            return false;
        }
        let Some(slot) = layout
            .groups
            .get(group)
            .and_then(|view| view.items.get(item))
            .map(|slot_item| slot_item.inventory_slot)
        else {
            return false;
        };
        let is_implant = self.try_body(index).is_some_and(|placement| {
            matches!(
                placement.inventory.slot(slot),
                Some(carried::Carried::Implant(_))
            )
        });
        if !is_implant {
            return false;
        }
        let (width, height) = self.ui_canvas_i32();
        let Some(question) = crate::shell::question_box::QuestionBox::ask(
            &self.level.assets,
            &self.level.strings,
            EXTRACT_QUESTION.to_owned(),
            (width, height),
        ) else {
            // Нет `QuestionBox.txt` — спросить нельзя, а без вопроса не вынимаем: имплант остаётся на месте.
            return true;
        };
        let assets = question.assets();
        let (pictures, fonts) = (assets.pictures, assets.fonts);
        for picture in &pictures {
            self.ensure_picture(picture);
        }
        for face in &fonts {
            self.ensure_font(face);
        }
        self.questions.implant = Some(ImplantQuestion {
            question,
            body: index,
            at,
            then_drop,
        });
        true
    }

    fn is_implant_slot_group(layout: &crate::logic::slot_view::SlotLayout, group: usize) -> bool {
        layout
            .groups
            .get(group)
            .is_some_and(|view| view.strategy.kind == crate::logic::slots::StrategyKind::Implant)
    }

    /// «Да»: имплант уничтожается (не на курсор и не на пол, просьба владельца 2026-10-11) — вынут из гнезда; последствия ([`Self::apply_implant_extraction`]) накладывает вызывающий. Раскладка берётся свежая (вопрос модален, ничего не сдвинулось). `None` — вынимать было нечего; `Some(эффект)` — вынут.
    fn take_out_implant(
        &mut self,
        index: usize,
        at: (i32, i32),
    ) -> Option<Option<(crate::logic::implants::EffectChannel, i32)>> {
        use crate::logic::slot_view::SlotHit;

        let layout = self.inventory_layout()?;
        let Some(SlotHit::Item { group, item }) = layout.hit(at.0, at.1) else {
            return None;
        };
        if !Self::is_implant_slot_group(&layout, group) {
            return None;
        }
        let slot_item = layout
            .groups
            .get(group)
            .and_then(|view| view.items.get(item))?;
        let slot = slot_item.inventory_slot;
        let placement = self.try_body_mut(index)?;
        let carried = placement.inventory.take(slot)?;
        self.inventory.cells.forget(group, slot);
        // Вынутый имплант уничтожается: `carried` просто выпадает из области видимости.
        Some(self.implant_effect_of(&carried))
    }

    /// Последствия извлечения для тела `index` ({ДИЗ решение порта}): прибавка снята, штраф записан; обездвиживание до конца хода — ТОЛЬКО в пошаговом (боевом) режиме: в мирном ходов нет, и флаг держал бы бойца на месте навсегда. Зовут «да» вопроса и вытеснение импланта при обмене.
    pub(in crate::level::scene) fn apply_implant_extraction(
        &mut self,
        index: usize,
        effect: Option<(crate::logic::implants::EffectChannel, i32)>,
    ) {
        let in_combat = self.combat_mode();
        let Some(placement) = self.try_body_mut(index) else {
            return;
        };
        if let Some((channel, amount)) = effect {
            placement.extract_implant(channel, amount);
        }
        placement.implant_shock = in_combat;
        // «Потерять очки действия до конца хода» — только в бою: баланс в ноль.
        if in_combat && placement.current_mp.is_some() {
            placement.current_mp = Some(0);
        }
        self.post_message(if in_combat {
            "Имплант удалён: персонаж без сил до конца хода, характеристики восстановятся за три хода."
        } else {
            "Имплант удалён: характеристики восстановятся примерно за полминуты."
        });
        self.tech_note("имплант извлечён (YOLO): уничтожен, прибавка снята, штраф на три хода");
    }

    /// Вне боя штрафы вынутых имплантов спадают по времени: ступень каждые [`crate::logic::implant_fade::PEACE_STEP_SECONDS`] игровых секунд, всем телам со штрафом сразу. В бою время не считается — там штраф двигают ходы владельца.
    pub(in crate::level::scene) fn advance_implant_fades_in_peace(&mut self, dt: f32) {
        use crate::logic::implant_fade::PEACE_STEP_SECONDS;
        if self.combat_mode() {
            self.world.implant_peace_clock = 0.0;
            return;
        }
        self.world.implant_peace_clock += dt;
        while self.world.implant_peace_clock >= PEACE_STEP_SECONDS {
            self.world.implant_peace_clock -= PEACE_STEP_SECONDS;
            let fading: Vec<usize> = self
                .bodies()
                .filter(|(_, body)| !body.implant_fades.is_empty())
                .map(|(index, _)| index)
                .collect();
            for index in fading {
                if let Some(body) = self.try_body_mut(index) {
                    body.implant_shock = false;
                    body.advance_implant_fades();
                }
            }
        }
    }

    /// Обездвижен ли боец извлечением импланта: флаг действует только в бою (бой мог кончиться раньше, чем начался следующий ход бойца).
    pub(in crate::level::scene) fn implant_immobilized(&self, index: usize) -> bool {
        self.combat_mode() && self.try_body(index).is_some_and(|body| body.implant_shock)
    }

    /// Один ввод, пока висит «удалить имплант?» — форма [`Self::pump_dismiss_question`].
    pub(in crate::level::scene) fn pump_implant_question(
        &mut self,
        event: &UiEvent,
    ) -> Option<SceneCmd> {
        use crate::shell::question_box::Answer;

        self.layout_overlays();
        let point = self.input.cursor_screen.map(|(x, y)| (x as i32, y as i32));
        let answer = match event {
            UiEvent::MouseButton {
                button: UiMouseButton::Left,
                state,
            } => {
                let (Some((x, y)), Some(pending)) = (point, self.questions.implant.as_mut()) else {
                    return Some(SceneCmd::Continue);
                };
                if *state == UiElementState::Pressed {
                    pending.question.on_mouse_down(x, y);
                    return Some(SceneCmd::Redraw);
                }
                pending.question.on_mouse_up(x, y)
            }
            UiEvent::Key { .. } => {
                let Some(pending) = self.questions.implant.as_mut() else {
                    return Some(SceneCmd::Continue);
                };
                match pending.question.on_event(event) {
                    Answer::Pending => return Some(SceneCmd::Continue),
                    answered => answered,
                }
            }
            UiEvent::Resized { .. }
            | UiEvent::ScaleFactorChanged { .. }
            | UiEvent::Focused(_)
            | UiEvent::Close
            | UiEvent::CursorPosition { .. } => return None,
            _ => return Some(SceneCmd::Continue),
        };
        match answer {
            Answer::Yes => {
                let pending = self
                    .questions
                    .implant
                    .take()
                    .expect("окно висит — проверено выше");
                let Some(effect) = self.take_out_implant(pending.body, pending.at) else {
                    return Some(SceneCmd::Redraw);
                };
                // Обмен: новый имплант ложится в освободившееся гнездо ДО штрафа — в бою штраф обнуляет очки хода, и сброс после него отказал бы (`aui_no_movepnts`), как не отказывал прежний обмен.
                if pending.then_drop {
                    if let (Some(held), Some(layout)) =
                        (self.inventory.held.take(), self.inventory_layout())
                    {
                        self.drop_held_into_inventory(&layout, pending.body, held, pending.at);
                    }
                }
                self.apply_implant_extraction(pending.body, effect);
                Some(SceneCmd::Redraw)
            }
            Answer::No => {
                self.questions.implant = None;
                Some(SceneCmd::Redraw)
            }
            Answer::Pending => Some(SceneCmd::Redraw),
        }
    }
}
