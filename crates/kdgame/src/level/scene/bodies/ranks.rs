//! Звания тел на уровне: таблица `scripts/ranks.txt`, повышение `add_rank` и имя звания для
//! экранов. Логика и адреса — [`crate::logic::ranks`], разбор — `docs/power-of-law-ranks.md`.

use crate::level::scene::*;
use crate::logic::ranks::{self, RankTable};

impl GameScene {
    /// Таблица званий ≙ синглтон `sub_5842D0`: читается при первом обращении и живёт со сценой.
    /// Нечитаемая — одна строка диагностики и `None` (глагол `add_rank` тогда ничего не делает,
    /// имя звания пустое).
    pub(in crate::level::scene) fn rank_table(&self) -> Option<&RankTable> {
        self.level
            .ranks
            .get_or_init(|| match RankTable::load(&self.level.assets) {
                Some(Ok(table)) => Some(table),
                Some(Err(error)) => {
                    self.tech_note(format!("{}: {error}", ranks::RANKS_PATH));
                    None
                }
                None => {
                    self.tech_note(format!("{}: нет файла", ranks::RANKS_PATH));
                    None
                }
            })
            .as_ref()
    }

    /// Показываемое имя звания тела `index` ≙ `*sub_5842D0() + 12 * sub_5166A0(тело)`. Пусто —
    /// нет тела или таблицы.
    pub(in crate::level::scene) fn rank_name_of(&self, index: usize) -> String {
        let Some(rank) = self.try_body(index).map(|placement| placement.rank) else {
            return String::new();
        };
        self.rank_table()
            .map(|table| table.name(rank).to_owned())
            .unwrap_or_default()
    }

    /// ≙ `PoL::AddRankAct` `0x630C60` → `sub_514510`. Тело ищется по имени
    /// ([`Self::body_by_sys_name`] ≙ `sub_5C6A50`); звание есть только у человека (слот `+0x14`
    /// сущности — контекст человека; у порта — [`Section::People`]). Изменилось звание — строка ленты
    /// `pol_add_rank` с ОТОБРАЖАЕМЫМ именем ({ДИЗ 0x5145F1: `[ctx+0x114]+0xC`, `+0x10`} — поле
    /// `+16` `HumanInfo`, оно же у `hero_name`, [`Self::shown_body_name`]). Событие `0x35`
    /// оригинала будит форму инвентаря на перерисовку; экраны порта перечитывают звание каждый кадр
    /// (`sync_in_game_screens`), поэтому отдельного события нет.
    pub(in crate::level::scene) fn promote_rank(&mut self, name: &str) -> Option<i32> {
        let index = self.body_by_sys_name(name)?;
        if self.try_body(index)?.section != Section::People {
            return None;
        }
        let next = self.rank_table()?.promote(self.try_body(index)?.rank);
        let placement = self.try_body_mut(index)?;
        if placement.rank == next {
            return None;
        }
        placement.rank = next;
        let template = self
            .level
            .strings
            .get(ranks::ADD_RANK_MESSAGE_KEY)
            .to_owned();
        let line = ranks::add_rank_line(&template, &self.shown_body_name(index));
        if !line.is_empty() {
            self.post_message(line);
        }
        Some(next)
    }

    /// Шов прогонщика: звание тела по `sys_name` и его показываемое имя; `None` — тела нет.
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_rank(&self, name: &str) -> Option<(i32, String)> {
        let index = self.body_by_sys_name(name)?;
        Some((self.try_body(index)?.rank, self.rank_name_of(index)))
    }

    /// Шов прогонщика: глагол `add_rank(name)` тем же входом, которым его зовёт скрипт
    /// ([`crate::logic::pol::world::ScriptWorld::add_rank`]).
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_add_rank(&mut self, name: &str) -> Option<i32> {
        crate::logic::pol::world::ScriptWorld::add_rank(self, name)
    }

    /// Шов прогонщика: значение счётчика кампании (у ВЗ «очки престижа» — счётчик `rank` из
    /// `a_system.act`); `None` — нет кампании или счётчика.
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_campaign_counter(&self, name: &str) -> Option<i32> {
        crate::logic::pol::runtime::peek(|campaign| campaign.counter(name)).flatten()
    }

    /// Шов прогонщика: поставить в очередь именованный акт кампании, как его ставит сработавший
    /// триггер (проверка сцен без условий запуска). `false` — акта нет.
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_run_campaign_act(&mut self, name: &str) -> bool {
        crate::logic::pol::runtime::with(&self.level.assets, |campaign| {
            campaign.debug_run_act(name)
        })
    }

    /// Шов прогонщика: записать счётчик кампании (с уведомлением триггеров, как пишет акт).
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_set_campaign_counter(&mut self, name: &str, value: i32) -> bool {
        crate::logic::pol::runtime::with(&self.level.assets, |campaign| {
            campaign.debug_set_counter(name, value)
        })
    }
}
