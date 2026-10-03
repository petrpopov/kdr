//! Тактика: блокировка ввода и цепочка активностей.

use crate::level::scene::*;

impl GameScene {
    /// ЕДИНСТВЕННЫЙ гейт оригинала на ввод игрока — `GameFormImp::tick`, `sub_569F30`, слот 2 vtable `0x693868`, тот самый слот, который `sub_54F6E0` (`Inputs::previous_action_busy`) зовёт с out-параметром `done` из `HumanPlayer::tick` (`sub_557090`). Пока заказанная активность ещё играет, игра ввод игрока не читает ВОВСЕ. Доказано дизассемблером (`0x56A0FC`..`0x56A11E`, не Hex-Rays):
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
    /// `[edi+0x20]` (`UsualInputManager`, слот 1 = `sub_56A420`: каждая горячая клавиша плюс `sub_570DA0` — цикл курсора/клика, кончающийся `GameForm::runManager`) достижим ТОЛЬКО по `je`. Поле поднимает сам `runManager` (`sub_56AE20`, `0x56AEAF`: `mov [esi+0x14], mgr`, затем `mov dword ptr [esi+0x10], 2`, `mgr->test`, `GameForm[+0x2C] = mgr->execute()` — `Activity*`) и опускает ровно одно место — `sub_56EBC0`, только когда тик самой активности доложил о конце: `if (a == 0 || a->slot1(cursor) == 0) { delete a; GF[+0x2C] = 0; switch (GF[+0x10]) {..}; GF[+0x10] = 0; }`.
    /// Из трёх форм второго приказа — игнорируется, прерывает, ставится в очередь — оригинал делает первую: очереди приказов в образе нет, пути прерывания нет, клик просто не доходит до менеджера (разведка `0x569F30`). Без гейта второй клик `Move` посреди ходьбы перестраивал маршрут от [`PopulationPlacement::hex`] — гекса, с которого начиналась ПРЕРВАННАЯ ходьба (размещение коммитится только по прибытии): тело щёлкало назад на старт, и маршрут оплачивался второй раз. Те же три активности [`Self::sense`] уже докладывает ИИ как `Sensed::previous_action_busy`: у оригинала это один объект в слоте узла, и `sub_569F30` не заботится о его классе.
    /// ВТОРОЙ гейт той же функции — чей сейчас ход. Блок выше не первое, что делает `sub_569F30`: ВЕСЬ её код внутри `if (a2 != nullptr)` (`0x569F5D`):
    ///
    /// ```text
    /// mov ebx, dword ptr [ebp + 8]   ; the `done` out-parameter
    /// test ebx, ebx
    /// je  0x56A3EA                   ; nullptr -> straight to the epilogue, nothing runs
    /// mov dword ptr [ebx], 0         ; *done = false
    /// ```
    ///
    /// А null ли параметр — ровно то, как оригинал кодирует «чей ход». Кольцо ходов `sub_557150` тикает слот 2 всех семи мест каждый кадр, но out-параметр отдаёт только текущему (`0x5571B0`..`0x5571DF`):
    ///
    /// ```text
    /// for (i = 0; i < 7; ++i)
    ///     if (players[i] && i != current) players[i]->slot2(0);   ; push 0
    /// players[current]->slot2(&done);                             ; lea edx,[ebp-0x14]; push edx
    /// ```
    ///
    /// `HumanPlayer::tick` (`sub_557090`) пробрасывает параметр в `sub_54F6E0`, тот отдаёт его `Inputs[0]->slot2` — `GameForm`, то есть `sub_569F30`. Значит, в ход компьютерной стороны форма игрока не тикает вовсе, и ни клик, ни клавиша, ни менеджер курсора работать не могут; отдельного `if (side != player)` на пути ввода нет — поиск его стоил предыдущей сессии зацепки. Порт несёт тот же `Option<&mut bool>` в [`crate::logic::turn_ring::SidePlayer::tick`], так что условие — «сторона игрока текущая». До начала первого хода кольцо отвечает `None`, и это тоже запирает ввод — верно оригиналу: его часовой `current = 7` обрабатывается ранним возвратом `sub_557150`, который не тикает никого.
    /// ⚠️ Ввод камеры нарочно НЕ гейтится и гейтиться не должен: оригинал ключует его от `byte_6F1001` (`sub_522510`), который `sub_550490` поднимает один раз при установке формы уровня и опускает только меню, — за ходом он не следует.
    #[must_use]
    pub(in crate::level::scene) fn player_input_locked(&self) -> bool {
        // Третье слагаемое — ЗАПИСАННОЕ РЕШЕНИЕ ПОРТА, не прочтённая ветка оригинала (`docs/archive/audit/2026-09-28-port-vs-original-audit.md` §A5). У оригинала окно реплики модально: `SayAct` крутит вложенный цикл (`sub_550FB0`/`sub_4AF750`), форма игрока не тикает, второго `on_talk` физически не бывает. Порт качает очередь актов кадрами, и в зазоре «talk() поставил акты → окно реплики открылось» проваливался второй тактический Use-клик (`talks()` рос, реплика повторялась). Полную модальность порт не строит: зазор держит защёлка [`Self::talk_hold`] тем же гейтом, что активности и чужой ход. Не `script_leads_the_game()` целиком: ЧУЖИЕ акты (`wait`/`walk` катсцен без разговора) ввод у оригинала не запирают (приёмка `logic_headless_walk` кликает в такой зазор). Камера по-прежнему мимо.
        self.activity_in_flight() || !self.player_side_has_the_turn() || self.talk_hold
    }

