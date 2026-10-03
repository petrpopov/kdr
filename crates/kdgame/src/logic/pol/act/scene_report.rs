//! Акты сцены, отчёта и пред-успеха: `SceneAct`, `ReportAct`, `PreSuccessMark`.

use super::*;

/// `sscene(...)` — `PoL::ScriptSceneAct`: обёртка над ОДНИМ актом, держащая режим сцены открытым,
/// пока тот идёт.
///
/// ```text
/// start  0x634300: started = 1; if (gateOpen()) enter();
/// update 0x634320: if (locked) { if (!inner->isDone()) inner->update(dt);
///                                if (inner->isDone()) { done = 1; leave(); } }
///                  else if (gateOpen()) enter();
/// enter  0x634250: inner->start(); lock = new SceneLock;
/// stop   0x6342E0: inner->stop(); started = 0;
/// ```
///
/// Замок — [`ScriptWorld::enter_scene_mode`]/[`ScriptWorld::leave_scene_mode`]: счётчик
/// `dword_711688` и всё, что убирает
/// переход `0 -> 1` (в [`crate::logic::script_scene`]). Два события журнала остаются: тесты
/// планировщика меряют ПОРЯДОК входа и выхода.
/// Ворота настоящие: `sub_6341B0` (`0x6341B0`) — «ушёл ли `LoadingScreen`».
///
/// `done = 1` стоит в ТОМ ЖЕ `update`, что закончил внутренний акт: режим кончается в кадр
/// последнего акта, не кадром позже
/// (таблица тактов рекона ставит выход отдельным тактом, что противоречит её же псевдокоду).
///
/// ОТСТУПЛЕНИЕ: `stop()` выходит из режима, а оригинал полагается на RAII-деструктор замка вместе с
/// актом — так порт не застревает.
#[derive(Debug)]
pub struct SceneAct {
    pub(super) inner: Box<dyn Act>,
    pub(super) started: bool,
    pub(super) entered: bool,
    pub(super) done: bool,
}

impl SceneAct {
    #[must_use]
    pub fn new(inner: Box<dyn Act>) -> Self {
        Self {
            inner,
            started: false,
            entered: false,
            done: false,
        }
    }

    /// `sub_6341B0` — можно ли начинать сцену: отвечает мир, потому что виджет оригинала
    /// (`"LoadingScreen"`) принадлежит уровню.
    #[allow(clippy::unused_self)]
    pub(super) fn gate_open(&self, ctx: &ActCtx<'_>) -> bool {
        ctx.scene_gate_open()
    }

    /// ≙ `sub_634250`: `inner->start(); lock = new SceneLock;`; конструктор замка — счётчик
    /// (`sub_634B80`), потому режим входит через мир.
    pub(super) fn enter(&mut self, ctx: &mut ActCtx<'_>) {
        self.entered = true;
        ctx.record(ActVerbKind::SScene, "sscene(enter)".to_owned());
        ctx.world().enter_scene_mode();
        self.inner.start(ctx);
    }

    /// ≙ деструктор замка (`sub_634BB0`).
    pub(super) fn leave(&mut self, ctx: &mut ActCtx<'_>) {
        self.entered = false;
        ctx.record(ActVerbKind::SScene, "sscene(leave)".to_owned());
        ctx.world().leave_scene_mode();
    }
}

impl Act for SceneAct {
    fn start(&mut self, ctx: &mut ActCtx<'_>) {
        self.started = true;
        if self.gate_open(ctx) {
            self.enter(ctx);
        }
    }

    fn update(&mut self, ctx: &mut ActCtx<'_>, dt: f32) {
        if self.entered {
            if !self.inner.is_done() {
                self.inner.update(ctx, dt);
            }
            if self.inner.is_done() {
                self.done = true;
                self.leave(ctx);
            }
        } else if self.gate_open(ctx) {
            self.enter(ctx);
        }
    }

    fn is_started(&self) -> bool {
        self.started
    }

    fn is_done(&self) -> bool {
        self.done
    }

    fn is_terminating(&self) -> bool {
        self.inner.is_terminating()
    }

    fn stop(&mut self, ctx: &mut ActCtx<'_>) {
        self.inner.stop(ctx);
        if self.entered {
            self.leave(ctx);
        }
        self.started = false;
    }

    fn name(&self) -> &'static str {
        "sscene"
    }
}

