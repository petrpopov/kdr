//! Сигналы: шесть мест, где игра дёргает граф скрипта, и их главное свойство — **сигнал это
//! ИМПУЛЬС, а не защёлка**. Подтверждено дизассемблером на `0x62E2A0`, где один обработчик делает
//! четыре шага:
//!
//! ```text
//! mov [edi+0x11], 1   ; internal state = 1
//! call 0x6295B0(1)    ; notify subscribers -- a trigger may fire HERE
//! mov [edi+0x11], 0   ; internal state = 0
//! call 0x6295B0(0)    ; notify again
//! ```
//!
//! # Два следствия, определяющие язык
//!
//! * В `on_kill(x) & context(y)` КОНТЕКСТ должен быть истинным **уже** до убийства: `&` истинно
//!   только на ширину импульса, а импульс кончается до возврата эмитирующего вызова.
//! * **Два сигнала через `&` никогда не совпадают.** Не баг порта и не баг движка — так устроен
//!   язык (токена `AND_SIGNAL` в грамматике нет); кампания написана вокруг этого:
//!   `(context(police_dept,2) | context(police_dept,3)) & (on_kill(specops) |
//!   on_kill(stormtrooper))` — условия уровня с одной стороны, сигналы с другой, между собой только
//!   через `|`.
//!
//! Порт с защёлкой («оба случились когда-то») прошёл бы все тесты формул и тихо играл бы другую
//! кампанию.
//!
//! # Кто излучает
//!
//! Приёмная сторона: [`Registry::signal`] и [`Registry::signal_about`]; излучают места игры (конец
//! разговора, смерть, использование двери, начало хода, уход с уровня) — [`super::runtime`].

use super::cond::{CondId, CondKind};
use super::registry::Registry;
use super::task::TaskNodeId;

/// Какой сигнал; doc варианта — имя мнимого токена в `off_7097F8`.
/// Семь вариантов на шесть живых: `on_end_turn` (`ONETURN_SIGNAL`) есть в грамматике и парсере
/// порта,
/// в данных 0 раз; он тут, чтобы файл с ним строил узел, а не падал в тихую дыру.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SignalKind {
    /// `on_start_turn` → `ONSTURN_SIGNAL` (122), без аргумента. Это ход ИГРОКА и только его:
    /// наблюдатель скриптового слоя `sub_556210` на сообщении 2 `{сторона, фаза}` открывается
    /// гейтом `{ДИЗ}` `0x5563CA cmp dword ptr [eax], 4` — стороны 2 (враг) и 8 (нейтралы)
    /// отбрасываются ДО сигнала; фаза 0 → `sub_5C25D0` → эмиттер `sub_5D0400` → безключевой kind 6.
    /// Вне боя сигнал приходит парой `{4,1}`/`{4,0}` для стороны 4 (кольцо не вращается, `{ДИЗ}
    /// 0x557224`), так что `nturns` считает ходы игрока и на мирных картах. Фильтр живёт на
    /// эмитенте: [`crate::logic::pol::runtime::PolRuntime::start_turn`] шлёт безусловно.
    StartTurn,
    /// `on_end_turn` → `ONETURN_SIGNAL` (123), без аргумента; в данных 0 вхождений.
    EndTurn,
    /// `on_leave_level(<level>)` → `ONLEAVELEVEL_SIGNAL` (124), `kind = 11` шины.
    /// Обработчик (`0x62EE10`) сравнивает свою строку с именем покидаемого уровня; ПУСТАЯ строка
    /// истинна всегда.
    LeaveLevel,
    /// `on_talk(<who>)` → `ONTALK_SIGNAL` (121); срабатывает, когда разговор КОНЧАЕТСЯ.
    Talk,
    /// `on_kill(<who>)` → `ONKILL_SIGNAL` (118).
    Kill,
    /// `on_dead(<who>)` → `ONDEAD_SIGNAL` (119). Оба сигнала живут в ОДНОМ эмиттере смерти
    /// `sub_5D0020`: kind 0 (`on_kill`) УСЛОВНО, kind 1 (`on_dead`) ВСЕГДА, порядок `{ДИЗ}`
    /// `0x5D01B1` (kill) перед `0x5D01BB` (dead); ключ ОБЕИХ — sys_id ЖЕРТВЫ (`edi = запись+0x20`).
    /// Условие kind 0 — трёхчастный предикат убийцы: sys_id непуст (`0x5D0172`), сущность ещё в
    /// таблице уровня (`0x5D0191`), байт её стороны `sub_516670 == 4` (`0x5D019C`) — «убита
    /// стороной ИГРОКА», любым бойцом отряда. Убийцу в запись кладёт вызывающий `sub_518BC0(жертва,
    /// убийца)`: источник урона (семейство `sub_584D60`/`sub_585070`/`sub_585100`, убийца =
    /// владелец урона `this+44`), транспорт PassDrv (`sub_5BF570`, убийца = двигавшееся тело), акт
    /// `kill(A,B)`/`die(X)` (`sub_631170`: убийца = первый аргумент; у `die` слот пуст ⇒ 0 ⇒ только
    /// `on_dead`), смерть без источника (`sub_530710` — 0). Порт держит то же разделение в
    /// [`crate::logic::pol::runtime::PolRuntime::body_died`].
    Dead,
    /// `on_use(<what>[, <who>])` → `ONUSE_SIGNAL` (120), `kind = 2` шины.
    Use,
}

