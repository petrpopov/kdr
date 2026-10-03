//! Системы частиц: линия, хвост, световое пятно, линия-свет, вращающееся пятно.

use super::*;

/// `LineEffect` (id 1) -- трассер-линия между ДВУМЯ точками. Колонки (`sub_4DCBD0`,
/// копировщик `sub_498E10`): `Length` (+28) `WidthFirst` (+32) `WidthSecond` (+36)
/// `VelFactor` (+40); ширины — ПОЛУширины (полная ширина квада = 2W).
///
/// Тело рендера ПРОЧИТАНО (`classes/LineEffect.c`: ctor — 4 вершины; слот 1 `sub_4DE5C0` —
/// движение, слот 2 `sub_4DE0F0` — геометрия, слот 10 `sub_4DEB20` — UV/старт): за выстрел
/// летит ОДИН штрих длиной `Length`, а не цепочка сегментов. Закон движения (`sub_4DE5C0`):
/// `elapsed = t − birth`; `life = (dist + Length)/VelFactor` (поле +136); голова = старт +
/// `VelFactor·elapsed` по `normalize(to−from)` (vel = dir·VelFactor, поля +164..172),
/// прижатая к цели, когда от хвоста до цели осталось меньше `Length` (при короткой трассе
/// `dist < Length` — с первого кадра); хвост = голова − dir·`Length`, но не раньше старта;
/// `elapsed ≥ life` — штрих умер. UV (`sub_4DEB20`) приклеены к штриху: голова 0, хвост 1.
/// Цвет всех вершин — `0xFFFFFFFF`: весь цвет от материала (add-blend + clampmap).
///
/// История: до дочитки тела порт рисовал цепочку `ceil(dist/Length)` сегментов на всю
/// трассу с бегущей фазой и интерполяцией ширины — «нафантазированный код», снят.
#[derive(Clone, Debug, PartialEq)]
pub struct LineSystem {
    pub(super) length: f32,
    pub(super) width_first: f32,
    pub(super) width_second: f32,
    pub(super) vel_factor: f32,
    pub(super) from: [f32; 3],
    pub(super) to: [f32; 3],
    /// Момент рождения (часы менеджера). У оригинала birth пишется ПЕРВЫМ апдейтом
    /// (`sub_4DEB20` кладёт текущее время в +84 по флагу +76); порт спавнит и тикает
    /// одним и тем же часами, шов — `birth = now` при создании.
    pub(super) birth: f32,
}

impl LineSystem {
    #[must_use]
    pub fn new(
        length: f32,
        width_first: f32,
        width_second: f32,
        vel_factor: f32,
        from: [f32; 3],
        to: [f32; 3],
        birth: f32,
    ) -> Self {
        Self {
            length,
            width_first,
            width_second,
            vel_factor,
            from,
            to,
            birth,
        }
    }

    /// Жизнь ВИЗУАЛА (`sub_4DE5C0`, поле life +136): `(dist + Length)/VelFactor` — голова
    /// доезжает за `dist/Vel`, хвост догоняет ещё `Length/Vel`. Время прилёта УРОНА —
    /// другое (`sub_49F010`: `now + dist/VelFactor`, `effects::shot_flight_time`).
    #[must_use]
    pub fn visual_life(&self) -> f32 {
        if self.vel_factor > 0.0 {
            (self.distance() + self.length) / self.vel_factor
        } else {
            0.0
        }
    }

    #[must_use]
    pub(super) fn distance(&self) -> f32 {
        let (dx, dy, dz) = (
            self.to[0] - self.from[0],
            self.to[1] - self.from[1],
            self.to[2] - self.from[2],
        );
        (dx * dx + dy * dy + dz * dz).sqrt()
    }

    pub fn update(&mut self, _now: f32) {}

    /// ОДИН летящий штрих (`sub_4DE5C0`): спрайт — центр середины head↔tail, ось —
    /// направление трассы, полуширины — данные конца.
    #[must_use]
    pub fn sprites(&self, now: f32) -> Vec<ParticleSprite> {
        let distance = self.distance();
        if distance <= 1e-6 || self.length <= 1e-6 || self.vel_factor <= 0.0 {
            return Vec::new();
        }
        let axis = [
            (self.to[0] - self.from[0]) / distance,
            (self.to[1] - self.from[1]) / distance,
            (self.to[2] - self.from[2]) / distance,
        ];
        let elapsed = (now - self.birth).max(0.0);
        if elapsed >= self.visual_life() {
            return Vec::new();
        }
        // Голова прошла `VelFactor * elapsed` вдоль оси; хвост отлипает от старта, когда
        // голова ушла дальше `Length`.
        let travelled = self.vel_factor * elapsed;
        let tail_along = (travelled - self.length).max(0.0);
        // Голова прижимается к цели, когда от хвоста до цели меньше `Length`
        // (`sub_4DE5C0`: `Length > |end − tail| → head = end`); при `dist < Length`
        // (выстрел в упор) это верно с первого кадра.
        let head_along = if distance - tail_along < self.length {
            distance
        } else {
            travelled.min(distance)
        };
        let head = [
            self.from[0] + axis[0] * head_along,
            self.from[1] + axis[1] * head_along,
            self.from[2] + axis[2] * head_along,
        ];
        let tail = [
            self.from[0] + axis[0] * tail_along,
            self.from[1] + axis[1] * tail_along,
            self.from[2] + axis[2] * tail_along,
        ];
        vec![ParticleSprite {
            position: [
                (head[0] + tail[0]) * 0.5,
                (head[1] + tail[1]) * 0.5,
                (head[2] + tail[2]) * 0.5,
            ],
            // Размер не участвует: ширины штриха несут полуширины [`SpriteOrientation::Segment`].
            size: 0.0,
            // `sub_4DEB20`: 0xFFFFFFFF всем вершинам — цвет целиком от материала.
            color: [1.0; 4],
            uv: [0.0, 0.0, 1.0, 1.0],
            orientation: SpriteOrientation::Segment {
                axis,
                length: head_along - tail_along,
                width_first: self.width_first,
                width_second: self.width_second,
            },
        }]
    }

