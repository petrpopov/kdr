//! Тактика: боевой режим и его переключение.

use crate::level::scene::*;

impl GameScene {
    /// `sub_5C38F0` — есть ли на уровне тело, враждебное фракции игрока, то есть включён ли боевой режим ([`Self::combat_mode`], что он гейтит — в его доке).
    /// Терма видимости, дистанции или прямой видимости здесь НЕТ — это измеренный факт, не упрощение: оригинал обходит глобальную таблицу сущностей (`sub_516550` → `unk_70F648`, 256 слотов, опустошается atexit-деструктором `sub_67EF10`) самым широким фильтром (`sub_5205F0(.., 0x700, 0xFF, 0x3B0000)`), вся шаговая функция `sub_513AF0` — три битовых маски над `entity+8`, фильтр по ТИПУ; сужает обход только [`Self::is_hostile_to_player`].
    /// Это и есть исправление «комбат мод включается и выключается посреди врагов»: метод спрашивал `vision::body_visible` для каждой пары игрок-враг и перевычислялся на каждом шаге каждой ходьбы, флаг мерцал при выходе тел из видимости. Мерцание было порта, не оригинала: чтение `sub_5C38F0` как [ВЫВ] дизассемблер опровергает.
    /// Заодно ответ на «`h_house` грузится сразу В БОЮ — верно ли это?»: ДА, 19 её размещений враждебны `player` (`oracle/gold/combat_mode_at_load.tsv`), оригинал входит на уровень тоже в бою.
    /// Когда пересчитывать — теперь дешёвый вопрос: оригинал подписывает `sub_5C3A80` на четыре сигнала (`7`, `9`, `14`, `15`; `9` — «отношения сменились», его шлёт обработчик агрессии `EnemyDetector` `sub_575330`); порт пересчитывает на надмножестве этих моментов, а предикат от всего, что меняется между ними, больше не зависит, поэтому лишние пересчёты ответа не меняют.
    #[must_use]
    pub(in crate::level::scene) fn recompute_combat_mode(&self) -> bool {
        self.body_numbers()
            .any(|number| self.is_hostile_to_player(number))
    }

    /// Включён ли боевой режим ([`Self::combat_mode`]) — для теста/капчуры, которой нужно знать, по какую сторону гейта `sub_5C3800` эта сцена.
    #[must_use]
    pub fn combat_mode(&self) -> bool {
        self.combat_mode
    }

    /// Подменить суммарную опасность видимых врагов, которую сцена подаёт плееру музыки. Пишется из [`Self::load_debug`] флагом `-seedanger N` ([`crate::core::cli::LaunchOptions::seen_danger`]) — аналог того, как `-sandbox` пишет пин боевого режима: живой замер требует свести бойца с врагом ходьбой, а снимку/проверке проводки важен сам канал «сцена → плеер». `None` возвращает живой замер ([`Self::observe_squad_sight`]). Взводит пересчёт опасности ([`Self::music`]): пин для мира неотличим от смены картины видимости, а changer замечает её только по оповещению (`sub_510340`).
    pub(in crate::level::scene) fn pin_seen_danger(&mut self, danger: Option<i32>) {
        self.squad_seen_danger_override = danger;
        self.music.notice_danger_change();
    }

    /// Действующий вход опасности: пин или живой замер этого кадра.
    #[must_use]
    pub(in crate::level::scene) fn effective_seen_danger(&self) -> i32 {
        self.squad_seen_danger_override
            .unwrap_or(self.squad_seen_danger)
    }

