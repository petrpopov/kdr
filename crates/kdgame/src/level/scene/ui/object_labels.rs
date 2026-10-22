//! YOLO: подписи объектов карты по Tab ({ОТСТ решение владельца}, у оригинала нет).
//!
//! Оригинал по Tab подписывает только людей и технику ([`crate::level::banners`]); с галкой [`crate::core::config::YOLO_OBJECT_LABELS_KEY`] к ним добавляются двери, пульты, хранилища, терминалы и лифты ([`GameScene::interactive_objects`]) — тем же шрифтом и тем же размещением, что подпись тела. Нужные сюжету — [`PLOT`], остальные — [`OTHER`].
//! Под названием — строки замка ([`Lock`]): «Статус: заперто/не заперто», затем чем открыть — «Ключ: …» и «Интеллект: от N». Цвет строки «чем открыть» — сможет ли выбранный боец: ключ в рюкзаке, интеллект выше порога ([`crate::logic::doors::use_permission`]: `wisdom > usewisdom`).
//! Перечень строится на нажатии Tab и живёт, пока клавиша зажата: разрушенный или отпертый между нажатиями объект меняется со следующего.
use crate::level::scene::tactical::yolo_on;
use crate::level::scene::world::Lock;
use crate::level::scene::*;
use glam::Vec3;

/// Цвет подписи объекта, использование которого ждёт сценарий: голубой, не совпадает ни с одной из трёх подписей тел (зелёный, красный, жёлтый).
pub(in crate::level::scene) const PLOT: u32 = 0x0000_FFFF;
/// Цвет подписи прочих объектов: серый.
pub(in crate::level::scene) const OTHER: u32 = 0x00C8_C8C8;
/// Строка «можно»: не заперто, выбранный боец откроет.
pub(in crate::level::scene) const CAN: u32 = 0x0080_FF80;
/// Строка «нельзя»: заперто, выбранному бойцу не хватает ключа или интеллекта.
pub(in crate::level::scene) const CANNOT: u32 = 0x00FF_7060;
/// Подпись над точкой размещения объекта, метры (у тела — метр, [`crate::level::banners::HEIGHT_METRES`]; у двери точка уже на середине створки).
const HEIGHT_METRES: f32 = 0.5;

impl GameScene {
    /// Кадр: на зажатом Tab с галкой — построить перечень, если его нет; отпущенный Tab его сбрасывает.
    pub(in crate::level::scene) fn prepare_object_labels(&mut self) {
        if !self.input.pressed.tab || !yolo_on(crate::core::config::YOLO_OBJECT_LABELS_KEY) {
            self.ui.object_labels = None;
            return;
        }
        if self.ui.object_labels.is_none() {
            self.ui.object_labels = Some(self.interactive_objects());
        }
    }

    /// Подписи объектов кадра `(текст, цвет, x, y)`; пусто — Tab отпущен или галка выключена.
    #[must_use]
    pub(in crate::level::scene) fn object_label_overlays(
        &self,
        width: i32,
        height: i32,
    ) -> Vec<(String, u32, i32, i32)> {
        use crate::level::banners;
        let Some(objects) = self.ui.object_labels.as_ref() else {
            return Vec::new();
        };
        if width <= 0 || height <= 0 {
            return Vec::new();
        }
        let Some(face) = self.ui.resources.font(banners::FONT) else {
            return Vec::new();
        };
        let view_projection = self
            .rig
            .camera
            .view_projection_matrix(width as f32 / height as f32);
        // Чем располагает выбранный боец: интеллект с бонусом снаряжения (`wisdom_eff`, как у гейта) и ключи в инвентаре.
        let actor = self.world.selected.and_then(|number| self.try_body(number));
        let actor_wisdom =
            actor.map(|body| crate::logic::hack::wisdom_eff(body.wisdom, body.wisdom_bonus));
        let carries_key = |key: &str| {
            actor.is_some_and(|body| {
                body.inventory.iter_items().any(|(_, item)| {
                    matches!(item, crate::logic::carried::Carried::Key(name) if name == key)
                })
            })
        };
        let can = |able: bool| {
            if actor.is_none() {
                OTHER
            } else if able {
                CAN
            } else {
                CANNOT
            }
        };
        let line_height = face.font.line_height as i32;
        let mut out = Vec::new();
        for object in objects {
            if out.len() >= banners::QUEUE_LIMIT {
                break;
            }
            let point = Vec3::new(
                object.position[0],
                object.position[1],
                object.position[2] + HEIGHT_METRES,
            );
            let Some((x, y)) = banners::project(&view_projection, point, width, height) else {
                continue;
            };
            let mut lines = vec![(object.label.clone(), if object.plot { PLOT } else { OTHER })];
            match &object.lock {
                None => {}
                Some(Lock::Open) => lines.push(("Статус: не заперто".to_owned(), CAN)),
                Some(Lock::Locked { key, wisdom }) => {
                    lines.push(("Статус: заперто".to_owned(), CANNOT));
                    if let Some(key) = key {
                        lines.push((
                            format!("Ключ: {}", self.level.item_tables.display_name(key)),
                            can(carries_key(key)),
                        ));
                    }
                    if let Some(wisdom) = wisdom {
                        // Гейт пропускает интеллект СТРОГО больше порога: «от N+1».
                        lines.push((
                            format!("Интеллект: от {}", wisdom.saturating_add(1)),
                            can(actor_wisdom.is_some_and(|have| have > *wisdom)),
                        ));
                    }
                }
            }
            // Строки ставятся столбиком под названием, каждая по центру той же точки.
            for (row, (text, colour)) in lines.into_iter().enumerate() {
                let (line_x, line_y) = banners::place(x, y, face.font.measure(&text));
                out.push((text, colour, line_x, line_y + line_height * row as i32));
            }
        }
        out
    }
}