    #[must_use]
    pub fn particle_count(&self) -> usize {
        // ОДИН квад на выстрел (ctor `LineEffect`: 4 вершины).
        if self.distance() > 1e-6 && self.length > 1e-6 && self.vel_factor > 0.0 {
            1
        } else {
            0
        }
    }
}

/// W3.1: `TailEffect` (id 9) -- «хвост пули»: ДВУХТОЧЕЧНЫЙ класс выстрельного маршрута
/// (`sub_49F010` case 9), курящий шлейф вдоль пути from→to, пока пуля летит.
///
/// Разведка (vtable `0x68B6FC`, объект 0xC4 байта):
/// * **ctor `sub_4E4A10`**: from→+104, to→+116; `SizeBegin`·0.5→+144 и `SizeEnd`·0.5→+148
///   (ПОЛОВИНЫ колонок, как у `MeatEffect`); полёт `|to−from|/VelFactor`→+164;
///   `LifeTime`→+168, `Frequency`→+172; скорость `(to−from)/полёт`→+180; буферы на
///   `ceil(Frequency · полёт)` затяжек. Колонки (позиционно): `SizeBegin SizeEnd VelFactor
///   LifeTime Frequency`. Density НЕ входит: у ctor нет аргумента качества -- счёт затяжек
///   это `Frequency·полёт`, а не `MaxPartNum·density`.
/// * **слот 10 `sub_4E68D0`** (start, первый тик): старт-часы→+96, голова=from, последняя
///   эмиссия→+176 (= старт).
/// * **слот 1 `sub_4E5EC0`** (tick): голова = `from + скорость·(t − старт)`; пока
///   `полёт > (t − старт)`: `n = floor(Frequency·(t − последняя эмиссия))`, рождения в
///   моменты `последняя + i·шаг` В ТОЧКЕ, где голова была в момент рождения
///   (позиция = голова_сейчас − скорость·(n−i)·шаг); каждой затяжке -- случайный кадр
///   2×2 атласа (`(int)(rand01·4)`, draw-кейсы 0..3 = TL/TR/BL/BR). Обновление живых:
///   размер = lerp(SizeBegin/2, SizeEnd/2, age/life); цвет = серый
///   `(1 − age/life)·255` на ВСЕХ четырёх каналах (как `MeatEffect`); смерть по
///   `age ≥ life`.
/// * **слот 2 `sub_4E6A20`** (draw): звук в позицию головы; позиции/размеры/цвет/UV затяжек
///   в буферы; затем слот 11.
/// * **слот 11 `sub_4E5C20`**: билборд-билдер -- на каждую затяжку два треугольника,
///   углы `pos ± размер·k·U ± размер·k·W` (U/W -- экранный базис из объекта `[this+8]`,
///   k -- глобал спрайт-скейлов `dword_70ED88`, сосед `dword_70EDA0` = [`SPRITE_SCALE`]).
///   У порта это [`SpriteOrientation::Billboard`].
/// * **слот 4 `sub_4A1FD0`**: `return байт +192` -- «список затяжек пуст И полёт окончен».
///
/// ⚠️ [ВЫВ] Дрейф затяжек: тик сносит позицию шумовым полем
/// (`pos += SizeEnd/2 · noise(pos) · dt · 3/LifeTime`, сэмплер `sub_4E6D10` -- трилинейная
/// интерполяция решётки шумов контекста рендера, таблица в рантайме) -- таблица шума в
/// бинаре отсутствует, дрейф не переносится: затяжки висят, где родились
#[derive(Clone, Debug, PartialEq)]
pub struct TailSystem {
    /// `SizeBegin`·0.5 (ctor +144).
    pub(super) size_begin: f32,
    /// `SizeEnd`·0.5 (ctor +148).
    pub(super) size_end: f32,
    pub(super) vel_factor: f32,
    /// Жизнь ОТДЕЛЬНОЙ затяжки (не эффекта; ctor +168).
    pub(super) life_time: f32,
    /// Рождений в секунду пути (ctor +172).
    pub(super) frequency: f32,
    pub(super) from: [f32; 3],
    pub(super) to: [f32; 3],
    /// `(to − from) / полёт` (ctor +180): положение головы в момент t -- `from + vel·t`.
    pub(super) velocity: [f32; 3],
    /// `|to − from| / VelFactor` (ctor +164) -- время полёта пули.
    pub(super) flight_time: f32,
    /// Старт-часы (слот 10): первый тик стартует эффект, `None` -- ещё не тикал.
    pub(super) started_at: Option<f32>,
    /// `this[44]` (+176): до какого момента рождения уже выданы.
    pub(super) emitted_until: f32,
    pub(super) puffs: Vec<TailPuff>,
    pub(super) rng: Rng,
    /// W3.7: `TailCircleEffect` (id 28) -- тот же жизненный цикл затяжек (тик
    /// `sub_4E5EC0` и ctor `sub_4E4A10` ОБЩИЕ), но драу -- плоские диски ⟂ траектории
    /// (слот 2 `sub_4E6930` + слот 11 `sub_4E58D0`), не билборды.
    pub(super) circle: bool,
    /// W3.6: `TailParabolaEffect` (id 10) -- баллистическая дуга вместо прямой
    /// (тик `sub_4E6320`: z = z0 + vz·t + ½·Gravitation·t², vz подобран так, что дуга
    /// приходит в `to.z` к концу полёта: `vz = Δz/T − g·T/2`, ctor `sub_4E4DE0`).
    /// 0.0 -- прямая (`TailEffect`).
    pub(super) gravity: f32,
}

