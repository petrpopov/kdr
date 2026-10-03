//! Мир: убирание и возврат фигур.

use crate::level::scene::*;

impl GameScene {
    /// Take the given bodies OUT of the drawn list, so that a body `disappear(X)` removed from the
    /// level stops being rendered.
    ///
    /// ≙ the model half of `sub_5C6960`. `[ДИЗ 0x5C69DF..0x5C69F3]` — снятие узла со сцены идёт
    /// вплотную перед удалением записи, и это ПОСЛЕДНИЕ пять инструкций функции:
    ///
    /// ```text
    /// 0x5c69df  call 0x5164e0     ; наглядная часть сущности (поле +0x10)
    /// 0x5c69e6  call 0x546430     ; снять узел со сцены совсем
    /// 0x5c69ec  call 0x516550     ; реестр
    /// 0x5c69f3  call 0x51f590     ; удалить запись
    /// ```
    ///
    /// `R4a2` эту пару восстановила — сначала сюда, потом `erase`.
    ///
    /// ⚠️ **На пути смерти сам хвост снятия записи `sub_546430` не зовёт** — `[ДИЗ
    /// 0x518C5B..0x518C63]` между `push [esi+0x1c]` и `call 0x51f590` нет ничего. Но решает судьбу
    /// узла каждая стратегия САМА: `sub_582180` освобождает слот только при бите `0x200000`
    /// (`[ДИЗ 0x582399..0x5823B9]`), `VehicleDeathStrategy` (`sub_5824F0`) — всегда («тело
    /// исчезает полностью, останков НЕТ»), а труп-останок человека узел ХРАНИТ и переводит в
    /// движение смерти (`[ДИЗ 0x5823B0..0x5823B7]`, слот 6 размещения). Поэтому смерть приходит
    /// сюда ВЫБОРОЧНО — [`Self::retire_dead_body`] зовёт этот метод только когда показа не
    /// остаётся. Разбор: `docs/audit/2026-08-23-registry-04-death.md` §2.2–2.3; более раннее
    /// утверждение отчёта `-01-structure` «перед `sub_51F590` ВСЕГДА идёт `sub_546430`» этой
    /// разведкой сужено.
    ///
    /// ⚠️ **Сдвиг — про [`PreparedLevel::characters`], а не про тела.** Тело адресуется НОМЕРОМ
    /// СУЩНОСТИ (`R4a1`) и не сдвигается ни на что и никогда: слот освобождается на месте
    /// (`[ДИЗ 0x51F5C2: mov dword [eax+edx*4], 0]`). А вот список РИСУЕМЫХ тел плотный, элемент из
    /// него вынимается со сдвигом, — поэтому каждый следующий рисуемый индекс уезжает на один и
    /// [`Body::drawn`] приходится пересчитывать ВСЕМ, иначе телу за снятым уходил бы чужой
    /// трансформ. Это пересчитывание и есть причина, по которой здесь метод, а не две строки на
    /// месте вызова.
    ///
    /// ⛔ **Зовётся ДО того, как записи снесены**: рисуемый индекс лежит внутри записи, и после
    /// `erase` спросить его было бы уже не у кого.
    ///
    /// Dropping [`Self::gpu`] is what makes the next [`GpuScene::render`] rebuild the level from the
    /// edited [`Self::prepared`]; doing it here rather than inside the caller's loop means a scene
    /// that removes five bodies in one frame still pays for exactly one rebuild.
    pub(in crate::level::scene) fn undraw_bodies(&mut self, bodies: &[usize]) {
        let mut drawn: Vec<usize> = bodies
            .iter()
            .filter_map(|&index| self.drawn_body(index))
            .collect();
        if drawn.is_empty() {
            return;
        }
        drawn.sort_unstable();
        drawn.dedup();
        let mut characters: Vec<PlacedCharacterInstance> = self.prepared.characters.to_vec();
        for &instance in drawn.iter().rev() {
            if instance < characters.len() {
                characters.remove(instance);
            }
        }
        self.prepared.characters = std::sync::Arc::from(characters);
        let numbers: Vec<usize> = self.body_numbers().collect();
        for number in numbers {
            let Some(body) = self.entities.payload_mut(number) else {
                continue;
            };
            let Some(instance) = body.drawn else { continue };
            if drawn.binary_search(&instance).is_ok() {
                body.drawn = None;
                continue;
            }
            let below = drawn.iter().filter(|&&gone| gone < instance).count();
            body.drawn = Some(instance - below);
        }
        // `R4b`: сдвиг доходит и до ТРУПОВ. Их номер рисуемого тела указывает в тот же плотный
        // список, и без этой петли фигура трупа после каждого `disappear` получала бы чужой
        // трансформ — а `Scripts/acts/_bus_turn.act` делает `disappear` каждый ход. Записи у
        // трупа своей нет (`R4c` её и сняла), так что пересчитать её негде, кроме как здесь.
        for corpse in self.corpses.iter_mut() {
            let display = corpse.display_mut();
            let Some(instance) = display.drawn else {
                continue;
            };
            if drawn.binary_search(&instance).is_ok() {
                display.drawn = None;
                continue;
            }
            let below = drawn.iter().filter(|&&gone| gone < instance).count();
            display.drawn = Some(instance - below);
        }
        self.gpu = None;
    }

