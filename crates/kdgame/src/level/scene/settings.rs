//! Живые настройки сцены: часы, гамма, скорость анимации, флаги отладки.

use crate::level::scene::*;

impl GameScene {
    /// Текущие часы анимации уровня, секунды. См. [`Self::set_clock_seconds`].
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn clock_seconds(&self) -> f32 {
        self.world.clock_seconds
    }

    /// Закрепляет часы анимации уровня на точном значении, перекрывая реально прошедшее время, на которое их двинул бы `tick`. Явный API, через который план требует детерминизма: капчура/тест, которому нужны два разных воспроизводимых состояния анимации, зовёт его до рендера, а не полагается на настенные часы или глобальный дефолт.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn set_clock_seconds(&mut self, seconds: f32) {
        self.world.clock_seconds = seconds;
    }

    /// Текущий `system.video.gamma`, уже зажатый. См. `Self::set_gamma`.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn gamma(&self) -> f32 {
        self.world.gamma
    }

    /// Настройки, изменённые ИДУЩИМ уровнем, вступают в силу немедленно (иначе уровень жил бы на
    /// снимке реестра [`LevelData::system_config`]: галка «показывать движение врага» и ползунок гаммы
    /// не действовали бы до конца сеанса). Оригинал применяет НЕМЕДЛЕННО — апдейтер `anispeed`
    /// (`sub_409D70`) пишет оба глобала ДО регистрации ключа:
    ///
    /// ```text
    /// 0x409DAB  movss dword ptr [0x70c378], xmm0   ; движковый глобал 1
    /// 0x409DB3  movss dword ptr [0x6f1eac], xmm0   ; движковый глобал 2
    /// 0x409DBB  call 0x48ffc0                      ; и только теперь запись в реестр
    /// ```
    ///
    /// Гамма (`sub_4ACDA0`) так же: рампа в железо тем же вызовом; ключи без движковой половины
    /// (маркеры, чекбоксы) читаются по месту. ⚠️ Применяется ТОЛЬКО изменившееся в реестре
    /// ([`LiveSettings`]), не значение каждый кадр: иначе тик затирал бы значения, которые захват и
    /// тесты пиннят через `Self::set_gamma` и [`Self::debug_set_hidden_movement`]; оригинал тоже
    /// по СОБЫТИЮ (слот `OptionsUpdater`). ОТСТУПЛЕНИЕ: оригинал читает ключ по месту потребления
    /// (в `ctor` каждого `Person`), порт сверяет реестр раз за кадр в [`GpuScene::tick`];
    /// наблюдаемо то же, кроме пересчёта скоростей ниже.
    pub(in crate::level::scene) fn refresh_live_settings(&mut self) {
        self.follow_registry_changes();
        let live = LiveSettings::observed();
        if live == self.debug.live_settings {
            return;
        }
        if live.gamma != self.debug.live_settings.gamma {
            self.world.gamma = live.gamma;
        }
        if live.checkboxes != self.debug.live_settings.checkboxes {
            self.turn.hidden_movement_checkboxes = live.checkboxes;
        }
        if live.marks_path != self.debug.live_settings.marks_path {
            self.overlay.marks_path = live.marks_path;
        }
        if live.marks_wave_front != self.debug.live_settings.marks_wave_front {
            self.overlay.marks_wave_front = live.marks_wave_front;
        }
        if live.anispeed != self.debug.live_settings.anispeed {
            self.rescale_walk_speeds(self.world.anispeed, live.anispeed);
            self.world.anispeed = live.anispeed;
        }
        if live.sensitivity != self.debug.live_settings.sensitivity {
            self.input.mouse_sensitivity = live.sensitivity;
        }
        // ≙ применитель `sub_409DD0`: `0x409E0B movss [0x6f1008], xmm0` и `0x409E13 movss [0x6f1004], xmm0` ДО `call 0x48ffc0` — ползунок «скорость камеры» действует на идущем уровне сразу после `ok`.
        if live.camera_speed != self.debug.live_settings.camera_speed {
            self.rig.camera.set_camera_speed(live.camera_speed);
        }
        // {ОТСТ решение владельца} «Музыкальные темы» действуют сразу, как громкости и гамма: выключение гасит тему, включение запускает тему текущей ступени.
        if live.themes_off != self.debug.live_settings.themes_off {
            self.apply_themes_switch(live.themes_off);
        }
        self.debug.live_settings = live;
    }

    /// Правки реестра (`ok`/`cancel` внутриигрового меню) переносятся в настройки уровня
    /// (`LevelData::system_config`): с ними строится следующая карта — переход по выходу, `level(X)`,
    /// F9 и «загрузить». Без этого уровень жил на снимке момента загрузки: галка скрытого движения,
    /// снятая в меню, возвращалась на следующей карте, хотя меню (перечитывает реестр, `sub_47FDB0`)
    /// показывало её снятой. Оригинал читает реестр по месту (`sub_50DC20` → `sub_522910` →
    /// `sub_48F550` в начале каждого хода ИИ), снимка у него нет. Переносятся только ИЗМЕНИВШИЕСЯ
    /// ключи: снимок, закреплённый тестом или съёмкой, реестр разработчика не затирает.
    fn follow_registry_changes(&mut self) {
        let registry = crate::core::config::registry()
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if *registry == self.debug.registry_seen {
            return;
        }
        self.level
            .system_config
            .adopt_changes(&self.debug.registry_seen, &registry);
        self.debug.registry_seen = registry.clone();
    }

    /// ≙ пара записей `PoL::ScriptSceneAct` в `dword_70C378` / `dword_6F1EAC` (`0x634CFC`, `0x634D06` на входе; `0x635380`, `0x63538D` на выходе). Те же две строки, что [`Self::refresh_live_settings`] выполняет при движении ПОЛЗУНКА: у смены значения те же следствия, кто бы её ни сделал — поле питает рендерер, а скорости тел измерены при старом. Отдельно, а не внутри того метода, потому что сцена НЕ идёт через реестр настроек: оригинал пишет две движковые ячейки и не трогает ключ реестра — потому и значение игрока остаётся на месте, чтобы его восстановить.
    pub(in crate::level::scene) fn set_anispeed(&mut self, value: f32) {
        if value == self.world.anispeed {
            return;
        }
        self.rescale_walk_speeds(self.world.anispeed, value);
        self.world.anispeed = value;
    }

    /// Половина `anispeed` в [`Self::refresh_live_settings`]: скорости корневого движения тел ИЗМЕРЕНЫ при загрузке (`movement::walking_speed(clip, anispeed)`), и одно живое поле оставило бы ноги тела крутиться со скоростью, которой его перемещение не соответствует ([`World::anispeed`] предупреждает об этом дефекте). Перемасштабирование, а не перемер, точно, не приближение: `walking_speed = displacement / (duration / anispeed)`, строго пропорциональна `anispeed`, поэтому `new = old * (new_anispeed / old_anispeed)` воспроизводит свежий замер с точностью до float, а перемер потребовал бы клипов, которых здесь уже нет.
    /// Тела, УЖЕ идущие, оставляются нарочно — это поведение самого оригинала, а не упрощение: мувер фиксирует `endTime = startTime + clipLength/anispeed` в момент НАЧАЛА ходьбы (`0x456734 divss`, док модуля `logic/movement.rs`), читая глобал один раз; идущая ходьба держит тайминг, с которым началась, в обеих сборках, новое число получают только начатые после смены.
    /// Обычный ОБХОД, как всё остальное: раньше стоял перебор всего массива хранилища мимо [`Self::bodies`] (обход выдавал только тела на карте, а снятое `disappear` тело лежало в слоте помеченным и вернулось бы на карту рассинхронизированным). Таких тел больше нет — исчезновение снимает запись вместе с телом (`sub_5C6960` → `sub_51F590`) — и второго способа дойти до тела в сцене не осталось.
    pub(in crate::level::scene) fn rescale_walk_speeds(&mut self, old: f32, new: f32) {
        // Положительным тестом, чтобы NaN с любой стороны падал на ранний возврат, а не масштабировал каждое тело на NaN.
        let usable = old > 0.0 && new > 0.0;
        if !usable {
            return;
        }
        let ratio = new / old;
        // Номера снимаются заранее: обход держит реестр взаймы, а правка тела просит его на запись; множество номеров не меняется — здесь никто не создаётся и не гибнет.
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

    /// Отладочный флаг: что именно он обходит — [`crate::logic::squad::can_select`]. [`Self::load_debug`] зовёт сеттер один раз сразу после построения для `-possess-any`; `Ctrl+P` (`Self::on_event`) — снова, вживую, переключить посреди сессии.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn possess_any(&self) -> bool {
        self.debug.possess_any
    }

    /// Перекрывает `DebugFlags::possess_any` — см. его док.
    pub fn set_possess_any(&mut self, possess_any: bool) {
        self.debug.possess_any = possess_any;
    }

    /// Собственный предпросмотр маршрута под курсором порта — почему это опция, а не поведение, см. `GridOverlay::path_preview`. `false` (значение конструктора) совпадает с оригиналом; единственный боевой вызывающий с `true` — [`Self::load_debug`] для `-path-preview`.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn path_preview(&self) -> bool {
        self.overlay.path_preview
    }

    /// Перекрывает `GridOverlay::path_preview` — тот же шов «строим обычным, переопределяем после», что у [`Self::set_possess_any`]. Сбрасывает кэш `GridOverlay::cache`: ответ для слоя 0 меняется в тот же миг.
    pub fn set_path_preview(&mut self, enabled: bool) {
        self.overlay.path_preview = enabled;
        self.overlay.cache = None;
        self.overlay.dirty = true;
    }
}