/// Одна затяжка хвоста ≙ `TailParticle` (vtable `0x68B6F4`, узел 68 байт).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct TailPuff {
    pub(super) birth: f32,
    pub(super) life: f32,
    /// Где голова пули была в момент рождения; [ВЫВ] дрейф не переносится.
    pub(super) position: [f32; 3],
    /// Кадр 2×2 атласа, жребий при рождении (`(int)(rand01·4)` в тике).
    pub(super) uv: [f32; 4],
}

impl TailSystem {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        size_begin: f32,
        size_end: f32,
        vel_factor: f32,
        life_time: f32,
        frequency: f32,
        from: [f32; 3],
        to: [f32; 3],
        seed: u32,
    ) -> Self {
        let mut velocity = [0.0f32; 3];
        let distance = {
            let (dx, dy, dz) = (to[0] - from[0], to[1] - from[1], to[2] - from[2]);
            (dx * dx + dy * dy + dz * dz).sqrt()
        };
        // Оригинал делит вслепую; у порта защита от вырожденных строк (VelFactor ≤ 0 не
        // шипнуто): полёт 0 = «не летит» -- ни одного рождения, эффект сразу исчерпан.
        let flight_time = if vel_factor > 0.0 {
            distance / vel_factor
        } else {
            0.0
        };
        if flight_time > 0.0 {
            for (axis, delta) in
                velocity
                    .iter_mut()
                    .zip([to[0] - from[0], to[1] - from[1], to[2] - from[2]])
            {
                *axis = delta / flight_time;
            }
        }
        Self {
            // ctor берёт ПОЛОВИНЫ обеих колонок размера (`this+36 = a8[7] * 0.5`).
            size_begin: size_begin * 0.5,
            size_end: size_end * 0.5,
            vel_factor,
            life_time,
            frequency,
            from,
            to,
            velocity,
            flight_time,
            started_at: None,
            emitted_until: 0.0,
            puffs: Vec::new(),
            rng: Rng::new(seed),
            circle: false,
            gravity: 0.0,
        }
    }

    /// W3.7: `TailCircleEffect` (id 28) -- «круговой» хвост: колонки и жизненный цикл
    /// затяжек ТЕ ЖЕ (парсер case 28 ≙ case 9; ctor `sub_4E4A10` общий, фабрики пишут
    /// `TailCircleEffect::vftable` `0x689BD0` поверх), отлична только отрисовка --
    /// плоские диски ⟂ линии полёта.
    /// W3.6: `TailParabolaEffect` (id 10) -- «хвост гранаты»: колонки `SizeBegin
    /// SizeEnd VelFactor Gravitation LifeTime Frequency` (парсер case 10 ≙ case 9 плюс
    /// `Gravitation`), ctor `sub_4E4DE0` = общий `sub_4E4A10` + vtable `0x68B730` и
    /// баллистическая поправка z-скорости; тик `sub_4E6320` рождает затяжки ВДОЛЬ ДУГИ,
    /// отрисовка -- билборды ТИПА Tail (драу `sub_4E6A20` общий).
    #[must_use]
    #[allow(clippy::too_many_arguments)]
    pub fn new_parabola(
        size_begin: f32,
        size_end: f32,
        vel_factor: f32,
        gravitation: f32,
        life_time: f32,
        frequency: f32,
        from: [f32; 3],
        to: [f32; 3],
        seed: u32,
    ) -> Self {
        let mut system = Self::new(
            size_begin, size_end, vel_factor, life_time, frequency, from, to, seed,
        );
        // Ctор: vz = Δz/T − g·T/2 -- дуга приходит в to.z к прилёту.
        system.velocity[2] =
            (to[2] - from[2]) / system.flight_time - gravitation * system.flight_time * 0.5;
        system.gravity = gravitation;
        system
    }

    /// W3.7: `TailCircleEffect` (id 28) -- «круговой» хвост: колонки и жизненный цикл
    /// затяжек ТЕ ЖЕ (парсер case 28 ≙ case 9; ctor `sub_4E4A10` общий, фабрики пишут
    /// `TailCircleEffect::vftable` `0x689BD0` поверх), отлична только отрисовка --
    /// плоские диски ⟂ линии полёта.
    #[must_use]
    #[allow(clippy::too_many_arguments)]
    pub fn new_circle(
        size_begin: f32,
        size_end: f32,
        vel_factor: f32,
        life_time: f32,
        frequency: f32,
        from: [f32; 3],
        to: [f32; 3],
        seed: u32,
    ) -> Self {
        let mut system = Self::new(
            size_begin, size_end, vel_factor, life_time, frequency, from, to, seed,
        );
        system.circle = true;
        system
    }

    /// Полёт пули `dist/VelFactor` (ctor +164) -- тестовый шов; прилёт УРОНА порт считает
    /// из той же колонки в [`super::effects`] (`sub_49F010` case 9: `dist/VelFactor + eps`).
    #[must_use]
    pub fn flight_time(&self) -> f32 {
        self.flight_time
    }

    /// Слот 4 (`sub_4A1FD0`, байт +192): список затяжек пуст И полёт окончен.
    #[must_use]
    pub fn is_exhausted(&self, now: f32) -> bool {
        self.started_at
            .is_some_and(|start| now - start > self.flight_time && self.puffs.is_empty())
    }

    pub fn update(&mut self, now: f32) {
        // Слот 10 стартует первым тиком: старт-часы и последняя эмиссия -- «сейчас».
        let start = match self.started_at {
            Some(start) => start,
            None => {
                self.started_at = Some(now);
                self.emitted_until = now;
                now
            }
        };
        let elapsed = now - start;
        // Гейт эмиссии: `полёт > (t − старт)` -- пуля ещё летит. После прилёта счётчик
        // эмиссии НЕ двигается: на дискретных тиках последний отрезок пути остаётся
        // некуреным -- так у оригинала.
        if self.flight_time > elapsed {
            let since = now - self.emitted_until;
            let due = (self.frequency * since).floor();
            if due > 0.0 {
                let step = since / due;
                for i in 1..=due as usize {
                    // Позиция затяжки = где голова была в момент её рождения:
                    // голова_сейчас − скорость·(n−i)·шаг (тик, `sub_4E5EC0`).
                    let back = (due - i as f32) * step;
                    let tau = elapsed - back;
                    self.puffs.push(TailPuff {
                        birth: self.emitted_until + i as f32 * step,
                        life: self.life_time,
                        // Позиция затяжки = где голова была в момент её рождения
                        // (тик): прямая -- голова_сейчас − скорость·back, дуга --
                        // та же формула с квадратичным членом (τ = возраст полёта).
                        position: [
                            self.from[0] + self.velocity[0] * tau,
                            self.from[1] + self.velocity[1] * tau,
                            self.from[2] + self.velocity[2] * tau + self.gravity * tau * tau * 0.5,
                        ],
                        uv: atlas_quadrant(&mut self.rng),
                    });
                }
                self.emitted_until = now;
            }
        }
        // Смерть по age ≥ life; затяжки НЕ дрейфуют ([ВЫВ]: шумовое поле sub_4E6D10).
        self.puffs.retain(|puff| now - puff.birth < puff.life);
    }

    #[must_use]
    pub fn sprites(&self, now: f32) -> Vec<ParticleSprite> {
        self.puffs
            .iter()
            .filter(|puff| now - puff.birth <= puff.life)
            .map(|puff| {
                let age = (now - puff.birth).max(0.0);
                let progress = if puff.life > 0.0 {
                    (age / puff.life).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                // Размер линейно между ПОЛОВИНАМИ SizeBegin и SizeEnd (тик: `i[7]`).
                let size = self.size_begin + (self.size_end - self.size_begin) * progress;
                // Серое затухание на всех четырёх каналах: `(1 − age/life)·255` ARGB.
                let brightness = 1.0 - progress;
                ParticleSprite {
                    position: puff.position,
                    size,
                    color: [brightness; 4],
                    uv: puff.uv,
                    orientation: if self.circle {
                        // W3.7: круг -- плоский диск ⟂ траектории (слот 11
                        // `sub_4E58D0`).
                        let (dx, dy, dz) = (
                            self.to[0] - self.from[0],
                            self.to[1] - self.from[1],
                            self.to[2] - self.from[2],
                        );
                        let length = (dx * dx + dy * dy + dz * dz).sqrt().max(f32::EPSILON);
                        SpriteOrientation::Disc {
                            axis: [dx / length, dy / length, dz / length],
                        }
                    } else {
                        SpriteOrientation::Billboard
                    },
                }
            })
            .collect()
    }

    #[must_use]
    pub fn particle_count(&self) -> usize {
        self.puffs.len()
    }
}

