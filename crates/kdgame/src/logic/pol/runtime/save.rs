//! Снимок и применение сохранения среды сценариев.

use super::*;

impl PolRuntime {
    /// Снять живое состояние кампании в сериализуемый снимок
    /// [`super::saves::SavePol`]. ≙ Persistent-половина кусков §1.1 проекта сейвов:
    /// `logic_news` + `logic_diary` напрямую и носитель «PoL::Persistent» (Trigger.fired,
    /// Counter.value, Cond-узлы, Quest, Task, eliminate-наблюдаемые, зеркала мира).
    ///
    /// Вызов гейтится «миром осел» (§4 проекта): очередь актов, `fired`-журнал и
    /// bring-выдачи к этому моменту пусты и в файл не идут — снимать можно в любой момент
    /// такого покоя, снимок консистентен.
    ///
    /// Счётчики и триггеры идут ПОИМЁННО, условия/квесты/задачи — ПОИНДЕКСНО (§3.5 проекта);
    /// состав и то, что НЕ сохраняется, — в доке [`super::saves`].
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
                    watched: node.watched.clone(),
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

    /// Перезаписать живое состояние кампании из снимка.
    /// Решение (а) проекта §5: лоад = пересборка реестра обычным путём + перезапись
    /// живых полей; этот метод — вторая половина, вызывает его [`runtime::restore`]
    /// (модульный вход) поверх РАНЕЕ пересобранного реестра. `reset` здесь не живёт:
    /// сброс живой игры между «пересобрать» и «перезаписать» потерял бы состояние.
    ///
    /// Перезапись ТИХАЯ: поля пишутся напрямую, без `counter_set`/`set_context`/
    /// `cond_set_enabled` и прочих нотификаций — лоад не имеет права поднять граф и
    /// переиграть одноразовые `strigger` (тест-приёмка 2 §6). Производные состояния
    /// (публикации условий, зеркала задач) не пересчитываются — они сами в файле.
    ///
    /// # Errors
    /// [`PolSaveError`] с первым не сошедшимся поиндексным куском — сейв от другой
    /// кампании (другой набор `.act`) смешивать нельзя, ≙ `Wrong save version`.
    pub fn apply_save(&mut self, save: &SavePol) -> Result<(), PolSaveError> {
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
        // Счётчики — поимённо: прямо в `+16`, гейты и `initial` остаются от разбора.
        for saved in &save.counters {
            if let Some(id) = self.registry.counter_by_name(&saved.name) {
                self.registry.counters[id.index()].value = saved.value;
            }
        }
        // Триггеры — поимённо: `fired` восстановлен ДО первого сигнала, поэтому
        // одноразовый `strigger` из сейва не срабатывает второй раз.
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
            node.watched = task.watched.clone();
        }
        // Зеркала мира — напрямую, тихо (см. док полей в [`super::registry`]).
        self.registry.level = save.context_level.clone();
        self.registry.phase = save.context_phase;
        self.registry.episode = save.context_episode;
        self.registry.heroes = save.heroes.clone();
        self.registry.corpses = save.corpses.clone();
        // Дневник и новости — целиком, вместе со штампами (тихие `restore` journal.rs).
        self.journal.restore(
            save.journal.last_id,
            save.journal.records.clone(),
            save.journal.keys.clone(),
        );
        self.news.restore(save.news.clone());
        self.journal_stamp = save.journal_stamp;
        self.talks = save.talks;
        // Двойник зеркала `context(...)`: [`Self::enter_level`] пишет оба, лоад обязан тоже.
        self.level = if save.context_level.is_empty() {
            None
        } else {
            Some(save.context_level.clone())
        };
        Ok(())
    }
}
