//! Тактика: позы тел, действия и толчки для отрисовки.

use crate::level::scene::*;

/// Всё, что один кадр отдаёт телам в рендер, уже переведённое в индексы РИСУЕМЫХ тел —
/// см. [`GameScene::take_character_pushes`], который это и собирает (и почему в одном месте).
#[derive(Default)]
pub(in crate::level::scene) struct CharacterPushes {
    pub(in crate::level::scene) transforms: Vec<(usize, [f32; 3], f32)>,
    /// п. 2: заказы действий несут выбранный на логике ВАРИАНТ клипа (`+0x160`) —
    /// едут рендеру через `set_character_action_clip_override`, тот же шов, что у клипа смерти.
    pub(in crate::level::scene) actions: Vec<(usize, Action, Option<usize>)>,
    pub(in crate::level::scene) stance_pools: Vec<(usize, StancePools)>,
    pub(in crate::level::scene) held_kinds: Vec<(usize, Option<usize>)>,
}

impl GameScene {
    /// **The ONE way this port turns a body — logic and picture together.**
    ///
    /// ⛔ The defect it exists to make impossible, found by a live run on 2026-08-15: a drone stood
    /// point-blank next to the player, turned onto him (measured: it finished on `300.0°` against a
    /// bearing of `299.3°`) and fired twice — while on screen it went on facing the rubbish heap it
    /// had walked toward. The heading was right; nothing ever told the renderer.
    ///
    /// The port had THREE bare writers of `facing_degrees` and only ONE of them pushed the GPU
    /// override, and that one only because it happened to sit on the walking path
    /// ([`Self::active_movement_transform`]). `RotateActivity`'s own step and `ShootOrder::Turn`
    /// wrote the field and stopped there. In the engine this cannot happen: `Vehicle` and `Person`
    /// both inherit `RealEntity` slot 0 (`sub_449660`) unchanged, that slot is the single setter of
    /// the angle, and the transform it feeds (`sub_4B6840`) is plain `RotZ(angle)` with no extra
    /// model matrix anywhere in the pipeline. One function, so nothing to forget.
    ///
    /// ⚠️ **This is not a vehicle bug and must not be fixed with a vehicle branch** — the engine has
    /// no per-class rule at all (`tech.txt` and `species/vehicle.txt` carry no angular column;
    /// `Vehicle` overrides five slots and neither `0` nor `1` is among them). People were equally
    /// broken; they just hide it, because a person almost always turns while walking or while
    /// playing a turn clip. `drone` has `Turn = -` in `vehicle.txt` — no turn clip at all — so the
    /// hard transform is its only way to face anywhere, which is why the drone is what exposed it.
    pub(in crate::level::scene) fn set_body_facing(&mut self, index: usize, radians: f32) {
        let Some(placement) = self.try_body_mut(index) else {
            return;
        };
        placement.facing_degrees = radians.to_degrees();
        self.facing_pushes.insert(index);
    }

    /// **Где КАЖДОЕ тело стоит ПРЯМО СЕЙЧАС** — те же тройки, что и у остальных пушей
    /// ([`Self::take_facing_changes`]), но для всей расстановки сразу и без «изменилось ли».
    ///
    /// Нужно ровно в одном месте — сразу после ПЕРЕСБОРКИ уровня. Живой прогон 2026-08-19
    /// (находка 3.3): порт хранит место тела дважды — логически в
    /// [`PopulationPlacement::position`] и в рендере, в списке `prepared.characters`, откуда
    /// строятся инстансы. Второй список слепок ЗАГРУЗКИ: скриптовый спавн и снятие тела роняют
    /// `Self::gpu`, следующий кадр собирает уровень заново — и все фигуры возвращаются туда, где
    /// стояли при загрузке. Игрок видел это так: «фигурка хакера пропала с места, где стоит кольцо,
    /// и торчит из-под HUD в точке высадки; пошёл — вернулась на место». «Пошёл — вернулась» —
    /// потому что ходьба пушит трансформ заново.
    ///
    /// ⛔ У оригинала такого расхождения нет по устройству: модель — часть сущности
    /// (`GraphHuman`), у сущности одно место, и пересобирать нечего. Значит порт обязан заново
    /// сообщить рендеру то, что и так знает.
    pub(in crate::level::scene) fn all_body_transforms(&self) -> Vec<(usize, [f32; 3], f32)> {
        // п.2-бис: идущих тел несколько — живая поза каждого берётся из ЕГО ходьбы.
        let walkers: std::collections::BTreeMap<usize, ([f32; 3], f32)> = self
            .active_movement_transforms()
            .into_iter()
            .map(|(index, position, facing)| (index, (position, facing)))
            .collect();
        self.body_numbers()
            .filter_map(|index| {
                let drawn = self.drawn_body(index)?;
                // Идущее тело живёт на своём ходоке, а не на размещении — то же правило, что у
                // кольца выделения ([`Self::entity_world_position`]).
                if let Some((position, facing)) = walkers.get(&index) {
                    return Some((drawn, *position, *facing));
                }
                let placement = self.try_body(index)?;
                Some((drawn, placement.position, placement.facing_degrees))
            })
            .chain(
                self.orphaned_corpses()
                    .map(|display| (display.drawn, display.position, display.facing_degrees))
                    .filter_map(|(drawn, position, facing)| Some((drawn?, position, facing))),
            )
            .collect()
    }