/// W3.2: четыре UV-окна «свет-пятна», цикл счётчика `counter & 3` тика `sub_4E21D0`
/// (константы 1056964608 = 0.25f, 1065353216 = 1.0f; порядок кейсов switch снят [ДИЗ]).
pub(super) const SHINE_SPOT_WINDOWS: [[f32; 4]; 4] = [
    // case 0: u ∈ [0, 0.25], v ∈ [0, 0.25].
    [0.0, 0.0, 0.25, 0.25],
    // case 1: u ∈ [0.25, 1], v ∈ [0, 0.25].
    [0.25, 0.0, 1.0, 0.25],
    // case 2: u ∈ [0, 0.25], v ∈ [0.25, 1].
    [0.0, 0.25, 0.25, 1.0],
    // case 3: u ∈ [0.25, 1], v ∈ [0.25, 1].
    [0.25, 0.25, 1.0, 1.0],
];

/// W3.2: `ShineSpotEffect` (id 7) -- «свет-пятно вдоль трассера». Вопреки имени это НЕ
/// свет сцены: draw-слот НЕ сабмитит динамический свет, а строит ОДИН билборд-квад,
/// летящий с головой пули. Разведка (vtable `0x689B38`, объект 0x9C байт; фабрика --
/// `sub_49F010` case 7):
///
/// * **ctor `sub_4DF5B0`** (базовый `SpotEffect`, vftable перезаписывается фабрикой на
///   `ShineSpotEffect`): from→+88, to→+100; `Size` (колонка 0, БЕЗ деления пополам --
///   не как у TailEffect)→+112; полёт `|to−from|/VelFactor` (колонка 1)→+132; скорость
///   `(to−from)/полёт`→+136; байт конца +148=0; бактва старт-флаг +76=1. Колонки
///   (позиционно): `Size VelFactor`. Плотность/ГСЧ не входят: класс без частиц и без
///   случайности -- кадр пятна детерминирован счётчиком.
/// * **слот 10 `sub_4E2B30`** (start, первый тик): старт-часы→+84, голова=from,
///   цвет всех вершин `this+116 = −1` (0xFFFFFFFF -- белый, весь цвет от материала),
///   UV на всё окно [0..1]² (сразу же перетирается телом того же тика -- наблюдаемым
///   не бывает).
/// * **слот 1 `sub_4E21D0`** (tick): `elapsed = t − старт`; пока `elapsed < полёт`:
///   голова = `from + скорость·elapsed`→+120, окно UV = кейс `counter & 3` из
///   [`SHINE_SPOT_WINDOWS`], `counter++` (+152, обнулён фабрикой); иначе -- байт
///   конца +148 = 1.
/// * **слот 2 `sub_4E2FB0`** (draw): звук в (голова, скорость); `sub_497AD0(1, …)` --
///   это memcpy позиции головы в буфер центра квада (+40), НЕ сабмит света; затем
///   `sub_4E1080`: 6 вершин-билборд (два треугольника вентиля: `center ± Size·U/W·
///   dword_70ED80`), цвет всех вершин = `this+116` (белый). Глобал `dword_70ED80`
///   инициализирован той же формулой, что и [`SPRITE_SCALE`] (`0x67B1C8` ≙ `0x67B2E8`
///   -- `1600/(tan(π/3)·420)`), т.е. размер квада порта -- сырая колонка `Size`.
/// * **слот 4 `sub_4A1FC0`**: `return байт +148`.
#[derive(Clone, Debug, PartialEq)]
pub struct ShineSpotSystem {
    /// `Size` (ctor +112), без половинания.
    pub(super) size: f32,
    pub(super) from: [f32; 3],
    /// `(to − from) / полёт` (ctor +136..+148).
    pub(super) velocity: [f32; 3],
    /// `|to − from| / VelFactor` (ctor +132).
    pub(super) flight_time: f32,
    /// Старт-часы (слот 10, первым тиком). `None` -- ещё не тикал.
    pub(super) started_at: Option<f32>,
    /// Голова пятна (тик, +120).
    pub(super) head: [f32; 3],
    /// Окно UV, записанное ПОСЛЕДНИМ тиком (тик пишет кейс `counter & 3`, потом `counter++`).
    pub(super) uv: [f32; 4],
    /// Счётчик кадров `+152` (обнулён фабрикой case 7).
    pub(super) frame: u32,
}

