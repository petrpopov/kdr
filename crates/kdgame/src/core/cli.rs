//! Command-line parsing → `LaunchOptions`.
//!
//! ⭐ Аудит §B (docs/archive/audit/2026-09-28-port-vs-original-audit.md): в стоковом 1.64
//! CLI-флаги МЕРТВЫ — `sub_43D2D0` = `xor al,al; ret` [ДИЗ 0x43D2D0], любой вопрос «есть ли
//! флаг?» получает от оригинала «нет»: всегда играются все ролики и всегда открывается меню.
//! «Оживлённые» `-nointro`/`-nofilms`/`-fs`/`-level`/`-load`/`-config`/`-console` —
//! ОСОЗНАННОЕ УДОБСТВО ПОРТА, а не верность оригиналу (решение владельца 2026-09-28:
//! поведение оставляем как есть); `-windowed` в оригинале не существует вовсе. Значимые
//! флаги (`-level`/`-load`/`-config`) берут следующий токен. Неизвестные аргументы
//! игнорируются.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LaunchOptions {
    pub no_intro: bool,
    pub no_films: bool,
    pub fullscreen: Option<bool>, // -fs → Some(true), -windowed → Some(false), else None (use cfg)
    pub level: Option<String>,
    pub load: Option<String>,
    pub config: Option<String>,
    pub console: bool,
    /// `-pose x,y,z,yawDeg,pitchDeg` — pins the level camera to an exact pose.
    ///
    /// NOT a flag of the original. It exists so a frame of the port can be reproduced exactly,
    /// which is what comparing against a screenshot of the original requires: without it the only
    /// way to line the two up is to fly the free camera by hand to "about the same place", and a
    /// whole round of window-brightness analysis was wasted on measuring different surfaces in the
    /// two images. Held as raw numbers rather than a `level::camera::CameraPose` to keep `core`
    /// independent of `level`; degrees, because that is what a human types.
    pub pose: Option<[f32; 5]>,
    /// `-entry N` — starts the level camera aimed at crossing-point slot `N` (1..=8) instead of
    /// the default whole-level overview.
    ///
    /// NOT a flag of the original, and NOT `entry_N` from `Scripts/levels.txt` (that names a
    /// *level*, this names a *slot*). It exists so a crossing point can be inspected directly:
    /// without it, reaching one means walking the whole level as the original party would, which
    /// defeats the point of a debug flag. `u8` because a slot is a 1-based `.grid` `Joint` bitmask
    /// position (`logic::transitions::CrossingPoints`), which is 8 wide in every shipped map;
    /// there is no level with a ninth slot to bound this against, so the range is asserted here
    /// rather than imported from `logic`, keeping `core` independent of it the same way `pose`
    /// keeps it independent of `level`. `-pose` wins if both are given, since it is the flag that
    /// guarantees an exact reproducible frame.
    pub entry: Option<u8>,
    /// `-phase N` — the campaign phase to start the level in.
    ///
    /// NOT a flag of the original. Parsed and carried through to the level scene so it is not
    /// silently dropped, but M3 has no consumer for it: campaign phases (`context(level, phase)`,
    /// `PhaseAct`) are M9 work (see `docs/roadmap.md`). `u32` because nothing in the shipped data
    /// bounds a phase number the way a crossing-point slot is bounded, so no range is enforced.
    pub phase: Option<u32>,
    /// `-possess-any` — the M5.4 debug flag the 2026-08-01 overlapping-characters investigation
    /// asked for: lets the tactical cursor select ANY placed body (`team != "player"` included),
    /// not just squad members. NOT a flag of the original — `sub_56ED30`/`SelectCursorMgr::test`
    /// gate selection on `team == 4` (PLAYER) unconditionally; this flag is exactly what removes
    /// those two checks (`crate::logic::squad::can_select`'s own doc). Also toggleable live with
    /// `KeyP` (`level::scene::GameScene::on_event`), so a session does not have to restart with
    /// the flag just to inspect one more body — this only sets the STARTING state.
    pub possess_any: bool,
    /// `-give <sys_name>` -- deferred out of M4 into M5.7. Names an item `sys_name` (a
    /// `weapons.txt`/`grenades.txt`/`equipment.txt` row, e.g. `mag31`), NOT an `item_sets.txt`
    /// set name -- unlike a spawn table's `hands` cell, this is the bare item the population
    /// resolver itself already knows how to look up directly
    /// (`crate::logic::hold::resolve_holdable`'s own doc explains the difference, and why the
    /// three tables are tried in turn instead of asked which one owns the name).
    ///
    /// NOT a flag of the original — kdgame.exe has nothing like it. It exists so every one of
    /// the 49 shipped weapon models can be toured in a single launch instead of hunted for one
    /// campaign level at a time: every body a level ALREADY arms gets this item in its hands
    /// instead of whatever its spawn table named, so a level with a variety of armed NPCs
    /// becomes a gallery of one weapon.
    ///
    /// ⛔ 2026-08-13: и в ИНВЕНТАРЬ тоже, в `Group::Hands`, а не только в модель — до этой правки
    /// `-give fiery_grenade` давал гранату в руке на экране и `body 0 holds no grenade` на
    /// бросок. Так что флаг годен для проверки боя руками, с одной оговоркой: выданное оружие
    /// ПУСТОЕ (`crate::logic::carried::Carried::from_kind`). Bodies with empty hands are left
    /// alone — see
    /// `crate::level::scene::DebugOptions::give`'s own doc for exactly which bodies that is and
    /// why. An unresolvable name is diagnosed (not silently ignored) and the level loads with
    /// every body's original weapon, same as if the flag had not been given at all.
    pub give: Option<String>,
    /// `-sandbox` -- M7.0d: pins the level OUT of combat mode for the whole session, so a body can
    /// be driven around and (once M7 wires shooting to a key) fired repeatedly without the turn
    /// structure getting in the way.
    ///
    /// NOT a flag of the original, but NOT an invented game state either: out-of-combat is a mode
    /// the engine really has. `sub_5C3800` returns "MP accounting off", `sub_557150` keeps the turn
    /// with side 4 instead of passing it, and this port already models both
    /// (`level::scene::GameScene::combat_mode`). The flag only takes the decision away from vision
    /// and pins the answer, exactly as `GameScene::debug_pin_combat_mode` already lets a test do --
    /// it does not add a rule the engine lacks.
    ///
    /// Deliberately a PIN and not a toggle: an experiment that wants three hundred shots must not
    /// have the mode flip under it the moment an enemy walks into view.
    pub sandbox: bool,
    /// `-seedanger N` -- KDR-46: pin the MUSIC player's danger input (`sub_50E110`'s sum of
    /// `danger_points` over the enemies the squad sees) to a fixed number for the session.
    ///
    /// NOT a flag of the original and NOT an invented game state either: the sum is a real
    /// input the engine really computes (see `crate::logic::music`). Live measurement requires
    /// walking a soldier into an enemy's line of sight, which a headless capture cannot
    /// choreograph; the flag takes that measurement away from vision and pins the answer --
    /// exactly what `-sandbox` does for the combat flag. `0` is a legitimate pin (an empty
    /// sight picture), `110` is Loris's shipped weight on `h_house`.
    pub seen_danger: Option<i32>,
    /// `-rngseed N` — ⚠️ отладочный шов ПОРТА: подменить посев генератора часами известным
    /// числом, чтобы запуск можно было ПОВТОРИТЬ.
    ///
    /// У движка такого флага нет и быть не может: целочисленный поток он сеет `time64(NULL)` в
    /// таблице статической инициализации (`crate::logic::rng`'s module doc), то есть каждый
    /// запуск игры даёт другую расстановку. Флаг нужен снимкам, проверкам и разбору жалоб —
    /// всему, что должно повториться дважды подряд. Равен переменной окружения
    /// [`crate::logic::rng::SEED_ENV`], и флаг выигрывает у неё.
    pub rng_seed: Option<u32>,
    /// `-autoturn` -- M8.3: end the player's turn automatically the moment it begins, so a run
    /// with no keyboard shows the AI sides playing theirs.
    ///
    /// Purely a DEBUG seam, like `-sandbox` and `-possess-any` next to it: the milestone's whole
    /// visible result is that AI bodies now walk and turn on screen at normal speed, and there was
    /// no way to watch that without holding `N` by hand.
    pub autoturn: bool,
    /// `-freelook` -- let the mouse grab and spin the camera (the scene's M2 inspection mode), and
    /// make `T` toggle it.
    ///
    /// **Off by default, and that default is the fix for a live defect** (user report,
    /// 2026-08-11): the scene used to start in free-look, so the first left click span the view
    /// instead of selecting a soldier, and nothing said `T` was the way out. The original engine
    /// has no free-look at all -- its camera cannot be aimed with the mouse -- so this is purely a
    /// debug seam for inspecting geometry, on the same standing as `-possess-any`.
    pub free_look: bool,
    /// `-path-preview` — draw the route to the hex under the CURSOR in the grey `path_grid` layer,
    /// before any order is given.
    ///
    /// **Off by default, and that default is the fix for a live defect** (owner's report,
    /// 2026-08-15: «серый путь остаётся после снятия выделения»). The original has no hover preview
    /// at all: layer `0` belongs to `PathShowDrv` alone, which is built by `sub_5AD870` under
    /// `test bl,0x10` (`0x5AD99C`) and therefore only ever exists alongside a `MoveActivity` —
    /// `docs/audit/recon-path-preview.md` walks the whole chain. So the port used to draw something
    /// the engine never draws, and to leave it on screen after the selection was dropped, because
    /// the overlay anchor simply fell back to the squad.
    ///
    /// It is kept as a flag rather than deleted on the owner's own direction — «если выдумка — не
    /// удалять, а сделать дополнительной опцией» — because previewing a route is genuinely useful
    /// while inspecting pathfinding. Purely a DEBUG seam, on the same standing as `-freelook` and
    /// `-possess-any`.
    ///
    /// ⛔ Deliberately NOT a `system.cfg`/registry key: `sub_4908A0` writes 56 defaults and this is
    /// not one of them (`crate::core::config`'s own registry reproduces that list), so an invented
    /// key there would be a lie about the shipped data. `game.mark_path` — the key that DOES exist
    /// (index `0`, default `1`, [ДИЗ] `0x490AC4`) — governs whether layer `0` is drawn at all, and
    /// is a separate question from what fills it.
    pub path_preview: bool,
    /// `-scenario <путь>` — файл сценария для headless-прогонщика (`kdr-harness`,
    /// крейт `kdr-harness` в workspace). NOT a flag of the original.
    ///
    /// ⛔ Оконный запуск (`shell::app::run`) этот флаг НЕ читает: он разобран и перенесён
    /// ради полноты CLI, а потребляет его только harness — свой цикл вместо winit.
    /// Сам парсер живёт в harness-крейте; здесь только «был ли назван файл».
    pub scenario: Option<String>,
    /// `-headless` — работать без окна. Заполняется harness'ом сам при прогоне сценария
    /// (и принимается прямо из argv для симметрии с остальными флагами). Оконный запуск
    /// флаг игнорирует — ровно как `-pose` и `-entry`, которые живут для отдельных
    /// инструментов. NOT a flag of the original.
    pub headless: bool,
    /// `-notriggers` — заменить кампанию пустой (`PolRuntime::from_sources(Vec::new())`):
    /// ни триггеров, ни квестов, ни вступительных сцен — уровень живёт без сюжета.
    ///
    /// NOT a flag of the original, и оконный запуск его не читает: потребляет его
    /// harness ([`kdr_harness`]'ов `Host::boot`), для которого «живой бой без катсцен» —
    /// легитимный стенд. Мотивация (KDR-113): вступительная цепочка h_house держит очередь
    /// актов и заканчивается `level(china_town)`, так что скриптовая засада Лорис и вообще
    /// ход ИИ на свежем запуске не доигрываются — проверке стрельбы нужен уровень без
    /// сюжетной обвязки, а не пустая карта.
    pub no_triggers: bool,
}