    /// **`R4b`: трупы, у которых хозяина уже НЕТ** — единственный источник трупа для всех
    /// четырёх сборщиков пересборки.
    ///
    /// Пока запись жива (стратегия гибели отказалась её отдавать), труп попадает в сборщики
    /// обычным обходом, и повторять его отсюда нельзя — рендер получил бы два пуша на один и тот же
    /// номер рисуемого тела. Отсюда и отбор.
    ///
    /// ⛔ **Признак «осиротел» лежит НА ТРУПЕ, а не вычисляется по номеру, и это правка `R4d`
    /// (дефект найден проверкой `R4c`).** Прежняя редакция спрашивала «пуст ли слот с этим
    /// номером» — а после `R4c` номер освобождается сразу и достаётся следующему созданному телу
    /// (`[ДИЗ 0x516EB7..0x516ECC]`, поиск первого свободного слота с единицы, метки поколения нет).
    /// Значит на первом же `spawnz` слот снова занят, труп молча выпадал из ВСЕХ пушей, и
    /// пересборка ставила его фигуру туда, где тело стояло при ЗАГРУЗКЕ. На `china_town`
    /// `Scripts/acts/_bus_turn.act` делает `disappear` + `spawnz` каждый ход, то есть номера
    /// переиспользуются постоянно. Ни одна проверка этого не видела: [`Self::debug_corpse_display`]
    /// и [`Self::debug_corpse_numbers`] читают дом напрямую, мимо отбора; сторожит теперь
    /// [`Self::debug_rebuild_transforms`].
    ///
    /// Ответ ставится там, где он и становится правдой — в [`Self::retire_dead_body`], по ответу
    /// стратегии гибели.
    pub(in crate::level::scene) fn orphaned_corpses(&self) -> impl Iterator<Item = &CorpseDisplay> {
        self.corpses
            .iter()
            .map(crate::logic::death::Corpse::display)
            .filter(|display| display.orphaned)
    }

