//! Облик тела по надетой броне: живая смена скина (`sub_5479D0` → `sub_449430`).

use crate::level::scene::*;
use crate::logic::people::SuitCode;

/// Код костюма по надетой броне: `sub_520630(&it, 2, 0x10)` = первый предмет группы Body класса 16 {ПСК sub_548020}; нет брони — `norm`, есть — колонка `suit` брони (`sub_4714C0`).
pub(in crate::level::scene) fn worn_suit(
    inventory: &crate::logic::death::Inventory<carried::Carried>,
    item_tables: &ItemTables,
) -> SuitCode {
    inventory
        .iter_group(crate::logic::death::Group::Body)
        .find_map(|(_, item)| item.armor(item_tables))
        .map_or(SuitCode::Norm, |armor| SuitCode::parse(&armor.suit))
}

impl GameScene {
    /// Вид тела `index`, который должна рисовать надетая сейчас броня; `None` — менять нечего.
    /// {ПСК sub_449430} пустая строка модели (`this[a2 + 6158] == 0`) не заменяет текущую: у тела без `Suit`/`Scuba` в `people.txt` облик остаётся прежним, а не откатывается к базовому. Торговцы и техника облика по броне не меняют (у них нет строки `people.txt`).
    #[must_use]
    pub(in crate::level::scene) fn active_body_kind(&self, index: usize) -> Option<usize> {
        let placement = self.try_body(index)?;
        let kinds = self.level.person_skin_kinds.get(&placement.sys_name)?;
        let code = worn_suit(&placement.inventory, &self.level.item_tables);
        kinds[code.index()]
    }

    /// Тела, чей облик расходится с тем, что рендеру сказали в прошлый раз, с видом, который они должны носить — запись обновляется, следующий кадр ничего не пушит. ДИФФ, как у пропа ([`Self::take_held_kind_changes`]): надеть/снять/заменить броню меняет инвентарь в десятке мест (инвентарь, торговля, подбор, скрипт), оригинал ставит бит `+0x1C & 2` у каждого и пересчитывает в `sub_548020`; порт перечитывает броню у дифф-обхода. Мёртвые тела пропускаются: склад трупа опустошён, облик остаётся ТЕМ, В КОТОРОМ ОН УМЕР ([`CorpseDisplay::body_kind`]).
    pub(in crate::level::scene) fn take_body_kind_changes(&mut self) -> Vec<(usize, usize)> {
        let mut changes = Vec::new();
        let numbers: Vec<usize> = self.body_numbers().collect();
        for index in numbers {
            if self.is_dead(index) {
                continue;
            }
            let Some(wanted) = self.active_body_kind(index) else {
                continue;
            };
            let Some(drawn) = self.drawn_body(index) else {
                continue;
            };
            let Some(snapshot) = self.world.prepared.characters.get(drawn).map(|c| c.kind) else {
                continue;
            };
            let Some(placement) = self.try_body_mut(index) else {
                continue;
            };
            if placement.drawn_body_kind.unwrap_or(snapshot) == wanted {
                continue;
            }
            placement.drawn_body_kind = Some(wanted);
            changes.push((index, wanted));
        }
        changes
    }

    /// Облик каждого тела для пересборки уровня — пятый разовый пуш ([`Self::all_body_transforms`] и соседи): инстанс собирается со слепочным видом загрузки, а [`PopulationPlacement::drawn_body_kind`](crate::logic::placement::PopulationPlacement::drawn_body_kind) помнит «рендеру уже сказали», поэтому без этого списка после пересборки возвращался бы облик времён загрузки. Выпадает тело, у которого слепок и так держит нужный вид. Труп берёт вид из дома ([`CorpseDisplay::body_kind`]).
    pub(in crate::level::scene) fn all_body_kinds(&self) -> Vec<(usize, usize)> {
        self.body_numbers()
            .filter(|&index| !self.is_dead(index))
            .filter_map(|index| {
                let drawn = self.drawn_body(index)?;
                let wanted = self.active_body_kind(index)?;
                if self.world.prepared.characters.get(drawn)?.kind == wanted {
                    return None;
                }
                Some((drawn, wanted))
            })
            .chain(self.orphaned_corpses().filter_map(|display| {
                let drawn = display.drawn?;
                let wanted = display.body_kind?;
                if self.world.prepared.characters.get(drawn)?.kind == wanted {
                    return None;
                }
                Some((drawn, wanted))
            }))
            .collect()
    }
}
