use crate::level::scene::*;

/// Цикл ходов: кольцо сторон, счётчик, откуда ходит обход, автоход, маска камеры, паника и вращение.
pub(in crate::level::scene) struct TurnState {
    /// Обход реестра, ПЕРЕЖИВАЮЩИЙ КАДР — пятёрка итератора `HumanPlayer` (ход игрока растянут по
    /// кадрам): `{ДИЗ 0x557576}` `sub_557510` (слот 1, «начался ход») копирует `sub_5205F0(0x700,
    /// моя команда, 0x3B0000)` в поля объекта (`+0x0C…+0x1C`), `{ДИЗ 0x5570C9}` `sub_557090`
    /// двигает оттуда (`call 0x513af0`); поэтому [`registry::Cursor`] — значение (`Copy`). ⛔ «Одна
    /// запись за кадр» неверно: `{ДИЗ 0x5570FF}`, `{ДИЗ 0x557133}` прыгают на вершину цикла
    /// `0x5570A0`; кадр кончается концом обхода (`0x5570BE`) или ответом `sub_5AD010()` «занято»
    /// (`0x5570C7`). ОТСТУПЛЕНИЕ: «занято» у порта не бывает
    /// ([`crate::logic::panic::PanicPlayer::busy`]) — обход укладывается в кадр; «ровно одну
    /// запись» зашивать нельзя. Вне хода — [`registry::Cursor::end`].
    pub(in crate::level::scene) player_walk: registry::Cursor,
    /// Единственное тело, поворачивающее на месте ([`ActiveRotation`]); не пересекается с ходьбой — поворот ставит только неидущее тело.
    pub(in crate::level::scene) active_rotation: Option<ActiveRotation>,
    /// Сколько ходов началось за сессию — номер в баннере хода ([`GameScene::begin_side_turn`]); только диагностика.
    pub(in crate::level::scene) counter: u32,
    /// Куда смотрело тело в начале обзорного разворота (по номеру сущности): второй и третий отрезки меряются от этого, а не от живого курса ([`GameScene::start_sweep_leg`]).
    pub(in crate::level::scene) sweep_origin: BTreeMap<usize, f32>,
    /// Отладочный шов (`-autoturn`): закончить ход игрока, как только кольцо его отдало. По умолчанию выключен и игрой не ставится; зачем нужен — в [`crate::core::cli::LaunchOptions::autoturn`].
    pub(in crate::level::scene) autoturn: bool,
    /// Кольцо из семи игроков-сторон `sub_557150`, тикается КАЖДЫЙ кадр из [`GpuScene::tick`] (листинг драйвера — в `crate::logic::turn_ring`).
    /// Сторона сама сообщает из своего тика, что ход отыгран — единственная форма хода ИИ, считаемого и показываемого в одном кадре.
    /// Слоты `0`/`1`/`2` — [`turn::Side::Player`]/`Enemy`/`Civilian` в порядке [`turn::REGISTERED_SIDES`], `3..7` пусты (как на всех уровнях).
    /// Слот 0 — `turn_ring::HumanPlayer` (кончает по `Enter`, [`GameScene::on_event`]), остальные — заглушки `ComputerPlayer`, кончающие за кадр.
    pub(in crate::level::scene) ring: TurnRing,
    /// `PanicPlayerDetails::PanicPlayerImp` глазами СЕАНСА, не узла ИИ: `sub_556CA0`/`sub_557090`, обход реестра, зовущий `PanicPlayer::assign`
    /// и при наличии поведения показывающий экран паники (`sub_550B40`).
    /// ОТСТУПЛЕНИЕ: у оригинала объект один на игру, у порта `N + 1` — `AiSide` уже носит свою копию ([`crate::logic::ai_turn`]) для узлов ИИ
    /// (`sub_5AD060` как гейт хода) без ссылки на сцену. Пока [`crate::logic::ai_turn::AiWorld::panic_reaction_playing`] отвечает `false`,
    /// обе копии живут в пределах кадра и не пересекаются; с реакцией дольше кадра это перестанет быть верным.
    pub(in crate::level::scene) panic_player: panic::PanicPlayer,
    /// Маска скрытого движения на текущий ход ([`crate::logic::hidden_movement`]), обновляется на каждом [`TurnEvent::Started`]:
    /// пуста на ходу игрока, `BASE_MASK | checkboxes` на ходу компьютера.
    /// Решает, играется ли ход ИИ на виду или происходит сразу. Оригинал делает это камерным декоратором активности (пока камера не доехала,
    /// активность «не закончена»); цепочки активностей для декорирования у порта нет, поэтому непоказанная ходьба завершается мгновенно.
    pub(in crate::level::scene) camera_mask: hidden_movement::CameraMask,
    /// Десять битов `game.hidden_movement.*`, из которых строится маска; собирает [`hidden_movement::checkboxes`] из реестра настроек
    /// (замена конфигуратора `sub_50DC20`: обход `off_7035F8[9..=18]`, `0x100 << (i-9)`).
    /// Ключ, которого нет в файле, получает ЗАРЕГИСТРИРОВАННЫЙ дефолт: `sub_4908A0` регистрирует все десять как `1` (`0x490B2A..0x490BA0`).
    /// Нуль здесь означал, что камера не следовала за телом. При дефолтах каждый ход ИИ ПОКАЗЫВАЕТСЯ (отключается в экране опций);
    /// для разработки — [`GameScene::debug_set_hidden_movement`].
    pub(in crate::level::scene) hidden_movement_checkboxes: u32,
    /// Последний залогированный прогресс хода ИИ (печать только при изменении). Частное `sub_557040` оригинал рисует прогресс-баром `HMForm`; у порта номер идёт в лог ([`GameScene::pump_turn_ring`]).
    pub(in crate::level::scene) last_progress_logged: f32,
    /// Сторожок застоя хода не-игрока ([`StallWatch`]): только диагностика, на ход не влияет.
    pub(in crate::level::scene) stall: StallWatch,
    /// Недошедшие бойцы: таблица «тело → гекс цели» игровой формы ([`crate::logic::walkers`], `GameForm+0x34`).
    pub(in crate::level::scene) walkers: walkers::WalkerTable,
    /// Заказы игрока, чей путь был длиннее запаса тела на старте ({ДИЗ `sub_568480`}: бит 4 слова менеджера хода): «тело → гекс цели». Запись переходит в [`Self::walkers`], когда действие кончилось (слот 4 в `sub_570460`); ходьба, которую оборвала смерть или замена, её не переносит.
    pub(in crate::level::scene) walker_orders: BTreeMap<usize, usize>,
    /// YOLO «отмена хода» (E4): стопки снимков «до приказа идти» по телам ([`crate::level::scene::tactical::MoveUndo`]); пусто, пока функция выключена.
    pub(in crate::level::scene) move_undo: BTreeMap<usize, Vec<MoveUndo>>,
    /// YOLO «группа отряда»: номер последнего группового приказа для снимков отмены ([`crate::level::scene::tactical::MoveUndo::group`]).
    pub(in crate::level::scene) move_undo_group_seq: u32,
    pub(in crate::level::scene) move_undo_order_seq: u64,
    /// Цель, которую довод недошедшего ([`GameScene::bring_walker`]) стёр из таблицы перед тем же заказом: отмена хода восстанавливает запись, а не теряет её.
    pub(in crate::level::scene) walker_before_bring: Option<usize>,
    /// Состояние 4 `sub_569F30`: ход передан, форма игрока доводит недошедших по одному и только потом отдаёт ход кольцу.
    pub(in crate::level::scene) catching_up: bool,
    /// YOLO «приказы нескольким бойцам»: конец хода нажат, пока шли ходьбы, и сработает, когда все остановятся ([`GameScene::pump_deferred_end_turn`]).
    pub(in crate::level::scene) end_turn_deferred: bool,
}

