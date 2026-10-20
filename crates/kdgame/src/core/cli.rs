//! Разбор командной строки в `LaunchOptions`.
//!
//! Аудит §B: в стоковом 1.64 CLI-флаги МЕРТВЫ — `sub_43D2D0` = `xor al,al; ret` {ДИЗ 0x43D2D0}, любой вопрос «есть ли флаг?» получает от оригинала «нет»: всегда играются все ролики и всегда открывается меню. «Оживлённые» `-nointro`/`-nofilms`/`-fs`/`-level`/`-load`/`-config`/`-console` — ОСОЗНАННОЕ УДОБСТВО ПОРТА, а не верность оригиналу (решение владельца); `-windowed` в оригинале нет вовсе. Значимые флаги (`-level`/`-load`/`-config`) берут следующий токен; неизвестные аргументы игнорируются.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LaunchOptions {
    pub no_intro: bool,
    pub no_films: bool,
    pub fullscreen: Option<bool>, // -fs → Some(true), -windowed → Some(false), else None (use cfg)
    pub level: Option<String>,
    pub load: Option<String>,
    pub config: Option<String>,
    pub console: bool,
    /// `-nolog` — не писать лог в файл `kdrport_logs/kdrport_<дата>_<время>.log` ([`crate::core::logging`]). НЕ флаг оригинала; то же делает `port.log.enabled "0"` в `system.cfg`.
    pub no_log: bool,
    /// `-pose x,y,z,yawDeg,pitchDeg` — фиксирует камеру уровня в точной позе. НЕ флаг оригинала: нужен, чтобы кадр порта воспроизводился точно (сравнение со скриншотом оригинала): без него совместить два кадра можно только летая свободной камерой «примерно туда же», и целый раунд анализа яркости окна ушёл на измерение РАЗНЫХ поверхностей. Сырые числа, а не `level::camera::CameraPose`, чтобы `core` не зависел от `level`; градусы — потому что их набирает человек.
    pub pose: Option<[f32; 5]>,
    /// `-entry N` — стартует камеру уровня, нацеленную на слот точки перехода `N` (1..=8), вместо обзора всего уровня по умолчанию. НЕ флаг оригинала и НЕ `entry_N` из `Scripts/levels.txt` (тот называет *уровень*, этот — *слот*). Нужен, чтобы осмотреть точку перехода напрямую, а не идти весь уровень, как оригинальный отряд. `u8`: слот — 1-based позиция битовой маски `Joint` в `.grid` (`logic::transitions::CrossingPoints`), на всех шипнутых картах ширина 8, девятого слота нет, поэтому диапазон утверждается здесь, а не импортируется из `logic` (`core` не зависит от него, как от `level` у `pose`). `-pose` побеждает, если даны оба: он гарантирует точный воспроизводимый кадр.
    pub entry: Option<u8>,
    /// `-phase N` — фаза кампании, в которой стартует уровень. НЕ флаг оригинала. Разбирается и доносится до сцены уровня, чтобы не терялся молча, но потребителя пока нет: фазы кампании (`context(level, phase)`, `PhaseAct`) — работа скриптового движка. `u32`: в шипнутых данных ничто не ограничивает номер фазы, как слот перехода, поэтому диапазон не проверяется.
    pub phase: Option<u32>,
    /// `-possess-any` — отладочный флаг M5.4: тактический курсор выбирает ЛЮБОЕ расставленное тело (включая `team != "player"`), а не только отряд. НЕ флаг оригинала: `sub_56ED30`/`SelectCursorMgr::test` безусловно гейтят выбор по `team == 4` (PLAYER); флаг и снимает эти две проверки (`crate::logic::squad::can_select`). Переключается и вживую `KeyP` (`level::scene::GameScene::on_event`), чтобы осмотр ещё одного тела не требовал перезапуска; здесь задаётся только СТАРТОВОЕ состояние.
    pub possess_any: bool,
    /// `-give <sys_name>` — имя предмета `sys_name` (строка `weapons.txt`/`grenades.txt`/`equipment.txt`, например `mag31`), НЕ имя набора из `item_sets.txt`: в отличие от ячейки `hands` таблицы спавна, это голый предмет, который резолвер населения умеет искать напрямую (`crate::logic::hold::resolve_holdable` объясняет разницу и почему три таблицы пробуются по очереди, а не спрашивается владелец имени).
    ///
    /// НЕ флаг оригинала — у kdgame.exe такого нет. Нужен, чтобы осмотреть все 49 шипнутых моделей оружия за один запуск, а не искать по одному на уровне кампании: каждое УЖЕ вооружённое уровнем тело получает этот предмет в руки вместо названного его таблицей спавна.
    ///
    /// Предмет выдаётся и в ИНВЕНТАРЬ, в `Group::Hands`, а не только в модель: прежний `-give fiery_grenade` давал гранату в руке на экране и `body 0 holds no grenade` на бросок. Флаг годен для проверки боя руками, с оговоркой: выданное оружие ПУСТОЕ (`crate::logic::carried::Carried::from_kind`). Тела с пустыми руками не трогаются (какие именно и почему — `crate::level::scene::DebugOptions::give`). Не разрешённое имя диагностируется (не игнорируется молча), уровень грузится с оригинальным оружием каждого тела, как без флага.
    pub give: Option<String>,
    /// `-sandbox` — закрепляет уровень ВНЕ боевого режима на всю сессию, чтобы тело можно было водить и (когда стрельба привязана к клавише) стрелять многократно без структуры ходов. НЕ флаг оригинала, но и не выдуманное состояние: вне боя — настоящий режим движка (`sub_5C3800` возвращает «учёт ОД выключен», `sub_557150` оставляет ход за стороной 4, а не передаёт), порт уже моделирует оба (`level::scene::GameScene::combat_mode`). Флаг только отнимает решение у видимости и закрепляет ответ, как `GameScene::debug_pin_combat_mode` для теста, — правила, которого у движка нет, не добавляет. Именно PIN, а не переключатель: эксперимент на триста выстрелов не должен терять режим, когда враг входит в поле зрения.
    pub sandbox: bool,
    /// `-seedanger N` — закрепляет на сессию вход «опасность» МУЗЫКАЛЬНОГО плеера (`sub_50E110`: сумма `danger_points` по врагам, которых видит отряд). НЕ флаг оригинала и не выдуманное состояние: сумма — настоящий вход, который движок считает (`crate::logic::music`). Живой замер требует вести бойца в линию видимости врага, чего headless-капчур не может срежиссировать; флаг отнимает замер у видимости и закрепляет ответ (как `-sandbox` для боя). `0` — законный pin (пустая картина видимости), `110` — шипнутый вес Лорис на `h_house`.
    pub seen_danger: Option<i32>,
    /// `-rngseed N` — отладочный шов ПОРТА: подменить посев генератора часами известным числом, чтобы запуск можно было ПОВТОРИТЬ. У движка такого флага нет и быть не может: целочисленный поток он сеет `time64(NULL)` в таблице статической инициализации (`crate::logic::rng`), то есть каждый запуск даёт другую расстановку. Нужен снимкам, проверкам и разбору жалоб — всему, что обязано повториться дважды подряд. Равен переменной окружения [`crate::logic::rng::SEED_ENV`], флаг выигрывает.
    pub rng_seed: Option<u32>,
    /// `-autoturn` — завершать ход игрока автоматически в момент его начала, чтобы запуск без клавиатуры показывал ход сторон ИИ. Чисто ОТЛАДОЧНЫЙ шов, как `-sandbox` и `-possess-any`: весь видимый результат этапа — тела ИИ ходят и поворачиваются на экране с нормальной скоростью, а смотреть это можно было, только вручную держа `N`.
    pub autoturn: bool,
    /// `-freelook` — мышь захватывает и вращает камеру (режим осмотра сцены), `T` его переключает. По умолчанию ВЫКЛ, и умолчание — починка живого дефекта (отчёт пользователя): сцена стартовала в free-look, первый левый клик вращал вид вместо выбора бойца, а о `T` как выходе ничто не говорило. У оригинала free-look нет вовсе (камеру нельзя навести мышью), это чисто отладочный шов осмотра геометрии, на одном уровне с `-possess-any`.
    pub free_look: bool,
    /// `-path-preview` — рисовать маршрут до гекса под КУРСОРОМ серым слоем `path_grid` до любого приказа. По умолчанию ВЫКЛ, и умолчание — починка живого дефекта (отчёт владельца, «серый путь остаётся после снятия выделения»): у оригинала превью по наведению нет вовсе — слой `0` принадлежит одному `PathShowDrv`, который строит `sub_5AD870` под `test bl,0x10` (`0x5AD99C`) и потому существует только вместе с `MoveActivity` (вся цепочка). Порт рисовал то, чего движок не рисует, и оставлял на экране после снятия выделения, потому что якорь накладки падал обратно на отряд.
    ///
    /// Оставлен флагом, а не удалён, по прямому указанию владельца — «если выдумка — не удалять, а сделать дополнительной опцией»: превью маршрута полезно при осмотре поиска пути. Чисто ОТЛАДОЧНЫЙ шов, как `-freelook` и `-possess-any`.
    ///
    /// Намеренно НЕ ключ `system.cfg`/реестра: `sub_4908A0` пишет 56 умолчаний, этого среди них нет (реестр `crate::core::config` воспроизводит этот список), выдуманный там ключ врал бы о шипнутых данных. `game.mark_path` — ключ, который СУЩЕСТВУЕТ (индекс `0`, умолчание `1`, {ДИЗ} `0x490AC4`) — решает, рисуется ли слой `0` вообще, и это отдельный вопрос от того, чем он заполняется.
    pub path_preview: bool,
    /// `-scenario <путь>` — файл сценария для headless-прогонщика (`kdr-harness`). НЕ флаг оригинала. Оконный запуск (`shell::app::run`) его НЕ читает: разобран и перенесён ради полноты CLI, потребляет только harness со своим циклом вместо winit; сам парсер — в harness-крейте, здесь только «назван ли файл».
    pub scenario: Option<String>,
    /// `-headless` — работать без окна. Заполняется harness'ом при прогоне сценария (и принимается из argv для симметрии). Оконный запуск флаг игнорирует — как `-pose` и `-entry`, живущие для отдельных инструментов. НЕ флаг оригинала.
    pub headless: bool,
    /// `-notriggers` — заменить кампанию пустой (`PolRuntime::from_sources(Vec::new())`): ни триггеров, ни квестов, ни вступительных сцен — уровень живёт без сюжета. НЕ флаг оригинала. Оконный запуск ставит пустую кампанию вместо `Scripts/acts/` (`logic::pol::runtime::init_empty`); «живой бой без катсцен» — легитимный стенд. Вступительная цепочка h_house держит очередь актов и кончается `level(china_town)`, поэтому скриптовая засада Лорис и вообще ход ИИ на свежем запуске не доигрываются; проверке стрельбы нужен уровень без сюжетной обвязки, а не пустая карта.
    pub no_triggers: bool,
    /// `-debugport N` — отладочный порт на `127.0.0.1:N` ([`crate::core::debug_port`]): снаружи спрашивать состояние живой игры и ставить логику на паузу. НЕ флаг оригинала, диагностика порта. Без флага сокета нет.
    pub debug_port: Option<u16>,
}