/// Один сигнальный лист, как объявлен в скрипте: что он слушает.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignalSpec {
    pub kind: SignalKind,
    /// Первый аргумент в нижнем регистре; пуст для `on_start_turn`/`on_end_turn`.
    /// Пустая строка совпадает с любой эмиссией — правило оригинала для `on_leave_level` и
    /// единственно возможное для сигнала без аргумента.
    pub key: String,
    /// Второй аргумент `on_use(<what>, <who>)` в нижнем регистре. Парсер `sub_5E83D0` передаёт
    /// строителю `sub_621B80` аргументы в порядке (who, what). Пустой `who` строит
    /// `PoL::OnTaskDbSignal` (`sub_62E470`) с ключом шины `(kind 2, what)` — фильтрует только
    /// карта. Непустой строит `PoL::OnSmbUseSignal` (`sub_62E060`) с ТЕМ ЖЕ ключом `(2, what)`
    /// (`{ДИЗ} 0x62E0CF: push edi (=this+0x20); push 2`), а обработчик `sub_62E2A0` ДОПОЛНИТЕЛЬНО
    /// сравнивает `who` с `сервер+112` — именем ТЕЛА, использовавшего объект (`sub_556210` case
    /// 7/22 кладёт имя пользователя в строку #2 события, имя объекта — в ключ карты;
    /// `QuestServer::onUse` = `sub_5D05E0` их разносит). Первый аргумент фильтрует по объекту,
    /// второй по пользователю ([`Self::matches`]). `on_leave_level` второй аргумент не использует.
    pub who: Option<String>,
}

impl SignalSpec {
    #[must_use]
    pub fn matches(&self, key: &str, subject: Option<&str>) -> bool {
        if !self.key.is_empty() && !self.key.eq_ignore_ascii_case(key) {
            return false;
        }
        match (&self.who, subject) {
            (Some(expected), Some(actual)) => expected.eq_ignore_ascii_case(actual),
            _ => true,
        }
    }
}

/// Один подписчик шины ≙ узел мультикарты подписчиков `sub_5CF9E0()+80`.
/// Листья условий (`PoL::OnTaskDbSignal`, ctor `sub_62E470`) и задачи
/// (`PoL::TalkTask`/`KillTask`/`BringTask`,
/// ctor `sub_6282C0`/`sub_627CA0`/`sub_628740`) — ДВА ПОДПИСЧИКА ОДНОГО СПИСКА в порядке запуска
/// конструкторов, т.е. порядке разбора `.act`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum BusLeaf {
    /// Лист `CondKind::Signal` (узел подписки `sub_62E470`).
    Cond(CondId),
    /// Лист задачи (узел связи `sub_5CED20`).
    Task(TaskNodeId),
}

impl Registry {
    /// Пришёл сигнал из игры ≙ общему телу обработчика `0x62E2A0` / `0x62EE10` / `0x629210`.
    /// Каждый подходящий лист поднимается, распространяется, опускается и распространяется снова —
    /// по одному листу
    /// до конца (у оригинала обработчик каждого подписчика делает весь цикл сам). К возврату акты
    /// разбуженных триггеров в очереди ([`Registry::take_fired`]).
    pub fn signal(&mut self, kind: SignalKind, key: &str) {
        self.signal_about(kind, key, None);
    }

