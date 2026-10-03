//! Простые чтения состояния сцены (трассы, камера, фаза, шрифты, формы).

use crate::level::scene::*;

impl GameScene {
    #[must_use]
    pub fn load_trace(&self) -> &LevelTrace {
        &self.load_trace
    }

    #[must_use]
    pub fn prepared(&self) -> &PreparedLevel {
        &self.prepared
    }

    /// The level's real-triangle gameplay trace ([`Self::world_trace`]'s own doc) -- exposed for
    /// a caller (in practice, a corpus test measuring how much [`pick::pick_ray_world`]/
    /// [`vision::body_visible`]'s answers changed once this replaced their own coarser
    /// approximations) that wants the SAME trace this scene's own cursor pick uses, without
    /// duplicating [`gameplay_trace_geometry`]'s own call. **Line of sight has its own trace**,
    /// see [`Self::vision_world_trace`].
    #[must_use]
    pub fn world_trace(&self) -> &WorldTrace {
        &self.world_trace
    }

    #[must_use]
    pub fn camera(&self) -> &Camera {
        &self.camera
    }

    /// The `-phase N` value this scene started with, if any. No M3 code reads this back yet; see
    /// the field's own doc comment for why it exists anyway.
    #[must_use]
    pub fn campaign_phase(&self) -> Option<u32> {
        self.campaign_phase
    }

    /// The player's squad -- see the `squad` field's own doc comment on [`GameScene`] for how a
    /// "fresh" load's squad differs from an "arriving" one.
    #[must_use]
    pub fn squad(&self) -> &Squad {
        &self.squad
    }

    /// ≙ the `FontMgr` singleton (`dword_70E848`, `sub_4B9130`): every `.mlf` face the interface
    /// asked for, loaded at most once.
    ///
    /// Public because the manager IS the port's model of that singleton and a caller outside the
    /// scene — a capture, a test, the tooltip layer — has the same question the widget engine has:
    /// "give me the face this row names".
    #[must_use]
    pub fn fonts(&self) -> &crate::model::font_mgr::FontMgr {
        &self.fonts
    }

    /// M8 block 4: the HUD, once it has been built — for a test that wants to ask which picture a
    /// widget is showing without going through a GPU frame.
    #[must_use]
    pub fn hud(&self) -> Option<&crate::level::hud::Hud> {
        self.hud.as_ref()
    }

    /// M8 block 4: which in-game screen is over the HUD — [`crate::logic::screens::Screens`]'s own
    /// answer, for the same reason.
    #[must_use]
    pub fn current_screen(&self) -> Option<&'static str> {
        self.screens.current_name()
    }

    /// M8 block 9 ≙ `FormMgr` (`sub_54F5D0`), for a test or a capture that wants to see the curtain
    /// without waiting out an AI turn.
    #[must_use]
    pub fn forms(&self) -> &crate::logic::hidden_movement_screen::FormMgr {
        &self.forms
    }

    pub(in crate::level::scene) fn gpu_failure(
        &mut self,
        error: GpuError,
        frame: &mut GpuFrame<'_>,
    ) {
        self.gpu_error = Some(error.to_string());
        clear_error_frame(frame);
    }
}
