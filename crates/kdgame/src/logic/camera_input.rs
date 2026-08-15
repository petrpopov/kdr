//! The original's whole camera input, one frame of it — `kdgame.exe:sub_402CF0`.
//!
//! This module is the TABLE: keys and mouse in, a list of [`CameraCommand`]s out. Nothing here
//! touches the camera or the renderer, so every coefficient below can be tested directly, and
//! `crate::level::scene::GameScene` is the one place that turns a command into a call on
//! [`crate::level::camera::Camera`].
//!
//! # The keys, and how they were identified
//!
//! The recon report left this UNRESOLVED («какие именно скан-коды стоят за `byte_70DD50/51/53/55/58/59`,
//! `byte_70DCBE`, `byte_70DCB2`»). They are not a table lookup at all — they are ARITHMETIC on the
//! held-key array `byte_70DC88[256]`, which `sub_56A420` indexes by DirectInput scan code (that
//! array is already the source of this port's keyboard, M8 block 5):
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
//! So: **arrows pan, PageUp/PageDown tilt, Shift turns the arrows into rotation and the up/down
//! pair into zoom.** Six consecutive globals landing on six consecutive DirectInput arrow-block
//! codes is not a coincidence that could survive being wrong.
//!
//! # What is deliberately NOT here
//!
//! * **The `camera_speed` multiplier is applied by the caller**, from `game.camera_speed`
//!   (`flt_6F1008`, default `1.0` at `0x6F1008`). It multiplies every line below.
//! * **The wheel.** `sub_402CF0` zooms by `wheel * 0.2 * speed * dt` with `wheel` being the RAW
//!   `WM_MOUSEWHEEL` delta (120 per notch), which is frame-rate dependent; this port keeps its own
//!   fixed step ([`crate::level::camera::Camera::ZOOM_PER_WHEEL_NOTCH`]), recorded in
//!   `oracle/KNOWN_DIVERGENCES.md` since the first camera pass.
//! * **The person-camera branch.** With camera mode `2` the mouse routes to `sub_4B8410`/`sub_4B8460`
//!   instead; this port has no such mode yet.

/// Which keys of the original's camera block are down this frame.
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
    /// `DIK_LSHIFT || DIK_RSHIFT` (`byte_70DCB2`, `byte_70DCBE`) — the original's `v37`.
    pub shift: bool,
}

/// The mouse half of one frame of `sub_402CF0`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct CameraMouse {
    /// `dword_70DA48 / screen_width` — the frame's horizontal motion as a FRACTION of the screen,
    /// which is why none of the mouse coefficients depend on resolution.
    pub dx_fraction: f32,
    /// `dword_70DA4C / screen_height`.
    pub dy_fraction: f32,
    /// Cursor position in pixels (`dword_70DA40`, `dword_70DA44`) — for the edge scroll.
    pub cursor: (f32, f32),
    /// `dword_70DA74` — the middle button, which drags the scene.
    pub middle_down: bool,
    /// `dword_70DA68` — the button that orbits.
    pub orbit_down: bool,
    /// `dword_70DA5C` — the button that, TOGETHER with `orbit_down`, drags the zoom.
    pub zoom_drag_down: bool,
}

/// How a rotation command turns — `sub_494A50`'s own four basis codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RotationKind {
    /// `33` = `32 | 1`: tilt around the orbit pivot (`sub_4C5E40`), clamped to `[35°, 89.9°]`.
    OrbitPitch,
    /// `34` = `32 | 2`: turn around the orbit pivot (`sub_4C6180`).
    OrbitYaw,
    /// `17` = `16 | 1`: tilt on the spot (`sub_4C6000`) — what `Shift` selects.
    PitchInPlace,
    /// `18` = `16 | 2`: turn on the spot (`sub_4C62D0`).
    YawInPlace,
}

/// One call the original makes on the camera this frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CameraCommand {
    /// `sub_494800` -> `sub_4C5A90`: `right`/`forward` slide the eye along the flattened basis, and
    /// `zoom` is handed straight to `sub_4C63D0`.
    Pan { right: f32, forward: f32, zoom: f32 },
    /// `sub_494A50(delta, kind)`.
    Rotate { delta: f32, kind: RotationKind },
}