impl ShineSpotSystem {
    #[must_use]
    pub fn new(size: f32, vel_factor: f32, from: [f32; 3], to: [f32; 3]) -> Self {
        let (dx, dy, dz) = (to[0] - from[0], to[1] - from[1], to[2] - from[2]);
        let distance = (dx * dx + dy * dy + dz * dz).sqrt();
        // Оригинал делит вслепую; защита порта от вырожденной строки (VelFactor ≤ 0 не
        // шипнуто) -- как у W3.1: полёт 0 = «не летит», первый же тик кончает эффект.
        let flight_time = if vel_factor > 0.0 {
            distance / vel_factor
        } else {
            0.0
        };
        let velocity = if flight_time > 0.0 {
            [dx / flight_time, dy / flight_time, dz / flight_time]
        } else {
            [0.0; 3]
        };
        Self {
            size,
            from,
            velocity,
            flight_time,
            started_at: None,
            head: from,
            uv: SHINE_SPOT_WINDOWS[0],
            frame: 0,
        }
    }

    /// Полёт `dist/VelFactor` (ctor +132) -- тестовый шов; прилёт УРОНА порт считает из
    /// той же колонки в [`super::effects`] (`sub_49F010` case 7: `dist/VelFactor + eps`).
    #[must_use]
    pub fn flight_time(&self) -> f32 {
        self.flight_time
    }

    /// Слот 4 (`sub_4A1FC0`, байт +148): взводится тиком при `elapsed ≥ полёт`.
    #[must_use]
    pub fn is_exhausted(&self, now: f32) -> bool {
        self.started_at
            .is_some_and(|start| now - start >= self.flight_time)
    }

    pub fn update(&mut self, now: f32) {
        // Слот 10 стартует первым тиком: старт-часы и голова = from.
        let start = match self.started_at {
            Some(start) => start,
            None => {
                self.started_at = Some(now);
                self.head = self.from;
                now
            }
        };
        let elapsed = now - start;
        // Гейт `elapsed < полёт` (тик): после прилёта пятно замирает и NOT обновляется.
        if elapsed < self.flight_time {
            self.head = [
                self.from[0] + self.velocity[0] * elapsed,
                self.from[1] + self.velocity[1] * elapsed,
                self.from[2] + self.velocity[2] * elapsed,
            ];
            // Кадр пятна = кейс `counter & 3`, счётчик растёт КАЖДЫЙ тик полёта
            // (`sub_4E21D0`); стартовое «всё окно» слота 10 тем же тиком перетерто.
            self.uv = SHINE_SPOT_WINDOWS[(self.frame & 3) as usize];
            self.frame += 1;
        }
    }

    /// ОДИН квад-спрайт в голове пули (`sub_4E2FB0` + `sub_4E1080`): билборд размера
    /// `Size`, белый цвет (материал несёт свою окраску), UV-окно последнего тика.
    /// Пятно летит, пока летит пуля; с прилётом эффект снят слотом 4.
    #[must_use]
    pub fn sprites(&self, now: f32) -> Vec<ParticleSprite> {
        if !self
            .started_at
            .is_some_and(|start| now - start < self.flight_time)
        {
            return Vec::new();
        }
        vec![ParticleSprite {
            position: self.head,
            size: self.size,
            color: [1.0; 4],
            uv: self.uv,
            orientation: SpriteOrientation::Billboard,
        }]
    }

    #[must_use]
    pub fn particle_count(&self) -> usize {
        // Квад строится стартом и живёт в буферах до снятия эффекта (слот 4).
        self.started_at.map_or(0, |_| 1)
    }
}

