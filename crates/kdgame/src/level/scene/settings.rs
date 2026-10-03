//! Живые настройки сцены: часы, гамма, скорость анимации, флаги отладки.

use crate::level::scene::*;

impl GameScene {
    /// Текущие часы анимации уровня, секунды. См. [`Self::set_clock_seconds`].
    #[must_use]
    pub fn clock_seconds(&self) -> f32 {
        self.clock_seconds
    }

    /// Закрепляет часы анимации уровня на точном значении, перекрывая реально прошедшее время, на которое их двинул бы `tick`. Явный API, через который план требует детерминизма: капчура/тест, которому нужны два разных воспроизводимых состояния анимации, зовёт его до рендера, а не полагается на настенные часы или глобальный дефолт.
    pub fn set_clock_seconds(&mut self, seconds: f32) {
        self.clock_seconds = seconds;
    }

    /// Текущий `system.video.gamma`, уже зажатый. См. [`Self::set_gamma`].
    #[must_use]
    pub fn gamma(&self) -> f32 {
        self.gamma
    }

    /// Перекрывает загруженное `system.video.gamma` (зажато вызывающим или оставлено незажатым, чтобы проверить шейдерное `pow(x, 1/gamma)` с внедиапазонным показателем; сеттер зажим не повторяет, как «вызывающий управляет точно» у [`Self::set_clock_seconds`]). Нужен капчурам/тестам, которым нужно конкретное значение гаммы, а не то, что скажет `system.cfg`.
    pub fn set_gamma(&mut self, gamma: f32) {
        self.gamma = gamma;
    }

    /// Настройки, изменённые ИДУЩИМ уровнем, вступают в силу немедленно. Раньше уровень жил на [`Self::system_config`] — снимке реестра, снятом при загрузке: игрок снимал галку «показывать движение врага» во внутриигровом меню, `ok` обновлял реестр и писал файл, а маска у живого уровня оставалась старой до конца сеанса. То же было у гаммы: рампа в `present_blit.wgsl` работает, но экспонента бралась из снимка, и картинка при таскании ползунка не менялась.
    /// Оригинал применяет НЕМЕДЛЕННО — доказано дизассемблером: апдейтер `anispeed` (`sub_409D70`) пишет оба движковых глобала ДО регистрации ключа:
    ///
    /// ```text
    /// 0x409DAB  movss dword ptr [0x70c378], xmm0   ; движковый глобал 1
    /// 0x409DB3  movss dword ptr [0x6f1eac], xmm0   ; движковый глобал 2
    /// 0x409DBB  call 0x48ffc0                      ; и только теперь запись в реестр
    /// ```
    ///
    /// Гамма (`sub_4ACDA0`) устроена так же: строит рампу и грузит её в железо тем же вызовом. Ключи без движковой половины (маркеры, чекбоксы) в ней и не нуждаются — потребитель читает реестр по месту, изменение видно со следующего кадра.
    /// ⚠️ Применяется ТОЛЬКО то, что в реестре изменилось ([`LiveSettings`]), а не значение реестра каждый кадр: иначе тик затирал бы значения, которые захват и тесты пиннят через [`Self::set_gamma`] и [`Self::debug_set_hidden_movement`] (сломав сюиты, доказывающие поведение уровня), а оригинал тоже применяет по СОБЫТИЮ (слот `OptionsUpdater` зовётся на изменении виджета), не опрашивает реестр в кадре.
    /// ОТСТУПЛЕНИЕ: оригинал читает ключ по месту потребления (у каждого `Person` свой `ctor`), порт сверяет реестр раз за кадр в [`GpuScene::tick`]; наблюдаемо то же везде, кроме одного места — пересчёта скоростей ниже.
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

    /// ≙ пара записей `PoL::ScriptSceneAct` в `dword_70C378` / `dword_6F1EAC` (`0x634CFC`, `0x634D06` на входе; `0x635380`, `0x63538D` на выходе). Те же две строки, что [`Self::refresh_live_settings`] выполняет при движении ПОЛЗУНКА: у смены значения те же следствия, кто бы её ни сделал — поле питает рендерер, а скорости тел измерены при старом. Отдельно, а не внутри того метода, потому что сцена НЕ идёт через реестр настроек: оригинал пишет две движковые ячейки и не трогает ключ реестра — потому и значение игрока остаётся на месте, чтобы его восстановить.
    pub(in crate::level::scene) fn set_anispeed(&mut self, value: f32) {
        if value == self.anispeed {
            return;
        }
        self.rescale_walk_speeds(self.anispeed, value);
        self.anispeed = value;
    }