    /// `sub_5C3AC0` — ТИХАЯ пересинхронизация, второй писатель флага у оригинала (закрывает К2 из `docs/audit/recon-combat-mode-k1-k3.md` §3): записывает свежий флаг и больше ничего — ни раздачи MP, ни события. Единственный вызывающий — `sub_5C2970`, RESET игровой логики, из `sub_5C2A50` (вход на уровень): «тихо сбросить логику, построить уровень, затем громкая версия (`sub_5C3D60(1)`)». Догадка, что он глотает лишние раздачи MP при мерцании, не подтвердилась.
    /// Третий оператор, `[esi+0x12] = 0`, намеренно НЕ воспроизведён: байт — «акт скрипта принудительно включил движок ходов», его пишут только акты `PoL` ([ДИЗ] `0x630BCB`, `0x63331C`), читает только тик логики (`sub_46B900`); интерпретатора актов у порта нет, поле, которое никто не поднимет, не нужно.
    pub fn resync_combat_mode_silently(&mut self) {
        self.combat_mode = self
            .combat_mode_override
            .unwrap_or_else(|| self.recompute_combat_mode());
    }

    /// Пересчитывает [`Self::combat_mode`]: из [`Self::combat_mode_override`], если тест/капчура закрепили, иначе по населению ([`Self::recompute_combat_mode`]). Зовётся в начале каждого хода и в конце каждой ходьбы этой сцены.
    /// Изменившийся флаг сбрасывает кэш оверлея дальности: у порта вне боя дальность безгранична ([`Self::overlay_anchor_budget_hexes`]), и ширина подсветки зависит от флага даже при неподвижном якоре (события, на которых пересобирает ОРИГИНАЛ, — в разделе «when `front` is rebuilt» [`Self::grid_overlay_layers`]; эта добавка — решение порта).
    /// Изменившийся флаг ещё и пополняет очки хода каждого тела: `sub_5C3A80` не просто пишет байт — при входе в бой зовёт `sub_5C39D0`, при выходе `sub_5C3AE0`, и ОБА обходят каждую сущность и присваивают полный запас хода (`sub_51FCC0(stats, sub_5165F0(person))`). [`Self::restore_mp_on_combat_flip`] — эта половина; без неё «очки действий не списывались, а потом мгновенно кончились» (замер — в её доке).
    pub(in crate::level::scene) fn refresh_combat_mode(&mut self) {
        let before = self.combat_mode;
        self.combat_mode = self
            .combat_mode_override
            .unwrap_or_else(|| self.recompute_combat_mode());
        if self.combat_mode != before {
            // `sub_5C3A80`: пополнение идёт вместе с флагом, в том же обработчике, на обоих рёбрах.
            self.restore_mp_on_combat_flip();
            self.anchored_overlay = None;
            self.grid_overlay_dirty = true;
            // ≙ события 0x17/0x18 смены боевого режима (`sub_5102B0` слушает 0x17 и взводит пересчёт опасности; 0x18 оригиналом не обрабатывается — намеренная симметрия, см. `crate::logic::music`): пересчитать опасность на следующем опросе плеера.
            self.music.notice_danger_change();
        }
    }

