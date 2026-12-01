//! Входы мира и помощники ИИ с побочными эффектами — инхерентные методы [`GameScene`], вынесенные в дочерний модуль (он видит приватные поля сцены; отдельный файл, чтобы параллельные волны не гонялись за одним блоком).
//!
//! Контракты — Hex-Rays-тела кэша `$KDR_RECON_DIR` ({СЕГ} поверх {ПСК}):
//! * входы мира: `sub_5B8840` (точка аптечки), `sub_5B59A0` (предмет рядом), `sub_5B54F0`-достижимость, центр `sub_5A5730`/`sub_59FD00` (клетка обстрела);
//! * помощники: `sub_5B6320`/`sub_5B64B0`/`sub_5B6640` (подбор в радиусе 1.5 с ценой MP), `sub_5B67D0`, `sub_5B8460` (хвост WeaponTake), `sub_5B85B0` (самолечение), цена подъёма `sub_5278D0`.
//!
//! Маски классов предметов — биты [`crate::logic::carried::class`]: `sub_5B59A0` — 1|2|4 (ствол, патроны, граната); `sub_5B67D0`/`sub_5B6640` — 5 (ствол|граната); `sub_5B6320` — 2 (патроны); `sub_5B64B0` — 32 (аптечка).

use crate::logic::ai_inv;
use crate::logic::ai_node;
use crate::logic::ai_turn::AiWorld;
use crate::logic::carried;
use crate::logic::death::Group;
use crate::logic::items::ItemTables;
use crate::logic::placement::PopulationPlacement;

use super::{GameScene, TreatmentVerdict};

/// `sub_5B59A0`: маска запроса «предмет рядом» — ствол, патроны, граната.
pub(super) const GROUND_CLASS_WEAPONISH: i32 =
    carried::class::WEAPON | carried::class::AMMO | carried::class::GRENADE;
/// `sub_5B67D0`/`sub_5B6640`: маска «ствол или граната».
pub(super) const GROUND_CLASS_WEAPON_OR_GRENADE: i32 =
    carried::class::WEAPON | carried::class::GRENADE;
/// Маска точки сбора `thinkPatrol`/`thinkThingTake` — `sub_5B57C0(me, 35)`: ствол (1) | патроны (2) | аптечка (32).
pub(super) const GROUND_CLASS_RALLY: i32 =
    carried::class::WEAPON | carried::class::AMMO | carried::class::MEDIKIT;

impl GameScene {
    /// `sub_5B8840(node, &cell)` — «точка аптечки» `thinkBase`: `sub_5B5740(body, 32) < 2` (несёт МЕНЬШЕ ДВУХ аптечек) И `sub_5B57C0(body, &cell, 32)` (на земле есть лежащая аптечка — ближайшая, без ограничения радиуса).
    #[must_use]
    pub(super) fn ai_kit_site(&self, placement: &PopulationPlacement) -> Option<usize> {
        let carried_kits = placement
            .inventory
            .iter_items()
            .filter(|(_, item)| item.matches_class(carried::class::MEDIKIT))
            .count();
        if carried_kits >= 2 {
            return None;
        }
        self.ai_nearest_ground_hex(placement, carried::class::MEDIKIT)
    }

    /// `sub_5B57C0(body, &cell, mask)` — клетка БЛИЖАЙШЕГО лежащего предмета класса из маски: запрос без радиуса, минимум планарной дистанции до позиции тела (накопитель 10000.0, сравнение строгое — первый по порядку реестра остаётся при ничьей). Клетка — гекс рассеянной позиции предмета; вне сетки предмет пропускается.
    #[must_use]
    pub(super) fn ai_nearest_ground_hex(
        &self,
        placement: &PopulationPlacement,
        mask: i32,
    ) -> Option<usize> {
        let sealed = self.world.sealed_grid.as_ref()?;
        let mut best: Option<(f32, usize)> = None;
        for (_entry, ground) in self.objects.drops.iter() {
            if !ground.item.matches_class(mask) {
                continue;
            }
            let dx = ground.position[0] - placement.position[0];
            let dy = ground.position[1] - placement.position[1];
            let d2 = dx * dx + dy * dy;
            if best.is_some_and(|(best_d2, _)| d2 >= best_d2) {
                continue;
            }
            let (x, y) =
                crate::logic::hex::world_to_hex_coords(ground.position[0], ground.position[1]);
            let Ok(x) = usize::try_from(x) else {
                continue;
            };
            let Ok(y) = usize::try_from(y) else {
                continue;
            };
            if let Some(cell) = sealed.index(x, y) {
                best = Some((d2, cell));
            }
        }
        best.map(|(_, cell)| cell)
    }

    /// Честная достижимость клетки — PassField от тела, как у `sub_5B54F0` (`+12 != -1` = «клетка в волне, которую тело только что залило»). Зовётся из `sense` только для тел с целью и живым бюджетом: один флуд на тело-кадр, не на весь мир.
    #[must_use]
    pub(super) fn ai_hex_reachable(&self, body: usize, hex: usize) -> bool {
        let Some(mover) = self.try_body(body) else {
            return false;
        };
        let Some(field) = self.mover_wave(body, mover.hex) else {
            return false;
        };
        field.distance(hex).is_some()
    }

