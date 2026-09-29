//! Вычисление условий `expect`/`wait until` над снапшотом мира и накопленной трассой.
//! Ошибки условия несут КОНТЕКСТ: найденные тела, последние события, что реально на экране.
use crate::host::{Host, SceneId};
use crate::scenario::{BodyFilter, BodyPred, Cmp, Cond, HeldWant};
use kdgame::level::scene::WorldSnapshot;

/// Результат проверки условия.
#[derive(Debug, Clone)]
pub enum Verdict {
    /// Условие выполнено.
    Pass,
    /// Условие не выполнено; строка — человеческое объяснение с контекстом.
    Fail(String),
}

fn cmp_value_text(cmp: Cmp, value: usize) -> String {
    let op = match cmp {
        Cmp::Lt => "<",
        Cmp::Le => "<=",
        Cmp::Gt => ">",
        Cmp::Ge => ">=",
        Cmp::Eq => "==",
        Cmp::Ne => "!=",
    };
    format!("{op}{value}")
}

/// Проверить условие немедленно (без тиков).
pub fn evaluate(host: &mut Host, cond: &Cond) -> Verdict {
    match cond {
        Cond::Screen { name, present } => {
            let verdict = evaluate_screen(host, name);
            match (present, verdict) {
                (true, verdict) => verdict,
                // Отрицательная форма: экран ЗАКРЫТ. Положительный вердикт — провал с
                // объяснением, отрицательный — успех.
                (false, Verdict::Pass) => Verdict::Fail(format!(
                    "экран `{name}` открыт, а сценарий ждёт его закрытия"
                )),
                (false, Verdict::Fail(_)) => Verdict::Pass,
            }
        }
        Cond::Bodies { filters, preds } => {
            let Some(game) = host.game() else {
                return Verdict::Fail(format!(
                    "условие по телам, а игры нет — сцена {:?}",
                    host.scene_id()
                ));
            };
            let snapshot = game.debug_snapshot();
            evaluate_bodies(&snapshot, filters, preds)
        }
        Cond::TraceHas {
            kind,
            within,
            actor,
            target,
            distinct,
            present,
        } => {
            let verdict = evaluate_trace(
                host,
                kind,
                *within,
                actor.as_deref(),
                target.as_deref(),
                *distinct,
            );
            if *present {
                verdict
            } else {
                match verdict {
                    Verdict::Pass => Verdict::Fail(format!(
                        "событие `{kind}` ПРИШЛО, а сценарий ждёт его отсутствия"
                    )),
                    Verdict::Fail(_) => Verdict::Pass,
                }
            }
        }
        Cond::Hp { who, cmp, value } => evaluate_hp(host, who, *cmp, *value),
        Cond::CameraAt(hex) => match host.game().map(|game| game.debug_snapshot()) {
            Some(snapshot) => match snapshot.camera_hex {
                Some(camera_hex) if camera_hex == *hex as usize => Verdict::Pass,
                Some(camera_hex) => Verdict::Fail(format!(
                    "камера над гексом {camera_hex}, сценарий ждёт {hex} \
                     (позиция {:?})",
                    snapshot.camera_position
                )),
                None => Verdict::Fail("камера вне сетки карты".to_owned()),
            },
            None => Verdict::Fail(format!("игры нет — сцена {:?}", host.scene_id())),
        },
        Cond::CameraPivot(hex) => match host.game().map(|game| game.debug_snapshot()) {
            Some(snapshot) => match snapshot.camera_pivot_hex {
                Some(pivot_hex) if pivot_hex == *hex as usize => Verdict::Pass,
                Some(pivot_hex) => Verdict::Fail(format!(
                    "точка наведения на гексе {pivot_hex}, сценарий ждёт {hex}"
                )),
                None => Verdict::Fail("точка наведения вне сетки карты".to_owned()),
            },
            None => Verdict::Fail(format!("игры нет — сцена {:?}", host.scene_id())),
        },
        Cond::CameraFliesTo { name } => match host.game().map(|game| game.debug_snapshot()) {
            Some(snapshot) => match snapshot.camera_flight_target {
                // ⭐ KDR-68: сравнение по расстоянию до точки тела + 1 м (focus point):
                // camera_flight_target -- это МИРОВАЯ ТОЧКА наведения, а не глаз камеры.
                Some(target) => match name {
                    Some(name) => {
                        match snapshot.bodies.iter().find(|body| body.sys_name == *name) {
                            Some(body) => {
                                let aim = glam::Vec3::from_array([
                                    body.position[0],
                                    body.position[1],
                                    body.position[2] + 1.0,
                                ]);
                                let gap = glam::Vec3::from_array(target).distance(aim);
                                if gap < 1.5 {
                                    Verdict::Pass
                                } else {
                                    Verdict::Fail(format!(
                                    "полёт камеры сядет на цель {target:?}, а `{name}` стоит в {aim:?} ({gap:.2})"
                                ))
                                }
                            }
                            None => Verdict::Fail(format!("тела `{name}` на карте нет")),
                        }
                    }
                    None => Verdict::Pass,
                },
                None => Verdict::Fail("камера не летит".to_owned()),
            },
            None => Verdict::Fail(format!("игры нет — сцена {:?}", host.scene_id())),
        },
        Cond::CameraAtBody { name } => match host.game().map(|game| game.debug_snapshot()) {
            Some(snapshot) => match snapshot.bodies.iter().find(|body| body.sys_name == *name) {
                // ⭐ KDR-68: сравниваем ТОЧКУ НАВЕДЕНИЯ (pivot) с позицией тела ПО РАССТОЯНИЮ:
                // гекс-сравнение ломается на границе соседних гексов (сырой `sub_40E9F0`
                // уводит центр на соседа), а полёт камеры сядет ровно на точку тела + 1 м.
                Some(body) => {
                    let pivot = glam::Vec3::from_array(snapshot.camera_pivot);
                    let aim = glam::Vec3::from_array([
                        body.position[0],
                        body.position[1],
                        body.position[2] + 1.0,
                    ]);
                    let gap = pivot.distance(aim);
                    if gap < 1.5 {
                        Verdict::Pass
                    } else {
                        Verdict::Fail(format!(
                            "камера смотрит на {pivot:?}, а `{name}` стоит в {aim:?} ({gap:.2})"
                        ))
                    }
                }
                None => Verdict::Fail(format!("тела `{name}` на карте нет")),
            },
            None => Verdict::Fail(format!("игры нет — сцена {:?}", host.scene_id())),
        },
        Cond::Selected { name } => match host.game().map(|game| game.debug_snapshot()) {
            Some(snapshot) => match snapshot.selected {
                Some(number) => {
                    let chosen = snapshot
                        .bodies
                        .iter()
                        .find(|body| body.number == number)
                        .map(|body| body.sys_name.clone())
                        .unwrap_or_default();
                    if chosen == *name {
                        Verdict::Pass
                    } else {
                        Verdict::Fail(format!(
                            "выделено `{chosen}` (#{number}), сценарий ждёт `{name}`"
                        ))
                    }
                }
                None => Verdict::Fail(format!("никто не выделен, сценарий ждёт `{name}`")),
            },
            None => Verdict::Fail(format!("игры нет — сцена {:?}", host.scene_id())),
        },
        Cond::Trade { partner } => match host.game().map(|game| game.debug_trade_overview()) {
            Some(Some((trader, counter, purse))) => match partner {
                None => Verdict::Pass,
                Some(want) => match host.game().map(|game| game.body(trader).sys_name.clone()) {
                    Some(name) if name.contains(want.as_str()) => Verdict::Pass,
                    Some(name) => Verdict::Fail(format!(
                        "торговля открыта на #{trader} `{name}`, сценарий ждёт партнёра \
                             ~{want:?} (прилавок {counter}, кошелёк {purse})"
                    )),
                    None => Verdict::Fail(format!("игры нет — сцена {:?}", host.scene_id())),
                },
            },
            partner_note => Verdict::Fail(format!(
                "торговля не открыта (партнёр/прилавок/кошелёк: {partner_note:?})"
            )),
        },
        Cond::Say { line } => match host
            .game()
            .map(|game| game.debug_say_line().map(str::to_owned))
        {
            Some(Some(say_line)) => match line {
                // ⭐ KDR-96: реплика оригинала всегда «Имя: текст» — префикс сверяется с НАЧАЛА
                // строки, а не `contains`: пустое имя проявляется ровно тем, что строка начинается
                // с разделителя «: ».
                None => Verdict::Pass,
                Some(prefix) if say_line.starts_with(prefix.as_str()) => Verdict::Pass,
                Some(prefix) => Verdict::Fail(format!(
                    "строка реплики {say_line:?} не начинается с {prefix:?}"
                )),
            },
            Some(None) => Verdict::Fail("окно реплики закрыто".to_owned()),
            None => Verdict::Fail(format!("игры нет — сцена {:?}", host.scene_id())),
        },
        Cond::Message(sub) => match host.game().map(|game| game.debug_messages().to_vec()) {
            Some(messages) => {
                let hit = messages.iter().rev().find(|m| m.contains(sub));
                match hit {
                    Some(_) => Verdict::Pass,
                    None => Verdict::Fail(format!(
                        "подстроки {sub:?} нет в сообщениях; последние: {messages:?}"
                    )),
                }
            }
            None => Verdict::Fail(format!("игры нет — сцена {:?}", host.scene_id())),
        },
        // ⭐ KDR-76: предметы на полу — описания [`debug_ground_descriptions`].
        Cond::Ground {
            substring,
            cmp,
            value,
        } => match host.game().map(|game| game.debug_ground_descriptions()) {
            Some(descriptions) => {
                let count = descriptions
                    .iter()
                    .filter(|description| description.contains(substring.as_str()))
                    .count();
                if cmp.check(count as i64, i64::from(*value)) {
                    Verdict::Pass
                } else {
                    Verdict::Fail(format!(
                        "на полу {count} предмет(ов) с {substring:?} (ждём {value:?}); весь пол: \
                         {descriptions:?}"
                    ))
                }
            }
            None => Verdict::Fail(format!("игры нет — сцена {:?}", host.scene_id())),
        },
        // ⭐ KDR-88: счётчик магазина активного ствола — первый подходящий под `имя` живой
        // тело-носитель ствола (у остальных `debug_rounds` отвечает `None`).
        Cond::Rounds { name, cmp, value } => {
            let Some(game) = host.game() else {
                return Verdict::Fail(format!("игры нет — сцена {:?}", host.scene_id()));
            };
            let snapshot = game.debug_snapshot();
            let candidates: Vec<_> = snapshot
                .bodies
                .iter()
                .filter(|body| !body.is_gone)
                .filter(|body| {
                    body.sys_name.contains(name.as_str())
                        || body.display_name.contains(name.as_str())
                        || body.team == *name
                        || body.subteam == *name
                })
                .collect();
            if candidates.is_empty() {
                return Verdict::Fail(format!("ни одного живого тела под `{name}`"));
            }
            let mut seen: Vec<(usize, &str, i32)> = Vec::new();
            for body in &candidates {
                if let Some(rounds) = game.debug_rounds(body.number) {
                    seen.push((body.number, &body.sys_name, rounds));
                }
            }
            let Some(&(number, sys_name, rounds)) = seen.first() else {
                return Verdict::Fail(format!(
                    "ни у одного тела под `{name}` активный предмет — не ствол"
                ));
            };
            if cmp.check(i64::from(rounds), i64::from(*value)) {
                Verdict::Pass
            } else {
                Verdict::Fail(format!(
                    "магазин ствола тела #{number} (`{sys_name}`) = {rounds}, ждём {cmp:?}{value}"
                ))
            }
        }
        // ⭐ KDR-89 → KDR-95: слои тактических меток рисуются ВСЕГДА — шов отвечает «вкл»
        // по устройству оригинала (выключателя и клавиши нет); команда осталась, чтобы
        // закреплять, что ввод (L) сетку не меняет.
        Cond::Grid(on) => match host.game() {
            Some(game) => {
                let visible = game.debug_grid_overlay_visible();
                if visible == *on {
                    Verdict::Pass
                } else {
                    Verdict::Fail(format!(
                        "слой сетки {} — ждём {}",
                        if visible {
                            "включён"
                        } else {
                            "выключен"
                        },
                        if *on { "on" } else { "off" }
                    ))
                }
            }
            None => Verdict::Fail(format!("игры нет — сцена {:?}", host.scene_id())),
        },
        // ⭐ KDR-86: полка АКТИВНОГО окна-хранилища (`StoreBoxGround2`).
        Cond::Box {
            substring,
            cmp,
            value,
        } => match host.game().map(|game| game.debug_storebox_items()) {
            Some(descriptions) => {
                let count = descriptions
                    .iter()
                    .filter(|description| description.contains(substring.as_str()))
                    .count();
                if cmp.check(count as i64, i64::from(*value)) {
                    Verdict::Pass
                } else {
                    Verdict::Fail(format!(
                        "на полке {count} предмет(ов) с {substring:?} (ждём {value:?}); вся полка: \
                         {descriptions:?}"
                    ))
                }
            }
            None => Verdict::Fail(format!("игры нет — сцена {:?}", host.scene_id())),
        },
        // ⭐ KDR-117: полка АКТИВНОГО ОКНА ТРУПА (`UsualGround` вокруг трупа).
        Cond::CorpseShelf {
            substring,
            cmp,
            value,
        } => match host.game().map(|game| game.debug_corpse_shelf_items()) {
            Some(descriptions) => {
                let count = descriptions
                    .iter()
                    .filter(|description| description.contains(substring.as_str()))
                    .count();
                if cmp.check(count as i64, i64::from(*value)) {
                    Verdict::Pass
                } else {
                    Verdict::Fail(format!(
                        "на полке трупа {count} предмет(ов) с {substring:?} (ждём {value:?}); вся \
                         полка: {descriptions:?}"
                    ))
                }
            }
            None => Verdict::Fail(format!("игры нет — сцена {:?}", host.scene_id())),
        },
        // ⭐ KDR-93: НАРИСОВАННЫЙ кадр интерфейса — то, что игрок и видит. Состояние
        // (`ground`/`box`) может быть зелёным при невидимой полке: банкомат china_town
        // показывал пустое окно при лежащих в хранилище деньгах.
        Cond::Picture {
            substring,
            cmp,
            value,
        } => match host
            .game_mut()
            .map(|game| game.debug_interface_picture_keys())
        {
            Some(keys) => {
                let count = keys
                    .iter()
                    .filter(|key| key.contains(substring.as_str()))
                    .count();
                if cmp.check(count as i64, i64::from(*value)) {
                    Verdict::Pass
                } else {
                    Verdict::Fail(format!(
                        "в нарисованном кадре {count} картинок с {substring:?} (ждём {value:?});                          весь кадр: {keys:?}"
                    ))
                }
            }
            None => Verdict::Fail(format!("игры нет — сцена {:?}", host.scene_id())),
        },
        // ⭐ KDR-100: модели лежащих предметов в 3D-мире — нарисованный слой, а не реестр
        // (`ground` мерит состояние). Дроп с трупа у оригинала рисуется моделью ScatteredItem,
        // подъём модель из кадра убирает.
        Cond::Scatter {
            substring,
            cmp,
            value,
        } => match host.game_mut().map(|game| game.debug_scattered_items()) {
            Some(items) => {
                let count = items
                    .iter()
                    .filter(|item| item.kind.contains(substring.as_str()))
                    .count();
                if cmp.check(count as i64, i64::from(*value)) {
                    Verdict::Pass
                } else {
                    Verdict::Fail(format!(
                        "в кадре {count} моделей с {substring:?} (ждём {value:?}); весь список: \
                         {items:?}"
                    ))
                }
            }
            None => Verdict::Fail(format!("игры нет — сцена {:?}", host.scene_id())),
        },
        // ⭐ KDR-88: курсор drag&drop — разрядка обязана положить магазин под курсор.
        Cond::Held(want) => match host.game().map(|game| game.debug_held_description()) {
            Some(description) => match want {
                HeldWant::Empty => match description {
                    None => Verdict::Pass,
                    Some(text) => {
                        Verdict::Fail(format!("курсор несёт {text:?}, а ждём пустой курсор"))
                    }
                },
                HeldWant::Something => match description {
                    Some(_) => Verdict::Pass,
                    None => Verdict::Fail("курсор пуст, а ждём предмет".to_owned()),
                },
                HeldWant::Contains(substring) => match description {
                    Some(text) if text.contains(substring.as_str()) => Verdict::Pass,
                    Some(text) => Verdict::Fail(format!(
                        "на курсоре {text:?}, а ждём предмет с {substring:?}"
                    )),
                    None => Verdict::Fail(format!("курсор пуст, а ждём предмет с {substring:?}")),
                },
            },
            None => Verdict::Fail(format!("игры нет — сцена {:?}", host.scene_id())),
        },
        Cond::Turn(side) => match host.game().map(|game| game.debug_snapshot()) {
            Some(snapshot) => match snapshot.turn_side {
                Some(current) if current == side => Verdict::Pass,
                Some(current) => Verdict::Fail(format!("ход у {current}, ждём {side}")),
                None => Verdict::Fail("кольцо ходов не стартовало".to_owned()),
            },
            None => Verdict::Fail(format!("игры нет — сцена {:?}", host.scene_id())),
        },
        Cond::Level(name) => match host.game().map(|game| game.debug_level_name().to_owned()) {
            Some(current) if current == *name => Verdict::Pass,
            Some(current) => {
                Verdict::Fail(format!("текущая карта `{current}`, сценарий ждёт `{name}`"))
            }
            None => Verdict::Fail(format!("игры нет — сцена {:?}", host.scene_id())),
        },
        // ⭐ KDR-90: `door <имя> <open|shut|moving> [no]`; ⭐ KDR-97: `phase<CMP><n>` —
        // фаза створки в процентах, вместе с ней в шове едет и её мировая позиция.
        Cond::Door {
            name,
            open,
            moving,
            phase,
        } => match host
            .game()
            .map(|game| (game.debug_door_state(name), game.debug_door_part(name)))
        {
            Some((Some((door_open, door_moving)), part)) => {
                if let Some(want) = open {
                    if door_open != *want {
                        return Verdict::Fail(format!(
                            "дверь {name:?} {}, сценарий ждёт {}",
                            if door_open {
                                "открыта"
                            } else {
                                "закрыта"
                            },
                            if *want {
                                "открытую"
                            } else {
                                "закрытую"
                            }
                        ));
                    }
                }
                if let Some(want) = moving {
                    if door_moving != *want {
                        return Verdict::Fail(if *want {
                            format!("дверь {name:?} не едет — окно движения не открыто")
                        } else {
                            format!("дверь {name:?} всё ещё едет — окно движения не закрылось")
                        });
                    }
                }
                if let Some((cmp, value)) = phase {
                    let Some((door_phase, leaf)) = part else {
                        return Verdict::Fail(format!(
                            "у двери {name:?} нет детали с дорожкой — створке нечего двигать"
                        ));
                    };
                    let percent = (door_phase * 100.0) as i64;
                    if !cmp.check(percent, i64::from(*value)) {
                        return Verdict::Fail(format!(
                            "дверь {name:?} в фазе {door_phase:.3} ({percent}% против ждём {value:?});                              створка в {leaf:?}"
                        ));
                    }
                }
                Verdict::Pass
            }
            Some((None, _)) => {
                Verdict::Fail(format!("двери {name:?} нет в дверном реестре этой карты"))
            }
            None => Verdict::Fail(format!("игры нет — сцена {:?}", host.scene_id())),
        },
        Cond::ExitQuestion { raised } => match host.game() {
            Some(game) => {
                let pending = game.debug_exit_question_pending();
                if pending == *raised {
                    Verdict::Pass
                } else {
                    Verdict::Fail(if *raised {
                        "вопрос «выйти на уровень?» не поднят (партия не на стыке, ход не \
                         сдаётся или ответ уже ушёл)"
                            .to_owned()
                    } else {
                        "вопрос «выйти на уровень?» всё ещё поднят".to_owned()
                    })
                }
            }
            None => Verdict::Fail(format!("игры нет — сцена {:?}", host.scene_id())),
        },
        Cond::BringQuestion { raised } => match host.game() {
            Some(game) => {
                let pending = game.debug_bring_question_pending();
                if pending == *raised {
                    Verdict::Pass
                } else {
                    Verdict::Fail(if *raised {
                        "вопрос «Вы желаете отдать предметы?» не поднят (отряд не несёт предмет набора или разговор не доиграл)"
                            .to_owned()
                    } else {
                        "вопрос «Вы желаете отдать предметы?» всё ещё поднят".to_owned()
                    })
                }
            }
            None => Verdict::Fail(format!("игры нет — сцена {:?}", host.scene_id())),
        },
        // ⭐ Диагностика п.2 аудита 28.09: поднят ли вопрос вербовки «Взять %s в команду?»
        // (`debug_recruit_question` — имя кандидата; акт add_hero ждёт ответа Y/N).
        Cond::RecruitQuestion { raised } => match host.game() {
            Some(game) => {
                let pending = game.debug_recruit_question().is_some();
                if pending == *raised {
                    Verdict::Pass
                } else {
                    Verdict::Fail(if *raised {
                        "вопрос «Взять в команду?» не поднят (акт add_hero ещё не дошёл до \
                         вопроса или ответ уже ушёл)"
                            .to_owned()
                    } else {
                        "вопрос «Взять в команду?» всё ещё поднят".to_owned()
                    })
                }
            }
            None => Verdict::Fail(format!("игры нет — сцена {:?}", host.scene_id())),
        },
        Cond::Quest { name, state } => match host.game() {
            Some(_) => {
                let current = kdgame::logic::pol::runtime::peek(|campaign| {
                    campaign.registry().quest_state(name)
                })
                .flatten();
                let shown = format!("{:?}", current.unwrap_or_default());
                if shown.eq_ignore_ascii_case(state) {
                    Verdict::Pass
                } else {
                    Verdict::Fail(format!(
                        "квест `{name}` сейчас {:?}, сценарий ждёт `{state}`",
                        current
                    ))
                }
            }
            None => Verdict::Fail(format!("игры нет — сцена {:?}", host.scene_id())),
        },
        Cond::Money { cmp, value } => match host.game().map(|game| game.debug_money()) {
            Some(purse) if cmp.check(i64::from(purse), i64::from(*value)) => Verdict::Pass,
            Some(purse) => Verdict::Fail(format!(
                "кошелёк отряда {purse}, сценарий ждёт {cmp:?}{value}"
            )),
            None => Verdict::Fail(format!("игры нет — сцена {:?}", host.scene_id())),
        },
        // ⭐ KDR-94: колонка значков замеченных врагов — список-состояние
        // (`enemy_icon_roster`): гаснет только по смерти/смене враждебности, потеря
        // видимости значок не снимает.
        Cond::Icons { cmp, value } => match host.game() {
            Some(game) => {
                let count = game
                    .debug_icon_frame(crate::host::SURFACE.0 as i32, crate::host::SURFACE.1 as i32)
                    .enemies
                    .len();
                if cmp.check(i64::from(count as u32), i64::from(*value)) {
                    Verdict::Pass
                } else {
                    Verdict::Fail(format!(
                        "значков замеченных врагов {count}, сценарий ждёт {cmp:?}{value}"
                    ))
                }
            }
            None => Verdict::Fail(format!("игры нет — сцена {:?}", host.scene_id())),
        },
        Cond::Consistent => match host.game().map(|game| game.debug_consistency_violations()) {
            Some(violations) if violations.is_empty() => Verdict::Pass,
            Some(violations) => Verdict::Fail(format!(
                "инварианты целостности нарушены ({}): {}",
                violations.len(),
                violations.join("; ")
            )),
            None => Verdict::Fail(format!("игры нет — сцена {:?}", host.scene_id())),
        },
        Cond::GameEnded { raised, win } => match host.game().map(|game| game.debug_game_ended()) {
            Some(current) if current.is_some() == *raised && (win.is_none() || current == *win) => {
                Verdict::Pass
            }
            Some(current) => Verdict::Fail(format!(
                "флаг конца игры сейчас {current:?} (None = игра идёт), а ждём {}",
                match (raised, win) {
                    (false, _) => "идущую игру (флаг опущен)",
                    (true, None) => "поднятый флаг (любой исход)",
                    (true, Some(true)) => "победу (`win`)",
                    (true, Some(false)) => "поражение (`lose`)",
                }
            )),
            None => Verdict::Fail(format!("игры нет — сцена {:?}", host.scene_id())),
        },
    }
}

