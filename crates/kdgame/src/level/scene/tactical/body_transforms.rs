//! Тактика: позы тел, действия и толчки для отрисовки.

use crate::level::scene::*;

impl GameScene {
    /// ЕДИНСТВЕННЫЙ способ повернуть тело — логика и картинка вместе. Дефект, который он делает невозможным (живой прогон): дрон встал вплотную к игроку, повернулся на него (кончил на `300.0°` при азимуте `299.3°`) и дважды выстрелил, а на экране смотрел на кучу мусора, к которой шёл: курс верный, но рендереру никто не сообщил.
    /// У порта было ТРИ голых писателя `facing_degrees`, GPU-оверрайд пушил лишь один (случайно сидящий на пути ходьбы, [`Self::active_movement_transform`]); шаг `RotateActivity` и `ShootOrder::Turn` писали поле и останавливались. В движке так не бывает: `Vehicle` и `Person` наследуют слот 0 `RealEntity` (`sub_449660`) без изменений, он — единственный сеттер угла, а трансформ из него (`sub_4B6840`) — обычный `RotZ(angle)` без дополнительной матрицы модели. Одна функция — нечего забыть.
    /// ⚠️ Это не баг машины и чинить его веткой для машин нельзя: правила по классу в движке нет (`tech.txt` и `species/vehicle.txt` не несут угловой колонки; `Vehicle` переопределяет пять слотов, среди них нет `0` и `1`). Люди ломались так же, но скрывали: человек почти всегда поворачивается при ходьбе или клипе поворота. У `drone` в `vehicle.txt` `Turn = -` — клипа поворота нет, жёсткий трансформ — единственный способ куда-то смотреть, поэтому дефект проявил дрон.
    pub(in crate::level::scene) fn set_body_facing(&mut self, index: usize, radians: f32) {
        let Some(placement) = self.try_body_mut(index) else {
            return;
        };
        placement.facing_degrees = radians.to_degrees();
        self.outbox.facing.insert(index);
    }

