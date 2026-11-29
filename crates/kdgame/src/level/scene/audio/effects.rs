//! Звук: слушатель, эффекты попаданий, взрывов и трассеров.

use crate::level::scene::*;

/// Укорочение трассы видимости вспышки: `|d| − 0.1` ({ДИЗ sub_4EB150}), чтобы луч не упирался в саму землю под точкой.
const FLASH_PROBE_SHORTEN: f32 = 0.1;

impl GameScene {
    /// Отдать `muffle` слушателя, относительно которого затухают 3D-группы: ГЛАЗ камеры, её взгляд и её собственный верх.
    /// ≙ хвост кадра `sub_4034F0`: `ISound` слот 14 (`{ДИЗ 0x403762}`) с векторами позы камеры `GraphPipe+60` — взгляд `+0x60`, верх `+0x78`, глаз `+0x54` (`{ДИЗ 0x4036A2..0x40375F}`; [`muffle::Listener`]). Слушатель — глаз, не фокус: расстояние до тела в фокусе равно дистанции орбиты, и при орбите короче 20 м (`distance 20.0 100.0` группы `character`) тело в фокусе звучит без затухания. Оригинал зовёт слот только на кадре, где вид камеры изменился (байт `GraphPipe+344` = `camera+284`, его пишет `sub_494BA0`); порт отдаёт каждый кадр — результат тот же.
    pub(in crate::level::scene) fn update_listener(&mut self) {
        let position = self.rig.camera.pose().position;
        let front = self.rig.camera.forward();
        let top = self.rig.camera.up();
        self.audio
            .sound
            .note_listener([position.x, position.y, position.z]);
        crate::sound_with(|engine| {
            engine.set_listener(muffle::Listener {
                position: muffle::Vec3::new(position.x, position.y, position.z),
                front: muffle::Vec3::new(front.x, front.y, front.z),
                top: muffle::Vec3::new(top.x, top.y, top.z),
            });
        });
    }

    /// ≙ слот 10 `FlashEffect` (`sub_4EB150`) на первом тике: луч `ShotTracer` от камеры к центру вспышки, длиной `|d| − 0.1`, маска `22` (`sub_4993C0(0, камера, d, |d| − 0.1, 22)`); код трассы не `1` («ничего не задето», `sub_5208F0`) — вспышка гаснет, не нарисовавшись.
    /// Что ловит маска `22 = 0x16`: геометрию уровня (флаг запроса `0x10 → 1`, тот же, что у маски ореолов `23`, — поэтому та же геометрия [`LevelData::world_trace`], без потолочного колпака: бит `4` маски, `sub_425B50`), объекты (`sub_433960`) и тела реестра, у которых показана фигура (бит `2`, `+97`); тело, из глаз которого смотрят, НЕ пропускается (бит `0x20` снят).
    /// {ОТСТ} объектный проход по живым матрицам створок (`sub_433960` с маской объектов `1`: прозрачные пропускаются, `ghost` ловится) не повторён: дверь в проёме трассируется статично, как у ореолов. {ВЫВ} «фигура показана» — тело на карте, не скрытое туманом ([`Self::fog_hides_body`]).
    /// Кадр без ждущих вспышек ничего не трассирует.
    pub(in crate::level::scene) fn probe_effect_visibility(&mut self) {
        let probes = self.audio.effects.visibility_probes();
        if probes.is_empty() {
            return;
        }
        let camera = self.rig.camera.position();
        let visible: Vec<bool> = probes
            .iter()
            .map(|&point| {
                let offset = Vec3::from_array(point) - camera;
                let length = offset.length() - FLASH_PROBE_SHORTEN;
                // Отрицательная длина трассы у оригинала ничего не задевает (код `1`).
                if length <= 0.0 {
                    return true;
                }
                let end = camera + offset.normalize() * length;
                // Тела, у которых показана фигура, и только те, чей ящик позы луч может задеть (остальным треугольники не собираются, исход тот же).
                let bodies: Vec<_> = self
                    .bullet_bodies_on_ray(&[], camera, end)
                    .into_iter()
                    .filter(|body| !self.fog_hides_body(body.id as usize))
                    .collect();
                shot::line_of_fire(camera, end, Some(&self.level.world_trace), &bodies).is_clear()
            })
            .collect();
        self.audio.effects.resolve_visibility_probes(&visible);
    }

    /// Сыграть звук именованной системы эффекта в точке мира — замена `FixedSound`/`ActiveSound`, которые строит конструктор эффекта (`sub_4D2A50` и соседи). Имя целиком из данных: СИСТЕМА — из `hit_effect` патрона или гранаты, ФАЙЛ — из колонки `Sound File` системы.
    /// Под занавесом (`byte_70BC94 == 0`) звук не создаётся вовсе: `FixedSound::ctor` (`sub_4FA810`, {ДИЗ 0x4FA810}) строит голос только при `sub_4037C0() != 0`.
    pub(in crate::level::scene) fn play_effect_sound(&mut self, system: &str, at: [f32; 3]) {
        if self.inflight.brawl_presentation_hidden || !self.world_is_drawn() {
            return;
        }
        let Some((group, variant)) = self.audio.effect_table.system_sound(system) else {
            return;
        };
        self.audio.sound.emit_at(group, &variant, at);
    }

