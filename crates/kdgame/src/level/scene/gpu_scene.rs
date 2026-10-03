//! Реализация `GpuScene` для `GameScene` (тик, события, отрисовка) и диагностическая сцена.

use crate::level::scene::*;

impl GpuScene for GameScene {
    fn tick(&mut self, dt: Duration, ctx: &mut SceneCtx) -> SceneCmd {
        // Телеметрия headless-прогона: номер тика растёт на КАЖДЫЙ кадр логики, до всяких
        // ранних выходов, чтобы события и снимки имели монотонную ось времени.
        self.trace_tick += 1;
        if let Some(error) = self.gpu_error.take() {
            self.captured = false;
            return SceneCmd::Switch(Self::diagnostic_node(
                self.assets.clone(),
                format!("level {:?} GPU error: {error}", self.level_name),
                self.system_config.clone(),
            ));
        }
        // ≙ ветка вложенного цикла `sub_46BCE0`: пока сюжетный ролик на экране,
        // кадровая функция уровня НЕ ВЫПОЛНЯЕТСЯ ВОВСЕ — ни камеры, ни часов, ни эффектов,
        // ни кольца ходов, ни насоса очереди актов (у оригинала цикл игрока живёт внутри
        // start-вызова акта и управление не выпускает). Тикается ТОЛЬКО плёнка; доиграла —
        // оверлей снимается, тема уровня возвращается, и ЭТОТ ЖЕ кадр живёт обычной
        // веткой: акт фильма своим следующим update исполнит хвост (смену карты), и та
        // поедет только теперь. Стоит ВЫШЕ ветки флага конца игры сознательно: плёнка
        // (`movie(add_final)`) поднимается ДО `wingame`, и замереть на её время должен
        // весь уровень, а не только его живая часть.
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
        // Приоритет 1: настройки, изменённые внутриигровым меню, доезжают до ЭТОГО уровня.
        //
        // ⛔ Стоит ВЫШЕ паузы (`self.options.is_some()` ниже) сознательно, и это не мелочь: пока
        // игрок тянет ползунок гаммы, меню открыто, то есть уровень стоит — а ползунок обязан
        // светлеть картинку прямо во время таскания, потому что в оригинале гамма-рампа
        // (`sub_4ACDA0`) грузится в железо на каждом изменении виджета. Ниже паузы этот вызов
        // означал бы «настройка применяется, только когда меню закрыли».
        self.refresh_live_settings();
        // ≙ ветка ФЛАГА конца игры в `sub_46B900` (`[ДИЗ 0x46bb16: cmp dword
        // [eax+0x44], 0 … 0x46bb1c: call 0x5c37f0; 0x46bb21: test al,al; jne 0x46bb2c]`): флаг
        // поднят — кадровая функция уровня `sub_402CF0` не зовётся ВОВСЕ, при любом состоянии
        // окна. Ни ввода, ни камеры, ни логики хода, ни часов; остаётся рендер, звуковое
        // кадроочищение и тик скриптовой очереди (та же ветка тикает скрипт, когда очередь
        // непуста, `[ДИЗ 0x46bb2c: call 0x5c2060; 0x46bb33: je; 0x46bb35: call 0x5c2750]`).
        // Отсюда же поведение `cancel` режима 2: окно закрылось, а заморозка осталась — флаг
        // читается заново КАЖДЫЙ кадр независимо от окна. Стоит ВЫШЕ паузы меню и выше камеры
        // сознательно: у оригинала мёртв ВСЁ, что жило в `sub_402CF0`, включая камеру, —
        // в отличие от паузы меню ниже, чей документ называет свою причину держать камеру живой.
        if self.game_ended.is_some() {
            self.pump_campaign(dt.as_secs_f32());
            self.update_listener();
            self.sound.reap();
            // Победный снос исполняется ЗДЕСЬ, а не только в хвосте ниже: ветка флага не
            // доходит до хвоста тика, а `wingame` зовёт `end_game` изнутри `pump_campaign`
            // этой самой ветки.
            if let Some(command) = self.serve_pending_shell_menu() {
                return command;
            }
            return SceneCmd::Redraw;
        }
        let pose_before = self.camera.pose();
        self.drive_camera_input(dt.as_secs_f32());
        // Полёт выдвижения ленты (`sub_467620`, 144.96 px/s) и hover-скролл левых
        // стрелок (код `4` в `sub_465BD0`). Стоят сразу за вводом камеры: курсор этого кадра
        // уже известен.
        self.message_drawer_tick(dt.as_secs_f32());
        self.message_arrow_tick(dt.as_secs_f32());
        // M8 (camera block, A2): one frame of the focus flight -- `Cameraman::MoveTo`'s own
        // 0.2 s, the live-run complaint «слишком быстро -- в ориге это плавно». Runs AFTER
        // `Camera::update` because a player touching `WASDQE` this frame has already cancelled the
        // flight by then, and a cancelled flight must not get one last frame of travel.
        self.camera.advance_flight(dt.as_secs_f32());
        // A6: the level's opening camera move, made once, on the first frame that has a squad to
        // move to. See `Self::squad_introduced` for why this is a hypothesis and what it replaced.
        if !self.squad_introduced {
            if let Some(position) = self.focus_subject_position() {
                self.center_camera_on_body(position);
                self.squad_introduced = true;
            }
        }
        // ...and A4/A5: re-aim the orbit at what the view is on, then keep the view inside the map.
        self.settle_camera();
        if self.camera.pose() != pose_before {
            // CRITICAL FIX: `WASDQE` moving the camera invalidates `Self::cursor_pick` just
            // as much as the cursor itself moving does -- see `Self::cursor_pick_dirty`'s own doc
            // for why an earlier revision (dirtying only from `UiEvent::CursorPosition`) left the
            // overlay's `path` aimed at a hex the camera had long since moved away from.
            self.cursor_pick_dirty = true;
        }
        // Real elapsed time advances the level clock every tick, mirroring the original's
        // own per-frame `dword_70D960 += elapsed seconds` accumulator (recon
        // `ANIMATION-AND-COLOR.md`'s Q1). `set_clock_seconds` overrides this for deterministic
        // tests/captures.
        // B3 ≙ `FormMgr::pump` (`sub_54F6E0`): while a form is PENDING -- and the in-game menu
        // is one -- the branch that ticks the game form (`cur->vt[2](out)`, `sub_569F30` for
        // `GameFormImp`) is not taken at all, and `0` goes back up as "the turn is not finished".
        // Everything below this point is that call's work: the clock, the effects, the three
        // activities, the camera take and the turn ring. **That is the pause.**
        //
        // ⚠️ Two deliberate departures, both stated rather than hidden:
        // * the camera keeps running (it is driven ABOVE this point). In the original the camera
        //   is driven from inside `sub_569F30` too, so it freezes with everything else; here the
        //   world under the 471×420 frame stays live, which recon confirms is what the player sees
        //   anyway (`OptionsScreen` has no render slot of its own and never clears the frame).
        // * `update_listener`/`sound.reap` also keep running, for the same reason the recon gives
        //   for sound not being muted on this path at all: none of `sub_522510`/`sub_522520`/
        //   `sub_522560` is called when the menu opens, unlike the hidden-movement curtain.
        if self.options.is_some() {
            self.update_listener();
            self.sound.reap();
            return SceneCmd::Redraw;
        }
        self.clock_seconds += dt.as_secs_f32();
        // Лифты везут пассажиров — сразу за часами, на той же оси
        // времени, на которой едет фаза платформы (`doors::Door::phase_at`).
        self.carry_lift_riders();
        // Блок D ≙ `EffectManager::tick` (`0x4A2490`), которого зовёт кадровый апдейт
        // `sub_403810` — соседняя строка там `sub_4A8440("level.tick")`. Два прохода: слот 1
        // каждому живому эффекту, затем удаление тех, чей слот 4 сказал «закончил».
        // Ровно здесь, на тех же часах, на которых уже живут анимация, halo и статические
        // партикли: капчур, пиннящий часы, получает те же эффекты.
        // **U8** ≙ `sub_4210E0` (`0x4210E0`), `PoLGameLevel` слот 3: случайные источники звука
        // карты. Место снято с кадрового обновления `[ПСК 0x403810]`: там `sub_403F60()` даёт
        // мир, слот 32 мира — текущий уровень, `уровень->vt[12]` (слот 3) зовётся с
        // `dword_70D960`, и ЛИШЬ НИЖЕ в том же блоке идёт `sub_4A2490` — тик менеджера эффектов,
        // то есть строка под этой. Порядок сохранён.
        self.sounds.tick(self.clock_seconds, &mut self.sound);
        self.effects.tick(self.clock_seconds);
        // Полёт осколков стекла и обломков — [ДИЗ] тики `sub_4D1570`/`sub_4EF230`,
        // которые у оригинала зовёт тот же кадровый `EffectManager::tick` (оба класса —
        // эффекты менеджера, у порта геометрия живёт в слепке уровня, поэтому шаг — рядом).
        self.advance_destruction(dt.as_secs_f32());
        // b: the one active walker, if any, advances on the same real-time `dt` the camera
        // just did.
        self.advance_active_movement(dt.as_secs_f32());
        // And the one body turning on the spot, on the same clock -- `RotateActivity`.
        self.advance_active_rotation(dt.as_secs_f32());
        // M13 (P1-16): ...and the one body SHOOTING -- `ShootActivity`, ticked here for the same
        // reason the other two are: in the original all three sit in the node's slot `+0x10` and
        // `sub_5B8750` ticks whatever is there, once per frame, without caring which class it is.
        self.advance_active_shot(dt.as_secs_f32());
        // ...and every FLYING GRENADE -- `sub_5BC8F0`, slot 1 of `ThrowActivity`. It
        // lives beside the three node activities for the same reason: an object ticked once per
        // frame that answers for itself whether it is still playing.
        self.advance_active_throw(dt.as_secs_f32());
        // Событийная жизнь списка значков замеченных врагов — пополнение
        // («враг вошёл в поле зрения отряда сам, без ходьбы») и честные вычитания
        // (смерть/исчезновение, потеря враждебности). После тика активностей: замеченным
        // считается тот, кто виден УЖЕ ЭТОГО кадра.
        self.observe_squad_sight();
        // Блок E ≙ `AIUtilsDetail::EntityTake::Update` (`sub_52AA30`), which `Cameraman` ticks
        // with slot 1 every frame: while a watched activity runs, re-issue `LookAt(body + z 1.0,
        // 0.2)` once every 0.2 s. AFTER the three activity ticks, so it aims at where the body got
        // to THIS frame -- see `Self::advance_camera_take`'s own doc.
        self.advance_camera_take();
        // One frame of `sub_557150`'s turn driver, exactly where the original runs it -- slot
        // 3 of `UsualLogicFrame`'s vtable (`sub_510280`) drives it once per frame, not on a key.
        // ≙ `sub_510260` — ВЫБОР, а не сумма: `[ДИЗ 0x510260..0x510275]
        // call 0x5c2060; test al,al; jne 0x5c2750` — непустая очередь актов тикает СКРИПТ
        // (`sub_5C2750`), иначе кадр логики хода (`dword_70F5B0->vt[3]` = `sub_510280`, где
        // живёт драйвер кольца). Пока кампания играет катсцену (в том числе сцену смерти
        // героя и реплики — их держит очередь), кольцо ходов не тикает вовсе; `pump_campaign`
        // ниже остаётся каждый кадр — он и есть та самая ветка скрипта. Sentinel-кадр загрузки
        // (`Self::load`) зовёт `pump_turn_ring` НАПРЯМУЮ и гейта не проходит — это собственный
        // шов загрузки порта, его док описывает разницу с оригиналом отдельно.
        let campaign_busy =
            crate::logic::pol::runtime::peek(|campaign| !campaign.queue().is_empty())
                .unwrap_or(false);
        if !campaign_busy {
            self.pump_turn_ring();
            // ≙ хвост `sub_510280`: тик плеера музыки живёт в том же кадровом
            // вызове, что драйвер кольца ходов (`sub_557150`), и так же не тикает, пока
            // кампания играет катсцену (гейт `sub_510260` выше). Часы те же — игровые.
            // Запрос играет через `muffle`; без устройства решение остаётся в
            // [`Self::debug_theme`].
            if let Some(cue) = self.music.tick(
                self.clock_seconds,
                self.combat_mode,
                self.effective_seen_danger(),
            ) {
                self.play_theme_cue(&cue);
            }
        }
        // A5: one frame of the campaign's act scheduler (`sub_5C27D0`). BELOW the turn driver, so
        // that a `strigger` woken by this frame's `on_start_turn` has its act on the queue before
        // the scheduler looks at the head -- otherwise every scripted reaction to a turn would start
        // a frame late. Inside the pause guard above, like every other piece of level logic: the
        // original's clock (`dword_70D960`) stops advancing while `byte_70D970` is up.
        self.pump_campaign(dt.as_secs_f32());
        // **L8** ≙ `sub_4885F0`, слот 5 стратегии `console`: кадровый шаг набора текста и
        // мигание курсора. Стоит в тике, а не в отрисовке: это ход ВРЕМЕНИ, а кадр только
        // показывает результат ([`crate::logic::say::SayWindow::advance_typing`]).
        let now = self.clock_seconds;
        if let Some(window) = self.say_window.as_mut() {
            window.advance_typing(now);
        }
        // E4: за болтовнёй (окном без акта-хозяина) прибирает кадр, и обязательно ПОСЛЕ
        // `pump_campaign`: за репликой акта приходит сам акт, и делать это дважды нельзя.
        self.settle_unowned_line();
        // The audio engine's own frame: the listener follows the camera, and the emitters parked
        // by the one-shots this frame's events raised are released once their voices are done.
        self.update_listener();
        self.sound.reap();
        // ≙ насос `sub_44A6A0`: очередь реплик отряда — единственная, где следующая ждёт, пока
        // доиграет предыдущая. Рядом с `reap`, потому что это тот же кадровый шаг звука.
        self.sound.pump_voice_queue();
        // W4a ≙ тикер пула болтовни `sub_44A570` — соседняя строка оригинала: тоже кадровый
        // шаг звука, но ПЕРИОДИЧЕСКИЙ (дедлайн `*(this+17)`), а не последовательный. Пул
        // заводится швом `SoundBridge::set_cycled_chatter`; пока живой наполнятор не снят
        // (UNRESOLVED-3), тик без пула — тихий no-op.
        self.sound.pump_cycled_chatter(now);
        // ≙ `sub_583630`: ствол нужного калибра оказался в активной руке — тело говорит об этом
        // один раз. Рядом с очередью по той же причине: это кадровый шаг звука.
        self.check_weapon_voices();
        // Исполнить отложенную смену сцены на форму меню ([`Self::pending_shell_menu`]), если
        // она запрошена: `wingame` попросил уход на `off_6F28AC` = `CreditsMenu`
        // ([`Self::end_game`]), но изнутри тика очереди сменить сцену нельзя — contract §6.
        // Второй потребитель контракта, рядом с `pending_level_change` ниже.
        if let Some(command) = self.serve_pending_shell_menu() {
            return command;
        }
        // C4 (contract §6): `level(X)` asked for a map change while the act queue was running on
        // THIS scene, so the request was parked (`Self::pending_level_change`) and is served here,
        // at the very end of the frame, where a scene is allowed to replace itself. `take()`, so a
        // destination that fails to load is not retried every frame for ever.
        if let Some(destination) = self.pending_level_change.take() {
            return self.go_to_named_level(&destination, ctx.present.as_deref_mut());
        }
        // Победный снос уровня — второй потребитель контракта §6, рядом с
        // `pending_level_change`. `wingame` попросил уход на `off_6F28AC` = `CreditsMenu`
        // ([`Self::end_game`]), но изнутри тика очереди сменить сцену нельзя — исполняем здесь.
        if let Some(command) = self.serve_pending_shell_menu() {
            return command;
        }
        SceneCmd::Redraw
    }

