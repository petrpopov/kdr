//! Планировщик актов: одна очередь актов верхнего уровня, работает только её ГОЛОВА.
//!
//! # Весь гонщик, `sub_5C27D0`
//!
//! ```text
//! if (this[8] != 0) return;              // re-entrancy guard
//! this[8] = 1;
//! float now = sub_5C6A00();              // = *(float*)&dword_70D960, real seconds
//! float dt  = now - lastTime;  lastTime = now;
//! Act* a = list->head;                   // the FIRST element, and only it
//! if (!a->isStarted()) a->start(); else a->update(dt);
//! if (a->isDone()) { unlink; if (list is empty) sub_5C1E80(); }
//! this[8] = 0;
//! ```
//!
//! Следствия (каждое — способ ошибиться):
//! 1. **Два акта верхнего уровня никогда не идут одновременно**: строгий FIFO с одной бегущей
//!    головой; параллелизм внутри сцены — только `|`.
//! 2. ⚠️ **`start()` и первый `update()` — в РАЗНЫХ кадрах** (`if/else`). Планировщик, делающий оба
//!    разом, кончает каждую сцену кадром раньше и съедает `dt` первого кадра внутри `wait`.
//! 3. **Часы — реальные секунды с глобальной паузой** (`dword_70D960` питается `rdtsc/flt_70D964`
//!    только при `byte_70D970 == 0`). Порт берёт `dt` у логического кадра и копит в
//!    [`ActQueue::time`]; пауза = не тикать.
//!
//! `sub_5C1E80` — что оригинал делает при опустошении очереди (пересчёт досягаемых клеток
//! выбранного, возврат управления игроку) — не реализуется; планировщик считает опустошения
//! ([`ActQueue::drained_count`]).
//!
//! # Как тестировать
//!
//! Только прогоном кадров: `tests/logic_pol_sched.rs` ставит акт, зовёт [`ActQueue::tick`] с
//! выбранным `dt` и читает [`ActQueue::log`]; прямой вызов `start`/`update` меряет формулу, а не
//! путь к ней.

use super::act::{Act, ActCtx, ActLog, ActResolver};
use super::ast::ActExpr;
use super::world::ScriptWorld;
use std::collections::VecDeque;

/// Глобальная очередь актов верхнего уровня — синглтон оригинала `dword_7112C0`.
#[derive(Debug, Default)]
pub struct ActQueue {
    queue: VecDeque<Box<dyn Act>>,
    log: ActLog,
    time: f32,
    frame: u64,
    drained: u64,
    ticking: bool,
    /// Открытые отчёты о наградах, последний = ТЕКУЩИЙ — замена глобального списка оригинала
    /// `dword_7115C4` (отдельный глобал, потому лежит рядом с очередью, а не внутри акта).
    /// Одалживается актам через [`ActCtx`] каждый тик; отчёт акта, который не кончился (смена
    /// уровня посреди сдачи), остаётся затенённым более поздними, как неснятый узел оригинала.
    reports: Vec<super::report::QuestReport>,
    /// Держал ли ПРОШЛЫЙ кадр очередь — сидит ли голова внутри вызова, из которого оригинал не
    /// возвращается (модальное окно реплики).
    /// Пишется из [`ActCtx::is_held`](super::act::ActCtx::is_held).
    held: bool,
    /// Сколько секунд прошло, пока очередь стояла: `now − this[+4]` оригинала.
    /// Там время «прошлого тика» ставится ДО `update`, поэтому весь показ окна попадает в `dt`
    /// СЛЕДУЮЩЕГО акта —
    /// и `wait(3)` сразу за репликой обнуляется, если игрок читал ≥ 3 с.
    carry: f32,
}

impl ActQueue {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Поставить акт В КОНЕЦ очереди; он не идёт, пока всё перед ним не кончится.
    pub fn push(&mut self, act: Box<dyn Act>) {
        self.queue.push_back(act);
    }

    pub fn push_expr(&mut self, expr: &ActExpr, resolver: &dyn ActResolver) {
        self.push(super::act::build(expr, resolver));
    }