fn evaluate_screen(host: &Host, name: &str) -> Verdict {
    let wanted = name.to_ascii_lowercase();
    let current = host.scene_id();
    // ⭐ KDR-71: оверлей опций — НЕ `GameScreenState` (отдельное поле сцены, см. шов
    // `debug_options_mode`), поэтому `options`/`options2` проверяются мимо табличного прохода
    // ниже, а `none`/`hud` («plain HUD») обязан требовать ещё и ЗАКРЫТЫЙ оверлей.
    if current == SceneId::Game {
        let Some(game) = host.game() else {
            return Verdict::Fail(format!("игры нет — сцена {current:?}"));
        };
        let mode = game.debug_options_mode();
        match wanted.as_str() {
            "options" => {
                return if mode.is_some() {
                    Verdict::Pass
                } else {
                    Verdict::Fail("оверлей опций закрыт".to_owned())
                };
            }
            "options2" => {
                return match mode {
                    Some(kdgame::shell::options_screen::OptionsMode::LoadOnly) => Verdict::Pass,
                    Some(_) => Verdict::Fail(
                        "оверлей опций открыт в другом режиме (меню игрока, режим 1)".to_owned(),
                    ),
                    None => Verdict::Fail("оверлей опций закрыт".to_owned()),
                };
            }
            "none" | "hud" if mode.is_some() => {
                return Verdict::Fail("открыт оверлей опций, а ждём plain HUD".to_owned());
            }
            _ => {}
        }
    }
    let matches = |id: &SceneId| -> bool {
        match (id, wanted.as_str()) {
            (SceneId::Game, "game") => true,
            (SceneId::Film, "film") => true,
            (SceneId::Loading, "loading") => true,
            (SceneId::Diagnostic, "diagnostic") => true,
            (SceneId::Menu(_), "menu") => true,
            (SceneId::Menu(form), other) => form.to_ascii_lowercase() == other,
            (SceneId::Game, other) => {
                // Имена экранов игры: с суффиксом `Screen` и без; `none`/`hud` — plain HUD.
                let Some(game) = host.game() else {
                    return false;
                };
                match game.current_screen() {
                    Some(screen) => {
                        let screen = screen.to_ascii_lowercase();
                        let stripped = screen.strip_suffix("screen").unwrap_or(&screen);
                        screen == other || stripped == other
                    }
                    None => matches!(other, "none" | "hud"),
                }
            }
            _ => false,
        }
    };
    if matches(&current) {
        return Verdict::Pass;
    }
    Verdict::Fail(format!("на экране {current:?}, сценарий ждёт {name:?}"))
}

