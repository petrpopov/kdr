//! Звук: слушатель, эффекты попаданий, взрывов и трассеров.

use crate::level::scene::*;

impl GameScene {
    /// Hands `muffle` the listener the 3-D groups attenuate against — position and facing of the
    /// camera.
    ///
    /// **вывод, not disassembly.** `kdgame.exe` moves emitters (`ActiveSound::sub_4FAA80`) and
    /// this port has read no call site that moves the LISTENER; the `.seng` groups' `distance
    /// 20.0 100.0` only means anything against one, and the camera is the only viewpoint this port
    /// has. Left at the origin, every sound on the map would be past the 100-unit cutoff and the
    /// whole feature would be inaudible — which is why this is stated rather than skipped.
    pub(in crate::level::scene) fn update_listener(&self) {
        let position = self.camera.pose().position;
        let front = self.camera.forward();
        muffle::Sound::with(|engine| {
            engine.set_listener(muffle::Listener {
                position: muffle::Vec3::new(position.x, position.y, position.z),
                front: muffle::Vec3::new(front.x, front.y, front.z),
            });
        });
    }

    /// Plays the sound a named effect system carries, at a world point — the port's stand-in for
    /// the `FixedSound`/`ActiveSound` an effect's constructor builds (`sub_4D2A50` and siblings).
    ///
    /// The name comes from shipped data on both ends: the SYSTEM from the cartridge's `hit_effect`
    /// or the grenade's, the FILE from that system's `Sound File` column.
    pub(in crate::level::scene) fn play_effect_sound(&mut self, system: &str, at: [f32; 3]) {
        let Some((group, variant)) = self.effect_table.system_sound(system) else {
            return;
        };
        self.sound.emit_at(group, &variant, at);
    }

    /// Блок D: высота земли под точкой — то, что `sub_546EA0` берёт вызовом `call 0x40E580`
    /// и чем ЗАМЕЩАЕТ `z` перед тем, как сыграть взрыв.
    ///
    /// У порта карта высот — это пол гекса (`grid.hexes[hex].center[2]`, та же таблица, по которой
    /// [`crate::logic::pick::ground_hit`] ищет землю лучом). Точка вне сетки отдаёт свой
    /// собственный `z`: это честнее, чем ноль, который утащил бы эффект под карту.
    pub(in crate::level::scene) fn ground_z_at(&self, at: [f32; 3]) -> f32 {
        self.sealed_grid
            .as_ref()
            .and_then(|grid| grid.world_to_hex(at[0], at[1]))
            .and_then(|hex| {
                self.sealed_grid
                    .as_ref()
                    .map(|grid| grid.hexes[hex].center[2])
            })
            .unwrap_or(at[2])
    }

    /// Блок D ≙ `sub_5BA3B0` — сыграть эффект ПОПАДАНИЯ в точке
    /// (`sub_5474F0`/`sub_547520` → `sub_49F010`).
    ///
    /// Пустое имя и **прочерк** одинаково значат «не играть» ([`effects::playable`]); ненайденный
    /// в `3DEffects.txt` ключ — тихий выход, без ошибки и без лога, ровно как у оригинала.
    ///
    /// §1: маршрут [`effects::PlayRoute::Shot`] — набор id `sub_49F010`
    /// ([`effects::OverloadIds::SHOT`]). **Вспышки, искры, огонь и дым из этого пути НЕ
    /// порождаются** — в наборе нет ни 29/32, ни 3/4/20, ни 14/15; живы только линии и хвосты
    /// (трассеры). Это не баг порта, а закон оригинала: попадание пули по неживому визуально
    /// немо, взрывы рисуются только «посадкой на землю» ([`Self::play_explosion_effect`]).
    ///
    /// Звук эффекта идёт отдельным вызовом ([`Self::play_effect_sound`]) и остаётся там, где был:
    /// в оригинале это тоже два разных механизма — объект `FixedSound` в конструкторе слоя против
    /// самих частиц.
    /// Контракт крови ≙ `sub_5BA440` → `sub_546DD0` → `sub_49BF30` — эффект патрона ПО
    /// КОСТИ живой цели: ДВУХТОЧЕЧНАЯ перегрузка ([`effects::EffectManager::play_two_point`],
    /// набор `{6,18,19,20,26,28,31,42}`). Прежде попадание в тело шло через выстрельный
    /// маршрут `sub_49F010` ([`effects::EffectManager::play`]), чей набор НЕ содержит ни
    /// фонтанов (26), ни декалей (31), — кровь при попадании не рисовалась вовсе (симптом
    /// владельца). Выстрельный маршрут остаётся за трассером ([`Self::play_tracer_effect`]).
    ///
    /// Точки НЕ сажаются на землю: посадка — закон «посадочной» перегрузки `sub_49CE60`, а не
    /// этой. `from` — точка прилёта пули, `to` — позиция жертвы, обе сырыми.
    pub(in crate::level::scene) fn play_body_hit_effect(
        &mut self,
        system: &str,
        from: [f32; 3],
        to: [f32; 3],
    ) {
        let clock = self.clock_seconds;
        self.effects
            .play_two_point(&self.effect_table, system, from, to, clock);
    }

    /// §1: сыграть взрыв — «посадка на землю» `sub_546EA0` → `sub_49CE60`, маршрут
    /// [`effects::PlayRoute::Ground`]. Так идут взрыв гранаты (`sub_5BE9C0`) и смерть техники
    /// (`sub_5824F0`); их системы (`hit_*_explosion*`) порождают слои только из этого набора.
    pub(in crate::level::scene) fn play_explosion_effect(&mut self, system: &str, at: [f32; 3]) {
        let ground = self.ground_z_at(at);
        let clock = self.clock_seconds;
        // `to` = `at` — точка B гранатного менеджера (`0x5BE9C0`, поле +0x10)
        // в оригинале другая, но её семантика не установлена (хвост KDR-49 §7);
        // направление на шипнутом пути вырождено, шов `play_ground` готов на дочитку.
        self.effects
            .play_ground(&self.effect_table, system, at, at, ground, clock);
    }

    /// Блок D ≙ `sub_5BA690` (`EffectPlayer` слот 3) — трассер выстрела между дулом и целью.
    ///
    /// Имя системы — колонка `trace_effect` патрона (`AmmoInfo::trace_effect`, поле `item+152`,
    /// доказано дизассемблером парсера `sub_53DE10`). До этого коммита эта колонка в порте
    /// разбиралась и выбрасывалась.
    ///
    /// P7 ≙ `sub_49F010` с набором SHOT: тот же вызов оригинала и РИСУЕТ трассер, и
    /// отвечает **абсолютным временем прилёта** пули (`0x5BA33F fstp [edi+0x4C]` — ответ идёт в
    /// поле записи, второй раз `now` не прибавляется). Нет системы / нереализованный слой — 0,
    /// «мгновенно» (§6.1 контракта). Слой нереализованного класса по-прежнему молчит —
    /// «нет класса — нет слоя».
    pub(in crate::level::scene) fn play_tracer_effect(
        &mut self,
        system: &str,
        from: [f32; 3],
        to: [f32; 3],
    ) -> f32 {
        let clock = self.clock_seconds;
        self.effects
            .play_shot(&self.effect_table, system, from, to, clock)
    }
}
