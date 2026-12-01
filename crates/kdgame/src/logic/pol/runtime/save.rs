//! Снимок и применение сохранения среды сценариев.

use super::*;

impl PolRuntime {
    /// Снять живое состояние кампании в [`super::saves::SavePol`](crate::logic::pol::saves::SavePol) (Persistent-половина сейва:
    /// `logic_news`, `logic_diary`, `PoL::Persistent` — Trigger.fired, Counter.value, Cond-узлы,
    /// Quest, Task, eliminate-наблюдаемые, зеркала мира). Звать, когда «мир осел»: очередь актов,
    /// журнал `fired` и bring-выдачи пусты и в файл не идут. Счётчики и триггеры — поимённо,
    /// условия/квесты/задачи — поиндексно; состав — `super::saves`.
    #[must_use]
    pub fn snapshot(&self) -> SavePol {
        SavePol {
            counters: self
                .registry
                .counters
                .iter()
                .filter_map(|node| {
                    node.name.as_ref().map(|name| SaveCounter {
                        name: name.clone(),
                        value: node.value,
                    })
                })
                .collect(),
            triggers: self
                .registry
                .triggers
                .iter()
                .map(|node| SaveTrigger {
                    name: node.name.clone(),
                    fired: node.fired,
                })
                .collect(),
            conditions: self
                .registry
                .conditions
                .iter()
                .map(|node| SaveCond {
                    initial: node.initial,
                    internal: node.internal,
                    state: node.state,
                    enabled: node.enabled,
                })
                .collect(),
            quests: self
                .registry
                .quests
                .iter()
                .map(|slot| SaveQuest {
                    enabled: slot.node.enabled,
                    master: slot.node.master,
                    state: slot.node.state,
                    task_states: slot.node.task_states,
                    short_circuit: slot.node.short_circuit,
                    pre_success_talk: slot.node.pre_success_talk,
                })
                .collect(),
            tasks: self
                .registry
                .task_nodes
                .iter()
                .map(|node| SaveTask {
                    internal: node.internal(),
                    published: node.published(),
                    enabled: node.enabled(),
                    condition_owned: node.condition_owned,
                    // Одна строка на наблюдаемое ТЕЛО (одноимённые повторяются): номера тел живут
                    // один визит, сейв хранит только имена — формат `Vec<String>` прежний.
                    watched: node.watched.iter().map(|w| w.name.clone()).collect(),
                })
                .collect(),
            context_level: self.registry.level.clone(),
            context_phase: self.registry.phase,
            context_episode: self.registry.episode,
            heroes: self.registry.heroes.clone(),
            corpses: self.registry.corpses.clone(),
            journal: SaveJournal {
                last_id: self.journal.diary().last_id(),
                records: self.journal.diary().records().to_vec(),
                keys: self
                    .journal
                    .keys()
                    .filter_map(|key| self.journal.find(key).map(|entry| (key.to_owned(), entry)))
                    .collect(),
            },
            journal_stamp: self.journal_stamp,
            news: self.news.items().to_vec(),
            talks: self.talks,
        }
    }

    /// Перезаписать живое состояние кампании из снимка (зовёт `runtime::restore` поверх заново
    /// собранного реестра). Перезапись ТИХАЯ: поля пишутся напрямую, без
    /// `counter_set`/`set_context`/ `cond_set_enabled` — загрузка не должна поднять граф и
    /// переиграть одноразовые `strigger`. Производные состояния не пересчитываются, они сами в
    /// файле. `reset` здесь нельзя: он потерял бы состояние между «пересобрать» и «перезаписать».
    ///
    /// # Errors
    /// [`PolSaveError`] на первом не сошедшемся поиндексном куске (сейв от другой кампании, ≙
    /// `Wrong save version`).
    pub fn apply_save(&mut self, save: &SavePol) -> Result<(), PolSaveError> {
        // Сейв, записанный до добавочного файла правок данных: его узлы — префикс реестра (файл
        // правок сортируется последним), хвост остаётся свежим от разбора.
        let shape = (save.conditions.len(), save.quests.len(), save.tasks.len());
        if self.base_shape == Some(shape) {
            self.apply_save_unchecked(save);
            return Ok(());
        }
        if save.conditions.len() != self.registry.condition_count() {
            return Err(PolSaveError::Conditions {
                saved: save.conditions.len(),
                registry: self.registry.condition_count(),
            });
        }
        if save.quests.len() != self.registry.quest_count() {
            return Err(PolSaveError::Quests {
                saved: save.quests.len(),
                registry: self.registry.quest_count(),
            });
        }
        if save.tasks.len() != self.registry.task_node_count() {
            return Err(PolSaveError::Tasks {
                saved: save.tasks.len(),
                registry: self.registry.task_node_count(),
            });
        }
        self.apply_save_unchecked(save);
        Ok(())
    }

