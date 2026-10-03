//! Реализация `GpuScene` для `GameScene` (тик, события, отрисовка) и диагностическая сцена.

use crate::level::scene::*;

impl GpuScene for GameScene {
    fn tick(&mut self, dt: Duration, ctx: &mut SceneCtx) -> SceneCmd {
        // Номер тика растёт на КАЖДЫЙ кадр логики, до ранних выходов: ось времени для событий и снимков.
        self.trace_tick += 1;
        if let Some(error) = self.gpu_error.take() {
            self.captured = false;
            return SceneCmd::Switch(Self::diagnostic_node(
                self.assets.clone(),
                format!("level {:?} GPU error: {error}", self.level_name),
                self.system_config.clone(),
            ));
        }
        // ≙ ветка вложенного цикла `sub_46BCE0`: пока сюжетный ролик на экране, кадровая функция уровня не выполняется вовсе
        // (цикл оригинала живёт внутри start-вызова акта). Тикается только плёнка; доиграла — оверлей снимается, тема возвращается,
        // этот же кадр идёт обычной веткой. Выше ветки конца игры: `movie(add_final)` поднимается ДО `wingame`, встать должен весь уровень.
        if let Some(film) = self.movie.as_mut() {
            film.tick(dt, ctx);
            if film.is_done() {
                self.movie = None;
                self.resume_level_theme();
            } else {
                self.update_listener();
                self.sound.reap();
                return SceneCmd::Redraw;
            }
        }
        // Настройки, изменённые внутриигровым меню, доезжают до этого уровня.
        // ⛔ Выше паузы (`self.options.is_some()`): ползунок гаммы обязан светлить картинку во время таскания (`sub_4ACDA0` грузит рампу в железо на каждом изменении виджета).
        self.refresh_live_settings();
        // ≙ ветка ФЛАГА конца игры в `sub_46B900` (`[ДИЗ 0x46bb16: cmp dword
        // [eax+0x44], 0 … 0x46bb1c: call 0x5c37f0; 0x46bb21: test al,al; jne 0x46bb2c]`): флаг поднят — `sub_402CF0` не зовётся вовсе, при любом состоянии окна.
        // Нет ввода, камеры, логики хода и часов; остаются рендер, очистка звука и тик очереди актов (`[ДИЗ 0x46bb2c: call 0x5c2060; 0x46bb33: je; 0x46bb35: call 0x5c2750]`).
        // Отсюда поведение `cancel` режима 2: флаг читается заново каждый кадр независимо от окна. Выше паузы меню и камеры: у оригинала мертво всё из `sub_402CF0`.
        if self.game_ended.is_some() {
            self.pump_campaign(dt.as_secs_f32());
            self.update_listener();
            self.sound.reap();
            // Победный снос — здесь: ветка флага не доходит до хвоста тика, а `wingame` зовёт `end_game` из `pump_campaign` этой ветки.
            if let Some(command) = self.serve_pending_shell_menu() {
                return command;
            }
            return SceneCmd::Redraw;
        }
        let pose_before = self.camera.pose();
        self.drive_camera_input(dt.as_secs_f32());
        // Полёт выдвижения ленты (`sub_467620`, 144.96 px/s) и hover-скролл левых стрелок (код `4` в `sub_465BD0`); сразу за вводом камеры.
        self.message_drawer_tick(dt.as_secs_f32());
        self.message_arrow_tick(dt.as_secs_f32());
        // Один кадр полёта фокуса — 0.2 с `Cameraman::MoveTo`. После `Camera::update`: нажатая `WASDQE` уже отменила полёт, а отменённый не должен получить кадр.
        self.camera.advance_flight(dt.as_secs_f32());
        // Начальный ход камеры, один раз, на первом кадре с отрядом (гипотеза — см. `Self::squad_introduced`).
        if !self.squad_introduced {
            if let Some(position) = self.focus_subject_position() {
                self.center_camera_on_body(position);
                self.squad_introduced = true;
            }
        }
        // A4/A5: повернуть орбиту на то, на что смотрит вид, и держать вид внутри карты.
        self.settle_camera();
        if self.camera.pose() != pose_before {
            // Камера под неподвижным курсором тоже инвалидирует `Self::cursor_pick` (см. `Self::cursor_pick_dirty`).
            self.cursor_pick_dirty = true;
        }
        // Реальное время двигает часы уровня каждый тик (оригинал: `dword_70D960 += elapsed`); `set_clock_seconds` переопределяет для тестов.
        // ≙ `FormMgr::pump` (`sub_54F6E0`): пока форма PENDING (меню — одна из них), ветка тика игровой формы (`cur->vt[2](out)`, `sub_569F30`) не берётся,
        // наверх уходит `0` — «ход не окончен». Всё ниже — работа этого вызова: часы, эффекты, три активности, камера наблюдения, кольцо ходов. Это и есть пауза.
        // ОТСТУПЛЕНИЕ 1: камера идёт выше паузы (у оригинала она внутри `sub_569F30` и замерзает); мир под рамкой 471×420 остаётся живым — игрок видит именно это (`OptionsScreen` кадр не чистит).
        // ОТСТУПЛЕНИЕ 2: `update_listener`/`sound.reap` тоже идут: при открытии меню `sub_522510`/`sub_522520`/`sub_522560` не зовутся, звук не глушится.
        if self.options.is_some() {
            self.update_listener();
            self.sound.reap();
            return SceneCmd::Redraw;
        }
        self.clock_seconds += dt.as_secs_f32();
        // Лифты везут пассажиров сразу за часами, на той же оси, что фаза платформы (`doors::Door::phase_at`).
        self.carry_lift_riders();
        // ≙ `EffectManager::tick` (`0x4A2490`), зовётся кадровым `sub_403810` (соседняя строка `sub_4A8440("level.tick")`): слот 1 каждому живому эффекту, затем удаление закончивших (слот 4).
        // Те же часы, что у анимации, halo и статичных партиклей: съёмка с закреплёнными часами получает те же эффекты.
        // ≙ `sub_4210E0` (`0x4210E0`), `PoLGameLevel` слот 3: случайные источники звука карты. Место с кадрового обновления `[ПСК 0x403810]`:
        // `sub_403F60()` даёт мир, слот 32 — уровень, `уровень->vt[12]` (слот 3) зовётся с `dword_70D960`, и лишь ниже `sub_4A2490`. Порядок сохранён.
        self.sounds.tick(self.clock_seconds, &mut self.sound);
        self.effects.tick(self.clock_seconds);
        // Полёт осколков стекла и обломков — [ДИЗ] тики `sub_4D1570`/`sub_4EF230` (у оригинала их зовёт тот же `EffectManager::tick`; у порта геометрия в слепке уровня).
        self.advance_destruction(dt.as_secs_f32());
        // Единственный идущий ходок — на том же `dt`, что камера.
        self.advance_active_movement(dt.as_secs_f32());
        // И единственное тело, поворачивающее на месте — `RotateActivity`.
        self.advance_active_rotation(dt.as_secs_f32());
        // И единственное СТРЕЛЯЮЩЕЕ тело — `ShootActivity`: у оригинала все три активности в слоте узла `+0x10`, `sub_5B8750` тикает любую раз за кадр.
        self.advance_active_shot(dt.as_secs_f32());
        // И каждая ЛЕТЯЩАЯ граната — `sub_5BC8F0`, слот 1 `ThrowActivity`: объект сам отвечает, играет ли ещё.
        self.advance_active_throw(dt.as_secs_f32());
        // Список значков замеченных врагов: пополнение (враг вошёл в поле зрения сам) и вычитание (смерть, потеря враждебности). После тика активностей: замеченный — виден уже в ЭТОМ кадре.
        self.observe_squad_sight();
        // ≙ `AIUtilsDetail::EntityTake::Update` (`sub_52AA30`), слот 1 `Cameraman` каждый кадр: пока идёт наблюдаемая активность, раз в 0.2 с заново `LookAt(body + z 1.0, 0.2)`.
        // После тика активностей — целится туда, где тело оказалось в ЭТОМ кадре (`Self::advance_camera_take`).
        self.advance_camera_take();
        // Кадр драйвера ходов `sub_557150`: слот 3 vtable `UsualLogicFrame` (`sub_510280`), раз за кадр, не по клавише.
        // ≙ `sub_510260` — ВЫБОР, не сумма: `[ДИЗ 0x510260..0x510275] call 0x5c2060; test al,al; jne 0x5c2750` — непустая очередь актов тикает СКРИПТ (`sub_5C2750`),
        // иначе кадр логики хода (`dword_70F5B0->vt[3]` = `sub_510280`, драйвер кольца). Пока кампания играет катсцену (в том числе смерть героя и реплики), кольцо не тикает;
        // `pump_campaign` ниже идёт каждый кадр — это и есть ветка скрипта. Sentinel-кадр загрузки (`Self::load`) зовёт `pump_turn_ring` напрямую, минуя гейт (шов загрузки порта).
        let campaign_busy =
            crate::logic::pol::runtime::peek(|campaign| !campaign.queue().is_empty())
                .unwrap_or(false);
        if !campaign_busy {
            self.pump_turn_ring();
            // ≙ хвост `sub_510280`: плеер музыки тикает в том же вызове, что драйвер кольца (`sub_557150`), и не тикает, пока играет катсцена (гейт `sub_510260` выше).
            // Запрос играет через `muffle`; без устройства решение видно в [`Self::debug_theme`].
            if let Some(cue) = self.music.tick(
                self.clock_seconds,
                self.combat_mode,
                self.effective_seen_danger(),
            ) {
                self.play_theme_cue(&cue);
            }
        }
        // Кадр планировщика актов кампании (`sub_5C27D0`). Ниже драйвера ходов: `strigger`, разбуженный `on_start_turn` этого кадра, должен успеть встать в очередь, иначе реакция на ход опоздает на кадр.
        // Внутри паузы, как вся логика уровня: часы оригинала (`dword_70D960`) стоят, пока поднят `byte_70D970`.
        self.pump_campaign(dt.as_secs_f32());
        // ≙ `sub_4885F0`, слот 5 стратегии `console`: набор текста и мигание курсора — ход ВРЕМЕНИ, поэтому в тике, а не в отрисовке ([`crate::logic::say::SayWindow::advance_typing`]).
        let now = self.clock_seconds;
        if let Some(window) = self.say_window.as_mut() {
            window.advance_typing(now);
        }
        // За болтовнёй (окном без акта-хозяина) прибирает кадр, строго ПОСЛЕ `pump_campaign`: за репликой акта приходит сам акт.
        self.settle_unowned_line();
        // Кадр звука: слушатель следует за камерой, парковые эмиттеры одноразовых звуков освобождаются, когда голоса доиграли.
        self.update_listener();
        self.sound.reap();
        // ≙ насос `sub_44A6A0`: очередь реплик отряда — единственная, где следующая ждёт предыдущую.
        self.sound.pump_voice_queue();
        // ≙ тикер пула болтовни `sub_44A570`: ПЕРИОДИЧЕСКИЙ (дедлайн `*(this+17)`), не последовательный. Пока живой наполнятор не снят (UNRESOLVED-3), без пула — тихий no-op (`SoundBridge::set_cycled_chatter`).
        self.sound.pump_cycled_chatter(now);
        // ≙ `sub_583630`: ствол нужного калибра оказался в активной руке — тело говорит об этом один раз.
        self.check_weapon_voices();
        // Отложенная смена сцены на форму меню ([`Self::pending_shell_menu`]): `wingame` просит `off_6F28AC` = `CreditsMenu` ([`Self::end_game`]), но из тика очереди сцену не заменить (контракт §6).
        if let Some(command) = self.serve_pending_shell_menu() {
            return command;
        }
        // `level(X)` во время очереди актов на ЭТОЙ сцене паркуется (`Self::pending_level_change`) и исполняется в самом конце кадра, где сцене можно заменить себя. `take()` — чтобы не грузить сломанное назначение каждый кадр.
        if let Some(destination) = self.pending_level_change.take() {
            return self.go_to_named_level(&destination, ctx.present.as_deref_mut());
        }
        // Победный снос уровня: `wingame` просит `off_6F28AC` = `CreditsMenu` ([`Self::end_game`]), из тика очереди сцену не сменить — исполняем здесь.
        if let Some(command) = self.serve_pending_shell_menu() {
            return command;
        }
        SceneCmd::Redraw
    }

