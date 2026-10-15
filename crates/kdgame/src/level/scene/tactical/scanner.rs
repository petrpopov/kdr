//! Тактика: ЛКМ по иконке активного предмета (`sub_56B5D0`) и сканер (`sub_5303D0`).
//!
//! {ДИЗ} `GameScreenController` для `weapon_icon` (`sub_56E1A0`) различает кнопки по счётчикам
//! НАЖАТИЙ: ЛКМ (`dword_70DA54`) → `sub_56B5D0`, ПКМ (`dword_70DA60`) → окно описания
//! (`sub_550410`). Левая кнопка окна описания не открывает никогда.
//!
//! `sub_56B5D0`: активный предмет класса `1024` (`sub_516A10(хранилище, 1024)`, `ScannerInfo`) и
//! его байт `+24 == 0` → `sub_5303D0(тело, сканер)`; иначе переключается липкий бит «атака»
//! `GameForm+0x28` бит `8` (снимая биты «использовать»/«взломать»). Липкого бита атаки у порта
//! нет (`cursor_manager::STICKY_ATTACK` читает только `Ctrl`, сбрасывать бит некому: сбросы
//! оригинала — `AttackCursorMgr` слот 1 `sub_568EB0`, `Esc` в `sub_56A420`, `sub_56EA10`) —
//! вторая ветка не перенесена и записана долгом, а не выдумана.
//!
//! # Что делает сканер (`sub_5303D0`, {ДИЗ 0x5303D0..0x53052F})
//!
//! ```text
//! 0x53040B call 0x5B23E0          ; esi = живые МП тела (хранилище+76 → +12)
//! 0x53041E call 0x4714C0          ; eax = ScannerInfo+100 (колонка mp_to_activate, загрузчик sub_53F7F0)
//! 0x530423 cmp esi,eax / jl выход ; МП меньше цены — НИЧЕГО (ни сообщения, ни звука)
//! 0x530431 mov byte [edi+0x18],1  ; сканер «включён»
//! 0x530435 call 0x518BA0 (тело,4); событие 4 «параметры обзора изменились»
//! 0x530440 mov byte [edi+0x18],0  ; выключен
//! 0x530444 call 0x518BA0 (тело,4); то же событие ещё раз
//! 0x53046A call 0x518DF0 (-цена)  ; списать МП (только в бою, sub_5C3800)
//! 0x5304C6..0x5304CB              ; эффект "hit_scanner" в точке тела, sub_49CE60(..., 1.7f)
//! 0x53051B call [SndPlayerImp+0x10]; звук ScannerInfo+112 (колонка use_sound) в точке тела
//! ```
//!
//! Событие `4` у `HumanSpectator` (подписка `sub_583480`) — `sub_583A80`: перечитать параметры
//! обзора (`sub_52B640`) и СРАЗУ пересчитать строку видимости (`sub_5557C0` → `sub_5853B0`). Пока
//! байт `+24` поднят, `sub_52B640` даёт обзору ОБА радиуса = `ScannerInfo+108` (колонка `range`,
//! `sub_537FA0`) — круг без конуса (внутри `inner_radius` `sub_5800B0` угол не проверяет), а
//! `sub_5803C0` ставит спектатору `+56`, и трасса `sub_581D80` отвечает «видно» без луча для
//! любой цели вида `0x700` (люди, техника, торговцы — все тела реестра). Второй пересчёт (байт
//! снят) ничего не гасит: на ходу игрока увиденное остаётся нарисованным до конца хода
//! ([`GameScene::observe_squad_sight`]). Итог для игрока — одним импульсом все тела в радиусе
//! `range` вокруг владельца проявляются сквозь стены, враги получают значки.
//!
//! {ДАН} `equipment.txt`: `termoscanner` — `mp_to_activate 10`, `range 10`; `neiroscanner` —
//! `mp_to_activate 10`, `range 25`; `use_sound` у обоих `-` (звука нет), `status on/off` движком
//! не читается (загрузчик `sub_53F7F0` берёт `wisdom`, `mp_to_activate`, `range`, `use_sound`,
//! `hold_model`). `hit_scanner` в `3DEffects.txt` — кольцо `WaveSpot`.

use crate::level::scene::*;