    /// Запись [`SavePol`] без сверки длин: вызывающий уже убедился, что поиндексные куски ложатся
    /// на реестр (целиком или префиксом).
    fn apply_save_unchecked(&mut self, save: &SavePol) {
        // Счётчики — поимённо, прямо в `+16`; гейты и `initial` остаются от разбора.
        for saved in &save.counters {
            if let Some(id) = self.registry.counter_by_name(&saved.name) {
                self.registry.counters[id.index()].value = saved.value;
            }
        }
        // Триггеры — поимённо: `fired` восстановлен до первого сигнала, иначе одноразовый
        // `strigger` сработал бы второй раз.
        for saved in &save.triggers {
            if let Some(id) = self.registry.trigger_by_name(&saved.name) {
                self.registry.triggers[id.index()].fired = saved.fired;
            }
        }
        for (index, cond) in save.conditions.iter().enumerate() {
            let node = &mut self.registry.conditions[index];
            node.initial = cond.initial;
            node.internal = cond.internal;
            node.state = cond.state;
            node.enabled = cond.enabled;
        }
        for (index, quest) in save.quests.iter().enumerate() {
            let node = &mut self.registry.quests[index].node;
            node.enabled = quest.enabled;
            node.master = quest.master;
            node.state = quest.state;
            node.task_states = quest.task_states;
            node.short_circuit = quest.short_circuit;
            node.pre_success_talk = quest.pre_success_talk;
        }
        for (index, task) in save.tasks.iter().enumerate() {
            let node = &mut self.registry.task_nodes[index];
            node.restore_state(task.internal, task.published, task.enabled);
            node.condition_owned = task.condition_owned;
            // Записи без номера: их привяжет спавн-проход входа, а без него — деструкция тела того
            // же имени (`Registry::eliminate_destroy`). Старый сейв (имя один раз на всех
            // одноимённых) даёт одну запись; спавн-проход добавит остальным телам свои.
            node.watched = task
                .watched
                .iter()
                .map(|name| crate::logic::pol::task::Watched {
                    name: name.clone(),
                    entity: None,
                })
                .collect();
        }
        // Хвост реестра ВЗ (`zzz_vz_patches.act`) в старом сейве
        // отсутствует: его условия построены при загрузке с нулевыми счётчиками и после тихой
        // перезаписи остались бы ложными навсегда. Пересчитываем ТОЛЬКО новые узлы, а префикс
        // возвращаем из сейва: старые состояния не трогаются, уведомлений нет, одноразовые
        // триггеры не переигрываются. Уровень на время пересчёта пуст — `context(...)` хвоста
        // получит фронт от [`Self::enter_level`], а не сработает молча при загрузке. {ВЫВ ПОРТА}
        let saved_level = save.context_level.clone();
        self.registry.level.clear();
        self.registry.phase = save.context_phase;
        self.registry.episode = save.context_episode;
        self.registry.heroes = save.heroes.clone();
        self.registry.corpses = save.corpses.clone();
        if self.refresh_vz_tail && save.conditions.len() < self.registry.condition_count() {
            let base_conditions = self.registry.conditions[..save.conditions.len()].to_vec();
            self.registry.cond_init_all();
            for (node, saved) in self.registry.conditions.iter_mut().zip(base_conditions) {
                *node = saved;
            }
        }
        self.registry.level = saved_level;
        // `sub_5C2A50`: сброс кампании `sub_5C2970` (журнал — `sub_5CBCF0`) до чтения ключей.
        self.journal.clear();
        self.journal.restore(
            save.journal.last_id,
            save.journal.records.clone(),
            save.journal.keys.clone(),
        );
        self.news.restore(save.news.clone());
        self.journal_stamp = save.journal_stamp;
        self.talks = save.talks;
        // Двойник зеркала `context(...)`: [`Self::enter_level`] пишет оба, загрузка обязана тоже.
        self.level = if save.context_level.is_empty() {
            None
        } else {
            Some(save.context_level.clone())
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `sub_5C2A50` {ДИЗ}: загрузка сначала сбрасывает кампанию (`sub_5C2970` → `sub_5CBCF0`), потом читает ключи. Ключ, которого в сейве нет, после загрузки не живёт, а запись журнала берёт номер из сейва.
    #[test]
    fn loading_a_save_forgets_quest_keys_the_save_does_not_carry() {
        let mut runtime = PolRuntime::from_sources(Vec::new());
        let save = runtime.snapshot();
        runtime
            .journal
            .add_rec("stale_quest", "Тема", "Запись")
            .expect("новый ключ");
        runtime.apply_save(&save).expect("сейв той же кампании");
        assert!(
            runtime.journal.find("stale_quest").is_none(),
            "журнал очищен до чтения ключей сейва"
        );
        let made = runtime
            .journal
            .add_rec("next_quest", "Тема", "Запись")
            .expect("новый ключ");
        assert_eq!(
            made.theme_id,
            save.journal.last_id + 1,
            "номера идут от сейва"
        );
    }
}