    /// ≙ цепочка `sub_51FAD0` → `HumanMarker` (notify 7) → `sub_5836C0` →
    /// `sub_5ACF50` → слот 6 маркера `sub_581620` → **`sub_548450(graph, 0)`** `[ДИЗ 0x581630]`:
    /// посадка в носитель СКРЫВАЕТ фигуру бойца с карты (разбор —
    /// `docs/audit/2026-09-09-kdr144-vehicle-selection-visual.md` §2). У порта «фигура» — это
    /// инстанс в плотном списке `PreparedLevel::characters`, и скрытие — удаление инстанса с
    /// ЗАПОМИНАНИЕМ слота: [`Self::unpark_figure`] вернёт его при высадке тем же способом,
    /// каким возвращает видимость цепочка `sub_582180`-финала (`[ДИЗ 0x582391]`) и выброс
    /// экипажа при гибели носителя (`sub_5824F0`, `[ДИЗ 0x582666]`).
    pub(in crate::level::scene) fn park_figure(&mut self, index: usize) {
        let Some(drawn) = self.drawn_body(index) else {
            return;
        };
        let mut characters: Vec<crate::level::gpu::PlacedCharacterInstance> =
            self.prepared.characters.to_vec();
        if drawn >= characters.len() {
            return;
        }
        let instance = characters.remove(drawn);
        self.prepared.characters = std::sync::Arc::from(characters);
        // Сдвиг индексов — тот же, что у [`Self::undraw_bodies`]: у всех позже удалённого
        // слота `drawn` (и трупов тоже) минус один; самому телу — None плюс запись паркинга.
        let numbers: Vec<usize> = self.body_numbers().collect();
        for number in numbers {
            let Some(body) = self.entities.payload_mut(number) else {
                continue;
            };
            let Some(slot) = body.drawn else { continue };
            if slot == drawn {
                body.drawn = None;
                body.drawn_parked = Some((drawn, instance.clone()));
            } else if slot > drawn {
                body.drawn = Some(slot - 1);
            }
        }
        for corpse in self.corpses.iter_mut() {
            let display = corpse.display_mut();
            let Some(slot) = display.drawn else { continue };
            if slot > drawn {
                display.drawn = Some(slot - 1);
            }
        }
        self.gpu = None;
    }

    /// Обратная сторона [`Self::park_figure`] — высадка возвращает фигуру в тот же
    /// слот плотного списка, сдвигая индексы всех позже стоящих на один вверх.
    pub(in crate::level::scene) fn unpark_figure(&mut self, index: usize) {
        let Some((slot, instance)) = self
            .entities
            .payload_mut(index)
            .and_then(|body| body.drawn_parked.take())
        else {
            return;
        };
        let mut characters: Vec<crate::level::gpu::PlacedCharacterInstance> =
            self.prepared.characters.to_vec();
        let slot = slot.min(characters.len());
        characters.insert(slot, instance);
        self.prepared.characters = std::sync::Arc::from(characters);
        let numbers: Vec<usize> = self.body_numbers().collect();
        for number in numbers {
            let Some(body) = self.entities.payload_mut(number) else {
                continue;
            };
            let Some(current) = body.drawn else { continue };
            if current >= slot && number != index {
                body.drawn = Some(current + 1);
            }
        }
        for corpse in self.corpses.iter_mut() {
            let display = corpse.display_mut();
            let Some(current) = display.drawn else {
                continue;
            };
            if current >= slot {
                display.drawn = Some(current + 1);
            }
        }
        if let Some(body) = self.entities.payload_mut(index) {
            body.drawn = Some(slot);
        }
        self.gpu = None;
    }
}
