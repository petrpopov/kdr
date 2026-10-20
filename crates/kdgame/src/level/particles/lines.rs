//! Системы частиц: линия, хвост, световое пятно, линия-свет, вращающееся пятно.

use super::*;
use crate::core::consts::BYTE_CHANNEL_MAX;

/// Насколько темнеет последняя точка вращающегося пятна: серый
/// `(255 − 200·i·Ring/(Spots·Ring))/255` по номеру точки (`RotateSpotEffect`, ctor `sub_4DF240`;
/// адрес сабмита не выяснен).
const ROTATE_SPOT_GRAY_DROP: f32 = 200.0;

/// `LineEffect` (id 1) — трассер-линия между ДВУМЯ точками. Колонки (`sub_4DCBD0`, копировщик `sub_498E10`): `Length` (+28) `WidthFirst` (+32) `WidthSecond` (+36) `VelFactor` (+40); ширины — ПОЛУширины (полная ширина квада = 2W).
///
/// Тело рендера прочитано (`classes/LineEffect.c`: ctor — 4 вершины; слот 1 `sub_4DE5C0` — движение, слот 2 `sub_4DE0F0` — геометрия, слот 10 `sub_4DEB20` — UV/старт): за выстрел летит ОДИН штрих длиной `Length`, не цепочка сегментов. Движение (`sub_4DE5C0`): `elapsed = t − birth`; `life = (dist + Length)/VelFactor` (+136); голова = старт + `VelFactor·elapsed` по `normalize(to−from)` (vel = dir·VelFactor, +164..172), прижатая к цели, когда от хвоста до цели осталось меньше `Length` (при `dist < Length` — с первого кадра); хвост = голова − dir·`Length`, но не раньше старта; `elapsed ≥ life` — штрих умер. UV (`sub_4DEB20`) приклеены к штриху: голова 0, хвост 1. Цвет вершин `0xFFFFFFFF`: весь цвет от материала (add-blend + clampmap).
#[derive(Clone, Debug, PartialEq)]
pub struct LineSystem {
    pub(super) length: f32,
    pub(super) width_first: f32,
    pub(super) width_second: f32,
    pub(super) vel_factor: f32,
    pub(super) from: [f32; 3],
    pub(super) to: [f32; 3],
    /// Момент рождения (часы менеджера). У оригинала birth пишется ПЕРВЫМ апдейтом (`sub_4DEB20` кладёт время в +84 по флагу +76); порт спавнит и тикает одними часами, шов — `birth = now`.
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

    /// Жизнь ВИЗУАЛА (`sub_4DE5C0`, life +136): `(dist + Length)/VelFactor` — голова доезжает за `dist/Vel`, хвост догоняет ещё `Length/Vel`. Время прилёта УРОНА другое (`sub_49F010`: `now + dist/VelFactor`, `effects::shot_flight_time`).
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