    /// **В какой СТОЙКЕ каждое тело стоит прямо сейчас** — вторая половина той же пересборки,
    /// что и [`Self::all_body_transforms`], и заведена тем же живым прогоном.
    ///
    /// Владелец, 2026-08-19, `china_town`: «присел, сдал ход; после хода ИИ иконка в HUD показывает,
    /// что он сидит, а фигурка стоит и ходит стоячей анимацией». Логика при этом цела —
    /// [`PopulationPlacement::stance`] так и остаётся `Crouch`. Расходится доставка: строку матрицы
    /// клипов рендер знает только потому, что ему её однажды сообщили ([`Self::set_stance`] ->
    /// [`Self::pending_stance_pools`], `sub_449800`), а инстансы строятся из
    /// `PreparedLevel::characters` — слепка ЗАГРУЗКИ, где строка стоячая.
    ///
    /// `[ДАН]` Почему это било КАЖДЫЙ ход именно на `china_town`: `Scripts/acts/_bus_turn.act`
    /// вешает на `on_start_turn` счётчик `bus_turn_counter`, и на его значениях `1..4` идут
    /// `disappear(city_bus_*) & spawnz(city_bus_*)` — то есть пересборка уровня на каждом из первых
    /// четырёх ходов цикла (счётчик сбрасывается на `> 6`). Отсюда и «после хода ИИ» в описании
    /// владельца: ход начинается — автобус переезжает — уровень пересобирается.
    ///
    /// Тело, чью строку слепок и так держит, из списка выпадает: пересобранный инстанс уже играет
    /// её, а лишний пуш пере-выбрал бы клип (`Instance::set_stance_pools` тянет новый номер из
    /// своего генератора) и завёл бы полусекундное смешение на ровном месте.
    pub(in crate::level::scene) fn all_body_stance_pools(&self) -> Vec<(usize, StancePools)> {
        self.body_numbers()
            .filter_map(|index| {
                let drawn = self.drawn_body(index)?;
                let pools = self.body_pools(index)?;
                let placement = self.try_body(index)?;
                // `R7`: блоков три, а не два -- боевая стойка играет свой.
                let wanted = pools.for_stance(placement.stance);
                let snapshot = self.prepared.characters.get(drawn)?;
                if std::sync::Arc::ptr_eq(&snapshot.clip_pool, &wanted.stay) {
                    return None;
                }
                Some((drawn, wanted.clone()))
            })
            // `R4b`: труп без записи берёт свою строку из дома — [`Self::orphaned_corpses`].
            .chain(self.orphaned_corpses().filter_map(|display| {
                let drawn = display.drawn?;
                let wanted = display.stance_pools.as_ref()?;
                let snapshot = self.prepared.characters.get(drawn)?;
                if std::sync::Arc::ptr_eq(&snapshot.clip_pool, &wanted.stay) {
                    return None;
                }
                Some((drawn, wanted.clone()))
            }))
            .collect()
    }

    /// **Что у каждого тела в руке прямо сейчас** — третья половина той же пересборки
    /// ([`Self::all_body_transforms`], [`Self::all_body_stance_pools`]).
    ///
    /// Предмет в руке — такой же разовый пуш ([`Self::take_held_kind_changes`], `sub_548020`), и
    /// теряется он тем же способом: инстанс собирается со слепочным `held_kind`, а
    /// [`PopulationPlacement::drawn_prop_kind`] помнит «рендеру уже сказали» — то есть после
    /// пересборки разница не находится НИКОГДА, и в руке навсегда остаётся предмет времён загрузки.
    ///
    /// Выпадает тело, у которого слепок и так держит нужный вид.
    pub(in crate::level::scene) fn all_body_held_kinds(&self) -> Vec<(usize, Option<usize>)> {
        self.body_numbers()
            .filter_map(|index| {
                let drawn = self.drawn_body(index)?;
                let wanted = self.active_prop_kind(index);
                if self.prepared.characters.get(drawn)?.held_kind == wanted {
                    return None;
                }
                Some((drawn, wanted))
            })
            // п. 1: у трупа в руке ТО, ЧТО БЫЛО ПРИ ЖИЗНИ, — вид предмета захвачен
            // ДО опустошения склада ([`Self::retire_dead_body`]) и едет из дома
            // ([`CorpseDisplay::held_kind`]). Прежняя редакция («всегда гасить») была следствием
            // чтения склада живьём: к моменту смерти он уже пуст (`[ДИЗ 0x5822C6..0x58238B]` —
            // оба обхода склада стоят до развилки по биту `0x200000`), а модель в руке у
            // оригинала — часть узла показа, и `sub_548020` смерть её не трогает: в
            // `sub_582180..0x5823CE` вызова нет вовсе. Сторожит
            // `a_corpse_that_died_holding_an_item_pushes_it_to_the_rebuild`.
            .chain(self.orphaned_corpses().filter_map(|display| {
                let drawn = display.drawn?;
                let wanted = display.held_kind;
                // Тот же «выпадает, у кого слепок и так держит нужный вид», что и у живых тел
                // выше: лишний пуш вертебуферам предмета ни к чему.
                if self.prepared.characters.get(drawn)?.held_kind == wanted {
                    return None;
                }
                Some((drawn, wanted))
            }))
            .collect()
    }