    /// [`Self::signal`] с субъектом — вторым аргументом `on_use`.
    ///
    /// # Обход идёт в ОБРАТНОМ порядке подписки
    ///
    /// Подписчики одного (kind, key) лежат в одной мультикарте (`bus+80`); вставка с подсказкой
    /// кладёт новый РАВНЫЙ ключ ПЕРЕД нижней границей (`{ДИЗ}` `sub_5CF650` → `sub_5CE9A0`:
    /// `hint->left = new` / `pred->right = new`; подсказку `sub_5CED20` берёт из `sub_5CEC90`).
    /// Обход (`sub_5CF170`: lower_bound, вперёд пока равны, группы по `tag`) видит НОВЕЙШЕГО
    /// подписчика первым. Теги в кампании не ставятся (у слота `Task::setTag` нет вызовов), у всех
    /// `tag = 0` — одна группа в обратном порядке. Листья условий и задач делят один список:
    /// `talk(moru)` и `on_talk(moru)` чередуются по позициям конструкторов, и квест из файла,
    /// разобранного ПЕРВЫМ (`add_moru` из `__sys.act`), действует ПОСЛЕДНИМ. Замер владельца: в
    /// первом разговоре с Мору реплика сына (`samlee___2a`, `_samlee.act`, разобран позже) идёт
    /// раньше вопроса `add_hero` (`add_moru`, `__sys.act`).
    pub fn signal_about(&mut self, kind: SignalKind, key: &str, subject: Option<&str>) {
        let leaves: Vec<BusLeaf> = self.bus_leaves.iter().rev().copied().collect();
        self.walk_bus(&leaves, kind, key, subject);
    }

    /// Один проход по шине; два слоя в обратном порядке подписки ([`Self::signal_about`]): сначала
    /// подходящие ЛИСТЬЯ УСЛОВИЙ, потом ЛИСТЬЯ ЗАДАЧ (слоение порта).
    /// Живая заявка `bring` паркует обход задач на своей позиции ([`super::task`]): листья ПОСЛЕ
    /// неё ждут ответа выдачи, с чего продолжит [`Registry::bring_resume_walk`].
    pub(super) fn walk_bus(
        &mut self,
        leaves: &[BusLeaf],
        kind: SignalKind,
        key: &str,
        subject: Option<&str>,
    ) {
        for leaf in leaves {
            if let BusLeaf::Cond(id) = *leaf {
                let matches = match &self.condition(id).kind {
                    // Шина ключуется (kind, строка), kind — часть ключа карты (`{ДИЗ}` `sub_5CF170`
                    // сравнивает node+48 == запрос.kind): лист `on_start_turn` никогда не слышит
                    // `leave_level`.
                    CondKind::Signal(spec) => spec.kind == kind && spec.matches(key, subject),
                    _ => false,
                };
                if matches {
                    self.cond_pulse(id);
                }
            }
        }
        // Слой задач идёт ПРОХОДАМИ ≙ `sub_5CF170`: снимок подписчиков, затем цикл «первый
        // включённый узел задаёт группу, зовутся включённые узлы группы». Узел, выключенный в
        // начале прохода, ждёт следующего — флаг читается заново, и задача, которую включил
        // обработчик раньше по проходу (сдача квеста включает следующий), слышит ТОТ ЖЕ импульс.
        let mut pending: Vec<TaskNodeId> = leaves
            .iter()
            .filter_map(|leaf| match leaf {
                BusLeaf::Task(id) if self.task_leaf_matches(*id, kind, key) => Some(*id),
                _ => None,
            })
            .collect();
        loop {
            let pass = self.next_task_pass(&mut pending, kind);
            if pass.is_empty() {
                break;
            }
            for (position, id) in pass.iter().copied().enumerate() {
                // Обход останавливается на первой НЕРЕШЁННОЙ bring, каким бы ни было её enabled:
                // гейт (`bring_claim_alive`) перечитывается, когда выдача доходит до вопроса. Уже
                // запаркованный обход (вложенный импульс, которого оригинал породить не может)
                // пропускает этот импульс без второй заявки. Приостановка держит только ЛИСТЬЯ
                // ЗАДАЧ, до которых импульс ещё дошёл бы (тот же (kind, key)), включая ждущих
                // следующего прохода; слой условий уже пройден целиком (иначе его пульснуло бы
                // дважды).
                let remaining: Vec<BusLeaf> = pass[position + 1..]
                    .iter()
                    .chain(pending.iter())
                    .map(|id| BusLeaf::Task(*id))
                    .collect();
                if self.task_park_bring(id, kind, remaining) {
                    return;
                }
                if self.task_leaf_is_unsolved_bring(id, kind) {
                    continue;
                }
                // Реакция ПО ВИДУ задачи: kill/dead завершаются «забанкованным» фактом и при
                // выключенной задаче, а dead у kill(X) фейлит (`627D40`/`627CD0`); talk/bring — по
                // правилу `628340`.
                self.task_react(id, kind);
            }
        }
    }
}