    /// Цена подъёма предмета — `sub_5278D0`: `ceil(вес * dword_703F1C)`, минимум 1. Коэффициент — `pick_up_mps_per_kg` из `unit_inv.txt` (`{ДИЗ 0x5278E8 mulss xmm0, [0x703F1C]}`, образ 1.0; [`crate::logic::unit_inv::UnitInvExtra::pick_up_mps_per_kg`]).
    #[must_use]
    pub(super) fn ai_pickup_cost(
        item: &carried::Carried,
        tables: &ItemTables,
        pick_up_mps_per_kg: f32,
    ) -> i32 {
        let weight = match item {
            carried::Carried::Weapon { weapon, .. } => tables
                .weapons
                .get(weapon.as_str())
                .map_or(0.0, |w| w.weight),
            // ⚠️ Вес пачки патронов (дизассемблер): у оригинала она тоже идёт по нулевому весу, то есть по минимуму цены «1». Цена `sub_5278D0` = `ceil(вес·коэф)`, вес предмета — vtable+20. У пачки (`AmmoThing`) это `sub_53BAE0` = `(count / AmmoInfo+120) · *(f32*)(AmmoInfo+36)`, где +120 — `basic_quality` (размер пачки: пишет загрузчик `sub_53DE10` с `0x0053E1DC lea eax,[esi+0x78]`; он же потолок перезарядки в `sub_544DC0`), а +36 не пишет никто: дизассемблер загрузчика ammunition.txt (`0x53DE10..0x53E4B0`) показывает ровно одиннадцать записей полей — +24 basic_cost, +28 item_width, +32 item_height, +100 basic_damage, +108 additional_damage, +116 range, +120 basic_quality, +124 falloff_level, +128 caliber, +132 damage_radius, +136 damage_falloff; колонки `weight` в таблице нет, конструктор `sub_534820` +36 не трогает. Чтение даёт 0.0 → `ceil(0)` → минимум «1» MP — то, что делает этот код. Слот 4 `sub_537A20` = `(basic_cost·count)/размер_пачки` — цена частичной пачки в магазине, к цене подъёма отношения не имеет.
            carried::Carried::Ammo { .. } => 0.0,
            carried::Carried::Grenade(name) => {
                tables.grenades.get(name.as_str()).map_or(0.0, |g| g.weight)
            }
            carried::Carried::Armor(name) => {
                tables.armors.get(name.as_str()).map_or(0.0, |a| a.weight)
            }
            carried::Carried::Implant(name)
            | carried::Carried::Camera(name)
            | carried::Carried::Shield(name)
            | carried::Carried::Scanner(name)
            | carried::Carried::Medikit {
                equipment: name, ..
            } => tables
                .equipment
                .get(name.as_str())
                .map_or(0.0, |e| e.weight),
            // Ключ/деньги/энциклопедия: `sub_5278D0` работает по vtable предмета и на нуле веса отвечает своим минимумом «1» — так же и здесь.
            carried::Carried::Key(_)
            | carried::Carried::Money(_)
            | carried::Carried::Info { .. } => 0.0,
        };
        let cost = (weight * pick_up_mps_per_kg).ceil();
        if cost < 1.0 {
            1
        } else {
            #[expect(
                clippy::cast_possible_truncation,
                reason = "the engine's own `(int)` on the ceil result"
            )]
            let cost = cost as i32;
            cost
        }
    }

    /// Тройня подбора `sub_5B6320`/`sub_5B64B0`/`sub_5B6640` — одна операция с маской: предметы классов из маски в радиусе 1.5 (`sub_545330`: `1069547520` = `1.5f`) берутся в РЮКЗАК (группа 7), каждая операция списывает свою цену MP (`sub_518DF0`), нехватка MP ПРЕРЫВАЕТ обход. `first_only` — ветка `sub_5B67D0` («первый попавшийся предмет маски 5»); её вне-боевую поблажку (`sub_5C3800 != 0`) ИИ-путь не спрашивает: тройня живёт только в бою.
    pub(super) fn ai_pick_up_ground(&mut self, body: usize, mask: i32, first_only: bool) -> bool {
        let Some(placement) = self.try_body(body) else {
            return false;
        };
        let here = placement.position;
        let entries: Vec<usize> = self
            .objects
            .drops
            .iter()
            .filter(|(_, ground)| {
                ground.item.matches_class(mask) && Self::within_pickup_radius(here, ground.position)
            })
            .map(|(entry, _)| entry)
            .collect();
        let mut any = false;
        for entry in entries {
            let Some(cost_item) = self
                .objects
                .drops
                .get(entry)
                .map(|ground| ground.item.clone())
            else {
                continue;
            };
            let cost = Self::ai_pickup_cost(
                &cost_item,
                &self.level.item_tables,
                self.level.unit_inv_extra().pick_up_mps_per_kg,
            );
            let mp = self
                .try_body(body)
                .and_then(|live| live.current_mp)
                .unwrap_or(0);
            if cost > mp {
                // «Нехватка MP прекращает обход» — `sub_5B23E0` против цены, `break`.
                break;
            }
            self.objects.drops.take(entry);
            let Some(live) = self.try_body_mut(body) else {
                return any;
            };
            // Группа 7 растёт — вставка не отказывает (см. `Inventory::insert`).
            let _ = live.inventory.insert(Group::Backpack, cost_item);
            live.current_mp = Some(mp - cost);
            any = true;
            if first_only {
                return true;
            }
        }
        any
    }

    /// Предикат круга подбора — тот же строгий f32-квадрат, что у полки пола (`within_ground_shelf_radius`), но радиус `sub_545330` = 1.5, не 2.0.
    #[must_use]
    pub(super) fn within_pickup_radius(center: [f32; 3], position: [f32; 3]) -> bool {
        let dx = position[0] - center[0];
        let dy = position[1] - center[1];
        const PICKUP_RADIUS: f32 = 1.5;
        PICKUP_RADIUS * PICKUP_RADIUS > dx * dx + dy * dy
    }

    /// `sub_5B8460(&cell, &comparator)` — хвост `thinkWeaponTake` на клетке предмета. Порядок тела сохранён: подбор патронов в 1.5 (`sub_5B6320`), граната (`sub_5B7900`), экипировка компаратором (`sub_5B77E0`), догоняющий одиночный подбор с земли (`sub_5B67D0`) с циклом «пока экипировка не удаётся», нормализация ≤2 стволов с выбросом лишнего НА ЗЕМЛЮ (`sub_5B4510` + `sub_53DD60`). Ответ — всегда `true` при состоявшемся прибытии: тело функции пишет `*(this+12) = 2` и отвечает 1 независимо от результата подбора.
    pub(super) fn ai_take_weapon_at(&mut self, body: usize, cell: usize) -> bool {
        if self.body_hex(body) != Some(cell) {
            return false;
        }
        let comparator = self
            .try_body(body)
            .map(|placement| match placement.behaviour {
                crate::logic::ai_table::Behaviour::Patrol
                | crate::logic::ai_table::Behaviour::PatrolTech => ai_inv::WeaponComparator::Patrol,
                crate::logic::ai_table::Behaviour::Assault
                | crate::logic::ai_table::Behaviour::AssaultTech => {
                    ai_inv::WeaponComparator::Assault
                }
                // Fixed/fixedtech и все мирные: стационарный компаратор `sub_5B3B90`.
                _ => ai_inv::WeaponComparator::Fixed,
            })
            .unwrap_or(ai_inv::WeaponComparator::Fixed);
        // `sub_5B6320` — патроны вокруг.
        self.ai_pick_up_ground(body, carried::class::AMMO, false);
        let Some(placement) = self.try_body(body) else {
            return true;
        };
        let mut inventory = placement.inventory.clone();
        // `sub_5B7900` → `sub_5B77E0` → цикл с `sub_5B67D0`.
        if !ai_inv::switch_to_grenade(&mut inventory)
            && !ai_inv::equip_best(&mut inventory, &self.level.item_tables, comparator)
            && self.ai_pick_up_ground(body, GROUND_CLASS_WEAPON_OR_GRENADE, true)
        {
            loop {
                if ai_inv::equip_best(&mut inventory, &self.level.item_tables, comparator)
                    || ai_inv::switch_to_grenade(&mut inventory)
                {
                    break;
                }
                if !self.ai_pick_up_ground(body, GROUND_CLASS_WEAPON_OR_GRENADE, true) {
                    break;
                }
            }
            // `sub_5B4510` — оставить ≤2 стволов, лишние на землю рядом (тело функции `sub_53DD60`/`sub_546900` пишет их в мировой реестр по позиции тела).
            let dropped =
                ai_inv::normalize_weapons(&mut inventory, &self.level.item_tables, comparator);
            if !dropped.is_empty() {
                if let Some(at) = self.try_body(body).map(|placement| placement.position) {
                    for item in dropped {
                        self.objects.drops.add(item, at);
                    }
                }
            }
        }
        if let Some(live) = self.try_body_mut(body) {
            live.inventory = inventory;
        }
        true
    }

    /// `sub_527160(тело, точка)` — урон, который оружие тела донесёт до цели, `{ДИЗ 0x527160}`: 3-D дистанция от тела до цели; ствол в руках (`sub_516A10(.., 1)`) — `патрон.+108 + патрон.+100 + ствол.+108 + ствол.+100` (дополнительный и основной урон), спад — `float` патрона `+0x88` (`damage_falloff`); без патрона — урон ствола без спада;
    /// не ствол — граната (`sub_516A10(.., 4)`), её два урона без спада; машина — `+140 + +132` и спад `+0xAC` (не перенесена, ответ `0`). Итог `trunc(clamp(урон − спад·дистанция / 10, 0, 1e10))` (`0x703F0C` = `10.0`).
    #[must_use]
    pub(super) fn ai_damage_at(&self, body: usize, target: usize) -> i32 {
        let (Some(shooter), Some(victim)) = (self.try_body(body), self.try_body(target)) else {
            return 0;
        };
        let tables = &self.level.item_tables;
        // Машинная ветка (`+140 + +132`, спад `+0xAC` строки машины) не перенесена: её поля в таблице порта не сопоставлены, а единственный вызывающий — лестница человеческих классов (у техники пролог без неё).
        if shooter.is_vehicle {
            return 0;
        }
        let (damage, falloff) = if let Some((weapon, ammo)) = Self::body_weapon(shooter, tables) {
            let weapon_damage = weapon.basic_damage + weapon.additional_damage;
            match ammo {
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "the column is an f32 in the original; this port parses it as an int"
                )]
                Some(ammo) => (
                    weapon_damage + ammo.basic_damage + ammo.additional_damage,
                    ammo.damage_falloff as f32,
                ),
                None => (weapon_damage, 0.0),
            }
        } else {
            match shooter
                .inventory
                .iter_group(crate::logic::death::Group::Hands)
                .find_map(|(_slot, item)| item.grenade(tables))
            {
                Some(grenade) => (grenade.basic_damage + grenade.additional_damage, 0.0),
                None => return 0,
            }
        };
        let distance = glam::Vec3::from_array(shooter.position)
            .distance(glam::Vec3::from_array(victim.position));
        #[expect(
            clippy::cast_precision_loss,
            reason = "the engine's own `cvtdq2ps` at 0x5272C9"
        )]
        let left = damage as f32 - falloff * distance / crate::logic::damage::FALLOFF_DIVISOR;
        #[expect(
            clippy::cast_possible_truncation,
            reason = "the engine's own `cvttss2si` at 0x5272FC"
        )]
        let reaches = left.clamp(0.0, crate::logic::damage::AMOUNT_CEILING) as i32;
        reaches
    }

    /// Курс от тела на центр клетки `hex` (`atan2` `thinkPursuit` к `+92/+96`); `None` — нет сетки, клетки или тело стоит в её центре.
    #[must_use]
    pub(super) fn ai_facing_to_hex(&self, body: usize, hex: usize) -> Option<f32> {
        let from = self.try_body(body)?.position;
        let center = self.world.grid.as_ref()?.hexes.get(hex)?.center;
        let delta = glam::Vec2::new(center[0] - from[0], center[1] - from[1]);
        if delta.length_squared() <= f32::EPSILON {
            return None;
        }
        Some(crate::logic::facing::facing_from_heading(delta))
    }

    /// `sub_5B77E0(me, &comparator)` — лучший ствол ВСЕГО склада в руки, магазин дозаряжен ([`ai_inv::equip_best`]). Машина ствола в складе не носит (её орудие — строка `tech.txt`): `None`.
    pub(super) fn ai_equip_best_weapon(
        &mut self,
        body: usize,
        comparator: ai_inv::WeaponComparator,
    ) -> Option<bool> {
        let placement = self.try_body(body)?;
        if placement.is_vehicle {
            return None;
        }
        let mut inventory = placement.inventory.clone();
        let armed = ai_inv::equip_best(&mut inventory, &self.level.item_tables, comparator);
        self.try_body_mut(body)?.inventory = inventory;
        Some(armed)
    }

    /// `sub_5B7900` — граната в руки ([`ai_inv::switch_to_grenade`]); у машины склада нет: `None`.
    ///
    /// Цель (`Some`) сужает выбор до гранат, которые этой цели что-то сделают
    /// ([`ai_inv::switch_to_applicable_grenade`], [`crate::logic::blast::grenade_affects`]).
    /// `None` — подбор без цели: прежний `sub_5B7900`, первая граната склада.
    pub(super) fn ai_switch_to_grenade(
        &mut self,
        body: usize,
        target: Option<usize>,
    ) -> Option<bool> {
        if self.try_body(body)?.is_vehicle {
            return None;
        }
        let profile = target
            .and_then(|target| self.try_body(target))
            .map(|victim| (victim.is_vehicle, victim.resistances));
        let mut inventory = self.try_body(body)?.inventory.clone();
        let switched = match profile {
            Some((vehicle, resistances)) => {
                let switched = ai_inv::switch_to_applicable_grenade(
                    &mut inventory,
                    &self.level.item_tables,
                    |grenade| crate::logic::blast::grenade_affects(grenade, vehicle, resistances),
                );
                // Отказ не оставляет гранату активной: её бросил бы следующий `fire`.
                if !switched {
                    ai_inv::stow_hand_grenades(&mut inventory);
                }
                switched
            }
            None => ai_inv::switch_to_grenade(&mut inventory),
        };
        self.try_body_mut(body)?.inventory = inventory;
        Some(switched)
    }

    /// `sub_5B85B0` — самолечение раненого узла активной аптечкой. Порядок тела: `sub_5B5100 >= 100.0` → 0 (НЕ таймер регенерации `A[19]`); запас аптечек с удалением пустышек (`sub_5B5B70`); переключение активного предмета на аптечку (`sub_5B79E0`); лечение себя (`sub_5B4490(body, body)`).
    pub(super) fn ai_self_heal(&mut self, body: usize) -> bool {
        let wounded = self
            .try_body(body)
            .and_then(|placement| placement.health)
            .is_some_and(|health| health.current < health.max);
        if !wounded {
            return false;
        }
        // `sub_5B5B70`: пустышки долой, живая аптечка есть?
        if self.with_cloned_inventory(body, ai_inv::medikit_reserve) != Some(true) {
            return false;
        }
        // `sub_5B79E0`: аптечка — в руки. Далее `sub_5B4490(healer, healer)`: у порта это `treatment_verdict` (активная аптечка РУК) + [`crate::logic::treatment::treat`], тот же путь, что у кнопки лечения, но БЕЗ `player_input_locked` — гейта игрока у ИИ нет. MP-цена активации гейтится вердиктом, как у движка.
        if self.with_cloned_inventory(body, ai_inv::switch_to_medikit) != Some(true) {
            return false;
        }
        let verdict = match self.treatment_verdict(body) {
            TreatmentVerdict::Dose {
                slot,
                effect,
                charge,
                price,
            } => Some((slot, effect, charge, price)),
            _ => None,
        };
        let Some((slot, effect, charge, price)) = verdict else {
            return false;
        };
        let Some(placement) = self.try_body(body) else {
            return false;
        };
        let Some(mut health) = placement.health else {
            return false;
        };
        let mut penalties = placement.stat_penalties;
        let Some(done) =
            crate::logic::treatment::treat(&mut health, &mut penalties, effect, charge)
        else {
            return false;
        };
        let Some(live) = self.try_body_mut(body) else {
            return false;
        };
        live.health = Some(health);
        live.stat_penalties = penalties;
        if price > 0 {
            if let Some(mp) = live.current_mp {
                live.current_mp = Some(mp - price.min(mp));
            }
        }
        crate::logic::carried::set_medikit_charge(&mut live.inventory, slot, done.remaining_charge);
        if done.remaining_charge == 0 {
            // ≙ слот 6 `TreatmentManager` (`sub_56FED0`): опустевшая аптечка удаляется и уничтожается — тот же хвост, что у `use_medikit`.
            let _ = live.inventory.take(slot);
        }
        true
    }

    /// `sub_5B4310(me, target, видимые враги)` — «зацепит ли граната, брошенная в эту цель, ещё хотя бы одного врага» (recon-assault-node-round2 §4, {HEXRAYS}): предмет в РУКАХ инициатора класса 4 (`sub_4FB390 == 1` — не граната → 0), радиус — `sub_537850` предмета (у порта [`GrenadeInfo::range`](crate::logic::items::GrenadeInfo::range) — тот же столбец, которым живёт [`crate::logic::explosion::Blast::from_grenade`]); для каждого врага дерева, КРОМЕ цели, планарная дистанция до цели строго меньше радиуса → 1. Дерево заполняет `sub_5B4950` — БОЕВОЙ фильтр целей, у порта `hostile_between` (тот же, что у `visible_targets`). Своей команды проверка НЕ исключает, но и в причину броска она не входит: считает только дополнительных ВРАГОВ; союзников под разлёт бережёт `sub_5B5E50` ([`Self::throw_is_safe`], уже в шве `fire`).
    #[must_use]
    pub(super) fn ai_grenade_hits_group(&self, body: usize, target: usize) -> bool {
        let Some(placement) = self.try_body(body) else {
            return false;
        };
        let Some(held) = placement
            .inventory
            .iter_group(crate::logic::death::Group::Hands)
            .find_map(|(_slot, item)| item.grenade(&self.level.item_tables))
        else {
            return false;
        };
        let radius = held.range as f32;
        let Some(victim) = self.try_body(target) else {
            return false;
        };
        let aim = [victim.position[0], victim.position[1]];
        // Дерево `v73` thinkAttack — видимые враги боевого фильтра; дистанция планарная, сравнение СТРОГОЕ (`радиус > dist2D`).
        self.visible_bodies_matching(body, |other| {
            other != target && self.hostile_between(body, other)
        })
        .is_some_and(|others| {
            others.into_iter().any(|other| {
                self.try_body(other).is_some_and(|enemy| {
                    let dx = enemy.position[0] - aim[0];
                    let dy = enemy.position[1] - aim[1];
                    radius * radius > dx * dx + dy * dy
                })
            })
        })
    }

    /// Полный гейт годности позиции `sub_5B6130(враг, я)` ({СЕГ}; аргументы — `sub_59D950:204`).
    /// Решает активный предмет РУК: пусто → `true`; ствол с пустым магазином → `false`
    /// (`sub_538050 == 0`); граната → `dist <= max(бросок − 1.0, 1.0)`. Заряженный ствол — K2/K3
    /// против порогов `sub_5B23E0(я)`: K2 (при `damage_falloff != 0`) — урон `R − dist·W / 10.0`
    /// (`sub_527130`) не ниже `ai_min_damage·R`; K3 — шанс `sub_527930` ≥ `ai_min_accuracy`
    /// (колонки `people.txt` тела, [`PopulationPlacement::ai_min_damage`]; в поставках 0.5 и 70). Дистанция планарная (`sub_530F60`, [`ai_node::plane_distance`]).
    #[must_use]
    pub(super) fn ai_position_suitable(
        &self,
        placement: &PopulationPlacement,
        victim: &PopulationPlacement,
    ) -> bool {
        use crate::logic::accuracy::{self, ShotInputs};
        use crate::logic::ai_node::{self, AssaultArmament};
        let here = [placement.position[0], placement.position[1]];
        let there = [victim.position[0], victim.position[1]];
        let distance = ai_node::plane_distance(here, there);
        let fall_off_factor = self.level.unit_inv.as_ref().map_or(
            crate::logic::unit_inv::DAMAGE_FALL_OFF_FACTOR_DEFAULT,
            |inv| inv.damage_fall_off_factor,
        );
        // `sub_516A10(я, 5)` — предмет в руках: ствол (класс 1) — K2/K3, граната (класс 4) — дальность броска (`0x5B34F4 subss` + `0x5B3509 cmovbe` — `max(throw-1.0, 1.0)`).
        match Self::body_weapon(placement, &self.level.item_tables) {
            // Класс 1 с ПУСТЫМ магазином: `sub_538050(в_руках) == 0 → return false` — «пустой магазин → 0».
            Some((_weapon, None)) => false,
            Some((weapon, Some(ammo))) => {
                let damage = weapon.basic_damage + ammo.basic_damage;
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "the column is an f32 in the original; this port parses it as an int"
                )]
                let falloff = ammo.damage_falloff as f32;
                // K2: терять больше `ai_min_damage` доли урона — негодно. Блок работает только при ненулевом затухании (`if (info+136 != 0.0)` вокруг него); на поставленных данных затухание нулевое у 58 из 61 патронов — там K2 молчит, как у движка.
                if falloff != 0.0 {
                    #[expect(
                        clippy::cast_precision_loss,
                        reason = "the engine's own float promotion of the damage columns"
                    )]
                    let base = damage as f32;
                    let expected = base - distance * falloff / fall_off_factor;
                    if placement.ai_min_damage * base > expected {
                        return false;
                    }
                }
                // K3: шанс попадания (в целых процентах, конус `sub_527930` включён) не ниже своего порога точности `ai[+420]`.
                let Some(inv) = self.level.unit_inv.as_ref() else {
                    return false;
                };
                let inputs = ShotInputs {
                    unit_accuracy: placement.effective_accuracy(),
                    weapon_accuracy: weapon.basic_accuracy_percent as f32,
                    #[expect(
                        clippy::cast_precision_loss,
                        reason = "the column is an f32 in the original; this port parses it as an int"
                    )]
                    falloff: ammo.falloff_level as f32,
                    distance,
                    sitting: placement.stance.is_crouching(),
                    mode: placement.fire_mode,
                };
                let percent = accuracy::shot_accuracy(
                    inv,
                    inputs,
                    crate::logic::attack::cone_angle_degrees(weapon),
                );
                percent >= placement.ai_min_accuracy
            }
            // Не ствол: граната в руках → класс 4; пустые руки/постороннее (`v11 == nullptr` и `sub_4FB390 ∉ {1,4}`) → `true`, мерить нечего.
            None => match Self::ai_assault_armament(
                placement,
                &self.level.item_tables,
                self.level.unit_inv.as_ref(),
            ) {
                AssaultArmament::Grenade { throw_distance } => {
                    distance <= (throw_distance - 1.0).max(1.0)
                }
                _ => true,
            },
        }
    }

    /// Рассыпка клетки триггера погони — хвост `sub_5A5230`/`sub_5A5000` между записью chase-полей и маршрутом. Тело обеих одинаково: диск `sub_5B47D0(клетка_триггера, radius, …)` вокруг КЛЕТКИ ТРИГГЕРА (не тела), редукция до достижимых `sub_5B54F0(…, 1)` полем прохода ТЕЛА (залитым перед этим `sub_55C270(graph, 0, 0, 0)`) и равновероятный случайный элемент `sub_5B54A0` → `sub_510C20(счёт)` — глобальный генератор целых, у порта [`World::rng`](crate::level::scene::state::World::rng). Радиусы — [`ai_node::PURSUIT_SCATTER_SHOT_AT`] (3) и [`ai_node::PURSUIT_SCATTER_REPORTED`] (1).
    /// ОТСТУПЛЕНИЕ: пустой набор — у движка `sub_5B54A0` отвечает `{0, 0}` и погоня сдаётся на первом же кадре; порт отвечает САМОЙ клеткой триггера (прежним «радиусом ноль»). Деградации нет и при отсутствии сетки/тела: шов тогда тоже возвращает клетку как есть.
    #[must_use]
    pub(super) fn ai_scatter_pursuit_cell(
        &mut self,
        body: usize,
        cell: usize,
        radius: i32,
    ) -> usize {
        let Some(sealed) = self.world.sealed_grid.as_ref() else {
            return cell;
        };
        let Some(mover) = self.try_body(body) else {
            return cell;
        };
        let Some((centre_x, centre_y)) = sealed.coords(cell) else {
            return cell;
        };
        #[expect(
            clippy::cast_possible_wrap,
            reason = "grid coordinates are file-bounded (57x77 on the largest shipped map)"
        )]
        let raw = ai_node::candidate_disc(
            (centre_x as i32, centre_y as i32),
            radius,
            sealed.width,
            sealed.height,
        );
        let Some(field) = self.mover_wave(body, mover.hex) else {
            return cell;
        };
        let reachable = ai_node::keep_reachable(
            &raw,
            |(x, y)| {
                sealed
                    .index(x, y)
                    .is_some_and(|hex| field.distance(hex).is_some())
            },
            true,
        );
        let candidates: Vec<usize> = reachable
            .into_iter()
            .filter_map(|(x, y)| sealed.index(x, y))
            .collect();
        if candidates.is_empty() {
            return cell;
        }
        let draw = self.world.rng.next_below(candidates.len() as u32) as usize;
        candidates[draw]
    }

    /// Гранатная ветка `thinkAttack` штурмовика — шов [`AiWorld::arm_grenade`] (см. его док в `scene.rs`); тело здесь, где живут остальные `ai_inv`-помощники.
    ///
    /// Выбор сужен ЦЕЛЬЮ: берётся граната, которая этой цели что-то сделает
    /// ([`crate::logic::blast::grenade_affects`]; согласованное отличие от 1.64 — см.
    /// [`ai_inv::switch_to_applicable_grenade`]). Если таких гранат нет, руки возвращаются к
    /// оружию, и вызывающий стреляет: бесполезный бросок не ставится.
    pub(super) fn ai_arm_grenade(&mut self, body: usize, target: usize) -> bool {
        let (vehicle, resistances) = match self.try_body(target) {
            Some(victim) => (victim.is_vehicle, victim.resistances),
            None => return false,
        };
        // `v79`: `sub_5B77E0(me, &AssaultWeaponComparator)` — лучшее штурмовое оружие В РУКИ.
        let mut inventory = match self.try_body(body) {
            Some(placement) => placement.inventory.clone(),
            None => return false,
        };
        let armed = ai_inv::equip_best(
            &mut inventory,
            &self.level.item_tables,
            ai_inv::WeaponComparator::Assault,
        );
        // `sub_5B7900`: пригодной для ЭТОЙ цели гранаты нет — гейт закрыт.
        let ready = ai_inv::switch_to_applicable_grenade(
            &mut inventory,
            &self.level.item_tables,
            |grenade| crate::logic::blast::grenade_affects(grenade, vehicle, resistances),
        );
        // У оригинала `sub_5B4310` вызывается ПОСЛЕ переключения рук и видит его след (`sub_516A10(inv, 2047)` читает руки): побочка пишется обратно ДО проверки.
        if let Some(live) = self.try_body_mut(body) {
            live.inventory = inventory;
        }
        if !ready {
            // Хвост ветки повторяет `sub_5B77E0` — оружие в руки. Годного ствола может не быть
            // вовсе: тогда граната осталась бы АКТИВНОЙ, и `fire` (`walker_shot` → `fire_between`)
            // бросил бы её. Поэтому руки в любом случае освобождаются от гранат.
            self.ai_equip_assault_weapon(body);
            if let Some(mut inventory) = self
                .try_body(body)
                .map(|placement| placement.inventory.clone())
            {
                if ai_inv::stow_hand_grenades(&mut inventory) > 0 {
                    if let Some(live) = self.try_body_mut(body) {
                        live.inventory = inventory;
                    }
                }
            }
            return false;
        }
        if armed && !self.ai_grenade_hits_group(body, target) {
            // Провал гейта: хвост ветки повторяет `sub_5B77E0` — оружие в руки, граната в рюкзак, — и вызывающий падает к обычному выстрелу тем же кадром.
            self.ai_equip_assault_weapon(body);
            return false;
        }
        true
    }

    /// Хвост гранатной ветки на провал: `sub_5B77E0` — лучшее штурмовое оружие В РУКИ (граната
    /// уходит в рюкзак). `false` — тела нет или ствола не нашлось.
    fn ai_equip_assault_weapon(&mut self, body: usize) -> bool {
        let Some(mut inventory) = self
            .try_body(body)
            .map(|placement| placement.inventory.clone())
        else {
            return false;
        };
        let armed = ai_inv::equip_best(
            &mut inventory,
            &self.level.item_tables,
            ai_inv::WeaponComparator::Assault,
        );
        if let Some(live) = self.try_body_mut(body) {
            live.inventory = inventory;
        }
        armed
    }

    /// Читает-пишет склад тела через копию (шов для [`ai_inv`]-помощников, работающих над `&mut Inventory`, пока сцена держит другое тело). `false`/`None` — тела нет.
    fn with_cloned_inventory<R>(
        &mut self,
        body: usize,
        step: impl FnOnce(&mut crate::logic::death::Inventory<carried::Carried>) -> R,
    ) -> Option<R> {
        let mut inventory = self.try_body(body)?.inventory.clone();
        let result = step(&mut inventory);
        self.try_body_mut(body)?.inventory = inventory;
        Some(result)
    }

    /// Центр `sub_5A5730`/`sub_59FD00` — клетка обстрела. Резерв очков хода с лестницей {0→2→1} ([`ai_node::walk_candidate_radius`], он же `ai_walk_radius`), диск вокруг СЕБЯ этим радиусом (`sub_5B47D0`), достижимые (`sub_5B54F0`), лучший AssaultHex-компаратором (`sub_5B48A0` + `sub_5B30D0`). Возвращает ПОБЕДИТЕЛЯ, даже если это своя клетка («победитель == своя → 0» решает вызывающий); `None` — резерв исчерпан или диск пуст.
    #[must_use]
    pub(super) fn ai_firing_cell(&self, body: usize, target: usize) -> Option<usize> {
        let sealed = self.world.sealed_grid.as_ref()?;
        let mover = self.try_body(body)?;
        let victim = self.try_body(target)?;
        let (centre_x, centre_y) = sealed.coords(mover.hex)?;
        #[expect(
            clippy::cast_possible_wrap,
            reason = "grid coordinates are file-bounded (57x77 on the largest shipped map)"
        )]
        let raw = ai_node::candidate_disc(
            (centre_x as i32, centre_y as i32),
            self.ai_walk_radius_toward(body, Some(target)),
            sealed.width,
            sealed.height,
        );
        let field = self.mover_wave(body, mover.hex)?;
        let reachable = ai_node::keep_reachable(
            &raw,
            |(x, y)| {
                sealed
                    .index(x, y)
                    .is_some_and(|hex| field.distance(hex).is_some())
            },
            true,
        );
        let candidates: Vec<usize> = reachable
            .into_iter()
            .filter_map(|(x, y)| sealed.index(x, y))
            .collect();
        let comparator = ai_node::HexComparator::new(
            [mover.position[0], mover.position[1]],
            [victim.position[0], victim.position[1]],
            Self::ai_weapon_range(mover, &self.level.item_tables),
        )
        .with_armament(
            Self::ai_assault_armament(mover, &self.level.item_tables, self.level.unit_inv.as_ref()),
            self.level.unit_inv.map_or(
                crate::logic::unit_inv::DAMAGE_FALL_OFF_FACTOR_DEFAULT,
                |inv| inv.damage_fall_off_factor,
            ),
        )
        .with_min_damage(mover.ai_min_damage);
        let point = |hex: usize| {
            let centre = sealed.hexes[hex].center;
            [centre[0], centre[1]]
        };
        ai_node::pick_best(&candidates, |candidate, best| {
            comparator.prefers(
                ai_node::HexComparatorKind::Assault,
                point(candidate),
                point(best),
            )
        })
    }

    /// Раненый союзник для «нужно лечить» — `sub_5B5100 < 50.0`: ближайший по планарной дистанции, той же стороны, живой, НЕ сам проситель. Писателя поля-пациента `+56` узла в корпусе не прочитано (ветка thinkPatrol известна по строке и переходу), поэтому кандидата даёт мир, а узел его хранит — решение порта, см. [`Sensed`](crate::logic::ai_turn::Sensed).
    #[must_use]
    pub(super) fn ai_wounded_ally(&self, body: usize) -> Option<usize> {
        let placement = self.try_body(body)?;
        let side = crate::logic::turn::side_of_team(&placement.team)?;
        let mut best: Option<(f32, usize)> = None;
        for (index, other) in self.bodies() {
            if index == body || other.is_gone() {
                continue;
            }
            if crate::logic::turn::side_of_team(&other.team) != Some(side) {
                continue;
            }
            let Some(health) = other.health else {
                continue;
            };
            // `sub_5B5100` отвечает процентами (сравнение с `50.0`); «ранен» = меньше половины.
            if health.max <= 0 || health.current * 2 >= health.max {
                continue;
            }
            let dx = other.position[0] - placement.position[0];
            let dy = other.position[1] - placement.position[1];
            let d2 = dx * dx + dy * dy;
            if best.is_none_or(|(best_d2, _)| d2 < best_d2) {
                best = Some((d2, index));
            }
        }
        best.map(|(_, index)| index)
    }

    /// Хвост `sub_5A2330` НА точке сбора: «тройня» подбора в радиусе 1.5 (патроны `sub_5B6320`, аптечки `sub_5B64B0`, ствол/граната `sub_5B6640`, каждый предмет со своей ценой MP) и нормализация ≤2 стволов с выбросом лишних НА ЗЕМЛЮ (`sub_5B4510` с `PatrolWeaponComparator` — компаратором вызывающего обработчика).
    pub(super) fn ai_take_things_at(&mut self, body: usize, _cell: usize) -> bool {
        let mut taken = false;
        // Порядок тела: патроны, аптечки, ствол/граната.
        taken |= self.ai_pick_up_ground(body, carried::class::AMMO, false);
        taken |= self.ai_pick_up_ground(body, carried::class::MEDIKIT, false);
        taken |= self.ai_pick_up_ground(body, GROUND_CLASS_WEAPON_OR_GRENADE, false);
        // `sub_5B4510`: третьи стволы — на землю рядом (тот же хвост, что у `sub_5B8460`).
        let Some(placement) = self.try_body(body) else {
            return taken;
        };
        let mut inventory = placement.inventory.clone();
        let dropped = ai_inv::normalize_weapons(
            &mut inventory,
            &self.level.item_tables,
            ai_inv::WeaponComparator::Patrol,
        );
        if !dropped.is_empty() {
            if let Some(at) = self.try_body(body).map(|placement| placement.position) {
                for item in dropped {
                    self.objects.drops.add(item, at);
                }
            }
        }
        if let Some(live) = self.try_body_mut(body) {
            live.inventory = inventory;
        }
        taken
    }

    /// `sub_5B4490(healer, patient)` в обрамлении ≤1.5-ветки `sub_5A0BB0`: `sub_5B79E0` (аптечку хиллера в руки), лечение ПАЦИЕНТА, списание МП хиллера, опустевшая аптечка долой (`TreatmentManager` slot 6), возврат к оружию — `sub_5B7900`, а при неудаче `sub_5B77E0(PatrolWeaponComparator)`.
    pub(super) fn ai_cure_ally(&mut self, healer: usize, patient: usize) -> bool {
        if healer == patient {
            // `5B85B0` — самолечение; у `5A0BB0` пациент всегда ДРУГОЙ.
            return false;
        }
        if self.with_cloned_inventory(healer, ai_inv::medikit_reserve) != Some(true) {
            return false;
        }
        if self.with_cloned_inventory(healer, ai_inv::switch_to_medikit) != Some(true) {
            return false;
        }
        let verdict = match self.treatment_verdict(healer) {
            TreatmentVerdict::Dose {
                slot,
                effect,
                charge,
                price,
            } => Some((slot, effect, charge, price)),
            _ => None,
        };
        let Some((slot, effect, charge, price)) = verdict else {
            return false;
        };
        let Some(target) = self.try_body(patient) else {
            return false;
        };
        let Some(mut health) = target.health else {
            return false;
        };
        let mut penalties = target.stat_penalties;
        let Some(done) =
            crate::logic::treatment::treat(&mut health, &mut penalties, effect, charge)
        else {
            return false;
        };
        let Some(live) = self.try_body_mut(patient) else {
            return false;
        };
        live.health = Some(health);
        live.stat_penalties = penalties;
        // Цена активации — с ХИЛЛЕРА (`sub_518DF0`), не с пациента.
        if price > 0 {
            if let Some(mps) = self
                .try_body_mut(healer)
                .and_then(|h| h.current_mp.as_mut())
            {
                *mps = (*mps - price).max(0);
            }
        }
        let Some(healer_live) = self.try_body(healer) else {
            return false;
        };
        let mut inventory = healer_live.inventory.clone();
        crate::logic::carried::set_medikit_charge(&mut inventory, slot, done.remaining_charge);
        if done.remaining_charge == 0 {
            let _ = inventory.take(slot);
        }
        // Возврат к вооружению: граната, иначе лучшее по `PatrolWeaponComparator`.
        if !ai_inv::switch_to_grenade(&mut inventory) {
            let _ = ai_inv::equip_best(
                &mut inventory,
                &self.level.item_tables,
                ai_inv::WeaponComparator::Patrol,
            );
        }
        let Some(live) = self.try_body_mut(healer) else {
            return false;
        };
        live.inventory = inventory;
        true
    }
}