/// W3.3: `LineDLightEffect` (id 25) -- «динамический свет выстрела»: ОДНА движущаяся
/// точка света (не серия). Разведка (vtable `0x68B90C`, объект 0xB8 байт; фабрика --
/// `sub_49F010` case 0x19):
///
/// * **парсер `sub_4CAFC0` case 25**: колонки `Radius R G B VelFactor` пакуются в
///   карту {Radius, `R<<16|G<<8|B` (0x00RRGGBB, каждый канал `> 0xFF → 255`), VelFactor}.
/// * **ctor `sub_4EA3F0`** (на базе `DLightEffect` `sub_4E9FC0`): байт старт-флага +76=1,
///   dword конца +132=0; from→+136, to→+148; Radius→+112, цвет→+116; голова=from→+100;
///   полёт `dist/VelFactor`→+96; скорость `(to−from)/полёт`→+172; единичная нормаль→+160.
/// * **слот 10 `sub_4EB390`** (start, первый тик): старт-часы→+92; СОЗДАЁТ Mark-узел
///   (new 0x50, `BaseMark` ctor `sub_414980`: позиция=голова, размер=`Radius`,
///   материал -- ЗАШИТАЯ строка `"dynlight"`, колонка материала слоя ИГНОРИРУЕТСЯ),
///   `mark+8 = this+116` (цвет), видимость=1, регистрация в списке рендера
///   (`sub_403F60` → vt+32 → `sub_410760`).
/// * **слот 1 `sub_4EB0B0`** (tick): `elapsed = t − старт`; пока `elapsed < полёт`:
///   голова = `from + скорость·elapsed`; иначе -- байт конца +132 = 1.
/// * **слот 2 `sub_4EB4F0`** (draw): звук в (голова, …); Mark ПЕРЕСТАВЛЯЕТСЯ в голову
///   (поля +16..+24 = позиция, байт +5 = 1) КАЖДЫМ кадром.
/// * **слот 4 `sub_4E0B20`**: `return байт +132`; слот 0 (dtor `sub_4EA840`) снимает
///   Mark -- свет живёт ровно столько, сколько эффект.
/// * **Материал `dynlight`** ([ДАН] `shaders.sys/effects.shader:619`): `zbias -1`,
///   `blendfunc one one` (аддитив), `clampmap blackmark.tga`, `rgbgen vertex` -- цвет
///   несёт вершина (наш упакованный 0x00RRGGBB; альфа в dword НУЛЕВАЯ и материалом не
///   читается). Затухания НЕТ: параметры только радиус/цвет/скорость.
///
/// ⚠️ [ВЫВ] Оригинал рисует пятно ПРОЕКЦИЕЙ на геометрию (семейство Mark/Splash/DMark,
/// `zbias −1`); внутренности проекции не читались. Порт рисует билборд-спрайт материала
/// `dynlight` в партикль-проходе -- положение/радиус/цвет/время верны, проекция приближена
#[derive(Clone, Debug, PartialEq)]
pub struct LineDLightSystem {
    /// `Radius` (ctor +112) -- размер Mark-пятна.
    pub(super) radius: f32,
    /// Упакованный парсером цвет `R<<16|G<<8|B` в нормализованных долях; альфа не
    /// переносится (аддитивный материал её не читает).
    pub(super) color: [f32; 4],
    pub(super) from: [f32; 3],
    /// `(to − from) / полёт` (ctor +172..+180).
    pub(super) velocity: [f32; 3],
    /// `|to − from| / VelFactor` (ctor +96).
    pub(super) flight_time: f32,
    /// Старт-часы (слот 10, первым тиком). `None` -- Mark ещё не создан.
    pub(super) started_at: Option<f32>,
    /// Голова света (тик, +100).
    pub(super) head: [f32; 3],
}

impl LineDLightSystem {
    #[must_use]
    pub fn new(
        radius: f32,
        r: f32,
        g: f32,
        b: f32,
        vel_factor: f32,
        from: [f32; 3],
        to: [f32; 3],
    ) -> Self {
        // Парсер case 25: каждый канал `if (v > 0xFF) v = 255` -- только ВЕРХНИЙ кламп.
        let channel = |value: f32| (if value > 255.0 { 255.0 } else { value }) / 255.0;
        let (dx, dy, dz) = (to[0] - from[0], to[1] - from[1], to[2] - from[2]);
        let distance = (dx * dx + dy * dy + dz * dz).sqrt();
        let flight_time = if vel_factor > 0.0 {
            distance / vel_factor
        } else {
            0.0
        };
        let velocity = if flight_time > 0.0 {
            [dx / flight_time, dy / flight_time, dz / flight_time]
        } else {
            [0.0; 3]
        };
        Self {
            radius,
            color: [channel(r), channel(g), channel(b), 1.0],
            from,
            velocity,
            flight_time,
            started_at: None,
            head: from,
        }
    }

    /// Полёт `dist/VelFactor` (ctor +96) -- тестовый шов; прилёт УРОНА из той же колонки
    /// (`sub_49F010` case 0x19: `dist/VelFactor + eps`).
    #[must_use]
    pub fn flight_time(&self) -> f32 {
        self.flight_time
    }

    /// Цвет пятна нормализованными долями -- тестовый шов упаковки `R<<16|G<<8|B`.
    #[must_use]
    pub fn color(&self) -> [f32; 4] {
        self.color
    }

    /// Слот 4 (`sub_4E0B20`, байт +132): взводится тиком при `elapsed ≥ полёт`.
    #[must_use]
    pub fn is_exhausted(&self, now: f32) -> bool {
        self.started_at
            .is_some_and(|start| now - start >= self.flight_time)
    }

    pub fn update(&mut self, now: f32) {
        // Слот 10 первым тиком: старт-часы, Mark в позиции from.
        let start = match self.started_at {
            Some(start) => start,
            None => {
                self.started_at = Some(now);
                self.head = self.from;
                now
            }
        };
        let elapsed = now - start;
        // Гейт `elapsed < полёт` (тик): после прилёта голова замирает, свет вот-вот снят.
        if elapsed < self.flight_time {
            self.head = [
                self.from[0] + self.velocity[0] * elapsed,
                self.from[1] + self.velocity[1] * elapsed,
                self.from[2] + self.velocity[2] * elapsed,
            ];
        }
    }

    /// ОДНО пятно света в голове пули: радиус `Radius`, цвет -- упакованный парсером,
    /// материей порта служит зашитый оригиналом `dynlight` (кладёт [`super::effects`],
    /// не колонка слоя).
    #[must_use]
    pub fn sprites(&self, now: f32) -> Vec<ParticleSprite> {
        if !self
            .started_at
            .is_some_and(|start| now - start < self.flight_time)
        {
            return Vec::new();
        }
        vec![ParticleSprite {
            position: self.head,
            size: self.radius,
            color: self.color,
            uv: [0.0, 0.0, 1.0, 1.0],
            // Глазная доводка 26.09: БИЛБОРД радиуса умножался на камерный
            // SPRITE_SCALE -- пятно 2.2 давало 4.8-метровую кляксу в лицо камере.
            // Оригинал ПРОЕЦИРУЕТ свет на геометрию (Mark-узел, zbias −1) --
            // ближайший наблюдаемый эквивалент: горизонтальный диск (Disc), рендер
            // НЕ умножает его на камерный множитель, радиус = сырая колонка.
            orientation: SpriteOrientation::Disc {
                axis: [0.0, 0.0, 1.0],
            },
        }]
    }

