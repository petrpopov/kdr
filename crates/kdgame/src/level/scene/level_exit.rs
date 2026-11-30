//! Выход отряда и смена уровня: вопросы выхода, найма, роспуска, привода; переходы между уровнями.

use super::transit_map::{open_arrival, TransitDeparture, TransitStep};
use crate::level::assets::LevelAssets;
use crate::level::scene::*;

impl GameScene {
    /// Третий и четвёртый проходы `sub_566740` — маски перехода тех, кто СТОИТ на клетке; номер
    /// тела и её гекс отдаются вместе с маской, чтобы проверка (и строка `kdr level …: end turn:`)
    /// видела числа, а не приговор.
    /// ```text
    /// 0x566814  push 0x10000 / push 4 / push 0x100   ; ③ пешие отряда
    /// 0x566824  or   edi, 0xffffffff                 ; ...накопитель = -1
    /// 0x5668a9  and  edi, [eax + ecx*8 + 0xc]        ; ...&= маска клетки под ним
    /// 0x5668b7  push 0x3b0000 / push 4 / push 0x200  ; ④ ТЕХНИКА отряда, любое положение
    /// 0x566920  call 0x517340 / je                   ; ...только «это техника»
    /// 0x566959  and  edi, ...                        ; ...то же &=
    /// ```
    /// ⛔ Проход ③ отличается от ② ТОЛЬКО третьей маской (`0x10000` против `0x20000`): слить —
    /// проверить у пассажира клетку, которой нет, и потерять «мой носитель тоже наш»
    /// ([`Self::party_carriers_are_ours`]). Предикат ④: `[ДИЗ 0x517340: xor eax,eax; cmp dword ptr
    /// [ecx+0x34], eax; sete al]` — `прототип+0x34 == 0`, парный к `sub_517300` (`== 1`, «робот»,
    /// [`crate::logic::hack::is_robot`]); у порта [`PopulationPlacement::is_tech`](crate::logic::placement::PopulationPlacement::is_tech). ОТСТУПЛЕНИЕ:
    /// `is_gone` — решение порта: `FeralCarDeathStrategy` отвечает `0` и оставляет запись; погибшая
    /// машина иначе заперла бы отряд на карте навсегда.
    #[must_use]
    pub(in crate::level::scene) fn party_joint_masks(&self) -> Vec<(usize, usize, u32)> {
        let Some(grid) = self.world.grid.as_ref() else {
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
            .world
            .entities
            .walk(
                registry::KIND_PEOPLE,
                u32::from(registry::TEAM_PLAYER_SQUAD),
                registry::PLACE_ON_MAP,
            )
            .map(|(number, entry)| (number, entry.payload().placement()));
        // ④ `(0x200, 4, 0x3B0000)` — техника отряда ЛЮБОГО положения, но только «это техника».
        let vehicles = self
            .world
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

    /// `N2.5`: первый проход `sub_566740` — «отряд вообще не пуст». `{ДИЗ 0x566746: push 0x3b0000; push 4; push 0x700}`, с ним сравнивают начало с концом (`{ДИЗ 0x566775}`, `{ДИЗ 0x56677D}`): пусто → `{ДИЗ 0x5669AA: xor al,al}`.
    /// ⚠️ Маска вида `0x700`, не `0x100`: техника и торговцы отряда тоже делают «отряд не пуст»; единственный из четырёх проходов с широкой маской вида.
    #[must_use]
    pub(in crate::level::scene) fn party_is_not_empty(&self) -> bool {
        self.world
            .entities
            .walk(
                registry::ANY_KIND,
                u32::from(registry::TEAM_PLAYER_SQUAD),
                registry::ANY_PLACE,
            )
            .next()
            .is_some()
    }

    /// Второй проход `sub_566740` — «у каждого нашего пассажира носитель тоже наш».
    /// ```text
    /// 0x566786  push 0x20000 / push 4 / push 0x100   ; ⚠️ третья маска ровно 0x20000
    /// 0x5667e4  call [eax+0x14]                      ; слот 5 -- привести к человеку
    /// 0x5667e9  je 0x566809                          ; ...не человек -- пропустить
    /// 0x5667f4  call 0x515ee0                        ; его носитель
    /// 0x5667fb  call 0x516670 / cmp eax, 4
    /// 0x566803  jne 0x5669aa                         ; ...сторона носителя не 4 -> НЕЛЬЗЯ
    /// ```
    /// ⛔ Отличается от ③ ТОЛЬКО третьей маской: у пассажира клетки под ногами нет, зато есть
    /// носитель, который обязан быть в отряде, иначе отряд ушёл бы с уровня, оставив бойца во
    /// вражеской машине.
    #[must_use]
    pub(in crate::level::scene) fn party_carriers_are_ours(&self) -> bool {
        self.world
            .entities
            .walk(
                registry::KIND_PEOPLE,
                u32::from(registry::TEAM_PLAYER_SQUAD),
                registry::PLACE_IN_CARRIER,
            )
            .all(|(_, entry)| {
                // ⚠️ Протухшая ссылка не запирает уровень. У оригинала `sub_515EE0` отдаёт УКАЗАТЕЛЬ, и «носителя нет» невыразимо; у порта номер, слот носителя мог освободиться. Такой пассажир считается пешим (проход ② его пропускает), а не поводом к вечному отказу без слова игроку.
                // Достижимо не должно быть ([`Self::leave_any_carrier`] и [`Self::forget_body_number`] закрывают обе стороны), но цена ошибки — «отряд заперт на карте навсегда», страховка дешевле.
                match entry.payload().carrier() {
                    None => true,
                    Some(carrier) => match self.world.entities.entry(carrier) {
                        None => true,
                        Some(owner) => owner.word().team() == registry::TEAM_PLAYER_SQUAD,
                    },
                }
            })
    }

    /// «Может ли отряд уйти с карты сейчас» — слот выхода и `LevelName` назначения. Шаги
    /// оригинала: 1. [`transitions::shared_joint_mask`] по [`Self::party_joint_masks`] — накопитель
    /// `sub_566740` `and edi, [property+0xc]`: весь отряд делит один участок перехода; 2.
    /// [`transitions::slots_of_mask`] — побитовый обход `sub_526E50`; 3. [`resolve_exit`] — «ведёт
    /// ли слот куда-то в поставке» (слот `9` `dword_70FD74`, до вопроса `sub_569F30`). Скриптовые
    /// `enable_level`/`disable_level` — [`Self::exit_destination`]. У `sub_566740` ЧЕТЫРЕ прохода,
    /// порядок несущий: первые два — отказы (пустой отряд, пассажир в чужой машине → `[ДИЗ
    /// 0x5669AA: xor al,al]`), третий и четвёртый копят маску ([`Self::party_joint_masks`]).
    #[must_use]
    pub(in crate::level::scene) fn party_exit(&self) -> Option<(u8, String)> {
        // ① `{ДИЗ 0x566746}` и ② `{ДИЗ 0x566786}` — оба отказывают раньше всякой маски.
        if !self.party_is_not_empty() || !self.party_carriers_are_ours() {
            return None;
        }
        let masks = self.party_joint_masks();
        let mask = transitions::shared_joint_mask(masks.iter().map(|&(_, _, mask)| mask))?;
        let table = cached_level_table(&self.level.assets)?;
        transitions::slots_of_mask(mask).find_map(|slot| {
            let destination = self.exit_destination(&table, slot)?;
            let named = table
                .get(&destination)
                .map_or(destination.clone(), |entry| entry.display_name.clone());
            Some((slot, named))
        })
    }

    /// Третий тест `sub_5498A0`: список ЗАПРЕЩЁННЫХ уровней кампании. `{ПСК}` слот 9 спавнера по
    /// первому биту `i` маски: 1) бит в `*(dword_70FC4C + 16)` — активные зоны карты; 2) `exit[i]`
    /// не пуст и не `"none"`; 3) `sub_548C40(begin, end, exit[i]) == 0` — не запрещено. Тест 1 — на
    /// вызывающем: [`Campaign::query_exit`](crate::logic::campaign::Campaign::query_exit) зону на
    /// карте не проверяет (кампания глобальна), поэтому маска ДОЛЖНА быть пересечена с точками
    /// перехода: [`Self::party_exit`] берёт слоты из [`transitions::shared_joint_mask`],
    /// [`Self::open_exit_slots`] — из [`CrossingPoints::numbers`]. Тесты 2–3 — кампании;
    /// [`resolve_exit`] несёт четвёртый, портовый («поставляет ли назначение карту»). Без кампании
    /// на уровне ничего не запирается (откат к `levels.txt`).
    #[must_use]
    pub(in crate::level::scene) fn exit_destination(
        &self,
        table: &LevelTable,
        slot: u8,
    ) -> Option<String> {
        let ExitOutcome::Arrives { destination, .. } =
            resolve_exit(table, &self.level.name, slot, |name| {
                self.level.assets.has_level(name)
            })
        else {
            return None;
        };
        let bit = slot
            .checked_sub(1)
            .filter(|index| usize::from(*index) < crate::logic::levels::SLOTS)?;
        let verdict = crate::logic::campaign::peek(|campaign| {
            (campaign.current_level() == self.level.name).then(|| campaign.query_exit(1u32 << bit))
        });
        match verdict {
            // Нет кампании или она на другой карте: один `levels.txt`.
            None | Some(None) => Some(destination),
            // `disable_level(X)` внёс назначение в список, либо ячейка `none`.
            Some(Some(None)) => None,
            Some(Some(Some(_))) => Some(destination),
        }
    }

    fn transport_slot(&self, table: &LevelTable, slot: u8, destination: &str) -> Option<u8> {
        table
            .get(&self.level.name)
            .zip(table.get(destination))
            .is_some_and(|(source, target)| source.episode == target.episode)
            .then_some(slot)
    }

    pub(in crate::level::scene) fn exit_confirmation(&self, slot: u8, label: &str) -> String {
        let warning = cached_level_table(&self.level.assets).and_then(|table| {
            let destination = self.exit_destination(&table, slot)?;
            let final_map = self
                .transit_route(&destination)
                .map_or(destination, |(_, next)| next);
            let carry_slot = self.transport_slot(&table, slot, &final_map);
            self.transport_exit_warning(slot, carry_slot, label)
        });
        warning.unwrap_or_else(|| {
            self.level
                .strings
                .get(EXIT_LEVEL_QUESTION_KEY)
                .replacen("%s", label, 1)
        })
    }

    /// Какие слоты точек перехода ЭТОЙ карты сейчас куда-то ведут ≙ слово `*(dword_70FC4C + 16)`, которое переписывает `sub_549CF0` и читает `sub_5498A0`. Выводится, не кэшируется ([`crate::logic::pol::world::ScriptWorld::refresh_exit_mask`]: у порта нет слова для кэша).
    /// Зоны — из `.grid` ([`CrossingPoints`]), тест 1 `sub_5498A0`; каждая затем идёт через [`Self::exit_destination`] за тестами 2 и 3.
    #[must_use]
    pub(in crate::level::scene) fn open_exit_slots(&self) -> Vec<u8> {
        let Some(grid) = self.world.grid.as_ref() else {
            return Vec::new();
        };
        let Some(table) = cached_level_table(&self.level.assets) else {
            return Vec::new();
        };
        crossing_numbers(&self.level.name, grid)
            .iter()
            .copied()
            .filter(|&slot| self.exit_destination(&table, slot).is_some())
            .collect()
    }

    /// Короткие участки выхода расширяются под фактический отряд: пешие тела
    /// и носители требуют по клетке. Выключение вербовки не затрагивает уже большой отряд.
    pub(in crate::level::scene) fn widen_exits_for_party(&mut self) {
        let footprints = self.crewed_vehicle_footprints();
        if !self.supports_large_squad() && footprints.is_empty() {
            return;
        }
        let extra = footprints
            .iter()
            .map(|(_, cells)| cells.len().saturating_sub(1))
            .sum::<usize>();
        let target = self.party_joint_masks().len() + extra;
        self.widen_exit_grid(target, &footprints);
    }

    /// Тело [`Self::widen_exits_for_party`] с заданным числом гексов (швы тестов зовут его с размером, которого отряд на карте ещё не набрал).
    pub(in crate::level::scene) fn widen_exits_to(&mut self, target: usize) {
        if self.supports_large_squad() {
            self.widen_exit_grid(target, &[]);
        }
    }

    fn widen_exit_grid(&mut self, target: usize, footprints: &[(usize, Vec<usize>)]) {
        let available = self.exit_cell_availability();
        let Some(grid) = self.world.grid.as_mut() else {
            return;
        };
        use crate::logic::crossing_widen::{
            include_vehicle_footprints, mirror_crossing_joints, widen_crossings_around,
        };
        let widen = |grid: &mut Grid| {
            let reserved = include_vehicle_footprints(grid, footprints, |at| available[at]);
            let report = widen_crossings_around(grid, target, |at| available[at]);
            (reserved, report)
        };
        let (mut changed, report) = if let Some(sealed) = self.world.sealed_grid.as_mut() {
            let (reserved, report) = widen(sealed.crossing_joints_mut());
            if reserved || report.iter().any(|row| row.after > row.before) {
                mirror_crossing_joints(sealed, grid);
            }
            (reserved, report)
        } else {
            widen(grid)
        };
        for row in report.iter().filter(|row| row.after > row.before) {
            changed = true;
            eprintln!(
                "kdrport level {}: YOLO выход {}: гексов {} -> {} (отряд {target})",
                self.level.name, row.slot, row.before, row.after
            );
        }
        if changed {
            self.overlay.invalidate();
        }
    }

    fn exit_cell_availability(&self) -> Vec<bool> {
        self.occupancy_by_hex()
            .into_iter()
            .map(|owner| owner.is_none_or(|owner| self.in_squad_word(owner as usize)))
            .collect()
    }

    /// Если ни одной соседней проходимой клетки уже не добавить, не требуем
    /// одновременной расстановки. Каждый пеший должен сам дойти до *этой*
    /// зоны; носители по-прежнему обязаны стоять на ней одновременно.
    fn gather_at_tight_exit(&mut self) -> Option<(u8, String)> {
        if !self.supports_large_squad()
            || !self.party_is_not_empty()
            || !self.party_carriers_are_ours()
        {
            self.world.exit_gathering = None;
            return None;
        }
        let grid = self
            .world
            .sealed_grid
            .as_deref()
            .or(self.world.grid.as_ref())?;
        let table = cached_level_table(&self.level.assets)?;
        let points = CrossingPoints::from_grid(grid);
        let masks = self.party_joint_masks();
        let available = self.exit_cell_availability();
        let previous = self.world.exit_gathering.as_ref().map(|(slot, _)| *slot);
        let (slot, bit, destination, _) = points
            .numbers()
            .filter_map(|slot| {
                let bit = 1u32 << (slot - 1);
                let inside = masks.iter().filter(|(_, _, mask)| mask & bit != 0).count();
                let capacity = points
                    .hexes(slot)
                    .iter()
                    .filter(|&&at| available[at] && !hex::hex_is_solid(&grid.hexes[at]))
                    .count();
                if inside == 0 || capacity >= masks.len() {
                    return None;
                }
                let destination = self.exit_destination(&table, slot)?;
                Some((slot, bit, destination, inside))
            })
            .max_by_key(|&(slot, _, _, inside)| {
                (Some(slot) == previous, inside, std::cmp::Reverse(slot))
            })?;

        let (slot_in_progress, gathered) = self
            .world
            .exit_gathering
            .get_or_insert_with(|| (slot, BTreeSet::new()));
        if *slot_in_progress != slot {
            *slot_in_progress = slot;
            gathered.clear();
        }
        gathered.retain(|number| masks.iter().any(|(live, _, _)| live == number));
        gathered.extend(
            masks
                .iter()
                .filter(|(_, _, mask)| mask & bit != 0)
                .map(|&(number, _, _)| number),
        );
        let (ready, total) = masks
            .iter()
            .fold((0, 0), |(ready, total), &(number, _, mask)| {
                let is_person = self
                    .world
                    .entities
                    .entry(number)
                    .is_some_and(|entry| entry.word().kind() == registry::KIND_PEOPLE);
                let present = mask & bit != 0 || (is_person && gathered.contains(&number));
                (ready + usize::from(present), total + 1)
            });
        if ready != total {
            self.post_message(format!(
                "Тесный выход: собрались {ready} из {total}. Подведите остальных и нажмите Enter."
            ));
            return None;
        }
        let named = table
            .get(&destination)
            .map_or(destination.clone(), |entry| entry.display_name.clone());
        Some((slot, named))
    }

    /// Конец хода ≙ ветка `Enter` `sub_56A420`. {ДИЗ} `sub_56A420` `0x56A4A9..0x56A4C4`:
    /// `byte_70DBA4 || byte_70DC24` (DIK `0x1C`/`0x9C`) → вопрос виджету `endturn_hot` слотом 26 →
    /// при «да» `*(GameForm + 24) = 6`. Ветка ход не кончает, паркует СОСТОЯНИЕ, действует
    /// `sub_569F30`:
    /// ```text
    /// case 6:  ... this[6] = 4;                      // pass the turn (the ordinary path)
    ///          if ( sub_566740(this + 344) )         // does the party stand on an exit?
    ///            if ( sub_550A90(gf_can_exit_level) ) // ...and does the player confirm?
    ///              { this[6] = 2; sub_50F660(...); } // then LEAVE instead
    /// ```
    /// Выход ЗАМЕНЯЕТ передачу хода (`2` перезаписывает `4`), «нет» оставляет `4` — ветка `No` ниже
    /// всё равно кончает ход. Порядок несущий: отряд садится на участок назначения, который на 70
    /// из 87 поставочных переходов ТОТ ЖЕ, что ведёт обратно ([`crate::logic::transitions`]) — без
    /// вопроса каждый конец хода по прибытии отбрасывал бы отряд назад.
    pub(in crate::level::scene) fn request_end_turn(&mut self) {
        // YOLO «автосейв перед концом хода»: мир ещё стоит в ходе игрока (ввод свободен, очередь актов пуста).
        self.autosave(Autosave::Turn);
        self.widen_exits_for_party();
        let Some((slot, destination)) = self.party_exit().or_else(|| self.gather_at_tight_exit())
        else {
            self.begin_catch_up();
            return;
        };
        let (width, height) = self.ui_canvas_i32();
        // `sub_492000(buf, str_res("gf_can_exit_level"), sub_5229E0(dest))` — один `%s`, колонка `LevelName` назначения. Подставляется, а не форматируется: предложение — поставочные данные, `format!` не берёт шаблон времени выполнения.
        let sentence = self.exit_confirmation(slot, &destination);
        let Some(question) = crate::shell::question_box::QuestionBox::ask(
            &self.level.assets,
            &self.level.strings,
            sentence,
            (width, height),
        ) else {
            // Нет `QuestionBox.txt` — игрока не спросить, а того, кого не спросить, нельзя переводить на другую карту за спиной. Ход проходит, как раньше.
            eprintln!(
                "kdrport level {}: exit {slot} -> {destination:?}: no QuestionBox to ask with; ending the turn instead",
                self.level.name
            );
            self.begin_catch_up();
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
            "kdrport level {}: end turn: the party shares crossing point {slot} -> {destination:?}; asking",
            self.level.name
        );
        self.questions.exit = Some(ExitQuestion { question, slot });
    }

    /// Общая разводка ввода модального вопроса «да/нет» (выход, найм, увольнение, доставка, имплант) — форма модального блока [`Self::pump_ingame_menu`]: у оригинала каждый такой вопрос крутит свой цикл (`sub_550A90`), мир под ним мыши не видит.
    /// Оба входа одного ответа: мышь (слот 41, `sub_476CC0`) и `Y`/`N` (слот 37, `sub_477370`, {ДИЗ 0x477387..0x4773A7}) пишут один `QuestionBox+0x60`. Клик поглощается даже до первого `CursorPosition` — не должен провалиться сквозь вопрос в тактический мир; любая ДРУГАЯ клавиша тоже поглощается без ответа, `Esc` включая. События окна принадлежат окну (`Focused` отменяет нажатие, с которым игрок ушёл Alt-Tab, [`crate::shell::question_box::QuestionBox::on_focus_lost`]).
    /// `Ok(ответ)` — отпускание мыши или клавиша дали ответ (`Answer::Pending` — отпускание мимо кнопок); `Err(cmd)` — событие разобрано без ответа, вызывающий возвращает `cmd`.
    pub(in crate::level::scene) fn route_question_input(
        &mut self,
        event: &UiEvent,
        question: fn(&mut Questions) -> Option<&mut crate::shell::question_box::QuestionBox>,
    ) -> Result<crate::shell::question_box::Answer, Option<SceneCmd>> {
        use crate::shell::question_box::Answer;

        self.layout_overlays();
        let point = self.input.cursor_screen.map(|(x, y)| (x as i32, y as i32));
        match event {
            UiEvent::MouseButton {
                button: UiMouseButton::Left,
                state,
            } => {
                let (Some((x, y)), Some(question)) = (point, question(&mut self.questions)) else {
                    return Err(Some(SceneCmd::Continue));
                };
                if *state == UiElementState::Pressed {
                    question.on_mouse_down(x, y);
                    return Err(Some(SceneCmd::Redraw));
                }
                Ok(question.on_mouse_up(x, y))
            }
            UiEvent::Key { .. } => {
                let Some(question) = question(&mut self.questions) else {
                    return Err(Some(SceneCmd::Continue));
                };
                match question.on_event(event) {
                    Answer::Pending => Err(Some(SceneCmd::Continue)),
                    answered => Ok(answered),
                }
            }
            UiEvent::Resized { .. }
            | UiEvent::ScaleFactorChanged { .. }
            | UiEvent::Focused(_)
            | UiEvent::Close
            | UiEvent::CursorPosition { .. } => Err(None),
            // Всё остальное: на вопрос надо ответить.
            _ => Err(Some(SceneCmd::Continue)),
        }
    }

    /// Один ввод, пока висит «выйти на уровень?» — форма модального блока вопроса [`Self::pump_ingame_menu`], модально по той же причине: `sub_550A90` оригинала крутит свой цикл, под ним мир не видит мыши.
    /// `Some(cmd)` — событие ПОГЛОЩЕНО. `yes` идёт через [`Self::go_through_exit`] здесь же, с презентером вызывающего: загрузочный экран назначения рисуется тем же путём, что у цифровой клавиши и свежего старта.
    pub(in crate::level::scene) fn pump_exit_question(
        &mut self,
        event: &UiEvent,
        present: Option<&mut (dyn Presenter + '_)>,
    ) -> Option<SceneCmd> {
        use crate::shell::question_box::Answer;

        let answer = match self.route_question_input(event, |questions| {
            questions.exit.as_mut().map(|pending| &mut pending.question)
        }) {
            Ok(answer) => answer,
            Err(cmd) => return cmd,
        };
        match answer {
            Answer::Yes => {
                let Some(slot) = self.questions.exit.take().map(|pending| pending.slot) else {
                    return Some(SceneCmd::Redraw);
                };
                self.input.captured = false;
                self.input.pressed.clear();
                // YOLO «автосейв при смене карты»: выход через зону — сохранение ДО ухода, загрузка вернёт отряд на участок перехода.
                self.autosave(Autosave::Level);
                Some(self.go_through_exit(slot, present))
            }
            // `sub_569F30` оставил `this[6] = 4`: ход проходит, отряд остаётся.
            Answer::No => {
                self.questions.exit = None;
                self.world.exit_gathering = None;
                self.begin_catch_up();
                Some(SceneCmd::Redraw)
            }
            Answer::Pending => Some(SceneCmd::Redraw),
        }
    }

    /// Один ввод, пока висит «Взять %s в команду?» (`V1b`). Форма — [`Self::pump_exit_question`] буквально, по той же причине: у оригинала модальный вызов (`sub_5C71E0`), мир под ним мыши не видит.
    /// Отличие одно намеренное: ответ ничего не выполняет, а записывается; забирает его акт `add_hero`, всё это время держащий очередь актов ([`crate::logic::pol::act_entity::recruit_update`]) — у оригинала вступление следующей строкой после вопроса внутри одной функции.
    pub(in crate::level::scene) fn pump_recruit_question(
        &mut self,
        event: &UiEvent,
    ) -> Option<SceneCmd> {
        use crate::shell::question_box::Answer;

        let answer = match self.route_question_input(event, |questions| {
            questions
                .recruit
                .as_mut()
                .map(|pending| &mut pending.question)
        }) {
            Ok(answer) => answer,
            Err(cmd) => return cmd,
        };
        let said = match answer {
            Answer::Yes => true,
            Answer::No => false,
            Answer::Pending => return Some(SceneCmd::Redraw),
        };
        if let Some(pending) = self.questions.recruit.as_mut() {
            pending.answer = Some(said);
            eprintln!(
                "kdrport level {}: «Взять {} в команду?» -- {}",
                self.level.name,
                pending.sys_id,
                if said { "да" } else { "нет" }
            );
        }
        Some(SceneCmd::Redraw)
    }

    /// Поднять вопрос увольнения: голова `sub_589E10` до модального окна — `sub_5230E0("if_can_dismiss")` → `sub_492000(шаблон, ИМЯ героя)` (`sub_5B23E0`/`sub_52B5B0` — поле `+16`, отображаемое имя) → `sub_550A90` — показать «да/нет».
    /// `{ДАН}` `str_res.txt:111`: `if_can_dismiss` = «Вы действительно хотите уволить %s?». Второй гейт — боец обязан быть КОМАНДОЙ ИГРОКА: хвост `sub_589E10` зовёт `sub_5287F0(тело, 8)`, а смена стороны отказывает всему, что не сторона `4`.
    pub(in crate::level::scene) fn ask_dismiss_selected_hero(&mut self) {
        let Some(index) = self.world.selected else {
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
        let text = str_res::format1(self.level.strings.get("if_can_dismiss"), &shown);
        let (width, height) = self.ui_canvas_i32();
        let Some(question) = crate::shell::question_box::QuestionBox::ask(
            &self.level.assets,
            &self.level.strings,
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
        self.questions.dismiss = Some(DismissQuestion { question, sys_id });
    }

    /// Один ввод, пока висит «уволить %s?» — форма [`Self::pump_recruit_question`] буквально; отличие одно: ответ исполняется ЗДЕСЬ, акта-получателя нет — у `sub_589E10` всё синхронно под модальным окном.
    /// «Да» — хвост `sub_589E10`: закрыть экран героя (vt-вызовы формы), перевести бойца `4 → 8`, разослать реплики `dismiss`/`leave` (`sub_5287F0` + события `44`/`45`) — `Self::squad_remove`, второй писатель того же перехода. «Нет» — только снять окно (`sub_550A90`, вернувшего «нет», ничего не следует).
    pub(in crate::level::scene) fn pump_dismiss_question(
        &mut self,
        event: &UiEvent,
    ) -> Option<SceneCmd> {
        use crate::logic::screens::GameScreenState;
        use crate::shell::question_box::Answer;

        let answer = match self.route_question_input(event, |questions| {
            questions
                .dismiss
                .as_mut()
                .map(|pending| &mut pending.question)
        }) {
            Ok(answer) => answer,
            Err(cmd) => return cmd,
        };
        match answer {
            Answer::Yes => {
                let pending = self
                    .questions
                    .dismiss
                    .take()
                    .expect("окно висит — проверено выше");
                let sys_id = pending.sys_id.clone();
                // Экран героя закрывается ПЕРВЫМ: хвост `sub_589E10` гасит форму до смены стороны (vt-слоты 16/20/24 формы и `sub_58A140`).
                self.open_screen(GameScreenState::None);
                // Сущностная половина, реплики, роспись отряда и строка ленты — в [`Self::squad_remove`], порте `sub_5C71A0`.
                if self.squad_leave(&sys_id, true) {
                    self.mirror_hero(&sys_id, false);
                }
                Some(SceneCmd::Redraw)
            }
            Answer::No => {
                self.questions.dismiss = None;
                Some(SceneCmd::Redraw)
            }
            Answer::Pending => Some(SceneCmd::Redraw),
        }
    }

    /// `N5`: один ввод, пока висит «Вы желаете отдать предметы?» — форма [`Self::pump_recruit_question`] буквально: вопрос модален и ест ввод, ответ только ЗАПИСЫВАЕТСЯ, а забирает его кампания в следующем кадре ([`ScriptWorld::bring_answer`](crate::logic::pol::world::ScriptWorld::bring_answer)).
    pub(in crate::level::scene) fn pump_bring_question(
        &mut self,
        event: &UiEvent,
    ) -> Option<SceneCmd> {
        use crate::shell::question_box::Answer;

        let answer = match self.route_question_input(event, |questions| {
            questions
                .bring
                .as_mut()
                .map(|pending| &mut pending.question)
        }) {
            Ok(answer) => answer,
            Err(cmd) => return cmd,
        };
        let said = match answer {
            Answer::Yes => true,
            Answer::No => false,
            Answer::Pending => return Some(SceneCmd::Redraw),
        };
        if let Some(pending) = self.questions.bring.as_mut() {
            pending.answer = Some(said);
            eprintln!(
                "kdrport level {}: «отдать {} ({})?» -- {}",
                self.level.name,
                pending.item,
                pending.who,
                if said { "да" } else { "нет" }
            );
        }
        Some(SceneCmd::Redraw)
    }

    /// Уходит с уровня через слот выхода `slot`: обёртка-команда сцены вокруг [`Self::arrive_through_exit`] и ничего больше.
    /// ⛔ Единственный вызывающий — «да» модального вопроса ([`Self::pump_exit_question`]), то есть конец хода на стыке. `Shift`+цифра, державшая этот вход, УДАЛЕНА: она уводила игрока с карты по голой цифре (`china_town` `exit_1` = «Свободная зона»), а цифры в оригинале выделяют бойцов и только их (`sub_569D80`).
    pub(in crate::level::scene) fn go_through_exit(
        &mut self,
        slot: u8,
        // ⚠️ `dyn Presenter + '_`, а не `dyn Presenter` (`with_loading_screen`): склеенные времена жизни делают переодалживание из `SceneCtx` невозможным.
        present: Option<&mut (dyn Presenter + '_)>,
    ) -> SceneCmd {
        match self.arrive_through_exit(slot, present) {
            Some(next) => SceneCmd::Switch(SceneNode::Gpu(Box::new(next))),
            None => SceneCmd::Redraw,
        }
    }

    /// Строит сцену НАЗНАЧЕНИЯ для выхода через `slot`; `None`, если уходить некуда (слот пуст,
    /// карта не поставлена, загрузка упала) — игрок остаётся, причина в stderr. Тонкая: правила
    /// слота — [`crate::logic::transitions::resolve_exit`]. При `ExitOutcome::Arrives` построение
    /// `next` заимствует лишь `self.level.assets`/`self.level.name` (скопированы до отбрасывания `self`);
    /// `SceneDriver::apply` (`skin_ui::scene`) бросает прежний `SceneNode`. `present` — ручной
    /// Present из [`SceneCtx`] (`skin_ui::window`): переход показывает ТОТ ЖЕ экран загрузки, что
    /// запуск; единственное место, где уровень грузится в обработчике события, а не из
    /// [`crate::shell::loading_screen::LoadingScene`]. Отделено от [`Self::go_through_exit`] ради
    /// ТЕСТА (`SceneCmd::Switch(SceneNode::Gpu(..))` снаружи непрозрачен); это ТА ЖЕ функция, что
    /// жмёт «да».
    pub(in crate::level::scene) fn arrive_through_exit(
        &mut self,
        slot: u8,
        present: Option<&mut (dyn Presenter + '_)>,
    ) -> Option<GameScene> {
        let table = match cached_level_table_result(&self.level.assets) {
            Ok(table) => table,
            Err(error) => {
                eprintln!(
                    "kdrport level {}: exit {slot}: cannot read levels.txt: {error}",
                    self.level.name
                );
                return None;
            }
        };
        let assets = self.level.assets.clone();
        let outcome = resolve_exit(&table, &self.level.name, slot, |name| {
            assets.has_level(name)
        });
        match outcome {
            ExitOutcome::NoExit => {
                eprintln!(
                    "kdrport level {}: exit {slot} leads nowhere; staying",
                    self.level.name
                );
                None
            }
            ExitOutcome::UnshippedDestination(destination) => {
                eprintln!(
                    "kdrport level {}: exit {slot} leads to {destination:?}, which ships no map; staying",
                    self.level.name
                );
                None
            }
            ExitOutcome::Arrives {
                destination,
                crossing,
            } => {
                let from = self.level.name.clone();
                // Заглушка смены эпизода ([`super::transit_map`]): сначала её ролик над этой картой, потом сразу следующая карта с точкой высадки «из заглушки».
                let (destination, crossing, stub) =
                    match self.transit_step(&destination, TransitDeparture::Exit(slot)) {
                        TransitStep::Deferred => return None,
                        TransitStep::Plain => (destination, crossing, None),
                        TransitStep::Skip { next } => {
                            let crossing = table_arrival(&self.level.assets, &next, &destination);
                            (next, crossing, Some(destination))
                        }
                    };
                if !self.can_land_whole_squad(&destination) {
                    return None;
                }
                // `on_leave_level(<from>[, <to>])` — ДО построения следующего уровня:
                // `clear_nturns_a = on_leave_level(h_house) | … : reset(nturns)` должен сработать,
                // пока кампания ещё на `h_house`; второй аргумент — НАЗНАЧЕНИЕ (`a_system.act:137`:
                // `on_leave_level(pd_5floor,plaza)`). Сразу за сигналом доигрываются мгновенные
                // акты СИГНАЛА (`leave_level_flushing_signal`): `reset(nturns)` обязан лечь ДО
                // объявления context новым уровнем, иначе `context(china_town) & nturns = 1 & …`
                // перевзводится устаревшей единицей и дверь открывается дважды за визит. ⚠️ Только
                // сигнальный хвост: чужие акты (хвост стартовой сцены, отложенный `inc(nturns)`)
                // переживают шов и доигрывают на новой карте; флеш всего мгновенного префикса
                // схлопнул бы транзиент счётчика в кадр (регресс `ending_a_turn`).
                let assets = std::rc::Rc::clone(&self.level.assets);
                crate::logic::pol::runtime::with(&assets, |campaign| {
                    campaign.leave_level_flushing_signal(
                        &from,
                        Some(stub.as_deref().unwrap_or(&destination)),
                        self,
                    );
                });
                note_arrival_from_stub(&destination, stub.as_deref());
                // Перенос отряда: тот, с которым кончил уровень (приехавший без изменений или сформированный из спавн-таблицы `from`), едет в `destination` на его участок перехода (для односторонней заглушки без него — центроид сетки, откат `squad::land`).
                let incoming = Incoming {
                    // Не `self.world.squad` как есть: там СОСТАВ отряда, снятый на загрузке, а поза бойца живёт на теле (`PopulationPlacement`) и менялась кнопками бега/приседа (`Self::carried_squad`).
                    squad: self.carried_squad(),
                    combat_flag: Some(self.world.combat.current),
                    landing_point: crossing.map(|point| point.point),
                    // Камера уезжает на новую карту вместе с отрядом.
                    camera_pose: Some(self.rig.camera.pose()),
                    // И генератор — один на весь запуск, как у движка.
                    rng: Some(self.world.rng),
                    // Реестр карт переезжает вместе с отрядом (sub_52C870).
                    maps: Some((
                        self.navigation.visited_levels.clone(),
                        self.navigation.dirty,
                    )),
                    // Кошелёк кампании — тем же поездом (52BAD0 — синглтон запуска).
                    purse: Some(self.trade.purse),
                    // Справочник знаний — архив запуска (50EC10 — часть сохранения).
                    handbook: Some(self.database.handbook.clone()),
                };
                // Реестр переезжает сам — сцена сдаёт его в держатель, и конструктор назначения берёт в аренду РОВНО ЕГО ([`super::entities`]). Сдаётся ДО постройки `next`: тот при загрузке сносит чужих ([`level_enter_sweep`]), и это должно случиться с реестром, на который `self` уже не смотрит.
                // Между сдачей и приёмником `self` тел не читает — бойцы сняты выше, в `carried_squad`. Уход с карты — событие 0 спавнера — пишет `saves\levels.dat` ([`crate::logic::levels_dat`]); снимок берётся ДО постройки назначения.
                // {РЕШ YOLO} Техника едет только через участок выхода внутри одного эпизода.
                // Сравниваем с конечной картой после пропуска заглушки, до записи памяти машин:
                // оставшаяся машина не должна быть помечена как увезённая.
                let carry_slot = self.transport_slot(&table, slot, &destination);
                if carry_slot.is_none() {
                    eprintln!(
                        "kdrport level {from}: exit {slot} to {destination:?}: перенос техники возможен только внутри одного эпизода"
                    );
                }
                self.pack_transport(carry_slot);
                self.remember_open_doors_on_leave();
                crate::logic::levels_dat::write_on_leave();
                self.stow_entities_for_arrival();
                let assets = self.level.assets.clone();
                let system_config = self.level.system_config.clone();
                // Отладочные флаги запуска переживают переход на другую карту.
                let session_flags = DebugOptions::session();
                let (opened, last_frame) = open_arrival(
                    &assets,
                    &destination,
                    incoming,
                    Some(&session_flags),
                    &system_config,
                    present,
                );
                let next = match opened {
                    Ok(mut scene) => {
                        // Экран загрузки висит над прибывшим уровнем ещё два кадра ([`crate::shell::loading_screen::LoadingHold`]).
                        scene.hold_loading_screen(last_frame);
                        scene
                    }
                    Err(error) => {
                        // Неудачная перезагрузка — сцена остаётся на ЭТОЙ карте, реестр нужен обратно ([`super::entities::unstow`]).
                        self.entities_give_back();
                        eprintln!(
                            "kdrport level {from}: exit {slot} to {destination:?} failed to load: {error}"
                        );
                        return None;
                    }
                };
                // ⛔ Рамки по точке входа БОЛЬШЕ НЕТ: `aim_camera_at_entry` был приёмом порта, у оригинала такого шага нет — заход на любую карту идёт через состояние `0` игровой формы (выделить бойца и навести на него, `sub_569F30`), а камера приезжает с предыдущей карты. `-entry N` остаётся отладочным.
                match crossing {
                    Some(point) => eprintln!(
                        "kdrport level {from}: exit {slot} -> {destination:?}, landing on crossing point {} (leads_back={})",
                        point.point, point.leads_back
                    ),
                    None => eprintln!(
                        "kdrport level {from}: exit {slot} -> {destination:?}, one-way (destination declares no entry back)"
                    ),
                }
                Some(next)
            }
        }
    }

    /// Исполнить отложенную смену сцены на форму меню ([`ShellState::pending_menu`]), если запрошена: `{ДИЗ}` такт 2 `WinGameAct` делает `sub_47B240(sub_403D20(), off_6F28AC)` — снос уровня уходом на `CreditsMenu`. `None` — запроса нет.
    pub(in crate::level::scene) fn serve_pending_shell_menu(&mut self) -> Option<SceneCmd> {
        let form = self.shell.pending_menu.take()?;
        self.input.captured = false;
        self.input.pressed.clear();
        Some(SceneCmd::Switch(SceneNode::Canvas(Box::new(
            MenuScene::open(
                self.level.assets.clone(),
                form,
                crate::core::config::registry_snapshot(),
            ),
        ))))
    }

    /// `level(X)` — скрипт уводит отряд с карты. Обёртка-команда сцены вокруг [`Self::arrive_at_named_level`], как [`Self::go_through_exit`] вокруг [`Self::arrive_through_exit`], выделена по той же причине: `SceneCmd::Switch` непрозрачен даже создателю, прибывшую сцену тест видит только через внутреннюю половину.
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

    /// Строит сцену уровня, названного `level(X)` — двойник [`Self::arrive_through_exit`], но по ИМЕНИ, а не по номеру зоны выхода.
    /// Проверок нет — так говорит разведка, не сокращение: `recon-script-06-campaign.md` §Вопрос 2 дословно: обычный выход (`sub_569F30` → `sub_566740` → экран перехода) проходит три теста — не в бою, весь отряд на одной зоне выхода, зона разрешена, а `level(X)` НЕ проходит ни одного:
    /// «ни боя, ни зон, ни списка запретов, ни `levels.txt` — увозит куда сказано и откуда угодно». Слот 8 (`sub_549ED0`) — три строки, две из них учёт. Нет `resolve_exit`, нет разрешения точек перехода, нет списка запретов: добавить любое значило бы выдумать правило, которого нет.
    /// Нужно одно — куда ПОСТАВИТЬ отряд: `{ПСК}` слот 8 помнит уровень, который покидает, в `unk_70FD8C`, спавнер назначения берёт это имя ключом поиска `entry_N` — [`transitions::arrival`]. Назначение без `entry_N` для этого уровня садит отряд без точки входа, камера остаётся с позой по умолчанию (как семь односторонних выходов из заглушек `*_temp`).
    /// Охрана порта та же, что у `arrive_through_exit`: карту, не поставленную в поставке, не загрузить — диагностика, отряд остаётся (оригиналу не нужна — всё поставлялось).
    pub(in crate::level::scene) fn arrive_at_named_level(
        &mut self,
        destination: &str,
        present: Option<&mut (dyn Presenter + '_)>,
    ) -> Option<GameScene> {
        let from = self.level.name.clone();
        if !self.level.assets.has_level(destination) {
            eprintln!(
                "kdrport level {from}: level({destination}) -- that map is not shipped; staying"
            );
            return None;
        }
        // Заглушка смены эпизода ([`super::transit_map`]): сначала её ролик над этой картой, потом сразу следующая карта с точкой высадки «из заглушки».
        let (destination, arriving_from, stub) =
            match self.transit_step(destination, TransitDeparture::Named(destination.to_owned())) {
                TransitStep::Deferred => return None,
                TransitStep::Plain => (destination.to_owned(), from.clone(), None),
                TransitStep::Skip { next } => (next, destination.to_owned(), Some(destination)),
            };
        let destination = destination.as_str();
        let crossing = table_arrival(&self.level.assets, destination, &arriving_from);
        let incoming = self.depart_by_name(destination, crossing, stub)?;
        let assets = self.level.assets.clone();
        let system_config = self.level.system_config.clone();
        let (opened, last_frame) = open_arrival(
            &assets,
            destination,
            incoming,
            None,
            &system_config,
            present,
        );
        let next = match opened {
            Ok(mut scene) => {
                // Тот же экран над прибывшим уровнем, что у перехода через выход.
                scene.hold_loading_screen(last_frame);
                // YOLO «автосейв при смене карты»: переход по скрипту сохраняется уже на новой карте, когда скрипт отпустит игрока (почему не до ухода — [`ShellState::autosave_on_quiet`]).
                scene.shell.autosave_on_quiet = Autosave::Level.enabled();
                scene
            }
            Err(error) => {
                self.entities_give_back();
                eprintln!("kdrport level {from}: level({destination}) failed to load: {error}");
                return None;
            }
        };
        // ⛔ Рамки по точке входа тут нет — см. `arrive_through_exit`.
        match crossing {
            Some(point) => eprintln!(
                "kdrport level {from}: level({destination}), landing on crossing point {}",
                point.point
            ),
            None => {
                eprintln!(
                    "kdrport level {from}: level({destination}), no entry point back from {from}"
                )
            }
        }
        Some(next)
    }

    /// Уход отряда с ЭТОЙ карты по `level(X)`: сигнал ухода, сборка [`Incoming`] с точкой высадки `crossing`, запись `levels.dat`, сдача реестра. `stub` — перешагнутая заглушка ([`super::transit_map`]): сигнал ухода называет её, как у оригинала, а отряд едет на `destination`. `None` — карту `destination` не поставили.
    pub(in crate::level::scene) fn depart_by_name(
        &mut self,
        destination: &str,
        crossing: Option<transitions::Crossing>,
        stub: Option<&str>,
    ) -> Option<Incoming> {
        let from = self.level.name.clone();
        if !self.level.assets.has_level(destination) {
            eprintln!(
                "kdrport level {from}: level({destination}) -- that map is not shipped; staying"
            );
            return None;
        }
        if !self.can_land_whole_squad(destination) {
            return None;
        }
        // `on_leave_level(<from>, <to>)` ДО построения следующего уровня, как в `arrive_through_exit` (триггер на него должен сработать, пока кампания ещё здесь). И здесь мгновенные акты сигнала ухода доигрываются сразу ([`crate::logic::pol::runtime::PolRuntime::leave_level_flushing_signal`]) — до объявления context назначением;
        // ⚠️ только сигнальный хвост, чужие акты доигрывают по кадру (разбор — у брата выше).
        let assets = std::rc::Rc::clone(&self.level.assets);
        crate::logic::pol::runtime::with(&assets, |campaign| {
            campaign.leave_level_flushing_signal(&from, Some(stub.unwrap_or(destination)), self);
        });
        note_arrival_from_stub(destination, stub);
        let incoming = Incoming {
            squad: self.carried_squad(),
            combat_flag: Some(self.world.combat.current),
            landing_point: crossing.map(|point| point.point),
            // Та же камера, что на переходе через выход.
            camera_pose: Some(self.rig.camera.pose()),
            // И генератор — один на весь запуск.
            rng: Some(self.world.rng),
            // Реестр карт переезжает вместе с отрядом (sub_52C870).
            maps: Some((
                self.navigation.visited_levels.clone(),
                self.navigation.dirty,
            )),
            // Кошелёк кампании — тем же поездом (52BAD0 — синглтон запуска).
            purse: Some(self.trade.purse),
            // Справочник знаний — архив запуска (50EC10 — часть сохранения).
            handbook: Some(self.database.handbook.clone()),
        };
        // Реестр сдаётся в держатель перед постройкой сцены назначения — тот же протокол, что у [`Self::arrive_through_exit`]. Уход с карты пишет `saves\levels.dat` — `level(X)` второй носитель события 0 спавнера.
        // {РЕШ YOLO} Уход скриптом: участка нет, техника не едет (снос захода как у оригинала), но память машин обновляется.
        self.pack_transport(None);
        self.remember_open_doors_on_leave();
        crate::logic::levels_dat::write_on_leave();
        self.stow_entities_for_arrival();
        Some(incoming)
    }

    /// Невозможную высадку на модовую карту отклоняем ДО сноса/сдачи реестра:
    /// лучше остаться на месте с целым отрядом, чем молча высадить лишь часть.
    fn can_land_whole_squad(&mut self, destination: &str) -> bool {
        let size = self.carried_squad().len();
        if size <= squad::NORMAL_RECRUIT_LIMIT {
            return true;
        }
        let room = load_grid(&self.level.assets, destination)
            .0
            .map_or(0, |grid| squad::standing_cell_count(&grid));
        if room >= size {
            return true;
        }
        let message = format!(
            "Переход отменён: на карте {destination} нет места для всего отряда ({room} из {size})."
        );
        eprintln!("kdrport level {}: {message}", self.level.name);
        self.post_message(message);
        false
    }
}

/// {ДАН} `Scripts/Logic/str_res.txt:105` — «Вы действительно хотите выйти на уровень %s?».
/// {ДИЗ} ключ — строка по `0x69425C` с ОДНИМ xref в образе, `sub_569F30` (`python3 tools/recon_query.py --target kdgame strings gf_can_exit_level`): привязывает фразу к автомату конца хода и ни к чему больше.
pub const EXIT_LEVEL_QUESTION_KEY: &str = "gf_can_exit_level";

/// Ключ подписи окна вербовки — `{ПСК}` `sub_5C62E0`: `msg = format(str_res["gqs_add_hero"], имя)`, один `%s`.
pub const RECRUIT_QUESTION_KEY: &str = "gqs_add_hero";

/// Ключ вопроса выдачи «принеси предмет» — `{ПСК}` `sub_629330`: строка `"qqs_want_give_item"` зашита в обработчик задачи и подстановок не несёт; `{ДАН}` `str_res.txt:195` = «Вы желаете отдать предметы?».
pub const BRING_QUESTION_KEY: &str = "qqs_want_give_item";

/// Окно «Взять %s в команду?» — см. [`Questions::recruit`]. Ответ снимается в кадре нажатия; вступление делает акт по ответу.
pub(in crate::level::scene) struct RecruitQuestion {
    pub(in crate::level::scene) question: crate::shell::question_box::QuestionBox,
    /// Кого спрашивают — только для журнала: вступление делает сам акт по ответу.
    pub(in crate::level::scene) sys_id: String,
    /// Ответ игрока, снятый в кадре нажатия и ждущий, пока акт его заберёт; `None` — окно ещё висит.
    pub(in crate::level::scene) answer: Option<bool>,
    /// Предложение после разговора ([`GameScene::rejoin_offer`]): акта-получателя нет, ответ забирает кадр.
    pub(in crate::level::scene) offer: bool,
}

/// Окно «Вы действительно хотите уволить %s?» — экран героя, кнопка `dismiss` (`InventoryScreen.txt`, `is_tip_dismiss`) → команда `0` контроллера `InventoryFormImp3` (`sub_58A560` case `0` → `sub_589E10`).
/// Модальная форма — та же `sub_550A90`, что у «выйти на уровень?» и вербовки; ответ обрабатывается ЗДЕСЬ (у вербовки его забирает акт, у увольнения акта нет — `sub_589E10` синхронно под своим модальным окном).
pub(in crate::level::scene) struct DismissQuestion {
    pub(in crate::level::scene) question: crate::shell::question_box::QuestionBox,
    /// Кого увольняют — `sys_name` выбранного бойца. «Да» уводит его из отряда ТОЙ ЖЕ дверью, что скриптовый `remove_hero` (`Self::squad_remove` ≙ `sub_5C71A0`): `sub_589E10` — второй писатель перехода `4 → 8` (`{ДИЗ 0x589F93: push 8; 0x589F96: call 0x5287F0}`).
    pub(in crate::level::scene) sys_id: String,
}

/// `N5`: окно «Вы желаете отдать предметы?» — мировая половина тракта «принеси предмет». Форма [`RecruitQuestion`] буквально: вопрос поднимает кампания из кадра ([`crate::logic::pol::world::ScriptWorld::bring_ask`]), ответ снимается в кадре нажатия и ждёт [`crate::logic::pol::world::ScriptWorld::bring_answer`].
pub(in crate::level::scene) struct BringQuestion {
    pub(in crate::level::scene) question: crate::shell::question_box::QuestionBox,
    /// Что и кому несут — только для журнала: оригинал спрашивает одним ключом `qqs_want_give_item` без подстановок (`sub_629330`, {ПСК}).
    pub(in crate::level::scene) item: String,
    pub(in crate::level::scene) who: String,
    /// Ответ игрока, снятый в кадре нажатия; `None` — окно ещё висит.
    pub(in crate::level::scene) answer: Option<bool>,
}

/// Окно «выйти на уровень %s?» с нагрузкой ответа — [`Questions::exit`]. Слот несётся ВМЕСТЕ с окном, а не выводится заново при ответе: между вопросом и ответом мышь над модальным диалогом, ничто на карте не двигается, а перечитанные гексы отряда дали бы то же число — или, если что-то сдвинулось, ДРУГОЕ назначение, чем названное фразой на экране.
pub(in crate::level::scene) struct ExitQuestion {
    pub(in crate::level::scene) question: crate::shell::question_box::QuestionBox,
    /// Слот точки перехода `1..=8`, который получит [`GameScene::go_through_exit`] на `yes`.
    pub(in crate::level::scene) slot: u8,
}

/// Точка высадки на `level` для отряда, пришедшего с `from` (`levels.txt`, [`transitions::arrival`]).
fn table_arrival(
    assets: &std::rc::Rc<Assets>,
    level: &str,
    from: &str,
) -> Option<transitions::Crossing> {
    cached_level_table(assets).and_then(|table| transitions::arrival(&table, level, from))
}

/// Перешагнутая заглушка ([`super::transit_map`]) — уровень, откуда отряд «пришёл» на `destination`: ≙ слот 7 `ChangeLevel(to, from)`, который у оригинала делал её `movie(X, L)`.
fn note_arrival_from_stub(destination: &str, stub: Option<&str>) {
    if let Some(stub) = stub {
        crate::logic::campaign::with(|campaign| {
            campaign.change_level(destination, Some(stub));
        });
    }
}

thread_local! {
    /// Таблица `levels.txt` + `locale2` последнего набора ресурсов: чтение с диска и разбор `locale2.txt` (186 КБ) на каждый вызов съедали кадр при движении курсора. Ключ — сам набор (`Weak`: сменился набор или он умер — читаем заново); файл в рантайме не меняется.
    static LEVEL_TABLE: std::cell::RefCell<Option<(std::rc::Weak<Assets>, Rc<LevelTable>)>> =
        const { std::cell::RefCell::new(None) };
}

/// [`LevelTable::load`] один раз на набор ресурсов ([`LEVEL_TABLE`]); ошибка чтения не кэшируется.
pub(in crate::level::scene) fn cached_level_table_result(
    assets: &Rc<Assets>,
) -> Result<Rc<LevelTable>, crate::data::tables::LogicError> {
    let cached = LEVEL_TABLE.with(|slot| {
        slot.borrow().as_ref().and_then(|(owner, table)| {
            std::ptr::eq(owner.as_ptr(), Rc::as_ptr(assets)).then(|| Rc::clone(table))
        })
    });
    if let Some(table) = cached {
        return Ok(table);
    }
    let table = Rc::new(LevelTable::load(assets)?);
    LEVEL_TABLE.with(|slot| {
        *slot.borrow_mut() = Some((Rc::downgrade(assets), Rc::clone(&table)));
    });
    Ok(table)
}

/// [`cached_level_table_result`] без причины отказа.
pub(in crate::level::scene) fn cached_level_table(assets: &Rc<Assets>) -> Option<Rc<LevelTable>> {
    cached_level_table_result(assets).ok()
}

/// Ключ [`CROSSING_NUMBERS`]: уровень, адрес и размеры таблиц сетки. Номера точек перехода зависят только от масок `joint`; единственный писатель — [`crate::logic::crossing_widen`], а он добавляет запись в `properties` (длина меняется).
type CrossingKey = (String, usize, usize, usize);

thread_local! {
    /// Номера точек перехода последней сетки ([`CrossingPoints::numbers`]): `open_exit_slots` зовут на каждое движение курсора, а `from_grid` обходит всю сетку.
    static CROSSING_NUMBERS: std::cell::RefCell<Option<(CrossingKey, Rc<[u8]>)>> =
        const { std::cell::RefCell::new(None) };
}

/// [`CrossingPoints::numbers`] с кэшем по [`CrossingKey`].
fn crossing_numbers(level: &str, grid: &crate::logic::grid::Grid) -> Rc<[u8]> {
    let key = (
        level.to_owned(),
        grid.hexes.as_ptr() as usize,
        grid.hexes.len(),
        grid.properties.len(),
    );
    let cached = CROSSING_NUMBERS.with(|slot| {
        slot.borrow()
            .as_ref()
            .filter(|(cached_key, _)| *cached_key == key)
            .map(|(_, numbers)| Rc::clone(numbers))
    });
    if let Some(numbers) = cached {
        return numbers;
    }
    let numbers: Rc<[u8]> = CrossingPoints::from_grid(grid).numbers().collect();
    CROSSING_NUMBERS.with(|slot| *slot.borrow_mut() = Some((key, Rc::clone(&numbers))));
    numbers
}
