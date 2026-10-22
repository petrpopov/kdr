//! Команды консоли про объекты карты: список того, с чем можно взаимодействовать (двери, пульты, хранилища, терминалы, лифты), и камера на объект (`look <имя>`).
//!
//! Перечень и отметка «нужен сюжету» — [`GameScene::interactive_objects`]: такие объекты двигают миссию, их и ищут, когда застряли.
use super::commands::{Command, Reply};
use crate::level::scene::*;

pub(super) const COMMANDS: &[Command] = &[Command {
    name: "objects",
    usage: "objects [часть имени|plot]",
    help: "объекты карты, с которыми можно взаимодействовать: двери, пульты, хранилища, лифты; plot — только нужные сюжету; ближние к выбранному бойцу сверху; камера — look <имя>",
    run: objects,
}];

/// Строк списка не больше: длинный список консоль всё равно не покажет целиком.
const LIST_LIMIT: usize = 40;

fn objects(scene: &mut GameScene, args: &[&str]) -> Reply {
    let filter = match args {
        [] => None,
        [word] => Some(word.to_lowercase()),
        _ => return Err("objects [часть имени|plot]".to_owned()),
    };
    let plot_only = matches!(filter.as_deref(), Some("plot" | "сюжет"));
    let origin = scene
        .world
        .selected
        .and_then(|number| scene.try_body(number))
        .map(|body| body.position);
    let distance = |position: [f32; 3]| {
        origin.map(|from| {
            let (dx, dy, dz) = (
                position[0] - from[0],
                position[1] - from[1],
                position[2] - from[2],
            );
            (dx * dx + dy * dy + dz * dz).sqrt()
        })
    };
    let mut rows: Vec<(InteractiveObject, String, Option<f32>)> = scene
        .interactive_objects()
        .into_iter()
        .map(|object| {
            let kind = object.label.to_lowercase();
            let metres = distance(object.position);
            (object, kind, metres)
        })
        .filter(|(object, kind, _)| match filter.as_deref() {
            None => true,
            Some(_) if plot_only => object.plot,
            Some(part) => object.name.contains(part) || kind.contains(part),
        })
        .collect();
    // Ближние к выбранному бойцу сверху; без бойца — по имени.
    rows.sort_by(|a, b| match (a.2, b.2) {
        (Some(x), Some(y)) => x.total_cmp(&y),
        _ => a.0.name.cmp(&b.0.name),
    });
    if rows.is_empty() {
        return Ok(vec!["ничего не нашлось".to_owned()]);
    }
    let mut lines = vec![format!(
        "объекты карты {}: {} (★ — нужен сюжету; камера — look <имя>)",
        scene.level.name,
        rows.len()
    )];
    for (object, kind, metres) in rows.iter().take(LIST_LIMIT) {
        let distance = metres.map_or(String::new(), |metres| format!(", {metres:.0} м"));
        let lock = match &object.lock {
            None => String::new(),
            Some(crate::level::scene::world::Lock::Open) => ", не заперто".to_owned(),
            Some(crate::level::scene::world::Lock::Locked { key, wisdom }) => {
                let mut ways = Vec::new();
                if let Some(key) = key {
                    ways.push(format!("ключ {key}"));
                }
                if let Some(wisdom) = wisdom {
                    ways.push(format!("интеллект от {}", wisdom.saturating_add(1)));
                }
                if ways.is_empty() {
                    ", заперто".to_owned()
                } else {
                    format!(", заперто ({})", ways.join(" или "))
                }
            }
        };
        lines.push(format!(
            "{} {} — {kind}{lock}{distance} ({:.0}, {:.0})",
            if object.plot { "★" } else { " " },
            object.name,
            object.position[0],
            object.position[1],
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