    /// Один логический кадр; `dt` — секунды с прошлого.
    /// Стартует голову, если не стартовала, иначе обновляет — **никогда оба**: самая несущая строка
    /// модуля.
    /// `world` проходит насквозь в [`ActCtx`] и здесь не читается: очередь владеет часами, акты — эффектами.
    pub fn tick(&mut self, dt: f32, world: &mut dyn ScriptWorld) {
        // `this[8]` — реентрантная охрана оригинала; `on pre_success` качает этот же планировщик
        // изнутри акта.
        if self.ticking {
            return;
        }
        self.ticking = true;
        // Пока голова держит очередь (открыто окно реплики), кадр планировщика в оригинале
        // ФИЗИЧЕСКИ не наступает — он весь внутри одного `update`. Поэтому не растут ни номер
        // кадра, ни часы, а `dt` уходит в [`Self::carry`] и достаётся следующему акту целиком (так
        // съедается `wait(3)`). ⚠️ Тик ВСЁ РАВНО доходит до головы с `dt = 0`: кто-то должен
        // спросить у мира, не закрыл ли игрок окно (у оригинала это делает вложенный цикл).
        let effective = if self.held {
            self.carry += dt;
            0.0
        } else {
            dt + std::mem::take(&mut self.carry)
        };
        if !self.held {
            self.frame += 1;
            self.time += effective;
        }

        let (frame, time) = (self.frame, self.time);
        let mut finished = false;
        let mut held = false;
        if let Some(head) = self.queue.front_mut() {
            let mut ctx = ActCtx::new(frame, time, &mut self.log, world, &mut self.reports);
            if head.is_started() {
                head.update(&mut ctx, effective);
            } else {
                head.start(&mut ctx);
            }
            held = ctx.is_held();
            finished = head.is_done();
        }
        self.held = held;
        if finished {
            self.queue.pop_front();
            if self.queue.is_empty() {
                self.drained += 1;
            }
        }
        self.ticking = false;
    }

    /// Одна строка для лога зависания: длина очереди, держит ли её окно реплики, имена первых актов
    /// (у головы ещё и стартовала ли она). Без `Debug` актов целиком: он бывает огромным.
    #[must_use]
    pub fn describe(&self) -> String {
        let names: Vec<String> = self
            .queue
            .iter()
            .take(4)
            .enumerate()
            .map(|(place, act)| {
                if place == 0 {
                    format!(
                        "{}({})",
                        act.name(),
                        if act.is_started() {
                            "running"
                        } else {
                            "not started"
                        }
                    )
                } else {
                    act.name().to_owned()
                }
            })
            .collect();
        format!(
            "{} act(s) queued, held_by_modal_window={}, head first: [{}]{}",
            self.queue.len(),
            self.held,
            names.join(", "),
            if self.queue.len() > 4 { ", ..." } else { "" },
        )
    }

    /// Стоит ли очередь на модальном окне прямо сейчас («скрипт сидит внутри одного `update`»).
    #[must_use]
    pub fn is_held(&self) -> bool {
        self.held
    }

    /// Сколько секунд накопилось, пока очередь стояла: столько получит `dt` первого кадра после
    /// закрытия окна.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn carried_seconds(&self) -> f32 {
        self.carry
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.queue.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    /// `false` между [`push`](Self::push) и следующим тиком.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn head_started(&self) -> bool {
        self.queue.front().is_some_and(|head| head.is_started())
    }

    /// Заканчивает ли бегущий акт игру — слот `isGameEnding` головы.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn head_ends_game(&self) -> bool {
        self.queue.front().is_some_and(|head| head.is_game_ending())
    }

    /// Снять префикс `[0..mark)` с головы, не запуская. Это «чужие» акты (хвост стартовой сцены,
    /// отложенный `inc(nturns)` кончившегося хода): флеш сигнала ухода не вправе их двигать.
    /// Пара с [`Self::prepend`].
    pub(crate) fn split_off_prefix(&mut self, mark: usize) -> VecDeque<Box<dyn Act>> {
        self.queue.drain(..mark.min(self.queue.len())).collect()
    }

    /// Вернуть снятый префикс в голову в прежнем порядке.
    pub(crate) fn prepend(&mut self, prefix: VecDeque<Box<dyn Act>>) {
        for act in prefix.into_iter().rev() {
            self.queue.push_front(act);
        }
    }

    /// Часы планировщика, секунды — замена `dword_70D960`.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn time(&self) -> f32 {
        self.time
    }

    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn frame(&self) -> u64 {
        self.frame
    }

    /// Сколько раз очередь переходила из непустой в пустую — каждый раз это вызов `sub_5C1E80` у оригинала.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn drained_count(&self) -> u64 {
        self.drained
    }

    #[must_use]
    pub fn log(&self) -> &ActLog {
        &self.log
    }
}
