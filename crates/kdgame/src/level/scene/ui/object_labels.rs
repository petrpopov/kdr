//! YOLO: подписи объектов карты по Tab ({ОТСТ решение владельца}, у оригинала нет).
//!
//! Оригинал по Tab подписывает только людей и технику ([`crate::level::banners`]); с галкой [`crate::core::config::YOLO_OBJECT_LABELS_KEY`] к ним добавляются двери, пульты, хранилища, терминалы и лифты ([`GameScene::interactive_objects`]) — тем же шрифтом и тем же размещением, что подпись тела. Нужные сюжету — [`PLOT`], остальные — [`OTHER`].
//! Под названием — строки замка ([`Lock`]), коротко, чтобы при отдалённой камере не сливались: «СТ: откр./закр.», затем чем открыть — «ИНТ: N» (N — наименьший достаточный интеллект), «ИНТ: N или ключ» или «нужен ключ». Открытые и выбитые двери не подписываются. Цвет строки «чем открыть» — сможет ли выбранный боец: ключ в рюкзаке, интеллект выше порога ([`crate::logic::doors::use_permission`]: `wisdom > usewisdom`).
//! Перечень строится на нажатии Tab и живёт, пока клавиша зажата: разрушенный или отпертый между нажатиями объект меняется со следующего.
use crate::level::scene::tactical::yolo_on;
use crate::level::scene::world::{InteractiveObject, Lock};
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
        let line_height = face.font.line_height as i32;
        let mut out = Vec::new();
        for object in objects {
            if out.len() >= banners::QUEUE_LIMIT {
                break;
            }
            // Открытая или выбитая дверь — проём: подпись только мешает (курсор оригинала её тоже не подписывает, `sub_436BC0` = `use && IsClosed`). Разрушенное выпадает из перечня само.
            if self.objects.doors.is_passed_through(&object.name)
                || self.objects.level.is_destroyed(&object.name)
            {
                continue;
            }
            let point = Vec3::new(
                object.position[0],
                object.position[1],
                object.position[2] + HEIGHT_METRES,
            );
            let Some((x, y)) = banners::project(&view_projection, point, width, height) else {
                continue;
            };
            let has_key = |key: &str| carries_key(key);
            let lines = label_lines(object, actor.is_some(), actor_wisdom, &has_key);
            // Строки ставятся столбиком под названием, каждая по центру той же точки.
            for (row, (text, colour)) in lines.into_iter().enumerate() {
                let (line_x, line_y) = banners::place(x, y, face.font.measure(&text));
                out.push((text, colour, line_x, line_y + line_height * row as i32));
            }
        }
        out
    }
}

/// Строки подписи объекта сверху вниз `(текст, цвет)`: название, затем замок. `actor` — выбран ли боец (без него строки «чем открыть» нейтральные), `wisdom` — его интеллект с бонусом, `has_key` — несёт ли он ключ.
pub(in crate::level::scene) fn label_lines(
    object: &InteractiveObject,
    actor: bool,
    wisdom: Option<i32>,
    has_key: &dyn Fn(&str) -> bool,
) -> Vec<(String, u32)> {
    let can = |able: bool| {
        if !actor {
            OTHER
        } else if able {
            CAN
        } else {
            CANNOT
        }
    };
    let mut lines = vec![(object.label.clone(), if object.plot { PLOT } else { OTHER })];
    match &object.lock {
        None => {}
        Some(Lock::Open) => lines.push(("СТ: откр.".to_owned(), CAN)),
        Some(Lock::Locked {
            key,
            wisdom: threshold,
        }) => {
            lines.push(("СТ: закр.".to_owned(), CANNOT));
            let key_carried = key.as_deref().is_some_and(has_key);
            match (threshold, key) {
                // Гейт пропускает интеллект СТРОГО больше порога: пишется N+1.
                (Some(threshold), key) => {
                    let able = key_carried || wisdom.is_some_and(|have| have > *threshold);
                    let need = threshold.saturating_add(1);
                    let text = if key.is_some() {
                        format!("ИНТ: {need} или ключ")
                    } else {
                        format!("ИНТ: {need}")
                    };
                    lines.push((text, can(able)));
                }
                (None, Some(_)) => lines.push(("нужен ключ".to_owned(), can(key_carried))),
                (None, None) => {}
            }
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn object(lock: Option<Lock>) -> InteractiveObject {
        InteractiveObject {
            name: "safe_06".to_owned(),
            label: "Сейф".to_owned(),
            plot: false,
            position: [0.0; 3],
            lock,
        }
    }

    fn colours(lines: &[(String, u32)]) -> Vec<u32> {
        lines.iter().map(|&(_, colour)| colour).collect()
    }

    /// Порог интеллекта пишется как наименьший достаточный (N+1): гейт пропускает строго больше порога.
    #[test]
    fn a_wisdom_lock_reads_short_with_the_least_enough_wisdom() {
        let safe = object(Some(Lock::Locked {
            key: None,
            wisdom: Some(40),
        }));
        let lines = label_lines(&safe, true, Some(40), &|_| false);
        assert_eq!(lines.len(), 3, "{lines:?}");
        assert_eq!(lines[0].0, safe.label, "первая строка — имя объекта");
        assert!(lines[2].0.contains("41"), "{lines:?}");
        assert_eq!(colours(&lines), [OTHER, CANNOT, CANNOT], "40 не больше 40");
        let lines = label_lines(&safe, true, Some(41), &|_| false);
        assert_eq!(lines[2].1, CAN);
    }

    #[test]
    fn a_key_only_lock_says_a_key_is_needed() {
        let door = object(Some(Lock::Locked {
            key: Some("old_key".to_owned()),
            wisdom: None,
        }));
        let lines = label_lines(&door, true, Some(500), &|_| false);
        assert_eq!(lines.len(), 3, "{lines:?}");
        assert_eq!(lines[2].1, CANNOT, "без ключа интеллект не помогает");
        let lines = label_lines(&door, true, None, &|key| key == "old_key");
        assert_eq!(lines[2].1, CAN);
    }

    #[test]
    fn open_and_mixed_locks() {
        let open = label_lines(&object(Some(Lock::Open)), true, None, &|_| false);
        assert_eq!(colours(&open), [OTHER, CAN], "{open:?}");
        let gate = object(Some(Lock::Locked {
            key: Some("keylock".to_owned()),
            wisdom: Some(90),
        }));
        let lines = label_lines(&gate, false, None, &|_| false);
        assert_eq!(lines.len(), 3, "{lines:?}");
        assert!(lines[2].0.contains("91"), "{lines:?}");
        assert_eq!(lines[2].1, OTHER, "без выбранного бойца — нейтральный цвет");
        assert_eq!(
            label_lines(&object(None), true, None, &|_| false).len(),
            1,
            "без замка — только имя"
        );
    }
}
