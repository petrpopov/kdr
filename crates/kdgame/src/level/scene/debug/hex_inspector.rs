//! Инспектор гекса под курсором: клавиша `X` (режим разработчика, [`crate::core::dev_mode`]) включает подсветку гекса и текст рядом с курсором — номер гекса, координаты, что на нём стоит и лежит, проходимость, расстояние до выбранного бойца. `Shift+X` (и `Ctrl`+клик, пока инспектор включён) пишет ту же сводку одной строкой в лог: «хекс 3907».
//!
//! Решение порта: у оригинала такого нет {ОТСТ решение владельца}; чтение чистое, на игру не влияет.
use crate::level::scene::*;

/// Мировые смещения вершин гекса от центра: гекс «острием вверх», `R = 1/sqrt(3)` — расстояние до вершины, шаг ряда по `x` равен `1`.
const HEX_R: f32 = crate::logic::hex::CORNER_RADIUS;
const HEX_HALF_R: f32 = 0.5 * HEX_R;
const HEX_VERTICES: [(f32, f32); 6] = [
    (0.0, HEX_R),
    (0.5, HEX_HALF_R),
    (0.5, -HEX_HALF_R),
    (0.0, -HEX_R),
    (-0.5, -HEX_HALF_R),
    (-0.5, HEX_HALF_R),
];

/// Расстояние между гексами `a` и `b` (индексы сетки) в шагах по рёбрам; раскладка «нечётные ряды сдвинуты» (`odd-r`).
#[must_use]
pub(in crate::level::scene) fn hex_steps(a: (usize, usize), b: (usize, usize)) -> usize {
    fn axial(x: usize, y: usize) -> (i64, i64) {
        let (x, y) = (x as i64, y as i64);
        (x - (y - (y & 1)) / 2, y)
    }
    let (aq, ar) = axial(a.0, a.1);
    let (bq, br) = axial(b.0, b.1);
    let (dq, dr) = (aq - bq, ar - br);
    ((dq.abs() + dr.abs() + (dq + dr).abs()) / 2) as usize
}

impl GameScene {
    /// `X`: включить/выключить инспектор; `Shift+X` при включённом пишет сводку в лог.
    pub(in crate::level::scene) fn toggle_hex_inspector(&mut self) {
        if self.input.held_keys.shift && crate::core::dev_mode::inspector_on() {
            self.log_hex_inspector();
            return;
        }
        let on = crate::core::dev_mode::toggle_inspector();
        eprintln!(
            "kdrport level {}: инспектор гекса = {} (X вкл/выкл; Shift+X или Ctrl+клик -- строка в лог)",
            self.level.name,
            if on { "ВКЛ" } else { "выкл" }
        );
    }

    /// Гекс под курсором: у [`Pick::Hex`] — он сам; у тела, объекта и промаха — гекс, в который попала точка луча.
    #[must_use]
    pub(in crate::level::scene) fn inspected_hex(&self) -> Option<usize> {
        let grid = self.world.sealed_grid.as_ref()?;
        match self.cursor.pick.as_ref()? {
            Pick::Hex { hex, .. } => Some(*hex),
            Pick::Body { point, .. } | Pick::Named { point, .. } | Pick::Miss { point } => {
                grid.world_to_hex(point[0], point[1])
            }
        }
    }

    /// Строки сводки по гексу `hex`: первая — коротко (номер и координаты), дальше подробности.
    #[must_use]
    pub(in crate::level::scene) fn hex_report(&self, hex: usize) -> Vec<String> {
        let Some(grid) = self.world.sealed_grid.as_ref() else {
            return Vec::new();
        };
        let Some(cell) = grid.hexes.get(hex) else {
            return vec![format!("hex {hex}: вне сетки")];
        };
        let (gx, gy) = grid.coords(hex).unwrap_or((0, 0));
        let mut lines = vec![
            format!("hex {hex}  сетка ({gx},{gy})"),
            format!(
                "центр ({:.2}, {:.2}, {:.2})",
                cell.center[0], cell.center[1], cell.center[2]
            ),
        ];
        let solid = crate::logic::hex::hex_is_solid(cell);
        lines.push(format!(
            "цены рёбер {:?}{}",
            cell.costs,
            if solid { "  СПЛОШНОЙ" } else { "" }
        ));
        if let Some(property) = grid.property_of(cell) {
            let mut parts = Vec::new();
            if !property.region_name.is_empty() {
                parts.push(format!("зона {}", property.region_name));
            }
            if property.joint != 0 {
                parts.push(format!("joint {:#x}", property.joint));
            }
            if !property.height_object_name.is_empty() {
                parts.push(format!("высота от {}", property.height_object_name));
            }
            if !property.maneuver_object_name.is_empty() {
                parts.push(format!("проход от {}", property.maneuver_object_name));
            }
            if !parts.is_empty() {
                lines.push(parts.join("; "));
            }
        }
        let occupants: Vec<String> = self
            .bodies()
            .filter(|(_, placement)| placement.hex == hex && !placement.is_gone())
            .map(|(index, placement)| {
                format!("#{index} {} [{}]", placement.sys_name, placement.team)
            })
            .collect();
        if !occupants.is_empty() {
            lines.push(format!("тела: {}", occupants.join(", ")));
        }
        let items: Vec<String> = self
            .objects
            .drops
            .iter()
            .filter(|(_, ground)| {
                grid.world_to_hex(ground.position[0], ground.position[1]) == Some(hex)
            })
            .map(|(index, ground)| {
                format!(
                    "{}#{index}",
                    ground.item.shown_name(&self.level.item_tables)
                )
            })
            .collect();
        if !items.is_empty() {
            lines.push(format!("на земле: {}", items.join(", ")));
        }
        if let Some(selected) = self.world.selected.and_then(|n| self.try_body(n)) {
            if let Some(from) = grid.coords(selected.hex) {
                lines.push(format!(
                    "до выбранного: {} гекс.",
                    hex_steps(from, (gx, gy))
                ));
            }
        }
        lines
    }

