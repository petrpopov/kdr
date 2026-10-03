//! Кнопки и события HUD: `WidgetEvent`, `HudAction`, `HudHit`, таблицы кнопок и повторов.

/// The 14 `(base, hot)` pairs `sub_461C70` stores at `this+164+8k` / `this+168+8k`, in the order
/// the index `k = (offset - 168) / 8` gives them. Half of them name the SAME widget twice: only
/// `run`/`sit`/`special`/`use`/`endturn`/`menu` are authored as two rows (a picture and a
/// transparent hit layer over it).
pub const BUTTONS: [(&str, &str); 14] = [
    ("run", "run_hot"),
    ("sit", "sit_hot"),
    ("special", "special_hot"),
    ("use", "use_hot"),
    ("eyes", "eyes"),
    ("roof", "roof"),
    ("journal", "journal"),
    ("endturn", "endturn_hot"),
    ("menu", "menu_hot"),
    ("visibility", "visibility"),
    ("autoshot", "autoshot"),
    ("snapshot", "snapshot"),
    ("aimshot", "aimshot"),
    ("backpack", "backpack"),
];

/// B3: the index `sub_56B350` passes to `sub_466610(gameScreen, 8, 1)` when the in-game menu
/// opens, and `GameForm::on_enter` (`sub_56F9F0`) passes with `0` when it closes.
///
/// ⚠️ Recon marked the pairing "index 8 ↔ the `menu`/`menu_hot` rows" as **[ВЫВ]** — it read the
/// arithmetic (`[gs + 8*idx + 0xA4]`) but not the constructor's fill order
/// This port does not have to guess: [`BUTTONS`] is
/// recovered from that same constructor's offsets, and its slot 8 IS `("menu", "menu_hot")`. So
/// the inference and the port's own table agree, and this constant is the one place that says so.
pub const MENU_BUTTON: usize = 8;

/// The three widgets `sub_4657B0` treats as REPEATABLE — a press lights them, a release acts, and
/// the pointer leaving puts them back. `sub_461C70` keeps them at `this+276/+280/+284`, which is
/// why `sub_4647E0`'s index arithmetic is `+ 4 * j` rather than the pairs' `+ 8 * k`.
pub const REPEATS: [&str; 3] = ["reload", "up_arrow", "down_arrow"];

/// ≙ `Widget+80`, the event code `Dialog::OnChildEvent` leaves on a widget before handing it to the
/// screen — the values `sub_4657B0` switches on.
///
/// ⚠️ **The numbers are the original's; their NAMES are inferred.** Recon looked for the write and
/// did not find it, so what each code means is read off
/// the shape of `sub_4657B0`'s own branches: `2` puts a repeatable button into its pressed picture,
/// `3` clears it and RUNS the action, `4` lights it on approach, `10` puts it back. `5` appears
/// only in the `weapon_icon` arm, beside `2`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WidgetEvent {
    /// The left button went down over the widget.
    Press = 2,
    /// It came back up — this is the one that acts.
    Click = 3,
    /// The pointer arrived.
    Enter = 4,
    /// The second press kind, used by `weapon_icon` alone.
    AltPress = 5,
    /// The pointer left.
    Leave = 10,
}

