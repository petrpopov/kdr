//! Выход отряда и смена уровня: вопросы выхода, найма, роспуска, привода; переходы между уровнями.

use crate::level::scene::*;

/// **[ДАН]** `Scripts/Logic/str_res.txt:105` — «Вы действительно хотите выйти на уровень %s?».
///
/// **[ДИЗ]** the key is a string at `0x69425C` with exactly ONE xref in the image, `sub_569F30`
/// (`python3 tools/recon_query.py --target kdgame strings gf_can_exit_level`), which is what ties
/// this sentence to the end-of-turn state machine and to nothing else.
pub const EXIT_LEVEL_QUESTION_KEY: &str = "gf_can_exit_level";

/// **V1b** ключ подписи окна вербовки — `[ПСК]` `sub_5C62E0`:
/// `msg = format(str_res["gqs_add_hero"], имя)`, один `%s`.
pub const RECRUIT_QUESTION_KEY: &str = "gqs_add_hero";

/// **N5** ключ вопроса выдачи «принеси предмет» — `[ПСК]` `sub_629330`: строка
/// `"qqs_want_give_item"` зашита в обработчик задачи и подстановок не несёт;
/// `[ДАН]` `str_res.txt:195` = «Вы желаете отдать предметы?».
pub const BRING_QUESTION_KEY: &str = "qqs_want_give_item";

/// The «выйти на уровень %s?» box, plus the answer's payload — see [`GameScene::exit_question`].
///
/// The slot is carried ALONGSIDE the box rather than re-derived when the player answers: between
/// asking and answering, the mouse is over a modal dialog and nothing on the map may move, so
/// re-reading the party's hexes at `yes` time could only ever produce the same number — or, if
/// anything ever did move, a DIFFERENT destination from the one the sentence on screen named.
pub(in crate::level::scene) struct RecruitQuestion {
    pub(in crate::level::scene) question: crate::shell::question_box::QuestionBox,
    /// Кого спрашивают — только для журнала: вступление делает сам акт по ответу.
    pub(in crate::level::scene) sys_id: String,
    /// Ответ игрока, снятый в кадре нажатия и ждущий, пока акт его заберёт.
    /// `None` — окно ещё висит.
    pub(in crate::level::scene) answer: Option<bool>,
}

/// п.30 аудита (§D): окно «Вы действительно хотите уволить %s?» — экран героя,
/// кнопка `dismiss` (`InventoryScreen.txt`, `is_tip_dismiss`) → команда `0` контроллера
/// `InventoryFormImp3` (`sub_58A560` case `0` → `sub_589E10`).
///
/// Модальная форма — та же `sub_550A90`, что у «выйти на уровень?» и вербовки; ответ
/// обрабатывается ЗДЕСЬ же (у вербовки его забирает акт, у увольнения акта нет —
/// `sub_589E10` делает всё синхронно под своим модальным окном).
pub(in crate::level::scene) struct DismissQuestion {
    pub(in crate::level::scene) question: crate::shell::question_box::QuestionBox,
    /// Кого увольняют — `sys_name` выбранного бойца. «Да» уводит его из отряда ТОЙ ЖЕ
    /// дверью, что и скриптовый `remove_hero` ([`Self::squad_remove`] ≙ `sub_5C71A0`):
    /// `sub_589E10` — второй писатель перехода `4 → 8`
    /// (`[ДИЗ 0x589F93: push 8; 0x589F96: call 0x5287F0]`).
    pub(in crate::level::scene) sys_id: String,
}

/// **N5.** Окно «Вы желаете отдать предметы?» — мировая половина тракта «принеси предмет».
///
/// Форма [`RecruitQuestion`] буквально: вопрос поднимает кампания из кадра
/// ([`crate::logic::pol::world::ScriptWorld::bring_ask`]), ответ снимается в кадре нажатия и
/// ждёт, пока его заберёт [`crate::logic::pol::world::ScriptWorld::bring_answer`].
pub(in crate::level::scene) struct BringQuestion {
    pub(in crate::level::scene) question: crate::shell::question_box::QuestionBox,
    /// Что и кому несут — только для журнала: оригинал спрашивает одним и тем же ключом
    /// `qqs_want_give_item` без подстановок (`sub_629330`, [ПСК]).
    pub(in crate::level::scene) item: String,
    pub(in crate::level::scene) who: String,
    /// Ответ игрока, снятый в кадре нажатия. `None` — окно ещё висит.
    pub(in crate::level::scene) answer: Option<bool>,
}

/// Окно «Взять %s в команду?» — см. [`GameScene::recruit_question`].
pub(in crate::level::scene) struct ExitQuestion {
    pub(in crate::level::scene) question: crate::shell::question_box::QuestionBox,
    /// The `1..=8` crossing-point slot [`GameScene::go_through_exit`] is to be handed on `yes`.
    pub(in crate::level::scene) slot: u8,
}