impl LaunchOptions {
    /// Запуск с отладочным флагом (`-pose`, `-entry`, `-phase`, `-possess-any`, `-give`, `-sandbox`, `-seedanger`, `-autoturn`, `-freelook`, `-path-preview`, `-debugport`) — сеанс разработчика: отладочные клавиши уровня работают без ключа `port.debug.enabled` ([`crate::core::dev_mode`]).
    #[must_use]
    pub fn is_debug_session(&self) -> bool {
        self.pose.is_some()
            || self.entry.is_some()
            || self.phase.is_some()
            || self.possess_any
            || self.give.is_some()
            || self.sandbox
            || self.seen_danger.is_some()
            || self.autoturn
            || self.free_look
            || self.path_preview
            || self.debug_port.is_some()
    }

    /// Разбирает итератор строк аргументов (без argv\[0\]).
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
                "-nolog" => o.no_log = true,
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
                "-debugport" => {
                    o.debug_port = take_value(&mut i)
                        .as_deref()
                        .and_then(|v| v.trim().parse().ok());
                }
                _ => {}
            }
            i += 1;
        }
        o
    }

    /// Удобство для `main`: разбирает аргументы процесса (пропуская argv\[0\]).
    pub fn from_env() -> Self {
        Self::from_args(std::env::args().skip(1))
    }
}