    /// Где КАЖДОЕ тело стоит ПРЯМО СЕЙЧАС: те же тройки, что у остальных пушей ([`Self::take_facing_changes`]), но для всей расстановки сразу и без «изменилось ли». Нужно в одном месте — сразу после ПЕРЕСБОРКИ уровня. Порт хранит место тела дважды: логически в [`PopulationPlacement::position`](crate::logic::placement::PopulationPlacement::position) и в рендере, в `prepared.characters`, откуда строятся инстансы; второй — слепок ЗАГРУЗКИ. Скриптовый спавн и снятие тела меняют слепок тел, следующий кадр пересобирает население заново (`World::invalidate_gpu`), и все фигуры возвращаются туда, где стояли при загрузке («фигурка хакера пропала с места, где стоит кольцо, и торчит из-под HUD; пошёл — вернулась»: ходьба пушит трансформ заново).
    /// У оригинала расхождения нет по устройству: модель — часть сущности (`GraphHuman`), у сущности одно место, пересобирать нечего; порт обязан заново сообщить рендеру то, что и так знает.
    pub(in crate::level::scene) fn all_body_transforms(&self) -> Vec<(usize, [f32; 3], f32)> {
        // Идущих тел несколько: живая поза каждого берётся из ЕГО ходьбы.
        let walkers: std::collections::BTreeMap<usize, ([f32; 3], f32)> = self
            .active_movement_transforms()
            .into_iter()
            .map(|(index, position, facing)| (index, (position, facing)))
            .collect();
        self.body_numbers()
            .filter_map(|index| {
                let drawn = self.drawn_body(index)?;
                // Идущее тело живёт на своём ходоке, а не на размещении — то же правило, что у кольца выделения ([`Self::entity_world_position`]).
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

    /// Трупы, у которых хозяина уже НЕТ, — единственный источник трупа для всех четырёх сборщиков пересборки. Пока запись жива (стратегия гибели отказалась её отдавать), труп попадает в сборщики обычным обходом, и повторять его отсюда нельзя — рендер получил бы два пуша на один номер.
    /// Признак «осиротел» лежит НА ТРУПЕ, а не вычисляется по номеру: «пуст ли слот с этим номером» не годилось — номер освобождается сразу и достаётся следующему созданному телу (`{ДИЗ 0x516EB7..0x516ECC}`, первый свободный слот с единицы, метки поколения нет), на первом же `spawnz` слот снова занят, труп молча выпадал из ВСЕХ пушей, и пересборка ставила его фигуру туда, где тело стояло при ЗАГРУЗКЕ. На `china_town` `Scripts/acts/_bus_turn.act` делает `disappear` + `spawnz` каждый ход, номера переиспользуются постоянно. Проверки этого не видели ([`Self::debug_corpse_display`] и [`Self::debug_corpse_numbers`] читают дом мимо отбора); сторожит [`Self::debug_rebuild_transforms`]. Ответ ставится там, где становится правдой, — в [`Self::retire_dead_body`], по ответу стратегии гибели.
    pub(in crate::level::scene) fn orphaned_corpses(&self) -> impl Iterator<Item = &CorpseDisplay> {
        self.objects
            .corpses
            .iter()
            .map(crate::logic::death::Corpse::display)
            .filter(|display| display.orphaned)
    }

    /// В какой СТОЙКЕ каждое тело стоит прямо сейчас — вторая половина той же пересборки, что [`Self::all_body_transforms`]. Владелец, `china_town`: «присел, сдал ход; после хода ИИ иконка в HUD показывает, что он сидит, а фигурка стоит и ходит стоячей анимацией». Логика цела — [`PopulationPlacement::stance`](crate::logic::placement::PopulationPlacement::stance) остаётся `Crouch`; расходится доставка: строку матрицы клипов рендер знает, потому что ему её однажды сообщили ([`Self::set_stance`] → [`CharacterOutbox::stance_pools`], `sub_449800`), а инстансы строятся из `PreparedLevel::characters` — слепка ЗАГРУЗКИ со стоячей строкой.
    /// {ДАН} Почему били КАЖДЫЙ ход на `china_town`: `Scripts/acts/_bus_turn.act` вешает на `on_start_turn` счётчик `bus_turn_counter`, на значениях `1..4` идут `disappear(city_bus_*) & spawnz(city_bus_*)` — пересборка уровня на каждом из первых четырёх ходов цикла (сброс на `> 6`). Тело, чью строку слепок и так держит, из списка выпадает: пересобранный инстанс её уже играет, а лишний пуш пере-выбрал бы клип (`Instance::set_stance_pools` тянет новый номер из своего генератора) и завёл бы полусекундное смешение на ровном месте.
    pub(in crate::level::scene) fn all_body_stance_pools(&self) -> Vec<(usize, StancePools)> {
        self.body_numbers()
            .filter_map(|index| {
                let drawn = self.drawn_body(index)?;
                let pools = self.body_pools(index)?;
                let placement = self.try_body(index)?;
                // Блоков три, а не два: боевая стойка играет свой.
                let wanted = pools.for_stance(placement.stance);
                let snapshot = self.world.prepared.characters.get(drawn)?;
                if std::sync::Arc::ptr_eq(&snapshot.clip_pool, &wanted.stay) {
                    return None;
                }
                Some((drawn, wanted.clone()))
            })
            // Труп без записи берёт свою строку из дома — [`Self::orphaned_corpses`].
            .chain(self.orphaned_corpses().filter_map(|display| {
                let drawn = display.drawn?;
                let wanted = display.stance_pools.as_ref()?;
                let snapshot = self.world.prepared.characters.get(drawn)?;
                if std::sync::Arc::ptr_eq(&snapshot.clip_pool, &wanted.stay) {
                    return None;
                }
                Some((drawn, wanted.clone()))
            }))
            .collect()
    }

    /// Что у каждого тела в руке прямо сейчас — третья половина той же пересборки ([`Self::all_body_transforms`], [`Self::all_body_stance_pools`]). Предмет в руке — такой же разовый пуш ([`Self::take_held_kind_changes`], `sub_548020`) и теряется так же: инстанс собирается со слепочным `held_kind`, а [`PopulationPlacement::drawn_prop_kind`](crate::logic::placement::PopulationPlacement::drawn_prop_kind) помнит «рендеру уже сказали», поэтому после пересборки разница не находится НИКОГДА, и в руке навсегда остаётся предмет времён загрузки. Выпадает тело, у которого слепок и так держит нужный вид.
    pub(in crate::level::scene) fn all_body_held_kinds(&self) -> Vec<(usize, Option<usize>)> {
        self.body_numbers()
            .filter_map(|index| {
                let drawn = self.drawn_body(index)?;
                let wanted = self.active_prop_kind(index);
                if self.world.prepared.characters.get(drawn)?.held_kind == wanted {
                    return None;
                }
                Some((drawn, wanted))
            })
            // У трупа в руке ТО, ЧТО БЫЛО ПРИ ЖИЗНИ: вид предмета захвачен ДО опустошения склада ([`Self::retire_dead_body`]) и едет из дома ([`CorpseDisplay::held_kind`]). Читать склад живьём нельзя — к смерти он уже пуст (`{ДИЗ 0x5822C6..0x58238B}`: оба обхода склада стоят до развилки по биту `0x200000`), а модель в руке у оригинала — часть узла показа, и `sub_548020` смерть её не трогает: в `sub_582180..0x5823CE` вызова нет. Сторожит `a_corpse_that_died_holding_an_item_pushes_it_to_the_rebuild`.
            .chain(self.orphaned_corpses().filter_map(|display| {
                let drawn = display.drawn?;
                let wanted = display.held_kind;
                // «Выпадает, у кого слепок и так держит нужный вид» — как у живых тел выше: лишний пуш буферам предмета ни к чему.
                if self.world.prepared.characters.get(drawn)?.held_kind == wanted {
                    return None;
                }
                Some((drawn, wanted))
            }))
            .collect()
    }

    /// Единственный писатель [`Body::playing`] — «сущности заказали движение». ≙ `sub_448B40` в части, которая трогает поле: `{ДИЗ 0x448BA3..0x448BAD}` ранний выход (`test [edi+0x158], 0x1C052; je выход`: заказ ТОГО ЖЕ движения — не-действие, если бит не в маске повторного пуска) и `{ДИЗ 0x448C8F}` сама запись. Гейт раннего выхода перенесён в логику ([`crate::logic::idle::should_restart`]); он спрашивается здесь, чтобы запись не сдвигала отсчёт клипа каждый кадр, пока ходок пушит `Walk`.
    /// Тот же заход пишет и ВАРИАНТ клипа: пройдя гейт, `sub_448B40` зовёт `sub_44A000` (слот 29), и та пишет `+0x160` = `аргумент % счёт` по ячейке `[стойка][действие][класс]` (`[ДИЗ 0x44A107: mov edi, [ebx + eax*4 + 0x2b8]]`, `{ДИЗ 0x44A1FA}`; аргумент подаёт `rand()` вызывающего). Здесь то же тем же жребием, каким выбран клип смерти: `сцена::rng.next_below(счёт)` по [`StancePools::cell`] ТЕКУЩЕЙ стойки. Пустая ячейка — `None`: `sub_44A000` на ней выходит, не играя ничего, вариант выбирает сам инстанс.
    /// ⚠️ Гейт — ДО жребия: заказ того же действия — не-действие и жребий НЕ крутит (генератор не сдвигается), в согласии с ранним выходом `sub_448B40`. Тело, чьей записи уже нет (умерло этим кадром), выпадает: слот пуст ⇒ тела нет ([`Body`]).
    /// Возвращает вариант, который запись несёт ПОСЛЕ заказа (`None` — «выбери сам»): тот же номер уезжает в пуш кадра ([`Self::take_character_pushes`]) и в пересборку ([`Self::all_body_actions`]) — рендер получает ОДИН вариант из одного источника.
    pub(in crate::level::scene) fn note_action_played(
        &mut self,
        index: usize,
        action: Action,
    ) -> Option<usize> {
        let clock = self.world.clock_seconds;
        // Счёт ячейки жребия снимается ДО mutable-займа записи: у `body_pools` и `try_body` общий `&self`, а ниже занята запись реестра. Из всей ячейки жребию нужен только счёт.
        let cell_count = match self.try_body(index) {
            Some(placement) => {
                let stance = placement.stance;
                // Машина: ячейка из слепка загрузки ([`Self::machine_cell`]); откат пустой ячейки на `Stay` — тот же срез, из которого играет экземпляр.
                self.body_pools(index).map_or_else(
                    || self.machine_cell(index, action).len(),
                    |pools| pools.for_stance(stance).cell(action).len(),
                )
            }
            None => 0,
        };
        let body = self.world.entities.payload_mut(index)?;
        let current = body.playing.map_or(SNAPSHOT_ACTION, PlayingAction::action);
        if !crate::logic::idle::should_restart(current, action) {
            if let Some(playing) = body.playing.as_mut() {
                if playing.hidden_brawl && !self.inflight.brawl_presentation_hidden {
                    playing.hidden_brawl = false;
                    playing.since_clock = clock;
                }
            }
            return body.playing.and_then(PlayingAction::clip);
        }
        let clip = if cell_count == 0 {
            None
        } else {
            let count = u32::try_from(cell_count).unwrap_or(u32::MAX);
            Some(self.world.rng.next_below(count) as usize)
        };
        body.playing = Some(PlayingAction {
            action,
            since_clock: clock,
            clip,
            hidden_brawl: self.inflight.brawl_presentation_hidden,
        });
        // Хвост `sub_448B40` здесь же, после записи состояния: драйвер играет реплику ПО БИТУ — бит `4` («ранен») → строка `hurt` (ключ `5`, позиционная). Только `Action::Hurt`: `Fall` — бит `0x40`, ветки с ключом не имеет. Гейта повтора не нужно: досюда доходит ТОЛЬКО настоящая смена состояния.
        // {ПСК sub_448B40}: все вызовы `sub_444510` под `+585 != 0` (нарисовано) — невидимое тело не отзывается голосом.
        if action == Action::Hurt && !self.fog_hides_body(index) {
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

    /// Что каждое тело играет прямо сейчас — ЧЕТВЁРТЫЙ сборщик пересборки (рядом с [`Self::all_body_transforms`], [`Self::all_body_stance_pools`], [`Self::all_body_held_kinds`]). Перепись разовых пушей и доказательство, что движение — поле сущности, а не состояние инстанса, — в доке [`PlayingAction`]; здесь правило отбора: тело без записи движения выпадает, свежий инстанс и так стоит на [`SNAPSHOT_ACTION`].
    /// Труп берётся из дома, как у трёх соседей ([`Self::orphaned_corpses`]), и движение у него своё: `{ДИЗ 0x5823B0..0x5823B9}` стратегия гибели играет строку `Death`, а не ту, в которой тело застали; иначе труп, убитый на ходу, после пересборки снова перебирал бы ногами ([`Self::lay_corpse`]).
    /// ⚠️ Клипов строки `Death` у порта ровно те, что в death-ячейках видов (восьмая строка [`StancePools`]); труп доезжает до рендера С ВЫБРАННЫМ КЛИПОМ (`death_clip` из дома) — четвёртое число кортежа. ЖИВЫЕ тела тоже везут свой вариант ([`PlayingAction::clip`], выбранный жребием записи при заказе), поэтому пересборка не перетряхивает заказанные варианты. Остаток (самопереходы доигравших клипов, `Stay → Lazy → Stay`) — долг.
    pub(in crate::level::scene) fn all_body_actions(
        &self,
    ) -> Vec<(usize, Action, f32, Option<usize>)> {
        self.body_numbers()
            .filter_map(|index| {
                let drawn = self.drawn_body(index)?;
                let playing = self.world.entities.payload(index)?.playing?;
                if playing.hidden_brawl {
                    return None;
                }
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

    /// Тела, повернувшиеся с прошлого кадра ([`Self::set_body_facing`]), как GPU-пуши трансформов. Контракт «выдаётся раз за кадр» как у [`Self::take_held_kind_changes`]: неподвижный уровень не пушит ничего. Позиция едет с курсом, потому что `GpuLevel::set_character_transform_override` берёт оба: развернувшееся на месте тело шлёт ту позицию, что уже имело.
    pub(in crate::level::scene) fn take_facing_changes(&mut self) -> Vec<(usize, [f32; 3], f32)> {
        std::mem::take(&mut self.outbox.facing)
            .into_iter()
            .filter_map(|index| {
                let placement = self.try_body(index)?;
                Some((index, placement.position, placement.facing_degrees))
            })
            .collect()
    }

    /// Тройки `(номер сущности, мировая позиция, курс в градусах)` КАЖДОГО идущего тела (`MovementState::active`: пер-тельные ходьбы, как муверы оригинала на сущностях) — для вызывающего (живой рендер-цикл или капчура/тест без окна), который передаёт их в [`crate::level::gpu::GpuLevel::set_character_transform_override`]. Пусто, если никто не идёт.
    #[must_use]
    pub fn active_movement_transforms(&self) -> Vec<(usize, [f32; 3], f32)> {
        self.movement
            .active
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

    /// Единственный ходок: ПЕРВАЯ запись [`Self::active_movement_transforms`] — самая ранняя по старту ходьба. Для ответов «кто-то идёт и где» одним значением (`None` — никто не идёт); рендер и конусы пользуются множественной версией.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn active_movement_transform(&self) -> Option<(usize, [f32; 3], f32)> {
        self.movement.active.first().map(|active| {
            (
                active.index,
                active.body.position().to_array(),
                active.body.facing().to_degrees(),
            )
        })
    }

    /// Пары `(номер сущности, действие)` КАЖДОГО идущего тела — для вызывающего, который передаёт их в [`crate::level::gpu::GpuLevel::set_character_action_override`] в тот же кадр, что и [`Self::active_movement_transforms`] (таблица `crate::logic::movement::action_for` по живому [`crate::logic::movement::MovingBody::progress`] каждого ходока). `gait` — собственная ЖИВАЯ [`PopulationPlacement::gait`](crate::logic::placement::PopulationPlacement::gait) ходока, поэтому тело на [`movepoints::Gait::Run`] играет строку матрицы `Run`, а не `Walk` (оригинал выбирает строку маской, `8` против `0x100`, разведка `0x5476B0`). Если размещения ходока вдруг нет (на практике невозможно: у слота, выданного обходом, тело есть по построению), берётся [`movepoints::Gait::Walk`], а не выбрасывается действие: идущему телу всегда нужно хоть какое-то. Пусто, если никто не идёт.
    #[must_use]
    pub fn active_movement_actions(&self) -> Vec<(usize, Action)> {
        self.movement
            .active
            .iter()
            .map(|active| {
                let gait = self
                    .try_body(active.index)
                    .map_or(movepoints::Gait::Walk, |placement| placement.gait);
                // YOLO «группа отряда»: ждущий товарища ходок стоит, а не шагает на месте.
                let action = if active.group_wait.waiting {
                    Action::Stay
                } else {
                    movement::action_for(active.body.progress(), gait)
                };
                (active.index, action)
            })
            .collect()
    }

    /// Единственный ходок: ПЕРВАЯ запись [`Self::active_movement_actions`].
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn active_movement_action(&self) -> Option<(usize, Action)> {
        self.active_movement_actions().into_iter().next()
    }

    /// Поглощает `CharacterOutbox::stopped`: `Some((index, Action::Stay))` ровно ОДИН раз на тело, остановившееся в кадр после настоящего конца ходьбы, иначе `None`. Вызывающий (живой рендер-цикл или капчура/тест) пушит это в [`crate::level::gpu::GpuLevel::set_character_action_override`], когда `Some`: тело, только что дошедшее, перестаёт проигрывать пул `Action::Walk` (зачем нужен явный пуш — в доке `CharacterOutbox::stopped`; позиция у [`Self::active_movement_transform`] остаётся на месте и сама). Очередь FIFO: несколько остановок одного кадра выдаются по одной на вызов.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn take_stopped_movement_action(&mut self) -> Option<(usize, Action)> {
        if self.outbox.stopped.is_empty() {
            None
        } else {
            Some((self.outbox.stopped.remove(0), Action::Stay))
        }
    }

    /// ЕДИНСТВЕННЫЙ сборщик всего, что кадр отдаёт телам в рендер, и единственное место перевода
    /// индексов тел в индексы РИСУЕМЫХ ([`Self::drawn_body`]). Раньше шесть пушей стояли врассыпную
    /// в [`GpuScene::render`] без перевода: без пропущенных тел это работает по совпадению
    /// (`h_house`: 31/31), на `china_town` (71 против 68: три торговца не рисуются) пришедший боец
    /// лежит в `placements[70]` и `characters[67]` — пуш шёл по несуществующему индексу, игрок
    /// ходил, очки списывались, а фигурка стояла. Берётся (`render` ниже держит `&mut self.world.gpu`):
    /// `transforms` — сперва ПОВЕРНУВШИЕСЯ тела ([`Self::set_body_facing`]), затем живая поза
    /// ходока ([`Self::active_movement_transform`]) — порядок значим: ходок, ещё и
    /// поворачивающийся, кончает на живом значении; `actions` — клип ходока
    /// ([`Self::active_movement_action`]), `Action::Stay` дошедшему
    /// ([`Self::take_stopped_movement_action`]), выстрел ([`Self::take_shot_action`], `sub_5BC260`,
    /// коды `12`/`13`), ранение жертвы ([`CharacterOutbox::hit`], `sub_584D60`, коды `4`/`7`) —
    /// стреляющий последним намеренно (в кадр побеждает залежавшуюся заявку на ходьбу);
    /// `stance_pools` — [`Self::set_stance`] (`sub_449800`); `held_kinds` —
    /// [`Self::take_held_kind_changes`] (`sub_548020`). Нерисуемое тело (торговец, несобравшийся
    /// скин) выпадает из каждого списка: слепой пуш в чужой слот — суть дефекта.
    pub(in crate::level::scene) fn take_character_pushes(&mut self) -> CharacterPushes {
        let facing = self.take_facing_changes();
        // Ходоков несколько: трансформы и клипы ВСЕХ живых ходьб, стоп-кадры всех остановившихся этим кадром.
        let walkers = self.active_movement_transforms();
        let walking = self.active_movement_actions();
        let stopped: Vec<(usize, Action)> = self
            .outbox
            .stopped
            .drain(..)
            .map(|index| (index, Action::Stay))
            .collect();
        // Выстрел и бросок приходят УЖЕ С выбранным вариантом: жребий (`note_action_played`) крутанулся в момент заказа, там же, где дедлайн активности. Второй жребий здесь перекатывал бы вариант (ячейки `Shoot`/`ShootRecoil` ретриггерятся) и разводил бы таймер с картинкой.
        let shot = self.take_shot_action();
        // Замах/бросок (`ThrowActivity`) в той же цепочке, что выстрел: побеждает последний заказ, как у пары ходьба/выстрел выше.
        let thrown = self.take_throw_action();
        // Запись узнаёт о движении ЗДЕСЬ, где делается разовый пуш. Порядок как в списке `actions` ниже (ходок, дошедший, стреляющий, бросающий): побеждает последний, и в записи должен победить тот же, что в рендере. Заказ несёт и выбранный вариант клипа (`note_action_played` крутит жребий `sub_44A000` на стороне записи): тот же номер едет в пуш и в пересборку.
        let mut actions = Vec::new();
        for (index, action) in walking.iter().chain(&stopped) {
            let clip = self.note_action_played(*index, *action);
            actions.push((*index, *action, clip));
        }
        actions.extend(shot);
        actions.extend(thrown);
        // Ранения — САМЫЙ ПОЗДНИЙ заказ: прилетевшая пуля перебивает и ходьбу, и стреляющего, и бросающего. У оригинала заказ `sub_584D60` последний по времени: он в момент ПРИЛЁТА пули, когда заказы стрелявшего давно раздали.
        actions.extend(self.outbox.hit.take().map(ClipOrder::into_tuple));
        let stances: Vec<(usize, StancePools)> = self.outbox.stance_pools.drain(..).collect();
        let held = self.take_held_kind_changes();
        let body_kinds = self.take_body_kind_changes();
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
            body_kinds: body_kinds
                .into_iter()
                .filter_map(|(index, kind)| Some((self.drawn_body(index)?, kind)))
                .collect(),
            held_kinds: held
                .into_iter()
                .filter_map(|(index, kind)| Some((self.drawn_body(index)?, kind)))
                .collect(),
        }
    }
}

/// Всё, что кадр отдаёт телам в рендер, уже в индексах РИСУЕМЫХ тел; собирает [`GameScene::take_character_pushes`].
#[derive(Default)]
pub(in crate::level::scene) struct CharacterPushes {
    pub(in crate::level::scene) transforms: Vec<(usize, [f32; 3], f32)>,
    /// Заказы действий несут выбранный на логике ВАРИАНТ клипа (`+0x160`): едут рендеру через `set_character_action_clip_override`, тем же швом, что клип смерти.
    pub(in crate::level::scene) actions: Vec<(usize, Action, Option<usize>)>,
    pub(in crate::level::scene) stance_pools: Vec<(usize, StancePools)>,
    pub(in crate::level::scene) held_kinds: Vec<(usize, Option<usize>)>,
    /// Смена облика по броне (`sub_449430`): `(номер рисуемого тела, вид)`.
    pub(in crate::level::scene) body_kinds: Vec<(usize, usize)>,
}
