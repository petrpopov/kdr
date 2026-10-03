//! Весь ввод камеры оригинала, один кадр: `kdgame.exe:sub_402CF0`. Модуль — ТАБЛИЦА: клавиши и мышь на входе, список [`CameraCommand`] на выходе. Камеры и рендерера не касается, поэтому каждый коэффициент проверяем напрямую, а команду в вызов [`crate::level::camera::Camera`] превращает одно место, `crate::level::scene::GameScene`.
//!
//! # Клавиши и как они опознаны
//!
//! Разведка оставляла это UNRESOLVED («какие именно скан-коды стоят за `byte_70DD50/51/53/55/58/59`, `byte_70DCBE`, `byte_70DCB2`»). Это не поиск по таблице, а АРИФМЕТИКА над массивом удерживаемых клавиш `byte_70DC88[256]`, который `sub_56A420` индексирует скан-кодом DirectInput (тот же массив — источник клавиатуры порта):
//!
//! | global | `− 0x70DC88` | DIK |
//! |---|---|---|
//! | `byte_70DD50` | `0xC8` | `DIK_UP` |
//! | `byte_70DD51` | `0xC9` | `DIK_PRIOR` (PageUp) |
//! | `byte_70DD53` | `0xCB` | `DIK_LEFT` |
//! | `byte_70DD55` | `0xCD` | `DIK_RIGHT` |
//! | `byte_70DD58` | `0xD0` | `DIK_DOWN` |
//! | `byte_70DD59` | `0xD1` | `DIK_NEXT` (PageDown) |
//! | `byte_70DCB2` | `0x2A` | `DIK_LSHIFT` |
//! | `byte_70DCBE` | `0x36` | `DIK_RSHIFT` |
//!
//! Итог: **стрелки двигают, PageUp/PageDown наклоняют, Shift превращает стрелки во вращение, а пару вверх/вниз в зум.** Шесть подряд идущих глобалов, попавшие на шесть подряд идущих кодов стрелочного блока DirectInput, не совпадение, которое пережило бы ошибку.
//!
//! # Чего здесь нет
//!
//! * **Множитель `camera_speed` применяет вызывающий** из `game.camera_speed` (`flt_6F1008`, умолчание `1.0` по `0x6F1008`); он умножает каждую строку ниже.
//! * **Колесо.** `sub_402CF0` зумит `wheel * 0.2 * speed * dt`, где `wheel` — СЫРАЯ дельта `WM_MOUSEWHEEL` (120 на щелчок), зависящая от частоты кадров; ОТСТУПЛЕНИЕ: порт держит собственный фиксированный шаг ([`crate::level::camera::Camera::ZOOM_PER_WHEEL_NOTCH`]), записано в `oracle/KNOWN_DIVERGENCES.md`.
//! * **Ветка камеры от лица.** В режиме камеры `2` мышь идёт в `sub_4B8410`/`sub_4B8460`; такого режима у порта пока нет.

/// Какие клавиши блока камеры оригинала зажаты в этом кадре.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CameraKeys {
    /// `DIK_UP` (`byte_70DD50`).
    pub up: bool,
    /// `DIK_DOWN` (`byte_70DD58`).
    pub down: bool,
    /// `DIK_LEFT` (`byte_70DD53`).
    pub left: bool,
    /// `DIK_RIGHT` (`byte_70DD55`).
    pub right: bool,
    /// `DIK_PRIOR` (`byte_70DD51`).
    pub page_up: bool,
    /// `DIK_NEXT` (`byte_70DD59`).
    pub page_down: bool,
    /// `DIK_LSHIFT || DIK_RSHIFT` (`byte_70DCB2`, `byte_70DCBE`): `v37` оригинала.
    pub shift: bool,
}