fn body_field_matches(
    placement: &kdgame::level::scene::BodySnapshot,
    filter: &BodyFilter,
) -> Option<bool> {
    let field = filter.field.as_str();
    let value = filter.value.as_str();
    let owned = match field {
        "sys_name" | "sys" => placement.sys_name.clone(),
        "display_name" | "name" => placement.display_name.clone(),
        "team" | "side" => placement.team.clone(),
        "subteam" => placement.subteam.clone(),
        "section" => placement.section.clone(),
        _ => return None,
    };
    Some(if filter.substring {
        owned.contains(value)
    } else {
        owned == value
    })
}

fn evaluate_bodies(
    snapshot: &WorldSnapshot,
    filters: &[BodyFilter],
    preds: &[BodyPred],
) -> Verdict {
    let mut matched: Vec<&kdgame::level::scene::BodySnapshot> = snapshot
        .bodies
        .iter()
        .filter(|placement| {
            filters
                .iter()
                .all(|filter| body_field_matches(placement, filter).unwrap_or(false))
        })
        .collect();
    let total = matched.len();
    // Предикаты говорят о ЖИВЫХ телах: мёртвое тело не может «иметь цель» или «иметь ОЗ».
    matched.retain(|placement| !placement.is_gone);
    let alive = matched.len();
    let names: Vec<String> = matched
        .iter()
        .take(8)
        .map(|placement| {
            format!(
                "#{} {} (subteam={} hp={} target={:?})",
                placement.number,
                placement.sys_name,
                placement.subteam,
                placement.hp.map_or("—".to_owned(), |hp| hp.to_string()),
                placement.target,
            )
        })
        .collect();
    for pred in preds {
        let ok = match pred {
            BodyPred::Count(cmp, value) => cmp.check(alive as i64, i64::from(*value)),
            BodyPred::TargetIsNone(want_none) => {
                let all = matched
                    .iter()
                    .all(|placement| placement.target.is_none() == *want_none);
                all
            }
            BodyPred::Hp(cmp, value) => matched
                .iter()
                .filter_map(|placement| placement.hp)
                .all(|hp| cmp.check(i64::from(hp), i64::from(*value))),
            BodyPred::Mp(cmp, value) => {
                // Тело без баланса (техника, торговец — `mp: None`) предикат не опровергает:
                // он говорит о телах, У КОТОРЫХ очки есть.
                let checked = matched
                    .iter()
                    .filter_map(|placement| placement.mp)
                    .collect::<Vec<_>>();
                if checked.is_empty() {
                    return Verdict::Fail(
                        "ни у одного живого тела списка нет баланса очков хода".to_owned(),
                    );
                }
                checked
                    .iter()
                    .all(|&mp| cmp.check(i64::from(mp), i64::from(*value)))
            }
        };
        if !ok {
            return Verdict::Fail(format!(
                "предикат `{pred:?}` не выполнен: живых {alive} из {total}; тела: [{}]",
                names.join("; ")
            ));
        }
    }
    Verdict::Pass
}

