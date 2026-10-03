//! Живые настройки сцены: часы, гамма, скорость анимации, флаги отладки.

use crate::level::scene::*;

impl GameScene {
    /// The current level animation clock, in seconds. See [`Self::set_clock_seconds`].
    #[must_use]
    pub fn clock_seconds(&self) -> f32 {
        self.clock_seconds
    }

    /// Pins the level animation clock to an exact value, overriding whatever real elapsed
    /// time `tick` would otherwise have advanced it by. This is the explicit API the plan requires
    /// determinism through: a capture/test that needs two different, reproducible animation states
    /// calls this before rendering, rather than relying on real wall-clock time or a global default.
    pub fn set_clock_seconds(&mut self, seconds: f32) {
        self.clock_seconds = seconds;
    }

    /// The current `system.video.gamma`, already clamped. See [`Self::set_gamma`].
    #[must_use]
    pub fn gamma(&self) -> f32 {
        self.gamma
    }

    /// Overrides the loaded `system.video.gamma` value (already clamped by the caller, or left
    /// unclamped to exercise the shader's own `pow(x, 1/gamma)` at an out-of-range exponent --
    /// this setter does not re-clamp, matching [`Self::set_clock_seconds`]'s "caller controls it
    /// exactly" contract). Used by capture/tests that need a specific gamma sweep value rather
    /// than whatever `system.cfg` happens to say.
    pub fn set_gamma(&mut self, gamma: f32) {
        self.gamma = gamma;
    }

    /// Приоритет 1: настройки, изменённые ИДУЩИМ уровнем, вступают в силу немедленно.
    ///
    /// До этого метода уровень жил на [`Self::system_config`] — снимке реестра, снятом в момент
    /// загрузки. Игрок снимал галку «показывать движение врага» во внутриигровом меню, `ok`
    /// обновлял реестр и писал файл, а маска у живого уровня оставалась старой до конца сеанса
    /// (`oracle/KNOWN_DIVERGENCES.md`, секция `B2b/B3`). Ровно то же было у гаммы: рампа в
    /// `present_blit.wgsl` есть и работает, но экспонента бралась из снимка, поэтому картинка при
    /// таскании ползунка не менялась.
    ///
    /// **Оригинал применяет НЕМЕДЛЕННО, и это доказано дизассемблером, а не выведено.** Апдейтер
    /// `anispeed` (`sub_409D70`) пишет оба движковых глобала ДО того, как зарегистрирует ключ:
    /// ```text
    /// 0x409DAB  movss dword ptr [0x70c378], xmm0   ; движковый глобал 1
    /// 0x409DB3  movss dword ptr [0x6f1eac], xmm0   ; движковый глобал 2
    /// 0x409DBB  call 0x48ffc0                      ; и только теперь запись в реестр
    /// ```
    /// Гамма (`sub_4ACDA0`) устроена так же: строит рампу и грузит её в железо тем же вызовом.
    /// Ключи же без движковой половины (маркеры, чекбоксы) в оригинале и не нуждаются в ней —
    /// их потребитель читает реестр по месту, так что изменение видно со следующего кадра.
    ///
    /// ⚠️ **Применяется ТОЛЬКО то, что в реестре изменилось** ([`LiveSettings`]), а не значение
    /// реестра каждый кадр. Две причины, и обе обязательные:
    /// * иначе тик затирал бы значения, которые захват и тесты пиннят через [`Self::set_gamma`] и
    ///   [`Self::debug_set_hidden_movement`] — то есть сломал бы ровно те сюиты, которые доказывают
    ///   поведение уровня;
    /// * оригинал тоже применяет по СОБЫТИЮ (слот `OptionsUpdater` зовётся на изменении виджета),
    ///   а не опрашивает реестр в кадре.
    ///
    /// ⚠️ Расхождение, записанное честно: оригинал читает ключ по месту потребления (у каждого
    /// `Person` свой `ctor`), порт сверяет реестр раз за кадр в [`GpuScene::tick`]. Наблюдаемо это
    /// одно и то же везде, кроме одного места — см. пересчёт скоростей ниже.
    pub(in crate::level::scene) fn refresh_live_settings(&mut self) {
        let live = LiveSettings::observed();
        if live == self.live_settings {
            return;
        }
        if live.gamma != self.live_settings.gamma {
            self.gamma = live.gamma;
        }
        if live.checkboxes != self.live_settings.checkboxes {
            self.hidden_movement_checkboxes = live.checkboxes;
        }
        if live.marks_path != self.live_settings.marks_path {
            self.marks_path = live.marks_path;
        }
        if live.marks_wave_front != self.live_settings.marks_wave_front {
            self.marks_wave_front = live.marks_wave_front;
        }
        if live.anispeed != self.live_settings.anispeed {
            self.rescale_walk_speeds(self.anispeed, live.anispeed);
            self.anispeed = live.anispeed;
        }
        if live.sensitivity != self.live_settings.sensitivity {
            self.mouse_sensitivity = live.sensitivity;
        }
        self.live_settings = live;
    }