    /// ОДИН летящий штрих (`sub_4DE5C0`): центр спрайта — середина head↔tail, ось — направление трассы, полуширины — данные конца.
    #[must_use]
    pub fn sprites(&self, now: f32) -> Vec<ParticleSprite> {
        let distance = self.distance();
        if distance <= DIRECTION_EPSILON
            || self.length <= DIRECTION_EPSILON
            || self.vel_factor <= 0.0
        {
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
        // Голова прошла `VelFactor * elapsed` вдоль оси; хвост отлипает от старта, когда голова ушла дальше `Length`.
        let travelled = self.vel_factor * elapsed;
        let tail_along = (travelled - self.length).max(0.0);
        // Голова прижимается к цели, когда от хвоста до цели меньше `Length` (`sub_4DE5C0`: `Length > |end − tail| → head = end`); при `dist < Length` (в упор) — с первого кадра.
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
        if self.distance() > DIRECTION_EPSILON
            && self.length > DIRECTION_EPSILON
            && self.vel_factor > 0.0
        {
            1
        } else {
            0
        }
    }
}

/// `TailEffect` (id 9) — «хвост пули»: ДВУХТОЧЕЧНЫЙ класс выстрельного маршрута (`sub_49F010` case
/// 9), шлейф по пути from→to. Разведка (vtable `0x68B6FC`, объект 0xC4):
///
/// * ctor `sub_4E4A10`: `SizeBegin`·0.5, `SizeEnd`·0.5 (ПОЛОВИНЫ колонок, как `MeatEffect`); полёт
///   `|to−from|/VelFactor`; буферы на `ceil(Frequency · полёт)` затяжек. Колонки: `SizeBegin
///   SizeEnd VelFactor LifeTime Frequency`; Density НЕ входит (счёт `Frequency·полёт`, не
///   `MaxPartNum·density`);
/// * слот 10 `sub_4E68D0` (старт); слот 1 `sub_4E5EC0` (тик): голова `from + скорость·(t − старт)`;
///   пока `полёт > (t − старт)`: `n = floor(Frequency·(t − последняя эмиссия))`, рождения в моменты
///   `последняя + i·шаг` ГДЕ голова была при рождении; кадр 2×2 атласа `(int)(rand01·4)`; размер =
///   lerp(SizeBegin/2, SizeEnd/2, age/life), цвет — серый `(1 − age/life)·255` на ВСЕХ четырёх
///   каналах; смерть `age ≥ life`;
/// * слот 2 `sub_4E6A20` (draw: звук в голову; затем слот 11); слот 11 `sub_4E5C20`: билборд — два
///   треугольника на затяжку, `pos ± размер·k·U ± размер·k·W` (k — глобал `dword_70ED88`, сосед
///   `dword_70EDA0` = [`SPRITE_SCALE`]); у порта [`SpriteOrientation::Billboard`]; слот 4
///   `sub_4A1FD0`: `return байт +192` («список пуст И полёт окончен»).
///
/// {ВЫВ} Дрейф затяжек (`pos += SizeEnd/2 · noise(pos) · dt · 3/LifeTime`, `sub_4E6D10` —
/// трилинейный сэмплер решётки шумов контекста рендера) не переносится: таблицы шума в бинаре нет,
/// затяжки висят, где родились.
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
    /// `(to − from) / полёт` (ctor +180): голова в момент t — `from + vel·t`.
    pub(super) velocity: [f32; 3],
    /// `|to − from| / VelFactor` (ctor +164) — время полёта пули.
    pub(super) flight_time: f32,
    /// Старт-часы (слот 10): первый тик стартует эффект, `None` — ещё не тикал.
    pub(super) started_at: Option<f32>,
    /// `this[44]` (+176): до какого момента рождения уже выданы.
    pub(super) emitted_until: f32,
    pub(super) puffs: Vec<TailPuff>,
    pub(super) rng: Rng,
    /// `TailCircleEffect` (id 28): тот же жизненный цикл затяжек (тик `sub_4E5EC0` и ctor `sub_4E4A10` общие), но draw — плоские диски ⟂ траектории (слот 2 `sub_4E6930` + слот 11 `sub_4E58D0`), не билборды.
    pub(super) circle: bool,
    /// `TailParabolaEffect` (id 10): баллистическая дуга вместо прямой (тик `sub_4E6320`: z = z0 + vz·t + ½·Gravitation·t², vz подобран так, что дуга приходит в `to.z` к концу полёта: `vz = Δz/T − g·T/2`, ctor `sub_4E4DE0`); 0.0 — прямая (`TailEffect`).
    pub(super) gravity: f32,
}