impl LaunchOptions {
    /// Parse from an iterator of argument strings (excluding argv[0]).
    pub fn from_args<I: IntoIterator<Item = String>>(args: I) -> Self {
        let args: Vec<String> = args.into_iter().collect();
        let mut o = LaunchOptions::default();
        let mut i = 0;
        while i < args.len() {
            let take_value = |i: &mut usize| -> Option<String> {
                let v = args.get(*i + 1).cloned();
                if v.is_some() {
                    *i += 1;
                }
                v
            };
            match args[i].as_str() {
                "-nointro" => o.no_intro = true,
                "-nofilms" => o.no_films = true,
                "-fs" => o.fullscreen = Some(true),
                "-windowed" => o.fullscreen = Some(false),
                "-console" => o.console = true,
                "-level" => o.level = take_value(&mut i),
                "-load" => o.load = take_value(&mut i),
                "-config" => o.config = take_value(&mut i),
                "-pose" => o.pose = take_value(&mut i).as_deref().and_then(parse_pose),
                "-entry" => o.entry = take_value(&mut i).as_deref().and_then(parse_entry),
                "-phase" => o.phase = take_value(&mut i).as_deref().and_then(parse_phase),
                "-possess-any" => o.possess_any = true,
                "-give" => o.give = take_value(&mut i),
                "-sandbox" => o.sandbox = true,
                "-seedanger" => {
                    o.seen_danger = take_value(&mut i)
                        .as_deref()
                        .and_then(|v| v.trim().parse().ok());
                }
                "-rngseed" => {
                    o.rng_seed = take_value(&mut i)
                        .as_deref()
                        .and_then(|v| v.trim().parse().ok());
                }
                "-autoturn" => o.autoturn = true,
                "-freelook" => o.free_look = true,
                "-path-preview" => o.path_preview = true,
                "-scenario" => o.scenario = take_value(&mut i),
                "-headless" => o.headless = true,
                "-notriggers" => o.no_triggers = true,
                _ => {}
            }
            i += 1;
        }
        o
    }

