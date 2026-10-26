//! Рамка тихого разговора — YOLO «Квесты без разговоров» ([`crate::logic::pol::quiet_talk`]).

use super::*;

/// Какую строку тихий разговор пишет в ленту, когда промолчал.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuietKind {
    /// Квест выдан.
    Got,
    /// Квест сдан.
    Done,
    /// Напоминание: квест ещё не выполнен.
    Remind,
    /// Квест провален.
    Failed,
    /// Квест изменился (сигнал квесту без записи журнала).
    Updated,
    /// Промолчать без строки (реплика перед вопросом «отдать?»).
    NoLine,
}

impl QuietKind {
    /// Текст после имени персонажа; `None` — строки нет.
    #[must_use]
    pub fn text(self) -> Option<&'static str> {
        match self {
            QuietKind::Got => Some("получен квест"),
            QuietKind::Done => Some("квест сдан"),
            QuietKind::Remind => Some("квест ещё не выполнен"),
            QuietKind::Failed => Some("квест провален"),
            QuietKind::Updated => Some("квест обновлён"),
            QuietKind::NoLine => None,
        }
    }
}

/// Цепочка, которую завёл щелчок игрока по персонажу `partner`. Пока она идёт, реплики внутри неё молчат ([`ActCtx::quiet_talk`]); на первой промолчавшей рамка пишет в ленту одну строку «Имя: получен квест» и т.п.
#[derive(Debug)]
pub struct QuietTalkAct {
    inner: Box<dyn Act>,
    partner: String,
    kind: QuietKind,
    posted: bool,
}

impl QuietTalkAct {
    #[must_use]
    pub fn new(inner: Box<dyn Act>, partner: String, kind: QuietKind) -> Self {
        Self {
            inner,
            partner,
            kind,
            posted: false,
        }
    }

    fn framed(&mut self, ctx: &mut ActCtx<'_>, run: impl FnOnce(&mut dyn Act, &mut ActCtx<'_>)) {
        let outer = ctx.quiet.replace(false);
        run(self.inner.as_mut(), ctx);
        let skipped = ctx.quiet.unwrap_or(false);
        ctx.quiet = outer;
        if skipped && !self.posted {
            self.posted = true;
            if let Some(text) = self.kind.text() {
                let name = ctx
                    .world()
                    .display_name_of(&self.partner)
                    .filter(|name| !name.is_empty())
                    .unwrap_or_else(|| self.partner.clone());
                ctx.world().post_feed_line(&format!("{name}: {text}"));
            }
        }
    }
}

impl Act for QuietTalkAct {
    fn start(&mut self, ctx: &mut ActCtx<'_>) {
        self.framed(ctx, |inner, ctx| inner.start(ctx));
    }

    fn update(&mut self, ctx: &mut ActCtx<'_>, dt: f32) {
        self.framed(ctx, |inner, ctx| inner.update(ctx, dt));
    }

    fn is_started(&self) -> bool {
        self.inner.is_started()
    }

    fn is_done(&self) -> bool {
        self.inner.is_done()
    }

    fn is_terminating(&self) -> bool {
        self.inner.is_terminating()
    }

    fn stop(&mut self, ctx: &mut ActCtx<'_>) {
        self.framed(ctx, |inner, ctx| inner.stop(ctx));
    }

    fn name(&self) -> &'static str {
        self.inner.name()
    }
}
