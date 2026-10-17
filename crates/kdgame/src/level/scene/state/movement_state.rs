use crate::level::scene::*;

/// Движение: идущие перемещения, реакция ходьбы, прерывания по виду и точкам, билеты скриптовых перемещений.
pub(in crate::level::scene) struct MovementState {
    /// ПЕР-ТЕЛЬНЫЕ активности движения: у каждого тела СВОЯ, как у оригинала {ДИЗ}: мувер живёт НА
    /// СУЩНОСТИ: `RealEntity::slot8` (`sub_449ED0`): `if (this[+596] == 0) { delete this[+44];
    /// this[+44] = new mover(sub_44E1C0) }`, тикает `Person::update` (`sub_44AF50`, `sub_4507D0` →
    /// `sub_4501A0`). Скриптовый акт держит цепочку в `+64` (`sub_633810`: `sub_5AD870(entity,
    /// path, 0x80020)`), ИИ-узел — в `this+28` (`sub_598B80`), курсорная сторона — в `this+16`
    /// (`sub_5B8750`). Мультиселект — `PoL::MultiMoveActivity` (`sub_5ADBC0` → `sub_5BD4B0`, тик
    /// `sub_5BD7A0`); {ДАН} `_helen.act:23` — до шести ходьб разом. Инвариант: одна запись на тело;
    /// новый заказ при живой ходьбе — [`GameScene::start_move_along`] (`sub_449ED0`/`sub_448EA0`).
    /// Порядок — порядок стартов, «первый» — самый ранний.
    pub(in crate::level::scene) active: Vec<ActiveMovement>,
    /// Ходоки, чью ходьбу остановило замечание врага (`Self::interrupt_walk_at_hex`), с номером замеченного — та же пара, которую `sub_5C0F20` кладёт в код 5 (`sub_5AEB10(5, &enemy)`). Потребляет шов [`AiWorld::take_walk_interrupt`]: сторона ИИ снимает телу «отходивший» и переснимает ход (`{ДИЗ sub_59CEB0`/`sub_5A00D0`: коды 4/5 → фаза 1}. Запись живёт до потребления — второй раз одно замечание ход не переснимает.
    pub(in crate::level::scene) sighting_interrupts: BTreeMap<usize, usize>,
    /// Тела, чьё движение доиграло на ПУСТОМ балансе очков: код `7` «кончились мувпоинты», `sub_5AD6D0(this+8, 7)`; узел подписан на него тем же механизмом, что на код `5` выше ([`MovementState::sighting_interrupts`]). Потребляет шов [`AiWorld::take_move_points_interrupt`]: сторона ИИ принимает событие для КАЖДОГО своего тела (движение могло доиграть, пока владелец ждал завершения курсора), а курсорное тело разбирает код в свитче `thinkAttack` (ветка `7`: `phase = 3`, ход сдан на месте; у bots свои шесть обработчиков). Пишется ТОЛЬКО компьютерным телам: у ходока-игрока узла нет, а номер после смерти переиспользуется — устаревшее событие досталось бы чужому телу.
    pub(in crate::level::scene) point_interruptions: BTreeSet<usize>,
    /// Открытая очередь реакционного выстрела ([`WalkReaction`]) — вторая половина остановки ходьбы: `ReactionDrv` (`sub_5BFA80`/`sub_5BFE50`). Открывается там же, где замечание врага останавливает ходьбу ([`GameScene::interrupt_walk_on_new_enemy`]); доигрывается кадрами насоса ходьбы ([`GameScene::advance_walk_reaction`]).
    pub(in crate::level::scene) reaction: Option<WalkReaction>,
    /// Чья прогулка идёт по этому номеру — замена УКАЗАТЕЛЯ `act+68`: `{ДИЗ 0x633A11..0x633A19}`
    /// `PoL::MovePersonAct::start` кладёт в `act+68` указатель на ходока и подписывает
    /// `EntityObserver` на код 6; `{ДИЗ 0x6336A0..0x6336DE}` слот 1 наблюдателя обнуляет `act+68`;
    /// `{ПСК 0x633AB0}` `update` возвращает походку при `*(this+68) != 0` (сравнение указателей —
    /// переиспользованный номер «да» не даст). ОТСТУПЛЕНИЕ: у порта указателя нет, каждая прогулка
    /// получает номерок (он же в [`crate::logic::pol::world::ScriptMove`]); не совпал или записи
    /// нет — походку возвращать некому ([`GameScene::script_restore_gait`]); снимает
    /// [`GameScene::forget_body_number`].
    pub(in crate::level::scene) script_tickets: BTreeMap<usize, u64>,
    /// Источник номерков [`MovementState::script_tickets`]: просто следующий, за запуск уровня не повторяется.
    pub(in crate::level::scene) next_script_ticket: u64,
    /// Живой `FirstPhraseDrv` ходьбы игрока (1.8, [`FirstPhraseRun`]): один на сцену — ход отдаёт
    /// приказ одному бойцу за раз, а держащий драйвер запирает ввод.
    pub(in crate::level::scene) first_phrase: Option<FirstPhraseRun>,
    /// YOLO «группа отряда»: тела, ещё идущие по последнему групповому приказу (порядок раздачи, первый — ведущий). Вставший уходит отсюда в конце кадра ходьбы ([`GameScene::close_finished_group_walk`]), получивший одиночный приказ — сразу ([`GameScene::order_player_move`]).
    pub(in crate::level::scene) group_walkers: Vec<usize>,
    /// YOLO «группа отряда»: весь состав последнего группового приказа на момент приказа, вместе со стоящими (без очков, без клетки). По нему ходоки не встают на клетки своих ([`GameScene::group_cell_taken`]): выделение группы (`world.group`) посреди ходьбы может сняться (Esc, сценарий, гибель, щелчок по аватарке). Снимается вместе с приказом ([`GameScene::close_finished_group_walk`]).
    pub(in crate::level::scene) group_members: Vec<usize>,
    /// YOLO «группа отряда»: группа встала (один заметил врага или начался бой) — остальные ходоки встают на первой вошедшей свободной клетке.
    pub(in crate::level::scene) group_halt: bool,
}

impl MovementState {
    /// Снятие номера с движения: непоставленное «кончились мувпоинты» ([`Self::point_interruptions`]), маршрут ходьбы (смерть гасит её у себя, а `disappear` ничем: маршрут прежнего жильца доехал бы новому) и скриптовый номерок ([`Self::script_tickets`]: сохранённое значение лежит в акте ВНЕ сцены, но возвращает его сцена — здесь у неё отбирают это право). `sighting_interrupts` НЕ чистится.
    pub(in crate::level::scene) fn forget(&mut self, number: usize) {
        self.point_interruptions.remove(&number);
        if self.active.iter().any(|active| active.index == number) {
            self.active.retain(|active| active.index != number);
        }
        self.script_tickets.remove(&number);
        // Ходок первой фразы ушёл — драйвер гибнет с ним; ушедший NPC выпадает из очереди.
        if let Some(run) = self.first_phrase.as_mut() {
            if run.walker == number {
                self.first_phrase = None;
            } else {
                run.sighted.remove(&number);
                run.turning.retain(|turn| turn.body != number);
            }
        }
    }
}