/// `report(...)` — репортёр наград, класс, в который квесты оборачивают КАЖДЫЙ обработчик
/// (`PoL::QuestReportAct`, vtable `0x699ED4`;
/// фабрика глагола `sub_62AA10`, код 215 таблицы `sub_5F9910`). В `.act` глагол не пишется (0
/// вхождений в 53 файлах), но
/// хуки квестов зовут его при каждой сдаче: так «Команда получила: …» попадает в панель.
///
/// * слот 5, `start` (`0x61C8E0`): `running = 1`, `sub_624540()` — новая нулевая запись
///   `{experience, money, equipment}` в конце `dword_7115C4`;
/// * слот 6, `update` (`0x61C900`): тикать обёрнутый акт, потом `sub_624460(id)` — снять запись;
///   dispose `sp_counted_base_impl`
///   (слот 1 @ `0x69A020` = `0x624440`) печатает через `sub_624080` → `sub_56E350` одну строку,
///   ТОЛЬКО если поле ненулевое
///   ([`super::report::compose_quest_reward_line`]).
///
/// Пока отчёт открыт, награды суммируются в него ([`ActCtx::report_experience`] и соседи): строка
/// несёт ВСЮ добычу хука, один раз.
#[derive(Debug)]
pub struct ReportAct {
    pub(super) inner: Box<dyn Act>,
    pub(super) started: bool,
    pub(super) logged: bool,
    /// Запись снимается ровно один раз (оригинал освобождает по счётчику ссылок): смена
    /// планировщика не должна дать вторую строку.
    pub(super) reported: bool,
}

impl ReportAct {
    #[must_use]
    pub fn new(inner: Box<dyn Act>) -> Self {
        Self {
            inner,
            started: false,
            logged: false,
            reported: false,
        }
    }
}

impl Act for ReportAct {
    fn start(&mut self, ctx: &mut ActCtx<'_>) {
        self.started = true;
        ctx.open_quest_report();
        self.inner.start(ctx);
    }

    fn update(&mut self, ctx: &mut ActCtx<'_>, dt: f32) {
        if !self.logged {
            self.logged = true;
            ctx.record(ActVerbKind::Report, "report(<act>)".to_owned());
        }
        // Тикаем ребёнка, пока он идёт, затем спрашиваем снова: кадр окончания = кадр закрытия и
        // печати отчёта.
        if !self.inner.is_done() {
            self.inner.update(ctx, dt);
        }
        if self.inner.is_done() && !self.reported {
            self.reported = true;
            if let Some(report) = ctx.close_quest_report() {
                if !report.is_empty() {
                    let line =
                        crate::logic::pol::report::compose_quest_reward_line(&report, |key| {
                            ctx.world().str_res(key)
                        });
                    ctx.world().post_feed_line(&line);
                }
            }
        }
    }

    fn is_started(&self) -> bool {
        self.started
    }

    fn is_done(&self) -> bool {
        self.inner.is_done()
    }

    fn is_terminating(&self) -> bool {
        self.inner.is_terminating()
    }

    fn stop(&mut self, ctx: &mut ActCtx<'_>) {
        self.inner.stop(ctx);
        self.started = false;
    }

    fn name(&self) -> &'static str {
        "report"
    }
}

/// Обёртка pre_success-акта с ЖЕТОНОМ завершения (общий `Rc<Cell<bool>>`), который взводится, когда
/// планировщик впервые видит `isDone()`.
///
/// ≙ «обёрнутый акт → его `isFinished()`» из `sub_625B20`: оригинал ждёт СВОЙ акт, а не пустую очередь
/// (`for (state = act->isFinished(); !state; …) sub_5C2750();`). Ожидающая сторона
/// ([`super::runtime::PolRuntime::drain_pre_success`]) акта в очереди не видит (реестр
/// планировщиком не владеет), поэтому
/// конкретность ожидания несёт жетон: реестр хранит его у квеста ([`super::quest`]), планировщик
/// взводит, drain снимает ожидание.
/// Ставится СНАРУЖИ [`ReportAct`], как у `Quest::runAct` (`sub_625870`).
#[derive(Debug)]
pub struct PreSuccessMark {
    pub(super) inner: Box<dyn Act>,
    /// Общий жетон: `true` = акт завершился.
    pub(super) done: std::rc::Rc<std::cell::Cell<bool>>,
}

impl PreSuccessMark {
    #[must_use]
    pub fn new(inner: Box<dyn Act>, done: std::rc::Rc<std::cell::Cell<bool>>) -> Self {
        Self { inner, done }
    }
}

impl Act for PreSuccessMark {
    fn start(&mut self, ctx: &mut ActCtx<'_>) {
        self.inner.start(ctx);
    }

    fn update(&mut self, ctx: &mut ActCtx<'_>, dt: f32) {
        self.inner.update(ctx, dt);
    }

    fn is_started(&self) -> bool {
        self.inner.is_started()
    }

    fn is_done(&self) -> bool {
        let done = self.inner.is_done();
        // Планировщик спрашивает `is_done` у ГОЛОВЫ каждый тик; взвод жетона здесь делает
        // «состояние» фактом для ожидающей стороны (как `isFinished()`).
        if done {
            self.done.set(true);
        }
        done
    }

    fn is_terminating(&self) -> bool {
        self.inner.is_terminating()
    }

    fn is_game_ending(&self) -> bool {
        self.inner.is_game_ending()
    }

    fn stop(&mut self, ctx: &mut ActCtx<'_>) {
        self.inner.stop(ctx);
    }

    fn name(&self) -> &'static str {
        "pre_success"
    }
}
