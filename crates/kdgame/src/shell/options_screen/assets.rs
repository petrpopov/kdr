//! Картинки экрана настроек: подсказка, экран, TGA, выбор и наложение с обрезкой.

use super::*;

/// ⚠️ **[ВЫВОД ПОРТА, не доказано]** WHICH of the 22 shipped hints the panel shows.
///
/// The selector is `OptionsScreen::TipOfTheDay` slot 17 (`sub_480E70`, 775 bytes), which recon
/// never read — so "first? random? a counter in the registry?" is genuinely open
/// (`crates/kdgame/src/logic/tips.rs`'s own module doc says the same). This port takes the FIRST
/// tip, deterministically: a random one would make every screenshot and every test unrepeatable,
/// and a counter would need a persistence slot the config has no key for.
pub(super) const TIP_INDEX: usize = 0;

/// `Scripts/interface/TipOfTheDay.txt` with its single `tip` widget carrying the hint.
///
/// The sheet is `55,78,417,366` — the same box the four settings pages use — and its one widget is
/// a `text` at `65,78,407,366`, face `mila_s`, colour `65280`, `hcenter|vcenter`. All of that is
/// the DATA's; the only thing written here is the string, exactly as `sub_480E70` would.
pub(super) fn load_tip_panel(assets: &Assets) -> Option<crate::logic::interface::Screen> {
    let bytes = std::fs::read(assets.screen_file("TipOfTheDay")).ok()?;
    let mut screen = crate::logic::interface::Screen::parse("TipOfTheDay.txt", &bytes).ok()?;
    let tips = crate::logic::tips::Tips::load(assets).ok()?;
    // The authored `text_text` is the placeholder `tip of the day`; leaving it up would print
    // English scaffolding at the player, so a table with no usable hint clears it instead.
    let text = tips.get(TIP_INDEX).unwrap_or_default().to_owned();
    crate::level::scene::set_widget_text(&mut screen, "tip", text);
    Some(screen)
}

/// The tables are CP1251; reading them as UTF-8 fails outright on every screen carrying Cyrillic.
pub(super) fn load_screen(assets: &Assets, name: &str) -> Option<Screen> {
    let bytes = std::fs::read(assets.screen_file(name)).ok()?;
    Screen::parse_bytes(&format!("{name}.txt"), &bytes).ok()
}

/// `decode_picture`, never the raw `decode` — this dialog's own art carries the source colour
/// key like every other 2D picture does, and it was the last loader in the shell still missing it.
///
/// **[ДИЗ]** the key is `RGB(0,255,255)` and the original sets it on the SURFACE
/// (`0x4BCA70`: `GetPixelFormat` → `dwGBitMask | dwBBitMask` → `SetColorKey(DDCKEY_SRCBLT)`), so
/// it applies to whatever a 2D blit reads — including these files. **[ДАН]** `frame.tga` carries
/// 1298 key pixels, `cancel_n.tga` 91, `ok_n.tga` 76; before this call they were painted as solid
/// cyan, which is what the owner photographed on 2026-08-14 along the frame's edge and around the
/// `ОК`/`ОТМЕНА` buttons.
///
/// ⚠️ Found by MERGING, not by testing: `shell::scenes`'s loader was keyed in the same round and
/// its own end-to-end test asserts a cyan-free frame — but the assertion only reached this dialog
/// once both branches sat in one tree. A per-branch gate cannot see a seam it does not span.
pub(super) fn load_tga(assets: &Assets, rel: &str) -> Option<Canvas> {
    skin_ui::tga::decode_picture(&std::fs::read(assets.asset(rel)).ok()?).ok()
}