    /// `Shift+X`/`Ctrl`+клик: сводка по гексу под курсором одной строкой в лог.
    pub(in crate::level::scene) fn log_hex_inspector(&self) {
        match self.inspected_hex() {
            Some(hex) => eprintln!(
                "kdrport level {}: ХЕКС {}",
                self.level.name,
                self.hex_report(hex).join(" | ")
            ),
            None => eprintln!(
                "kdrport level {}: ХЕКС -- под курсором гекса нет",
                self.level.name
            ),
        }
    }

    /// Подсветка гекса под курсором и текст рядом с ним в кадре интерфейса. Холст — логические пиксели (`width`×`height`), как у подписей над головами.
    pub(in crate::level::scene) fn draw_hex_inspector(
        &self,
        builder: &mut crate::level::ui::UiBuilder<'_>,
        width: i32,
        height: i32,
        clip: crate::level::ui::Rect,
    ) {
        use crate::level::{banners, ui};
        if !crate::core::dev_mode::inspector_on() || width <= 0 || height <= 0 {
            return;
        }
        let Some(hex) = self.inspected_hex() else {
            return;
        };
        let Some(grid) = self.world.sealed_grid.as_ref() else {
            return;
        };
        let Some(cell) = grid.hexes.get(hex) else {
            return;
        };
        let view_projection = self
            .rig
            .camera
            .view_projection_matrix(width as f32 / height as f32);
        let outline = ui::text_color(0x00FF_FF00);
        let corners: Vec<Option<(f32, f32)>> = HEX_VERTICES
            .iter()
            .map(|(dx, dy)| {
                let point = Vec3::new(cell.center[0] + dx, cell.center[1] + dy, cell.center[2]);
                banners::project(&view_projection, point, width, height)
            })
            .collect();
        // Контур — пунктир из квадратиков 2×2 вдоль шести рёбер (в интерфейсном проходе есть только прямоугольники).
        for edge in 0..6 {
            let (Some(a), Some(b)) = (corners[edge], corners[(edge + 1) % 6]) else {
                continue;
            };
            let steps = 12;
            for step in 0..=steps {
                let t = step as f32 / steps as f32;
                let x = a.0 + (b.0 - a.0) * t;
                let y = a.1 + (b.1 - a.1) * t;
                builder.fill(
                    outline,
                    [x as i32 - 1, y as i32 - 1, x as i32 + 1, y as i32 + 1],
                    clip,
                );
            }
        }
        let Some(face) = self.ui.resources.font(banners::FONT) else {
            return;
        };
        let lines = self.hex_report(hex);
        let line_height = face.font.line_height as i32;
        let text_width = lines
            .iter()
            .map(|line| face.font.measure(line))
            .max()
            .unwrap_or(0);
        let (cursor_x, cursor_y) = self
            .input
            .cursor_screen
            .map_or((width / 2, height / 2), |(x, y)| (x as i32, y as i32));
        // Справа и ниже курсора; у края — по другую сторону.
        let box_width = text_width + 8;
        let box_height = line_height * lines.len() as i32 + 6;
        let mut x = cursor_x + 24;
        let mut y = cursor_y + 24;
        if x + box_width > width {
            x = (cursor_x - 8 - box_width).max(0);
        }
        if y + box_height > height {
            y = (cursor_y - 8 - box_height).max(0);
        }
        builder.fill(
            [0.0, 0.0, 0.0, 0.7],
            [x, y, x + box_width, y + box_height],
            clip,
        );
        for (row, line) in lines.iter().enumerate() {
            builder.line(
                banners::FONT,
                line,
                x + 4,
                y + 3 + line_height * row as i32,
                ui::text_color(if row == 0 { 0x00FF_FF00 } else { 0x00FF_FFFF }),
                clip,
            );
        }
    }
}