    /// Convenience for `main`: parse the process args (skipping argv[0]).
    pub fn from_env() -> Self {
        Self::from_args(std::env::args().skip(1))
    }
}

/// `x,y,z,yawDeg,pitchDeg` → five finite numbers, or nothing.
///
/// All-or-nothing on purpose: a pose that is silently half-applied would defeat the flag's only
/// job, which is that two runs framed the same way really are framed the same way.
fn parse_pose(spec: &str) -> Option<[f32; 5]> {
    let mut out = [0.0_f32; 5];
    let mut count = 0usize;
    for field in spec.split(',') {
        let value: f32 = field.trim().parse().ok()?;
        if !value.is_finite() {
            return None;
        }
        *out.get_mut(count)? = value;
        count += 1;
    }
    (count == 5).then_some(out)
}

/// `-entry N` → a crossing-point slot 1..=8, or nothing.
///
/// All-or-nothing like `parse_pose`: a slot number the shipped `.grid` format cannot express is
/// not a nearby *different* slot, it is not a slot at all, so refusing it outright beats clamping
/// or defaulting to a slot the caller never asked for.
fn parse_entry(spec: &str) -> Option<u8> {
    let value: u8 = spec.trim().parse().ok()?;
    (1..=8).contains(&value).then_some(value)
}