impl GameScene {
    /// **`N2.5`: третий и четвёртый проходы `sub_566740`** — маски перехода тех, кто СТОИТ на
    /// клетке. Номер тела и её гекс отдаются вместе с маской, чтобы проверка (и строка
    /// `kdr level …: end turn:` ниже) видела числа, а не приговор.
    ///
    /// ```text
    /// 0x566814  push 0x10000 / push 4 / push 0x100   ; ③ пешие отряда
    /// 0x566824  or   edi, 0xffffffff                 ; ...накопитель = -1
    /// 0x5668a9  and  edi, [eax + ecx*8 + 0xc]        ; ...&= маска клетки под ним
    /// 0x5668b7  push 0x3b0000 / push 4 / push 0x200  ; ④ ТЕХНИКА отряда, любое положение
    /// 0x566920  call 0x517340 / je                   ; ...только «это техника»
    /// 0x566959  and  edi, ...                        ; ...то же &=
    /// ```
    ///
    /// ⛔ **Проход ③ отличается от прохода ② ТОЛЬКО третьей маской** — `0x10000` против `0x20000`.
    /// Слить их в один значит проверить у пассажира клетку под ним, которой у него нет, и потерять
    /// проверку «мой носитель тоже наш» ([`Self::party_carriers_are_ours`]).
    ///
    /// **Предикат прохода ④ РАЗВЕДАН и больше не UNRESOLVED.** `[ДИЗ 0x517340: xor eax,eax;
    /// cmp dword ptr [ecx+0x34], eax; sete al]` — это `прототип+0x34 == 0`, парный к
    /// `sub_517300` (`== 1`, «робот», [`crate::logic::hack::is_robot`]). У порта это
    /// [`PopulationPlacement::is_tech`], и техника отряда наконец считается: до `N2` она
    /// исключалась именно ссылкой на нерасшифрованный предикат.
    ///
    /// ⚠️ **`is_gone` — решение порта, и оно остаётся.** У оригинала обычная смерть снимает запись
    /// (`R4c`), а `FeralCarDeathStrategy` отвечает `0` и оставляет её; погибшая машина иначе
    /// заперла бы отряд на карте навсегда.
    #[must_use]
    pub(in crate::level::scene) fn party_joint_masks(&self) -> Vec<(usize, usize, u32)> {
        let Some(grid) = self.grid.as_ref() else {
            return Vec::new();
        };
        let joint_of = |hex: usize| {
            grid.hexes
                .get(hex)
                .and_then(|cell| grid.property_of(cell))
                .map_or(0, |property| property.joint)
        };
        // ③ `(0x100, 4, 0x10000)` — пешие отряда, каждый по клетке под ногами.
        let on_foot = self
            .entities
            .walk(
                registry::KIND_PEOPLE,
                u32::from(registry::TEAM_PLAYER_SQUAD),
                registry::PLACE_ON_MAP,
            )
            .map(|(number, entry)| (number, entry.payload().placement()));
        // ④ `(0x200, 4, 0x3B0000)` — техника отряда ЛЮБОГО положения, но только «это техника».
        let vehicles = self
            .entities
            .walk(
                registry::KIND_VEHICLE,
                u32::from(registry::TEAM_PLAYER_SQUAD),
                registry::ANY_PLACE,
            )
            .map(|(number, entry)| (number, entry.payload().placement()))
            .filter(|(_, placement)| placement.is_tech);
        on_foot
            .chain(vehicles)
            .filter(|(_, placement)| !placement.is_gone())
            .map(|(number, placement)| (number, placement.hex, joint_of(placement.hex)))
            .collect()
    }

    /// **`N2.5`: первый проход `sub_566740`** — «отряд вообще не пуст».
    ///
    /// `[ДИЗ 0x566746: push 0x3b0000; push 4; push 0x700]`, и всё, что с ним делают, — сравнивают
    /// начало с концом (`[ДИЗ 0x566775]`, `[ДИЗ 0x56677D]`): пусто → `[ДИЗ 0x5669AA: xor al,al]`.
    ///
    /// ⚠️ Маска вида здесь `0x700`, а не `0x100`: техника и торговцы отряда тоже считаются «отряд
    /// не пуст». Это единственный из четырёх проходов с широкой маской вида.
    #[must_use]
    pub(in crate::level::scene) fn party_is_not_empty(&self) -> bool {
        self.entities
            .walk(
                registry::ANY_KIND,
                u32::from(registry::TEAM_PLAYER_SQUAD),
                registry::ANY_PLACE,
            )
            .next()
            .is_some()
    }

    /// **`N2.5`: второй проход `sub_566740`** — «у каждого нашего пассажира носитель тоже наш».
    ///
    /// ```text
    /// 0x566786  push 0x20000 / push 4 / push 0x100   ; ⚠️ третья маска ровно 0x20000
    /// 0x5667e4  call [eax+0x14]                      ; слот 5 -- привести к человеку
    /// 0x5667e9  je 0x566809                          ; ...не человек -- пропустить
    /// 0x5667f4  call 0x515ee0                        ; его носитель
    /// 0x5667fb  call 0x516670 / cmp eax, 4
    /// 0x566803  jne 0x5669aa                         ; ...сторона носителя не 4 -> НЕЛЬЗЯ
    /// ```
    ///
    /// ⛔ Отличается от прохода ③ ТОЛЬКО третьей маской, и в этом весь его смысл: у пассажира
    /// клетки под ногами нет, зато есть носитель, который обязан быть в отряде — иначе отряд ушёл
    /// бы с уровня, оставив бойца во вражеской машине.
    #[must_use]
    pub(in crate::level::scene) fn party_carriers_are_ours(&self) -> bool {
        self.entities
            .walk(
                registry::KIND_PEOPLE,
                u32::from(registry::TEAM_PLAYER_SQUAD),
                registry::PLACE_IN_CARRIER,
            )
            .all(|(_, entry)| {
                // ⚠️ **Протухшая ссылка не запирает уровень.** У оригинала `sub_515EE0` отдаёт
                // УКАЗАТЕЛЬ, и «носителя нет» невыразимо; у порта там номер, и слот носителя мог
                // освободиться. Такой пассажир считается пешим (проход ② его пропускает), а не
                // поводом к вечному отказу без единого слова игроку. Достижимо это состояние
                // не должно быть вовсе — [`Self::leave_any_carrier`] и
                // [`Self::forget_body_number`] закрывают обе стороны, — но цена ошибки здесь
                // «отряд заперт на карте навсегда», и страховка дешевле.
                match entry.payload().carrier() {
                    None => true,
                    Some(carrier) => match self.entities.entry(carrier) {
                        None => true,
                        Some(owner) => owner.word().team() == registry::TEAM_PLAYER_SQUAD,
                    },
                }
            })
    }

