//! Читы и режим бога.

use crate::level::scene::*;

impl GameScene {
    /// Адресат чита: `player` ([`Self::player_body`]), иначе первый живой боец отряда — чит-порт-онли, на карте без `player` он всё равно должен работать.
    pub(in crate::level::scene) fn cheat_target(&self) -> Option<usize> {
        self.player_body()
            .or_else(|| self.experience_recipients().first().copied())
    }

    /// Что искать и создавать: путь [`DebugFlags::cheats_path`] или `cheats.txt` рабочего каталога. Абсолютную форму печатает отладочный вывод.
    pub(in crate::level::scene) fn cheats_file_path(&self) -> std::path::PathBuf {
        self.debug
            .cheats_path
            .clone()
            .unwrap_or_else(|| std::path::PathBuf::from(CHEATS_FILE_NAME))
    }

    /// Чит-клавиша `D`: перечитать `cheats.txt` и выдать каждый названный предмет в рюкзак тела `player`, а без него — первого живого бойца отряда ([`Self::cheat_target`]).
    /// Имя разрешается по порядку (один словарь имён): 1) НАБОР `item_sets.txt` — дверь спавна рюкзаков; приоритет по данным: bring-имена владельца (`notebook`, `money500`) — имена наборов, в пяти предметных таблицах их нет, и оригинальный `ThingsFinder` разрешает bring-имя именно по `item_sets.txt`; 2) одиночное имя пяти таблиц — удобство чита, порт-онли.
    /// ⚠️ Скриптовый `give` (`Self::give` ≙ `sub_5C6E70`) одиночных имён НЕ понимает: резолвер оригинала `sub_537C60` читает только `item_sets.txt`, поэтому чит резолвит одиночное имя сам ([`ItemTables::kind_of`] + [`carried::Carried::from_kind`]).
    /// Файла нет — создаётся шаблон с двумя закомментированными примерами, абсолютный путь печатается; мусорное имя — диагноз и пропуск; пустые строки и `#`-комментарии пропускаются; паники нет.
    pub(in crate::level::scene) fn cheat_give_items(&mut self) {
        let path = self.cheats_file_path();
        let Some(text) = self.read_cheats_text(&path) else {
            return;
        };
        let names: Vec<&str> = text
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .collect();
        if names.is_empty() {
            eprintln!(
                "kdr level {}: cheats: {} не называет ни одного предмета (все строки пусты или закомментированы)",
                self.level.name,
                path.display()
            );
            return;
        }
        let sets = match ItemSets::load(&self.level.assets) {
            Ok(sets) => sets,
            Err(error) => {
                eprintln!(
                    "kdr level {}: cheats: item_sets.txt не прочитан ({error}); ничего не выдано",
                    self.level.name
                );
                return;
            }
        };
        // Локальная копия имени уровня: диагностике внутри цикла выдачи нужна своя строка, пока жив изменяемый заём тела (`try_body_mut`).
        let level = self.level.name.clone();
        for name in names {
            self.give_cheat_name(&sets, &level, name);
        }
    }

