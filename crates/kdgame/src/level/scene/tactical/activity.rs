//! Тактика: блокировка ввода и цепочка активностей.

use crate::level::scene::*;

impl GameScene {
    /// ЕДИНСТВЕННАЯ проверка оригинала на ввод игрока — `GameFormImp::tick`, `sub_569F30`, слот 2
    /// vtable `0x693868` (его зовёт `sub_54F6E0` `Inputs::previous_action_busy` из
    /// `HumanPlayer::tick` `sub_557090` с out-параметром `done`): пока заказанная активность
    /// играет, ввод НЕ читается (дизассемблер `0x56A0FC`..`0x56A11E`):
    ///
    /// ```text
    /// cmp dword ptr [edi+0x10], 0   ; "an order is in flight"
    /// je  0x56A123                  ; == 0 -> the normal branch: state machine + UsualInputManager
    /// cmp dword ptr [edi+0x18], 1   ; form state == 1 (playing)
    /// jne 0x56A115                  ; else -> sub_56EBC0(this, 1)
    /// mov ecx, [edi+0x24]           ; +0x24 = ActivityInputManager
    /// call [[ecx]+4]                ; slot 1 = sub_569E80 -- picks a CURSOR SHAPE and nothing else
    /// jmp end                       ; input is never read
    /// ```
    ///
    /// `[edi+0x20]` (`UsualInputManager`, слот 1 = `sub_56A420`: горячие клавиши + `sub_570DA0` —
    /// цикл курсора/клика → `GameForm::runManager`) достижим ТОЛЬКО по `je`. Поле поднимает
    /// `runManager` (`sub_56AE20`, `0x56AEAF`: `mov [esi+0x14], mgr`, `mov dword ptr [esi+0x10],
    /// 2`, `mgr->test`, `GameForm[+0x2C] = mgr->execute()`) и опускает одно место — `sub_56EBC0`,
    /// когда тик активности доложил о конце. Из трёх форм второго приказа (игнорировать, прервать,
    /// в очередь) оригинал делает первую: клик не доходит до менеджера (`0x569F30`). Без проверки
    /// второй `Move` посреди ходьбы перестраивал маршрут от [`PopulationPlacement::hex`](crate::logic::placement::PopulationPlacement::hex) (гекс
    /// начала ПРЕРВАННОЙ ходьбы, размещение коммитится по прибытии): тело щёлкало назад, маршрут
    /// оплачивался дважды. Те же три активности [`Self::sense`] докладывает ИИ как
    /// `Sensed::previous_action_busy` (один объект в слоте узла; класс `sub_569F30` не волнует).
    /// ВТОРАЯ проверка — чей сейчас ход: ВЕСЬ код `sub_569F30` внутри `if (a2 != nullptr)`
    /// (`0x569F5D`):
    ///
    /// ```text
    /// mov ebx, dword ptr [ebp + 8]   ; the `done` out-parameter
    /// test ebx, ebx
    /// je  0x56A3EA                   ; nullptr -> straight to the epilogue, nothing runs
    /// mov dword ptr [ebx], 0         ; *done = false
    /// ```
    ///
    /// Null ли параметр — так оригинал кодирует «чей ход»: кольцо `sub_557150` тикает слот 2 всех
    /// семи мест, но out-параметр отдаёт только текущему (`0x5571B0`..`0x5571DF`):
    ///
    /// ```text
    /// for (i = 0; i < 7; ++i)
    ///     if (players[i] && i != current) players[i]->slot2(0);   ; push 0
    /// players[current]->slot2(&done);                             ; lea edx,[ebp-0x14]; push edx
    /// ```
    ///
    /// `HumanPlayer::tick` (`sub_557090`) пробрасывает параметр в `sub_54F6E0` → `Inputs[0]->slot2`
    /// = `sub_569F30`: в ход компьютерной стороны форма игрока не тикает вовсе, отдельного `if
    /// (side != player)` нет. Порт — `Option<&mut bool>` в
    /// [`crate::logic::turn_ring::SidePlayer::tick`], условие «сторона игрока текущая»; до первого
    /// хода кольцо отвечает `None` и тоже запирает ввод, как оригинал (часовой `current = 7` —
    /// ранний возврат `sub_557150`). ⚠️ Ввод камеры НЕ запирается: оригинал ключует его от
    /// `byte_6F1001` (`sub_522510`), `sub_550490` поднимает один раз при установке формы уровня,
    /// опускает только меню.
    #[must_use]
    pub(in crate::level::scene) fn player_input_locked(&self) -> bool {
        // Третье слагаемое — ЗАПИСАННОЕ РЕШЕНИЕ ПОРТА, не прочтённая ветка оригинала. У оригинала окно реплики модально: `SayAct` крутит вложенный цикл (`sub_550FB0`/`sub_4AF750`), форма игрока не тикает, второго `on_talk` физически не бывает. Порт качает очередь актов кадрами, и в зазоре «talk() поставил акты → окно реплики открылось» проваливался второй тактический Use-клик (`talks()` рос, реплика повторялась). Полную модальность порт не строит: зазор держит защёлка [`World::talk_hold`] тем же гейтом, что активности и чужой ход. Непустая очередь актов сюда не входит, но ввод формы игрока она запирает ЦЕЛИКОМ и раньше этого гейта — [`Self::game_form_held_by_script`] (прежняя пометка «чужие акты ввод не запирают» была неверна: {ДИЗ 0x510260}). Камера по-прежнему мимо.
        self.activity_in_flight()
            || !self.player_side_has_the_turn()
            || self.world.talk_hold
            || self.door_use_in_flight()
    }