    /// **`R4d`: единственный писатель [`Body::playing`]** — «сущности заказали движение».
    ///
    /// ≙ `sub_448B40` целиком в той части, которая трогает поле: `[ДИЗ 0x448BA3..0x448BAD]`
    /// ранний выход (`test [edi+0x158], 0x1C052; je выход`, то есть заказ ТОГО ЖЕ движения —
    /// не-действие, если бит не в маске повторного пуска), и `[ДИЗ 0x448C8F]` сама запись. Гейт
    /// раннего выхода у порта уже перенесён и лежит в логике —
    /// [`crate::logic::idle::should_restart`]; здесь он спрашивается ровно затем, чтобы запись не
    /// сдвигала отсчёт клипа каждый кадр, пока ходок пушит `Walk`.
    ///
    /// **п. 2: тот же заход пишет и ВАРИАНТ клипа.** У оригинала `sub_448B40`,
    /// пройдя гейт, зовёт `sub_44A000` (слот 29), и та пишет `+0x160` =
    /// `аргумент % счёт` по ячейке `[стойка][действие][класс]`
    /// (`[ДИЗ 0x44A107: mov edi, [ebx + eax*4 + 0x2b8]]`, `[ДИЗ 0x44A1FA]`; аргумент подаёт
    /// `rand()` вызывающего). Здесь то же самое, тем же жребием, каким KDR-41 выбрал клип
    /// смерти: `сцена::rng.next_below(счёт)` по [`StancePools::cell`] ТЕКУЩЕЙ стойки. Пустая
    /// ячейка — `None`: `sub_44A000` на ней выходит, не играя ничего, и у порта вариант
    /// выбирает сам инстанс.
    ///
    /// ⚠️ Гейт — ДО жребия: заказ того же действия не-действие и жребий НЕ крутит (генератор
    /// не сдвигается), в полном согласии с ранним выходом `sub_448B40`.
    ///
    /// ⚠️ Тело, чьей записи уже нет (умерло этим же кадром), просто выпадает: слот пуст ⇒ тела нет
    /// ([`Body`]'s own doc).
    ///
    /// Возвращает вариант, который запись несёт ПОСЛЕ этого заказа (`None` — «выбери сам»):
    /// тот же номер уезжает в пуш кадра ([`Self::take_character_pushes`]) и в пересборку
    /// ([`Self::all_body_actions`]), так что рендер получает ОДИН вариант из одного источника.
    pub(in crate::level::scene) fn note_action_played(
        &mut self,
        index: usize,
        action: Action,
    ) -> Option<usize> {
        let clock = self.clock_seconds;
        // Счёт ячейки жребия снимается ДО mutable-займа записи: у `body_pools` и `try_body`
        // общий `&self`, а ниже занята запись реестра. Из всей ячейки жребию нужен только счёт.
        let cell_count = match self.try_body(index) {
            Some(placement) => {
                let stance = placement.stance;
                self.body_pools(index)
                    .map_or(0, |pools| pools.for_stance(stance).cell(action).len())
            }
            None => 0,
        };
        let body = self.entities.payload_mut(index)?;
        let current = body.playing.map_or(SNAPSHOT_ACTION, PlayingAction::action);
        if !crate::logic::idle::should_restart(current, action) {
            return body.playing.and_then(PlayingAction::clip);
        }
        let clip = if cell_count == 0 {
            None
        } else {
            let count = u32::try_from(cell_count).unwrap_or(u32::MAX);
            Some(self.rng.next_below(count) as usize)
        };
        body.playing = Some(PlayingAction {
            action,
            since_clock: clock,
            clip,
        });
        // п.31 аудита (§A8): хвост `sub_448B40` — ЗДЕСЬ же, после записи состояния,
        // драйвер играет реплику ПО БИТУ: бит `4` («ранен») → строка `hurt` (ключ `5`,
        // позиционная). Только `Action::Hurt`: `Fall` — бит `0x40`, ветки с ключом не имеет.
        // Гейта повтора не нужно: до сюда доходит ТОЛЬКО настоящая смена состояния.
        if action == Action::Hurt {
            self.play_bank_voice(
                index,
                sound::VoiceLine {
                    row: sound::EVENT_HURT,
                    subkey: "",
                    flat: false,
                },
            );
        }
        clip
    }