/// Мышиная половина одного кадра `sub_402CF0`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct CameraMouse {
    /// `dword_70DA48 / screen_width`: горизонтальное движение кадра ДОЛЕЙ экрана, поэтому ни один коэффициент мыши от разрешения не зависит.
    pub dx_fraction: f32,
    /// `dword_70DA4C / screen_height`.
    pub dy_fraction: f32,
    /// Позиция курсора в пикселях (`dword_70DA40`, `dword_70DA44`) для краевого скролла.
    pub cursor: (f32, f32),
    /// `dword_70DA74`: средняя кнопка, которая тащит сцену.
    pub middle_down: bool,
    /// `dword_70DA68`: кнопка, которая вращает вокруг.
    pub orbit_down: bool,
    /// `dword_70DA5C`: кнопка, которая ВМЕСТЕ с `orbit_down` тащит зум.
    pub zoom_drag_down: bool,
}

/// Как поворачивает команда вращения: четыре собственных базисных кода `sub_494A50`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RotationKind {
    /// `33` = `32 | 1`: наклон вокруг центра орбиты (`sub_4C5E40`), зажат в `[35°, 89.9°]`.
    OrbitPitch,
    /// `34` = `32 | 2`: поворот вокруг центра орбиты (`sub_4C6180`).
    OrbitYaw,
    /// `17` = `16 | 1`: наклон на месте (`sub_4C6000`): то, что выбирает `Shift`.
    PitchInPlace,
    /// `18` = `16 | 2`: поворот на месте (`sub_4C62D0`).
    YawInPlace,
}

/// Один вызов, который оригинал делает над камерой в этом кадре.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CameraCommand {
    /// `sub_494800` -> `sub_4C5A90`: `right`/`forward` скользят глаз по плоскому базису, а `zoom` отдаётся прямо в `sub_4C63D0`.
    Pan { right: f32, forward: f32, zoom: f32 },
    /// `sub_494A50(delta, kind)`.
    Rotate { delta: f32, kind: RotationKind },
}

/// Скорость скольжения по земле четырёх стрелок в секунду при `camera_speed = 1`: литерал оригинала `15.0`, умножаемый на `speed * dt` в каждом из его четырёх мест.
pub const KEY_PAN_UNITS_PER_SECOND: f32 = 15.0;
/// Скорость краевого скролла, `10.0`. Он МЕДЛЕННЕЕ стрелок, и оригинал не гейтит его по `Shift`.
pub const EDGE_SCROLL_UNITS_PER_SECOND: f32 = 10.0;
/// Как близко к краю должен быть курсор, чтобы скролл начался, НА СОБСТВЕННОМ КАДРЕ ОРИГИНАЛА. Оригинал проверяет `< 2.0` слева/сверху и `> size − 3` справа/снизу: асимметрию воспроизводят, а не причёсывают, иначе триггер сдвинулся бы на пиксель.
/// Напрямую в игровом пути не звать: там [`edge_scroll_near_margin`]; константа осталась мерой ОРИГИНАЛА, на ней стоят золотые таблицы курсора.
pub const EDGE_SCROLL_NEAR_MARGIN: f32 = 2.0;
/// Полоса другой стороны на собственном кадре оригинала: `x > width − 3`.
pub const EDGE_SCROLL_FAR_MARGIN: f32 = 3.0;

/// Ширина обеих полос краевого скролла у оригинала ровно `3.0` пикселя. Мнимая асимметрия «2 против 3» ровно компенсируется тем, что курсор ходит по `[-1, W]`, а не по `[0, W-1]`: слева полоса `[-1, 2)`, справа `(W-3, W]` ([`crate::logic::cursor`]).
pub const EDGE_SCROLL_MARGIN_PIXELS: f32 = 3.0;

/// Кадр, на котором мерены все пиксельные константы оригинала: `sub_46BCE0` навязывает `800×600` на весь экран, других режимов у краевого скролла нет.
pub const NATIVE_FRAME_WIDTH: f32 = 800.0;