    #[must_use]
    pub fn particle_count(&self) -> usize {
        // Mark существует со старта до снятия эффекта (dtor `sub_4EA840`).
        self.started_at.map_or(0, |_| 1)
    }
}

/// Поворот вектора вокруг ОСИ выстрела (формула Родрига; у оригинала -- пара
/// `sub_4B0950` (матрица поворота вокруг оси) + `sub_4B07C0` (умножение), тик и драу
/// `RotateSpotEffect`).
pub(super) fn rotate_about_axis(vector: [f32; 3], axis: [f32; 3], angle: f32) -> [f32; 3] {
    let (sin, cos) = angle.sin_cos();
    let cross = [
        axis[1] * vector[2] - axis[2] * vector[1],
        axis[2] * vector[0] - axis[0] * vector[2],
        axis[0] * vector[1] - axis[1] * vector[0],
    ];
    let dot = axis[0] * vector[0] + axis[1] * vector[1] + axis[2] * vector[2];
    [
        vector[0] * cos + cross[0] * sin + axis[0] * dot * (1.0 - cos),
        vector[1] * cos + cross[1] * sin + axis[1] * dot * (1.0 - cos),
        vector[2] * cos + cross[2] * sin + axis[2] * dot * (1.0 - cos),
    ]
}

/// W3.4: `RotateSpotEffect` (id 11) -- «вращающееся пятно» ОБЫЧНОГО выстрела
/// (`trace_shot_*`, пушки `trace_cannon_*`). Разведка (vtable `0x68B554`, объект 0xD0
/// байт; фабрики: SHOT `sub_49F010` case 0xB и GROUND `sub_49CE60` case 0xB с z+1.7):
///
/// * **парсер `sub_4CAFC0` case 11**: колонки `SizeFirst SizeLast SequenceNumber
///   Radiuses_start&end VelFactor AngVel SequenceSize Delta Disp` (радиусы -- ПАРА из
///   одной ячейки, как цвет MarkEffect; Disp -- байт).
/// * **ctor `sub_4DF240`**: from→+88, to→+100; полёт `|to−from|/VelFactor`→+172,
///   скорость→+176; счёт квадов `SequenceNumber·SequenceSize`→+24, буферы позиций
///   12·счёт→+36/+40, 12·SequenceSize→+136/+140, множители 4·SequenceNumber→+144;
///   байт конца +204 = 0, старт-флаг +76 = 1.
/// * **слот 10 `sub_4E28A0`** (старт): старт-часы→+84; UV полного окна и белый цвет
///   всем квадам; базис: `dir = normalize(to−from)`→+160,
///   `side = normalize(cross(dir, X))·Radiuses_start`→+148; множители кольца j:
///   `Disp ? rand()·(1/32768) : 1.0`. Вырожденный выстрел вдоль X даёт нулевой
///   cross -- оригинал получает NaN, порт кладёт нулевой офсет (кольцо схлопывается).
/// * **слот 1 `sub_4E1FD0`** (тик): точка i (из SequenceSize) рождена в `i·Delta`;
///   возраст вне `[0, полёт)` -- точка «паркуется» позицией (8965, 8965, 8965)
///   (0x461C4200 ×3, за экраном); активная: позиция `from + скорость·возраст`,
///   офсет `rotate(side, dir, AngVel·возраст mod 2π)·radius(возраст)`, где
///   `radius(t) = lerp(Radiuses_start, Radiuses_end, t/полёт)` -- умножается ПОВЕРХ
///   уже вшитого в side `Radiuses_start` (так у оригинала: слот 10 печёт
///   `side·r_start`, тик домножает на интерполяцию). Конец эффекта: байт +204 при
///   `elapsed − SequenceSize·Delta ≥ полёт`.
/// * **слот 2 `sub_4E2DE0`** (драу): звук в первой точке со скоростью; кольцо j
///   (SequenceNumber штук): `позиция + rotate(офсет, dir, 2πj/N)·множожитель[j]`
///   (j=0 -- центр без множителя); затем сабмит `sub_4E0CD0` разворачивает квады
///   билбордом: размер `lerp(SizeFirst, SizeLast, i/SequenceSize)` (обновляется на
///   j, кратном N), цвет -- серый фейд `255 − 200·серийный/всего` во все четыре
///   канала, `SPRITE_SCALE` как у всех спрайтовых проходов.
/// * **слот 4 `sub_4E0B00`**: `return байт +204`.
#[derive(Clone, Debug, PartialEq)]
pub struct RotateSpotSystem {
    pub(super) size_first: f32,
    pub(super) size_last: f32,
    /// `SequenceNumber` -- число спрайтов в кольце (N).
    pub(super) ring: usize,
    pub(super) radius_start: f32,
    pub(super) radius_end: f32,
    pub(super) from: [f32; 3],
    /// `(to − from) / полёт`.
    pub(super) velocity: [f32; 3],
    /// `|to − from| / VelFactor` (ctor +172).
    pub(super) flight_time: f32,
    /// `AngVel` (рад/с).
    pub(super) ang_vel: f32,
    /// `SequenceSize` -- число точек вдоль линии (M).
    pub(super) spots: usize,
    /// `Delta` -- интервал рождения точек.
    pub(super) delta: f32,
    /// Множители кольца j (слот 10): `Disp ? rand01 : 1.0`.
    pub(super) multipliers: Vec<f32>,
    /// `side = normalize(cross(dir, X))·Radiuses_start` (слот 10, +148).
    pub(super) side: [f32; 3],
    /// `dir = normalize(to − from)` (+160).
    pub(super) dir: [f32; 3],
    /// Старт-часы (слот 10, первым тиком). `None` -- квадов ещё нет.
    pub(super) started_at: Option<f32>,
}