    /// `sub_5C39D0` (и MP-половина `sub_5C3AE0`): на КАЖДУЮ смену флага боя каждое тело уровня получает очки хода обратно до полного запаса ([`crate::logic::movepoints::CharacterMovement::turn_start_mp`], `sub_5165F0`) через `sub_51FCC0`; само присваивание — [`turn::mp_restore`].
    /// Разбор `sub_5C39D0`: `sub_5C3A80` (наблюдатель видимости) сравнивает свежий `sub_5C38F0()` с сохранённым байтом `+16` и при изменении зовёт `sub_5C39D0` (бой ВКЛючился) либо `sub_5C3AE0` (ВЫКлючился). Обе ветки обходят все тела (`sub_5205F0(entities, 0x700, 0xFF, 0x3B0000)`) и делают с очками хода одно:
    ///
    /// ```text
    /// sub_51FCC0(stats, sub_5165F0(person))     // stats[+12] = max(0, полный запас на ход)
    /// ```
    ///
    /// — ПРИСВАИВАНИЕ полного запаса, то же, что [`Self::begin_side_turn`] делает на старте хода, но без сужения по стороне: пополняются ВСЕ тела сразу. `sub_5C3AE0` вдобавок восстанавливает здоровье/выносливость и чистит слоты — это не очки хода и сюда не входит.
    /// Почему существенно: вне боя `sub_518DF0` не списывает ничего ([`movepoints::spend_mp`]), а ход игрока не меняется (`sub_557150` отдаёт ход обратно), так что пополнение начала хода вне боя не срабатывает НИ РАЗУ. Единственное, что возвращает бойцу очки после боя, — этот вызов.
    /// Стоп на мёртвом теле — досрочный `return` из ВСЕЙ функции: оба обхода прерываются ЦЕЛИКОМ на первом ЧЕЛОВЕКЕ с нулевым HP — вход `[ДИЗ 0x5C3A3B call 0x516340; 0x5C3A40 test eax,eax; 0x5C3A42 je 0x5C3A6B]`, выход `[ДИЗ 0x5C3B73; 0x5C3B78 test; 0x5C3B7A je 0x5C3D4E]`; в обоих прыжок на эпилог (`pop esi/pop edi/ret`), а не на следующую итерацию — шаг итератора (`0x5C3A61` / `jmp 0x5C3B30`) и всё после него не выполняются. Порядок несущий: проверка HP стоит ДО заливки MP текущего тела (`0x5C3A5C` / `0x5C3B98`), то есть труп своих очков не получает, а все последующие тела (по возрастанию слота) не обрабатываются.
    /// Измерено на `h_house`, одно тело игрока (`sys_name="player"`, размещение `#14`), `59` MP, `4` MP/гекс шагом и `3` бегом:
    /// * уровень грузится с боем ВКЛ (тело видит одного из 21 врага карты), первый забег стоит `59 -> 56 -> ... -> 2` на 19 гексах 76-гексового маршрута и обрывается без бюджета;
    /// * ходьба кончилась, [`Self::refresh_combat_mode`] отработал, враг не виден, флаг ВЫКЛ; с этого момента [`movepoints::spend_mp`] не списывает ничего (гейт `sub_518DF0`), оверлей безграничен — половина «пробежал всю карту пешком, очки не двигались», она ВЕРНА оригиналу;
    /// * вне боя ход тоже не переходит (`sub_557150` отдаёт игроку его ход), [`Self::begin_side_turn`] не срабатывает и ничто не пополняет баланс: остаётся `2`;
    /// * враг снова в поле зрения, флаг ВКЛ, тело держит `2` MP против гекса в `3` MP: [`movepoints::hex_budget`] отвечает `0`, `MovingBody::start` отказывает в маршруте, телу нельзя сделать ни шага — половина «и потом мгновенно кончились».
    /// Один недостающий вызов — обе половины: с ним тело выходит из боя на полных `59` и входит в следующий бой на полных `59`.
    /// Оригинал на трупе ОБРЫВАЕТ весь обход, а не пропускает тело; у порта «пропуск» возникал из фильтра `!placement.is_gone()` ([`PopulationPlacement::is_gone`] = «здоровье ноль»). Исчезнувшие (`disappear`) в обходе не приходят: глагол стирает запись реестра (`[ПСК 0x51F590]`). Фильтр снят; ветка техники/торговца — «не человек», не «мёртв», досрочного возврата в ней нет ([`Self::is_not_a_person_of_the_flip`]).
    pub(in crate::level::scene) fn restore_mp_on_combat_flip(&mut self) {
        let walk = if self.combat_mode {
            self.combat_enter_handout()
        } else {
            self.combat_exit_recalc()
        };
        eprintln!(
            "kdr level {}: COMBAT MODE {} -- {} ({} bodies on the level)",
            self.level_name,
            if self.combat_mode { "ON" } else { "OFF" },
            match walk {
                CombatFlipWalk::Completed => {
                    "the flip walk ran to the end"
                }
                CombatFlipWalk::AbortedAtCorpse => {
                    "the flip walk ABORTED at a zero-HP body -- the rest of the roster is untouched, as sub_5C39D0/sub_5C3AE0 do"
                }
            },
            self.bodies().count(),
        );
    }