    /// Половина `anispeed` в [`Self::refresh_live_settings`]: скорости корневого движения тел ИЗМЕРЕНЫ при загрузке (`movement::walking_speed(clip, anispeed)`), и одно живое поле оставило бы ноги тела крутиться со скоростью, которой его перемещение не соответствует ([`Self::anispeed`] предупреждает об этом дефекте). Перемасштабирование, а не перемер, точно, не приближение: `walking_speed = displacement / (duration / anispeed)`, строго пропорциональна `anispeed`, поэтому `new = old * (new_anispeed / old_anispeed)` воспроизводит свежий замер с точностью до float, а перемер потребовал бы клипов, которых здесь уже нет.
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

    /// Отладочный флаг: что именно он обходит — [`crate::logic::squad::can_select`]. [`Self::load_debug`] зовёт сеттер один раз сразу после построения для `-possess-any`; `KeyP` (`Self::on_event`) — снова, вживую, переключить посреди сессии.
    #[must_use]
    pub fn possess_any(&self) -> bool {
        self.possess_any
    }

    /// Перекрывает [`Self::possess_any`] — см. его док.
    pub fn set_possess_any(&mut self, possess_any: bool) {
        self.possess_any = possess_any;
    }

    /// Собственный предпросмотр маршрута под курсором порта — почему это опция, а не поведение, см. [`Self::path_preview`]. `false` (значение конструктора) совпадает с оригиналом; единственный боевой вызывающий с `true` — [`Self::load_debug`] для `-path-preview`.
    #[must_use]
    pub fn path_preview(&self) -> bool {
        self.path_preview
    }

    /// Перекрывает [`Self::path_preview`] — тот же шов «строим обычным, переопределяем после», что у [`Self::set_possess_any`]. Сбрасывает кэш [`Self::grid_overlay`]: ответ для слоя 0 меняется в тот же миг.
    pub fn set_path_preview(&mut self, enabled: bool) {
        self.path_preview = enabled;
        self.grid_overlay = None;
        self.grid_overlay_dirty = true;
    }

    /// Перекрывает [`Self::selection_diagnostics`] (по умолчанию `true`): `false` глушит stderr-строку [`Self::select`] для капчуры/теста, выбирающих много тел в цикле.
    pub fn set_selection_diagnostics(&mut self, enabled: bool) {
        self.selection_diagnostics = enabled;
    }
}

/// Настройки, за ИЗМЕНЕНИЯМИ которых следит идущий уровень, ≙ пять значений, чьи потребители есть у порта ([`GameScene::refresh_live_settings`]). Это не «конфиг», а последнее значение каждого из пяти ключей, НАБЛЮДАВШЕЕСЯ в реестре. Собственные поля сцены — то, на чём работает уровень; они пишутся только когда наблюдаемое значение сдвинулось, и это не даёт затереть через кадр пиннутое тестом переопределение ([`GameScene::set_gamma`], [`GameScene::debug_set_hidden_movement`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::level::scene) struct LiveSettings {
    pub(in crate::level::scene) gamma: f32,
    pub(in crate::level::scene) checkboxes: u32,
    pub(in crate::level::scene) anispeed: f32,
    pub(in crate::level::scene) marks_path: bool,
    pub(in crate::level::scene) marks_wave_front: bool,
    /// `system.input.sensitivity` — немедленная запись, как гамма (`sub_4AD680`): таскание ползунка должно доходить до идущего уровня, а не до следующего запуска.
    pub(in crate::level::scene) sensitivity: f32,
}

impl LiveSettings {
    /// Что пять ключей говорят СЕЙЧАС: четыре из реестра настроек (≙ `dword_70D90C`) и гамма из движковой ячейки (≙ `dword_6F3640`): сеттер ползунка гаммы дёргает движок, реестр не пишет вовсе, см. [`crate::core::config::set_engine_gamma`].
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