    /// Событие ввода сцены; клавиатура оригинала восстановлена дизассемблированием `GameFormDetail::UsualInputManager::update` (`sub_56A420`) по всем 56 байтам состояния клавиш.
    /// Таблица ниже — эталон для ветвей; чего в ней нет — добавка порта и помечена как такая.
    ///
    /// | DIK | key | the ORIGINAL |
    /// |---|---|---|
    /// | `0x30` | `B` | hands ⇄ quick access (`sub_56B780`) — **not the inventory** |
    /// | `0x17` | `I` | the inventory (`sub_56B270` → `sub_550850`) |
    /// | `0x11` | `W` | `Switch2Stand` |
    /// | `0x12` | `E` | reload |
    /// | `0x13` | `R` | run |
    /// | `0x1F` | `S` | crouch ⇄ stand |
    /// | `0x2E` | `C` | `sub_56AE20` (meaning NOT worked out) |
    /// | `0x24` | `J` | the journal |
    /// | `0x31` | `N` | the next soldier |
    /// | `0x32` | `M` | the game menu |
    /// | `0x01` | `Esc` | a cascade of cancels, ending in that same menu |
    /// | `0x02`–`0x0B` | `1`…`0` | select a soldier; Ctrl+digit → `sub_56B830`, Alt+digit → `sub_56B990` |
    /// | `0x14` | `T` | `sub_56AE20`, but ONLY under `alternate-sit-key == 1` |
    /// | `0x1A`/`0x1B` | `[` / `]` | previous / next quick-access item (`sub_56EFF0(e, 1/0)`) |
    /// | `0x1C`/`0x9C` | Enter / Numpad Enter | end the turn |
    /// | `0x33`/`0x34`/`0x35` | `,` `.` `/` | autoshot / snapshot / aimed |
    /// | `0x39` | Space | the camera to the selected body |
    /// | `0x3F`/`0x43` | F5 / F9 | quick save / quick load |
    /// | `0x4A`/`0x4E` | Numpad − / + | the MESSAGE PANE one page down / up (`sub_4647A0`/`sub_464BA0`) |
    /// | `0xC7` | Home | the roofs |
    /// | `0x0F`/`0x26` | Tab / `L` (held) | the overlays (`sub_547CC0`) |
    ///
    /// `Num −`/`Num +` (`sub_4647A0`/`sub_464BA0` в `sub_56A420`) ходят по выдвижению панели сообщений (`GameScreen::MessageWindow`), а не по этажам: глосса «этаж вниз/вверх» в разведке — [ВЫВ];
/// см. `ExpandMessages`/`CollapseMessages` в [`Self::run_hud_action`]. Клавиши этажа у оригинала нет вовсе.
    ///
    /// # Чего у порта сознательно нет
    ///
    /// * Ctrl+цифра / Alt+цифра — `sub_56B830` и `sub_56B990` не разобраны; привязка по догадке хуже пустой.
    /// * `Tab` — не доказано, какой из двух оверлеев выбирает `sub_547CC0(0/1)`; зажатая `L` уже ведёт единственный оверлей порта.
    /// * `C` — `sub_56AE20` не разобрана (UNRESOLVED: входит в форму режима `2`).
    ///
    /// # Почему лишние буквы порта ничего не отнимают у оригинала
    ///
    /// [ДИЗ] Форма игры вообще не обрабатывает `A D F G H K O P Q U V X Y Z`: исчерпывающий проход по 56 байтам состояния не находит читателя «нажато в этом кадре».
    /// `P`, `V`, `Z`, `K`, `F` лежат на пустом месте, но это ДОБАВКИ порта, помеченные в местах обработки; `H` (`gs_tip_special`) и `G` (модификатор `swap`) читаются из массива УДЕРЖАНИЯ.
    /// `T` не из этих букв (у неё строка `sub_56AE20`), но свободна по ДАННЫМ [ДАН]: строка срабатывает лишь при `alternate-sit-key == 1`, флаге `sub_55D7B0` из `scripts/version.txt`;
    /// такого файла нет ни в одном из восьми `.pak`, ни в распакованном дереве, ни в стоке, так что `byte_710BF0` = 0 и колонка `alternate-sit-key == 1` мертва (так же `C` = `sub_56AE20`, а не приседание, и `,`/`/` не переставлены).
    fn on_event(&mut self, event: UiEvent, ctx: &mut SceneCtx) -> SceneCmd {
        // Пока играет сюжетный ролик, ввод читает только он (политика TD-V01: Space — следующий клип, Esc — вся очередь, мышь — клип).
        // Выше защёлок: цикл оригинала уровню управления не отдаёт, защёлкнутое под плёнкой нажатие не должно выстрелить после неё.
        if let Some(film) = self.movie.as_mut() {
            return film.on_event(event, ctx);
        }
        // Рёбра кнопок мыши защёлкиваются для жестов `sub_402CF0` ДО match: жесты камеры и тактический клик — два прочтения одного события.
        if let UiEvent::MouseButton { state, button } = &event {
            let pressed = *state == UiElementState::Pressed;
            match button {
                UiMouseButton::Left => self.held_mouse_buttons.0 = pressed,
                UiMouseButton::Right => self.held_mouse_buttons.1 = pressed,
                UiMouseButton::Middle => self.held_mouse_buttons.2 = pressed,
                _ => {}
            }
        }
        // ⛔ Клавиши-состояния защёлкиваются ЗДЕСЬ, выше оверлеев. Замер (`a_shift_release_under_the_exit_question_does_not_stick`): отпускание `Shift` под модальным вопросом
        // (`Self::pump_exit_question`, `_ => Some(SceneCmd::Continue)`) съедалось, флаг оставался `true`: стрелки вращали камеру вместо панорамы. То же окно даёт меню (`Self::pump_ingame_menu`).
        // У оригинала окна нет: `sub_56A420` читает `byte_70DC88[DIK]`, который DirectInput держит сам независимо от формы; порт собирает массив из событий там же, где устройство.
        if let UiEvent::Key { code, state, .. } = &event {
            let pressed = *state == UiElementState::Pressed;
            self.pressed.set(*code, pressed);
            // Пять модификаторов, которые оригинал читает из массива УДЕРЖАНИЯ; `repeat` игнорируется.
            match code {
                KeyCode::AltLeft | KeyCode::AltRight => self.held_keys.alt = pressed,
                // Cmd — второй физический источник use_ (`HeldKeys::logo`): на macOS владелец привык к Cmd+клику из Wine-запусков (mac-драйвер шлёт Cmd как VK_MENU). Alt — родной модификатор (sub_56DCE0).
                KeyCode::SuperLeft | KeyCode::SuperRight => self.held_keys.logo = pressed,
                KeyCode::ControlLeft | KeyCode::ControlRight => self.held_keys.ctrl = pressed,
                KeyCode::ShiftLeft | KeyCode::ShiftRight => self.held_keys.shift = pressed,
                KeyCode::KeyH => self.held_keys.hack = pressed,
                KeyCode::KeyG => self.held_keys.swap = pressed,
                _ => {}
            }
        }
        // `Shift` из рёбер «нажал/отпустил» терял отпускание (`Cmd`+`Tab`, системные комбинации, окно поверх) и флаг `Rotate` (`[ДИЗ]` `sub_56DCB0`: `byte_70DCB2` / `byte_70DCBE`)
        // залипал: каждый клик по карте становился поворотом. Структурная причина: у оригинала нет рёбер, `sub_56A420` читает массив `byte_70DC88[DIK]`.
        // Аналог на winit — `WindowEvent::ModifiersChanged` с ПОЛНЫМ состоянием (в том числе при возврате фокуса): три модификатора перезаписываются им, рёбра остаются для `H`/`G`.
        if let UiEvent::Modifiers {
            shift,
            ctrl,
            alt,
            logo,
            ..
        } = &event
        {
            self.held_keys.shift = *shift;
            self.held_keys.ctrl = *ctrl;
            self.held_keys.alt = *alt;
            // Второй источник use_: полное состояние платформы не протухает при возврате фокуса.
            self.held_keys.logo = *logo;
            // `Self::pressed` держит ту же защёлку `Shift` для камеры (`PressedKeys::shift`); расходиться им нельзя.
            self.pressed.shift = *shift;
        }
        // Собственный курсор порта ≙ `CMouse::poll`, выше оверлеев: оригинал опрашивает устройство ниже формы, курсор ходит и под диалогом (иначе «да/нет» недостижимы).
        // Два потребителя произведения `счётчик * чувствительность` ([ДИЗ] `0x4AD1B7`, `xmm1`): дельта КАМЕРЫ (`CMouse+0x18`, `0x4AD1BF`) и позиция курсора (`CMouse+0x10`, `0x4AD1F3`).
        // Дельта камеры под оверлеем не копится: пока форма PENDING, `sub_54F6E0` игровую форму не тикает; её съедает `Self::pump_ingame_menu`.
        if let UiEvent::RelativeMouseMotion { delta } = event {
            let (x, y) = delta;
            if x.is_finite() && y.is_finite() {
                let overlay = self.options.is_some();
                if self.captured {
                    if !overlay {
                        // Игрок держит камеру — `Self::suspend_camera_take`.
                        self.suspend_camera_take();
                        self.camera.look((x as f32) * 0.003, -(y as f32) * 0.003);
                    }
                } else {
                    // HiDPI: шаг курсора и накопитель камеры делятся на [`Self::ui_scale`],
                    // потому что потребители делителя два и они симметричны: позиция зажимается в
                    // ЛОГИЧЕСКОМ холсте ([`Self::advance_own_cursor`]), а камера делит накопитель
                    // на тот же логический холст ([`Self::drive_camera_input`]) — «проход мышью на
                    // всю ось» остаётся одним и тем же поворотом при любом DPI. При масштабе 1
                    // деление тождественно.
                    let k = self.ui_scale as f32;
                    let scaled = (
                        (x as f32) * self.mouse_sensitivity / k,
                        (y as f32) * self.mouse_sensitivity / k,
                    );
                    // Отсюда «прилипание»: позиция зажата в `[-1, W] × [-1, H]` ([ДИЗ]
                    // `0x46AE56`), поэтому игрок, ведущий мышь за край, НАСЫЩАЕТ её на границе и
                    // остаётся в полосе краевого скролла кадр за кадром (`Self::cursor_screen`).
                    //
                    // При зажатой правой или средней кнопке позиция НЕ ДВИГАЕТСЯ ≙
                    // `CMouse+0x64` ([ДИЗ] `0x402E4A` пишет байт из «правая или средняя зажата»,
                    // и опрос `0x4AD1D8 jne` тогда перескакивает весь блок зажима позиции). Игрок
                    // крутит камеру вокруг точки, на которую показывает, и точка стоит.
                    //
                    // ⛔ **Накопитель камеры при этом копится обязательно** — в оригинале
                    // `CMouse+0x18` пишется ДО того `jne` ([ДИЗ] `0x4AD1BF` против `0x4AD1D8`).
                    // Заморозить его вместе с позицией значило бы обездвижить саму орбиту.
                    //
                    // ⚠️ Эта заморозка уже ломала ходьбу однажды (`c9f6571`, отозвана `d739170`), и
                    // возвращается она только потому, что исчезла причина той поломки. Тогда порт
                    // морозил СВОЮ копию позиции ОС-указателя, который продолжал ехать: игрок
                    // отпускал кнопку, кликал не двинув мышь — и пик смотрел в доорбитную точку
                    // экрана. Теперь на время жеста указатель ЗАПЕРТ (`Self::cursor_mode`), то есть
                    // ОС-указатель тоже стоит, картинку рисует порт, и `Self::place_own_cursor` —
                    // единственный писатель: замороженная позиция и нарисованный курсор физически
                    // одно число. Сторожит это
                    // `a_click_after_an_orbit_walks_to_the_hex_under_the_cursor_now`.
                    //
                    // ⛔⛔ **Вне жеста позицию кладёт ОС, а не эти счётчики** — иначе курсор поехал
                    // бы ВДВОЕ: незапертый указатель шлёт и `CursorPosition`, и `MouseMotion`, и оба
                    // двигали бы одно поле. Живой прогон 2026-08-15 показал и обратную крайность:
                    // пока замок держался ВСЁ время уровня, macOS переставала слать свободное
                    // `MouseMoved` (остаётся только `*MouseDragged` при зажатой кнопке), и курсор
                    // стоял намертво — «приклеен к центру экрана». ⇒ единственный писатель позиции
                    // выбирается по тому, заперт ли указатель СЕЙЧАС.
                    let camera_button_held = self.held_mouse_buttons.1 || self.held_mouse_buttons.2;
                    let pointer_locked = self.cursor_mode() == CursorMode::Captured;
                    if pointer_locked && !camera_button_held {
                        if let Some(position) = self.advance_own_cursor(scaled) {
                            self.place_own_cursor(position);
                        }
                    }
                    if !overlay {
                        // Источник движения камеры ≙ `CMouse::poll` ([ДИЗ] `0x4AD1AA..0x4AD1BF`):
                        // сырые счётчики устройства, домноженные на чувствительность, в накопитель,
                        // который кадровый `sub_402CF0` вычерпывает. Копится независимо от того,
                        // зажата ли кнопка, — ровно как в устройстве.
                        self.cursor_delta.0 += scaled.0;
                        self.cursor_delta.1 += scaled.1;
                    }
                }
            }
            return SceneCmd::Redraw;
        }
        // B3: the in-game menu is a PENDING form (`sub_54F6E0`), so while it is up the level's
        // own input manager is not ticked -- every event goes to the overlay first, and only the
        // window-level ones (resize, focus, close) fall through to the level at all.
        if self.options.is_some() {
            if let Some(command) = self.pump_ingame_menu(&event) {
                return command;
            }
        }
        // Под флагом конца игры менеджер ввода уровня не тикается: `sub_402CF0` мёртв ([`GpuScene::tick`], ветка флага). Всё, что не событие ОКНА, глотается (ни клавиша, ни клик, ни `Esc`-каскад).
        // Окно режима 2 обслужено насосом выше; после `cancel` этот же гейт держит замерший уровень, как ветка флага `sub_46B900`.
        // События окна идут дальше: `Focused(false)` снимает залипшие защёлки (массив held-клавиш строится из событий, у оригинала его держит DirectInput), `Close` — `Quit`, `CursorPosition` ведёт собственный курсор.
        if self.game_ended.is_some() {
            match event {
                UiEvent::Resized { .. }
                | UiEvent::ScaleFactorChanged { .. }
                | UiEvent::Focused(_)
                | UiEvent::Close
                | UiEvent::CursorPosition { .. } => {}
                _ => return SceneCmd::Continue,
            }
        }
        // «Вы действительно хотите выйти на уровень %s?» — тот же модальный слой со своим `да`. Ниже меню: вопрос задаётся только при закрытом меню (`Self::request_end_turn` зовётся из мира).
        if self.exit_question.is_some() {
            if let Some(command) = self.pump_exit_question(&event, ctx.present.as_deref_mut()) {
                return command;
            }
        }
        // «Взять %s в команду?» — тот же модальный слой; рядом с вопросом выхода, а не внутри: «да» у них разные ([`Self::recruit_question`]).
        if self.recruit_question.is_some() {
            if let Some(command) = self.pump_recruit_question(&event) {
                return command;
            }
        }
        // «Вы желаете отдать предметы?» — тот же слой и ответ-в-поле, что у вербовки; ответ забирает кампания в следующем кадре.
        if self.bring_question.is_some() {
            if let Some(command) = self.pump_bring_question(&event) {
                return command;
            }
        }
        // «Вы действительно хотите уволить %s?» — тот же модальный слой, рядом с вербовкой (экран героя уже закрыт для ввода самим вопросом).
        if self.dismiss_question.is_some() {
            if let Some(command) = self.pump_dismiss_question(&event) {
                return command;
            }
        }
        // Модальное описание флага поверх журнала: `sub_45DCF0` крутит свой цикл, выпускает ввод только через ok/четыре клавиши. Выше журнала, иначе Esc закрыл бы журнал из-под окна.
        if self.flag_desc.is_some() {
            if let Some(command) = self.pump_flag_desc(&event) {
                return command;
            }
        }
        // Вопрос удаления дневника — свой модальный слой ([`Self::journal_question`]); клавиатура редактора — `sub_471CC0`: Esc отменяет РЕДАКТОР, не журнал, буквы печатаются.
        if self.journal_question.is_some() {
            if let Some(command) = self.pump_journal_question(&event) {
                return command;
            }
        }
        if self.journal_editor.is_some() {
            if let Some(command) = self.pump_journal_editor(&event) {
                return command;
            }
        }
        match event {
            UiEvent::Key {
                code,
                state,
                repeat,
            } => {
                let pressed = state == UiElementState::Pressed;
                // ⛔ `Self::pressed` и `Self::held_keys` защёлкиваются ВЫШЕ, до модальных оверлеев: иначе отпускание, съеденное вопросом или меню, залипает модификатор. Здесь нельзя — доходит не всякое событие клавиши.
                // ≙ `GameFormDetail::UsualInputManager::update` (`sub_56A420`, `0x56A420`) — клавиатура оригинала.
                // Таблица привязок восстановлена дважды, чтения согласуются: `sub_56A420` индексирует `byte_70DB88[256]` (нажато в кадре) и `byte_70DC88[256]` (удержано) кодом DIK,
                // а `Scripts/Logic/str_res.txt` печатает те же клавиши на кнопках панели (`gs_tip_run` «Бежать (R)», `gs_tip_sit` «Сидеть (S)», `gs_tip_reload` «Перезарядить (E)»,
                // `gs_tip_roof` «Крыши (Home)», `gs_tip_backpack` «Рюкзак (B)», `gs_tip_end_turn` «Передать ход (Enter)», `gs_tip_journal` «Журнал (J)»,
                // `gs_tip_visibility` «Зоны видимости (Заж. L)», `gs_tip_use` «Использовать (заж. Alt)», `gs_tip_weapon` «Оружие в руках (заж. Ctrl)»). Полная таблица — в доке [`GpuScene::on_event`].
                // ⚠️ `gs_tip_backpack` «Рюкзак (B)» — подсказка виджета 13 и называет ошибку порта, а не поведение оригинала: код под подсказкой и клавишей — `sub_56B780`,
                // она переключает `+72` хранилища и ничего не открывает (группа 8 = рюкзак + всё надетое, а не экран). Инвентарь открывает только `I` (DIK 0x17, `sub_56B270` → `sub_550850`).
                // `alternate-sit-key` (`sub_55D7B0`, `scripts/version.txt`) поменял бы `S`↔`C` и `/`↔`,`; файла нет в поставке, работает колонка по умолчанию, флаг не моделируется.

                // ⛔ `L` (DIK 0x26) здесь НЕ обрабатывается — это чтение оригинала: [ДИЗ] пролог `sub_56A420` складывает удержание L (`0x70DC88+0x26`) с липким битом кнопки 9 (`GameForm+40` бит 2)
                // и каждый кадр пишет `sub_547CC0(0, …)` — флаг БЕЛЫХ КОНТУРОВ ОБЗОРА: слот 22 сущности (`sub_443FA0`) строит дугу поля зрения `sinf/cosf` материалом `purewhite` («Зоны видимости (Заж. L)», str_res:297).
                // К тактическим слоям-меткам («сетка хексов») L отношения не имеет — у них клавиши нет вообще; слои рисуются всегда.
                // `L` защёлкивается как клавиша-состояние в [`PressedKeys::l`] в прологе `on_event` (выше оверлеев, как массив DirectInput);
                // рисует [`Self::visibility_cone_contours`], липкая половина — [`Self::visibility_zones_sticky`].

                // Пока висит реплика, четыре клавиши закрывают ЕЁ и дальше не идут. `[ПСК]` `sub_45F6F0` гасит сработавший флаг, нажатие «съедается»: иначе `Пробел` увёл бы камеру, а `Enter` сдал бы ход из-под окна.
                // Перед веткой `Esc` и перед «при открытом экране клавиши мира мертвы»: `DialogScreen` снимает акт, а не игрок ([`Self::handle_screen_widget`]).
                if pressed && self.say_window.is_some() {
                    if let Some(dik) = Self::say_closing_key(code) {
                        eprintln!(
                            "kdr level {}: реплика закрыта клавишей DIK {dik:#04x}",
                            self.level_name
                        );
                        self.close_say_window();
                        return SceneCmd::Redraw;
                    }
                    // Остальное под открытым окном ничего не делает.
                    return SceneCmd::Continue;
                }

                // `Esc`: сначала закрывается открытый экран (`is_tip_back` — «Закрыть (Esc)»), затем сбрасывается выбор, затем отпускается мышь, и лишь четвёртое нажатие выходит с уровня.
                if pressed && code == KeyCode::Escape {
                    // Занавес скрытого движения закрыть нельзя: форму меняют только `FormMgr::enter_game`/`enter_panic`, ни одна недостижима с клавиши; иначе игрок смотрел бы ход, который движок скрывает.
                    if self.forms.curtain_up(self.screens) {
                        return SceneCmd::Continue;
                    }
                    if self.screens.current().screen_name().is_some() {
                        // (D22/`5B0770`) Esc закрытия торговли (`587BA0`) начинается с того же гейта, что кнопка (`587B70`): `5B0770 != 0` (активный drag) — выход запрещён, каскад отмен не идёт.
                        if self.screens.current() == crate::logic::screens::GameScreenState::Trade
                            && self.held_item.is_some()
                        {
                            return SceneCmd::Redraw;
                        }
                        self.open_screen(crate::logic::screens::GameScreenState::None);
                        return SceneCmd::Redraw;
                    }
                    if self.selected.is_some() {
                        self.deselect();
                        return SceneCmd::Redraw;
                    }
                    let was_captured = self.captured;
                    self.captured = false;
                    self.pressed.clear();
                    if was_captured {
                        return SceneCmd::Redraw;
                    }
                    // Последняя ступень — родная: `Esc` без чего отменять запускает `sub_56B350`, как `M` и кнопка HUD 8 (меню, «`0x01` `Esc` — cascade of cancels, ending in that same menu»).
                    // Выход с уровня — только `exit` с подтверждением, без безусловного `Switch(MenuScene)`.
                    self.open_ingame_menu();
                    return SceneCmd::Redraw;
                }

                if !pressed {
                    return SceneCmd::Redraw;
                }

                // Пока открыт экран, клавиши мира мертвы: оригинал подменяет весь менеджер ввода (`EmptyInputManager`, vtable `0x693D30`), а не проверяет каждую клавишу.
                // Клавиши КАМЕРЫ гаснут отдельно через `sub_522510(0)` ([`crate::logic::screens::Gates::camera_input`]); мир под экраном идёт.
                if self.screens.current().screen_name().is_some() {
                    return SceneCmd::Redraw;
                }

                match code {
                    // Родные привязки. `Enter`/`NumpadEnter` (DIK 0x1C / 0x9C, `byte_70DBA4` + `byte_70DC24`): передать ход, пока виден `endturn_hot`.
                    // Через [`Self::request_end_turn`], не прямо в кольцо: `sub_56A420` тоже поднимает состояние `6`, а передать ход или увести отряд решает `sub_569F30`.
                    KeyCode::Enter | KeyCode::NumpadEnter if !repeat => {
                        if !self.player_input_locked() {
                            self.request_end_turn();
                        }
                    }
                    // `R` (0x13): бег ⇄ стойка — `Switch2Run`/`Switch2Stand`, k = 0 HUD.
                    KeyCode::KeyR if !repeat => {
                        if !self.player_input_locked() {
                            self.run_hud_action(crate::level::hud::HudAction::ToggleRun);
                        }
                    }
                    // `S` (0x1F): присесть ⇄ встать, k = 1 HUD.
                    KeyCode::KeyS if !repeat => {
                        self.run_hud_action(crate::level::hud::HudAction::ToggleCrouch);
                    }
                    // `W` (0x11): встать БЕЗУСЛОВНО — отдельная клавиша в `sub_56A420`, не тот же переключатель.
                    KeyCode::KeyW if !repeat => {
                        if !self.player_input_locked() {
                            self.stand_selected_up();
                        }
                    }
                    // `E` (0x12): перезарядка — `sub_566AD0` -> `sub_568A90`.
                    KeyCode::KeyE if !repeat => {
                        self.run_hud_action(crate::level::hud::HudAction::Reload);
                    }
                    // `/` (0x35), `.` (0x34), `,` (0x33): три режима огня; в панели это кнопки, здесь одиночные клавиши.
                    KeyCode::Slash if !repeat => {
                        self.run_hud_action(crate::level::hud::HudAction::SelectAimshot);
                    }
                    KeyCode::Period if !repeat => {
                        self.run_hud_action(crate::level::hud::HudAction::SelectSnapshot);
                    }
                    KeyCode::Comma if !repeat => {
                        self.run_hud_action(crate::level::hud::HudAction::SelectAutoshot);
                    }
                    // `Home` (0xC7): крыши — `sub_570080`, тот же код, что у виджета `roof`.
                    KeyCode::Home if !repeat => {
                        self.run_hud_action(crate::level::hud::HudAction::ToggleRoof);
                    }
                    // `Num +` (0x4E, `0x70DBD6`) / `Num −` (0x4A, `0x70DBD2`) — пара `sub_56A420`: размер ЛЕНТЫ, а не этаж и не страничный скролл — обе ветки зовут `sub_464BA0`/`sub_4647A0` (полушаг цели выдвижения окна сообщений).
                    // Автоповтор не гасится (`sub_56A420` читает флаг кадра, автоповтор DI даёт удержание): удержание ведёт ленту ступень за ступенью.
                    KeyCode::NumpadAdd => {
                        self.run_hud_action(crate::level::hud::HudAction::ExpandMessages);
                    }
                    KeyCode::NumpadSubtract => {
                        self.run_hud_action(crate::level::hud::HudAction::CollapseMessages);
                    }
                    // `N` (0x31): следующий боец — `GameFormHeroScroller` -> `sub_56B0E0`.
                    KeyCode::KeyN if !repeat => {
                        if !self.player_input_locked() {
                            self.cycle_squad_selection(true);
                        }
                    }
                    // `J` (0x24) журнал, `M` (0x32) меню.
                    KeyCode::KeyJ if !repeat => {
                        self.run_hud_action(crate::level::hud::HudAction::OpenJournal);
                    }
                    KeyCode::KeyM if !repeat => {
                        self.run_hud_action(crate::level::hud::HudAction::OpenMenu);
                    }
                    // F5 (0x3F, `0x70DBC7`) быстрое сохранение, F9 (0x43, `0x70DBCB`) быстрая загрузка.
                    // F5 пишет БЕЗ гейта в более старый из `save0`/`save1` (ротация `sub_465200`/`sub_4649F0`), F9 читает более свежий; быстрого слота-файла у оригинала нет.
                    // F9 сносит уровень и строит заново из сейва — смена сцены прямо из обработчика, как у «да» в вопросах.
                    KeyCode::F5 if !repeat => {
                        self.quicksave();
                    }
                    KeyCode::F9 if !repeat => {
                        return self.quickload();
                    }
                    // `I` (0x17): инвентарь, единственная клавиша, которая его открывает — `sub_56B270` -> `sub_550850`.
                    KeyCode::KeyI if !repeat => {
                        self.open_screen(crate::logic::screens::GameScreenState::Inventory);
                    }
                    // `B` (0x30): руки ⇄ быстрый доступ, НЕ инвентарь: ветка `0x56A59D` открывателя не зовёт вовсе [ДИЗ §3.1]; что это та же цепочка, что кнопка HUD `13` (`sub_56B780`) — §3.2 [ВЫВ], см. `Self::toggle_fast_access`.
                    KeyCode::KeyB if !repeat => {
                        self.run_hud_action(crate::level::hud::HudAction::ToggleFastAccess);
                    }
                    // `[` (0x1A) / `]` (0x1B): предмет быстрого доступа — тот же `sub_56EFF0`, что две стрелки HUD, под тем же гейтом «флаг поднят».
                    KeyCode::BracketLeft if !repeat => {
                        self.run_hud_action(crate::level::hud::HudAction::PreviousItem);
                    }
                    KeyCode::BracketRight if !repeat => {
                        self.run_hud_action(crate::level::hud::HudAction::NextItem);
                    }
                    // `Space` (0x39): камера к выбранному бойцу за родные 0.2 с (`0x3E4CCCCD`), посадка на `Camera::FOCUS_DISTANCE` = 11 под 45° (`sub_494300` + `sub_4939E0`).
                    // Без выбора — к отряду (`Self::focus_subject_position`).
                    KeyCode::Space if !repeat => {
                        if let Some(position) = self.focus_subject_position() {
                            self.center_camera_on_body(position);
                        }
                    }

                    // Добавки порта. `F`: сброс камеры; перенесён с `R`, где родной бег.
                    KeyCode::KeyF => {
                        self.camera.reset();
                        // Сброс камеры — смена позы, которой сравнение до/после в `Self::tick` не видит (идёт в `on_event`).
                        self.cursor_pick_dirty = true;
                    }
                    // `G` — модификатор курсора `swap` (защёлкнут выше), слоями меток не управляет: у оригинала переключателя нет, метки включены с входа на уровень.
                    // `T`: свободная камера ⇄ тактический курсор; у оригинала свободной камеры нет, переключатель существует только при `-freelook`, иначе `T` инертна.
                    KeyCode::KeyT if !repeat && self.free_look_enabled => {
                        self.tactical_cursor = !self.tactical_cursor;
                        if self.tactical_cursor {
                            self.captured = false;
                            self.pressed.clear();
                            self.cursor_pick_dirty = true;
                            self.refresh_cursor_pick_if_dirty();
                        } else {
                            self.cursor_pick = None;
                            self.cursor_pick_dirty = false;
                        }
                    }
                    // `P`: отладочный флаг `-possess-any`.
                    KeyCode::KeyP if !repeat => {
                        self.possess_any = !self.possess_any;
                        eprintln!(
                            "kdr level {}: possess_any = {}",
                            self.level_name, self.possess_any
                        );
                    }
                    // `Y` — вид из глаз, и эта клавиша У ОРИГИНАЛА ЕСТЬ: `[ДИЗ 0x403435: cmp byte ptr [ebp-9], 0]` в хвосте кадра камеры (`sub_402CF0`),
                    // `[ebp-9]` = `byte_70DA9D` = DIK `0x15` (`0x70DA9D - 0x70DA88`), физическая позиция `Y`. Узел — `Self::toggle_person_camera`.
                    // Тот же байт читает окно «Взять %s в команду?» как «да» (`shell::question_box`): конфликта нет — вопрос модален и ест ввод, экран вопроса перехватывает событие раньше сцены.
                    KeyCode::KeyY if !repeat => self.toggle_person_camera(),
                    // `H`: липкий режим взлома — родной (`gs_tip_special` «Взломать (Заж. H)»).
                    KeyCode::KeyH if !repeat => self.toggle_hack_mode(),
                    // `K`: the medikit. The original has no hotkey (it is an inventory action).
                    KeyCode::KeyK if !repeat => {
                        if let Some(index) = self.selected {
                            match self.use_medikit(index) {
                                Some(done) => eprintln!(
                                    "kdr level {}: body #{index} treated: +{}",
                                    self.level_name, done.restored
                                ),
                                None => eprintln!(
                                    "kdr level {}: body #{index} has no usable medikit",
                                    self.level_name
                                ),
                            }
                        }
                    }
                    // `V`: the grenade. Kept DESPITE being an addition, and this is the one
                    // deliberate exception to "replace, do not add": the original throws from the
                    // panel through `GrenadeThrowManager`'s aiming cursor, which this port does not
                    // have, so removing the key would make grenades unreachable rather than
                    // faithful. `X` (the shot) had no such excuse and is GONE -- Ctrl-click is the
                    // original's own trigger and this port already resolves it
                    // (`CursorManager::Attack`).
                    KeyCode::KeyV if !repeat => {
                        self.throw_at_cursor();
                    }
                    // M8 блок 3, `Z`: подобрать предмет с земли под ногами выбранного бойца.
                    // В оригинале это перетаскивание из слота `S_GROUND` экрана инвентаря, и
                    // экрана у порта пока нет -- клавиша стоит на том же основании, что `K`/`V`.
                    // Без неё `sub_527F80` и `sub_5275C0` не исполнялись бы в игре ни разу, а
                    // всё, что упало с убитого, оставалось бы на земле навсегда.
                    //
                    // Буква произвольна: все мнемоничные заняты, а `U` НЕЛЬЗЯ -- она снята
                    // намеренно, потому что Alt-клик уже разрешает `CursorManager::Use`
                    // (`KNOWN_DIVERGENCES.md`, раздел про горячие клавиши).
                    KeyCode::KeyZ if !repeat => {
                        if let Some(index) = self.selected {
                            self.pick_up_from_ground(index);
                        }
                    }

                    // Отладочные читы ПОРТА для проверки боевой логики глазами.
                    // У оригинала таких клавиш нет; исходные буквы владельца `G`/`H`/`M`
                    // заняты (`G` -- защёлка swap-курсора выше оверлеев, `H` -- взлом,
                    // `M` -- меню), а `I` -- единственная клавиша инвентаря, поэтому
                    // выбраны свободные `Q`/`A`/`O`/`D`. Выбор и семантика записаны в
                    // `docs/superpowers/specs/2026-09-04-kdr75-window-cheats.md`; двери те
                    // же, что у sandbox харнесса (`god`/`mp`) и скриптового `give` --
                    // одна дверь, два входа. Эта ветка стоит ПОСЛЕ гейтов «реплика»,
                    // «открытый экран», «модальный вопрос», поэтому в меню, роликах и под
                    // открытыми окнами клавиши мертвы, как и весь мир.
                    //
                    // `Q` -- тумблер неуязвимости отряда (и под чужим ходом тоже: это
                    // глобальный флаг, а не приказ).
                    KeyCode::KeyQ if !repeat => {
                        let on = self.debug_god_squad_toggle();
                        eprintln!(
                            "kdr level {}: god (отряд) = {}",
                            self.level_name,
                            if on {
                                "ВКЛ -- урон пулями зажимается на 1 ОЗ"
                            } else {
                                "выкл"
                            }
                        );
                    }
                    // `A` -- здоровье всех живых бойцов отряда в 999 (родной максимум не
                    // трогается). Гейт как у аптечки `K`: приём игрока, в чужой ход молчит.
                    KeyCode::KeyA if !repeat => {
                        if !self.player_input_locked() {
                            let touched = self.debug_cheat_squad_health(CHEAT_HP);
                            eprintln!(
                                "kdr level {}: здоровье отряда = {CHEAT_HP} у {touched} бойца(ов) \
                                 (до первой раненой отметки; мёртвые не тронуты)",
                                self.level_name
                            );
                        }
                    }
                    // `O` -- очки действия всех живых бойцов отряда в 999, «на ход»:
                    // следующее начало хода стороны перепишет их по-родному.
                    KeyCode::KeyO if !repeat => {
                        if !self.player_input_locked() {
                            let touched = self.debug_cheat_squad_mp(CHEAT_MP);
                            eprintln!(
                                "kdr level {}: очки действия = {CHEAT_MP} у {touched} бойца(ов) \
                                 (до конца хода)",
                                self.level_name
                            );
                        }
                    }
                    // `D` -- выдать предметы из cheats.txt рабочего каталога; файла нет --
                    // создается шаблон с абсолютным путём в отладочном выводе.
                    KeyCode::KeyD if !repeat => {
                        self.cheat_give_items();
                    }
                    _ => {}
                }

                // The number row. `1`..`9`, `0` select squad members in the original
                // (`sub_569D80` reads `byte_70DB8A..93`, i.e. `DIK_1..DIK_0`), and now that is ALL
                // they do.
                //
                // ⛔ Живой прогон 2026-08-16: «я нажал 1, но вместо того чтобы хакер стал активным,
                // я перешёл на уровень свободная зона». `Shift`+цифра держала здесь СОБСТВЕННЫЙ
                // приём порта — уход с карты через `exit_N`, — и он выстрелил на цифре без
                // `Shift`а. Приём удалён целиком, а не починен: у него появилась настоящая замена,
                // конец хода на стыке ([`Self::request_end_turn`] ≙ `sub_569F30` состояние `6`),
                // и второй вход в переход существовать не должен. Модификатор при этом всё равно
                // чинится отдельно (`GpuScene::on_event`'s own latch), потому что `Shift` в этой
                // игре ещё и вращает камеру стрелками.
                //
                // P1-17: the original's `sub_56B8F0` digit selection sits inside the skipped
                // `sub_56A420` block, so it does not act mid-activity either.
                if let Some(slot) = digit_hero_slot(code) {
                    if !self.player_input_locked() {
                        let (ctrl, alt) = (self.held_keys.ctrl, self.held_keys.alt);
                        if !self.digit_icon_key(slot as usize, ctrl, alt) {
                            // [ДИЗ 0x56A420]: цифра БЕЗ модификатора идёт в отряд только при `v26 < 8` (`sub_56B8F0`) — клавиши `1`..`8`; `9` и `0` нужны лишь двум спискам значков выше.
                            if slot <= 8 {
                                self.select_squad_slot(slot as usize);
                            }
                        }
                    }
                }
                SceneCmd::Redraw
            }
            UiEvent::MouseButton {
                state: UiElementState::Pressed,
                button: UiMouseButton::Left,
            } if self.tactical_cursor => {
                // Тактический клик курсора: выбор, мышь не захватывается (смысл режима, `Self::tactical_cursor`).
                // Интерфейс получает клик первым, как `Widget::OnMouseButton` (слот 28) оригинала, прежде чем `GameForm` о нём узнает; «проглочен ли» питает `over_ui`.
                let (x, y) = self
                    .cursor_screen
                    .map_or((-1, -1), |(x, y)| (x as i32, y as i32));
                let (width, height) = self.ui_canvas_i32();
                // Детектор пары ≙ `CMouse`: флаг мыши, не виджета (`sub_4AD130` считает пары на уровне мыши); обновляется на КАЖДОЕ нажатие левой ветки до разбора.
                let was_double =
                    self.double_click
                        .on_left_press(self.clock_seconds, x as f32, y as f32);
                // Ответ `screen_click` в цепочку не подаётся: «мышь над интерфейсом» спрашивается кадрово (`Self::cursor_over_ui`), как `device->widget` в `sub_56ED30`. Вызов — ради ДЕЙСТВИЯ: нажатия виджета.
                let _swallowed = self.screen_click(x, y, width, height, was_double);
                self.handle_tactical_click();
                SceneCmd::Redraw
            }
            // Отпускание левой кнопки — это и есть «нажали кнопку» (`[ДИЗ]` `sub_4BD3E0`): иначе кнопка не покажет нажатую картинку и не отработает по правилам оригинала.
            UiEvent::MouseButton {
                state: UiElementState::Released,
                button: UiMouseButton::Left,
            } => {
                let (x, y) = self
                    .cursor_screen
                    .map_or((-1, -1), |(x, y)| (x as i32, y as i32));
                self.screen_release(x, y);
                SceneCmd::Redraw
            }
            // Обе грани ПКМ в тактическом режиме уходят в интерфейс ([`Self::handle_hud_right_click`]): инвентарь бойца по отпущенной ПКМ над его панелью, описание предмета по нажатию над `weapon_icon`.
            UiEvent::MouseButton {
                state,
                button: UiMouseButton::Right,
            } if self.tactical_cursor => {
                self.handle_hud_right_click(state == UiElementState::Pressed)
            }
            UiEvent::MouseButton {
                state: UiElementState::Pressed,
                ..
            } if self.tactical_cursor => {
                // Не-левый клик в тактическом режиме ни к чему не привязан и НЕ проваливается в захват свободной камеры (случайный ПКМ не крадёт мышь). ПКМ исключена веткой выше; здесь СКМ и прочие.
                SceneCmd::Continue
            }
            UiEvent::MouseButton {
                state: UiElementState::Pressed,
                ..
            } if self.free_look_enabled => {
                self.captured = true;
                SceneCmd::Redraw
            }
            UiEvent::MouseButton {
                state: UiElementState::Pressed,
                ..
            } => {
                // Свободная камера выключена (по умолчанию): мышь камеру не захватывает.
                SceneCmd::Continue
            }
            UiEvent::CursorPosition { physical } => {
                // `skin_ui::window::route_cursor` сообщает это для GPU-сцены независимо от `Self::cursor_mode`; ограничивает пикинг тактическим режимом свободной мыши охрана `tactical_cursor && !captured` в [`Self::refresh_cursor_pick_if_dirty`].
                // Только метит пикинг ГРЯЗНЫМ, а не пересчитывает сразу: иначе камера под неподвижным курсором оставляла бы устаревший выбор (`Self::cursor_pick_dirty`); обновляет `Self::render` или `Self::handle_tactical_click`.
                // HiDPI: событие приходит в ФИЗИЧЕСКИХ пикселях (`route_cursor`), [`Self::cursor_screen`] живёт в ЛОГИЧЕСКОМ холсте ([`Self::ui_canvas`]), поэтому точка делится на [`Self::ui_scale`]; обратно умножает только луч пикинга ([`Self::update_cursor_pick`]).
                let position = (
                    physical.0 as f32 / self.ui_scale as f32,
                    physical.1 as f32 / self.ui_scale as f32,
                );
                // ⛔ Движение камеры отсюда не берётся ([`Self::cursor_delta`]): разность позиций ОС измеряет указатель ПОСЛЕ кривой ускорения (инерция камеры).
                // РЕЗЕРВНЫЙ вход: позицию собственного курсора копят относительные счётчики (`UiEvent::RelativeMouseMotion`), как `CMouse::poll` ([ДИЗ] `0x4AD1F3`); под запертым указателем (`Self::cursor_mode`) окно этих событий не шлёт.
                // Остаётся для платформ, где запереть указатель не удалось: там ОС-стрелка ездит, и совпасть с ней честнее. Зажим `[-1, W]` применяется и здесь ([`Self::place_own_cursor`]).
                // ⛔⛔ НЕ замораживать при зажатой кнопке камеры: оригинал так делает (`CMouse[0x64]` от «правая или средняя зажаты», [ДИЗ] `0x402E4A`, и его poll пропускает абсолютную позицию, [ДИЗ] `0x4AD1A1`),
                // но там курсор СВОЙ, рисуется движком; у порта попытка сломала ходьбу. Порт следует за движением.
                self.place_own_cursor(position);
                SceneCmd::Redraw
            }
            UiEvent::Wheel(delta) => {
                let units = match delta {
                    UiWheelDelta::Lines(_, y) => y,
                    UiWheelDelta::Pixels(_, y) => (y / 120.0) as f32,
                };
                // Колесо — ЗУМ, как у оригинала: путь `dword_70DA50` в `sub_402CF0` питает `sub_4C63D0`, двигающий глаз по лучу вида с зажимом дистанции до оси в `[7, 40]`.
                // Скорость — на `Shift`+колесо (стрелкам нужен регулятор; у оригинала это ползунок настроек, `Scripts/interface/System.txt:6`).
                if self.pressed.shift {
                    // `Shift`+колесо заменяет ползунок настроек: в `-freelook` масштабирует скорость полёта, иначе `game.camera_speed` (на него умножена каждая строка `sub_402CF0`).
                    if self.free_look_enabled {
                        self.camera.adjust_speed_from_wheel(units);
                    } else {
                        self.camera.adjust_camera_speed_from_wheel(units);
                    }
                } else {
                    // Зум — тоже ручное управление камерой: слежение отпускает ([`Self::suspend_camera_take`]); ветка `Shift` лишь меняет скорость и не двигает.
                    self.suspend_camera_take();
                    self.camera.zoom_from_wheel(units);
                }
                // Зум двигает глаз, гекс под неподвижным курсором меняется — та же инвалидация, что в `Self::tick` после `Camera::update`.
                self.cursor_pick_dirty = true;
                SceneCmd::Redraw
            }
            UiEvent::Focused(false) => {
                // Alt-Tab с зажатой кнопкой не должен оставить камеру орбитировать вечно.
                self.held_mouse_buttons = (false, false, false);
                self.cursor_delta = (0.0, 0.0);
                self.captured = false;
                self.pressed.clear();
                // И клавиши-состояния: выход из запертого указателя через `Cmd`+`Tab` отправляет отпускание `Shift` в чужое окно, флаг залипал, и каждый клик становился `Rotate`
                // (`[ДИЗ]` `sub_56DCB0`: поворот выбирается `Shift`ом и ничем иным), а поворот не подключён — боец переставал слушаться мыши.
                // У оригинала окна нет: `byte_70DC88[DIK]` держит DirectInput и сбрасывает массив при потере фокуса; порт строит массив из событий и обнуляет на том же событии, что остальные защёлки.
                self.held_keys = cursor_manager::HeldKeys::default();
                // И вдавленная кнопка открытого экрана: отпускание уйдёт в чужое окно, а `sub_4BD5F0` (`0x4BD5F0`) на потерю курсора возвращает кнопку в `Normal` без действия.
                self.armed_screen_button = None;
                // ⛔ И оверлеи-диалоги со своим нажатием: `Released` уходит в окно, получившее фокус, и кнопка осталась бы вдавленной. `pump_ingame_menu` пропускает события фокуса сюда намеренно.
                if let Some((x, y)) = self.cursor_screen {
                    if let Some(view) = self.options.as_mut() {
                        let config = crate::core::config::registry()
                            .lock()
                            .unwrap_or_else(|error| error.into_inner());
                        view.on_focus_lost(x as i32, y as i32, &config);
                    }
                }
                if let Some(question) = self.question.as_mut() {
                    question.on_focus_lost();
                }
                if let Some(pending) = self.exit_question.as_mut() {
                    pending.question.on_focus_lost();
                }
                if let Some(pending) = self.recruit_question.as_mut() {
                    pending.question.on_focus_lost();
                }
                SceneCmd::Redraw
            }
            // Смена фактора окна (перетащили на другой монитор) приходит раньше кадра, а раскладка по событию ([`Self::layout_overlays`], клик по открытому экрану) идёт в логическом холсте:
            // [`Self::ui_scale`] обновляется немедленно. Единственный писатель — этот матч; тела swallow-веток (`Self::pump_*`) событий не трогают.
            UiEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.set_ui_scale(scale_factor as f32);
                SceneCmd::Redraw
            }
            UiEvent::Close => SceneCmd::Quit,
            _ => SceneCmd::Continue,
        }
    }

    fn render(&mut self, ctx: &mut SceneCtx, frame: &mut GpuFrame<'_>) {
        // Кэш для [`Self::update_cursor_pick`], которому нужен живой физический размер, а он бывает и из цикла событий без `GpuFrame` ([`Self::frame_size`]).
        // Обновляется безусловно, даже на ранних выходах по ошибке GPU; смена размера метит пикинг грязным.
        let new_frame_size = (frame.width, frame.height);
        if new_frame_size != self.frame_size {
            self.frame_size = new_frame_size;
            self.cursor_pick_dirty = true;
        }
        // HiDPI: кадр — источник истины о факторе окна ([`Self::ui_scale`]); смена множителя двигает физическое место логического курсора, [`Self::set_ui_scale`] метит пикинг грязным.
        // Интерфейс кадра раскладывается в ЛОГИЧЕСКОМ холсте `(ui_w, ui_h)`; обратно умножает [`crate::level::ui_pass::UiPass::set_frame`].
        self.set_ui_scale(frame.scale_factor);
        let (ui_w, ui_h) = self.ui_canvas_of_frame();
        if self.gpu_error.is_some() {
            clear_error_frame(frame);
            return;
        }
        if self.gpu.is_none() {
            match GpuLevel::create(frame, &self.prepared) {
                Ok(mut gpu) => {
                    // Живой `game.anispeed` сообщается ДО первого `update`, иначе первые кадры сэмплировали бы клип с дефолтом компиляции, пока логика ходит с конфигом (`GameScene::anispeed`).
                    gpu.set_anispeed(self.anispeed);
                    // Свежесобранный уровень ставит тела туда, где они стояли при ЗАГРУЗКЕ (`prepared.characters` — слепок), а пересборка идёт при каждом спавне/снятии скриптом:
                    // фигурка уходила в точку высадки, оставив кольцо. Рендеру заново сообщается то, что сцена знает про каждое тело ([`Self::all_body_transforms`]).
                    for (drawn, position, facing) in self.all_body_transforms() {
                        gpu.set_character_transform_override(drawn, position, facing);
                    }
                    // Разовые пуши теряются при пересборке все вместе (инстанс собран из слепка загрузки). Их четыре, список держать полным:
                    // место (выше), строка матрицы клипов ([`Self::all_body_stance_pools`], `sub_449800`), предмет в руке ([`Self::all_body_held_kinds`], `sub_548020`), играемое сейчас движение (ниже).
                    for (drawn, pools) in self.all_body_stance_pools() {
                        gpu.set_character_stance_pools_override(drawn, pools);
                    }
                    for (drawn, kind) in self.all_body_held_kinds() {
                        gpu.set_character_held_kind_override(drawn, kind);
                    }
                    // Четвёртое — играемое сейчас движение: поле записи ([`PlayingAction`], `[ДИЗ 0x448C8F]`), пересборка берёт его из реестра, как остальные.
                    // ВАРИАНТ клипа там же: у трупа это выбранный при смерти номер (`+0x160` оригинала), поэтому поза смерти переживает любое число пересборок; у живых `None` — вариант за инстансом.
                    for (drawn, action, since_clock, fixed_clip) in self.all_body_actions() {
                        gpu.restore_character_action_override(
                            drawn,
                            action,
                            since_clock,
                            fixed_clip,
                        );
                    }
                    self.gpu = Some(gpu);
                    // ...и четвёртое разовое: подсветка клеток. Её содержимое лежит в СОБРАННОМ
                    // уровне и отправляется только по флагу «изменилось», а у свежего уровня
                    // подсветки нет вовсе — без этой строки после пересборки пропадала бы дальность
                    // хода и нарисованный путь, ровно до следующего движения курсора.
                    self.grid_overlay_dirty = true;
                }
                Err(error) => {
                    self.gpu_failure(error, frame);
                    return;
                }
            }
        }
        // **`R4e`, пункт 10: скорость анимации доезжает до рендера СРАЗУ, а не со следующей
        // пересборкой.** До этой правки `GpuLevel::set_anispeed` звался только в ветке сборки выше,
        // и живое движение ползунка ([`Self::set_anispeed`], [`Self::refresh_live_settings`]) меняло
        // одну половину из двух: логика пересчитывала скорость шага сразу, рендер узнавал позже —
        // тело шагало с новой скоростью, а ноги перебирали со старой.
        //
        // Чинится не разовым пушем, а сообщением КАЖДЫЙ КАДР, и это ближе к оригиналу, чем пуш:
        // у движка `anispeed` вообще не состояние прохода, а два глобала (`dword_70C378`,
        // `dword_6F1EAC`), которые перечитывает каждый `Person`/`Vehicle` (`0x441FE4`, `0x4423B0`) и
        // каждая выборка клипа (`0x455933 mulss xmm0, [0x6f1eac]`). Стоит рядом с прочими
        // «содержимое кадра, а не разовый пуш» строками таблицы [`PlayingAction`], пункты 6–9.
        let anispeed = self.anispeed;
        if let Some(gpu) = self.gpu.as_mut() {
            gpu.set_anispeed(anispeed);
        }
        // CRITICAL FIX: the ONE authoritative refresh point -- see
        // `Self::cursor_pick_dirty`'s own doc for the full list of sites that can set it, and why
        // an earlier revision (recomputing only from `UiEvent::CursorPosition`) left `Self::cursor_pick`
        // stale under camera movement. Must run BEFORE `GridOverlayKey` is built below, so this
        // frame's overlay reflects whatever the pick refresh just found, not last frame's.
        self.refresh_cursor_pick_if_dirty();
        // M8 (A) ≙ `sub_4B84E0`: while the camera rides a bone, its pose is rebuilt here, from
        // the pose the population update left on that body.
        //
        // ⚠️ **One frame late, and deliberately so.** `SkinPass::update` runs inside
        // `GpuLevel::render` below, so what this reads is the pose of the PREVIOUS frame. Sampling
        // the clip a second time here to get today's would put the eye on a pose the body itself is
        // not drawn in -- the same trap `Instance::update_held` documents for the held prop.
        // Recorded in `oracle/KNOWN_DIVERGENCES.md`.
        if self.drive_person_camera() {
            self.cursor_pick_dirty = true;
        }
        // Recomputed only when the CURRENT key (`Self::overlay_anchor_hex` +
        // `Self::cursor_target_hex`) disagrees with whatever `Self::grid_overlay` was last cached
        // under -- see `GridOverlayKey`'s own doc for why this is a named key rather than an
        // ever-Some-after-the-first-call cache. A key miss also marks the overlay dirty: the
        // CONTENT changed, so the GPU needs the new content; since KDR-95 the layers are
        // drawn unconditionally (no visibility gate).
        let current_key = GridOverlayKey {
            anchor: self.overlay_anchor_hex(),
            cursor: self.cursor_target_hex(),
            // п.2-бис: ключ кэша слоя — живая ходьба (первая по старту); ходьб
            // несколько, но слой маршрута меняет только показанная (`path_shown`)
            // ходьба игрока, а она в бою одна.
            walk: self
                .active_movements
                .first()
                .map(|active| (active.index, active.body.hexes_traveled())),
        };
        if self.grid_overlay.as_ref().map(|(key, _)| *key) != Some(current_key) {
            self.grid_overlay = Some((current_key, self.grid_overlay_layers()));
            self.grid_overlay_dirty = true;
        }
        // b/M5.5c: read before `self.gpu` is borrowed mutably below (`Self::active_movement_transform`/
        // `Self::active_movement_action`/`Self::take_stopped_movement_action` all take `&self`/
        // `&mut self`, which would otherwise alias the `&mut self.gpu` borrow next). This point is
        // already past both early-return GPU-error paths above, so `Self::just_stopped_movement`
        // stays queued (not consumed, not lost) across any `render` call that returns before here --
        // the NEXT one that reaches this point still finds it and pushes the one `Action::Stay`
        // request a body that arrived needs.
        let character_pushes = self.take_character_pushes();
        // `sub_445B70`: тело, из глаз которого смотрят, не рисуется — и снимается оно ЗДЕСЬ,
        // потому что перевод «размещение → рисуемое» знает только сцена. Раньше индекс уходил в
        // рендер прямо из камеры, без перевода, и на карте с непропорциональными списками
        // (`china_town`) прятался посторонний, а собственная голова оставалась перед глазами.
        let hidden_character = self
            .camera
            .attached_body()
            .and_then(|index| self.drawn_body(index));
        // Built here for the same borrow reason as everything above -- `&mut self.gpu`
        // below holds a mutable borrow of `self` for the rest of the block. `&mut self` because
        // `apply_anchors` is incremental and records the size it was last applied at.
        // Пока играет сюжетный ролик, интерфейсного слоя НЕТ — есть один
        // непрозрачный лист плёнки на весь кадр (≡ рисующий своим кодом Bink оригинала,
        // `sub_46BCE0`). Снимается до borrow'а `&mut self` ниже, из поля оверлея.
        let film_frame = self.movie.as_mut().map(|film| film.render(ctx));
        let interface_overlay = match film_frame {
            // HiDPI: оба слоя в логическом холсте; умножение квадов — в ui_pass.
            Some(canvas) => movie_frame_ui(&canvas, ui_w, ui_h),
            None => self.interface_overlay(ui_w, ui_h),
        };
        // Читается вместе с оверлеем (борроу-чекер). Под плёнкой всегда занавес: кадр уровня под ней выбрасывается, как `sub_474CC0` выбрасывает свой.
        let curtain = self.movie.is_some() || self.forms.clears_the_frame(self.screens);
        // Спрайты живых событийных эффектов на этот кадр (снимок до заимствования GPU); симуляцию двигает `EffectManager::tick` в `Self::tick`.
        let mut event_sprites = self.effects.sprites_by_material(self.clock_seconds);
        event_sprites.extend(self.selection_ring_sprites());
        // Маркер летящей гранаты — тот же канал, что кольцо выше.
        event_sprites.extend(self.grenade_flight_sprites());
        // Матрицы анимируемых деталей (створок дверей) на кадр — снимок до `&mut self.gpu`.
        let door_part_pushes = self.door_part_pushes();
        // Матрицы ЛЕТЯЩИХ осколков стекла — тот же приём и оверрайд-канал, что у дверей.
        let shard_pushes = self.shard_pushes();
        // Модели лежащих предметов на кадр — до `&mut self.gpu` (построитель берёт `&mut self`: новые скины грузят ресурсы).
        let (scattered_kinds, scattered_items) = self.scattered_item_frame();
        // Белые контуры зон видимости (`sub_443FA0`) на кадр. Пустой список при выключенном гейте конусов (кнопка 9 отжата, `L` не держится) — легален: слот `purewhite` перестаёт рисоваться.
        let visibility_contours: Vec<ContourStroke> = self
            .visibility_cone_contours()
            .into_iter()
            .map(|cone| ContourStroke {
                points: cone.points,
            })
            .collect();
        // Туман войны: враги, которых отряд ещё не видел, считаются ДО мутабельного займа GPU; проход тел и теней читает одно множество ([`GpuLevel::set_unseen_characters`]).
        let fog_hidden = self.fog_hidden_characters();
        if let Some(gpu) = &mut self.gpu {
            // Пушится только при `Self::grid_overlay_dirty`; `GpuLevel::set_grid_overlay` лишь записывает содержимое, заливает и рисует следующий `GpuLevel::render`.
            if self.grid_overlay_dirty {
                // Слои меток рисуются ВСЕГДА: у оригинала ни клавиши, ни общего выключателя [ДИЗ] — все 10 мест `sub_547BB0` (вход в уровень/выделение/`PathShowDrv`), `joint` горит с загрузки карты.
                // Погашение path/front при чужой форме и наполнение каждого слоя — внутри [`Self::grid_overlay_layers`], послойно, как у оригинала.
                let layers = self
                    .grid_overlay
                    .as_ref()
                    .map(|(_, layers)| layers.clone())
                    .unwrap_or_default();
                gpu.set_grid_overlay(layers);
                self.grid_overlay_dirty = false;
            }
            // Конусы зон видимости заливаются КАЖДЫЙ кадр: своего кэш-ключа нет (тела ходят и поворачивают, гейт OR-ный); дедуп — `GridPass::update_contours` по содержимому.
            // [ДИЗ] `sub_56A420` тоже пересчитывает слой конусов каждый кадр из состояния клавиши и кнопки.
            gpu.set_visibility_contours(visibility_contours);
            // Всё «телесное» кадра — из одного места, `Self::take_character_pushes` (индексы уже в нумерации рисуемых тел).
            for (index, position, facing_degrees) in character_pushes.transforms {
                gpu.set_character_transform_override(index, position, facing_degrees);
            }
            // `sub_449800`: при приседании/вставании меняется вся строка матрицы клипов тела. `GpuLevel::render` применяет это ДО заказов действий: тело, присевшее и пошедшее в одном кадре, разрешает `Walk` по строке приседа.
            for (index, pools) in character_pushes.stance_pools {
                gpu.set_character_stance_pools_override(index, pools);
            }
            // Заказ действия несёт и ВЫБРАННЫЙ логикой вариант клипа (`+0x160` оригинала; тот же шов, что у клипа смерти): так заказанный клип восстанавливается и при пересборке ([`Self::all_body_actions`]).
            for (index, action, clip) in character_pushes.actions {
                gpu.set_character_action_clip_override(index, action, clip);
            }
            // ≙ `sub_548020`: проп в руке следует за АКТИВНЫМ предметом; запись только у изменившихся тел ([`Self::take_held_kind_changes`]).
            for (index, kind) in character_pushes.held_kinds {
                gpu.set_character_held_kind_override(index, kind);
            }
            gpu.set_hidden_character(hidden_character);
            // Туман войны: враги, которых отряд ещё не видел; КАЖДЫЙ кадр, как весь «телесный» пуш.
            gpu.set_unseen_characters(&fog_hidden);
            // Контракт «вызывающий кладёт, `render` заливает»; детали пушатся КАЖДЫЙ кадр: пересборка уровня роняет `GpuLevel`, и следующий кадр сам восстанавливает оверрайды.
            for (draw_index, model) in door_part_pushes {
                gpu.set_draw_model_override(draw_index, model);
            }
            // Осколки стекла: матрица меняется каждый кадр, пуш ежекадровый (пересборка восстанавливает их, как дверные).
            for (draw_index, model) in shard_pushes {
                gpu.set_draw_model_override(draw_index, model);
            }
            // Модели лежащих предметов — живое содержимое реестра дропа, список каждый кадр (подъём уходит из кадра тем же жестом, что из реестра).
            gpu.set_scattered_items(scattered_kinds, scattered_items);
            // HUD и панель сообщений поверх готового кадра: картинки и атласы грузятся при первой встрече и кэшируются по ключу, список квадов отправляется каждый кадр.
            // Спрайты эффектов тоже каждый кадр, а не по флагу: у эффекта каждый кадр другой, пустой список гасит закончившееся.
            gpu.set_event_effect_sprites(event_sprites);
            gpu.set_ui(interface_overlay);
            // `sub_474CC0` делает `Clear(dwColor = 0)`: при поднятом занавесе нарисованный миром кадр выбрасывается, фон чёрный.
            gpu.set_curtain(curtain);
            if let Err(error) = gpu.render(
                frame,
                &self.prepared,
                &self.camera,
                self.floor_visibility,
                self.clock_seconds,
                self.gamma,
            ) {
                self.gpu_failure(error, frame);
            }
        }
    }

    /// Системный курсор: прячется, когда игра рисует свой, и ЗАПИРАЕТСЯ на время жеста камеры (курсор порта собственный, [`Self::cursor_screen`]).
    ///
    /// Зачем `Captured`, а не `Hidden` + `SetCursorPos`: оригинал в ОКОННОМ режиме каждый кадр возвращает указатель на край окна — `sub_48DE70`
    /// ([ДИЗ] `0x48DE79` — гейт «не полный экран», `0x48DE96..0x48DEE8` — равенство курсора с `-1.0`/шириной/высотой, `0x48DF4E` — `SetCursorPos`).
    /// Это обход (`sub_48DE70`), не дизайн: в импортах образа нет `ClipCursor`, `SetCapture`, `ShowCursor` ([ДИЗ], полный обход директории импорта PE).
    /// ОТСТУПЛЕНИЕ: настоящий замок. `CursorMode::Captured` → `winit` `CursorGrabMode::Locked` (macOS: `CGAssociateMouseAndMouseCursorPosition(false)`): указатель не ездит,
    /// относительные счётчики (`DeviceEvent::MouseMotion`) идут. Путь через `Window::set_cursor_position` хуже (`winit 0.30.13`): на macOS это `CGWarpMouseCursorPosition` + `associate(true)`
    /// на каждый вызов (`platform_impl/macos/window_delegate.rs:1152`), а варп срабатывает, только когда свой курсор упёрся, — ОС-указатель успевает выйти за окно, и macOS перестаёт слать
    /// `NSEventType::MouseMoved` (`platform_impl/macos/app.rs:107`): относительное движение умирает посреди штриха.
    /// `Locked` есть на macOS, Wayland, X11; на Windows `skin_ui::SceneRuntime::apply_cursor` откатывается на `Confined` (`ClipCursor`). `SetCursorPos` порту не нужен нигде.
    ///
    /// ⛔⛔ Замок держится ТОЛЬКО пока зажата кнопка камеры. Запирание на весь уровень (`!cursor_table.is_empty()`) приклеивало курсор к центру: на macOS
    /// `CGAssociateMouseAndMouseCursorPosition(false)` оставляет приложению лишь `LeftMouseDragged`/`RightMouseDragged`, а свободное `MouseMoved` до окна не доходит.
    /// Замок совпадает с орбитой и перетаскиванием сцены; без кнопки указатель свободен, позицию своего курсора кладёт ОС (`UiEvent::CursorPosition`), стрелка спрятана (`CursorMode::Hidden`).
    /// Полоса краевого скролла достижима без замка: `x` доходит до `0` (порог `< 2.0`) и до `width - 1` (порог `> width - 3`).
    /// Теряется насыщение на `-1`/`W`: ОС останавливает указатель на пиксель раньше, полоса уже на пиксель.
    fn cursor_mode(&self) -> CursorMode {
        // Кнопка камеры зажата ⇒ орбита или перетаскивание: указатель под замок, движение приходит как `*MouseDragged`. Это же время заморозки позиции (`CMouse+0x64`).
        let camera_gesture = self.held_mouse_buttons.1 || self.held_mouse_buttons.2;
        if self.captured || camera_gesture {
            CursorMode::Captured
        } else if self.cursor_table.is_empty() {
            // Рисовать нечего — остаётся системная стрелка, иначе игрок без курсора вовсе.
            CursorMode::Released
        } else {
            CursorMode::Hidden
        }
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}