    /// Стоит ли форма игрока, потому что игру ведёт скрипт: очередь актов непуста (`sub_5C2060`, [`Self::script_leads_the_game`]). Тогда до `UsualInputManager` не доходит НИЧЕГО — ни клавиши мира (`Esc`, меню, `I`, цифры, `Enter`, `F5`/`F9`), ни клик по карте. Цепочка, сверенная по машинному коду:
    ///
    /// ```text
    /// sub_46B900 (кадр интерфейса)      0x46BB25  call sub_402CF0          ; ввод камеры + логика
    /// sub_402CF0 (хвост)                0x4034C3  call sub_510260          ; и при закрытом ключе камеры (0x402E64)
    /// sub_510260                        0x510260  call 0x5c2060            ; очередь актов непуста?
    ///                                   0x510267  jne  0x5c2750            ;   да  -> тик СКРИПТА, и всё
    ///                                   0x51026D  mov ecx,[0x70f5b0]; jmp [eax+0xc]  ; нет -> кадр хода
    /// dword_70F5B0->vt[3] = sub_510280 -> sub_557150 (кольцо) -> место->vt[2]
    /// HumanPlayer vt[2] = sub_557090 (vtable 0x693164) -> sub_54F6E0 (FormMgr::pump)
    ///   -> GameFormImp vt[2] = sub_569F30 -> UsualInputManager vt[1] = sub_56A420 (клавиши, клик sub_570DA0)
    /// ```
    ///
    /// Катсцена `sscene(...)` — частный случай: сам `ScriptSceneAct` стоит в очереди, пока играет. Что остаётся живым и у оригинала: окно реплики (`DialogScreen` — виджет, его ведёт менеджер виджетов `sub_47A660`, а не форма), камера (`sub_402CF0` до `call sub_510260`, ключ — только `byte_6F1001` и попадание курсора `sub_46AC90`).
    #[must_use]
    pub(in crate::level::scene) fn game_form_held_by_script(&self) -> bool {
        self.script_leads_the_game()
    }

    /// `UseActivity` двери ещё жива: пока створка едет (`клип × |Δфазы| + 0.2`), ввод игрока заперт, как у оригинала, где активность держит форму ({ДИЗ `sub_5BB470`}); повторный клик в это окно не переключает дверь.
    #[must_use]
    pub(in crate::level::scene) fn door_use_in_flight(&self) -> bool {
        self.world.clock_seconds < self.world.use_busy_until
    }

    /// Половина [`Self::player_input_locked`]: играет ли ещё одна из четырёх активностей порта (ходьба, поворот, выстрел, бросок) или держит её объект слежения камеры? `GameForm+0x10` у игрока, собственный слот узла (`sub_5B8750`) у ИИ. ⚠️ Отделена от [`Self::player_input_locked`] нарочно: тот же вопрос задаёт и ИИ (`Sensed::previous_action_busy`), и для ИИ половина «чей ход» не просто неверна, а фатальна: в ход компьютерной стороны она `true` по построению, и склейка заставила бы каждый узел считать, что его прежнее действие не кончилось, — сторона не играла бы ничего (поймал `an_enemy_turn_shoots_the_player`, живой тест сцены, каким арифметические быть не могут).
    /// Объект слежения — часть активности: `{ДИЗ 0x52AB05}` пока `next_at > now`, `EntityTake::Update` отвечает «жива», и узел ждёт ещё 0.2 с после последнего наведения.
    #[must_use]
    pub(in crate::level::scene) fn activity_in_flight(&self) -> bool {
        self.activity_running() || !self.rig.takes.is_empty() || !self.rig.damage_takes.is_empty()
    }

