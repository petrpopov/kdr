//! Объекты карты, с которыми игрок может взаимодействовать (двери, пульты, хранилища, терминалы, лифты), и отметка «нужен сюжету». Читают консоль (`objects`, `look`) и YOLO-подписи по Tab ([`crate::level::scene::ui`]).
//!
//! {ОТСТ порта}: у оригинала такого перечня нет — подписи по Tab он вешает только на людей и технику (`RealEntity`/`Person`/`Vehicle`, слот 21 = `sub_443F20`), а двери и пульты — `DynObject` без этого слота.
//! «Сюжет» — объект, использование которого слушает сценарий: стоит в `sscene_obj.txt` этой карты или в условии `on_use(<объект>)` загруженной кампании.
use crate::level::scene::*;
use std::collections::BTreeSet;

/// Один объект перечня; имя — один раз (у двери бывает две створки).
#[derive(Debug, Clone, PartialEq)]
pub(in crate::level::scene) struct InteractiveObject {
    /// Имя объекта `.mllev` (нижний регистр).
    pub(in crate::level::scene) name: String,
    /// Вид, как его пишет игра: подпись `use` из `str_res` («Автоматическая дверь»), иначе «Лифт»/«Терминал»/«Хранилище».
    pub(in crate::level::scene) label: String,
    /// Использование объекта слушает сценарий.
    pub(in crate::level::scene) plot: bool,
    /// Точка размещения (первое размещение имени).
    pub(in crate::level::scene) position: [f32; 3],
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

    /// Все объекты карты, которыми можно пользоваться, по имени; разрушенные не входят.
    pub(in crate::level::scene) fn interactive_objects(&self) -> Vec<InteractiveObject> {
        let plot = self.plot_objects();
        let mut seen = BTreeSet::new();
        let mut out = Vec::new();
        for object in self.objects.level.iter() {
            if object.name.is_empty() || !seen.insert(object.name.clone()) {
                continue;
            }
            if self.objects.level.is_destroyed(&object.name) {
                continue;
            }
            let label = if self.objects.lifts.contains_key(&object.name) {
                "Лифт".to_owned()
            } else if object.database.is_some() {
                "Терминал".to_owned()
            } else if let Some(key) = object.use_label.as_deref() {
                match self.level.strings.get(key) {
                    "" => key.to_owned(),
                    shown => shown.to_owned(),
                }
            } else if object.storage.is_some() {
                "Хранилище".to_owned()
            } else {
                // Неиспользуемый объект в перечень не идёт, даже если его имя есть в `on_use`: имя без карты, на чужой карте одноимённый объект (`console_04` яхты и `delichi_l1`).
                continue;
            };
            let Some(position) = self.object_point(&object.name) else {
                continue;
            };
            out.push(InteractiveObject {
                plot: plot.contains(&object.name),
                name: object.name.clone(),
                label,
                position,
            });
        }
        out
    }
}