    /// **`R4d`: что каждое тело играет прямо сейчас — ЧЕТВЁРТЫЙ сборщик пересборки**, рядом с
    /// [`Self::all_body_transforms`], [`Self::all_body_stance_pools`] и
    /// [`Self::all_body_held_kinds`].
    ///
    /// Перепись всех разовых пушей и доказательство того, что движение — поле сущности, а не
    /// состояние инстанса, — дока [`PlayingAction`]. Здесь только правило отбора: тело без записи
    /// движения выпадает, потому что свежесобранный инстанс и так стоит на [`SNAPSHOT_ACTION`].
    ///
    /// ⛔ **Труп берётся из дома, как и у трёх соседей** ([`Self::orphaned_corpses`]), и движение у
    /// него своё: `[ДИЗ 0x5823B0..0x5823B9]` стратегия гибели играет строку `Death`, а не ту, в
    /// которой тело застали. Без этого труп, убитый на ходу, после пересборки снова перебирал бы
    /// ногами ([`Self::lay_corpse`], там же разбор дефекта).
    ///
    /// ⚠️ Клипов строки `Death` у порта теперь есть РОВНО ТЕ, что лежат в death-ячейках видов
    /// (восьмая строка [`StancePools`]), и труп доезжает до рендера С ВЫБРАННЫМ КЛИПОМ
    /// (`death_clip` из его дома) — четвёртое число кортежа. KDR-34 п. 2: и ЖИВЫЕ тела везут
    /// свой вариант — [`PlayingAction::clip`], выбранный жребием записи при заказе движения, —
    /// так что пересборка больше не перетряхивает заказанные варианты заново. Остаток (самопереходы
    /// доигравших клипов, `Stay → Lazy → Stay`) — долг KDR-34 п. 3, план в его спеке.
    pub(in crate::level::scene) fn all_body_actions(
        &self,
    ) -> Vec<(usize, Action, f32, Option<usize>)> {
        self.body_numbers()
            .filter_map(|index| {
                let drawn = self.drawn_body(index)?;
                let playing = self.entities.payload(index)?.playing?;
                Some((
                    drawn,
                    playing.action(),
                    playing.since_clock(),
                    playing.clip(),
                ))
            })
            .chain(self.orphaned_corpses().filter_map(|display| {
                let playing = display.playing?;
                Some((
                    display.drawn?,
                    playing.action(),
                    playing.since_clock(),
                    display.death_clip,
                ))
            }))
            .collect()
    }

    /// The bodies [`Self::set_body_facing`] turned since the last frame, as GPU transform pushes.
    ///
    /// Same "drain once per frame" contract as [`Self::take_held_kind_changes`]: a still level
    /// pushes nothing. The position travels with the facing because
    /// `GpuLevel::set_character_transform_override` takes both — a body that turned on the spot
    /// simply re-sends the position it already had.
    pub(in crate::level::scene) fn take_facing_changes(&mut self) -> Vec<(usize, [f32; 3], f32)> {
        std::mem::take(&mut self.facing_pushes)
            .into_iter()
            .filter_map(|index| {
                let placement = self.try_body(index)?;
                Some((index, placement.position, placement.facing_degrees))
            })
            .collect()
    }

    /// b: `(entity number, world position, facing degrees)` triples of EVERY body currently
    /// walking ([`Self::active_movements`] — п.2-бис: пер-тельные ходьбы, как муверы
    /// оригинала на сущностях), for a caller (the live render loop's own GPU-transform push, or
    /// a capture/test driving the same thing without a window) to feed into
    /// [`crate::level::gpu::GpuLevel::set_character_transform_override`]. Empty when nobody is
    /// walking.
    #[must_use]
    pub fn active_movement_transforms(&self) -> Vec<(usize, [f32; 3], f32)> {
        self.active_movements
            .iter()
            .map(|active| {
                (
                    active.index,
                    active.body.position().to_array(),
                    active.body.facing().to_degrees(),
                )
            })
            .collect()
    }

    /// B, единственный ходок: [`Self::active_movement_transforms`]'s FIRST entry — самая
    /// ранняя по старту ходьба. Оставлен для ответов «кто-то идёт и где он» одним значением
    /// (`None` — никто не идёт); рендер и конусы пользуются множественной версией.
    #[must_use]
    pub fn active_movement_transform(&self) -> Option<(usize, [f32; 3], f32)> {
        self.active_movements.first().map(|active| {
            (
                active.index,
                active.body.position().to_array(),
                active.body.facing().to_degrees(),
            )
        })
    }