    /// F5 — **the original's whole keyboard, in one table**, recovered by disassembling
    /// `GameFormDetail::UsualInputManager::update` (`sub_56A420`) over all 56 bytes of key state it
    /// touches. This is the reference the arms below are
    /// checked against; anything not in it is an addition of this port and is labelled as one.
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
    /// ⚠️ The `Num −`/`Num +` row said "one floor down / up" until the F5 review. That is
    /// `recon-keyboard-bindings.md` §2.2's gloss and it is the [ВЫВ] half of that row's tag; the
    /// earlier and far more specific `docs/audit/m8/recon-screens.md` §4.5 + §5.3 places both
    /// functions inside `GameScreen::MessageWindow`. See [`Self::run_hud_action`]'s
    /// `ExpandMessages`/`CollapseMessages` arms for the full argument. **The original has no
    /// floor key at all.**
    ///
    /// # What this port deliberately does NOT have
    ///
    /// * `F5` / `F9` — there is no save system to quick-save into.
    /// * Numpad `−`/`+` — 2026-09-23: NOW BOUND (they walk the pane's extent, exactly the
    ///   `sub_464BA0`/`sub_4647A0` pair of `sub_56A420`). The old note — "the port draws the
    ///   pane in one piece with nothing off-screen to scroll to" — described the pane before it
    ///   grew its drawer steps this revision.
    /// * Ctrl+digit / Alt+digit — `sub_56B830` and `sub_56B990` are not worked out, and a key
    ///   bound to a guess is worse than an unbound one.
    /// * `Tab` — WHICH of the two overlays `sub_547CC0(0/1)` selects is not proved, and this
    ///   port's held-`L` already drives the one overlay it has.
    /// * `C` — `sub_56AE20` is UNRESOLVED (`recon-keyboard-bindings.md` §5.2: it enters some form
    ///   mode `2` and nobody has worked out which).
    ///
    /// # Why this port's extra letters take no seat from the original
    ///
    /// [ДИЗ] The game form handles **no** key on `A D F G H K O P Q U V X Y Z` at all — the
    /// exhaustive pass over the 56 state bytes (`recon-keyboard-bindings.md` §2.1) finds no reader
    /// for any of them in the "pressed this frame" array. So `P`, `V`, `Z`, `K` and `F` below sit
    /// on ground the original leaves empty. They are still ADDITIONS of this port, and each is
    /// named as one where it is handled; `H` (`gs_tip_special` «Взломать (Заж. H)») and `G` (the
    /// `swap` modifier) are the modifier keys the tips name, and they are read from the HELD array,
    /// which that list does not cover.
    ///
    /// ⚠️ **`T` is not one of those letters** — a claim this doc made until the F5 review. §2.1
    /// gives `T` (DIK `0x14`) its own row: `sub_56AE20`. What makes the key free for this port is
    /// something else, and it is [ДАН], not [ДИЗ]: that row fires only under
    /// `alternate-sit-key == 1`, the flag `sub_55D7B0` sets from `scripts/version.txt` — and no
    /// such file ships. Checked across all eight `.pak`s, the unpacked tree and the stock install;
    /// so `byte_710BF0` stays zero and the whole `alternate-sit-key == 1` column is dead BY DATA.
    /// (Same reason `C` = `sub_56AE20` rather than crouch, and `,`/`/` are not swapped.) The recon
    /// itself left this open as UNRESOLVED-1; the data answer closes it.
    fn on_event(&mut self, event: UiEvent, ctx: &mut SceneCtx) -> SceneCmd {
        // Пока играет сюжетный ролик, ввод читает ТОЛЬКО он — та же политика
        // TD-V01 (Space — следующий клип, Esc — вся очередь, мышь — клип), что у
        // загрузочных плёнок. Стоит ВЫШЕ защёлок кнопок/клавиш сознательно: вложенный
        // цикл оригинала управление уровню не выпускает, и защёлкнутое под плёнкой
        // нажатие не должно выстрелить в уровень после её конца.
        if let Some(film) = self.movie.as_mut() {
            return film.on_event(event, ctx);
        }
        // M8 (camera block): every button edge is latched for `sub_402CF0`'s own gestures BEFORE
        // the match below decides what else the click means -- the camera's gestures and the
        // tactical click are two readings of the same event, not competing ones. Same reasoning
        // `PressedKeys::shift` records: one place to get right, and one place
        // (`UiEvent::Focused(false)`) to clear.
        if let UiEvent::MouseButton { state, button } = &event {
            let pressed = *state == UiElementState::Pressed;
            match button {
                UiMouseButton::Left => self.held_mouse_buttons.0 = pressed,
                UiMouseButton::Right => self.held_mouse_buttons.1 = pressed,
                UiMouseButton::Middle => self.held_mouse_buttons.2 = pressed,
                _ => {}
            }
        }
        // ⛔ **Клавиши-состояния защёлкиваются ЗДЕСЬ, выше оверлеев** — по той же причине, что и
        // кнопки мыши строкой выше, и это правка живого дефекта, а не перестановка ради красоты.
        //
        // Замер (тест `a_shift_release_under_the_exit_question_does_not_stick`): игрок держит
        // `Shift`, жмёт `Enter` на стыке, отпускает `Shift` — и отпускание съедает модальный вопрос
        // (`Self::pump_exit_question`'s `_ => Some(SceneCmd::Continue)`), потому что раньше защёлка
        // стояла НИЖЕ него. Флаг оставался `true` после закрытия вопроса: стрелки продолжали
        // вращать камеру вместо панорамы, а `Shift`+колесо меняло скорость вместо зума. То же
        // окно даёт и меню (`Self::pump_ingame_menu`).
        //
        // В оригинале такого окна нет по устройству: `sub_56A420` читает `byte_70DC88[DIK]` —
        // массив, который DirectInput держит актуальным независимо от того, какая форма сейчас
        // PENDING. Порт восстанавливает массив из событий, значит и собирать его обязан там же,
        // где устройство: до всякой формы.
        if let UiEvent::Key { code, state, .. } = &event {
            let pressed = *state == UiElementState::Pressed;
            self.pressed.set(*code, pressed);
            // M8 block 5: the five modifier keys the original reads out of the HELD array.
            // `repeat` is deliberately ignored: "is the key down" has no notion of auto-repeat.
            match code {
                KeyCode::AltLeft | KeyCode::AltRight => self.held_keys.alt = pressed,
                // Cmd — второй физический источник use_ (см. `HeldKeys::logo`): на macOS
                // владелец привык к Cmd+клику из Wine-запусков оригинала, где mac-драйвер
                // доставляет Cmd как VK_MENU. Alt остаётся родным модификатором (sub_56DCE0).
                KeyCode::SuperLeft | KeyCode::SuperRight => self.held_keys.logo = pressed,
                KeyCode::ControlLeft | KeyCode::ControlRight => self.held_keys.ctrl = pressed,
                KeyCode::ShiftLeft | KeyCode::ShiftRight => self.held_keys.shift = pressed,
                KeyCode::KeyH => self.held_keys.hack = pressed,
                KeyCode::KeyG => self.held_keys.swap = pressed,
                _ => {}
            }
        }
        // **L3б, вторая попытка** (живой прогон 2026-08-19: «после перехода на `china_town`
        // по-прежнему нельзя ходить, в лог сыплется „поворот курсором“»).
        //
        // `Shift` у порта собирался ТОЛЬКО из рёбер «нажал/отпустил», а `Rotate` выбирается им и
        // ничем иным (`[ДИЗ]` `sub_56DCB0`: `byte_70DCB2` / `byte_70DCBE`, никаких других
        // источников). Любое потерянное отпускание — `Cmd`+`Tab`, системная комбинация, окно
        // поверх — оставляло флаг взведённым навсегда, и каждый клик по карте становился поворотом.
        // Первая правка чистила флаг по потере фокуса; этого не хватило.
        //
        // ⛔ Причина глубже, и она структурная: **у оригинала нет рёбер.** `sub_56A420` каждый кадр
        // ЧИТАЕТ массив `byte_70DC88[DIK]`, который DirectInput держит актуальным сам. Точный
        // аналог этого массива на winit — `WindowEvent::ModifiersChanged`, где приходит ПОЛНОЕ
        // текущее состояние модификаторов, в том числе при возврате фокуса. Здесь оно и берётся:
        // рёбра выше остаются (буквы `H`/`G` таким событием не приходят), но три модификатора
        // сверху перезаписываются состоянием платформы.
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
            // Тот же второй источник use_, что и у рёбер выше: полный стейт платформы —
            // единственный источник, который не протухает при возврате фокуса.
            self.held_keys.logo = *logo;
            // `Self::pressed` держит ту же защёлку `Shift` для камеры (`PressedKeys::shift`), и
            // расходиться им нельзя: стрелки и колесо спрашивают именно её.
            self.pressed.shift = *shift;
        }
        // **Собственный курсор порта** ≙ `CMouse::poll`, и он стоит ВЫШЕ оверлеев намеренно: в
        // оригинале устройство опрашивается ниже формы, поэтому курсор ходит и под открытым
        // диалогом — иначе кнопки «да/нет» модального вопроса стали бы недостижимы, как только
        // указатель ОС перестанет быть источником позиции.
        //
        // Два потребителя одного и того же произведения `счётчик * чувствительность` ([ДИЗ]
        // `0x4AD1B7`, `xmm1`): кадровая дельта камеры (`CMouse+0x18`, `0x4AD1BF`) и позиция
        // курсора (`CMouse+0x10`, `0x4AD1F3`). Дельта КАМЕРЫ, в отличие от позиции, под
        // оверлеем не копится: пока форма PENDING, `sub_54F6E0` игровую форму не тикает вовсе,
        // и до этой правки её съедал `Self::pump_ingame_menu` — поведение сохранено дословно.
        if let UiEvent::RelativeMouseMotion { delta } = event {
            let (x, y) = delta;
            if x.is_finite() && y.is_finite() {
                let overlay = self.options.is_some();
                if self.captured {
                    if !overlay {
                        // Блок E: the player is holding the camera -- `Self::suspend_camera_take`.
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
        // Под флагом конца игры менеджер ввода уровня не тикается вовсе —
        // `sub_402CF0` мёртв ([`GpuScene::tick`]'s flag branch). Всё, что не событие ОКНА,
        // глотается: ни клавиша, ни клик, ни `Esc`-каскад не доходят до мира. Окно режима 2
        // уже обслужено насосом выше; после `cancel` (окна нет) этот же гейт держит ввод
        // замершего уровня — как ветка флага `sub_46B900` держит его без всякого окна.
        //
        // События окна пропускаются к своим веткам ниже (`Focused(false)` там снимает залипшие
        // защёлки — у порта массив held-клавиш строится из событий, у оригинала его держит
        // DirectInput; `Close` там `Quit`; `CursorPosition` ведёт собственный курсор, который
        // ходит и под диалогами — см. его док).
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
        // «Вы действительно хотите выйти на уровень %s?» — тот же модальный слой, что и вопрос
        // меню, но со своим `да`. Стоит НИЖЕ меню: меню открывается поверх всего, а этот вопрос
        // задаётся только когда меню закрыто (`Self::request_end_turn` вызывается из мира).
        if self.exit_question.is_some() {
            if let Some(command) = self.pump_exit_question(&event, ctx.present.as_deref_mut()) {
                return command;
            }
        }
        // V1b: «Взять %s в команду?». Тот же модальный слой; стоит рядом с вопросом выхода, а не
        // внутри него, потому что «да» у них разные — см. [`Self::recruit_question`].
        if self.recruit_question.is_some() {
            if let Some(command) = self.pump_recruit_question(&event) {
                return command;
            }
        }
        // N5: «Вы желаете отдать предметы?». Тот же модальный слой и тот же ответ-в-поле, что у
        // вербовки; забирает ответ кампания в своём следующем кадре.
        if self.bring_question.is_some() {
            if let Some(command) = self.pump_bring_question(&event) {
                return command;
            }
        }
        // п.30 аудита (§D): «Вы действительно хотите уволить %s?» — тот же модальный слой;
        // стоит рядом с вербовкой (экран героя, из которого его подняли, уже закрыт для
        // ввода самим вопросом).
        if self.dismiss_question.is_some() {
            if let Some(command) = self.pump_dismiss_question(&event) {
                return command;
            }
        }
        // Модальное описание флага поверх журнала — `sub_45DCF0` крутит свой
        // модальный цикл и выпускает ввод только через ok/четыре клавиши. Насос стоит
        // ВЫШЕ журнала, иначе Esc закрыл бы журнал из-под окна.
        if self.flag_desc.is_some() {
            if let Some(command) = self.pump_flag_desc(&event) {
                return command;
            }
        }
        // Вопрос удаления дневника — свой модальный слой (см.
        // [`Self::journal_question`]), и клавиатура редактора — `sub_471CC0`: Esc
        // отменяет РЕДАКТОР (а не журнал), «J не работает как команда при вводе текста» —
        // буквы печатаются.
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
                // ⛔ `Self::pressed` и `Self::held_keys` защёлкиваются ВЫШЕ, до модальных
                // оверлеев — иначе отпускание, съеденное вопросом или меню, оставляет модификатор
                // залипшим навсегда. Здесь их защёлкивать НЕЛЬЗЯ: до сюда доходит не всякое
                // событие клавиши.
                // M8 block 4, part C ≙ `GameFormDetail::UsualInputManager::update`
                // (`sub_56A420`, `0x56A420`) -- the ORIGINAL's keyboard, replacing the temporary
                // letters this port had invented for eight milestones.
                //
                // The binding table is recovered twice over, and the two readings agree:
                // `sub_56A420` indexes `byte_70DB88[256]` (pressed this frame) and
                // `byte_70DC88[256]` (held) by DIK scan code, and `Scripts/Logic/str_res.txt`
                // prints the same keys on the panel buttons in Russian
                // (`gs_tip_run` «Бежать (R)», `gs_tip_sit` «Сидеть (S)», `gs_tip_reload`
                // «Перезарядить (E)», `gs_tip_roof` «Крыши (Home)», `gs_tip_backpack` «Рюкзак (B)»,
                // `gs_tip_end_turn` «Передать ход (Enter)», `gs_tip_journal` «Журнал (J)»,
                // `gs_tip_visibility` «Зоны видимости (Заж. L)», `gs_tip_use` «Использовать
                // (заж. Alt)», `gs_tip_weapon` «Оружие в руках (заж. Ctrl)»). Full table:
                //
                // ⚠️ F5: `gs_tip_backpack` «Рюкзак (B)» is the TIP of widget 13, and it named this
                // port's bug rather than the original's behaviour. The code under both the tip and
                // the key is `sub_56B780`, which flips the storage's `+72` and opens nothing; the
                // «рюкзак» in the tip is the group that flag switches the active item over to
                // (group 8 = the backpack plus everything worn), not a screen. The inventory has
                // no panel button at all -- only `I` (DIK 0x17, `sub_56B270` -> `sub_550850`).
                //
                // `alternate-sit-key` (`sub_55D7B0`, `scripts/version.txt`) would swap `S`↔`C` and
                // `/`↔`,`; the shipped data has no such file, so the default column is what runs
                // and the flag is not modelled.

                // ⛔ `L` (DIK 0x26) здесь НЕ обрабатывается — и это чтение оригинала, а не
                // пробел: [ДИЗ] пролог `sub_56A420` складывает удержание L (`0x70DC88+0x26`)
                // с липким битом кнопки 9 (`GameForm+40` бит 2) и каждый кадр пишет
                // `sub_547CC0(0, …)` — флаг БЕЛЫХ КОНТУРОВ ОБЗОРА: слот 22 сущности
                // (`sub_443FA0`) строит дугу поля зрения `sinf/cosf` материалом
                // `purewhite` («Зоны видимости (Заж. L)», str_res:297). К тактическим
                // слоям-меткам («сетка хексов») L отношения не имеет — у тех клавиши нет
                // вообще (`docs/audit/kdr95-grid-vs-visibility-zones.md` §1–4).
                //
                // ⛔ Привязывала к L слой меток (hold, старт «выключен») — регресс:
                // сетка исчезала из игры, показываясь только при зажатой L (рапорт
                // владельца). KDR-95 развязала: слои рисуются всегда.
                // hold-половина вернулась НА КОНУСЫ — `L` защёлкивается как
                // клавиша-состояние в [`PressedKeys::l`] ещё в прологе `on_event` (выше
                // оверлеев, как DirectInput-массив оригинала), а не командой здесь;
                // рисование — [`Self::visibility_cone_contours`], липкая половина —
                // [`Self::visibility_zones_sticky`].

                // E1: пока висит реплика, четыре клавиши закрывают ЕЁ и никуда дальше не идут.
                // `[ПСК]` `sub_45F6F0` гасит сработавший флаг, поэтому нажатие «съедается»: иначе
                // `Пробел` увёл бы камеру, а `Enter` сдал бы ход прямо из-под окна.
                //
                // Стоит ПЕРЕД веткой `Esc` ниже и перед «при открытом экране клавиши мира мертвы»:
                // `DialogScreen` — не обычный экран, его снимает акт, а не игрок
                // ([`Self::handle_screen_widget`]).
                if pressed && self.say_window.is_some() {
                    if let Some(dik) = Self::say_closing_key(code) {
                        eprintln!(
                            "kdr level {}: реплика закрыта клавишей DIK {dik:#04x}",
                            self.level_name
                        );
                        self.close_say_window();
                        return SceneCmd::Redraw;
                    }
                    // Всё остальное под открытым окном не делает ничего.
                    return SceneCmd::Continue;
                }

                // `Esc`: an open screen closes first, then a selection is dropped, then the mouse
                // is released, and only a fourth press leaves the level. `is_tip_back` is
                // «Закрыть (Esc)», so the screen is the original's own first step.
                if pressed && code == KeyCode::Escape {
                    // M8 block 9: the hidden-movement curtain is NOT one of them. Nothing in the
                    // original can close it -- only `FormMgr::enter_game`/`enter_panic` change the
                    // form, and neither is reachable from a key. Letting `Esc` do it here would
                    // leave the player watching a turn the engine says it is hiding.
                    if self.forms.curtain_up(self.screens) {
                        return SceneCmd::Continue;
                    }
                    if self.screens.current().screen_name().is_some() {
                        // **(D22/`5B0770`):** путь Esc закрытия торговли
                        // (`587BA0`) начинается с того же гейта, что и кнопка (`587B70`):
                        // `5B0770 != 0` — активный drag — выход запрещён ВОВСЕ, каскад отмен
                        // дальше не идёт.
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
                    // B3: the last rung is the ORIGINAL's own -- `Esc` with nothing left to
                    // cancel runs `sub_56B350`, the same code `M` and HUD button 8 run
                    // (`docs/audit/recon-ingame-menu.md`'s keyboard table: «`0x01` `Esc` -- a
                    // cascade of cancels, ending in that same menu»). Leaving the level is `exit`
                    // plus its confirmation, and nothing else; the unconditional
                    // `Switch(MenuScene)` that used to sit here was an invention of this port and
                    // dropped the player out of a game with no warning.
                    self.open_ingame_menu();
                    return SceneCmd::Redraw;
                }

                if !pressed {
                    return SceneCmd::Redraw;
                }

                // While a screen is up, the world's keys are dead -- the original swaps the whole
                // input manager (`EmptyInputManager`, vtable `0x693D30`) rather than testing each
                // key. The CAMERA's keys die separately, through `sub_522510(0)`
                // ([`crate::logic::screens::Gates::camera_input`]); the world itself keeps
                // running under an open screen.
                if self.screens.current().screen_name().is_some() {
                    return SceneCmd::Redraw;
                }

                match code {
                    // -------- the original's own bindings --------
                    // `Enter` / `NumpadEnter` (DIK 0x1C / 0x9C, `byte_70DBA4` + `byte_70DC24`):
                    // end the turn, gated on `endturn_hot` being visible.
                    //
                    // Через [`Self::request_end_turn`], а не прямо в кольцо ходов: `sub_56A420`
                    // тоже не завершает ход сам, а поднимает состояние `6`, и уже `sub_569F30`
                    // решает — передать ход или увести отряд с карты.
                    KeyCode::Enter | KeyCode::NumpadEnter if !repeat => {
                        if !self.player_input_locked() {
                            self.request_end_turn();
                        }
                    }
                    // `R` (0x13): run ⇄ stand -- `Switch2Run`/`Switch2Stand`, the HUD's own k = 0.
                    KeyCode::KeyR if !repeat => {
                        if !self.player_input_locked() {
                            self.run_hud_action(crate::level::hud::HudAction::ToggleRun);
                        }
                    }
                    // `S` (0x1F): crouch ⇄ stand, the HUD's k = 1.
                    KeyCode::KeyS if !repeat => {
                        self.run_hud_action(crate::level::hud::HudAction::ToggleCrouch);
                    }
                    // `W` (0x11): stand up UNCONDITIONALLY -- a separate key in `sub_56A420`, not
                    // the same toggle.
                    KeyCode::KeyW if !repeat => {
                        if !self.player_input_locked() {
                            self.stand_selected_up();
                        }
                    }
                    // `E` (0x12): reload -- `sub_566AD0` -> `sub_568A90`.
                    KeyCode::KeyE if !repeat => {
                        self.run_hud_action(crate::level::hud::HudAction::Reload);
                    }
                    // `/` (0x35), `.` (0x34), `,` (0x33): the three fire modes, which are BUTTONS
                    // in the panel and single keys here, exactly as the original has them.
                    KeyCode::Slash if !repeat => {
                        self.run_hud_action(crate::level::hud::HudAction::SelectAimshot);
                    }
                    KeyCode::Period if !repeat => {
                        self.run_hud_action(crate::level::hud::HudAction::SelectSnapshot);
                    }
                    KeyCode::Comma if !repeat => {
                        self.run_hud_action(crate::level::hud::HudAction::SelectAutoshot);
                    }
                    // `Home` (0xC7): roofs -- `sub_570080`, the very code the `roof` widget runs.
                    KeyCode::Home if !repeat => {
                        self.run_hud_action(crate::level::hud::HudAction::ToggleRoof);
                    }
                    // `Num +` (0x4E, `0x70DBD6`) / `Num −` (0x4A, `0x70DBD2`) — пара
                    // `sub_56A420`, и это размер ЛЕНТЫ, а не этаж и не страничный скролл текста:
                    // обе ветки зовут `sub_464BA0`/`sub_4647A0` — полушаг цели выдвижения окна
                    // сообщений к развёрнутому/утопленному концу. Повтор клавиатуры НЕ гасится
                    // (`sub_56A420` читает флаг кадра, автоповтор DI даёт удержание) — удержание
                    // `%`/`−` ведёт ленту ступень за ступенью.
                    KeyCode::NumpadAdd => {
                        self.run_hud_action(crate::level::hud::HudAction::ExpandMessages);
                    }
                    KeyCode::NumpadSubtract => {
                        self.run_hud_action(crate::level::hud::HudAction::CollapseMessages);
                    }
                    // `N` (0x31): the next soldier -- `GameFormHeroScroller` -> `sub_56B0E0`.
                    KeyCode::KeyN if !repeat => {
                        if !self.player_input_locked() {
                            self.cycle_squad_selection(true);
                        }
                    }
                    // `J` (0x24) journal, `M` (0x32) menu -- two screens.
                    KeyCode::KeyJ if !repeat => {
                        self.run_hud_action(crate::level::hud::HudAction::OpenJournal);
                    }
                    KeyCode::KeyM if !repeat => {
                        self.run_hud_action(crate::level::hud::HudAction::OpenMenu);
                    }
                    // F5 (0x3F, `0x70DBC7`) quicksave, F9 (0x43,
                    // `0x70DBCB`) quickload.
                    // §A2 аудита 2026-09-28: F5 пишет БЕЗ гейта в более старый из
                    // `save0`/`save1` (ротация `sub_465200`/`sub_4649F0`), F9 читает более
                    // свежий; быстрого слота-файла у оригинала нет. F9 сносит уровень и
                    // строит его заново из сейва — смена сцены прямо из обработчика, как
                    // у «да» в вопросах.
                    KeyCode::F5 if !repeat => {
                        self.quicksave();
                    }
                    KeyCode::F9 if !repeat => {
                        return self.quickload();
                    }
                    // `I` (0x17): the inventory, and the ONLY key that opens it -- `sub_56B270` ->
                    // `sub_550850`. Nothing on the panel opens it either.
                    KeyCode::KeyI if !repeat => {
                        self.open_screen(crate::logic::screens::GameScreenState::Inventory);
                    }
                    // F5, `B` (0x30): hands ⇄ quick access. **NOT the inventory** -- the branch
                    // at `0x56A59D` calls no opener at all [ДИЗ §3.1]. That it is the same chain
                    // as HUD button `13` (`sub_56B780`) is §3.2 [ВЫВ] -- see
                    // `Self::toggle_fast_access`. Until F5 this port had `B` opening
                    // `InventoryScreen`.
                    KeyCode::KeyB if !repeat => {
                        self.run_hud_action(crate::level::hud::HudAction::ToggleFastAccess);
                    }
                    // `[` (0x1A) / `]` (0x1B): the quick-access item -- the same `sub_56EFF0` the
                    // two HUD arrows call, under the same "the flag must be up" gate.
                    KeyCode::BracketLeft if !repeat => {
                        self.run_hud_action(crate::level::hud::HudAction::PreviousItem);
                    }
                    KeyCode::BracketRight if !repeat => {
                        self.run_hud_action(crate::level::hud::HudAction::NextItem);
                    }
                    // `Space` (0x39): the camera to the selected soldier over the original's own
                    // 0.2 s (`0x3E4CCCCD`), landing `Camera::FOCUS_DISTANCE` = 11 units away at
                    // 45° (`sub_494300` + `sub_4939E0`). Falls back to the squad when nothing is
                    // selected -- see `Self::focus_subject_position`, which is live-run defect A1.
                    KeyCode::Space if !repeat => {
                        if let Some(position) = self.focus_subject_position() {
                            self.center_camera_on_body(position);
                        }
                    }

                    // -------- kept, and each one is an addition of this port --------
                    // `F`: the camera reset M2 put on `R`, moved because `R` is the original's run
                    // toggle. Recorded in `oracle/KNOWN_DIVERGENCES.md`.
                    KeyCode::KeyF => {
                        self.camera.reset();
                        // CRITICAL FIX: a camera reset is a pose change `Self::tick`'s own
                        // before/after compare never sees (this runs in `on_event`, not `tick`).
                        self.cursor_pick_dirty = true;
                    }
                    // ⛔ `PLAN.md` F8: `G` used to toggle the marker layers. It does not any more --
                    // the original has no such switch, and the markers are on from level entry.
                    // `G` remains what it really is: the `swap` cursor modifier, latched above.
                    // `T`: free-look ⇄ tactical cursor. The original has no free-look mode at all,
                    // so the toggle only exists when `-freelook` asked for one; otherwise the
                    // tactical cursor is the only mode there is and `T` is inert.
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
                    // `P`: the `-possess-any` debug flag.
                    KeyCode::KeyP if !repeat => {
                        self.possess_any = !self.possess_any;
                        eprintln!(
                            "kdr level {}: possess_any = {}",
                            self.level_name, self.possess_any
                        );
                    }
                    // `R7`: **`Y` -- вид из глаз, и эта клавиша У ОРИГИНАЛА ЕСТЬ.**
                    // `[ДИЗ 0x403435: cmp byte ptr [ebp-9], 0]` в хвосте кадра камеры
                    // (`sub_402CF0`), где `[ebp-9]` -- это `byte_70DA9D`, то есть DirectInput-код
                    // `0x15` (`0x70DA9D - 0x70DA88`), физическая позиция `Y`. Разбор узла --
                    // `Self::toggle_person_camera`.
                    //
                    // ⚠️ Тот же байт читает окно вопроса «Взять %s в команду?» как ответ «да»
                    // (`shell::question_box`), и конфликта у оригинала нет: вопрос модален и ест
                    // ввод. У порта -- тоже: экран вопроса перехватывает событие раньше сцены.
                    KeyCode::KeyY if !repeat => self.toggle_person_camera(),
                    // `H`: the sticky hack mode. This one IS the original's
                    // (`gs_tip_special` «Взломать (Заж. H)»), kept from M8 block 8.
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
                            // [ДИЗ 0x56A420]: цифра БЕЗ модификатора идёт в отряд только при
                            // `v26 < 8` (`sub_56B8F0`), то есть клавишами `1`..`8`. `9` и `0`
                            // существуют лишь для двух списков значков выше.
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
                // The tactical cursor's own click -- pick/select, never grabs the mouse (the
                // whole point of the mode, `Self::tactical_cursor`'s own doc).
                //
                // M8 block 4: the INTERFACE gets the click first, exactly as the original's
                // `Widget::OnMouseButton` (slot 28) bubbles it through the widget tree before
                // `GameForm` ever hears of it -- and whether it was swallowed is what feeds
                // `over_ui`.
                let (x, y) = self
                    .cursor_screen
                    .map_or((-1, -1), |(x, y)| (x as i32, y as i32));
                let (width, height) = self.ui_canvas_i32();
                // Детектор пары ≙ `CMouse` -- флаг мыши, а не свойство виджета,
                // поэтому обновляется на КАЖДОЕ нажатие левой тактической ветки, до разбора,
                // куда бы клик ни пришёл (`sub_4AD130` считает пары на уровне мыши).
                let was_double =
                    self.double_click
                        .on_left_press(self.clock_seconds, x as f32, y as f32);
                // Блок B: ответ `screen_click` больше не подаётся в цепочку -- «мышь над
                // интерфейсом» спрашивается кадрово (`Self::cursor_over_ui`), как `device->widget`
                // в `sub_56ED30`. Вызов остаётся ради его ДЕЙСТВИЯ: нажатия виджета.
                let _swallowed = self.screen_click(x, y, width, height, was_double);
                self.handle_tactical_click();
                SceneCmd::Redraw
            }
            // **Отпускание левой кнопки — это и есть «нажали кнопку»** (`[ДИЗ]` `sub_4BD3E0`).
            // До этой ветки у уровня не было обработчика отпускания вовсе, поэтому кнопка не могла
            // ни показать нажатую картинку, ни отработать по правилам оригинала.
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
            // Правка аудита §D п.22: обе грани ПКМ в тактическом режиме уходят в интерфейс
            // ([`Self::handle_hud_right_click`] — инвентарь бойца по отпущенной ПКМ над его
            // панелью, описание предмета по нажатию над `weapon_icon`). До этой правки ПКМ в UI
            // не маршрутизировался вовсе.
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
                // A non-left click in tactical mode is not bound to anything (yet) -- deliberately
                // NOT falling through to the free-look capture below, so a stray right-click while
                // aiming the tactical cursor cannot silently steal the mouse out from under it.
                // ПКМ исключена веткой выше; здесь остаются СКМ и прочие кнопки.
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
                // Free-look is off (the default): the mouse never grabs the camera. Without this
                // arm the click fell through to the capture above, span the view, and left the
                // player with no way back that the game had told them about.
                SceneCmd::Continue
            }
            UiEvent::CursorPosition { physical } => {
                // `skin_ui::window::route_cursor` reports this for a GPU scene regardless of
                // `Self::cursor_mode` (Captured or Released) -- [`Self::refresh_cursor_pick_if_dirty`]'s
                // own `tactical_cursor && !captured` guard is what actually restricts picking to
                // the tactical cursor's own free-mouse mode, not this handler.
                //
                // CRITICAL FIX: this only marks the pick DIRTY now, rather than recomputing
                // it immediately -- an earlier revision called `update_cursor_pick` straight from
                // here, which is exactly the design `Self::cursor_pick_dirty`'s own doc explains
                // was the bug: correct only for "mouse moved, camera still", stale the instant the
                // camera moves under a stationary cursor. `Self::render` (or, for a click arriving
                // before the next `render`, `Self::handle_tactical_click`) is what actually
                // refreshes it now.
                //
                // HiDPI: событие приходит в ФИЗИЧЕСКИХ пикселях окна (`route_cursor`), а
                // [`Self::cursor_screen`] живёт в ЛОГИЧЕСКОМ холсте ([`Self::ui_canvas`]) —
                // поэтому точка делится на [`Self::ui_scale`]. Обратно её умножает только луч
                // пикинга ([`Self::update_cursor_pick`]).
                let position = (
                    physical.0 as f32 / self.ui_scale as f32,
                    physical.1 as f32 / self.ui_scale as f32,
                );
                // ⛔ The camera's motion no longer comes from here -- see [`Self::cursor_delta`].
                // Subtracting two OS cursor positions measures the pointer AFTER the OS
                // acceleration curve, which is what made the camera feel as though it had inertia.
                //
                // ⚠️ **РЕЗЕРВНЫЙ вход, а не основной.** Позицию собственного курсора порта копят
                // относительные счётчики (`UiEvent::RelativeMouseMotion` выше), как `CMouse::poll`
                // ([ДИЗ] `0x4AD1F3`); под запертым указателем (`Self::cursor_mode`) окно этих
                // событий не шлёт вовсе. Обработчик остаётся ради платформ и настроек, где запереть
                // указатель не удалось: там ОС-стрелка ещё ездит, и поставить свой курсор туда, где
                // игрок видит системный, честнее, чем разойтись с ним. Зажим в `[-1, W]` применяется
                // и к этому входу — [`Self::place_own_cursor`].
                //
                // ⛔⛔ **DO NOT freeze this while a camera button is held.** It looks like the
                // faithful thing to do -- the original writes `CMouse[0x64]` from "right or middle
                // held" ([ДИЗ] `0x402E4A`) and its poll then skips the absolute-position update
                // ([ДИЗ] `0x4AD1A1`) -- and it was tried, on 2026-08-15, and it broke walking
                // outright (`d739170`). The original can freeze its cursor because the cursor is ITS
                // OWN, drawn by the engine and moved only by code. Этот модуль кладёт под заморозку
                // фундамент -- курсор у порта теперь свой, -- но САМА заморозка идёт отдельной
                // задачей: пока её нет, порт следует за движением, и это записано в
                self.place_own_cursor(position);
                SceneCmd::Redraw
            }
            UiEvent::Wheel(delta) => {
                let units = match delta {
                    UiWheelDelta::Lines(_, y) => y,
                    UiWheelDelta::Pixels(_, y) => (y / 120.0) as f32,
                };
                // M8 (camera block): the wheel is the ZOOM, as it is in the original --
                // `sub_402CF0`'s `dword_70DA50` path feeds `sub_4C63D0`, which moves the eye along
                // the view ray and clamps the distance to the pivot into `[7, 40]`. Changing the
                // FLY SPEED with it was this port's own invention and is what made "приблизить
                // камеру" impossible: no amount of scrolling brought the camera any closer.
                //
                // Speed keeps a control, on `Shift`+wheel, because the arrow keys still need one
                // (the original's is a settings slider, `Scripts/interface/System.txt:6`).
                if self.pressed.shift {
                    // `Shift`+wheel stands in for the original's settings slider. In `-freelook` it
                    // scales that mode's own fly rate, otherwise `game.camera_speed`, which is what
                    // every line of `sub_402CF0` is multiplied by.
                    if self.free_look_enabled {
                        self.camera.adjust_speed_from_wheel(units);
                    } else {
                        self.camera.adjust_camera_speed_from_wheel(units);
                    }
                } else {
                    // Блок E: a zoom is manual camera control too -- the follow lets go
                    // (`Self::suspend_camera_take`). The `Shift` branch only changes a SPEED
                    // setting and moves nothing, so it does not.
                    self.suspend_camera_take();
                    self.camera.zoom_from_wheel(units);
                }
                // A zoom moves the eye, so the hex under a stationary cursor changes -- the same
                // invalidation `Self::tick` does after `Camera::update`.
                self.cursor_pick_dirty = true;
                SceneCmd::Redraw
            }
            UiEvent::Focused(false) => {
                // An Alt-Tab away with a button physically held must not leave the camera orbiting
                // forever -- the exact failure `PressedKeys::shift`'s own doc records for keys.
                self.held_mouse_buttons = (false, false, false);
                self.cursor_delta = (0.0, 0.0);
                self.captured = false;
                self.pressed.clear();
                // **L3б** (живой прогон 2026-08-19, находка 5): и КЛАВИШИ-СОСТОЯНИЯ тоже.
                // Здесь чистился только `Self::pressed`, а `Self::held_keys` оставался как был —
                // владелец выходит из запертого указателя через `Cmd`+`Tab`, отпускание `Shift`
                // уходит в чужое окно, и флаг залипал навсегда. Дальше каждый клик по карте
                // становился `Rotate` (`[ДИЗ]` `sub_56DCB0`: поворот выбирается `Shift`ом и ничем
                // иным), а поворот у порта не подключён — боец переставал слушаться мыши.
                //
                // У оригинала этого окна нет по устройству: `byte_70DC88[DIK]` держит
                // DirectInput, и он же сбрасывает массив при потере фокуса устройства. Порт
                // восстанавливает массив из событий, значит и обнулять его обязан на том же
                // событии, что и остальные защёлки.
                self.held_keys = cursor_manager::HeldKeys::default();
                // ...и вдавленная кнопка открытого экрана: отпускание уйдёт в чужое окно, а
                // `sub_4BD5F0` (`0x4BD5F0`) на потерю курсора возвращает кнопку в `Normal` без
                // всякого действия.
                self.armed_screen_button = None;
                // ⛔ ...and the same for the overlay dialogs, which keep a press of their own: the
                // `Released` edge goes to the window that took the focus, so a settings button
                // would stay drawn pressed and a half-answered question would still count its
                // press. `pump_ingame_menu` deliberately lets focus events fall through to here.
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
            // HiDPI: событие раньше всех сообщает смену фактора (игрок перетащил окно на другой
            // монитор), а раскладка по событию ([`Self::layout_overlays`] в насосах модальных
            // окон, клик по открытому экрану) уже идёт в логическом холсте — обновляем
            // [`Self::ui_scale`] немедленно, не дожидаясь кадра. Тела swallow-веток выше
            // (`Self::pump_*`) события не трогают сознательно: этот матч — единственный писатель.
            UiEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.set_ui_scale(scale_factor as f32);
                SceneCmd::Redraw
            }
            UiEvent::Close => SceneCmd::Quit,
            _ => SceneCmd::Continue,
        }
    }

    fn render(&mut self, ctx: &mut SceneCtx, frame: &mut GpuFrame<'_>) {
        // Cached for `Self::update_cursor_pick`, which needs a live physical size to
        // unproject against but can also run from the EVENT loop (`Self::refresh_cursor_pick_if_dirty`),
        // with no `GpuFrame` of its own there (`Self::frame_size`'s own doc). Updated
        // unconditionally, even on the early-return GPU-error/failure paths below, so a size that
        // changed while the GPU was broken is not lost the moment it recovers. A size that
        // actually CHANGED also dirties the pick -- `Self::cursor_pick_dirty`'s own doc lists this
        // as one of its invalidation sites (unproject math depends on `width`/`height` directly).
        let new_frame_size = (frame.width, frame.height);
        if new_frame_size != self.frame_size {
            self.frame_size = new_frame_size;
            self.cursor_pick_dirty = true;
        }
        // HiDPI: кадр — источник истины о факторе окна ([`Self::ui_scale`]); смена множителя
        // (перетаскивание окна на другой монитор) двигает физическое место логического курсора,
        // поэтому [`Self::set_ui_scale`] метит пикинг грязным. Дальше весь интерфейс этого кадра
        // раскладывается в ЛОГИЧЕСКОМ холсте `(ui_w, ui_h)`; обратно в физические пиксели его
        // умножает [`crate::level::ui_pass::UiPass::set_frame`].
        self.set_ui_scale(frame.scale_factor);
        let (ui_w, ui_h) = self.ui_canvas_of_frame();
        if self.gpu_error.is_some() {
            clear_error_frame(frame);
            return;
        }
        if self.gpu.is_none() {
            match GpuLevel::create(frame, &self.prepared) {
                Ok(mut gpu) => {
                    // A3: the population pass is built here, so this is the first instant it can
                    // be told the live `game.anispeed` -- and it must be told BEFORE its first
                    // `update`, or the level's first frames would sample clip time at the
                    // compile-time default while the logic already walks bodies at the config one
                    // (`GameScene::anispeed`'s own doc: both halves or neither).
                    gpu.set_anispeed(self.anispeed);
                    // **Живой прогон 2026-08-19, находка 3.3.** Свежесобранный уровень ставит
                    // тела туда, где они стояли при ЗАГРУЗКЕ (`prepared.characters` — слепок), а
                    // пересборка случается каждый раз, когда скрипт кого-то спавнит или снимает.
                    // Игрок видел, как фигурка уходит в точку высадки, оставив кольцо на месте.
                    // Здесь рендеру заново сообщается то, что сцена и так знает про КАЖДОЕ тело
                    // ([`Self::all_body_transforms`]).
                    for (drawn, position, facing) in self.all_body_transforms() {
                        gpu.set_character_transform_override(drawn, position, facing);
                    }
                    // **Живой прогон 2026-08-19, дефект L15** (владелец: «иконка в HUD
                    // показывает, что он сидит, а фигурка стоит»). Место тела было ПЕРВЫМ разовым
                    // пушем, который нашли; их всего три, и теряются они все вместе, потому что
                    // причина одна — инстанс собран из слепка загрузки. Список держать полным:
                    // строка матрицы клипов ([`Self::all_body_stance_pools`], `sub_449800`) и
                    // предмет в руке ([`Self::all_body_held_kinds`], `sub_548020`).
                    for (drawn, pools) in self.all_body_stance_pools() {
                        gpu.set_character_stance_pools_override(drawn, pools);
                    }
                    for (drawn, kind) in self.all_body_held_kinds() {
                        gpu.set_character_held_kind_override(drawn, kind);
                    }
                    // `R4d`: и ЧЕТВЁРТОЕ — движение, которое тело играет прямо сейчас. До этой
                    // задачи его переустанавливать было нечем: порт нигде не хранил «какой клип
                    // играет», это было состояние инстанса. Теперь это поле записи
                    // ([`PlayingAction`], `[ДИЗ 0x448C8F]`), и пересборка берёт его оттуда же,
                    // откуда берёт остальные три, — из реестра, а не из накопленных пушей.
                    // И ВАРИАНТ клипа там же — у трупа это выбранный при смерти номер
                    // (`+0x160` оригинала), поэтому поза смерти переживает ЛЮБОЕ число
                    // пересборок; у живых тел `None`, их вариант остаётся за инстансом (долг
                    // KDR-34 п. 2).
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
            // HiDPI: оба слоя — в логическом холсте; умножение квадов — в ui_pass.
            Some(canvas) => movie_frame_ui(&canvas, ui_w, ui_h),
            None => self.interface_overlay(ui_w, ui_h),
        };
        // M8 block 9: read alongside the overlay, for the same borrow reason. Под плёнкой —
        // всегда занавес: кадр уровня, который мир нарисовал под ней, выбрасывается, как
        // `sub_474CC0` выбрасывает свой.
        let curtain = self.movie.is_some() || self.forms.clears_the_frame(self.screens);
        // Блок D: спрайты живых событийных эффектов на этот кадр, снятые здесь же и по той же
        // причине борроу-чекера. Симуляцию их двигает `EffectManager::tick` в `Self::tick`; здесь
        // только снимок.
        let mut event_sprites = self.effects.sprites_by_material(self.clock_seconds);
        event_sprites.extend(self.selection_ring_sprites());
        // Маркер летящей гранаты — тот же событийный канал, что кольцо выше.
        event_sprites.extend(self.grenade_flight_sprites());
        // Матрицы анимируемых деталей (створок дверей) на этот кадр — снятые до
        // `&mut self.gpu` по той же причине борроу-чекера, что и спрайты выше.
        let door_part_pushes = self.door_part_pushes();
        // Матрицы ЛЕТЯЩИХ осколков стекла — тот же приём «снял до заимствования
        // gpu», тот же оверрайд-канал, что у дверей.
        let shard_pushes = self.shard_pushes();
        // Модели лежащих предметов на этот кадр — до `&mut self.gpu` по той же
        // причине (построитель берёт `&mut self`: разрешение новых скинов грузит ресурсы).
        let (scattered_kinds, scattered_items) = self.scattered_item_frame();
        // Белые контуры зон видимости (`sub_443FA0`) на этот кадр —
        // снятые до `&mut self.gpu` по той же причине борроу-чекера. Пустой список, когда
        // гейт конусов выключен (кнопка 9 отжата и `L` не держится), — легальное
        // содержимое: слот `purewhite` перестаёт рисоваться.
        let visibility_contours: Vec<ContourStroke> = self
            .visibility_cone_contours()
            .into_iter()
            .map(|cone| ContourStroke {
                points: cone.points,
            })
            .collect();
        // п.32 (туман войны): состав кадра считают ДО мутабельного займа GPU — враги, которых
        // отряд ещё не видел; проход тел и теней читает одно множество
        // ([`GpuLevel::set_unseen_characters`]).
        let fog_hidden = self.fog_hidden_characters();
        if let Some(gpu) = &mut self.gpu {
            // Pushed only when `Self::grid_overlay_dirty` -- set by the cache-key miss above
            // and by every layer-content change, cleared here once acted on.
            // `GpuLevel::set_grid_overlay` only records
            // the content; `GpuLevel::render`'s own next call is what actually uploads and draws
            // it (that method's own "caller sets, `render` uploads" doc).
            if self.grid_overlay_dirty {
                // Слои меток рисуются ВСЕГДА — гейта видимости больше нет.
                // [ДИЗ] у оригинала ни клавиши, ни общего выключателя: все 10 мест
                // `sub_547BB0` — вход в уровень/выделение/`PathShowDrv`, `joint` горит с
                // загрузки карты;
                // гейт KDR-89 «слой L, старт off» — снятая склейка двух подсистем
                // Погашение
                // path/front при чужой форме и наполнение каждого слоя — внутри
                // [`Self::grid_overlay_layers`], как у оригинала ПОСЛОЙНО.
                let layers = self
                    .grid_overlay
                    .as_ref()
                    .map(|(_, layers)| layers.clone())
                    .unwrap_or_default();
                gpu.set_grid_overlay(layers);
                self.grid_overlay_dirty = false;
            }
            // Конусы зон видимости заливаются КАЖДЫЙ кадр — у них нет
            // своего кэш-ключа (тела ходят и поворачивают, гейт OR-ный), дедуп лежит ниже:
            // `GridPass::update_contours` сравнивает содержимое и пропускает повторную
            // заливку того же. [ДИЗ] `sub_56A420` тоже пересчитывает слой конусов каждый
            // кадр из состояния клавиши и кнопки.
            gpu.set_visibility_contours(visibility_contours);
            // Всё «телесное» этого кадра — из ОДНОГО места, `Self::take_character_pushes`.
            // Индексы там уже переведены в нумерацию рисуемых тел; порядок внутри каждого списка
            // тот же, каким его собрал сборщик, и его смысл описан там же.
            for (index, position, facing_degrees) in character_pushes.transforms {
                gpu.set_character_transform_override(index, position, facing_degrees);
            }
            // `sub_449800` -- the body's whole clip-matrix row changes when it crouches or
            // stands up. `GpuLevel::render` applies these BEFORE the action overrides it also
            // queued, so a body that crouches and starts walking in one frame resolves its `Walk`
            // against the crouch row (that method's own ordering comment).
            for (index, pools) in character_pushes.stance_pools {
                gpu.set_character_stance_pools_override(index, pools);
            }
            // п. 2: заказ действия несёт и ВЫБРАННЫЙ на логике вариант клипа
            // (`+0x160` оригинала) — тот же шов, что у клипа смерти. Вариант приезжает
            // в инстанс снаружи, а не тянется из его собственного потока, поэтому заказанный
            // клип и при пересборке ([`Self::all_body_actions`]) восстанавливается тем же.
            for (index, action, clip) in character_pushes.actions {
                gpu.set_character_action_clip_override(index, action, clip);
            }
            // 2026-08-14 (round 3) ≙ `sub_548020`: the prop in the hand follows the ACTIVE item.
            // One entry per body that actually changed since the last frame
            // (`Self::take_held_kind_changes`), so a still level pushes nothing at all.
            for (index, kind) in character_pushes.held_kinds {
                gpu.set_character_held_kind_override(index, kind);
            }
            gpu.set_hidden_character(hidden_character);
            // п.32 (туман войны): враги, которых отряд ещё не видел. КАЖДЫЙ кадр, как весь
            // «телесный» пуш выше.
            gpu.set_unseen_characters(&fog_hidden);
            // То же контракт «вызывающий кладёт, `render` заливает». Детали
            // пушатся КАЖДЫЙ кадр, а не по флагу: пересборка уровня роняет `GpuLevel`,
            // и следующий кадр сам восстанавливает оверрайды — как у тел выше.
            for (draw_index, model) in door_part_pushes {
                gpu.set_draw_model_override(draw_index, model);
            }
            // Осколки стекла — тот же контракт «вызывающий кладёт, render
            // заливает»; матрица летящего осколка меняется КАЖДЫЙ кадр, поэтому пуш
            // ежекадровый (пересборка уровня восстанавливает их, как и дверные).
            for (draw_index, model) in shard_pushes {
                gpu.set_draw_model_override(draw_index, model);
            }
            // Модели лежащих предметов — тот же контракт «вызывающий кладёт,
            // `render` заливает»; список КАЖДЫЙ кадр, потому что это живое содержимое
            // реестра дропа (подъём должен уйти из кадра тем же жестом, что из реестра).
            gpu.set_scattered_items(scattered_kinds, scattered_items);
            // The HUD and the message pane, over the finished frame. The pictures and
            // glyph atlases are uploaded on first sight and cached by key; the quad list is
            // re-sent every frame, the same "caller sets, render uploads" contract every mutable
            // pass above follows.
            // Блок D: тот же контракт «вызывающий кладёт, `render` заливает». Отправляется
            // КАЖДЫЙ кадр, а не по флагу «изменилось»: у эффекта каждый кадр другой, живые
            // частицы -- это и есть его содержимое, и пустой список честно гасит всё, что
            // закончилось.
            gpu.set_event_effect_sprites(event_sprites);
            gpu.set_ui(interface_overlay);
            // M8 block 9 `sub_474CC0`'s own `Clear(dwColor = 0)`: with the curtain up the world
            // this frame just drew is thrown away and the backdrop lands on black.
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

    /// Блок B: системный курсор прячется, когда игра рисует свой. С 2026-08-15 он ещё и
    /// ЗАПИРАЕТСЯ — потому что курсор у порта теперь собственный ([`Self::cursor_screen`]).
    ///
    /// # Почему `Captured`, а не `Hidden` + `SetCursorPos`
    ///
    /// Оригинал в ОКОННОМ режиме каждый кадр возвращает системный указатель на край окна:
    /// `sub_48DE70` ([ДИЗ] `0x48DE79` — гейт «не полный экран», `0x48DE96..0x48DEE8` — точное
    /// равенство курсора с `-1.0`/шириной/высотой, `0x48DF4E` — `SetCursorPos`). Это не «дизайн»,
    /// а обход: в списке импортов образа нет ни `ClipCursor`, ни `SetCapture`, ни `ShowCursor`
    /// ([ДИЗ], полный обход директории импорта PE) — запереть указатель Win32 той эпохи было
    /// нечем, оставалось переставлять его постфактум.
    ///
    /// **Решение ПОРТА:** взять настоящий замок вместо обхода. `CursorMode::Captured` -> `winit`
    /// `CursorGrabMode::Locked`, а это на macOS ровно
    /// `CGAssociateMouseAndMouseCursorPosition(false)`: указатель перестаёт ездить вовсе, а
    /// относительные счётчики (`DeviceEvent::MouseMotion`) идут по-прежнему — то есть в точности
    /// «указатель не убегает, относительное движение идёт», ради чего `sub_48DE70` и написан.
    /// Побочных эффектов у него нет, а у пути через `Window::set_cursor_position` их два, и оба
    /// проверены по исходникам `winit 0.30.13`:
    ///
    /// * `platform_impl/macos/window_delegate.rs:1152` — это `CGWarpMouseCursorPosition` плюс
    ///   `associate(true)` каждый вызов; варп каждый кадр перезапускает ассоциацию и делает
    ///   поведение зависящим от того, успел ли кадр;
    /// * варп срабатывает ТОЛЬКО когда свой курсор уже упёрся, а до того ОС-указатель ездит
    ///   свободно — и может выйти за окно РАНЬШЕ, чем упрётся наш (чувствительность `1.7`
    ///   держит их синхронными только в среднем). За окном macOS перестаёт слать
    ///   `NSEventType::MouseMoved` в наше приложение (`platform_impl/macos/app.rs:107`), то есть
    ///   относительное движение умирает посреди штриха — ровно тот дефект, который чинится.
    ///
    /// `Locked` поддержан на macOS, Wayland и X11; на Windows `winit` его не умеет, и
    /// `skin_ui::SceneRuntime::apply_cursor` сам откатывается на `Confined` (`ClipCursor`) — там
    /// указатель тоже не убегает. Поэтому `SetCursorPos` порту не нужен ни на одной платформе, и
    /// его здесь НЕТ. Записано в `oracle/KNOWN_DIVERGENCES.md`.
    ///
    /// # ⛔⛔ Замок держится ТОЛЬКО пока зажата кнопка камеры, и это оплачено живым прогоном
    ///
    /// Прежняя редакция запирала указатель на всё время уровня (`!cursor_table.is_empty()`), и
    /// владелец получил намертво стоящий курсор: «свободного курсора теперь нет, он приклеен к
    /// центру». Утверждение док-блока выше — «относительные счётчики идут по-прежнему» — верно на
    /// macOS **только пока зажата кнопка**: `CGAssociateMouseAndMouseCursorPosition(false)`
    /// оставляет приложению `NSEventType::LeftMouseDragged`/`RightMouseDragged`, а свободное
    /// `MouseMoved` при отвязанном указателе до окна не доходит. Отсюда ровно наблюдавшаяся пара
    /// симптомов: **камера правой кнопкой крутилась, а курсор не двигался вовсе**.
    ///
    /// ⇒ замок теперь совпадает по времени с тем, ради чего он нужен, — с орбитой и перетаскиванием
    /// сцены. Пока кнопка не зажата, указатель свободен, позицию своего курсора кладёт ОС
    /// (`UiEvent::CursorPosition`), а системная стрелка спрятана (`CursorMode::Hidden`), потому что
    /// картинку рисует порт. Полоса краевого скролла при этом достижима без всякого замка: ОС не
    /// выпускает указатель за окно, то есть `x` доходит до `0` слева (а порог `< 2.0`) и до
    /// `width - 1` справа (а порог `> width - 3`).
    ///
    /// Что теряется по сравнению с оригиналом — насыщение на `-1`/`W`: у оригинала мышь, уехавшая
    /// за край, давит в границу вечно, у порта ОС останавливает её на пиксель раньше. Полоса от
    /// этого не пропадает, лишь становится на пиксель уже. Записано в `KNOWN_DIVERGENCES.md`.
    fn cursor_mode(&self) -> CursorMode {
        // Кнопка камеры зажата ⇒ идёт орбита или перетаскивание: указатель под замок, движение
        // приходит как `*MouseDragged` и работает. Это же время — время заморозки позиции
        // (`CMouse+0x64`), поэтому замок и заморозка включаются и гаснут вместе.
        let camera_gesture = self.held_mouse_buttons.1 || self.held_mouse_buttons.2;
        if self.captured || camera_gesture {
            CursorMode::Captured
        } else if self.cursor_table.is_empty() {
            // Рисовать нечего — пусть остаётся системная стрелка, иначе игрок остался бы без
            // курсора вовсе.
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
    /// Carried so pressing any key/button back to the main menu ([`MenuScene::open`]) does not lose
    /// the settings this session started with -- see [`GameScene::system_config`]'s own field doc.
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

/// Кадр сюжетного ролика как интерфейсный слой — ОДИН непрозрачный quad на весь
/// кадр окна, вписанный с сохранением пропорций ([`VideoWidget::fit`]: ролики шипнуты и
/// 4:3, и 2:1 — тот же выбор, что у загрузочных плёнок), поверх занавеса. Текстура кадра
/// ЭФЕМЕРНАЯ ([`super::ui_pass::EPHEMERAL_KEY_PREFIX`]): контент у неё свой каждый кадр, а
/// слот в кеше интерфейсного прохода один и тот же — иначе плеер навсегда застревал бы на
/// первом кадре.
///
/// ⛔ Это НЕ общий путь «CPU-канвас на GPU-сцену»: у уровня один такой слой — плёнка,
/// живущая в [`GameScene::movie`], и шире отдавать его некому.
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