impl GameScene {
    /// ≙ `sub_56B5D0` — ЛКМ по `weapon_icon`. Гейт оригинала один — «выделенный есть и он
    /// человек» (`GameForm+0x30 != 0 && слот 5`, `AsHuman`); замка хода/активности в функции нет
    /// (панель ведёт менеджер виджетов, а не форма игрока), поэтому порт его не добавляет — как и
    /// у ПКМ-ветки той же иконки ([`Self::describe_active_item`]).
    pub(in crate::level::scene) fn use_active_item(&mut self) {
        let Some(index) = self.world.selected else {
            return;
        };
        let is_human = self
            .world
            .entities
            .entry(index)
            .is_none_or(|entry| entry.word().kind() == registry::KIND_PEOPLE);
        if !is_human {
            return;
        }
        match self.active_item_slot(index, carried::class::SCANNER) {
            // Доремастер: кнопки нет, сканер работает сам, пока он активный предмет ([`Self::visible_targets`]); импульса 1.64 и трат очков нет.
            Some(_)
                if crate::core::scanner_mode::scanner_mode(self.level.assets.game())
                    == crate::core::scanner_mode::ScannerMode::PreRemaster =>
            {
                self.tech_note(
                    "сканер (как в доремастере): работает сам, пока он активный предмет",
                );
            }
            Some(slot) => {
                self.use_scanner(index, slot);
            }
            // ⚠️ Долг: ветка «липкий бит атаки» (`GameForm+0x28 ^= 8`) не перенесена — см. док модуля.
            None => self.tech_note(
                "ЛКМ по иконке предмета: режим атаки (sub_56B5D0, бит 8) в порте не перенесён",
            ),
        }
    }

    /// ≙ `sub_5303D0(тело, сканер)`: импульс сканера тела `index` из слота `slot`. `true` — импульс
    /// прошёл (МП хватило); `false` — предмета/строки нет или МП меньше цены.
    pub(in crate::level::scene) fn use_scanner(&mut self, index: usize, slot: usize) -> bool {
        let Some(placement) = self.try_body(index) else {
            return false;
        };
        let Some(record) = placement
            .inventory
            .slot(slot)
            .and_then(|item| item.equipment(&self.level.item_tables))
        else {
            return false;
        };
        // `-` в ячейке — поток не прочёл число, поле осталось нулём конструктора.
        let price = record.mp_to_activate.unwrap_or(0);
        let range = record.range.unwrap_or(0.0);
        let name = record.common.sys_name.clone();
        // {ДИЗ 0x530423} `cmp esi, eax; jl` — проверка ВСЕГДА, не только в бою; тело без пула МП читается нулём.
        if placement.current_mp.unwrap_or(0) < price {
            return false;
        }
        let Some(pose) = self.live_pose(index) else {
            return false;
        };
        let found = self.scanner_pulse_targets(index, pose.position, range);
        for &target in &found {
            self.sighting.drawn_marks.insert(target);
            if self.is_hostile_to_player(target) && self.sighting.ever_seen.insert(target) {
                self.memorize_sighted([target]);
            }
        }
        // {ДИЗ 0x53046A} `sub_518DF0(-цена)`: списание только в бою (`sub_5C3800`).
        let combat_mode = self.world.combat.current;
        if let Some(placement) = self.try_body_mut(index) {
            placement.current_mp = placement
                .current_mp
                .map(|mp| crate::logic::movepoints::spend_mp(mp, price, combat_mode));
        }
        // {ДИЗ 0x5304B6..0x5304CB} эффект `hit_scanner` в точке тела; `from`/`to`/посадочная точка — одна и та же сырая позиция (три `push eax` одного адреса), на землю не сажается.
        if self.world_is_drawn() {
            let at = pose.position;
            let clock = self.world.clock_seconds;
            self.play_effect_sound(SCANNER_EFFECT, at);
            self.audio.effects.play_ground(
                &self.audio.effect_table,
                SCANNER_EFFECT,
                at,
                at,
                at[2],
                clock,
            );
        }
        self.tech_note(format!(
            "сканер {name}: импульс радиусом {range} (цена {price} ОД), найдено тел: {}",
            found.len()
        ));
        true
    }

    /// Тела в круге радиуса `range` вокруг `center` — ответ пересчёта видимости, пока байт `+24`
    /// сканера поднят: оба радиуса обзора = `range` (конуса нет), трасса `sub_581D80` для тел
    /// реестра не спрашивается. Отсортированы по номеру (столбцы матрицы идут по порядку сущностей).
    #[must_use]
    pub(in crate::level::scene) fn scanner_pulse_targets(
        &self,
        index: usize,
        center: [f32; 3],
        range: f32,
    ) -> Vec<usize> {
        // `inner_radius == radius`: точка внутри круга видна во все стороны (`sub_5800B0`), курс и угол не участвуют.
        let spectator = vision::Spectator::new([center[0], center[1]], 0.0, range, 0.0, range);
        let mut found: Vec<usize> = self
            .bodies()
            .filter(|&(other, _)| other != index && !self.is_gone(other))
            .filter(|&(other, placement)| {
                let at = self
                    .live_pose(other)
                    .map_or(placement.position, |pose| pose.position);
                spectator.point_in_cone([at[0], at[1]])
            })
            .map(|(other, _)| other)
            .collect();
        found.sort_unstable();
        found
    }
}

/// Имя эффекта импульса сканера: строка `0x690EB0` `"hit_scanner"` ({ДИЗ 0x530492 push 0x690eb0}).
pub(in crate::level::scene) const SCANNER_EFFECT: &str = "hit_scanner";