    /// D3 ≙ the pair of writes `PoL::ScriptSceneAct` makes to `dword_70C378` / `dword_6F1EAC`
    /// (`0x634CFC`, `0x634D06` on the way in; `0x635380`, `0x63538D` on the way out).
    ///
    /// The same two lines [`Self::refresh_live_settings`] runs when the SLIDER moves, because a
    /// change of the value has the same consequences whoever made it: the field feeds the renderer
    /// and the per-body speeds were measured against the old one. Kept separate rather than folded
    /// into that method because the scene does NOT go through the settings registry — the original
    /// writes the two engine cells and leaves the registry key alone, which is exactly why the
    /// player's own value is still there to restore.
    pub(in crate::level::scene) fn set_anispeed(&mut self, value: f32) {
        if value == self.anispeed {
            return;
        }
        self.rescale_walk_speeds(self.anispeed, value);
        self.anispeed = value;
    }

    /// The `anispeed` half of [`Self::refresh_live_settings`]: the per-body root-motion speeds are
    /// MEASURED at load (`movement::walking_speed(clip, anispeed)`), so the field alone going live
    /// would leave a body's legs cycling at a speed its travel does not match — the very defect
    /// [`Self::anispeed`]'s own doc warns about.
    ///
    /// Rescaling rather than re-measuring is exact, not an approximation:
    /// `walking_speed = displacement / (duration / anispeed)`, i.e. strictly proportional to
    /// `anispeed`, so `new = old * (new_anispeed / old_anispeed)` reproduces a fresh measurement up
    /// to float rounding — and re-measuring would need the clips, which are no longer on hand here.
    ///
    /// Bodies ALREADY walking are deliberately left alone, and that is the original's own
    /// behaviour rather than a shortcut: the mover fixes `endTime = startTime + clipLength/anispeed`
    /// when a walk BEGINS (`0x456734 divss`, `logic/movement.rs`'s module doc), reading the global
    /// once. A walk in flight keeps the timing it started with in both builds; only walks that start
    /// after the change get the new number.
    ///
    /// **`R4a2`: обычный ОБХОД, как и всё остальное.** До этой задачи здесь стоял перебор всего
    /// массива хранилища мимо [`Self::bodies`], и оговорка объясняла, зачем: обход выдавал только
    /// тела, которые на карте есть, а снятое `disappear` тело лежало в своём слоте помеченным и
    /// вернулось бы на карту рассинхронизированным. Таких тел больше не бывает — исчезновение
    /// снимает запись вместе с телом (`sub_5C6960` → `sub_51F590`), — и второго способа дойти до
    /// тела в сцене не осталось вовсе.
    pub(in crate::level::scene) fn rescale_walk_speeds(&mut self, old: f32, new: f32) {
        // Written as a positive test so a NaN on either side falls through to the early return
        // rather than scaling every body by a NaN.
        let usable = old > 0.0 && new > 0.0;
        if !usable {
            return;
        }
        let ratio = new / old;
        // Номера снимаются заранее: обход держит реестр взаймы, а правка тела просит его на
        // запись. Множество номеров при этом не меняется — здесь никто не создаётся и не гибнет.
        let numbers: Vec<usize> = self.body_numbers().collect();
        for number in numbers {
            let Some(placement) = self.try_body_mut(number) else {
                continue;
            };
            for speed in [
                &mut placement.walk_speed,
                &mut placement.run_speed,
                &mut placement.crouch_walk_speed,
                &mut placement.crouch_run_speed,
            ]
            .into_iter()
            .flatten()
            {
                *speed *= ratio;
            }
        }
    }