/// ≙ `GameScreenController::onButton` (`sub_56DEE0`) and `onRepeat` (`sub_56DE20`), plus the three
/// arms `sub_4657B0` resolves by NAME rather than by index.
///
/// One enum for all three because they are one dispatch from the caller's side: a click landed on
/// the HUD and this is what the game must do about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HudAction {
    /// `k = 0`, `sub_56B490`/`sub_56B580` — run ⇄ stand.
    ToggleRun,
    /// `k = 1`, `sub_56B4E0`/`sub_56B580` — crouch ⇄ stand.
    ToggleCrouch,
    /// `k = 2`, `sub_56B700` — the sticky HACK bit, `GameForm+0x28 ^= 4`.
    ToggleHack,
    /// `k = 3`, `sub_56B7B0` — the sticky USE bit.
    ToggleUse,
    /// `k = 4`, `sub_56FF10`.
    ToggleEyes,
    /// `k = 5`, `sub_570080` — the same code the `Home` key runs.
    ToggleRoof,
    /// `k = 6`, `sub_56B2B0`.
    OpenJournal,
    /// `k = 7`, `*(controller+12) = 6` — the session state "the turn is over".
    EndTurn,
    /// `k = 8`, `sub_56B350`.
    OpenMenu,
    /// `k = 9`, `sub_56B670` — переключает липкий бит конусов обзора (`GameForm+40` бит 2).
    ///
    /// Этот бит — из КОНУСНОЙ подсистемы (белые контуры, `sub_547CC0(0, …)`), а
    /// не из слоёв тактических меток; порт моделирует бит полем, конусов пока нет —
    /// ничего не рисует (`GameScene::visibility_zones_sticky`'s doc).
    ToggleVisibility,
    /// `k = 10`, `sub_56B440`.
    SelectAutoshot,
    /// `k = 11`, `sub_56B530`.
    SelectSnapshot,
    /// `k = 12`, `sub_56B3F0`.
    SelectAimshot,
    /// `k = 13`, `sub_56B780` — ⚠️ **this button does NOT open the inventory.**
    ///
    /// [ВЫВ, F5] `sub_56B780` runs the same chain the `B` key runs
    /// `sub_538050` (body → its storage),
    /// `sub_516C40` (getter of the storage's `+72`), `sub_51FC00(!value)` (setter + notification
    /// `0x1F`).
    ///
    /// ⚠️ **The two halves of that sentence carry different evidence.** That the `B` BRANCH runs
    /// exactly those calls and opens no screen is §3.1, disassembled [ДИЗ]. That `sub_56B780` —
    /// the button — is the same chain sits in §3.2, which is headed "Подтверждения из HUD [ВЫВ]",
    /// i.e. Hex-Rays pseudocode. The recon's own words there are "байт-в-байт", but the tag on the
    /// block is [ВЫВ], and this port does not promote it.
    ///
    /// What the flag DOES is pick where the body's ACTIVE item comes from — `sub_516A10`: `!= 1`
    /// reads slot `3` (the hands), `== 1` reads the cursor of
    /// `StrategyDetail::UsualFastAccessStrategy`, which walks group `8` (every slot but `0`).
    /// [ВЫВ] again — §3.2.
    ///
    /// ⛔ **The HUD has no inventory button at all.** `I` (DIK `0x17`, `sub_56B270` →
    /// `sub_550850`) is the one and only way into `InventoryScreen`.
    ToggleFastAccess,
    /// `j = 0`, `sub_56DE20(0)` → `sub_566AD0`.
    Reload,
    /// `j = 2` — [`REPEATS`]`[2]`, `down_arrow` — `sub_56EFF0(hero, 1)`: the PREVIOUS
    /// quick-access item. The `[` key is the same call.
    ///
    /// [ВЫВ, F5] `sub_56DE20` runs this arm only while the same `+72` flag reads `1`
    /// ([`HudAction::ToggleFastAccess`]), so with the hands as the item source both arrows are
    /// dead — which is why [`Hud::sync`] enables the two widgets off that flag and nothing else.
    /// The gate on the two KEYS is `docs/audit/recon-keyboard-bindings.md` §2.2 [ДИЗ]; the gate on
    /// the two WIDGETS is §3.2, and that whole section is Hex-Rays pseudocode [ВЫВ].
    PreviousItem,
    /// `j = 1` — [`REPEATS`]`[1]`, `up_arrow` — `sub_56EFF0(hero, 0)`: the NEXT quick-access item,
    /// under the same gate as [`HudAction::PreviousItem`]. The `]` key is the same call.
    NextItem,
    /// `weapon_icon`, `sub_56E1A0` — the description screen for the item in hand.
    DescribeWeapon,
    /// `message_up` (the UPPER zone of the right-hand column), then `message_control->SetState(2)`
    /// — `sub_4657B0` inline-`sub_464BA0`: the pane's extent target walks one half-step towards
    /// FULLY DRAWN. The same call serves `Num +` (`sub_56A420`, DIK `0x4E`).
    ExpandMessages,
    /// `message_down` (the LOWER zone), then `message_control->SetState(1)` — inline
    /// `sub_4647A0`: one half-step towards SUNK. The same call serves `Num −` (DIK `0x4A`).
    CollapseMessages,
    /// `message_scroll_up` on the pane's own left-hand column, then
    /// `message_scroll->SetState(2)` — `sub_465BD0` scrolls the textbox ONE line up (slot `+220`,
    /// step `1`; code `4` repeats it under a resting cursor).
    ScrollMessagesUp,
    /// `message_scroll_down`, then `message_scroll->SetState(1)` — one line down, the same way.
    ScrollMessagesDown,
    /// A person monitor was clicked: `sub_56E140(idx, mode)` with mode `1`.
    SelectSquadMember(usize),
    /// Правка аудита §D п.22: ОТПУСКАНИЕ ПКМ над панелью бойца — `sub_4654D0` даёт код `2`
    /// (`dword_70DA64` = отпускание ПКМ), а `sub_56E0A0` case 2 открывает `sub_550850` —
    /// ИНВЕНТАРЬ ЭТОГО бойца, тот же экран, что клавиша `I` у выделенного. У `vehiclemonitor`
    /// (`sub_56E140`) случая 2 нет — там ПКМ ничего не делает, и этот экшен для него не
    /// рождается.
    OpenInventoryOf(usize),
}