    /// c: `(entity number, action)` of EVERY body currently walking, for a caller to feed
    /// into [`crate::level::gpu::GpuLevel::set_character_action_override`] the same frame it
    /// pushes [`Self::active_movement_transforms`] -- `crate::logic::movement::action_for`'s own
    /// table, applied to each walker's live [`crate::logic::movement::MovingBody::progress`].
    ///
    /// `gait` is the WALKING BODY's own live [`PopulationPlacement::gait`], so a body put into
    /// [`movepoints::Gait::Run`] actually plays the species matrix's `Run` row rather than its
    /// `Walk` one (the original picks the row by mask, `8` vs `0x100`, recon note `0x5476B0`). This
    /// used to be a hardcoded `Gait::Walk` -- it is the one call site that had to start reading a
    /// live value.
    ///
    /// Falls back to [`movepoints::Gait::Walk`] if the walker's own placement has somehow gone
    /// (impossible in practice: у слота, выданного обходом, тело есть по построению), rather
    /// than dropping the action entirely -- a walking body must always be given SOME action to play.
    ///
    /// Empty when nobody is walking, same as [`Self::active_movement_transforms`].
    #[must_use]
    pub fn active_movement_actions(&self) -> Vec<(usize, Action)> {
        self.active_movements
            .iter()
            .map(|active| {
                let gait = self
                    .try_body(active.index)
                    .map_or(movepoints::Gait::Walk, |placement| placement.gait);
                (
                    active.index,
                    movement::action_for(active.body.progress(), gait),
                )
            })
            .collect()
    }

    /// C, единственный ходок: [`Self::active_movement_actions`]'s FIRST entry.
    #[must_use]
    pub fn active_movement_action(&self) -> Option<(usize, Action)> {
        self.active_movement_actions().into_iter().next()
    }

    /// c: consumes [`Self::just_stopped_movements`] -- `Some((index, Action::Stay))` exactly
    /// once per body that stopped, the frame after a walk this scene was driving actually ends,
    /// `None` every other call. A caller (the live render loop, or a capture/test driving the same
    /// thing) pushes this into
    /// [`crate::level::gpu::GpuLevel::set_character_action_override`] whenever it is `Some`, so the
    /// body that just arrived actually stops replaying its `Action::Walk` pool
    /// ([`Self::just_stopped_movements`]'s own doc explains why one explicit push is required here,
    /// unlike [`Self::active_movement_transform`]'s position, which stays put on its own once
    /// pushed). п.2-бис: очередь FIFO — несколькими остановками одного кадра выдаётся
    /// по одному на вызов.
    pub fn take_stopped_movement_action(&mut self) -> Option<(usize, Action)> {
        if self.just_stopped_movements.is_empty() {
            None
        } else {
            Some((self.just_stopped_movements.remove(0), Action::Stay))
        }
    }