    /// Играет ли хоть одна из четырёх активностей (без объекта слежения): сам объект спрашивает именно это, чтобы узнать «конец».
    #[must_use]
    pub(in crate::level::scene) fn activity_running(&self) -> bool {
        !self.movement.active.is_empty()
            || self.turn.active_rotation.is_some()
            || self.inflight.shot.is_some()
            // Летящая граната — `ThrowActivity` в том же слоте узла: живёт до детонации ({ДИЗ `sub_5BC8F0`}, [`Self::advance_active_throw`]); без неё ввод игрока и «занято» у ИИ отвечали бы «свободно» посреди броска.
            || !self.inflight.throws.is_empty()
            // Держащий `FirstPhraseDrv` (1.8): ходьба игрока кончилась, но её активность жива, пока
            // NPC поворачиваются и говорят (слот 1 `sub_4E8420` отвечает «жива»).
            || self.first_phrase_holds(None)
    }

    /// ЧЬЁ тело сейчас играет активностью: `MoveActivity`/`RotateActivity`/`ShootActivity` сидят в слоте `+0x10` КОНКРЕТНОГО узла, и `sub_5B8750` читает его per-node — BUSY-кадр у узла, чья активность играет, а не у всей стороны. Порядок трёх слотов не важен: у оригинала это один слот узла, и активности одного тела не перекрываются. Потребители: [`Self::sense`] (`owner == Some(body)`) и [`crate::logic::ai_turn::AiSide::tick`] (курсорное тело держит ход, пока играет ЕГО активность).
    /// Хвост слежения после конца активности держит её владельца так же ([`Self::activity_in_flight`]).
    #[must_use]
    pub(in crate::level::scene) fn activity_owner(&self) -> Option<usize> {
        // Ходьб несколько (пер-тельные слоты): ОДИН ответ берёт ПЕРВУЮ (самую раннюю по старту) — потребитель спрашивает «кто держит кадр», а не «кто все». Полный пер-тельный ответ — [`Self::activity_of_body`].
        self.movement
            .active
            .first()
            .map(|active| active.index)
            .or_else(|| {
                self.turn
                    .active_rotation
                    .as_ref()
                    .map(|active| active.index)
            })
            .or_else(|| {
                self.inflight
                    .shot
                    .as_ref()
                    .map(|shot| shot.activity.shooter)
            })
            .or_else(|| self.inflight.throws.first().map(|throw| throw.thrower))
            .or_else(|| self.rig.takes.first().map(|take| take.owner()))
            .or_else(|| self.rig.damage_takes.first().map(|take| take.owner()))
    }

    /// ПЕР-ТЕЛЬНЫЙ вопрос «играет ли активность У ЭТОГО тела» — эквивалент чтения слота `+0x10` КОНКРЕТНОГО узла (`sub_5B8750` читает `this+16` своего узла и никого чужого). Ходьбы пер-тельные; поворот и выстрел остались одиночными. Хвост слежения держит владельца так же.
    #[must_use]
    pub(in crate::level::scene) fn activity_of_body(&self, body: usize) -> bool {
        self.activity_running_of_body(body)
            || self.rig.takes.iter().any(|take| take.owner() == body)
            || self
                .rig
                .damage_takes
                .iter()
                .any(|take| take.owner() == body)
    }

    /// Тот же вопрос без объекта слежения: сама активность ещё идёт. Его спрашивает [`Self::advance_camera_take`] (`running` у `sub_52AA30`).
    #[must_use]
    pub(in crate::level::scene) fn activity_running_of_body(&self, body: usize) -> bool {
        self.movement
            .active
            .iter()
            .any(|active| active.index == body)
            || self
                .turn
                .active_rotation
                .as_ref()
                .is_some_and(|active| active.index == body)
            || self
                .inflight
                .shot
                .as_ref()
                .is_some_and(|shot| shot.activity.shooter == body)
            || self
                .inflight
                .throws
                .iter()
                .any(|throw| throw.thrower == body)
            || self.first_phrase_holds(Some(body))
    }
}