/// A hit somewhere on the HUD.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HudHit {
    /// A widget of `GameScreen` itself.
    Widget(String),
    /// The i-th person monitor.
    Monitor(usize),
    /// W5c: i-я панель `VehicleMonitor` — строка взломанного робота №i списка
    /// (`hack_vehicle_roster`); клик/двойной клик идут по словарю значка техники
    /// (`sub_465730`: код 2 → выделить, код 8 → камера).
    VehicleMonitor(usize),
    /// Anywhere on the message window.
    MessageWindow,
}

/// ≙ `GameScreenController::onButton`'s switch (`sub_56DEE0`, `0x56DEE0`).
#[must_use]
pub fn button_action(button: usize) -> Option<HudAction> {
    Some(match button {
        0 => HudAction::ToggleRun,
        1 => HudAction::ToggleCrouch,
        2 => HudAction::ToggleHack,
        3 => HudAction::ToggleUse,
        4 => HudAction::ToggleEyes,
        5 => HudAction::ToggleRoof,
        6 => HudAction::OpenJournal,
        7 => HudAction::EndTurn,
        8 => HudAction::OpenMenu,
        9 => HudAction::ToggleVisibility,
        10 => HudAction::SelectAutoshot,
        11 => HudAction::SelectSnapshot,
        12 => HudAction::SelectAimshot,
        13 => HudAction::ToggleFastAccess,
        _ => return None,
    })
}

/// ≙ `GameScreenController::onRepeat` (`sub_56DE20`, `0x56DE20`): `0` reload, `1`/`2` the
/// QUICK-ACCESS cursor (F5 — not "the item in hand"; the hands are what the flag switches AWAY
/// from, see [`HudAction::ToggleFastAccess`]).
///
/// ⚠️ **`1` is NEXT and `2` is PREVIOUS, and the two recon passes disagree about it.**
///
/// * `docs/audit/recon-keyboard-bindings.md` quotes the case→argument mapping out of `sub_56DE20`
///   itself — §3.2: "case 1 → `sub_56EFF0(e,0)`, case 2 → `sub_56EFF0(e,1)`" — and §2.2 pairs the
///   keys with the same arguments and the opposite widget numbers ("`[` … `sub_56EFF0(e,1)`; дубль
///   виджета 2", "`]` … `sub_56EFF0(e,0)`; дубль виджета 1"). Two independent statements, one
///   answer: `1 = next`, `2 = previous`.
/// * `docs/audit/m8/recon-screens.md` §5.3 instead writes "`[` … (= HUD `up_arrow`)" — i.e.
///   `1 = previous` — but shows NO case→argument evidence for it, and reads like the natural
///   assumption that the up arrow means "back".
///
/// This port follows the first, because it is the only one of the two that quotes the mapping it
/// asserts. Both are [ВЫВ] (Hex-Rays), so this is a reading, not a measurement, and the losing
/// side is written down here rather than deleted. [`REPEATS`]' own order is not in doubt:
/// `recon-screens.md` line 250 has the constructor's fields as `276=reload`, `280=up_arrow`,
/// `284=down_arrow`.
#[must_use]
pub fn repeat_action(repeat: usize) -> Option<HudAction> {
    Some(match repeat {
        0 => HudAction::Reload,
        1 => HudAction::NextItem,
        2 => HudAction::PreviousItem,
        _ => return None,
    })
}