    /// `sub_5C39D0`, вход в бой: раздать очки хода и ОБОРВАТЬСЯ на трупе. Разбор узла и адреса — в доке [`Self::restore_mp_on_combat_flip`] и [`CombatFlipWalk`].
    ///
    /// ```text
    /// 0x5C3A22  call [eax+0x14]   ; слот +20 -- «это человек?»
    /// 0x5C3A27  je 0x5C3A61       ; не человек -- шаг итератора (continue), БЕЗ заливки
    /// 0x5C3A3B  call 0x516340     ; живое HP пула
    /// 0x5C3A42  je 0x5C3A6B       ; ноль -- ЭПИЛОГ ВСЕЙ ФУНКЦИИ (pop esi/edi; ret)
    /// 0x5C3A5C  call 0x51FCC0     ; только здесь -- заливка MP текущего тела
    /// ```
    ///
    /// Присваивание — [`turn::mp_restore`] (`sub_51FCC0`: СТОРА, `max(0, …)`), отбор — маска [`Self::bodies`]; тело без снимка движения (`None`) баланса не получает и не заводит.
    pub(in crate::level::scene) fn combat_enter_handout(&mut self) -> CombatFlipWalk {
        let numbers: Vec<usize> = self.bodies().map(|(number, _)| number).collect();
        for number in numbers {
            let Some(placement) = self.try_body(number) else {
                continue;
            };
            // Слот +20 у техники и торговца отвечает NULL: «не человек» — шаг итератора, ни проверки HP, ни человеческой заливки (`0x5C3A27`).
            if Self::is_not_a_person_of_the_flip(placement) {
                continue;
            }
            let Some(health) = placement.health else {
                // Человек с нечитаемым пулом у оригинала невыразим (у всякой записи-человека есть цепочка `sub_516680`); у порта это тело с неразрешённым `sys_name`. Прочесть HP нечем, обрываться не на чем — пропуск.
                continue;
            };
            // `[ДИЗ 0x5C3A42]` — ДО заливки MP (0x5C3A5C): труп очков не получает, все последующие тела не обрабатываются.
            if health.current == 0 {
                return CombatFlipWalk::AbortedAtCorpse;
            }
            if let Some(snapshot) = placement.movement.as_ref().map(|m| m.turn_start_mp) {
                if placement.current_mp.is_some() {
                    let restored = turn::mp_restore([(number, Some(snapshot))]);
                    if let Some(&(_, mp)) = restored.first() {
                        let placement = self.try_body_mut(number).expect("номер из того же обхода");
                        // `None` остаётся `None` — см. [`Self::restore_mp_on_combat_flip`].
                        placement.current_mp = Some(mp);
                    }
                }
            }
        }
        CombatFlipWalk::Completed
    }

