//! Команды консоли про объекты карты: список того, с чем можно взаимодействовать (двери, пульты, хранилища, терминалы, лифты), и камера на объект (`look <имя>`).
//!
//! «Сюжет» — объект, использование которого слушает сценарий: стоит в `sscene_obj.txt` или в условии `on_use(<объект>)` загруженной кампании. Такие объекты двигают миссию, их и ищут, когда застряли.
use super::commands::{Command, Reply};
use crate::level::scene::*;
use std::collections::BTreeSet;

pub(super) const COMMANDS: &[Command] = &[Command {
    name: "objects",
    usage: "objects [часть имени|plot]",
    help: "объекты карты, с которыми можно взаимодействовать: двери, пульты, хранилища, лифты; plot — только нужные сюжету; ближние к выбранному бойцу сверху; камера — look <имя>",
    run: objects,
}];

/// Строк списка не больше: длинный список консоль всё равно не покажет целиком.
const LIST_LIMIT: usize = 40;

/// Одна строка списка.
struct Row {
    name: String,
    kind: String,
    plot: bool,
    position: [f32; 3],
    distance: Option<f32>,
}

impl GameScene {
    /// Мировая точка объекта карты по имени (первое размещение, как `sub_4315D0`); `None` — нет такого.
    pub(in crate::level::scene) fn object_point(&self, name: &str) -> Option<[f32; 3]> {
        let name = name.to_lowercase();
        let object = self.objects.level.by_name(&name).next()?;
        let position = [object.world.0[12], object.world.0[13], object.world.0[14]];
        position
            .iter()
            .all(|value| value.is_finite())
            .then_some(position)
    }

    /// Имена объектов, использование которых слушает сценарий (`sscene_obj.txt` этой карты и `on_use` кампании).
    fn plot_objects(&self) -> BTreeSet<String> {
        let mut names: BTreeSet<String> =
            crate::logic::pol::runtime::with(&self.level.assets, |campaign| {
                campaign
                    .registry()
                    .use_signal_objects()
                    .into_iter()
                    .map(str::to_owned)
                    .collect()
            });
        let scripted = self
            .level
            .assets
            .read_bytes(crate::logic::objects::SSCENE_OBJ_PATH)
            .and_then(|bytes| {
                crate::logic::objects::ScriptUseObjects::parse(
                    crate::logic::objects::SSCENE_OBJ_PATH,
                    &bytes,
                )
                .ok()
            });
        if let Some(scripted) = scripted {
            for object in self.objects.level.iter() {
                if scripted.is_scripted_use(&self.level.name, &object.name) {
                    names.insert(object.name.clone());
                }
            }
        }
        names
    }

    /// Строки списка `objects`: каждое имя один раз (у двери бывает две створки).
    fn interactive_objects(&self) -> Vec<Row> {
        let plot = self.plot_objects();
        let origin = self
            .world
            .selected
            .and_then(|number| self.try_body(number))
            .map(|body| body.position);
        let mut seen = BTreeSet::new();
        let mut rows = Vec::new();
        for object in self.objects.level.iter() {
            if object.name.is_empty() || !seen.insert(object.name.clone()) {
                continue;
            }
            let lift = self.objects.lifts.contains_key(&object.name);
            let in_plot = plot.contains(&object.name);
            let kind = if lift {
                "лифт".to_owned()
            } else if object.database.is_some() {
                "терминал".to_owned()
            } else if let Some(label) = object.use_label.as_deref() {
                match self.level.strings.get(label) {
                    "" => label.to_owned(),
                    shown => shown.to_lowercase(),
                }
            } else if object.storage.is_some() {
                "хранилище".to_owned()
            } else {
                // Неиспользуемый объект в список не идёт, даже если его имя есть в `on_use`: имя без карты, на чужой карте одноимённый объект (`console_04` яхты и `delichi_l1`).
                continue;
            };
            let Some(position) = self.object_point(&object.name) else {
                continue;
            };
            let distance = origin.map(|from| {
                let (dx, dy, dz) = (
                    position[0] - from[0],
                    position[1] - from[1],
                    position[2] - from[2],
                );
                (dx * dx + dy * dy + dz * dz).sqrt()
            });
            rows.push(Row {
                name: object.name.clone(),
                kind,
                plot: in_plot,
                position,
                distance,
            });
        }
        rows.sort_by(|a, b| match (a.distance, b.distance) {
            (Some(x), Some(y)) => x.total_cmp(&y),
            _ => a.name.cmp(&b.name),
        });
        rows
    }
}

fn objects(scene: &mut GameScene, args: &[&str]) -> Reply {
    let filter = match args {
        [] => None,
        [word] => Some(word.to_lowercase()),
        _ => return Err("objects [часть имени|plot]".to_owned()),
    };
    let plot_only = matches!(filter.as_deref(), Some("plot" | "сюжет"));
    let rows: Vec<Row> = scene
        .interactive_objects()
        .into_iter()
        .filter(|row| match filter.as_deref() {
            None => true,
            Some(_) if plot_only => row.plot,
            Some(part) => row.name.contains(part) || row.kind.contains(part),
        })
        .collect();
    if rows.is_empty() {
        return Ok(vec!["ничего не нашлось".to_owned()]);
    }
    let mut lines = vec![format!(
        "объекты карты {}: {} (★ — нужен сюжету; камера — look <имя>)",
        scene.level.name,
        rows.len()
    )];
    for row in rows.iter().take(LIST_LIMIT) {
        let distance = row
            .distance
            .map_or(String::new(), |metres| format!(", {metres:.0} м"));
        lines.push(format!(
            "{} {} — {}{distance} ({:.0}, {:.0})",
            if row.plot { "★" } else { " " },
            row.name,
            row.kind,
            row.position[0],
            row.position[1],
        ));
    }
    if rows.len() > LIST_LIMIT {
        lines.push(format!(
            "... показано {LIST_LIMIT} из {}; сузьте: objects <часть имени> или objects plot",
            rows.len()
        ));
    }
    Ok(lines)
}