fn evaluate_trace(
    host: &Host,
    kind: &str,
    within: Option<u32>,
    actor: Option<&str>,
    target: Option<&str>,
    distinct: Option<(Cmp, i32)>,
) -> Verdict {
    let trace = host.trace();
    let now = host.ticks();
    let mut seen = 0usize;
    let mut actors: Vec<usize> = Vec::new();
    let mut examples: Vec<String> = Vec::new();
    for event in trace.iter().rev() {
        if event.kind != kind {
            continue;
        }
        if let Some(within) = within {
            if now.saturating_sub(event.tick) > u64::from(within) {
                continue;
            }
        }
        if let Some(actor) = actor {
            let Some(number) = event.actor else {
                continue;
            };
            // `actor~X` — это «стрелял кто-то с именем X или из подкоманды X»: на
            // police_dept стреляют patrol_drone/cyber_spider подкоманды `police`, чьи
            // sys_name `police` не содержат.
            let matches = host
                .game()
                .and_then(|game| {
                    game.try_body(number)
                        .map(|body| body.sys_name.contains(actor) || body.subteam.contains(actor))
                })
                .unwrap_or(false);
            if !matches {
                continue;
            }
        }
        // ⭐ Диагностика п.2 аудита 28.09: `target~X` — тот же матчинг по ВТОРОЙ стороне
        // (у `death` это жертва). Пропущенное (None) второй стороны событие фильтр
        // отбрасывает — как и `actor~`.
        if let Some(target) = target {
            let Some(number) = event.target else {
                continue;
            };
            let matches = host
                .game()
                .and_then(|game| {
                    game.try_body(number)
                        .map(|body| body.sys_name.contains(target) || body.subteam.contains(target))
                })
                .unwrap_or(false);
            if !matches {
                continue;
            }
        }
        seen += 1;
        if let Some(number) = event.actor {
            if !actors.contains(&number) {
                actors.push(number);
            }
        }
        if examples.len() < 3 {
            examples.push(format!(
                "tick={} actor={:?} target={:?} {}",
                event.tick, event.actor, event.target, event.data
            ));
        }
    }
    let distinct_ok = distinct
        .map(|(cmp, value)| cmp.check(actors.len() as i64, i64::from(value)))
        .unwrap_or(true);
    if seen > 0 && distinct_ok {
        return Verdict::Pass;
    }
    // Контекст: сколько событий этого вида вообще было, и какие последние.
    let total: usize = trace.iter().filter(|event| event.kind == kind).count();
    let recent: Vec<String> = trace
        .iter()
        .rev()
        .take(5)
        .map(|event| format!("{}@{}", event.kind, event.tick))
        .collect();
    Verdict::Fail(format!(
        "в трассе нет {kind:?}{}{}; всего таких событий {total}, последние: [{}], \
         найденные кандидаты: [{}]",
        within.map_or_else(String::new, |within| format!(
            " за последние {within} тиков"
        )),
        distinct.map_or_else(String::new, |(cmp, value)| format!(
            " (или разных актёров не {}: сейчас {})",
            value,
            cmp_value_text(cmp, actors.len())
        )),
        recent.join(", "),
        examples.join(" | "),
    ))
}

