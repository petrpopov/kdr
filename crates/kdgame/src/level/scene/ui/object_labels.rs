//! YOLO: подписи объектов карты по Tab ({ОТСТ решение владельца}, у оригинала нет).
//!
//! Оригинал по Tab подписывает только людей и технику ([`crate::level::banners`]); с галкой [`crate::core::config::YOLO_OBJECT_LABELS_KEY`] к ним добавляются двери, пульты, хранилища, терминалы и лифты ([`GameScene::interactive_objects`]) — тем же шрифтом и тем же размещением, что подпись тела. Нужные сюжету — [`PLOT`], остальные — [`OTHER`].
//! Перечень строится на нажатии Tab и живёт, пока клавиша зажата: разрушенный между нажатиями объект пропадает со следующего.
use crate::level::scene::tactical::yolo_on;
use crate::level::scene::*;
use glam::Vec3;

/// Цвет подписи объекта, использование которого ждёт сценарий: голубой, не совпадает ни с одной из трёх подписей тел (зелёный, красный, жёлтый).
pub(in crate::level::scene) const PLOT: u32 = 0x0000_FFFF;
/// Цвет подписи прочих объектов: серый.
pub(in crate::level::scene) const OTHER: u32 = 0x00C8_C8C8;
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
        let mut out = Vec::new();
        for object in objects {
            if out.len() == banners::QUEUE_LIMIT {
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
            let (x, y) = banners::place(x, y, face.font.measure(&object.label));
            let colour = if object.plot { PLOT } else { OTHER };
            out.push((object.label.clone(), colour, x, y));
        }
        out
    }
}