    /// The M5.4 debug flag — see [`crate::logic::squad::can_select`]'s own doc for exactly what
    /// setting this bypasses. [`Self::load_debug`] calls this once, right after construction, for
    /// `-possess-any`; `KeyP` (`Self::on_event`) calls it again, live, to flip it mid-session.
    #[must_use]
    pub fn possess_any(&self) -> bool {
        self.possess_any
    }

    /// Overrides [`Self::possess_any`] — see that method's own doc.
    pub fn set_possess_any(&mut self, possess_any: bool) {
        self.possess_any = possess_any;
    }

    /// The port's own hover route preview — see [`Self::path_preview`] for why it is an option and
    /// not the behaviour. `false` (the constructor's value) is what matches the original; the only
    /// production caller that ever passes `true` is [`Self::load_debug`], for `-path-preview`.
    #[must_use]
    pub fn path_preview(&self) -> bool {
        self.path_preview
    }

    /// Overrides [`Self::path_preview`] — same "construct plain, override after" seam
    /// [`Self::set_possess_any`] established. Drops [`Self::grid_overlay`]'s cache, because the
    /// answer for layer 0 changes the instant this does.
    pub fn set_path_preview(&mut self, enabled: bool) {
        self.path_preview = enabled;
        self.grid_overlay = None;
        self.grid_overlay_dirty = true;
    }

    /// Overrides [`Self::selection_diagnostics`] (`true` by default) -- `false` silences
    /// [`Self::select`]'s stderr line, for a capture/test that selects many bodies in a loop and
    /// does not want one line per selection (`Self::selection_diagnostics`'s own doc).
    pub fn set_selection_diagnostics(&mut self, enabled: bool) {
        self.selection_diagnostics = enabled;
    }
}

/// The settings a running level watches for CHANGES, ≙ the five values whose consumers exist in
/// this port (`GameScene::refresh_live_settings`).
///
/// This is not "the config" — it is the last value each of these five keys was OBSERVED to hold in
/// the registry. The scene's own fields are what the level runs on, and they are written only when
/// the observed value moves, which is what keeps a test's pinned override
/// ([`GameScene::set_gamma`], [`GameScene::debug_set_hidden_movement`]) from being clobbered a
/// frame later.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::level::scene) struct LiveSettings {
    pub(in crate::level::scene) gamma: f32,
    pub(in crate::level::scene) checkboxes: u32,
    pub(in crate::level::scene) anispeed: f32,
    pub(in crate::level::scene) marks_path: bool,
    pub(in crate::level::scene) marks_wave_front: bool,
    /// ⚡ `system.input.sensitivity` — an immediate record like gamma (`sub_4AD680`), so a drag of
    /// its slider must reach the running level, not the next launch.
    pub(in crate::level::scene) sensitivity: f32,
}

impl LiveSettings {
    /// What the five keys say RIGHT NOW: four off the settings registry (≙ `dword_70D90C`) and
    /// gamma off the engine cell (≙ `dword_6F3640`), because gamma's slider setter pokes the engine
    /// without writing the registry at all — see [`crate::core::config::set_engine_gamma`].
    pub(in crate::level::scene) fn observed() -> Self {
        let config = crate::core::config::registry()
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        Self {
            gamma: crate::core::config::engine_gamma(),
            checkboxes: hidden_movement::checkboxes(|key| config.flag(key)),
            anispeed: config.float("game.anispeed"),
            marks_path: config.flag("game.mark_path"),
            marks_wave_front: config.flag("game.mark_wave_front"),
            sensitivity: config.float("system.input.sensitivity"),
        }
    }
}
