//! Тактика: блокировка ввода и цепочка активностей.

use crate::level::scene::*;

impl GameScene {
    /// P1-17: **the original's one gate on player input** -- `GameFormImp::tick`, `sub_569F30`,
    /// slot 2 of vtable `0x693868`, the very slot `sub_54F6E0` (`Inputs::previous_action_busy`)
    /// calls with the `done` out-parameter from `HumanPlayer::tick` (`sub_557090`).
    ///
    /// While an ordered activity is still playing, **the game does not read the player's input at
    /// all**. Proved by the disassembler (`0x56A0FC`..`0x56A11E`, not Hex-Rays):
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
    /// `[edi+0x20]` (`UsualInputManager`, slot 1 = `sub_56A420`: every hotkey, plus `sub_570DA0`,
    /// the cursor/click loop that ends in `GameForm::runManager`) is reached ONLY down the `je`.
    /// The field is raised by `runManager` itself (`sub_56AE20`, disassembled at `0x56AEAF`:
    /// `mov [esi+0x14], mgr` then `mov dword ptr [esi+0x10], 2`, then `mgr->test`, then
    /// `GameForm[+0x2C] = mgr->execute()` -- the `Activity*`), and it is lowered in exactly one
    /// place, `sub_56EBC0`, and only once the activity's own tick reports it has finished:
    /// `if (a == 0 || a->slot1(cursor) == 0) { delete a; GF[+0x2C] = 0; switch (GF[+0x10]) {..};
    /// GF[+0x10] = 0; }`.
    ///
    /// So of the three shapes a second order could take -- **ignored**, **interrupting**,
    /// **queued** -- the original does the first. There is no order queue in the image and no
    /// interrupt path: the click simply never reaches a manager. Recon note `0x569F30`.
    ///
    /// Without this gate a second `Move` click mid-walk rebuilt the route from
    /// [`PopulationPlacement::hex`] -- the hex the INTERRUPTED walk started from, since the
    /// placement only commits on arrival -- so the body snapped back to its starting hex and the
    /// route was paid for a second time. That is the live symptom this reproduces away.
    ///
    /// The same three activities [`Self::sense`] already reports to the AI as
    /// `Sensed::previous_action_busy`: in the original all three are one object in the node's
    /// slot, and `sub_569F30` does not care which class is in it either.
    ///
    /// # the SECOND gate on the same function -- whose turn it is
    ///
    /// The block quoted above is not the first thing `sub_569F30` does. **The whole body sits
    /// inside `if (a2 != nullptr)`**, disassembled at `0x569F5D`:
    ///
    /// ```text
    /// mov ebx, dword ptr [ebp + 8]   ; the `done` out-parameter
    /// test ebx, ebx
    /// je  0x56A3EA                   ; nullptr -> straight to the epilogue, nothing runs
    /// mov dword ptr [ebx], 0         ; *done = false
    /// ```
    ///
    /// And whether that parameter is null is exactly how the original encodes "whose turn is it".
    /// The turn ring `sub_557150` ticks slot 2 of all seven seats every frame, but hands the
    /// out-parameter only to the current one (`0x5571B0`..`0x5571DF`):
    ///
    /// ```text
    /// for (i = 0; i < 7; ++i)
    ///     if (players[i] && i != current) players[i]->slot2(0);   ; push 0
    /// players[current]->slot2(&done);                             ; lea edx,[ebp-0x14]; push edx
    /// ```
    ///
    /// `HumanPlayer::tick` (`sub_557090`) passes that parameter straight through to
    /// `sub_54F6E0`, which hands it to `Inputs[0]->slot2` -- the `GameForm`, i.e. `sub_569F30`.
    /// So during a computer side's turn the player's form is never ticked at all, and no click,
    /// hotkey or cursor manager can run. There is no separate `if (side != player)` anywhere on
    /// the input path, and looking for one is what cost the previous session its lead.
    ///
    /// This port carries the same `Option<&mut bool>` in
    /// [`crate::logic::turn_ring::SidePlayer::tick`], so the condition is simply "is the player's
    /// side the current one". Before the first turn has begun the ring answers `None`, and that
    /// locks input too -- faithful, since the original's `current` sentinel `7` is handled by an
    /// early return in `sub_557150` that ticks nobody.
    ///
    /// ⚠️ Camera input is deliberately NOT gated here and must stay ungated: the original keys it
    /// off `byte_6F1001` (`sub_522510`), which `sub_550490` raises once when the level's form is
    /// installed and only a menu lowers -- it does not follow the turn.
    #[must_use]
    pub(in crate::level::scene) fn player_input_locked(&self) -> bool {
        // п.28 аудита (docs/archive/audit/2026-09-28-port-vs-original-audit.md §A5), третье
        // слагаемое — ЗАПИСАННОЕ РЕШЕНИЕ ПОРТА, не прочтённая ветка оригинала. У оригинала
        // окно реплики модально: `SayAct` крутит вложенный цикл (`sub_550FB0`/`sub_4AF750`),
        // форма игрока не тикает, и второго `on_talk` физически не бывает. Порт качает
        // очередь актов кадрами, и в зазоре «talk() поставил акты -> окно реплики открылось»
        // проваливался второй тактический Use-клик (`talks()` рос, реплика повторялась).
        // Полную модальность порт не строит: зазор держит защёлка [`Self::talk_hold`] тем же
        // гейтом, что активности и чужой ход. ⛔ НЕ `script_leads_the_game()` целиком: ЧУЖИЕ
        // акты (`wait`/`walk` катсцен без разговора) ввод у оригинала не запирают
        // (приёмка `logic_headless_walk` кликает в такой зазор). Камера — по-прежнему мимо.
        self.activity_in_flight() || !self.player_side_has_the_turn() || self.talk_hold
    }

