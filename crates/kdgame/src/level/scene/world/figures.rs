//! Мир: убирание и возврат фигур.

use crate::level::scene::*;

impl GameScene {
    /// Снять тела со списка РИСУЕМЫХ: убранное `disappear(X)` перестаёт рисоваться. Модельная
    /// половина `sub_5C6960`: `{ДИЗ 0x5C69DF..0x5C69F3}` — снятие узла стоит вплотную перед
    /// удалением записи (последние пять инструкций):
    ///
    /// ```text
    /// 0x5c69df  call 0x5164e0     ; наглядная часть сущности (поле +0x10)
    /// 0x5c69e6  call 0x546430     ; снять узел со сцены совсем
    /// 0x5c69ec  call 0x516550     ; реестр
    /// 0x5c69f3  call 0x51f590     ; удалить запись
    /// ```
    ///
    /// ⚠️ На пути смерти `sub_546430` НЕ зовётся (`{ДИЗ 0x518C5B..0x518C63}`: между `push
    /// [esi+0x1c]` и `call 0x51f590` пусто), судьбу узла решает каждая стратегия: `sub_582180`
    /// освобождает слот только при бите `0x200000` (`{ДИЗ 0x582399..0x5823B9}`),
    /// `VehicleDeathStrategy` (`sub_5824F0`) — всегда, труп человека узел ХРАНИТ и переводит в
    /// движение смерти (`{ДИЗ 0x5823B0..0x5823B7}`, слот 6 размещения); поэтому
    /// [`Self::retire_dead_body`] зовёт метод, только когда показа не остаётся («перед `sub_51F590`
    /// ВСЕГДА `sub_546430`» верно не для всех путей). ⚠️ Сдвиг — про [`PreparedLevel::characters`],
    /// не про тела: тело адресуется НОМЕРОМ СУЩНОСТИ (слот освобождается на месте, `[ДИЗ 0x51F5C2:
    /// mov dword [eax+edx*4], 0]`), список РИСУЕМЫХ плотный и сдвигается — [`Body::drawn`]
    /// пересчитывается ВСЕМ (иначе телу за снятым уйдёт чужой трансформ). ⛔ Зовётся ДО сноса
    /// записей: рисуемый индекс лежит в записи. Сброс [`World::gpu`] пересобирает уровень из
    /// [`World::prepared`] ([`GpuScene::render`]) — здесь, чтобы пять тел за кадр стоили одной
    /// пересборки.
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
        let mut characters: Vec<PlacedCharacterInstance> = self.world.prepared.characters.to_vec();
        for &instance in drawn.iter().rev() {
            if instance < characters.len() {
                characters.remove(instance);
            }
        }
        self.world.prepared.characters = std::sync::Arc::from(characters);
        let numbers: Vec<usize> = self.body_numbers().collect();
        for number in numbers {
            let Some(body) = self.world.entities.payload_mut(number) else {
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
        // Сдвиг доходит и до ТРУПОВ: их номер рисуемого тела указывает в тот же плотный список, и без петли фигура трупа после каждого `disappear` получала бы чужой трансформ (а `Scripts/acts/_bus_turn.act` делает `disappear` каждый ход). Записи у трупа нет, пересчитать её негде, кроме здесь.
        for corpse in self.objects.corpses.iter_mut() {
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
        self.world.invalidate_gpu();
    }

    /// ≙ цепочка `sub_51FAD0` → `HumanMarker` (notify 7) → `sub_5836C0` → `sub_5ACF50` → слот 6 маркера `sub_581620` → **`sub_548450(graph, 0)`** `{ДИЗ 0x581630}`: посадка в носитель СКРЫВАЕТ фигуру бойца с карты. У порта фигура — инстанс в плотном списке `PreparedLevel::characters`, скрытие — удаление инстанса с ЗАПОМИНАНИЕМ слота: [`Self::unpark_figure`] вернёт его при высадке так же, как возвращает видимость финал `sub_582180` (`{ДИЗ 0x582391}`) и выброс экипажа при гибели носителя (`sub_5824F0`, `{ДИЗ 0x582666}`).
    pub(in crate::level::scene) fn park_figure(&mut self, index: usize) {
        let Some(drawn) = self.drawn_body(index) else {
            return;
        };
        let mut characters: Vec<crate::level::gpu::PlacedCharacterInstance> =
            self.world.prepared.characters.to_vec();
        if drawn >= characters.len() {
            return;
        }
        let instance = characters.remove(drawn);
        self.world.prepared.characters = std::sync::Arc::from(characters);
        // Сдвиг индексов тот же, что у [`Self::undraw_bodies`]: у всех позже удалённого слота `drawn` (и трупов) минус один; самому телу — None плюс запись паркинга.
        let numbers: Vec<usize> = self.body_numbers().collect();
        for number in numbers {
            let Some(body) = self.world.entities.payload_mut(number) else {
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
        for corpse in self.objects.corpses.iter_mut() {
            let display = corpse.display_mut();
            let Some(slot) = display.drawn else { continue };
            if slot > drawn {
                display.drawn = Some(slot - 1);
            }
        }
        self.world.invalidate_gpu();
    }

    /// Обратная сторона [`Self::park_figure`]: высадка возвращает фигуру в тот же слот плотного списка, сдвигая индексы позже стоящих на один вверх.
    pub(in crate::level::scene) fn unpark_figure(&mut self, index: usize) {
        let Some((slot, instance)) = self
            .world
            .entities
            .payload_mut(index)
            .and_then(|body| body.drawn_parked.take())
        else {
            return;
        };
        let mut characters: Vec<crate::level::gpu::PlacedCharacterInstance> =
            self.world.prepared.characters.to_vec();
        let slot = slot.min(characters.len());
        characters.insert(slot, instance);
        self.world.prepared.characters = std::sync::Arc::from(characters);
        let numbers: Vec<usize> = self.body_numbers().collect();
        for number in numbers {
            let Some(body) = self.world.entities.payload_mut(number) else {
                continue;
            };
            let Some(current) = body.drawn else { continue };
            if current >= slot && number != index {
                body.drawn = Some(current + 1);
            }
        }
        for corpse in self.objects.corpses.iter_mut() {
            let display = corpse.display_mut();
            let Some(current) = display.drawn else {
                continue;
            };
            if current >= slot {
                display.drawn = Some(current + 1);
            }
        }
        if let Some(body) = self.world.entities.payload_mut(index) {
            body.drawn = Some(slot);
        }
        self.world.invalidate_gpu();
    }
}