/// Настройки, за ИЗМЕНЕНИЯМИ которых следит идущий уровень, ≙ значения, чьи живые потребители есть у порта ([`GameScene::refresh_live_settings`]). Это не «конфиг», а последнее значение каждого ключа, НАБЛЮДАВШЕЕСЯ в реестре. Собственные поля сцены — то, на чём работает уровень; они пишутся только когда наблюдаемое значение сдвинулось, и это не даёт затереть через кадр пиннутое тестом переопределение (`GameScene::set_gamma`, [`GameScene::debug_set_hidden_movement`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::level::scene) struct LiveSettings {
    pub(in crate::level::scene) gamma: f32,
    pub(in crate::level::scene) checkboxes: u32,
    pub(in crate::level::scene) anispeed: f32,
    pub(in crate::level::scene) marks_path: bool,
    pub(in crate::level::scene) marks_wave_front: bool,
    /// `system.input.sensitivity` — немедленная запись, как гамма (`sub_4AD680`): таскание ползунка должно доходить до идущего уровня, а не до следующего запуска.
    pub(in crate::level::scene) sensitivity: f32,
    /// `game.camera_speed` — применитель `sub_409DD0` пишет движковые ячейки сразу.
    pub(in crate::level::scene) camera_speed: f32,
    /// `system.sound.themes == 0` — музыка карты выключена (`ThemesManager+8`).
    pub(in crate::level::scene) themes_off: bool,
}

impl LiveSettings {
    /// Что ключи говорят СЕЙЧАС: все, кроме гаммы, — из реестра настроек (≙ `dword_70D90C`) и гамма из движковой ячейки (≙ `dword_6F3640`): сеттер ползунка гаммы дёргает движок, реестр не пишет вовсе, см. [`crate::core::config::set_engine_gamma`].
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
            camera_speed: config.float("game.camera_speed"),
            themes_off: config.int("system.sound.themes") == 0,
        }
    }
}
