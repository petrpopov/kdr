//! Читы и режим бога.

use crate::level::scene::*;

/// Имя файла чит-выдачи предметов ([`GameScene::cheat_give_items`]) в рабочем
/// каталоге процесса игры — там, откуда игра запущена (`cargo run` из корня копии —
/// значит в корне копии; бинарь напрямую — значит рядом с местом запуска).
pub(in crate::level::scene) const CHEATS_FILE_NAME: &str = "cheats.txt";

/// Шаблон, который [`GameScene::cheat_give_items`] пишет вместо отсутствующего
/// [`CHEATS_FILE_NAME`] — два закомментированных примера владельца (`notebook`,
/// `money500`) и правило чтения строк. Всё закомментировано: создание шаблона само по
/// себе ничего не выдаёт.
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

/// Здоровье, которое чит-клавиша `A` записывает живым бойцам отряда поверх
/// родного максимума. Поле `i32` — влезает с запасом.
pub(in crate::level::scene) const CHEAT_HP: i32 = 999;

/// Очки действия, которые чит-клавиша `O` записывает живым бойцам отряда
/// «на ход» — до ближайшего начала хода стороны.
pub(in crate::level::scene) const CHEAT_MP: i32 = 999;

impl GameScene {
    /// Что искать и создавать: путь [`Self::cheats_path`] или `cheats.txt` рабочего
    /// каталога. Абсолютную форму печатает отладочный вывод — владелец видит путь глазами.
    pub(in crate::level::scene) fn cheats_file_path(&self) -> std::path::PathBuf {
        self.cheats_path
            .clone()
            .unwrap_or_else(|| std::path::PathBuf::from(CHEATS_FILE_NAME))
    }

    /// чит-клавиша `D`: перечитать `cheats.txt` и выдать каждый названный
    /// предмет в рюкзак первого живого бойца отряда ([`Self::player_body`] ≙
    /// `sub_5C6B40`, адресат скриптового `give` без цели). Спека —
    /// `docs/superpowers/specs/2026-09-04-kdr75-window-cheats.md` §4.4.
    ///
    /// Порядок разрешения имени (тот же словарь имён, второй не заводится):
    /// 1. НАБОР `item_sets.txt` — дверь спавна рюкзаков (`ItemSets` →
    ///    `inventory::instantiate` → `Carried::from_instance`). Приоритет — по данным:
    ///    bring-имена владельца (`notebook`, `money500`) — имена наборов, в пяти
    ///    предметных таблицах их нет, и оригинальный `ThingsFinder` разрешает
    ///    bring-имя именно по `item_sets.txt` (`recon-bring-tract` §1);
    /// 2. одиночное имя пяти таблиц — порт-онли удобство чита (спека KDR-75 §4.4).
    ///    ⚠️ Скриптовый `give` ([`Self::give`] ≙ `sub_5C6E70`) одиночные имена
    ///    больше НЕ понимает — у оригинала резолвер `sub_537C60` читает только
    ///    `item_sets.txt` (фолбэк на несуществующий `scripts/spawn/item_sets.txt` ничего
    ///    не добавляет) — поэтому чит резолвит одиночное имя сам, через
    ///    [`ItemTables::kind_of`] + [`carried::Carried::from_kind`].
    ///
    /// Файла нет — создаётся шаблон с двумя закомментированными примерами и в отладочный
    /// вывод печатается абсолютный путь; мусорное имя — диагноз и пропуск; пустые строки
    /// и `#`-комментарии пропускаются. Ничего из этого не паникует.
    pub(in crate::level::scene) fn cheat_give_items(&mut self) {
        use crate::logic::pol::world::ScriptWorld;
        let path = self.cheats_file_path();
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                if let Err(write_error) = std::fs::write(&path, CHEATS_TEMPLATE) {
                    eprintln!(
                        "kdr level {}: cheats: шаблон {} не записан ({write_error})",
                        self.level_name,
                        path.display()
                    );
                    return;
                }
                let absolute = std::fs::canonicalize(&path).unwrap_or_else(|_| {
                    std::env::current_dir()
                        .map(|dir| dir.join(&path))
                        .unwrap_or_else(|_| path.clone())
                });
                eprintln!(
                    "kdr level {}: cheats: шаблон создан по пути {} -- впиши предмета, сними # и нажми ещё раз",
                    self.level_name,
                    absolute.display()
                );
                return;
            }
            Err(error) => {
                eprintln!(
                    "kdr level {}: cheats: {} не прочитан ({error}); ничего не выдано",
                    self.level_name,
                    path.display()
                );
                return;
            }
        };
        let names: Vec<&str> = text
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .collect();
        if names.is_empty() {
            eprintln!(
                "kdr level {}: cheats: {} не называет ни одного предмета (все строки пусты или закомментированы)",
                self.level_name,
                path.display()
            );
            return;
        }
        let sets = match ItemSets::load(&self.assets) {
            Ok(sets) => sets,
            Err(error) => {
                eprintln!(
                    "kdr level {}: cheats: item_sets.txt не прочитан ({error}); ничего не выдано",
                    self.level_name
                );
                return;
            }
        };
        // Локальная копия имени уровня: диагностике внутри цикла выдачи нужна своя строка,
        // пока жив изменяемый заём тела (`try_body_mut`).
        let level = self.level_name.clone();
        for name in names {
            let Some(set) = sets.get(name) else {
                // Не набор -- одиночное имя пяти таблиц, порт-онли удобство чита
                // (у оригинала `give` одиночных имён не бывает -- `sub_537C60`
                // читает только item_sets.txt, поэтому через [`Self::give`] имя не идёт).
                let resolved = self.item_tables.kind_of(name).and_then(|kind| {
                    crate::logic::carried::Carried::from_kind(name, kind, &self.item_tables)
                });
                let Some(thing) = resolved else {
                    eprintln!(
                        "kdr level {}: cheats: {name} -- ни в item_sets.txt, ни в пяти таблицах \
                         предметов такого имени нет; пропущено",
                        level
                    );
                    continue;
                };
                let Some(target) = self.player_body() else {
                    eprintln!(
                        "kdr level {}: cheats: живого бойца отряда нет, {name} не выдан",
                        level
                    );
                    continue;
                };
                let owner = self
                    .try_body(target)
                    .map(|body| body.sys_name.clone())
                    .unwrap_or_default();
                let Some(body) = self.try_body_mut(target) else {
                    continue;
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
                continue;
            };
            // Дверь спавна рюкзаков: мгновенный снимок набора -> свои (`Carried`) вещи.
            let instantiated = crate::logic::inventory::instantiate(&set.script, &self.item_tables);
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
            // KDR-77-стык: деньги у оригинала — СЧЁТЧИК КОШЕЛЬКА отряда
            // (`sub_628CB0`/`sub_628CE0`), и bring-скан читает только кошелёк —
            // money-нога набора идёт в [`Self::give_money`] до заёма тела, вещами
            // остаются рюкзак и слоты.
            let mut money_sum: i32 = 0;
            let things: Vec<crate::logic::carried::Carried> = things
                .into_iter()
                .filter(|thing| match thing {
                    crate::logic::carried::Carried::Money(amount) => {
                        // Голое `money()` без количества у оригинала -- ноль (sub_53D8F0).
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
            let Some(target) = self.player_body() else {
                eprintln!(
                    "kdr level {}: cheats: живого бойца отряда нет, набор {name} не выдан",
                    level
                );
                continue;
            };
            let owner = self
                .try_body(target)
                .map(|body| body.sys_name.clone())
                .unwrap_or_default();
            let Some(body) = self.try_body_mut(target) else {
                continue;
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
}