pub(in crate::level::scene) struct DiagnosticScene {
    pub(in crate::level::scene) assets: Rc<Assets>,
    pub(in crate::level::scene) message: String,
    /// Настройки сессии, чтобы возврат в главное меню ([`MenuScene::open`]) их не терял ([`GameScene::system_config`]).
    pub(in crate::level::scene) system_config: SystemConfig,
}

impl Scene for DiagnosticScene {
    fn on_event(&mut self, event: UiEvent, _ctx: &mut SceneCtx) -> SceneCmd {
        match event {
            UiEvent::Key {
                state: UiElementState::Pressed,
                ..
            }
            | UiEvent::MouseDown
            | UiEvent::MouseButton {
                state: UiElementState::Pressed,
                ..
            } => SceneCmd::Switch(SceneNode::Canvas(Box::new(MenuScene::open(
                self.assets.clone(),
                "MainMenu",
                self.system_config.clone(),
            )))),
            UiEvent::Close => SceneCmd::Quit,
            _ => SceneCmd::Continue,
        }
    }

    fn render(&mut self, ctx: &mut SceneCtx) -> Canvas {
        let mut canvas = Canvas::new(800, 600);
        ctx.text
            .draw_str(&mut canvas, 32, 48, "Level load error", 28.0, 0xFFFF_6060);
        for (line, text) in self.message.lines().enumerate() {
            ctx.text.draw_str(
                &mut canvas,
                32,
                96 + line as i32 * 24,
                text,
                16.0,
                0xFFFF_FFFF,
            );
        }
        ctx.text.draw_str(
            &mut canvas,
            32,
            560,
            "Back (any key or mouse button)",
            18.0,
            0xFFFF_FFFF,
        );
        canvas
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}

/// Кадр сюжетного ролика как интерфейсный слой: ОДИН непрозрачный quad на весь кадр окна с сохранением пропорций ([`VideoWidget::fit`]: ролики шипнуты и 4:3, и 2:1), поверх занавеса.
/// Текстура ЭФЕМЕРНАЯ ([`super::ui_pass::EPHEMERAL_KEY_PREFIX`]): контент свой каждый кадр, слот кеша один — иначе плеер застрял бы на первом кадре.
/// Не общий путь «CPU-канвас на GPU-сцену»: такой слой у уровня один — плёнка в [`GameScene::movie`].
pub(in crate::level::scene) fn movie_frame_ui(
    canvas: &Canvas,
    width: u32,
    height: u32,
) -> crate::level::ui::UiFrame {
    let mut rgba = Vec::with_capacity(canvas.px.len() * 4);
    for &argb in &canvas.px {
        rgba.extend_from_slice(&[
            (argb >> 16) as u8,
            (argb >> 8) as u8,
            argb as u8,
            (argb >> 24) as u8,
        ]);
    }
    let Ok(image) = DecodedTexture::new(canvas.w, canvas.h, rgba) else {
        return crate::level::ui::UiFrame::default();
    };
    let (x, y, w, h) = skin_ui::scene::VideoWidget::fit(true, width, height, canvas.w, canvas.h);
    crate::level::ui::UiFrame {
        textures: vec![crate::level::ui::UiTexture {
            key: format!("{}movie-frame", crate::level::ui_pass::EPHEMERAL_KEY_PREFIX),
            image: Arc::new(image),
        }],
        quads: vec![crate::level::ui::UiQuad {
            texture: 0,
            dst: [x as i32, y as i32, (x + w) as i32, (y + h) as i32],
            src: [0, 0, canvas.w as i32, canvas.h as i32],
            color: [1.0, 1.0, 1.0, 1.0],
            blend: crate::level::ui::UiBlend::Picture,
        }],
    }
}

pub(in crate::level::scene) fn clear_error_frame(frame: &mut GpuFrame<'_>) {
    let _pass = frame
        .encoder
        .begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("level GPU error clear"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: frame.color,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: 0.65,
                        g: 0.0,
                        b: 0.0,
                        a: 1.0,
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            occlusion_query_set: None,
            timestamp_writes: None,
        });
}