    /// «Может ли отряд уйти с карты прямо сейчас» — the slot he would leave through, and the
    /// destination's `LevelName` for the question to name.
    ///
    /// Three steps, all of them the original's:
    ///
    /// 1. [`transitions::shared_joint_mask`] over [`Self::party_joint_masks`] — `sub_566740`'s
    ///    `and edi, [property+0xc]` accumulator, so the WHOLE party must share one crossing patch.
    /// 2. [`transitions::slots_of_mask`] — the bits of that mask, `sub_526E50`'s own per-bit walk.
    /// 3. [`resolve_exit`] — "does that slot lead anywhere shipped", which is what the original's
    ///    `dword_70FD74` slot `9` answers before `sub_569F30` will show the question at all.
    ///
    /// **C4 closed step 3's missing half.** It used to read: "the original's level manager also
    /// carries the script-driven `enable_level`/`disable_level` state, and this port has no script
    /// runtime, so every exit `levels.txt` declares is treated as OPEN". The runtime exists now, and
    /// [`Self::exit_destination`] asks it.
    ///
    /// **`N2.5`: проходов у `sub_566740` ЧЕТЫРЕ, и порядок между ними несущий.** Первые два —
    /// отказы, а не слагаемые накопителя: пустой отряд и пассажир в чужой машине отвечают
    /// `[ДИЗ 0x5669AA: xor al,al]` сразу, не доходя до маски перехода. Третий и четвёртый копят
    /// маску и приходят сюда через [`Self::party_joint_masks`].
    #[must_use]
    pub(in crate::level::scene) fn party_exit(&self) -> Option<(u8, String)> {
        // ① `[ДИЗ 0x566746]` и ② `[ДИЗ 0x566786]` — оба отказывают раньше всякой маски.
        if !self.party_is_not_empty() || !self.party_carriers_are_ours() {
            return None;
        }
        let masks = self.party_joint_masks();
        let mask = transitions::shared_joint_mask(masks.iter().map(|&(_, _, mask)| mask))?;
        let table = LevelTable::load(&self.assets).ok()?;
        transitions::slots_of_mask(mask).find_map(|slot| {
            let destination = self.exit_destination(&table, slot)?;
            let named = table
                .get(&destination)
                .map_or(destination.clone(), |entry| entry.display_name.clone());
            Some((slot, named))
        })
    }

    /// **The third test of `sub_5498A0`, the one this port did not have until C4: the campaign's
    /// own list of FORBIDDEN levels.**
    ///
    /// `[ПСК]` slot 9 of the spawner runs three tests, in order, for the first set bit `i` of the
    /// mask it is handed:
    ///
    /// 1. the bit is present in `*(dword_70FC4C + 16)`, the current map's active-zone mask;
    /// 2. `exit[i]` is neither empty nor `"none"`;
    /// 3. `sub_548C40(begin, end, exit[i]) == 0` — the destination is NOT forbidden.
    ///
    /// **Test 1 is the caller's**, and that is not a detail to skip:
    /// [`Campaign::query_exit`](crate::logic::campaign::Campaign::query_exit) deliberately does not
    /// check whether the zone exists on the map at all (the mask lives on the level, the campaign is
    /// a global — contract §3), so the mask handed to it MUST already be intersected with the map's
    /// own crossing points. Both callers here do that: [`Self::party_exit`] takes its slots out of
    /// [`transitions::shared_joint_mask`] (the hexes the party is standing on), and
    /// [`Self::open_exit_slots`] out of [`CrossingPoints::numbers`] (the zones the `.grid` declares).
    /// Forget it and an exit opens where there is no zone.
    ///
    /// Tests 2 and 3 are the campaign's, and [`resolve_exit`] carries this port's own fourth one
    /// ("does the destination ship a map at all"), which the original does not need because
    /// everything shipped with it.
    ///
    /// A campaign that is not on this level — nothing has created one yet, or a test reset it — is
    /// not allowed to shut anything: the answer then falls back to `levels.txt` alone, which is
    /// exactly the behaviour this method replaced.
    #[must_use]
    pub(in crate::level::scene) fn exit_destination(
        &self,
        table: &LevelTable,
        slot: u8,
    ) -> Option<String> {
        let ExitOutcome::Arrives { destination, .. } =
            resolve_exit(table, &self.level_name, slot, |name| {
                self.assets.has_level(name)
            })
        else {
            return None;
        };
        let bit = slot
            .checked_sub(1)
            .filter(|index| usize::from(*index) < crate::logic::levels::SLOTS)?;
        let verdict = crate::logic::campaign::peek(|campaign| {
            (campaign.current_level() == self.level_name).then(|| campaign.query_exit(1u32 << bit))
        });
        match verdict {
            // No campaign, or a campaign that is on another map: `levels.txt` alone, as before C4.
            None | Some(None) => Some(destination),
            // `disable_level(X)` filed the destination, or the cell reads `none`.
            Some(Some(None)) => None,
            Some(Some(Some(_))) => Some(destination),
        }
    }

    /// Which crossing-point slots of THIS map currently lead somewhere — ≙ the word
    /// `*(dword_70FC4C + 16)` that `sub_549CF0` rewrites and `sub_5498A0` reads back.
    ///
    /// Derived, never cached: see [`crate::logic::pol::world::ScriptWorld::refresh_exit_mask`]'s
    /// implementation for why this port has no word to cache it in. The zones come from the `.grid`
    /// ([`CrossingPoints`]) — test 1 of `sub_5498A0` — and each of them then goes through
    /// [`Self::exit_destination`] for tests 2 and 3.
    #[must_use]
    pub(in crate::level::scene) fn open_exit_slots(&self) -> Vec<u8> {
        let Some(grid) = self.grid.as_ref() else {
            return Vec::new();
        };
        let Ok(table) = LevelTable::load(&self.assets) else {
            return Vec::new();
        };
        CrossingPoints::from_grid(grid)
            .numbers()
            .filter(|&slot| self.exit_destination(&table, slot).is_some())
            .collect()
    }