impl TurnState {
    /// Маска скрытого движения на начало хода стороны `started`: пустая на ходу игрока, `BASE_MASK | checkboxes` на ходу компьютера ([`Self::camera_mask`]).
    pub(in crate::level::scene) fn set_camera_mask_for(&mut self, started: turn::Side) {
        self.camera_mask = if started == turn::Side::Player {
            hidden_movement::CameraMask::for_player_turn()
        } else {
            hidden_movement::CameraMask::for_computer_turn(self.hidden_movement_checkboxes)
        };
    }

    /// Сторона, чей сейчас ход ([`Self::ring`]); `None` до sentinel-кадра драйвера и для кода стороны, которого нет в [`turn::Side`].
    #[must_use]
    pub(in crate::level::scene) fn current_side(&self) -> Option<turn::Side> {
        self.ring
            .current_side_code()
            .and_then(turn::Side::from_code)
    }

    /// Ставит пятёрку итератора обхода хода игрока на первую запись `(любой вид, команда игрока, где угодно)` ([`Self::player_walk`]).
    pub(in crate::level::scene) fn begin_player_walk(
        &mut self,
        entities: &registry::Registry<Body>,
    ) {
        self.player_walk = entities.begin(
            registry::ANY_KIND,
            u32::from(registry::TEAM_PLAYER_SQUAD),
            registry::ANY_PLACE,
        );
    }