/// Ground-slide rate of the four arrow keys, per second at `camera_speed = 1` — the original's
/// literal `15.0`, multiplied by `speed * dt` at every one of its four sites.
pub const KEY_PAN_UNITS_PER_SECOND: f32 = 15.0;
/// Rate of the screen-edge scroll, `10.0`. Note it is SLOWER than the arrow keys, and note that the
/// original does not gate it on `Shift`.
pub const EDGE_SCROLL_UNITS_PER_SECOND: f32 = 10.0;
/// How close to an edge the cursor must be before the scroll starts, AT THE ORIGINAL'S OWN FRAME.
/// The original tests `< 2.0` on the left/top and `> size − 3` on the right/bottom — an asymmetry
/// reproduced here rather than tidied away, because tidying it would move the trigger by a pixel.
///
/// ⚠️ Не звать напрямую из игрового пути — там [`edge_scroll_near_margin`]. Эта константа
/// осталась мерой ОРИГИНАЛА, и на ней стоят золотые таблицы курсора.
pub const EDGE_SCROLL_NEAR_MARGIN: f32 = 2.0;
/// The other side's margin at the original's own frame: `x > width − 3`.
pub const EDGE_SCROLL_FAR_MARGIN: f32 = 3.0;

/// Ширина обеих полос краевого скролла у оригинала — ровно `3.0` пикселя.
///
/// Мнимая асимметрия «2 против 3» ровно компенсируется тем, что курсор ходит по `[-1, W]`, а не
/// по `[0, W-1]`: слева полоса это `[-1, 2)`, справа — `(W-3, W]`. Разбор — [`crate::logic::cursor`].
pub const EDGE_SCROLL_MARGIN_PIXELS: f32 = 3.0;

/// Кадр, на котором мерены все пиксельные константы оригинала: `sub_46BCE0` навязывает `800×600`
/// на весь экран, других режимов у краевого скролла нет.
pub const NATIVE_FRAME_WIDTH: f32 = 800.0;

/// ⚠️ **РЕШЕНИЕ ПОРТА, а не воспроизведение** (владелец, 2026-08-16;
/// `docs/bugs/2026-08-15-edge-scroll-margin-width.md`, вариант 1).
///
/// Оригинал свои `3.0` пикселя не масштабировал ни подо что — других разрешений у него не было.
/// Окно порта `1600×1200` против родных `800×600` делает ту же полосу **вдвое уже по доле кадра**,
/// а на Retina физический пиксель ещё и вдвое мельче логической точки, которой реально двигается
/// указатель: прицеливаться приходится в ~1.5 логической точки. Отсюда жалоба живого прогона
/// «курсор у края экрана всё ещё надо ловить».
///
/// Множитель берётся не с потолка, а из отношения нынешнего кадра к родному кадру оригинала: на
/// `800` он равен `1` и все три числа вырождаются в буквальные константы оригинала.
///
/// Не финитная и не положительная ширина даёт `1.0` — на вырожденном кадре полоса остаётся родной,
/// а не схлопывается в ноль.
#[must_use]
pub fn edge_scroll_margin_scale(frame_width: f32) -> f32 {
    if frame_width.is_finite() && frame_width > 0.0 {
        frame_width / NATIVE_FRAME_WIDTH
    } else {
        1.0
    }
}

/// Ближняя полоса (левая и верхняя) для кадра шириной `frame_width`.
///
/// `3·k − 1`, потому что полоса это `[-1, порог)`: единица нижней границы курсора
/// ([`crate::logic::cursor::CURSOR_MIN`]) — свойство диапазона, а не ширины кадра, и масштабу
/// не подлежит. При `k = 1` возвращает ровно [`EDGE_SCROLL_NEAR_MARGIN`].
#[must_use]
pub fn edge_scroll_near_margin(frame_width: f32) -> f32 {
    EDGE_SCROLL_MARGIN_PIXELS * edge_scroll_margin_scale(frame_width) - 1.0
}

/// Дальняя полоса (правая и нижняя): `(width − 3·k, width]`. При `k = 1` — ровно
/// [`EDGE_SCROLL_FAR_MARGIN`].
///
/// ⚠️ Множитель считается по ШИРИНЕ кадра и для вертикали тоже: полоса должна остаться квадратной
/// в пикселях, как у оригинала, а не растягиваться вслед за соотношением сторон.
#[must_use]
pub fn edge_scroll_far_margin(frame_width: f32) -> f32 {
    EDGE_SCROLL_MARGIN_PIXELS * edge_scroll_margin_scale(frame_width)
}
/// Radians per second the `Shift`+left/right pair turns through — the original applies its `2.0`
/// on top of `speed * dt`.
pub const KEY_YAW_RADIANS_PER_SECOND: f32 = 2.0;
/// Radians per second PageUp/PageDown tilt through: the original passes `speed * dt` with NO
/// further factor, i.e. exactly `1.0`.
pub const KEY_PITCH_RADIANS_PER_SECOND: f32 = 1.0;
/// Ground units per screen-width of middle-button drag, before the frame normalizer.
pub const DRAG_PAN_UNITS: f32 = 200.0;
/// Zoom units per screen-width of the two-button drag.
pub const DRAG_ZOOM_UNITS: f32 = 100.0;
/// What every MOUSE path is multiplied by instead of `dt` — the original's `0.033333335`, i.e.
/// `1/30`, a fixed "per 30 fps frame" normalizer rather than real elapsed time. Reproduced as-is:
/// it makes mouse dragging frame-rate INDEPENDENT (the motion is already per-frame), which is
/// correct, unlike the wheel path.
pub const MOUSE_FRAME_NORMALIZER: f32 = 0.033_333_335;