    /// **Конец хода** ≙ `sub_56A420`'s `Enter` branch, and the whole of the 2026-08-16 live-run
    /// defect: the port used to run `turn_ring.end_turn_current()` here and nothing else, so a party
    /// standing on a crossing point simply watched the enemy move.
    ///
    /// **[ДИЗ]** `sub_56A420` `0x56A4A9..0x56A4C4`: `byte_70DBA4 || byte_70DC24` (DIK `0x1C`/`0x9C`,
    /// i.e. `Enter`/`NumpadEnter`) → ask the `endturn_hot` widget its slot-26 question → if it says
    /// yes, `*(GameForm + 24) = 6`. It does NOT end the turn itself; it parks a STATE, and
    /// `sub_569F30` — the form's own tick — is what acts on it:
    ///
    /// ```text
    /// case 6:  ... this[6] = 4;                      // pass the turn (the ordinary path)
    ///          if ( sub_566740(this + 344) )         // does the party stand on an exit?
    ///            if ( sub_550A90(gf_can_exit_level) ) // ...and does the player confirm?
    ///              { this[6] = 2; sub_50F660(...); } // then LEAVE instead
    /// ```
    ///
    /// So the exit REPLACES the turn pass (state `2` overwrites the `4` written a few lines above),
    /// and a «нет» leaves the already-written `4` standing — which is why the `No` arm below still
    /// ends the turn. That ordering is not decoration: the party lands on the destination's crossing
    /// patch, which on 70 of 87 shipped transitions is the SAME patch that leads back
    /// ([`crate::logic::transitions`]'s module doc), so without the question every end-of-turn on
    /// arrival would bounce the party straight back where it came from.
    pub(in crate::level::scene) fn request_end_turn(&mut self) {
        let Some((slot, destination)) = self.party_exit() else {
            self.turn_ring.end_turn_current();
            return;
        };
        let (width, height) = self.ui_canvas_i32();
        // `sub_492000(buf, str_res("gf_can_exit_level"), sub_5229E0(dest))` -- one `%s`, the
        // destination's `LevelName` column. Substituted rather than formatted: the sentence is
        // shipped data, and `format!` cannot take a runtime template.
        let sentence = self
            .strings
            .get(EXIT_LEVEL_QUESTION_KEY)
            .replacen("%s", &destination, 1);
        let Some(question) = crate::shell::question_box::QuestionBox::ask(
            &self.assets,
            &self.strings,
            sentence,
            (width, height),
        ) else {
            // No `QuestionBox.txt` -> the player cannot be asked, and a player who cannot be asked
            // must not be moved to another map behind his back. The turn passes as it always did.
            eprintln!(
                "kdr level {}: exit {slot} -> {destination:?}: no QuestionBox to ask with; ending the turn instead",
                self.level_name
            );
            self.turn_ring.end_turn_current();
            return;
        };
        let assets = question.assets();
        let (pictures, fonts) = (assets.pictures, assets.fonts);
        for picture in &pictures {
            self.ensure_picture(picture);
        }
        for face in &fonts {
            self.ensure_font(face);
        }
        eprintln!(
            "kdr level {}: end turn: the party shares crossing point {slot} -> {destination:?}; asking",
            self.level_name
        );
        self.exit_question = Some(ExitQuestion { question, slot });
    }