fn evaluate_hp(host: &Host, who: &str, cmp: Cmp, value: i32) -> Verdict {
    let Some(game) = host.game() else {
        return Verdict::Fail(format!("игры нет — сцена {:?}", host.scene_id()));
    };
    let snapshot = game.debug_snapshot();
    let mut candidates: Vec<&kdgame::level::scene::BodySnapshot> = snapshot
        .bodies
        .iter()
        .filter(|placement| !placement.is_gone)
        .filter(|placement| {
            placement.sys_name.contains(who)
                || placement.display_name.contains(who)
                || placement.team == who
                || placement.subteam == who
        })
        .collect();
    if candidates.is_empty() {
        return Verdict::Fail(format!(
            "ни одного живого тела под `{who}`; тела: [{}]",
            snapshot
                .bodies
                .iter()
                .take(8)
                .map(|placement| placement.sys_name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    candidates.sort_by_key(|placement| placement.hp.unwrap_or(i32::MAX));
    let worst = candidates[0];
    let hp = worst.hp.unwrap_or(i32::MAX);
    if cmp.check(i64::from(hp), i64::from(value)) {
        Verdict::Pass
    } else {
        Verdict::Fail(format!(
            "минимум ОЗ среди подходящих под `{who}` — {hp} у #{} {}, ждём {cmp:?}{value}",
            worst.number, worst.sys_name
        ))
    }
}