/// РЕШЕНИЕ ПОРТА, а не воспроизведение (владелец; `docs/bugs/2026-08-15-edge-scroll-margin-width.md`, вариант 1).
///
/// Оригинал свои `3.0` пикселя не масштабировал: других разрешений у него не было. Окно порта `1600×1200` против родных `800×600` делает ту же полосу **вдвое уже по доле кадра**, а на Retina физический пиксель ещё и вдвое мельче логической точки, которой реально двигается указатель:
/// прицеливаться приходится в ~1.5 логической точки (жалоба живого прогона «курсор у края экрана всё ещё надо ловить»). Множитель — отношение нынешнего кадра к родному кадру оригинала: на `800` он `1`, и все три числа вырождаются в буквальные константы оригинала.
/// Не финитная и не положительная ширина даёт `1.0`: на вырожденном кадре полоса остаётся родной, а не схлопывается в ноль.
#[must_use]
pub fn edge_scroll_margin_scale(frame_width: f32) -> f32 {
    if frame_width.is_finite() && frame_width > 0.0 {
        frame_width / NATIVE_FRAME_WIDTH
    } else {
        1.0
    }
}

/// Ближняя полоса (левая и верхняя) для кадра шириной `frame_width`: `3·k − 1`, потому что полоса — `[-1, порог)`: единица нижней границы курсора ([`crate::logic::cursor::CURSOR_MIN`]) — свойство диапазона, а не ширины кадра, и масштабу не подлежит. При `k = 1` ровно [`EDGE_SCROLL_NEAR_MARGIN`].
#[must_use]
pub fn edge_scroll_near_margin(frame_width: f32) -> f32 {
    EDGE_SCROLL_MARGIN_PIXELS * edge_scroll_margin_scale(frame_width) - 1.0
}

/// Дальняя полоса (правая и нижняя): `(width − 3·k, width]`; при `k = 1` ровно [`EDGE_SCROLL_FAR_MARGIN`]. Множитель считается по ШИРИНЕ кадра и для вертикали тоже: полоса должна остаться квадратной в пикселях, как у оригинала, а не растягиваться вслед за соотношением сторон.
#[must_use]
pub fn edge_scroll_far_margin(frame_width: f32) -> f32 {
    EDGE_SCROLL_MARGIN_PIXELS * edge_scroll_margin_scale(frame_width)
}
/// Радиан в секунду пары `Shift`+влево/вправо: собственные `2.0` оригинала поверх `speed * dt`.
pub const KEY_YAW_RADIANS_PER_SECOND: f32 = 2.0;
/// Радиан в секунду наклона PageUp/PageDown: оригинал передаёт `speed * dt` БЕЗ дальнейшего множителя, то есть ровно `1.0`.
pub const KEY_PITCH_RADIANS_PER_SECOND: f32 = 1.0;
/// Единиц земли на ширину экрана перетаскивания средней кнопкой, до нормализатора кадра.
pub const DRAG_PAN_UNITS: f32 = 200.0;
/// Единиц зума на ширину экрана двухкнопочного перетаскивания.
pub const DRAG_ZOOM_UNITS: f32 = 100.0;
/// На что умножается КАЖДЫЙ путь мыши вместо `dt`: собственные `0.033333335` оригинала, то есть `1/30`, фиксированный нормализатор «на кадр 30 fps», а не настоящее время. Воспроизведено как есть: перетаскивание мышью не зависит от частоты кадров (движение уже покадровое), что верно, в отличие от пути колеса.
pub const MOUSE_FRAME_NORMALIZER: f32 = 0.033_333_335;