/// One frame of `sub_402CF0`, in the original's own order.
///
/// `speed` is `game.camera_speed`; `dt_seconds` the frame time; `screen` the frame size in pixels
/// (only the edge scroll uses it — the mouse deltas arrive already divided by it).
///
/// Order matters and is preserved: the original issues several independent `sub_494800` calls in a
/// frame where two keys are down, rather than summing them into one vector, and each of those
/// re-derives the flattened basis from a camera the previous call already moved.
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

    // 1. Middle button drags the scene. Note the INVERTED vertical: `v21 = my * -200`.
    if mouse.middle_down && (mouse.dx_fraction != 0.0 || mouse.dy_fraction != 0.0) {
        out.push(pan(
            mouse.dx_fraction * DRAG_PAN_UNITS * mouse_step,
            -mouse.dy_fraction * DRAG_PAN_UNITS * mouse_step,
        ));
    }

    // 2. Arrows WITHOUT Shift slide along the ground.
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

    // 3. The edge scroll, which `Shift` does NOT gate. Пороги масштабируются по кадру — решение
    //    ПОРТА, см. `edge_scroll_margin_scale`; у оригинала множитель всегда единица.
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

    // 4. Shift picks basis 16 (on the spot) over 32 (orbit) for everything that rotates.
    let (pitch_kind, yaw_kind) = if keys.shift {
        (RotationKind::PitchInPlace, RotationKind::YawInPlace)
    } else {
        (RotationKind::OrbitPitch, RotationKind::OrbitYaw)
    };

    // 5. PageUp / PageDown tilt, with or without Shift.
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

    // 6. Arrows WITH Shift turn instead of sliding -- left/right yaw...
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

    // 7. Mouse buttons: both together drag the zoom, one alone orbits.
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

    // 8. And up/down WITH Shift are the vertical pair, which `sub_4C5A90` routes to the zoom.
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
    /// A cursor parked in the middle, so the edge scroll never fires unless a test asks for it.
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

    /// `Shift` is the whole modifier: the same four keys stop sliding and start turning.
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

    /// Basis `32` against basis `16` — the only thing `Shift` changes about a rotation.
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

    /// The edge scroll runs at 10 units, not the arrows' 15, and `Shift` does not stop it — both
    /// facts are the original's, and both are easy to "tidy" wrongly.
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

    /// ⭐ На РОДНОМ кадре оригинала множитель равен единице, и все три числа обязаны выродиться в
    /// буквальные константы: `< 2` с одной стороны, `> size − 3` с другой. Это и есть страховка
    /// от того, что масштаб порта незаметно сдвинет поведение там, где оно измерено.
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

    /// ⚠️ **РЕШЕНИЕ ПОРТА.** На кадре шире родного полоса растёт пропорционально, чтобы остаться
    /// той же ДОЛЕЙ кадра: на `1600` — шесть пикселей вместо трёх. Асимметрия при этом сохраняется
    /// целиком, потому что единица нижней границы курсора масштабу не подлежит.
    #[test]
    fn a_wider_frame_widens_both_margins_by_the_same_ratio() {
        assert_eq!(edge_scroll_margin_scale(1600.0), 2.0);
        assert_eq!(edge_scroll_far_margin(1600.0), 6.0);
        assert_eq!(edge_scroll_near_margin(1600.0), 5.0);
        // Обе полосы — по-прежнему ровно `3·k` пикселя шириной: слева `[-1, 3k-1)`, справа
        // `(W-3k, W]`. Проверяется вычитанием, а не глазом.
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

    /// The middle button drags the scene, and its vertical is inverted (`my * -200`).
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

    /// Both mouse buttons together are the zoom drag, and they SUPPRESS the orbit.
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

    /// One button alone orbits, and the mouse's rotation is NOT scaled by `dt` — the deltas are
    /// already per-frame.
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
        // Same deltas at a different frame time -- proof the `dt` is genuinely absent here.
        assert_eq!(
            camera_commands(CameraKeys::default(), mouse, SCREEN, 0.001, 1.0),
            commands
        );
    }

    /// The middle button beats the orbit button: `else if (!v30)`.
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
