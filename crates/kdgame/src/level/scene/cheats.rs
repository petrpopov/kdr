//! Читы и режим бога.

use crate::level::scene::*;
use crate::logic::pol::world::ScriptWorld;

impl GameScene {
    /// Адресат чита: `player` ([`Self::player_body`]), иначе первый живой боец отряда — чит-порт-онли, на карте без `player` он всё равно должен работать.
    pub(in crate::level::scene) fn cheat_target(&self) -> Option<usize> {
        self.player_body()
            .or_else(|| self.experience_recipients().first().copied())
    }

    /// Команда консоли `give`: выдать каждое названное имя в рюкзак тела `player`, а без него — первого живого бойца отряда ([`Self::cheat_target`]). Строки ответа идут в консоль.
    /// Имя разрешается по порядку (один словарь имён): 1) НАБОР `item_sets.txt` — дверь спавна рюкзаков; приоритет по данным: bring-имена владельца (`notebook`, `money500`) — имена наборов, в пяти предметных таблицах их нет, и оригинальный `ThingsFinder` разрешает bring-имя именно по `item_sets.txt`; 2) одиночное имя пяти таблиц — удобство чита, порт-онли.
    /// ⚠️ Скриптовый `give` (`Self::give` ≙ `sub_5C6E70`) одиночных имён НЕ понимает: резолвер оригинала `sub_537C60` читает только `item_sets.txt`, поэтому чит резолвит одиночное имя сам ([`ItemTables::kind_of`] + [`carried::Carried::from_kind`]).
    /// Мусорное имя — диагноз и пропуск; паники нет.
    pub(in crate::level::scene) fn cheat_give(
        &mut self,
        target: Option<usize>,
        names: &[&str],
    ) -> Vec<String> {
        let sets = match ItemSets::load(&self.level.assets) {
            Ok(sets) => sets,
            Err(error) => {
                return vec![format!(
                    "item_sets.txt не прочитан ({error}); ничего не выдано"
                )]
            }
        };
        let mut out = Vec::new();
        for name in names {
            self.give_cheat_name(&sets, target, name, &mut out);
        }
        out
    }

    /// Выдаёт одно имя: набор `item_sets.txt` либо одиночное имя пяти таблиц; ответ дописывается в `out`.
    fn give_cheat_name(
        &mut self,
        sets: &ItemSets,
        target: Option<usize>,
        name: &str,
        out: &mut Vec<String>,
    ) {
        let Some(set) = sets.get(name) else {
            // Не набор — одиночное имя пяти таблиц, удобство чита: у оригинала `give` одиночных имён не знает (`sub_537C60` читает только item_sets.txt), поэтому через [`Self::give`] имя не идёт.
            let resolved = self.level.item_tables.kind_of(name).and_then(|kind| {
                crate::logic::carried::Carried::from_kind(name, kind, &self.level.item_tables)
            });
            let Some(thing) = resolved else {
                out.push(format!(
                    "{name}: ни в item_sets.txt, ни в пяти таблицах предметов такого имени нет; пропущено"
                ));
                return;
            };
            let Some(target) = target.or_else(|| self.cheat_target()) else {
                out.push(format!("живого бойца отряда нет, {name} не выдан"));
                return;
            };
            let owner = self
                .try_body(target)
                .map(|body| body.sys_name.clone())
                .unwrap_or_default();
            let Some(body) = self.try_body_mut(target) else {
                return;
            };
            let what = format!("{thing:?}");
            match body
                .inventory
                .insert(crate::logic::death::Group::Backpack, thing)
            {
                Ok(slot) => out.push(format!("{name} -> {owner}, рюкзак, слот {slot} ({what})")),
                Err(_) => out.push(format!("{name} -> {owner}: рюкзак отказал")),
            }
            return;
        };
        // Дверь спавна рюкзаков: мгновенный снимок набора -> свои (`Carried`) вещи.
        let instantiated =
            crate::logic::inventory::instantiate(&set.script, &self.level.item_tables);
        for unresolved in &instantiated.unresolved {
            out.push(format!(
                "набор {name} называет {} -- ни в одной таблице его нет, пропущено",
                unresolved.name
            ));
        }
        let things: Vec<crate::logic::carried::Carried> = instantiated
            .items
            .iter()
            .map(crate::logic::carried::Carried::from_instance)
            .collect();
        // Деньги у оригинала — СЧЁТЧИК КОШЕЛЬКА отряда (`sub_628CB0`/`sub_628CE0`), и bring-скан читает только кошелёк: money-нога набора идёт в [`Self::give_money`] до заёма тела, вещами остаются рюкзак и слоты.
        let mut money_sum: i32 = 0;
        let things: Vec<crate::logic::carried::Carried> = things
            .into_iter()
            .filter(|thing| match thing {
                crate::logic::carried::Carried::Money(amount) => {
                    // Голое `money()` без количества у оригинала — ноль (sub_53D8F0).
                    money_sum = money_sum.saturating_add(amount.unwrap_or(0));
                    false
                }
                _ => true,
            })
            .collect();
        if money_sum != 0 {
            out.push(format!(
                "набор {name} -- деньги ({money_sum}) идут в кошелёк отряда, не в рюкзак"
            ));
            self.give_money(money_sum);
        }
        let Some(target) = target.or_else(|| self.cheat_target()) else {
            out.push(format!("живого бойца отряда нет, набор {name} не выдан"));
            return;
        };
        let owner = self
            .try_body(target)
            .map(|body| body.sys_name.clone())
            .unwrap_or_default();
        let Some(body) = self.try_body_mut(target) else {
            return;
        };
        for thing in things {
            let what = format!("{thing:?}");
            match body
                .inventory
                .insert(crate::logic::death::Group::Backpack, thing)
            {
                Ok(slot) => out.push(format!("{name} -> {owner}, рюкзак, слот {slot} ({what})")),
                Err(_) => out.push(format!(
                    "{name} -> {owner}: рюкзак отказал, пропущено ({what})"
                )),
            }
        }
    }
}

impl GameScene {
    /// Консольные `money_set`/`money_add` {ОТСТ добавка порта}: записать в кошелёк отряда ровно `amount` (не ниже 0) тем же сеттером, что торговля и скриптовый `money()` (`sub_52F9E0`, [`crate::logic::trade::Purse::set`]). Кошелёк едет в сейв куском `logic_money`. Возвращает (было, стало); при выключенном счёте денег (`byte_703F5C`) сеттер молчит — отказ.
    pub(in crate::level::scene) fn cheat_set_money(
        &mut self,
        amount: i64,
    ) -> Result<(i32, i32), String> {
        let before = self.trade.purse.amount();
        if !self.trade.purse.saved().enabled {
            return Err("деньги в этой игре не считаются (кошелёк выключен)".to_owned());
        }
        let value = i32::try_from(amount.max(0)).unwrap_or(i32::MAX);
        self.trade.purse.set(value);
        Ok((before, self.trade.purse.amount()))
    }
}

/// Здоровье, которое чит-клавиша `A` записывает живым бойцам отряда поверх родного максимума.
pub(in crate::level::scene) const CHEAT_HP: i32 = 999;

/// Очки действия, которые чит-клавиша `O` записывает живым бойцам отряда «на ход» — до ближайшего начала хода стороны.
pub(in crate::level::scene) const CHEAT_MP: i32 = 999;