    /// One input event while «выйти на уровень?» is up — the exact shape of
    /// [`Self::pump_ingame_menu`]'s own modal-question block, and modal for the same reason: the
    /// original's `sub_550A90` runs its own loop and nothing underneath it sees the mouse.
    ///
    /// `Some(cmd)` means the event was CONSUMED. `yes` goes through [`Self::go_through_exit`] right
    /// here, with the caller's presenter, so the destination's loading screen is drawn by the same
    /// path the number-row shortcut and a fresh game start use.
    pub(in crate::level::scene) fn pump_exit_question(
        &mut self,
        event: &UiEvent,
        present: Option<&mut (dyn Presenter + '_)>,
    ) -> Option<SceneCmd> {
        use crate::shell::question_box::Answer;

        self.layout_overlays();
        let point = self.cursor_screen.map(|(x, y)| (x as i32, y as i32));
        // ⌨️ Both inputs of the one answer, exactly as in [`Self::pump_ingame_menu`]: the mouse
        // (slot 41, `sub_476CC0`) and `Y`/`N` (slot 37, `sub_477370`) write the same
        // `QuestionBox+0x60`, so they share the one outcome `match` below.
        let (answer, slot) = match event {
            UiEvent::MouseButton {
                button: UiMouseButton::Left,
                state,
            } => {
                // Swallowed even before the first `CursorPosition`, exactly as the menu's box does:
                // a click must never fall through a modal question into the tactical world.
                let (Some((x, y)), Some(pending)) = (point, self.exit_question.as_mut()) else {
                    return Some(SceneCmd::Continue);
                };
                if *state == UiElementState::Pressed {
                    pending.question.on_mouse_down(x, y);
                    return Some(SceneCmd::Redraw);
                }
                (pending.question.on_mouse_up(x, y), pending.slot)
            }
            // `Y`/`N` -- see [`crate::shell::question_box::QuestionBox::on_event`]. Any OTHER key
            // is still swallowed unanswered, `Esc` included.
            UiEvent::Key { .. } => {
                let Some(pending) = self.exit_question.as_mut() else {
                    return Some(SceneCmd::Continue);
                };
                match pending.question.on_event(event) {
                    Answer::Pending => return Some(SceneCmd::Continue),
                    answered => (answered, pending.slot),
                }
            }
            // Window-level events belong to the window (`Focused` in particular is what cancels a
            // press the player Alt-Tabbed away from -- see [`QuestionBox::on_focus_lost`]).
            UiEvent::Resized { .. }
            | UiEvent::ScaleFactorChanged { .. }
            | UiEvent::Focused(_)
            | UiEvent::Close
            | UiEvent::CursorPosition { .. } => return None,
            // Everything else: the question has to be answered.
            _ => return Some(SceneCmd::Continue),
        };
        match answer {
            Answer::Yes => {
                self.exit_question = None;
                self.captured = false;
                self.pressed.clear();
                Some(self.go_through_exit(slot, present))
            }
            // `sub_569F30` left `this[6] = 4` standing: the turn passes, the party stays.
            Answer::No => {
                self.exit_question = None;
                self.turn_ring.end_turn_current();
                Some(SceneCmd::Redraw)
            }
            Answer::Pending => Some(SceneCmd::Redraw),
        }
    }

    /// **V1b** — один ввод, пока висит «Взять %s в команду?».
    ///
    /// Форма — [`Self::pump_exit_question`] буквально, и по той же причине: у оригинала это
    /// модальный вызов (`sub_5C71E0`), под которым мир не видит мыши. Отличие ровно одно и
    /// намеренное: **ответ здесь ничего не выполняет, а только записывается**. Забирает его акт
    /// `add_hero`, который всё это время держит очередь актов
    /// ([`crate::logic::pol::act_entity::recruit_update`]) — так и у оригинала, где вступление
    /// стоит следующей строкой после вопроса, внутри одной функции.
    pub(in crate::level::scene) fn pump_recruit_question(
        &mut self,
        event: &UiEvent,
    ) -> Option<SceneCmd> {
        use crate::shell::question_box::Answer;

        self.layout_overlays();
        let point = self.cursor_screen.map(|(x, y)| (x as i32, y as i32));
        let answer = match event {
            UiEvent::MouseButton {
                button: UiMouseButton::Left,
                state,
            } => {
                let (Some((x, y)), Some(pending)) = (point, self.recruit_question.as_mut()) else {
                    return Some(SceneCmd::Continue);
                };
                if *state == UiElementState::Pressed {
                    pending.question.on_mouse_down(x, y);
                    return Some(SceneCmd::Redraw);
                }
                pending.question.on_mouse_up(x, y)
            }
            UiEvent::Key { .. } => {
                let Some(pending) = self.recruit_question.as_mut() else {
                    return Some(SceneCmd::Continue);
                };
                match pending.question.on_event(event) {
                    Answer::Pending => return Some(SceneCmd::Continue),
                    answered => answered,
                }
            }
            UiEvent::Resized { .. }
            | UiEvent::ScaleFactorChanged { .. }
            | UiEvent::Focused(_)
            | UiEvent::Close
            | UiEvent::CursorPosition { .. } => return None,
            _ => return Some(SceneCmd::Continue),
        };
        let said = match answer {
            Answer::Yes => true,
            Answer::No => false,
            Answer::Pending => return Some(SceneCmd::Redraw),
        };
        if let Some(pending) = self.recruit_question.as_mut() {
            pending.answer = Some(said);
            eprintln!(
                "kdr level {}: «Взять {} в команду?» -- {}",
                self.level_name,
                pending.sys_id,
                if said { "да" } else { "нет" }
            );
        }
        Some(SceneCmd::Redraw)
    }

    /// **п.30 аудита (§D): поднять вопрос увольнения** — голова `sub_589E10` до
    /// модального окна: `sub_5230E0("if_can_dismiss")` → `sub_492000(шаблон, ИМЯ героя)`
    /// (`sub_5B23E0`/`sub_52B5B0` — поле `+16`, отображаемое имя) → `sub_550A90` —
    /// показать «да/нет».
    ///
    /// `[ДАН]` `str_res.txt:111`: `if_can_dismiss` = «Вы действительно хотите уволить %s?».
    /// Второй гейт — выбранный боец обязан быть КОМАНДОЙ ИГРОКА: хвост `sub_589E10` зовёт
    /// `sub_5287F0(тело, 8)`, а смена стороны отказывает всему, что не сторона `4`.
    pub(in crate::level::scene) fn ask_dismiss_selected_hero(&mut self) {
        let Some(index) = self.selected else {
            return;
        };
        let Some(placement) = self.try_body(index) else {
            return;
        };
        if placement.team != squad::PLAYER_TEAM {
            return;
        }
        // Байт `+108` == `!cannot_dismiss`: `yes` в данных стоит ровно у `player`.
        if placement.cannot_dismiss {
            return;
        }
        let sys_id = placement.sys_name.clone();
        let shown = {
            let name = placement.display_name.clone();
            if name.trim().is_empty() {
                sys_id.clone()
            } else {
                name
            }
        };
        let text = str_res::format1(self.strings.get("if_can_dismiss"), &shown);
        let (width, height) = self.ui_canvas_i32();
        let Some(question) = crate::shell::question_box::QuestionBox::ask(
            &self.assets,
            &self.strings,
            text,
            (width, height),
        ) else {
            return;
        };
        let assets = question.assets();
        let (pictures, fonts) = (assets.pictures, assets.fonts);
        for picture in &pictures {
            self.ensure_picture(picture);
        }
        for face in &fonts {
            self.ensure_font(face);
        }
        self.dismiss_question = Some(DismissQuestion { question, sys_id });
    }

    /// **п.30 аудита (§D): один ввод, пока висит «уволить %s?»** — форма
    /// [`Self::pump_recruit_question`] буквально. Отличие одно: ответ исполняется ЗДЕСЬ,
    /// акта-получателя нет — у `sub_589E10` всё делается синхронно под модальным окном.
    ///
    /// «Да» — хвост `sub_589E10`: закрыть экран героя (vt-вызовы формы), перевести бойца
    /// `4 → 8` и разослать реплики `dismiss`/`leave` (`sub_5287F0` + события `44`/`45`) —
    /// у порта это ровно [`Self::squad_remove`], второй писатель того же перехода.
    /// «Нет» — только снять окно (`sub_550A90`, вернувшего «нет», ничего не следует).
    pub(in crate::level::scene) fn pump_dismiss_question(
        &mut self,
        event: &UiEvent,
    ) -> Option<SceneCmd> {
        use crate::logic::pol::world::ScriptWorld as _;
        use crate::logic::screens::GameScreenState;
        use crate::shell::question_box::Answer;

        self.layout_overlays();
        let point = self.cursor_screen.map(|(x, y)| (x as i32, y as i32));
        let answer = match event {
            UiEvent::MouseButton {
                button: UiMouseButton::Left,
                state,
            } => {
                let (Some((x, y)), Some(pending)) = (point, self.dismiss_question.as_mut()) else {
                    return Some(SceneCmd::Continue);
                };
                if *state == UiElementState::Pressed {
                    pending.question.on_mouse_down(x, y);
                    return Some(SceneCmd::Redraw);
                }
                pending.question.on_mouse_up(x, y)
            }
            UiEvent::Key { .. } => {
                let Some(pending) = self.dismiss_question.as_mut() else {
                    return Some(SceneCmd::Continue);
                };
                match pending.question.on_event(event) {
                    Answer::Pending => return Some(SceneCmd::Continue),
                    answered => answered,
                }
            }
            UiEvent::Resized { .. }
            | UiEvent::ScaleFactorChanged { .. }
            | UiEvent::Focused(_)
            | UiEvent::Close
            | UiEvent::CursorPosition { .. } => return None,
            _ => return Some(SceneCmd::Continue),
        };
        match answer {
            Answer::Yes => {
                let pending = self
                    .dismiss_question
                    .take()
                    .expect("окно висит — проверено выше");
                let sys_id = pending.sys_id.clone();
                // Экран героя закрывается ПЕРВЫМ: хвост `sub_589E10` гасит форму до смены
                // стороны (vt-слоты 16/20/24 формы и `sub_58A140`).
                self.open_screen(GameScreenState::None);
                // Сущностная половина + реплики + роспись отряда + строка ленты — всё в
                // [`Self::squad_remove`], порте `sub_5C71A0`.
                self.squad_remove(&sys_id);
                Some(SceneCmd::Redraw)
            }
            Answer::No => {
                self.dismiss_question = None;
                Some(SceneCmd::Redraw)
            }
            Answer::Pending => Some(SceneCmd::Redraw),
        }
    }

    /// **N5.** Один ввод, пока висит «Вы желаете отдать предметы?» — форма
    /// [`Self::pump_recruit_question`] буквально: вопрос модален и ест ввод, ответ только
    /// ЗАПИСЫВАЕТСЯ, а забирает его кампания в своём следующем кадре
    /// ([`ScriptWorld::bring_answer`]).
    pub(in crate::level::scene) fn pump_bring_question(
        &mut self,
        event: &UiEvent,
    ) -> Option<SceneCmd> {
        use crate::shell::question_box::Answer;

        self.layout_overlays();
        let point = self.cursor_screen.map(|(x, y)| (x as i32, y as i32));
        let answer = match event {
            UiEvent::MouseButton {
                button: UiMouseButton::Left,
                state,
            } => {
                let (Some((x, y)), Some(pending)) = (point, self.bring_question.as_mut()) else {
                    return Some(SceneCmd::Continue);
                };
                if *state == UiElementState::Pressed {
                    pending.question.on_mouse_down(x, y);
                    return Some(SceneCmd::Redraw);
                }
                pending.question.on_mouse_up(x, y)
            }
            // `Y`/`N` — [ДИЗ 0x477387..0x4773A7], как у всех вопросов порта.
            UiEvent::Key { .. } => {
                let Some(pending) = self.bring_question.as_mut() else {
                    return Some(SceneCmd::Continue);
                };
                match pending.question.on_event(event) {
                    Answer::Pending => return Some(SceneCmd::Continue),
                    answered => answered,
                }
            }
            UiEvent::Resized { .. }
            | UiEvent::ScaleFactorChanged { .. }
            | UiEvent::Focused(_)
            | UiEvent::Close
            | UiEvent::CursorPosition { .. } => return None,
            _ => return Some(SceneCmd::Continue),
        };
        let said = match answer {
            Answer::Yes => true,
            Answer::No => false,
            Answer::Pending => return Some(SceneCmd::Redraw),
        };
        if let Some(pending) = self.bring_question.as_mut() {
            pending.answer = Some(said);
            eprintln!(
                "kdr level {}: «отдать {} ({})?» -- {}",
                self.level_name,
                pending.item,
                pending.who,
                if said { "да" } else { "нет" }
            );
        }
        Some(SceneCmd::Redraw)
    }

    /// Leaves the current level through exit slot `slot`: the scene-command wrapper around
    /// [`Self::arrive_through_exit`], and nothing else.
    ///
    /// ⛔ **Единственный вызывающий — «да» модального вопроса** ([`Self::pump_exit_question`]),
    /// то есть конец хода на стыке. `Shift`+цифра, которая держала этот вход с M3, УДАЛЕНА
    /// Она уводила игрока с карты по голой цифре (живой прогон, `china_town`
    /// `exit_1` = «Свободная зона»), а цифры в оригинале выделяют бойцов и только их
    /// (`sub_569D80`).
    pub(in crate::level::scene) fn go_through_exit(
        &mut self,
        slot: u8,
        // ⚠️ `dyn Presenter + '_`, а не `dyn Presenter` — см. `with_loading_screen`: склеенные
        // времена жизни делают переодалживание из `SceneCtx` невозможным.
        present: Option<&mut (dyn Presenter + '_)>,
    ) -> SceneCmd {
        match self.arrive_through_exit(slot, present) {
            Some(next) => SceneCmd::Switch(SceneNode::Gpu(Box::new(next))),
            None => SceneCmd::Redraw,
        }
    }

    /// Строит сцену НАЗНАЧЕНИЯ для выхода через слот `slot`, или `None`, если уходить некуда
    /// (слот пуст, карта не поставлена, загрузка упала) — тогда игрок остаётся, а причина уходит
    /// в stderr в том же стиле, что и `-entry`/`-phase`.
    ///
    /// Thin by design — [`crate::logic::transitions::resolve_exit`] carries every rule about what
    /// a slot means; this only translates its answer into scene actions. On `ExitOutcome::Arrives`,
    /// the OLD scene is not kept around in any closure: building `next` only borrows
    /// `self.assets`/`self.level_name` (both copied out before `self` is discarded), and
    /// `SceneDriver::apply` (`skin_ui::scene`) drops the previous `SceneNode` outright when it
    /// overwrites its `scene` field with the `SceneCmd::Switch` payload the caller returns.
    ///
    /// `present` — ручной Present из [`SceneCtx`], который отдаёт драйвер (`skin_ui::window`).
    /// Через него переход между картами показывает ТОТ ЖЕ экран загрузки, что и запуск игры: этот
    /// метод — единственное место в порте, где уровень грузится не из [`crate::shell::loading_screen::
    /// LoadingScene`], а прямо внутри обработчика события, и держатель-сцену сюда не вставить (у
    /// перехода уже есть живая сцена, и она сама себя заменяет). Именно поэтому презентер и стал
    /// параметром `SceneCtx`, а не приватным делом одной сцены.
    ///
    /// Отделено от [`Self::go_through_exit`] ради ТЕСТА: `SceneCmd::Switch(SceneNode::Gpu(..))`
    /// снаружи непрозрачен, и пока прибывшую сцену нельзя было достать, живой дефект «фигурка не
    /// двигается на новой карте» никакой тест поймать не мог. Это ТА ЖЕ функция, которую жмёт
    /// «да», а не её копия.
    pub(in crate::level::scene) fn arrive_through_exit(
        &mut self,
        slot: u8,
        present: Option<&mut (dyn Presenter + '_)>,
    ) -> Option<GameScene> {
        let table = match LevelTable::load(&self.assets) {
            Ok(table) => table,
            Err(error) => {
                eprintln!(
                    "kdr level {}: exit {slot}: cannot read levels.txt: {error}",
                    self.level_name
                );
                return None;
            }
        };
        let assets = self.assets.clone();
        let outcome = resolve_exit(&table, &self.level_name, slot, |name| {
            assets.has_level(name)
        });
        match outcome {
            ExitOutcome::NoExit => {
                eprintln!(
                    "kdr level {}: exit {slot} leads nowhere; staying",
                    self.level_name
                );
                None
            }
            ExitOutcome::UnshippedDestination(destination) => {
                eprintln!(
                    "kdr level {}: exit {slot} leads to {destination:?}, which ships no map; staying",
                    self.level_name
                );
                None
            }
            ExitOutcome::Arrives {
                destination,
                crossing,
            } => {
                let from = self.level_name.clone();
                // A5: `on_leave_level(<from>[, <to>])`. Emitted BEFORE the next level is built,
                // because the whole point of `trigger clear_nturns_a = on_leave_level(h_house) | …
                // : reset(nturns)` is to run while the campaign still thinks it is on `h_house` --
                // the new level's own `context` announcement happens inside the load below.
                //
                // The second argument is read as the DESTINATION: `a_system.act:137` writes
                // `on_leave_level(pd_5floor,plaza) | on_leave_level(pd_5floor,…)`, and nothing else
                // that pair could mean fits the file.
                //
                // (дверь_08): сразу за сигналом ухода доигрываются мгновенные акты
                // СИГНАЛА (`leave_level_flushing_signal`) — `clear_nturns_a`'s `reset(nturns)`
                // обязан лечь в счётчик ДО того, как новый уровень объявит свой context, иначе
                // `context(china_town) & nturns = 1 & …` перевзводится устаревшей единицей и
                // дверь открывается актом дважды за визит. ⚠️ только сигнальный
                // хвост — чужие акты (хвост стартовой сцены, отложенный `inc(nturns)`
                // закончившегося хода) переживают шов нетронутыми и доигрывают по кадру на
                // новой карте; флеш всего мгновенного префикса схлопывал транзиент счётчика
                // в один кадр (регресс c0cb1009, `ending_a_turn`). Актам уходит ЭТА сцена —
                // она ещё жива (реестр сдаётся ниже).
                let assets = std::rc::Rc::clone(&self.assets);
                crate::logic::pol::runtime::with(&assets, |campaign| {
                    campaign.leave_level_flushing_signal(&from, Some(&destination), self);
                });
                // M4 (party transfer): the squad this level ended up with -- carried in unchanged,
                // or formed fresh from `from`'s own spawn table -- rides along into `destination`,
                // landing on the destination's own crossing point (or, for a one-way stub declaring
                // none, `squad::land`'s whole-grid-centroid fallback).
                let incoming = Incoming {
                    // Не `self.squad` как есть: в нём лежит СОСТАВ отряда, снятый на загрузке,
                    // а поза каждого бойца живёт на теле (`PopulationPlacement`) и с тех пор
                    // менялась кнопками бега/приседа. См. `Self::carried_squad`.
                    squad: self.carried_squad(),
                    landing_point: crossing.map(|point| point.point),
                    // L7-б: камера уезжает на новую карту вместе с отрядом.
                    camera_pose: Some(self.camera.pose()),
                    // И генератор тоже — он один на весь запуск, как у движка.
                    rng: Some(self.rng),
                    // Реестр карт переезжает вместе с отрядом (sub_52C870).
                    maps: Some((self.visited_levels.clone(), self.navigation_dirty)),
                    // D16: кошелёк кампании — тем же поездом (52BAD0 — синглтон запуска).
                    purse: Some(self.purse),
                    // D17: справочник знаний — архив запуска (50EC10 — часть сохранения).
                    handbook: Some(self.handbook.clone()),
                };
                // `R8`: реестр переезжает сам — сцена сдаёт его в держатель, и конструктор
                // назначения берёт в аренду РОВНО ЕГО ([`super::entities`] — там протокол целиком).
                // Сдаются они ДО постройки `next`: тот при загрузке сносит из реестра чужих
                // ([`level_enter_sweep`]), и это должно случиться с реестром, на который `self`
                // уже не смотрит. Между сдачей и приёмником `self` тел не читает — бойцы сняты
                // выше, в `carried_squad`.
                // Уход с карты — событие 0 спавнера — пишет `saves\levels.dat`
                // ([`crate::logic::levels_dat`]); снимок берётся ДО постройки назначения.
                crate::logic::levels_dat::write_on_leave();
                self.stow_entities_for_arrival();
                let assets = self.assets.clone();
                let system_config = self.system_config.clone();
                let next = match crate::shell::loading_screen::with_loading_screen(
                    &assets,
                    &destination,
                    present,
                    |progress| {
                        GameScene::load_arriving(
                            assets.clone(),
                            &destination,
                            incoming,
                            &system_config,
                            progress,
                        )
                    },
                ) {
                    Ok(scene) => scene,
                    Err(error) => {
                        // Неудачная перезагрузка — сцена остаётся жить на ЭТОЙ карте, реестр ей
                        // нужен обратно ([`super::entities::unstow`]).
                        self.entities_give_back();
                        eprintln!(
                            "kdr level {from}: exit {slot} to {destination:?} failed to load: {error}"
                        );
                        return None;
                    }
                };
                // ⛔ L7-б: рамки по точке входа здесь БОЛЬШЕ НЕТ. `aim_camera_at_entry` был приёмом
                // порта, у оригинала такого шага не существует вовсе: заход на любую карту идёт
                // через состояние `0` игровой формы — выделить бойца и навести на него
                // (`sub_569F30`, отчёт §2), а камера при этом приезжает с предыдущей карты.
                // Флаг `-entry N` этот приём сохраняет как отладочный, и только как отладочный.
                match crossing {
                    Some(point) => eprintln!(
                        "kdr level {from}: exit {slot} -> {destination:?}, landing on crossing point {} (leads_back={})",
                        point.point, point.leads_back
                    ),
                    None => eprintln!(
                        "kdr level {from}: exit {slot} -> {destination:?}, one-way (destination declares no entry back)"
                    ),
                }
                Some(next)
            }
        }
    }

    /// Исполнить отложенную смену сцены на форму меню ([`Self::pending_shell_menu`]), если она
    /// запрошена: `[ДИЗ]` такт 2 `WinGameAct` делает `sub_47B240(sub_403D20(), off_6F28AC)` —
    /// снос уровня уходом на `CreditsMenu`. `None` — запроса нет.
    pub(in crate::level::scene) fn serve_pending_shell_menu(&mut self) -> Option<SceneCmd> {
        let form = self.pending_shell_menu.take()?;
        self.captured = false;
        self.pressed.clear();
        Some(SceneCmd::Switch(SceneNode::Canvas(Box::new(
            MenuScene::open(
                self.assets.clone(),
                form,
                crate::core::config::registry_snapshot(),
            ),
        ))))
    }

    /// **`level(X)` — the script carries the party off this map.** The scene-command wrapper
    /// around [`Self::arrive_at_named_level`], the way [`Self::go_through_exit`] is around
    /// [`Self::arrive_through_exit`], and split from it for the same reason: a `SceneCmd::Switch` is
    /// opaque even to its creator, so a test can only see the arriving scene through the inner half.
    pub(in crate::level::scene) fn go_to_named_level(
        &mut self,
        destination: &str,
        present: Option<&mut (dyn Presenter + '_)>,
    ) -> SceneCmd {
        match self.arrive_at_named_level(destination, present) {
            Some(next) => SceneCmd::Switch(SceneNode::Gpu(Box::new(next))),
            None => SceneCmd::Redraw,
        }
    }

    /// Builds the scene of the level `level(X)` named — the twin of [`Self::arrive_through_exit`]
    /// that goes by NAME instead of by exit-zone number.
    ///
    /// **It passes no check, and that is the recon speaking, not a shortcut.**
    /// `docs/audit/recon-script-06-campaign.md` §Вопрос 2, verbatim: the ordinary way out
    /// (`sub_569F30` → `sub_566740` → the transition screen) must clear three tests — not in combat,
    /// the whole party on one exit zone, that zone permitted — and `level(X)` clears **none** of
    /// them: «ни боя, ни зон, ни списка запретов, ни `levels.txt` — увозит куда сказано и откуда
    /// угодно». Slot 8 (`sub_549ED0`) is three lines long and two of them are bookkeeping. So there
    /// is deliberately no `resolve_exit` here, no crossing-point resolve, and no consultation of the
    /// forbidden list — adding any of them would be inventing a rule the original does not have.
    ///
    /// The one thing it still needs is a place to PUT the party. `[ПСК]` slot 8 remembers the level
    /// it is leaving in `unk_70FD8C`, and the destination's spawner uses that name as the key of its
    /// `entry_N` lookup — which is exactly [`transitions::arrival`]. A destination that names no
    /// `entry_N` for this level lands with no entry point at all, and the camera keeps its default
    /// pose, the same as the seven one-way crossings out of the `*_temp` stubs.
    ///
    /// The port's own guard is the one `arrive_through_exit` also carries: a destination whose map
    /// is not shipped cannot be loaded, so it is diagnosed and the party stays. The original never
    /// needed it because everything shipped with it.
    pub(in crate::level::scene) fn arrive_at_named_level(
        &mut self,
        destination: &str,
        present: Option<&mut (dyn Presenter + '_)>,
    ) -> Option<GameScene> {
        let from = self.level_name.clone();
        if !self.assets.has_level(destination) {
            eprintln!("kdr level {from}: level({destination}) -- that map is not shipped; staying");
            return None;
        }
        // A5: `on_leave_level(<from>, <to>)`, raised BEFORE the next level is built, exactly as
        // `arrive_through_exit` raises it -- the whole point of a trigger written against it is to
        // run while the campaign still thinks it is here.
        // (дверь_08): и здесь мгновенные акты сигнала ухода доигрываются сразу
        // ([`crate::logic::pol::runtime::PolRuntime::leave_level_flushing_signal`]) — до
        // объявления context уровнем назначения; ⚠️ только сигнальный хвост,
        // чужие акты доигрывают по кадру (разбор — у брата выше).
        let assets = std::rc::Rc::clone(&self.assets);
        crate::logic::pol::runtime::with(&assets, |campaign| {
            campaign.leave_level_flushing_signal(&from, Some(destination), self);
        });
        let crossing = LevelTable::load(&self.assets)
            .ok()
            .and_then(|table| transitions::arrival(&table, destination, &from));
        let incoming = Incoming {
            squad: self.carried_squad(),
            landing_point: crossing.map(|point| point.point),
            // L7-б: та же камера, что и на переходе через выход.
            camera_pose: Some(self.camera.pose()),
            // И генератор тоже — он один на весь запуск, как у движка.
            rng: Some(self.rng),
            // Реестр карт переезжает вместе с отрядом (sub_52C870).
            maps: Some((self.visited_levels.clone(), self.navigation_dirty)),
            // D16: кошелёк кампании — тем же поездом (52BAD0 — синглтон запуска).
            purse: Some(self.purse),
            // D17: справочник знаний — архив запуска (50EC10 — часть сохранения).
            handbook: Some(self.handbook.clone()),
        };
        // `R8`: реестр сдаётся в держатель перед постройкой сцены назначения — тот же протокол,
        // что у [`Self::arrive_through_exit`], там же разбор.
        // И здесь уход с карты пишет `saves\levels.dat` — `level(X)` второй
        // носитель события 0 спавнера.
        crate::logic::levels_dat::write_on_leave();
        self.stow_entities_for_arrival();
        let assets = self.assets.clone();
        let system_config = self.system_config.clone();
        let next = match crate::shell::loading_screen::with_loading_screen(
            &assets,
            destination,
            present,
            |progress| {
                GameScene::load_arriving(
                    assets.clone(),
                    destination,
                    incoming,
                    &system_config,
                    progress,
                )
            },
        ) {
            Ok(scene) => scene,
            Err(error) => {
                self.entities_give_back();
                eprintln!("kdr level {from}: level({destination}) failed to load: {error}");
                return None;
            }
        };
        // ⛔ L7-б: рамки по точке входа тут больше нет -- см. `arrive_through_exit`.
        match crossing {
            Some(point) => eprintln!(
                "kdr level {from}: level({destination}), landing on crossing point {}",
                point.point
            ),
            None => {
                eprintln!("kdr level {from}: level({destination}), no entry point back from {from}")
            }
        }
        Some(next)
    }
}