    /// **Единственный сборщик всего, что кадр отдаёт телам в рендер** — и единственное место,
    /// где индексы тел переводятся в индексы РИСУЕМЫХ тел ([`Self::drawn_body`]).
    ///
    /// ⛔ Дефект живого прогона 2026-08-16, ради которого этот сборщик и появился: шесть пушей
    /// стояли врассыпную прямо в [`GpuScene::render`], каждый со СВОИМ индексом тела, и ни один не
    /// переводился. На карте без пропущенных тел это работает по совпадению (`h_house`:
    /// `placements=31`, `characters=31`), а на `china_town` (`71` против `68` — три торговца не
    /// рисуются) пришедший отрядный боец лежит в `placements[70]` и в `characters[67]`: пуш уходил
    /// по индексу `70`, которого в списке рисуемых тел нет вовсе. Игрок ходил, очки списывались,
    /// кольцо выделения ехало — фигурка стояла. Собрано в одно место, чтобы забыть перевод было
    /// НЕГДЕ.
    ///
    /// ⚠️ Числа этого замера — в нумерации ДО `R4a1`, то есть индексы списка расстановки. Сегодня
    /// тот же боец носил бы номер сущности `71`; сам перекос никуда не делся — рисуемых тел
    /// по-прежнему меньше, и их список по-прежнему плотный.
    ///
    /// Что берётся (и почему именно тут — борроу-чекер: ниже `render` держит `&mut self.gpu`):
    ///
    /// * `transforms` — сперва тела, ПОВЕРНУВШИЕСЯ с прошлого кадра ([`Self::set_body_facing`]),
    ///   затем живая поза одного ходока ([`Self::active_movement_transform`]). Порядок значим:
    ///   ходок, который ещё и поворачивается, обязан закончить на СВОЁМ живом значении, а не на
    ///   снятом в начале кадра.
    /// * `actions` — клип ходока ([`Self::active_movement_action`]), затем один `Action::Stay` для
    ///   того, кто только что дошёл ([`Self::take_stopped_movement_action`]), затем выстрел
    ///   ([`Self::take_shot_action`], M13/P1-16 — `sub_5BC260`, коды `12`/`13`), затем ранение
    ///   жертвы прилётшей пули ([`Self::pending_hit_action`] — `sub_584D60`, коды `4`/`7`).
    ///   Стреляющий идёт последним намеренно: в один кадр он побеждает залежавшуюся заявку на
    ///   ходьбу. Ранение — ещё позже него: заказ в момент прилёта пули.
    /// * `stance_pools` — то, что наставил [`Self::set_stance`] (`sub_449800`).
    /// * `held_kinds` — предметы в руках, сменившиеся с прошлого кадра
    ///   ([`Self::take_held_kind_changes`], `sub_548020`).
    ///
    /// Тело, которое не рисуется вовсе (торговец, несобравшийся скин), из каждого списка просто
    /// выпадает: рисовать нечего, и слепой пуш в чужой слот — как раз то, чем этот дефект был.
    pub(in crate::level::scene) fn take_character_pushes(&mut self) -> CharacterPushes {
        let facing = self.take_facing_changes();
        // п.2-бис: ходоков несколько — трансформы и клипы ВСЕХ живых ходьб, стоп-кадры
        // всех остановившихся этим кадром.
        let walkers = self.active_movement_transforms();
        let walking = self.active_movement_actions();
        let stopped: Vec<(usize, Action)> = self
            .just_stopped_movements
            .drain(..)
            .map(|index| (index, Action::Stay))
            .collect();
        // P7: выстрел и бросок приходят УЖЕ С выбранным вариантом — жребий
        // (`note_action_played`) крутанулся в момент заказа, там же, где дедлайн активности.
        // Второй жребий здесь перекатывал бы вариант (ячейки `Shoot`/`ShootRecoil` ретриггерятся)
        // и разводил бы таймер с картинкой.
        let shot = self.take_shot_action();
        // замах/бросок (`ThrowActivity`) в той же цепочке, что и выстрел, — побеждает
        // последний заказ, как у пары ходьба/выстрел выше.
        let thrown = self.take_throw_action();
        // `R4d`: **запись узнаёт о движении ЗДЕСЬ, там же, где делается разовый пуш.** Порядок
        // тот же, что и в самом списке `actions` ниже (ходок, дошедший, стреляющий, бросающий),
        // потому что побеждает последний — и в записи обязан победить тот же, кто победит в рендере.
        // п. 2: заказ несёт и выбранный вариант клипа (`note_action_played` крутит
        // жребий `sub_44A000` на стороне записи) — тот же номер едет в пуш и в пересборку.
        let mut actions = Vec::new();
        for (index, action) in walking.iter().chain(&stopped) {
            let clip = self.note_action_played(*index, *action);
            actions.push((*index, *action, clip));
        }
        actions.extend(shot);
        actions.extend(thrown);
        // Ранения — САМЫЙ ПОЗДНИЙ заказ: прилетевшая пуля перебивает и ходьбу, и стреляющего,
        // и бросающего («побеждает последний», как у пары выше). У оригинала заказ
        // `sub_584D60` и есть последний по времени: он случается в момент ПРИЛЁТА пули, когда
        // заказы стрелявшего давно раздааны.
        actions.extend(self.pending_hit_action.take());
        let stances: Vec<(usize, StancePools)> = self.pending_stance_pools.drain(..).collect();
        let held = self.take_held_kind_changes();
        CharacterPushes {
            transforms: facing
                .into_iter()
                .chain(walkers)
                .filter_map(|(index, position, facing_degrees)| {
                    Some((self.drawn_body(index)?, position, facing_degrees))
                })
                .collect(),
            actions: actions
                .into_iter()
                .filter_map(|(index, action, clip)| Some((self.drawn_body(index)?, action, clip)))
                .collect(),
            stance_pools: stances
                .into_iter()
                .filter_map(|(index, pools)| Some((self.drawn_body(index)?, pools)))
                .collect(),
            held_kinds: held
                .into_iter()
                .filter_map(|(index, kind)| Some((self.drawn_body(index)?, kind)))
                .collect(),
        }
    }
}