    /// `sub_5C3AE0`, выход из боя: очки хода + вторая половина узла — лечение HP до полного и сброс пяти слотов ранений. Адреса — в доке [`Self::restore_mp_on_combat_flip`] и [`CombatFlipWalk`]; ОТСТУПЛЕНИЕ: что не перенесено, помечено в блоке ниже (запись о `sub_5C3AE0`).
    /// Порядок на тело оригинальный, снят дизассемблером:
    ///
    /// ```text
    /// 0x5C3B53  call [eax+0x14]   ; «это человек?»; NULL -> ветка машины (0x5C3D08)
    /// 0x5C3B73  call 0x516340     ; живое HP
    /// 0x5C3B7A  je 0x5C3D4E       ; ноль -- эпилог, МИМО хвоста 0x5C3D42 (sub_52BBF0)
    /// 0x5C3B98  call 0x51FCC0     ; MP := полный запас
    /// 0x5C3BE9  call 0x514480     ; пул+9 к базе        -- НЕ перенесено: живого пула статов нет
    /// 0x5C3C22  call 0x5140D0     ; пул+10 к базе       -- НЕ перенесено: там же
    /// 0x5C3C51  call 0x514140     ; ловкость (пул+13) к базе -- НЕ перенесено: там же
    /// 0x5C3C58  call 0x514BC0     ; обнуление блока накопителей пула -- НЕ перенесено: там же
    /// 0x5C3C60  loop i=0..4: call 0x51FAA0(this=C, i, 0)   ; ПЯТЬ слотов ранений := 0
    /// 0x5C3CAA  call 0x5142C0(пул, max-текущее)            ; лечение ДО ПОЛНОГО
    /// 0x5C3CC5  je 0x5C3CDA       ; HP не изменилось -- оповещения пропускаются
    /// 0x5C3CC9  call 0x529C10     ; «aiu_got_health» -- НЕ перенесено: шины подписчиков нет
    /// 0x5C3CD2  call 0x5C3770     ; синхронизация статов -- НЕ перенесено: там же
    /// 0x5C3CE5  call 0x51FD80(C, 0)  ; курсор быстрого доступа := 0 -- НЕ перенесено
    /// 0x5C3CF3  call 0x547770     ; сброс боевого состояния оружия -- НЕ перенесено
    /// ```
    ///
    /// «Лечение до полного» — это HP, а не выносливость: `sub_516340` на пуле — живое HP (единственный писатель — `sub_5142C0`, заметка корпуса `0x5142C0`); цель лечения `sub_516500(параметры)` = `*(параметры+0)` — та же величина, которой `sub_5697A0` делит HP в полоске здоровья (`hp / sub_516500 < 0.5`), а `sub_526B50` сравнивает «здоров полностью»: «максимум здоровья». У порта это пара [`crate::logic::health::Health::current`]/`.max`, лечение — тот же кламп [`crate::logic::health::Health::apply_delta`], что у аптечки (`max − current > 0` вне полного здоровья; при полном `0`, no-op).
    /// Пять слотов: `sub_51FAA0(C, i, 0)` для `i = 0..5` — `pool+23..+27`, пять слотов ранений; у порта они есть — [`PopulationPlacement::stat_penalties`] (`sub_526B50`'s `pool+23..+27`). Сброс идёт ДО лечения, как у оригинала; лечение — мимо [`crate::logic::treatment::StatPenalties::after_health_change`] (прямой [`crate::logic::health::Health::apply_delta`]), чтобы водитель шрамов не сработал второй раз поверх явного сброса.
    pub(in crate::level::scene) fn combat_exit_recalc(&mut self) -> CombatFlipWalk {
        let numbers: Vec<usize> = self.bodies().map(|(number, _)| number).collect();
        for number in numbers {
            let Some(placement) = self.try_body(number) else {
                continue;
            };
            // Слот +20 отвечает NULL → ветка техники `[ДИЗ 0x5C3D08]`: у машины свой пул очков (`sub_51FD00`, портом не моделируется), проверки HP на этой ветке НЕТ. Торговец «не человек» в обеих ветках.
            if Self::is_not_a_person_of_the_flip(placement) {
                continue;
            }
            let Some(mut health) = placement.health else {
                continue; // см. ту же ветку в [`Self::combat_enter_handout`]
            };
            // `[ДИЗ 0x5C3B7A]` — эпилог МИМО хвоста: обрыв всего обхода.
            if health.current == 0 {
                return CombatFlipWalk::AbortedAtCorpse;
            }
            // 1. `[ДИЗ 0x5C3B98]` — MP := полный запас; та же форма, что на входе в бой.
            if let Some(snapshot) = placement.movement.as_ref().map(|m| m.turn_start_mp) {
                if placement.current_mp.is_some() {
                    let restored = turn::mp_restore([(number, Some(snapshot))]);
                    if let Some(&(_, mp)) = restored.first() {
                        let placement = self.try_body_mut(number).expect("номер из того же обхода");
                        placement.current_mp = Some(mp);
                    }
                }
            }
            // 2. `[ДИЗ 0x5C3C60..0x5C3C6E]` — пять слотов ранений := 0.
            let placement = self.try_body_mut(number).expect("номер из того же обхода");
            placement.stat_penalties = crate::logic::treatment::StatPenalties::default();
            // 3. `[ДИЗ 0x5C3CAA]` — лечение ДО ПОЛНОГО: `sub_5142C0(пул, max − текущее)`.
            let before = health.current;
            health.apply_delta(health.max - health.current);
            let healed = health.current != before;
            let placement = self.try_body_mut(number).expect("номер из того же обхода");
            placement.health = Some(health);
            // 4. `[ДИЗ 0x5C3CC5]` — при изменившемся HP идут оповещения; подписчиков у порта нет, поэтому пусто (перечислено выше как не перенесённое).
            let _ = healed;
        }
        CombatFlipWalk::Completed
    }