    /// Высота земли под точкой — то, что `sub_546EA0` берёт вызовом `call 0x40E580` и чем ЗАМЕЩАЕТ `z` перед взрывом. У порта карта высот — пол гекса (`grid.hexes[hex].center[2]`, как у [`crate::logic::pick::ground_hit`]). Точка вне сетки отдаёт свой `z`: ноль утащил бы эффект под карту.
    pub(in crate::level::scene) fn ground_z_at(&self, at: [f32; 3]) -> f32 {
        self.world
            .sealed_grid
            .as_ref()
            .and_then(|grid| grid.world_to_hex(at[0], at[1]))
            .and_then(|hex| {
                self.world
                    .sealed_grid
                    .as_ref()
                    .map(|grid| grid.hexes[hex].center[2])
            })
            .unwrap_or(at[2])
    }

    /// ≙ `sub_5BA3B0` — сыграть эффект ПОПАДАНИЯ в точке (`sub_5474F0`/`sub_547520` → `sub_49F010`). Пустое имя и **прочерк** значат «не играть» ([`effects::playable`]); ненайденный в `3DEffects.txt` ключ — тихий выход без ошибки и лога, как у оригинала.
    /// Маршрут [`effects::PlayRoute::Shot`] — набор id `sub_49F010` ([`effects::OverloadIds::SHOT`]): вспышки, искры, огонь и дым (29/32, 3/4/20, 14/15) из него НЕ порождаются, живы только линии и хвосты (трассеры). Это закон оригинала, не баг порта: попадание пули по неживому визуально немо, взрывы рисуются только «посадкой на землю» ([`Self::play_explosion_effect`]). Звук идёт отдельным вызовом ([`Self::play_effect_sound`]): у оригинала это тоже два механизма — `FixedSound` в конструкторе слоя и сами частицы.
    /// Кровь ≙ `sub_5BA440` → `sub_546DD0` → `sub_49BF30` — эффект патрона ПО КОСТИ живой цели: ДВУХТОЧЕЧНАЯ перегрузка ([`effects::EffectManager::play_two_point`], набор `{6,18,19,20,26,28,31,42}`). Выстрельный маршрут `sub_49F010` ([`effects::EffectManager::play`]) не содержит ни фонтанов (26), ни декалей (31) — кровь через него не рисовалась вовсе; он остаётся за трассером ([`Self::play_tracer_effect`]).
    /// Точки НЕ сажаются на землю: посадка — закон «посадочной» перегрузки `sub_49CE60`. `from` — точка прилёта пули, `to` — позиция жертвы, обе сырыми.
    pub(in crate::level::scene) fn play_body_hit_effect(
        &mut self,
        system: &str,
        from: [f32; 3],
        to: [f32; 3],
    ) {
        // {ДИЗ 0x5BA080} `sub_5BA080`: эффект попадания (слот 4 игрока эффектов) создаётся только когда мир рисуется (`sub_4037C0() != 0`); урон от этого не зависит.
        if self.inflight.brawl_presentation_hidden || !self.world_is_drawn() {
            return;
        }
        let clock = self.world.clock_seconds;
        self.audio
            .effects
            .play_two_point(&self.audio.effect_table, system, from, to, clock);
    }

    /// Взрыв — «посадка на землю» `sub_546EA0` → `sub_49CE60`, маршрут [`effects::PlayRoute::Ground`]. Так идут взрыв гранаты (`sub_5BE9C0`) и смерть техники (`sub_5824F0`); их системы (`hit_*_explosion*`) порождают слои только из этого набора.
    /// Звук — здесь же, а не у вызывающих: его строит конструктор СЛОЯ (`GrenadeEffect` ctor `sub_4D8240` → `FixedSound` `sub_4FA810`, ячейка `Sound File` строки системы), ни `sub_5BE9C0` (callees без звука), ни `sub_5824F0` своего звука не зовут. Раньше звук играл только вызывающий-граната, и смерть техники (ворота тюрьмы, `hit_large_g_explosion` → `explodes/ex1`) взрывалась беззвучно.
    pub(in crate::level::scene) fn play_explosion_effect(&mut self, system: &str, at: [f32; 3]) {
        if self.inflight.brawl_presentation_hidden {
            return;
        }
        self.play_effect_sound(system, at);
        let ground = self.ground_z_at(at);
        let clock = self.world.clock_seconds;
        // `to` = `at`: у гранатного менеджера (`0x5BE9C0`, поле +0x10) точка B другая, но её смысл не установлен; направление на поставляемом пути вырождено, шов `play_ground` готов на дочитку.
        self.audio
            .effects
            .play_ground(&self.audio.effect_table, system, at, at, ground, clock);
    }

    /// ≙ `sub_5BA690` (`EffectPlayer` слот 3) — трассер выстрела между дулом и целью. Имя системы — колонка `trace_effect` патрона (`AmmoInfo::trace_effect`, поле `item+152`, доказано дизассемблером парсера `sub_53DE10`).
    /// `sub_49F010` с набором SHOT и РИСУЕТ трассер, и отвечает **абсолютным временем прилёта** пули (`0x5BA33F fstp [edi+0x4C]` — ответ идёт в поле записи, `now` второй раз не прибавляется). Нет системы или слой нереализованного класса — 0, «мгновенно».
    pub(in crate::level::scene) fn play_tracer_effect(
        &mut self,
        system: &str,
        from: [f32; 3],
        to: [f32; 3],
    ) -> f32 {
        let clock = self.world.clock_seconds;
        // {ДИЗ 0x5BA230} `sub_5BA230`: под занавесом (`sub_4037C0() == 0`) время полёта пули 0 (`*(rec+0x4C) = dword_70D960`, «сейчас») и трассер не создаётся.
        if self.inflight.brawl_presentation_hidden || !self.world_is_drawn() {
            return clock;
        }
        self.audio
            .effects
            .play_shot(&self.audio.effect_table, system, from, to, clock)
    }
}