    /// Целевой курс отрезка `leg` обзорного разворота тела `body` и учёт исходного курса в [`Self::sweep_origin`]; `current` — живой курс тела в радианах, `None` — тела нет (тогда запись исходного курса снимается и ответ `None`).
    /// Исходный курс снимается на отрезке `0` и хранится до последнего: отрезки `1` и `2` меряются от того, где тело НАЧАЛО, не от живого.
    pub(in crate::level::scene) fn sweep_leg_target(
        &mut self,
        body: usize,
        leg: u32,
        current: Option<f32>,
    ) -> Option<f32> {
        let Some(current) = current else {
            self.sweep_origin.remove(&body);
            return None;
        };
        let origin = if leg == 0 {
            self.sweep_origin.insert(body, current);
            current
        } else {
            // Нет исходного курса — разворот начался до того, как тело отслеживалось (перезагрузка, узел восстановлен посреди): откат на текущий, а не отказ.
            *self.sweep_origin.entry(body).or_insert(current)
        };
        let target_facing = match leg {
            0 => activity::normalize_angle(origin + activity::SWEEP_FIRST_LEG),
            1 => activity::normalize_angle(origin + activity::SWEEP_SECOND_LEG),
            _ => activity::normalize_angle(origin),
        };
        if leg >= 2 {
            // Последний отрезок: после него исходный курс никто не читает.
            self.sweep_origin.remove(&body);
        }
        Some(target_facing)
    }

    /// Доля завершения хода ИИ — частное `sub_557040`, которое оригинал рисует прогресс-баром (`HMForm`). Оверлея поверх 3D-кадра у порта нет (`GameScene` реализует `GpuScene`, `render` возвращает GPU-кадр и игнорирует `TextRenderer`;
    /// наложение текста на `GpuFrame` — задача РЕНДЕРЕРА), поэтому идёт в лог. Печатается при реальном изменении на десятую, не покадрово: ход компьютера — сотни кадров.
    pub(in crate::level::scene) fn log_progress(&mut self, level_name: &str) {
        let Some(progress) = self.ring.current_progress() else {
            return;
        };
        if self.ring.current_side_code() == Some(turn_ring::PLAYER_SIDE_CODE) {
            return;
        }
        let step = (progress * 10.0).floor() / 10.0;
        if (step - self.last_progress_logged).abs() < f32::EPSILON {
            return;
        }
        self.last_progress_logged = step;
        eprintln!(
            "kdrport level {}: AI turn {:.0}% played out (side code {:?})",
            level_name,
            progress * 100.0,
            self.ring.current_side_code(),
        );
    }

    /// Снятие номера с хода: начало обхода, лист дерева поведения (адресуется НОМЕРОМ, без этого новое тело получало бы чужой узел или «уже отходил») и поворот ([`GameScene::advance_active_rotation`] списывает очки хода тому, чей номер записан, то есть новому жильцу слота).
    pub(in crate::level::scene) fn forget(&mut self, number: usize) {
        self.sweep_origin.remove(&number);
        // Код 1 наблюдателя `sub_571100` (тело уничтожено): ячейка освобождается. Номер после гибели переиспользуется — чужая цель досталась бы новому жильцу.
        self.walkers.erase(number);
        self.walker_orders.remove(&number);
        self.ring.forget_body(number);
        if self
            .active_rotation
            .as_ref()
            .is_some_and(|rotation| rotation.index == number)
        {
            self.active_rotation = None;
        }
    }
}