    /// «Это человек?» для обоих обходов смены боевого режима — слот +20 записи (`[ДИЗ 0x5C3A22]` / `[ДИЗ 0x5C3B53]`, `call [eax+0x14]`): техника и торговец отвечают NULL. У порта отвечает секция: [`Section::Vehicles`] — машина (у оригинала своя ветка выхода с собственным пулом очков, портом не моделируется), [`Section::Traders`] — прилавок (не `GraphHuman`/`GraphTech` вовсе, см. [`PopulationPlacement::health`]).
    pub(in crate::level::scene) fn is_not_a_person_of_the_flip(
        placement: &PopulationPlacement,
    ) -> bool {
        placement.is_vehicle || placement.section == Section::Traders
    }

    /// Три стороны, которые регистрирует каждый шипнутый уровень, в порядке `sub_557150` ([`turn::REGISTERED_SIDES`]): сторона игрока получает `turn_ring::HumanPlayer` (держит ход, пока `Enter` не спросит), две другие — заглушки `turn_ring::ComputerPlayer`.
    pub(in crate::level::scene) fn seat_registered_sides() -> TurnRing {
        let mut ring = TurnRing::new();
        for (slot, side) in turn::REGISTERED_SIDES.into_iter().enumerate() {
            let code = i32::try_from(side.code()).unwrap_or(0);
            if side == turn::Side::Player {
                ring.seat(slot, Box::new(turn_ring::HumanPlayer::new(code)));
            } else {
                ring.seat(slot, Box::new(turn_ring::ComputerPlayer::new(code)));
            }
        }
        ring
    }
}

/// Как кончился обход на смене боевого режима ([`GameScene::restore_mp_on_combat_flip`]). Штатное исчерпание итератора и досрочный возврат по трупу уходят в РАЗНЫЕ точки эпилога только на ВЫХОДЕ из боя (`sub_5C3AE0`): исчерпание — на хвост (`[ДИЗ 0x5C3B49: je 0x5C3D42]` → `sub_52BBF0()->слот 1`), труп — мимо него (`[ДИЗ 0x5C3B7A: je 0x5C3D4E]` → сразу `pop edi/esi/ebx; ret`). У ВХОДА (`sub_5C39D0`) хвоста нет, обе ветки уходят в ОДИН эпилог (`[ДИЗ 0x5C3A1C: je 0x5C3A6B]` и `[ДИЗ 0x5C3A42: je 0x5C3A6B]`), и `return` от `break` не отличается наблюдаемо. Несущее различие ВЫХОДА перенесено СТРУКТУРОЙ в общее перечисление (вход сообщает его тоже — ради одной формы на оба узла).
/// ОТСТУПЛЕНИЕ: хвост (`sub_52BBF0` = ленивый синглтон `AIUtilsDetail::RiskAreaImp`, слот 1 = `sub_52F740`, рассылка «сброситься» зарегистрированным risk-site'ам и очистка вектора) не воспроизводится: risk-area подсистемы и подписчиков у порта нет (запись о `sub_5C3AE0` в отступлениях).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::level::scene) enum CombatFlipWalk {
    /// Обошёл все записи до конца — хвост функции выполняется.
    Completed,
    /// Уперся в тело с нулевым HP — досрочный возврат МИМО хвоста; всё после тела (включая его собственную заливку MP: проверка раньше, `[ДИЗ 0x5C3A42]` перед `[ДИЗ 0x5C3A5C]`) не выполняется.
    AbortedAtCorpse,
}