/// `-phase N` → a campaign phase number, or nothing. No range check: unlike a crossing-point
/// slot, nothing in the shipped data bounds how many phases a campaign can have.
fn parse_phase(spec: &str) -> Option<u32> {
    spec.trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn parse(args: &[&str]) -> LaunchOptions {
        LaunchOptions::from_args(args.iter().map(|s| s.to_string()))
    }
    #[test]
    fn defaults_are_empty() {
        let o = parse(&[]);
        assert!(!o.no_intro && !o.no_films && !o.console);
        assert_eq!(o.fullscreen, None);
        assert_eq!(o.level, None);
        assert_eq!(o.load, None);
        assert_eq!(o.config, None);
        assert_eq!(o.entry, None);
        assert_eq!(o.phase, None);
        assert_eq!(o.give, None);
    }
    #[test]
    fn native_flags() {
        let o = parse(&["-nointro", "-nofilms", "-fs"]);
        assert!(o.no_intro && o.no_films);
        assert_eq!(o.fullscreen, Some(true));
    }
    #[test]
    fn windowed_overrides_fs_to_false() {
        assert_eq!(parse(&["-windowed"]).fullscreen, Some(false));
    }
    #[test]
    fn value_flags_take_next_token() {
        let o = parse(&["-level", "h_house", "-load", "save3", "-config", "dev"]);
        assert_eq!(o.level.as_deref(), Some("h_house"));
        assert_eq!(o.load.as_deref(), Some("save3"));
        assert_eq!(o.config.as_deref(), Some("dev"));
    }
    #[test]
    fn value_flag_without_value_is_none() {
        assert_eq!(parse(&["-level"]).level, None);
    }
    #[test]
    fn console_flag() {
        assert!(parse(&["-console"]).console);
    }
    #[test]
    fn unknown_flags_ignored() {
        let o = parse(&["-nointro", "--weird", "junk"]);
        assert!(o.no_intro);
    }

    #[test]
    fn possess_any_defaults_off_and_is_a_bare_presence_flag() {
        assert!(!parse(&[]).possess_any);
        assert!(parse(&["-possess-any"]).possess_any);
        // `-sandbox` is off unless asked for, and asking for it does not disturb its neighbours.
        assert!(!parse(&["-level", "h_house"]).sandbox);
        assert!(parse(&["-sandbox"]).sandbox);
        // ...and the same for `-autoturn`, including that the two are independent of each other.
        assert!(!parse(&["-level", "h_house"]).autoturn);
        assert!(parse(&["-autoturn"]).autoturn);
        assert!(!parse(&["-autoturn"]).sandbox);
        assert!(!parse(&["-sandbox"]).autoturn);
        assert!(parse(&["-sandbox", "-possess-any"]).possess_any);
        assert_eq!(
            parse(&["-sandbox", "-give", "mag31"]).give.as_deref(),
            Some("mag31"),
            "a valueless flag must not swallow the next argument"
        );
        assert!(parse(&["-level", "h_house", "-possess-any"]).possess_any);
    }

    /// `-path-preview` is a bare presence flag like its neighbours, it is OFF unless asked for
    /// (that default is what matches the original — see the field's own doc), and it neither
    /// swallows the next argument nor disturbs the flags either side of it.
    #[test]
    fn path_preview_defaults_off_and_is_a_bare_presence_flag() {
        assert!(!parse(&[]).path_preview);
        assert!(!parse(&["-level", "h_house"]).path_preview);
        assert!(parse(&["-path-preview"]).path_preview);
        assert!(parse(&["-path-preview", "-freelook"]).free_look);
        assert!(parse(&["-freelook"]).free_look && !parse(&["-freelook"]).path_preview);
        assert_eq!(
            parse(&["-path-preview", "-give", "mag31"]).give.as_deref(),
            Some("mag31"),
            "a valueless flag must not swallow the next argument"
        );
        assert_eq!(
            parse(&["-path-preview", "-level", "radar"])
                .level
                .as_deref(),
            Some("radar")
        );
    }

    #[test]
    fn pose_takes_five_comma_separated_numbers() {
        let o = parse(&["-pose", "20,36,6.5,0,-3"]);
        assert_eq!(o.pose, Some([20.0, 36.0, 6.5, 0.0, -3.0]));
    }

    #[test]
    fn pose_tolerates_spaces_around_the_numbers() {
        assert_eq!(
            parse(&["-pose", " 1 , 2 , 3 , 4 , 5 "]).pose,
            Some([1.0, 2.0, 3.0, 4.0, 5.0])
        );
    }

    /// A malformed pose must not silently become a *different* pose: the whole point of the flag is
    /// that a frame is reproducible, so anything but five finite numbers is refused outright.
    #[test]
    fn a_malformed_pose_is_refused_rather_than_partially_applied() {
        for spec in [
            "1,2,3",         // too few
            "1,2,3,4,5,6",   // too many
            "1,2,three,4,5", // not a number
            "1,2,3,4,nan",   // not finite
            "1,2,3,4,inf",   // not finite
            "",              // empty
        ] {
            assert_eq!(parse(&["-pose", spec]).pose, None, "{spec:?}");
        }
        assert_eq!(parse(&["-pose"]).pose, None);
    }

    #[test]
    fn entry_takes_a_slot_in_range() {
        assert_eq!(parse(&["-entry", "1"]).entry, Some(1));
        assert_eq!(parse(&["-entry", "8"]).entry, Some(8));
        assert_eq!(parse(&["-entry", "4"]).entry, Some(4));
    }

    /// Out-of-range or non-numeric input must not become a different, nearby entry point: the
    /// whole point of the flag is to name one exact crossing-point slot.
    #[test]
    fn entry_rejects_anything_outside_the_slot_range() {
        for spec in [
            "0",   // below the range
            "9",   // above the widest shipped Joint bitmask
            "-1",  // negative
            "1.5", // not an integer
            "one", // not a number
            "",    // empty
        ] {
            assert_eq!(parse(&["-entry", spec]).entry, None, "{spec:?}");
        }
        assert_eq!(parse(&["-entry"]).entry, None);
    }

    #[test]
    fn phase_takes_a_number() {
        assert_eq!(parse(&["-phase", "3"]).phase, Some(3));
        assert_eq!(parse(&["-phase", "0"]).phase, Some(0));
    }

    #[test]
    fn phase_rejects_non_numeric_input() {
        for spec in ["three", "-1", "1.5", ""] {
            assert_eq!(parse(&["-phase", spec]).phase, None, "{spec:?}");
        }
        assert_eq!(parse(&["-phase"]).phase, None);
    }

    #[test]
    fn give_takes_a_value() {
        assert_eq!(parse(&["-give", "mag31"]).give.as_deref(), Some("mag31"));
    }

    #[test]
    fn give_without_a_value_is_none() {
        assert_eq!(parse(&["-give"]).give, None);
    }

    #[test]
    fn entry_and_phase_coexist_with_pose_and_each_other() {
        let o = parse(&["-level", "h_house", "-entry", "2", "-phase", "5"]);
        assert_eq!(o.entry, Some(2));
        assert_eq!(o.phase, Some(5));
    }

    /// `-scenario`/`-headless` — флаги headless-прогонщика: разбираются здесь, чтобы
    /// harness мог переиспользовать [`LaunchOptions`] как есть, а оконный запуск их
    /// молча пропускает (как и любой неизвестный флаг оригинала).
    #[test]
    fn scenario_and_headless_are_carried_for_the_harness() {
        assert_eq!(
            parse(&["-scenario", "s.kdr"]).scenario.as_deref(),
            Some("s.kdr")
        );
        assert_eq!(parse(&["-scenario"]).scenario, None);
        assert!(!parse(&[]).headless);
        assert!(parse(&["-headless"]).headless);
        assert!(
            !parse(&["-headless"]).sandbox,
            "флаг не должен задевать соседей"
        );
    }
}