/// Одна затяжка хвоста ≙ `TailParticle` (vtable `0x68B6F4`, узел 68 байт).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct TailPuff {
    pub(super) birth: f32,
    pub(super) life: f32,
    /// Где голова пули была в момент рождения; {ВЫВ} дрейф не переносится.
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
        // Оригинал делит вслепую; защита порта от вырожденных строк (VelFactor ≤ 0 не шипнуто): полёт 0 = «не летит» — ни одного рождения, эффект сразу исчерпан.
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

    /// `TailCircleEffect` (id 28) — «круговой» хвост: колонки и цикл затяжек те же (парсер case 28 ≙ case 9; ctor `sub_4E4A10` общий, фабрики пишут `TailCircleEffect::vftable` `0x689BD0` поверх), отлична отрисовка — плоские диски ⟂ линии полёта.
    /// `TailParabolaEffect` (id 10) — «хвост гранаты»: колонки `SizeBegin SizeEnd VelFactor Gravitation LifeTime Frequency` (case 10 ≙ case 9 плюс `Gravitation`), ctor `sub_4E4DE0` = общий `sub_4E4A10` + vtable `0x68B730` и баллистическая поправка z-скорости; тик `sub_4E6320` рождает затяжки ВДОЛЬ ДУГИ, отрисовка — билборды типа Tail (draw `sub_4E6A20` общий).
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
        // ctor: vz = Δz/T − g·T/2 — дуга приходит в to.z к прилёту.
        system.velocity[2] =
            (to[2] - from[2]) / system.flight_time - gravitation * system.flight_time * 0.5;
        system.gravity = gravitation;
        system
    }

    /// `TailCircleEffect` (id 28) — «круговой» хвост: колонки и цикл затяжек те же (парсер case 28 ≙ case 9; ctor `sub_4E4A10` общий, фабрики пишут `TailCircleEffect::vftable` `0x689BD0` поверх), отлична отрисовка — плоские диски ⟂ линии полёта.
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

    /// Полёт пули `dist/VelFactor` (ctor +164) — шов тестов; прилёт УРОНА порт считает из той же колонки в `super::effects` (`sub_49F010` case 9: `dist/VelFactor + eps`).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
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
        // Слот 10 стартует первым тиком: старт-часы и последняя эмиссия — «сейчас».
        let start = match self.started_at {
            Some(start) => start,
            None => {
                self.started_at = Some(now);
                self.emitted_until = now;
                now
            }
        };
        let elapsed = now - start;
        // Гейт эмиссии: `полёт > (t − старт)`. После прилёта счётчик эмиссии НЕ двигается: на дискретных тиках последний отрезок пути остаётся некуреным — так у оригинала.
        if self.flight_time > elapsed {
            let since = now - self.emitted_until;
            let due = (self.frequency * since).floor();
            if due > 0.0 {
                let step = since / due;
                for i in 1..=due as usize {
                    // Позиция затяжки = где голова была при рождении: голова_сейчас − скорость·(n−i)·шаг (тик, `sub_4E5EC0`).
                    let back = (due - i as f32) * step;
                    let tau = elapsed - back;
                    self.puffs.push(TailPuff {
                        birth: self.emitted_until + i as f32 * step,
                        life: self.life_time,
                        // Позиция затяжки = где голова была при рождении (тик): прямая — голова_сейчас − скорость·back, дуга — та же формула с квадратичным членом (τ = возраст полёта).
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
        // Смерть по age ≥ life; затяжки НЕ дрейфуют ({ВЫВ}: шумовое поле sub_4E6D10).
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
                    // Круг рисует ВСЮ текстуру: слот 10 `TailCircleEffect` (`sub_4E67B0`, {ДИЗ 0x4E680F..0x4E68A7}) пишет каждому квадрату UV 0..1, а его отрисовка (`sub_4E6930`) UV не трогает — четверть атласа 2×2 пишет только отрисовка обычного хвоста (`sub_4E6A20`, {ДИЗ 0x4E6B14..0x4E6C1D}). Четверть одиночной картинки (звезда `electric_flash.tga`) резала лучи краем квадрата — «квадраты» попадания электрическим патроном. Жребий кадра остаётся: тик общий (`sub_4E5EC0`), последовательность случайных чисел та же.
                    uv: if self.circle {
                        [0.0, 0.0, 1.0, 1.0]
                    } else {
                        puff.uv
                    },
                    orientation: if self.circle {
                        // Круг — плоский диск ⟂ траектории (слот 11 `sub_4E58D0`).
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

/// Четыре UV-окна «свет-пятна» `[u0, v0, u1, v1]`, цикл счётчика `counter & 3` тика `sub_4E21D0`:
/// четверти атласа 2×2. Константы `dword_682AB4` = 0x3F000000 = 0.5f, `dword_68210C` = 1.0f;
/// порядок кейсов switch `jpt_4E2282` снят {ДИЗ}. Раньше 0x3F000000 было прочитано как 0.25f, и
/// три окна из четырёх резали кадр атласа полосой 0.75×0.25 («белые зубцы» у трассеров).
pub(super) const SHINE_SPOT_WINDOWS: [[f32; 4]; 4] = [
    [0.0, 0.0, 0.5, 0.5],
    [0.5, 0.0, 1.0, 0.5],
    [0.0, 0.5, 0.5, 1.0],
    [0.5, 0.5, 1.0, 1.0],
];

/// `ShineSpotEffect` (id 7) — «свет-пятно вдоль трассера»; вопреки имени НЕ свет сцены: draw-слот
/// строит ОДИН билборд-квад, летящий с головой пули. Разведка (vtable `0x689B38`, объект 0x9C;
/// фабрика `sub_49F010` case 7):
///
/// * ctor `sub_4DF5B0` (базовый `SpotEffect`, vftable перезаписывается фабрикой): `Size` (колонка
///   0, БЕЗ деления пополам — не как у TailEffect); полёт `|to−from|/VelFactor` (колонка 1); байт
///   конца +148=0; старт-флаг +76=1. Колонки `Size VelFactor`; кадр пятна детерминирован счётчиком;
/// * слот 10 `sub_4E2B30`: цвет вершин `this+116 = −1` (белый, цвет от материала), UV на всё окно;
///   слот 1 `sub_4E21D0`: пока `elapsed < полёт` голова = `from + скорость·elapsed`, окно UV =
///   `counter & 3` из `SHINE_SPOT_WINDOWS`, `counter++`; иначе +148 = 1;
/// * слот 2 `sub_4E2FB0`: `sub_497AD0(1, …)` — memcpy головы в центр квада (НЕ сабмит света),
///   `sub_4E1080`: 6 вершин `center ± Size·U/W·dword_70ED80` (инициализирован как [`SPRITE_SCALE`],
///   `0x67B1C8` ≙ `0x67B2E8`, `1600/(tan(π/3)·420)`), размер квада порта — сырая `Size`; слот 4
///   `sub_4A1FC0`: `return байт +148`.
#[derive(Clone, Debug, PartialEq)]
pub struct ShineSpotSystem {
    /// `Size` (ctor +112), без половинания.
    pub(super) size: f32,
    pub(super) from: [f32; 3],
    /// `(to − from) / полёт` (ctor +136..+148).
    pub(super) velocity: [f32; 3],
    /// `|to − from| / VelFactor` (ctor +132).
    pub(super) flight_time: f32,
    /// Старт-часы (слот 10, первым тиком); `None` — ещё не тикал.
    pub(super) started_at: Option<f32>,
    /// Голова пятна (тик, +120).
    pub(super) head: [f32; 3],
    /// Окно UV последнего тика (тик пишет кейс `counter & 3`, потом `counter++`).
    pub(super) uv: [f32; 4],
    /// Счётчик кадров `+152` (обнулён фабрикой case 7).
    pub(super) frame: u32,
}

impl ShineSpotSystem {
    #[must_use]
    pub fn new(size: f32, vel_factor: f32, from: [f32; 3], to: [f32; 3]) -> Self {
        let (dx, dy, dz) = (to[0] - from[0], to[1] - from[1], to[2] - from[2]);
        let distance = (dx * dx + dy * dy + dz * dz).sqrt();
        // Оригинал делит вслепую; защита порта от вырожденной строки (VelFactor ≤ 0 не шипнуто), как у `TailEffect`: полёт 0 = «не летит», первый же тик кончает эффект.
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

    /// Полёт `dist/VelFactor` (ctor +132) — шов тестов; прилёт УРОНА — из той же колонки в `super::effects` (`sub_49F010` case 7: `dist/VelFactor + eps`).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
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
        // Гейт `elapsed < полёт` (тик): после прилёта пятно замирает и не обновляется.
        if elapsed < self.flight_time {
            self.head = [
                self.from[0] + self.velocity[0] * elapsed,
                self.from[1] + self.velocity[1] * elapsed,
                self.from[2] + self.velocity[2] * elapsed,
            ];
            // Кадр пятна = кейс `counter & 3`, счётчик растёт КАЖДЫЙ тик полёта (`sub_4E21D0`); стартовое «всё окно» слота 10 тем же тиком перетёрто.
            self.uv = SHINE_SPOT_WINDOWS[(self.frame & 3) as usize];
            self.frame += 1;
        }
    }

    /// ОДИН квад-спрайт в голове пули (`sub_4E2FB0` + `sub_4E1080`): билборд размера `Size`, белый цвет (материал несёт окраску), UV-окно последнего тика; пятно летит, пока летит пуля, с прилётом эффект снят слотом 4.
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

/// `LineDLightEffect` (id 25) — «динамический свет выстрела»: ОДНА движущаяся точка света. Разведка
/// (vtable `0x68B90C`, объект 0xB8; фабрика `sub_49F010` case 0x19):
///
/// * `sub_4CAFC0` case 25: `Radius R G B VelFactor` в карту {Radius, `R<<16|G<<8|B` (канал `> 0xFF
///   → 255`), VelFactor};
/// * ctor `sub_4EA3F0` (на `DLightEffect` `sub_4E9FC0`): полёт `dist/VelFactor`, скорость
///   `(to−from)/полёт`;
/// * слот 10 `sub_4EB390`: СОЗДАЁТ Mark-узел (new 0x50, `BaseMark` ctor `sub_414980`: позиция =
///   голова, размер `Radius`, материал — ЗАШИТАЯ строка `"dynlight"`, колонка слоя ИГНОРИРУЕТСЯ),
///   `mark+8` = цвет, регистрация в списке рендера (`sub_403F60` → vt+32 → `sub_410760`); слот 1
///   `sub_4EB0B0`: голова `from + скорость·elapsed`, затем +132 = 1; слот 2 `sub_4EB4F0`: Mark
///   ПЕРЕСТАВЛЯЕТСЯ в голову КАЖДЫМ кадром; слот 4 `sub_4E0B20`: `return +132`; dtor `sub_4EA840`
///   снимает Mark;
/// * материал `dynlight` ({ДАН} `shaders.sys/effects.shader:619`): `zbias -1`, `blendfunc one one`
///   (аддитив), `clampmap blackmark.tga`, `rgbgen vertex` (упакованный 0x00RRGGBB). Затухания нет.
///
/// {ВЫВ} Оригинал рисует пятно ПРОЕКЦИЕЙ на геометрию (семейство Mark/Splash/DMark, `zbias −1`;
/// внутренности не читались); порт — билборд `dynlight` в партикль-проходе:
/// положение/радиус/цвет/время верны, проекция приближена.
#[derive(Clone, Debug, PartialEq)]
pub struct LineDLightSystem {
    /// `Radius` (ctor +112) — размер Mark-пятна.
    pub(super) radius: f32,
    /// Упакованный парсером цвет `R<<16|G<<8|B` нормализованными долями; альфа не переносится (аддитивный материал её не читает).
    pub(super) color: [f32; 4],
    pub(super) from: [f32; 3],
    /// `(to − from) / полёт` (ctor +172..+180).
    pub(super) velocity: [f32; 3],
    /// `|to − from| / VelFactor` (ctor +96).
    pub(super) flight_time: f32,
    /// Старт-часы (слот 10, первым тиком); `None` — Mark ещё не создан.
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
        // Парсер case 25: каждый канал `if (v > 0xFF) v = 255` — только ВЕРХНИЙ кламп.
        let channel = |value: f32| {
            (if value > BYTE_CHANNEL_MAX {
                BYTE_CHANNEL_MAX
            } else {
                value
            }) / BYTE_CHANNEL_MAX
        };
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

    /// Полёт `dist/VelFactor` (ctor +96) — шов тестов; прилёт УРОНА — из той же колонки (`sub_49F010` case 0x19: `dist/VelFactor + eps`).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn flight_time(&self) -> f32 {
        self.flight_time
    }

    /// Цвет пятна нормализованными долями — шов тестов упаковки `R<<16|G<<8|B`.
    #[must_use]
    #[cfg(test)]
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

    /// ОДНО пятно света в голове пули: радиус `Radius`, цвет — упакованный парсером, материал — зашитый `dynlight` (кладёт `super::effects`, не колонка слоя).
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
            // Билборд радиуса умножался на камерный SPRITE_SCALE — пятно 2.2 давало 4.8-метровую кляксу в лицо камере. Оригинал ПРОЕЦИРУЕТ свет на геометрию (Mark-узел, zbias −1); ближайший эквивалент — горизонтальный диск (Disc), рендер его на камерный множитель не умножает, радиус — сырая колонка.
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

/// Поворот вектора вокруг ОСИ выстрела (формула Родрига); у оригинала — пара `sub_4B0950` (матрица поворота вокруг оси) + `sub_4B07C0` (умножение), тик и draw `RotateSpotEffect`.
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

/// `RotateSpotEffect` (id 11) — «вращающееся пятно» ОБЫЧНОГО выстрела (`trace_shot_*`,
/// `trace_cannon_*`). Разведка (vtable `0x68B554`, объект 0xD0; фабрики SHOT `sub_49F010` case 0xB
/// и GROUND `sub_49CE60` case 0xB с z+1.7):
///
/// * `sub_4CAFC0` case 11: `SizeFirst SizeLast SequenceNumber Radiuses_start&end VelFactor AngVel
///   SequenceSize Delta Disp` (радиусы — ПАРА одной ячейки; Disp — байт); ctor `sub_4DF240`: полёт
///   `|to−from|/VelFactor`, счёт квадов `SequenceNumber·SequenceSize`;
/// * слот 10 `sub_4E28A0`: `dir = normalize(to−from)`, `side = normalize(cross(dir,
///   X))·Radiuses_start`; множители кольца j: `Disp ? rand()·(1/32768) : 1.0`. Выстрел вдоль X даёт
///   нулевой cross: у оригинала NaN, порт — нулевой офсет (кольцо схлопывается);
/// * слот 1 `sub_4E1FD0`: точка i рождена в `i·Delta`; возраст вне `[0, полёт)` — «парковка» в
///   (8965, 8965, 8965) (`0x461C4200` ×3); активная: `from + скорость·возраст`, офсет `rotate(side,
///   dir, AngVel·возраст mod 2π)·radius(возраст)`, `radius(t) = lerp(Radiuses_start, Radiuses_end,
///   t/полёт)` ПОВЕРХ вшитого `Radiuses_start`; конец +204 при `elapsed − SequenceSize·Delta ≥
///   полёт`;
/// * слот 2 `sub_4E2DE0`: кольцо j: `позиция + rotate(офсет, dir, 2πj/N)·множитель[j]` (j=0 —
///   центр); сабмит `sub_4E0CD0` разворачивает квады билбордом: размер `lerp(SizeFirst, SizeLast,
///   i/SequenceSize)`, цвет — серый `255 − 200·серийный/всего`, `SPRITE_SCALE` как у всех
///   спрайтовых проходов; слот 4 `sub_4E0B00`: `return +204`.
#[derive(Clone, Debug, PartialEq)]
pub struct RotateSpotSystem {
    pub(super) size_first: f32,
    pub(super) size_last: f32,
    /// `SequenceNumber` — число спрайтов в кольце (N).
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
    /// `SequenceSize` — число точек вдоль линии (M).
    pub(super) spots: usize,
    /// `Delta` — интервал рождения точек.
    pub(super) delta: f32,
    /// Множители кольца j (слот 10): `Disp ? rand01 : 1.0`.
    pub(super) multipliers: Vec<f32>,
    /// `side = normalize(cross(dir, X))·Radiuses_start` (слот 10, +148).
    pub(super) side: [f32; 3],
    /// `dir = normalize(to − from)` (+160).
    pub(super) dir: [f32; 3],
    /// Старт-часы (слот 10, первым тиком); `None` — квадов ещё нет.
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
        // Оригинал делит вслепую; защита порта от вырожденной строки.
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
        // Слот 10: side = normalize(cross(dir, X))·r_start; вырождение (выстрел вдоль X) у оригинала даёт NaN, у порта — нулевой офсет.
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

    /// Полёт `dist/VelFactor` (ctor +172) — шов тестов; прилёт УРОНА — из той же колонки (`sub_49F010` case 0xB: `dist/VelFactor + eps`).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn flight_time(&self) -> f32 {
        self.flight_time
    }

    /// Слот 4 (`sub_4E0B00`, байт +204): взводится тиком при `elapsed − SequenceSize·Delta ≥ полёт`.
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

    /// N·M билбордов: вокруг каждой живой точки линии кольцо из N спрайтов (`sub_4E2DE0` + `sub_4E0CD0`); точка вне `[0, полёт)` паркуется за экраном и портом не рисуется.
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
            // Сабмит: размер и цвет — по номеру ТОЧКИ (обновляются на j, кратном N).
            let size = self.size_first
                - (self.size_first - self.size_last) * (i as f32 / self.spots.max(1) as f32);
            let gray = (BYTE_CHANNEL_MAX
                - ROTATE_SPOT_GRAY_DROP * (i as f32 * self.ring as f32)
                    / (self.spots.max(1) * self.ring) as f32)
                / BYTE_CHANNEL_MAX;
            let color = [gray, gray, gray, gray];
            for j in 0..self.ring {
                // Драу: кольцо j = rotate(офсет, dir, 2πj/N)·множитель[j]; j=0 — центр без множителя.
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
        // Квады строятся стартом (слот 10 заполняет весь буфер) и живут до снятия эффекта слотом 4; мёртвые точки лишь паркуются за экран.
        self.started_at.map_or(0, |_| self.ring * self.spots)
    }
}