    /// Половина [`Self::player_input_locked`]: играет ли ещё одна из трёх активностей порта? `GameForm+0x10` у игрока, собственный слот узла (`sub_5B8750`) у ИИ. ⚠️ Отделена от [`Self::player_input_locked`] нарочно: тот же вопрос задаёт и ИИ (`Sensed::previous_action_busy`), и для ИИ половина «чей ход» не просто неверна, а фатальна: в ход компьютерной стороны она `true` по построению, и склейка заставила бы каждый узел считать, что его прежнее действие не кончилось, — сторона не играла бы ничего (поймал `an_enemy_turn_shoots_the_player`, живой тест сцены, каким арифметические быть не могут).
    #[must_use]
    pub(in crate::level::scene) fn activity_in_flight(&self) -> bool {
        !self.active_movements.is_empty()
            || self.active_rotation.is_some()
            || self.active_shot.is_some()
    }

    /// ЧЬЁ тело сейчас играет активностью: `MoveActivity`/`RotateActivity`/`ShootActivity` сидят в слоте `+0x10` КОНКРЕТНОГО узла, и `sub_5B8750` читает его per-node — BUSY-кадр у узла, чья активность играет, а не у всей стороны. Порядок трёх слотов не важен: у оригинала это один слот узла, и активности одного тела не перекрываются. Потребители: [`Self::sense`] (`owner == Some(body)`) и [`crate::logic::ai_turn::AiSide::tick`] (курсорное тело держит ход, пока играет ЕГО активность).
    #[must_use]
    pub(in crate::level::scene) fn activity_owner(&self) -> Option<usize> {
        // Ходьб несколько (пер-тельные слоты): ОДИН ответ берёт ПЕРВУЮ (самую раннюю по старту) — потребитель спрашивает «кто держит кадр», а не «кто все». Полный пер-тельный ответ — [`Self::activity_of_body`].
        self.active_movements
            .first()
            .map(|active| active.index)
            .or_else(|| self.active_rotation.as_ref().map(|active| active.index))
            .or_else(|| self.active_shot.as_ref().map(|shot| shot.activity.shooter))
    }

    /// ПЕР-ТЕЛЬНЫЙ вопрос «играет ли активность У ЭТОГО тела» — эквивалент чтения слота `+0x10` КОНКРЕТНОГО узла (`sub_5B8750` читает `this+16` своего узла и никого чужого). Ходьбы пер-тельные; поворот и выстрел остались одиночными.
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
