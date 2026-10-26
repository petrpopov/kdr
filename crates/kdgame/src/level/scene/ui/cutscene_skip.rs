//! YOLO «Промотка катсцен» (`port.yolo.skip_cutscenes`).
//!
//! {ВЫВ решение владельца} У оригинала пропуска катсцены нет: `ScriptSceneScreen` переопределяет 2 из 43 слотов `Dialog` и клавиш не читает, у `ScriptSceneAct` нет входа «прервать» ([`crate::logic::script_scene`]). Катсцена здесь — ровно режим `sscene(...)` ([`crate::logic::script_scene::ScriptSceneMode::is_active`]): две чёрные полосы, HUD спрятан.
//!
//! С галкой `Esc` в катсцене включает промотку:
//! * экран за [`FADE_OUT_SECONDS`] гаснет в чёрный с надписью [`SKIP_TEXT`] — пока он гаснет, катсцена идёт обычным ходом; ускоренные кадры не показываются, и картинка не мелькает;
//! * сцена просит цикл окна о лишних тиках ([`skin_ui::GpuScene::fast_forward`]): тот же шаг 10 мс, та же логика и то же состояние тел, что при просмотре, — меняется только, сколько тиков приходится на показанный кадр. Поэтому исход (кто куда дошёл, что взорвалось, кто убит, кто появился) тот же, что у досмотренной катсцены;
//! * открытое окно реплики закрывается каждый тик — так, как его закрыл бы игрок (`back`/`Esc`), и очередь актов идёт дальше;
//! * звук заглушён ([`crate::logic::say::set_cutscene_mute`]) до конца промотки.
//!
//! Промотка кончается вместе с режимом катсцены; картинка проявляется за [`FADE_IN_SECONDS`]. Камера остаётся там, где её оставил скрипт, — как при просмотре (решение владельца). Сюжетный ролик (`movie`) посреди катсцены промотку снимает: у ролика своя клавиша пропуска, а заглушённый ролик без картинки был бы хуже. Без галки `Esc` в катсцене делает то же, что у оригинала: закрывает реплику.

use crate::level::scene::*;

/// За сколько секунд экран гаснет перед промоткой.
pub(in crate::level::scene) const FADE_OUT_SECONDS: f32 = 0.25;

/// За сколько секунд картинка проявляется после промотки.
pub(in crate::level::scene) const FADE_IN_SECONDS: f32 = 0.4;

/// Надпись на чёрном экране промотки — плашкой в оформлении надписи «Карта … загружена».
pub(in crate::level::scene) const SKIP_TEXT: &str = "Пропуск катсцены";

impl GameScene {
    /// Включена ли функция (общий YOLO и своя галка).
    #[must_use]
    fn skip_cutscenes_on(&self) -> bool {
        yolo_on(crate::core::config::YOLO_SKIP_CUTSCENES_KEY)
    }

    /// Идёт ли промотка катсцены.
    #[must_use]
    #[cfg_attr(not(test), expect(dead_code, reason = "для тестов"))]
    pub(in crate::level::scene) fn cutscene_skipping(&self) -> bool {
        self.ui.cutscene_skip
    }

    /// Нажатие `Esc` в катсцене при включённой галке: начать промотку. `true` — нажатие съедено (ни окну реплики, ни защёлкам ввода оно не достаётся).
    pub(in crate::level::scene) fn start_cutscene_skip(&mut self, event: &UiEvent) -> bool {
        let UiEvent::Key {
            code: KeyCode::Escape,
            state: UiElementState::Pressed,
            repeat,
        } = *event
        else {
            return false;
        };
        if !self.ui.scene_mode.is_active()
            || self.shell.movie.is_some()
            || self.shell.options.is_some()
            || !self.skip_cutscenes_on()
        {
            return false;
        }
        if repeat || self.ui.cutscene_skip {
            return true;
        }
        self.ui.cutscene_skip = true;
        crate::logic::say::set_cutscene_mute(true);
        eprintln!(
            "kdrport level {}: sscene -- skipping the cutscene (YOLO skip_cutscenes)",
            self.level.name
        );
        self.close_cutscene_line();
        true
    }

    /// Затемнение готово, можно гнать лишние тики ([`skin_ui::GpuScene::fast_forward`]).
    #[must_use]
    pub(in crate::level::scene) fn cutscene_skip_dark(&self) -> bool {
        self.ui.cutscene_skip && self.ui.cutscene_fade >= 1.0
    }

    /// Кадр промотки, до логики уровня: затемнение идёт к чёрному или обратно; катсцена кончилась — промотка тоже; иначе закрыть реплику, если она открыта.
    pub(in crate::level::scene) fn pump_cutscene_skip(&mut self, dt: f32) {
        if !self.ui.cutscene_skip {
            self.ui.cutscene_fade = (self.ui.cutscene_fade - dt / FADE_IN_SECONDS).max(0.0);
            return;
        }
        self.ui.cutscene_fade = (self.ui.cutscene_fade + dt / FADE_OUT_SECONDS).min(1.0);
        if !self.ui.scene_mode.is_active() || self.shell.game_ended.is_some() {
            self.stop_cutscene_skip("the cutscene is over");
            return;
        }
        self.close_cutscene_line();
    }

    /// Снять промотку и вернуть звук.
    pub(in crate::level::scene) fn stop_cutscene_skip(&mut self, why: &str) {
        if !self.ui.cutscene_skip {
            return;
        }
        self.ui.cutscene_skip = false;
        crate::logic::say::set_cutscene_mute(false);
        eprintln!(
            "kdrport level {}: sscene -- skip stopped: {why}",
            self.level.name
        );
    }

    /// Кадр интерфейса: догрузить гарнитуру надписи, пока экран затемнён.
    pub(in crate::level::scene) fn prepare_cutscene_fade(&mut self) {
        if self.ui.cutscene_fade > 0.0 {
            self.ensure_font(super::map_banner::FONT);
        }
    }

    /// Чёрный экран промотки с плашкой [`SKIP_TEXT`] по центру — поверх интерфейса и катсцены.
    pub(in crate::level::scene) fn draw_cutscene_fade(
        &self,
        builder: &mut crate::level::ui::UiBuilder<'_>,
        width: i32,
        height: i32,
        clip: crate::level::ui::Rect,
    ) {
        let alpha = self.ui.cutscene_fade;
        if alpha <= 0.0 {
            return;
        }
        builder.fill([0.0, 0.0, 0.0, alpha], [0, 0, width, height], clip);
        let top = (height - self.banner_plate_height()) / 2;
        self.draw_banner_plate(builder, SKIP_TEXT, width, top, alpha, clip);
    }

    /// Закрыть открытую реплику так, как её закрыл бы игрок: жетон окна, уборку делает акт `say` в своём кадре.
    fn close_cutscene_line(&mut self) {
        if self.say.window.as_ref().is_some_and(|window| window.open) {
            self.close_say_window();
        }
    }
}