    /// Читает `cheats.txt`; нет файла — пишет шаблон и отвечает `None`, как и любая ошибка чтения.
    fn read_cheats_text(&self, path: &std::path::Path) -> Option<String> {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                if let Err(write_error) = std::fs::write(path, CHEATS_TEMPLATE) {
                    eprintln!(
                        "kdr level {}: cheats: шаблон {} не записан ({write_error})",
                        self.level.name,
                        path.display()
                    );
                    return None;
                }
                let absolute = std::fs::canonicalize(path).unwrap_or_else(|_| {
                    std::env::current_dir()
                        .map(|dir| dir.join(path))
                        .unwrap_or_else(|_| path.to_path_buf())
                });
                eprintln!(
                    "kdr level {}: cheats: шаблон создан по пути {} -- впиши предмета, сними # и нажми ещё раз",
                    self.level.name,
                    absolute.display()
                );
                return None;
            }
            Err(error) => {
                eprintln!(
                    "kdr level {}: cheats: {} не прочитан ({error}); ничего не выдано",
                    self.level.name,
                    path.display()
                );
                return None;
            }
        };
        Some(text)
    }

    /// Выдаёт одну строку чита: набор `item_sets.txt` либо одиночное имя пяти таблиц.
    fn give_cheat_name(&mut self, sets: &ItemSets, level: &str, name: &str) {
        use crate::logic::pol::world::ScriptWorld;
        let Some(set) = sets.get(name) else {
            // Не набор — одиночное имя пяти таблиц, удобство чита: у оригинала `give` одиночных имён не знает (`sub_537C60` читает только item_sets.txt), поэтому через [`Self::give`] имя не идёт.
            let resolved = self.level.item_tables.kind_of(name).and_then(|kind| {
                crate::logic::carried::Carried::from_kind(name, kind, &self.level.item_tables)
            });
            let Some(thing) = resolved else {
                eprintln!(
                    "kdr level {}: cheats: {name} -- ни в item_sets.txt, ни в пяти таблицах \
                         предметов такого имени нет; пропущено",
                    level
                );
                return;
            };
            let Some(target) = self.cheat_target() else {
                eprintln!(
                    "kdr level {}: cheats: живого бойца отряда нет, {name} не выдан",
                    level
                );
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
                Ok(slot) => eprintln!(
                    "kdr level {}: cheats: {name} -> {owner}, рюкзак, слот {slot} ({what})",
                    level
                ),
                Err(_) => eprintln!(
                    "kdr level {}: cheats: {name} -> {owner}: рюкзак отказал",
                    level
                ),
            }
            return;
        };
        // Дверь спавна рюкзаков: мгновенный снимок набора -> свои (`Carried`) вещи.
        let instantiated =
            crate::logic::inventory::instantiate(&set.script, &self.level.item_tables);
        for unresolved in &instantiated.unresolved {
            eprintln!(
                    "kdr level {}: cheats: набор {name} называет {} -- ни в одной таблице его нет, пропущено",
                    level, unresolved.name
                );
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
            eprintln!(
                    "kdr level {}: cheats: набор {name} -- деньги ({money_sum}) идут в кошелёк отряда, не в рюкзак",
                    level
                );
            self.give_money(money_sum);
        }
        let Some(target) = self.cheat_target() else {
            eprintln!(
                "kdr level {}: cheats: живого бойца отряда нет, набор {name} не выдан",
                level
            );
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
            let outcome = body
                .inventory
                .insert(crate::logic::death::Group::Backpack, thing);
            match outcome {
                Ok(slot) => eprintln!(
                    "kdr level {}: cheats: {name} -> {owner}, рюкзак, слот {slot} ({what})",
                    level
                ),
                Err(_) => eprintln!(
                    "kdr level {}: cheats: {name} -> {owner}: рюкзак отказал, пропущено ({what})",
                    level
                ),
            }
        }
    }
}

/// Имя файла чит-выдачи ([`GameScene::cheat_give_items`]) в рабочем каталоге процесса — там, откуда игра запущена.
pub(in crate::level::scene) const CHEATS_FILE_NAME: &str = "cheats.txt";

/// Шаблон, который [`GameScene::cheat_give_items`] пишет вместо отсутствующего [`CHEATS_FILE_NAME`]: два закомментированных примера (`notebook`, `money500`) и правило чтения строк; сам по себе ничего не выдаёт.
pub(in crate::level::scene) const CHEATS_TEMPLATE: &str = "\
# cheats.txt -- отладочная выдача предметов порта (клавиша D в тактическом слое).
# По одной строке на предмет: имя НАБОРА из Scripts/Logic/item_sets.txt
# (notebook, money500, ...) или одиночное имя из weapons/ammunition/armors/
# equipment/grenades (k52, amc4, ...).
# Пустые строки и строки с # в начале пропускаются; файл перечитывается КАЖДЫМ нажатием.
# Сними # с нужной строки и нажми D ещё раз:
# notebook
# money500
";

/// Здоровье, которое чит-клавиша `A` записывает живым бойцам отряда поверх родного максимума.
pub(in crate::level::scene) const CHEAT_HP: i32 = 999;

/// Очки действия, которые чит-клавиша `O` записывает живым бойцам отряда «на ход» — до ближайшего начала хода стороны.
pub(in crate::level::scene) const CHEAT_MP: i32 = 999;