/// Один кадр `sub_402CF0` в собственном порядке оригинала. `speed` — `game.camera_speed`; `dt_seconds` время кадра; `screen` размер кадра в пикселях (только краевой скролл: дельты мыши приходят уже поделёнными).
/// Порядок важен и сохранён: при двух зажатых клавишах оригинал делает несколько независимых вызовов `sub_494800`, а не складывает в один вектор, и каждый заново выводит плоский базис из камеры, уже сдвинутой предыдущим вызовом.
#[must_use]
pub fn camera_commands(
    keys: CameraKeys,
    mouse: CameraMouse,
    screen: (f32, f32),
    dt_seconds: f32,
    speed: f32,
) -> Vec<CameraCommand> {
    let mut out = Vec::new();
    if !dt_seconds.is_finite() || !speed.is_finite() {
        return out;
    }
    let key_step = speed * dt_seconds;
    let mouse_step = speed * MOUSE_FRAME_NORMALIZER;
    let pan = |right: f32, forward: f32| CameraCommand::Pan {
        right,
        forward,
        zoom: 0.0,
    };
    let zoom = |zoom: f32| CameraCommand::Pan {
        right: 0.0,
        forward: 0.0,
        zoom,
    };

    // 1. Средняя кнопка тащит сцену. Вертикаль ИНВЕРТИРОВАНА: `v21 = my * -200`.
    if mouse.middle_down && (mouse.dx_fraction != 0.0 || mouse.dy_fraction != 0.0) {
        out.push(pan(
            mouse.dx_fraction * DRAG_PAN_UNITS * mouse_step,
            -mouse.dy_fraction * DRAG_PAN_UNITS * mouse_step,
        ));
    }

    // 2. Стрелки БЕЗ Shift скользят по земле.
    if !keys.shift {
        let step = key_step * KEY_PAN_UNITS_PER_SECOND;
        if keys.right {
            out.push(pan(step, 0.0));
        }
        if keys.left {
            out.push(pan(-step, 0.0));
        }
        if keys.up {
            out.push(pan(0.0, step));
        }
        if keys.down {
            out.push(pan(0.0, -step));
        }
    }

    // 3. Краевой скролл, который `Shift` НЕ гейтит. Пороги масштабируются по кадру: решение ПОРТА (`edge_scroll_margin_scale`); у оригинала множитель всегда единица.
    let edge = key_step * EDGE_SCROLL_UNITS_PER_SECOND;
    let near = edge_scroll_near_margin(screen.0);
    let far = edge_scroll_far_margin(screen.0);
    let (cursor_x, cursor_y) = mouse.cursor;
    if cursor_x < near {
        out.push(pan(-edge, 0.0));
    }
    if cursor_y < near {
        out.push(pan(0.0, edge));
    }
    if cursor_x > screen.0 - far {
        out.push(pan(edge, 0.0));
    }
    if cursor_y > screen.1 - far {
        out.push(pan(0.0, -edge));
    }

    // 4. Shift берёт базис 16 (на месте) вместо 32 (орбита) для всего, что вращает.
    let (pitch_kind, yaw_kind) = if keys.shift {
        (RotationKind::PitchInPlace, RotationKind::YawInPlace)
    } else {
        (RotationKind::OrbitPitch, RotationKind::OrbitYaw)
    };

    // 5. PageUp / PageDown наклоняют, с Shift или без.
    if keys.page_up {
        out.push(CameraCommand::Rotate {
            delta: key_step * KEY_PITCH_RADIANS_PER_SECOND,
            kind: pitch_kind,
        });
    }
    if keys.page_down {
        out.push(CameraCommand::Rotate {
            delta: -key_step * KEY_PITCH_RADIANS_PER_SECOND,
            kind: pitch_kind,
        });
    }

    // 6. Стрелки С Shift поворачивают, а не скользят: влево/вправо — рыскание...
    if keys.shift {
        if keys.right {
            out.push(CameraCommand::Rotate {
                delta: key_step * KEY_YAW_RADIANS_PER_SECOND,
                kind: yaw_kind,
            });
        }
        if keys.left {
            out.push(CameraCommand::Rotate {
                delta: -key_step * KEY_YAW_RADIANS_PER_SECOND,
                kind: yaw_kind,
            });
        }
    }

    // 7. Кнопки мыши: обе вместе тащат зум, одна вращает.
    if mouse.orbit_down {
        if mouse.zoom_drag_down {
            if mouse.dx_fraction != 0.0 || mouse.dy_fraction != 0.0 {
                out.push(zoom(
                    (mouse.dy_fraction + mouse.dx_fraction) * -DRAG_ZOOM_UNITS * mouse_step,
                ));
            }
        } else if !mouse.middle_down {
            if mouse.dx_fraction != 0.0 {
                out.push(CameraCommand::Rotate {
                    delta: speed * mouse.dx_fraction,
                    kind: yaw_kind,
                });
            }
            if mouse.dy_fraction != 0.0 {
                out.push(CameraCommand::Rotate {
                    delta: speed * mouse.dy_fraction,
                    kind: pitch_kind,
                });
            }
        }
    }

    // 8. А вверх/вниз С Shift — вертикальная пара, которую `sub_4C5A90` направляет в зум.
    if keys.shift {
        let step = key_step * KEY_PAN_UNITS_PER_SECOND;
        if keys.up {
            out.push(zoom(step));
        }
        if keys.down {
            out.push(zoom(-step));
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: (f32, f32) = (1280.0, 720.0);
    /// Курсор, запаркованный посередине, так что краевой скролл не срабатывает, пока тест не попросит.
    const MIDDLE: (f32, f32) = (640.0, 360.0);

    fn mouse() -> CameraMouse {
        CameraMouse {
            cursor: MIDDLE,
            ..CameraMouse::default()
        }
    }

    fn run(keys: CameraKeys, mouse: CameraMouse) -> Vec<CameraCommand> {
        camera_commands(keys, mouse, SCREEN, 0.5, 1.0)
    }

    #[test]
    fn the_arrows_slide_along_the_ground_at_fifteen_units_a_second() {
        let commands = run(
            CameraKeys {
                up: true,
                right: true,
                ..CameraKeys::default()
            },
            mouse(),
        );
        assert_eq!(
            commands,
            vec![
                CameraCommand::Pan {
                    right: 7.5,
                    forward: 0.0,
                    zoom: 0.0
                },
                CameraCommand::Pan {
                    right: 0.0,
                    forward: 7.5,
                    zoom: 0.0
                },
            ],
            "right comes before up, and each is its own call -- the original does not sum them"
        );
    }

    /// `Shift` — весь модификатор: те же четыре клавиши перестают скользить и начинают поворачивать.
    #[test]
    fn shift_turns_the_arrows_into_rotation_and_the_vertical_pair_into_zoom() {
        let commands = run(
            CameraKeys {
                right: true,
                up: true,
                shift: true,
                ..CameraKeys::default()
            },
            mouse(),
        );
        assert_eq!(
            commands,
            vec![
                CameraCommand::Rotate {
                    delta: 1.0,
                    kind: RotationKind::YawInPlace
                },
                CameraCommand::Pan {
                    right: 0.0,
                    forward: 0.0,
                    zoom: 7.5
                },
            ]
        );
        assert!(
            !commands.iter().any(|command| matches!(
                command,
                CameraCommand::Pan { right, forward, .. } if *right != 0.0 || *forward != 0.0
            )),
            "with Shift held the arrows must not slide at all"
        );
    }

    /// Базис `32` против базиса `16`: единственное, что `Shift` меняет во вращении.
    #[test]
    fn shift_swaps_the_orbit_for_turning_on_the_spot() {
        let page = CameraKeys {
            page_up: true,
            ..CameraKeys::default()
        };
        assert_eq!(
            run(page, mouse()),
            vec![CameraCommand::Rotate {
                delta: 0.5,
                kind: RotationKind::OrbitPitch
            }]
        );
        assert_eq!(
            run(
                CameraKeys {
                    shift: true,
                    ..page
                },
                mouse()
            ),
            vec![CameraCommand::Rotate {
                delta: 0.5,
                kind: RotationKind::PitchInPlace
            }]
        );
    }

    #[test]
    fn page_up_and_page_down_tilt_opposite_ways() {
        let up = run(
            CameraKeys {
                page_up: true,
                ..CameraKeys::default()
            },
            mouse(),
        );
        let down = run(
            CameraKeys {
                page_down: true,
                ..CameraKeys::default()
            },
            mouse(),
        );
        match (up.as_slice(), down.as_slice()) {
            (
                [CameraCommand::Rotate { delta: a, .. }],
                [CameraCommand::Rotate { delta: b, .. }],
            ) => assert!((a + b).abs() < 1e-6, "{a} and {b} are not opposites"),
            other => panic!("expected one rotation each, got {other:?}"),
        }
    }

    /// Краевой скролл идёт на 10 единицах, а не на 15 стрелок, и `Shift` его не останавливает: оба факта оригинала, и оба легко «причесать» неверно.
    #[test]
    fn the_edge_scroll_is_slower_than_the_keys_and_shift_does_not_gate_it() {
        for shift in [false, true] {
            let commands = run(
                CameraKeys {
                    shift,
                    ..CameraKeys::default()
                },
                CameraMouse {
                    cursor: (1.0, 360.0),
                    ..mouse()
                },
            );
            assert_eq!(
                commands,
                vec![CameraCommand::Pan {
                    right: -5.0,
                    forward: 0.0,
                    zoom: 0.0
                }],
                "shift={shift}"
            );
        }
    }

    /// На РОДНОМ кадре оригинала множитель равен единице, и все три числа обязаны выродиться в буквальные константы: `< 2` с одной стороны, `> size − 3` с другой: страховка от того, что масштаб порта незаметно сдвинет поведение там, где оно измерено.
    #[test]
    fn at_the_originals_own_frame_the_margins_are_the_originals_asymmetric_literals() {
        assert_eq!(edge_scroll_margin_scale(NATIVE_FRAME_WIDTH), 1.0);
        assert_eq!(
            edge_scroll_near_margin(NATIVE_FRAME_WIDTH),
            EDGE_SCROLL_NEAR_MARGIN
        );
        assert_eq!(
            edge_scroll_far_margin(NATIVE_FRAME_WIDTH),
            EDGE_SCROLL_FAR_MARGIN
        );

        let native = (NATIVE_FRAME_WIDTH, 600.0);
        let at = |cursor: (f32, f32)| {
            camera_commands(
                CameraKeys::default(),
                CameraMouse { cursor, ..mouse() },
                native,
                0.5,
                1.0,
            )
        };
        assert!(
            at((2.0, 300.0)).is_empty(),
            "x = 2 is NOT inside the margin"
        );
        assert!(!at((1.9, 300.0)).is_empty(), "x = 1.9 is");
        assert!(
            at((native.0 - 3.0, 300.0)).is_empty(),
            "x = width-3 is NOT past the far margin"
        );
        assert!(!at((native.0 - 2.9, 300.0)).is_empty(), "x = width-2.9 is");
        assert!(!at((400.0, 0.5)).is_empty());
        assert!(!at((400.0, native.1 - 1.0)).is_empty());
    }

    /// РЕШЕНИЕ ПОРТА. На кадре шире родного полоса растёт пропорционально, чтобы остаться той же ДОЛЕЙ кадра: на `1600` шесть пикселей вместо трёх; асимметрия сохраняется целиком, потому что единица нижней границы курсора масштабу не подлежит.
    #[test]
    fn a_wider_frame_widens_both_margins_by_the_same_ratio() {
        assert_eq!(edge_scroll_margin_scale(1600.0), 2.0);
        assert_eq!(edge_scroll_far_margin(1600.0), 6.0);
        assert_eq!(edge_scroll_near_margin(1600.0), 5.0);
        // Обе полосы по-прежнему ровно `3·k` пикселя шириной: слева `[-1, 3k-1)`, справа `(W-3k, W]`. Проверяется вычитанием, а не глазом.
        for width in [640.0_f32, 800.0, 1280.0, 1600.0, 2560.0] {
            let near = edge_scroll_near_margin(width) - crate::logic::cursor::CURSOR_MIN;
            let far = edge_scroll_far_margin(width);
            assert!(
                (near - far).abs() < 1e-4,
                "ширина {width}: полосы разошлись, {near} против {far}"
            );
        }
    }

    /// Вырожденный кадр не должен схлопывать полосу в ноль или в NaN.
    #[test]
    fn a_degenerate_frame_width_falls_back_to_the_originals_own_margins() {
        for width in [0.0_f32, -1600.0, f32::NAN, f32::INFINITY] {
            assert_eq!(edge_scroll_margin_scale(width), 1.0, "ширина {width}");
            assert_eq!(edge_scroll_far_margin(width), EDGE_SCROLL_FAR_MARGIN);
            assert_eq!(edge_scroll_near_margin(width), EDGE_SCROLL_NEAR_MARGIN);
        }
    }

    /// Средняя кнопка тащит сцену, её вертикаль инвертирована (`my * -200`).
    #[test]
    fn the_middle_button_drags_the_scene_with_an_inverted_vertical() {
        let commands = run(
            CameraKeys::default(),
            CameraMouse {
                dx_fraction: 0.1,
                dy_fraction: 0.1,
                middle_down: true,
                ..mouse()
            },
        );
        match commands.as_slice() {
            [CameraCommand::Pan {
                right,
                forward,
                zoom,
            }] => {
                assert!((*right - 0.1 * 200.0 * MOUSE_FRAME_NORMALIZER).abs() < 1e-6);
                assert!((*forward + 0.1 * 200.0 * MOUSE_FRAME_NORMALIZER).abs() < 1e-6);
                assert_eq!(*zoom, 0.0);
            }
            other => panic!("expected one pan, got {other:?}"),
        }
    }

    /// Обе кнопки мыши вместе — перетаскивание зума, и они ПОДАВЛЯЮТ орбиту.
    #[test]
    fn two_buttons_drag_the_zoom_instead_of_orbiting() {
        let commands = run(
            CameraKeys::default(),
            CameraMouse {
                dx_fraction: 0.1,
                dy_fraction: 0.2,
                orbit_down: true,
                zoom_drag_down: true,
                ..mouse()
            },
        );
        match commands.as_slice() {
            [CameraCommand::Pan { zoom, .. }] => {
                assert!(
                    (*zoom + 0.3 * 100.0 * MOUSE_FRAME_NORMALIZER).abs() < 1e-6,
                    "{zoom}"
                );
            }
            other => panic!("expected one zoom, got {other:?}"),
        }
        assert!(
            !commands
                .iter()
                .any(|command| matches!(command, CameraCommand::Rotate { .. })),
            "the zoom drag must not also orbit"
        );
    }

    /// Одна кнопка вращает орбитой, и вращение мыши НЕ масштабируется на `dt`: дельты уже покадровые.
    #[test]
    fn one_button_orbits_and_its_rate_ignores_the_frame_time() {
        let mouse = CameraMouse {
            dx_fraction: 0.25,
            dy_fraction: -0.5,
            orbit_down: true,
            ..mouse()
        };
        let commands = camera_commands(CameraKeys::default(), mouse, SCREEN, 0.5, 1.0);
        assert_eq!(
            commands,
            vec![
                CameraCommand::Rotate {
                    delta: 0.25,
                    kind: RotationKind::OrbitYaw
                },
                CameraCommand::Rotate {
                    delta: -0.5,
                    kind: RotationKind::OrbitPitch
                },
            ]
        );
        // Те же дельты при другом времени кадра: доказательство, что `dt` здесь действительно нет.
        assert_eq!(
            camera_commands(CameraKeys::default(), mouse, SCREEN, 0.001, 1.0),
            commands
        );
    }

    /// Средняя кнопка бьёт кнопку орбиты: `else if (!v30)`.
    #[test]
    fn the_middle_button_suppresses_the_orbit() {
        let commands = run(
            CameraKeys::default(),
            CameraMouse {
                dx_fraction: 0.1,
                orbit_down: true,
                middle_down: true,
                ..mouse()
            },
        );
        assert!(
            commands
                .iter()
                .all(|command| matches!(command, CameraCommand::Pan { .. })),
            "got {commands:?}"
        );
    }

    #[test]
    fn camera_speed_scales_every_line() {
        let keys = CameraKeys {
            up: true,
            ..CameraKeys::default()
        };
        let slow = camera_commands(keys, mouse(), SCREEN, 0.5, 1.0);
        let fast = camera_commands(keys, mouse(), SCREEN, 0.5, 3.0);
        match (slow.as_slice(), fast.as_slice()) {
            ([CameraCommand::Pan { forward: a, .. }], [CameraCommand::Pan { forward: b, .. }]) => {
                assert!((b - a * 3.0).abs() < 1e-5, "{a} -> {b}")
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn an_idle_frame_asks_for_nothing() {
        assert!(run(CameraKeys::default(), mouse()).is_empty());
        assert!(camera_commands(
            CameraKeys {
                up: true,
                ..CameraKeys::default()
            },
            mouse(),
            SCREEN,
            f32::NAN,
            1.0
        )
        .is_empty());
    }
}