impl RotateSpotSystem {
    #[must_use]
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        size_first: f32,
        size_last: f32,
        ring: usize,
        radius_start: f32,
        radius_end: f32,
        vel_factor: f32,
        ang_vel: f32,
        spots: usize,
        delta: f32,
        disp: bool,
        from: [f32; 3],
        to: [f32; 3],
        seed: u32,
    ) -> Self {
        let (dx, dy, dz) = (to[0] - from[0], to[1] - from[1], to[2] - from[2]);
        let distance = (dx * dx + dy * dy + dz * dz).sqrt();
        // Оригинал делит вслепую; защита порта от вырожденной строки -- как у W3.2/W3.3.
        let flight_time = if vel_factor > 0.0 {
            distance / vel_factor
        } else {
            0.0
        };
        let velocity = if flight_time > 0.0 {
            [dx / flight_time, dy / flight_time, dz / flight_time]
        } else {
            [0.0; 3]
        };
        let length = distance.max(f32::EPSILON);
        let dir = [dx / length, dy / length, dz / length];
        // Слот 10: side = normalize(cross(dir, X))·r_start. Вырождение (выстрел вдоль X)
        // оригинала даёт NaN; порт -- нулевой офсет.
        let cross = [0.0, dir[2], -dir[1]];
        let cross_len = (cross[1] * cross[1] + cross[2] * cross[2]).sqrt();
        let side = if cross_len > f32::EPSILON {
            [
                0.0,
                cross[1] / cross_len * radius_start,
                cross[2] / cross_len * radius_start,
            ]
        } else {
            [0.0; 3]
        };
        let mut rng = Rng::new(seed);
        let multipliers = (0..ring)
            .map(|_| if disp { rng.unit() } else { 1.0 })
            .collect();
        Self {
            size_first,
            size_last,
            ring: ring.max(1),
            radius_start,
            radius_end,
            from,
            velocity,
            flight_time,
            ang_vel,
            spots,
            delta,
            multipliers,
            side,
            dir,
            started_at: None,
        }
    }

    /// Полёт `dist/VelFactor` (ctor +172) -- тестовый шов; прилёт УРОНА из той же
    /// колонки (`sub_49F010` case 0xB: `dist/VelFactor + eps`).
    #[must_use]
    pub fn flight_time(&self) -> f32 {
        self.flight_time
    }

    /// Слот 4 (`sub_4E0B00`, байт +204): взводится тиком при
    /// `elapsed − SequenceSize·Delta ≥ полёт`.
    #[must_use]
    pub fn is_exhausted(&self, now: f32) -> bool {
        self.started_at
            .is_some_and(|start| now - start - self.spots as f32 * self.delta >= self.flight_time)
    }

    pub fn update(&mut self, now: f32) {
        if self.started_at.is_none() {
            self.started_at = Some(now);
        }
    }

    /// N·M билбордов: вокруг каждой живой точки линии -- кольцо из N спрайтов
    /// (`sub_4E2DE0` + `sub_4E0CD0`). Точка вне `[0, полёт)` паркуется за экраном и
    /// портом не рисуется.
    #[must_use]
    pub fn sprites(&self, now: f32) -> Vec<ParticleSprite> {
        let Some(start) = self.started_at else {
            return Vec::new();
        };
        let elapsed = now - start;
        let mut sprites = Vec::with_capacity(self.ring * self.spots);
        for i in 0..self.spots {
            let age = elapsed - i as f32 * self.delta;
            if age <= 0.0 || age >= self.flight_time {
                continue;
            }
            let center = [
                self.from[0] + self.velocity[0] * age,
                self.from[1] + self.velocity[1] * age,
                self.from[2] + self.velocity[2] * age,
            ];
            // Тик: офсет = rotate(side, dir, AngVel·возраст mod 2π) · radius(возраст).
            let radius = self.radius_start
                + (self.radius_end - self.radius_start) * (age / self.flight_time);
            let angle = (self.ang_vel * age).rem_euclid(std::f32::consts::TAU);
            let offset = rotate_about_axis(self.side, self.dir, angle);
            let offset = [offset[0] * radius, offset[1] * radius, offset[2] * radius];
            // Сабмит: размер и цвет -- по номеру ТОЧКИ (обновляются на j, кратном N).
            let size = self.size_first
                - (self.size_first - self.size_last) * (i as f32 / self.spots.max(1) as f32);
            let gray = (255.0
                - 200.0 * (i as f32 * self.ring as f32) / (self.spots.max(1) * self.ring) as f32)
                / 255.0;
            let color = [gray, gray, gray, gray];
            for j in 0..self.ring {
                // Драу: кольцо j = rotate(офсет, dir, 2πj/N)·множитель[j]; j=0 -- центр
                // без множителя.
                let ring_angle = std::f32::consts::TAU * j as f32 / self.ring as f32;
                let rotated = rotate_about_axis(offset, self.dir, ring_angle);
                let mult = if j == 0 { 1.0 } else { self.multipliers[j] };
                sprites.push(ParticleSprite {
                    position: [
                        center[0] + rotated[0] * mult,
                        center[1] + rotated[1] * mult,
                        center[2] + rotated[2] * mult,
                    ],
                    size,
                    color,
                    uv: [0.0, 0.0, 1.0, 1.0],
                    orientation: SpriteOrientation::Billboard,
                });
            }
        }
        sprites
    }

    #[must_use]
    pub fn particle_count(&self) -> usize {
        // Квады строятся стартом (слот 10 заполняет весь буфер) и живут до снятия
        // эффекта слотом 4; мёртвые точки лишь паркуются за экран.
        self.started_at.map_or(0, |_| self.ring * self.spots)
    }
}