/// `x,y,z,yawDeg,pitchDeg` → пять конечных чисел или ничего. Всё или ничего намеренно: молча применённая наполовину поза свела бы на нет единственную задачу флага — два запуска, кадрированных одинаково, действительно кадрированы одинаково.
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

/// `-entry N` → слот точки перехода 1..=8 или ничего. Всё или ничего, как `parse_pose`: номер слота, которого шипнутый формат `.grid` выразить не может, — не соседний *другой* слот, а вообще не слот, и отказ лучше, чем зажим или умолчание на слот, о котором не просили.
fn parse_entry(spec: &str) -> Option<u8> {
    let value: u8 = spec.trim().parse().ok()?;
    (1..=8).contains(&value).then_some(value)
}

/// `-phase N` → номер фазы кампании или ничего. Диапазон не проверяется: в отличие от слота перехода, ничто в шипнутых данных не ограничивает число фаз кампании.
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
    fn debugport_takes_a_port_number() {
        assert_eq!(parse(&["-debugport", "7777"]).debug_port, Some(7777));
        assert_eq!(parse(&["-debugport", "x"]).debug_port, None);
        assert_eq!(parse(&[]).debug_port, None);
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
        // `-sandbox` выключен, пока не попросят, и просьба не задевает соседей.
        assert!(!parse(&["-level", "h_house"]).sandbox);
        assert!(parse(&["-sandbox"]).sandbox);
        // ...то же для `-autoturn`, и оба независимы друг от друга.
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

    /// `-path-preview` — голый флаг присутствия, как соседи: ВЫКЛ, пока не попросят (что совпадает с оригиналом, см. поле), не глотает следующий аргумент и не задевает флаги по обе стороны.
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

    /// Битая поза не должна молча стать *другой* позой: смысл флага — воспроизводимый кадр, поэтому всё, кроме пяти конечных чисел, отвергается целиком.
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

    /// Выход за диапазон или нечисло не должны стать другой, соседней точкой входа: смысл флага — назвать один точный слот перехода.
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

    /// `-scenario`/`-headless` — флаги headless-прогонщика: разбираются здесь, чтобы harness переиспользовал [`LaunchOptions`] как есть, а оконный запуск их молча пропускает (как любой неизвестный флаг оригинала).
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