    /// P1-17's half of [`Self::player_input_locked`]: is one of this port's three activities still
    /// playing? `GameForm+0x10` for the player, the node's own slot (`sub_5B8750`) for the AI.
    ///
    /// ⚠️ Kept SEPARATE from [`Self::player_input_locked`] on purpose. The AI asks this question
    /// too, through `Sensed::previous_action_busy` -- and for the AI the turn-side half of that
    /// gate is not just wrong but fatal: during a computer turn it is `true` by construction, so
    /// folding it in makes every node believe its own previous action never finished and the side
    /// plays nothing at all. (Caught by `an_enemy_turn_shoots_the_player`, which is exactly the
    /// kind of live-scene test the arithmetic ones cannot be.)
    #[must_use]
    pub(in crate::level::scene) fn activity_in_flight(&self) -> bool {
        !self.active_movements.is_empty()
            || self.active_rotation.is_some()
            || self.active_shot.is_some()
    }

    /// (G3): **ЧЬЁ** тело сейчас играет активностью —
    /// `MoveActivity`/`RotateActivity`/`ShootActivity` сидят в слоте `+0x10` КОНКРЕТНОГО
    /// узла, и `sub_5B8750` читает его per-node: BUSY-кадр у узла, чья активность играет,
    /// а не у всей стороны. Порядок трёх слотов здесь не важен: в оригинале это один слот
    /// узла, и активности одного тела не перекрываются (движение/поворот/выстрел — по
    /// одному на сцену). Потребители: [`Self::sense`] (`owner == Some(body)`) и
    /// [`crate::logic::ai_turn::AiSide::tick`] (курсорное тело держит ход, пока играет
    /// ЕГО активность).
    #[must_use]
    pub(in crate::level::scene) fn activity_owner(&self) -> Option<usize> {
        // п.2-бис: ходьб теперь несколько (пер-тельные слоты); ОДИН ответ берёт
        // ПЕРВУЮ (самую раннюю по старту) — потребитель спрашивает «кто держит кадр»,
        // а не «кто все». Полный пер-тельный ответ — [`Self::activity_of_body`].
        self.active_movements
            .first()
            .map(|active| active.index)
            .or_else(|| self.active_rotation.as_ref().map(|active| active.index))
            .or_else(|| self.active_shot.as_ref().map(|shot| shot.activity.shooter))
    }

    /// п.2-бис: ПЕР-ТЕЛЬНЫЙ вопрос «играет ли активность У ЭТОГО тела» — эквивалент
    /// чтения слота `+0x10` КОНКРЕТНОГО узла (`sub_5B8750` читает `this+16` своего узла и
    /// никого чужого). Ходьбы пер-тельные; поворот и выстрел остались одиночными.
    #[must_use]
    pub(in crate::level::scene) fn activity_of_body(&self, body: usize) -> bool {
        self.active_movements
            .iter()
            .any(|active| active.index == body)
            || self
                .active_rotation
                .as_ref()
                .is_some_and(|active| active.index == body)
            || self
                .active_shot
                .as_ref()
                .is_some_and(|shot| shot.activity.shooter == body)
    }
}
