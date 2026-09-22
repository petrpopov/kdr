//! ⭐⭐ **Живой прогон 2026-08-19, находка 3.3: «фигурка хакера пропала с места, где стоит кольцо,
//! и торчит из-под HUD в точке высадки; пошёл — вернулась».**
//!
//! Порт хранит место тела ДВАЖДЫ: логически в `PopulationPlacement::position` (по нему рисуется
//! кольцо выделения, по нему считается путь) и в рендере, в инстансах, построенных из
//! `PreparedLevel::characters` — а это слепок ЗАГРУЗКИ. Скриптовый спавн и снятие тела роняют
//! `GameScene::gpu`, следующий кадр собирает уровень заново, и все фигуры возвращаются туда, где
//! стояли при загрузке. Ходьба этого не показывала только потому, что она каждый кадр пушит
//! трансформ заново.
//!
//! ⛔ У оригинала такого расхождения нет по устройству: модель — часть сущности (`GraphHuman`), у
//! сущности одно место. Значит порт обязан заново сообщать рендеру живые места после пересборки.
//!
//! Тест идёт настоящим путём: `GpuScene::render` (тот же вызов, что делает оконный драйвер), между
//! кадрами — настоящая ходьба, и настоящая пересборка через скриптовый спавн.
//!
//! ⭐ **Дефект L15, 2026-08-19** — тот же слепок, другая половина: «присел, сдал ход; после хода ИИ
//! иконка в HUD показывает, что он сидит, а фигурка стоит и ходит стоячей анимацией». Строка
//! матрицы клипов (`sub_449800`) и предмет в руке (`sub_548020`) — такие же РАЗОВЫЕ пуши, как
//! место, и пересборка теряла их ровно так же. Второй тест этого файла сторожит стойку.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use kdgame::level::scene::GameScene;
use kdgame::logic::movement::walking_speed;
use kdgame::logic::path::PassField;
use kdgame::logic::spawn::Section;
use kdgame::model::species::Action;
use kdgame::shell::Assets;
use skin_ui::audio::SoundPlayer;
use skin_ui::scene::{GpuFrame, GpuScene, SceneCtx, UiElementState, UiEvent};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use winit::keyboard::KeyCode;

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const WIDTH: u32 = 320;
const HEIGHT: u32 = 240;

struct SilentPlayer;

impl SoundPlayer for SilentPlayer {
    fn play_oneshot(&self, _path: &std::path::Path) {}
}

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_GAME_DIR))
}

fn corpus_available() -> bool {
    if game_dir().is_dir() {
        return true;
    }
    if std::env::var_os("KDR_GAME_DIR").is_some() {
        panic!("KDR_GAME_DIR points at something that is not a game install");
    }
    false
}

fn test_device() -> Option<(wgpu::Device, wgpu::Queue)> {
    pollster::block_on(async {
        let instance = wgpu::Instance::default();
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                force_fallback_adapter: false,
                compatible_surface: None,
            })
            .await?;
        adapter
            .request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("level-rebuild-transforms"),
                    required_features: wgpu::Features::empty(),
                    required_limits: adapter.limits(),
                    memory_hints: wgpu::MemoryHints::MemoryUsage,
                },
                None,
            )
            .await
            .ok()
    })
}

/// Один настоящий кадр сцены — тот же `GpuScene::render`, что зовёт оконный драйвер.
fn render_frame(scene: &mut GameScene, device: &wgpu::Device, queue: &wgpu::Queue) {
    let color = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("rebuild-color"),
        size: wgpu::Extent3d {
            width: WIDTH,
            height: HEIGHT,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let view = color.create_view(&Default::default());
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut encoder = device.create_command_encoder(&Default::default());
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    let mut frame = GpuFrame {
        device,
        queue,
        encoder: &mut encoder,
        color: &view,
        format: FORMAT,
        width: WIDTH,
        height: HEIGHT,
        scale_factor: 1.0,
    };
    scene.render(&mut ctx, &mut frame);
    queue.submit([encoder.finish()]);
    let _ = device.poll(wgpu::Maintain::Wait);
}

/// Один настоящий ТАКТ сцены — тот же `GpuScene::tick`, что зовёт оконный драйвер. Он и двигает
/// часы уровня, и крутит стреляющую деятельность.
fn tick_frame(scene: &mut GameScene, dt: Duration) {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    scene.tick(dt, &mut ctx);
}

/// Нажать клавишу настоящим событием ввода — тот же путь, каким её получает игра.
fn press(scene: &mut GameScene, code: KeyCode) {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    scene.on_event(
        UiEvent::Key {
            code,
            state: UiElementState::Pressed,
            repeat: false,
        },
        &mut ctx,
    );
}

#[test]
fn a_rebuilt_level_keeps_every_body_where_the_game_thinks_it_is() {
    if !corpus_available() {
        eprintln!("skip: KDR corpus not mounted");
        return;
    }
    let Some((device, queue)) = test_device() else {
        eprintln!("skip: no wgpu adapter");
        return;
    };
    let assets = Rc::new(Assets::new(game_dir()));
    let Ok(mut scene) = GameScene::load(assets, "h_house") else {
        eprintln!("skip: h_house did not load");
        return;
    };

    // Первый кадр собирает уровень.
    render_frame(&mut scene, &device, &queue);

    // Тело, у которого есть чем ходить — тот же отбор, что у `tests/logic_movement.rs`.
    let Some((index, start_hex)) = scene
        .bodies()
        .find(|(_, placement)| placement.movement.is_some() && placement.walk_speed.is_some())
        .map(|(index, placement)| (index, placement.hex))
    else {
        eprintln!("skip: h_house offered no body with a walk speed");
        return;
    };
    let start = scene
        .debug_body_world_position(index)
        .expect("у тела есть место");

    // Самая далёкая достижимая клетка ЕГО собственного поля проходимости — на той же таблице,
    // которую читает настоящий клик (`GameScene::debug_sealed_grid`).
    let sealed = scene
        .debug_sealed_grid()
        .expect("у уровня есть сетка")
        .clone();
    let grid = scene.debug_grid().expect("у уровня есть сетка").clone();
    let field = PassField::compute(&sealed, start_hex, |_| None);
    let Some(target_hex) = (0..grid.hexes.len())
        .filter_map(|hex| field.distance(hex).map(|distance| (distance, hex)))
        .max_by_key(|&(distance, hex)| (distance, hex))
        .map(|(_, hex)| hex)
        .filter(|&hex| hex != start_hex)
    else {
        eprintln!("skip: nowhere to walk on h_house");
        return;
    };
    scene.set_possess_any(true);
    assert!(scene.debug_select_by_hex(start_hex), "тело выделяется");
    scene.debug_set_cursor_hex(Some(target_hex));
    scene.debug_start_move();
    for _ in 0..2000 {
        scene.debug_advance_movement(Duration::from_millis(16));
        if scene.active_movement_transform().is_none() {
            break;
        }
    }
    let walked = scene
        .debug_body_world_position(index)
        .expect("у тела есть место");
    let moved = (walked[0] - start[0]).hypot(walked[1] - start[1]);
    assert!(
        moved > 1.0,
        "тест бессмыслен, если тело не сдвинулось: было {start:?}, стало {walked:?}"
    );

    // Кадр после ходьбы: фигура обязана стоять там, где тело.
    render_frame(&mut scene, &device, &queue);
    let drawn = scene
        .debug_drawn_body_position(index)
        .expect("тело рисуется");
    assert!(
        (drawn[0] - walked[0]).abs() < 1e-3 && (drawn[1] - walked[1]).abs() < 1e-3,
        "фигура и тело разошлись сразу после ходьбы: тело {walked:?}, фигура {drawn:?}"
    );

    // ⭐ А теперь ПЕРЕСБОРКА — то, что делает скриптовый спавн: `GameScene::gpu` роняется, и
    // следующий кадр строит инстансы заново из слепка загрузки.
    scene.debug_rebuild_level_next_frame();
    render_frame(&mut scene, &device, &queue);
    let after = scene
        .debug_drawn_body_position(index)
        .expect("тело рисуется и после пересборки");
    assert!(
        (after[0] - walked[0]).abs() < 1e-3 && (after[1] - walked[1]).abs() < 1e-3,
        "после пересборки фигура уехала туда, где тело стояло при ЗАГРУЗКЕ: тело {walked:?}, \
         фигура {after:?} (при загрузке было {start:?})"
    );
}

/// ⭐⭐ **Дефект L15.** Присесть настоящей клавишей, дать кадр, пересобрать уровень — и потребовать,
/// чтобы фигура играла ТУ ЖЕ строку матрицы клипов, а не стоячую из слепка загрузки.
///
/// Владелец увидел это так: HUD показывает «сидит», фигура стоит и ходит стоячей анимацией.
#[test]
fn a_rebuilt_level_keeps_the_stance_row_every_body_is_actually_in() {
    if !corpus_available() {
        eprintln!("skip: KDR corpus not mounted");
        return;
    }
    let Some((device, queue)) = test_device() else {
        eprintln!("skip: no wgpu adapter");
        return;
    };
    let assets = Rc::new(Assets::new(game_dir()));
    let Ok(mut scene) = GameScene::load(assets, "h_house") else {
        eprintln!("skip: h_house did not load");
        return;
    };

    // Первый кадр собирает уровень.
    render_frame(&mut scene, &device, &queue);

    // Тело, которое умеет садиться и у которого приседной шаг ОТЛИЧАЕТСЯ от стоячего: без этого
    // «строка сменилась» нечем отличить от «строка та же» (`tests/logic_stance.rs` требует того же
    // и по той же причине).
    let Some((index, hex)) = scene
        .bodies()
        .find(|(index, placement)| {
            placement.section == Section::People
                && placement.can_crouch()
                && placement.walk_speed.is_some()
                && placement.crouch_walk_speed.is_some()
                && placement.crouch_walk_speed != placement.walk_speed
                && scene.debug_drawn_stance_pools(*index).is_some()
        })
        .map(|(index, placement)| (index, placement.hex))
    else {
        eprintln!("skip: h_house offered no drawn body with a measurably different Sit block");
        return;
    };
    let crouch_walk_speed = scene.body(index).crouch_walk_speed.expect("отобрано выше");

    let standing = scene
        .debug_drawn_stance_pools(index)
        .expect("тело рисуется");

    // Присед НАСТОЯЩЕЙ клавишей (`S` -> `HudAction::ToggleCrouch` -> `Switch2Sit`), по выделенному
    // телу — то же, что делает игрок.
    scene.set_possess_any(true);
    assert!(scene.debug_select_by_hex(hex), "тело выделяется");
    press(&mut scene, KeyCode::KeyS);
    assert!(
        scene.body(index).stance.is_crouching(),
        "клавиша `S` обязана посадить выделенное тело"
    );
    render_frame(&mut scene, &device, &queue);

    let crouched = scene
        .debug_drawn_stance_pools(index)
        .expect("тело рисуется");
    assert!(
        !Arc::ptr_eq(&standing.walk, &crouched.walk),
        "кадр после приседа обязан был отдать рендеру ДРУГУЮ строку матрицы клипов"
    );
    // Независимый якорь: то, что рендер держит, — это действительно приседной шаг тела, а не
    // «какая-то другая» строка.
    let drawn_speed = crouched
        .walk
        .first()
        .map(|clip| walking_speed(clip, scene.debug_anispeed()))
        .expect("у приседного шага есть клип: отбор требовал `crouch_walk_speed`");
    assert!(
        (drawn_speed - crouch_walk_speed).abs() <= f32::EPSILON * 8.0,
        "нарисованный шаг {drawn_speed} u/s не совпал с приседным шагом тела {crouch_walk_speed} u/s"
    );

    // ⭐ ПЕРЕСБОРКА — то, что на `china_town` делает каждый ход `_bus_turn.act`.
    scene.debug_rebuild_level_next_frame();
    render_frame(&mut scene, &device, &queue);

    let after = scene
        .debug_drawn_stance_pools(index)
        .expect("тело рисуется и после пересборки");
    for (name, before, now) in [
        ("stay", &crouched.stay, &after.stay),
        ("lazy", &crouched.lazy, &after.lazy),
        ("walk", &crouched.walk, &after.walk),
        ("run", &crouched.run, &after.run),
        ("turn", &crouched.turn, &after.turn),
        ("shoot", &crouched.shoot, &after.shoot),
        ("shoot_recoil", &crouched.shoot_recoil, &after.shoot_recoil),
    ] {
        assert!(
            Arc::ptr_eq(before, now),
            "после пересборки пул `{name}` вернулся к слепку загрузки: тело по логике сидит \
             (HUD рисует «сидит»), а фигура играет стоячую строку"
        );
    }
}

/// ⭐⭐ **`R4d`: ЧЕТВЁРТЫЙ разовый пуш — текущее движение.**
///
/// Остаток расхождения строки `L15`, записанный в `oracle/KNOWN_DIVERGENCES.md` дословно: «клип
/// выстрела, смерти или боли, застигнутый пересборкой, пропадает — а идущее тело чинится само,
/// потому что ходьба пушит действие каждый кадр». Идущее тело сторожить бесполезно ровно по этой
/// причине; сторожится ВЫСТРЕЛ — единственный длинный клип, который порт заказывает разово.
///
/// Пересборка идёт кадром БЕЗ такта, чтобы стреляющая деятельность не успела заказать движение
/// заново: восстановить обязана сама пересборка, из записи, а не следующий заказ.
#[test]
fn a_rebuilt_level_keeps_the_clip_a_body_is_in_the_middle_of() {
    if !corpus_available() {
        eprintln!("skip: KDR corpus not mounted");
        return;
    }
    let Some((device, queue)) = test_device() else {
        eprintln!("skip: no wgpu adapter");
        return;
    };
    let assets = Rc::new(Assets::new(game_dir()));
    let Ok(mut scene) = GameScene::load(assets, "h_house") else {
        eprintln!("skip: h_house did not load");
        return;
    };
    render_frame(&mut scene, &device, &queue);

    // Пара, чей выстрел настоящая фабрика принимает: перебор по НОМЕРАМ тел, как в реестре.
    let numbers: Vec<usize> = scene.body_numbers().collect();
    let mut pair = None;
    'search: for shooter in numbers.iter().copied() {
        if scene.debug_drawn_body_index(shooter).is_none() {
            continue;
        }
        for target in numbers.iter().copied() {
            if shooter == target || scene.body(target).health.is_none() {
                continue;
            }
            let full = scene.body(target).health;
            scene.body_mut(shooter).current_mp = Some(500);
            let fired = scene.debug_fire_between(shooter, target);
            scene.debug_finish_shot();
            scene.body_mut(target).health = full;
            if fired {
                pair = Some((shooter, target));
                break 'search;
            }
        }
    }
    let Some((shooter, target)) = pair else {
        eprintln!("skip: h_house offered no accepted shot");
        return;
    };

    // Настоящий выстрел, доведённый до середины НАСТОЯЩИМИ кадрами (такт + отрисовка).
    let full = scene.body(target).health;
    scene.body_mut(shooter).current_mp = Some(500);
    assert!(
        scene.debug_fire_between(shooter, target),
        "та же пара обязана выстрелить второй раз"
    );
    let mut caught = None;
    for _ in 0..600 {
        tick_frame(&mut scene, Duration::from_millis(16));
        render_frame(&mut scene, &device, &queue);
        if let Some(playing) = scene.debug_body_playing(shooter) {
            if playing.action() != Action::Stay {
                caught = Some(playing);
                break;
            }
        }
        if !scene.debug_shot_playing() {
            break;
        }
    }
    scene.body_mut(target).health = full;
    let Some(playing) = caught else {
        eprintln!("skip: the shot never asked for a clip of its own on this pair");
        return;
    };
    let before = scene
        .debug_drawn_action(shooter)
        .expect("стреляющее тело рисуется");
    assert_eq!(
        before.0,
        playing.action(),
        "до пересборки рендер играет ровно то, что говорит запись"
    );

    // ⭐ ПЕРЕСБОРКА посреди клипа — то, что на `china_town` делает каждый ход `_bus_turn.act`.
    // Без такта: заказать движение заново в этом кадре некому.
    scene.debug_rebuild_level_next_frame();
    render_frame(&mut scene, &device, &queue);

    let after = scene
        .debug_drawn_action(shooter)
        .expect("тело рисуется и после пересборки");
    assert_eq!(
        after.0, before.0,
        "клип, застигнутый пересборкой, пропал: было {before:?}, стало {after:?}"
    );
    assert!(
        (after.1 - before.1).abs() < 1e-4,
        "клип начался заново вместо того, чтобы продолжиться: было с {}, стало с {}",
        before.1,
        after.1
    );
}

/// ⭐ **`R4d`: пересборка не зависит от того, сколько пушей было до неё.**
///
/// Проекция обязана строиться ИЗ ЗАПИСЕЙ, а не донашивать накопленное: два одинаковых заказа
/// подряд дают тот же кадр, что один. Сторожит ровно то, чем разовый пуш и опасен — что состояние
/// зависит от истории вызовов, а не от состояния мира.
#[test]
fn a_rebuild_does_not_depend_on_how_many_pushes_came_before_it() {
    if !corpus_available() {
        eprintln!("skip: KDR corpus not mounted");
        return;
    }
    let Some((device, queue)) = test_device() else {
        eprintln!("skip: no wgpu adapter");
        return;
    };
    let assets = Rc::new(Assets::new(game_dir()));
    let Ok(mut scene) = GameScene::load(assets, "h_house") else {
        eprintln!("skip: h_house did not load");
        return;
    };
    render_frame(&mut scene, &device, &queue);

    let Some((index, hex)) = scene
        .bodies()
        .find(|(index, placement)| {
            placement.section == Section::People
                && placement.can_crouch()
                && scene.debug_drawn_stance_pools(*index).is_some()
        })
        .map(|(index, placement)| (index, placement.hex))
    else {
        eprintln!("skip: h_house offered no drawn body that can crouch");
        return;
    };
    scene.set_possess_any(true);
    assert!(scene.debug_select_by_hex(hex), "тело выделяется");
    // Слепок ЗАГРУЗКИ: то, к чему пересборка откатилась бы, не переустанови она ничего. Без этого
    // якоря сравнение «один пуш против двух» прошло бы и на двух откатах к слепку.
    let snapshot = scene
        .debug_drawn_stance_pools(index)
        .expect("тело рисуется");

    // Один заказ приседа, кадр, пересборка, кадр — снимок «одного пуша».
    press(&mut scene, KeyCode::KeyS);
    render_frame(&mut scene, &device, &queue);
    scene.debug_rebuild_level_next_frame();
    render_frame(&mut scene, &device, &queue);
    let once = scene
        .debug_drawn_stance_pools(index)
        .expect("тело рисуется");
    assert!(
        !Arc::ptr_eq(&snapshot.walk, &once.walk),
        "пересборка откатила строку к слепку загрузки — сравнивать «один пуш против двух» \
         бессмысленно, пока не переустановлен ни один"
    );
    let once_position = scene
        .debug_drawn_body_position(index)
        .expect("тело рисуется");
    let once_playing = scene.debug_body_playing(index).map(|play| play.action());

    // Два заказа подряд (встать, снова сесть — то же состояние мира) и снова пересборка.
    press(&mut scene, KeyCode::KeyS);
    render_frame(&mut scene, &device, &queue);
    press(&mut scene, KeyCode::KeyS);
    render_frame(&mut scene, &device, &queue);
    assert!(
        scene.body(index).stance.is_crouching(),
        "мир обязан прийти в то же состояние, иначе сравнивать нечего"
    );
    scene.debug_rebuild_level_next_frame();
    render_frame(&mut scene, &device, &queue);

    let twice = scene
        .debug_drawn_stance_pools(index)
        .expect("тело рисуется");
    for (name, one, two) in [
        ("stay", &once.stay, &twice.stay),
        ("walk", &once.walk, &twice.walk),
        ("turn", &once.turn, &twice.turn),
    ] {
        assert!(
            Arc::ptr_eq(one, two),
            "пул `{name}` после пересборки зависит от числа пушей до неё"
        );
    }
    assert_eq!(
        once_position,
        scene
            .debug_drawn_body_position(index)
            .expect("тело рисуется"),
        "место после пересборки зависит от числа пушей до неё"
    );
    assert_eq!(
        once_playing,
        scene.debug_body_playing(index).map(|play| play.action()),
        "движение после пересборки зависит от числа пушей до неё"
    );
}

/// ⭐ **`R4d`: заказ ТОГО ЖЕ движения не сдвигает отсчёт клипа** — ранний выход `sub_448B40`
/// `[ДИЗ 0x448BA3..0x448BAD]`, перенесённый в логику (`crate::logic::idle::should_restart`).
///
/// Ходок пушит `Walk` КАЖДЫЙ кадр, и без этого гейта запись отмечала бы «клип начат сейчас» каждый
/// кадр — а значит пересборка вернула бы шагающему телу клип с нулевой фазы. Проверяется на
/// настоящей ходьбе настоящими тактами: пока строка не меняется, отсчёт обязан стоять.
#[test]
fn a_repeated_request_for_the_same_action_does_not_move_the_clips_start() {
    if !corpus_available() {
        eprintln!("skip: KDR corpus not mounted");
        return;
    }
    let Some((device, queue)) = test_device() else {
        eprintln!("skip: no wgpu adapter");
        return;
    };
    let assets = Rc::new(Assets::new(game_dir()));
    let Ok(mut scene) = GameScene::load(assets, "h_house") else {
        eprintln!("skip: h_house did not load");
        return;
    };
    render_frame(&mut scene, &device, &queue);

    let Some((index, start_hex)) = scene
        .bodies()
        .find(|(index, placement)| {
            placement.movement.is_some()
                && placement.walk_speed.is_some()
                && scene.debug_drawn_body_index(*index).is_some()
        })
        .map(|(index, placement)| (index, placement.hex))
    else {
        eprintln!("skip: h_house offered no drawn body with a walk speed");
        return;
    };
    let sealed = scene
        .debug_sealed_grid()
        .expect("у уровня есть сетка")
        .clone();
    let grid = scene.debug_grid().expect("у уровня есть сетка").clone();
    let field = PassField::compute(&sealed, start_hex, |_| None);
    let Some(target_hex) = (0..grid.hexes.len())
        .filter_map(|hex| field.distance(hex).map(|distance| (distance, hex)))
        .max_by_key(|&(distance, hex)| (distance, hex))
        .map(|(_, hex)| hex)
        .filter(|&hex| hex != start_hex)
    else {
        eprintln!("skip: nowhere to walk on h_house");
        return;
    };
    scene.set_possess_any(true);
    assert!(scene.debug_select_by_hex(start_hex), "тело выделяется");
    scene.debug_set_cursor_hex(Some(target_hex));
    scene.debug_start_move();

    // ⛔ Номер ПЕРЕИСПОЛЬЗУЕТСЯ (`R4c`): скриптовый `disappear` на h_house снимает тела в первые
    // же кадры, и освободившийся номер достаётся новому жильцу. Сравнивать отсчёт клипа через
    // такую подмену бессмысленно, поэтому личность тела сторожится его собственным именем.
    let walker_name = scene.body(index).sys_name.clone();
    let mut previous: Option<(Action, f32)> = None;
    let mut same_action_frames = 0_u32;
    for _ in 0..400 {
        tick_frame(&mut scene, Duration::from_millis(16));
        render_frame(&mut scene, &device, &queue);
        if scene.try_body(index).map(|body| body.sys_name.as_str()) != Some(walker_name.as_str()) {
            break;
        }
        let Some(playing) = scene.debug_body_playing(index) else {
            continue;
        };
        let now = (playing.action(), playing.since_clock());
        if let Some(before) = previous {
            if before.0 == now.0 {
                same_action_frames += 1;
                assert!(
                    (now.1 - before.1).abs() < 1e-6,
                    "заказ той же строки `{:?}` сдвинул отсчёт клипа: было с {}, стало с {} — \
                     ранний выход `sub_448B40` не сработал",
                    now.0,
                    before.1,
                    now.1
                );
            }
        }
        previous = Some(now);
        if !scene.is_moving() {
            break;
        }
    }
    assert!(
        same_action_frames >= 3,
        "тело не прошло подряд ни трёх кадров с одной строкой — проверять нечего"
    );
}

/// ⭐ **`R4d`: труп переживает пересборку и остаётся там, где упал.**
///
/// Запись из реестра смерть снимает (`R4c`), так что все сборщики пересборки берут труп из его
/// дома. Проверка настоящими кадрами: отойти от точки загрузки, умереть, пересобрать — и
/// потребовать, чтобы фигура осталась на месте гибели.
#[test]
fn a_corpse_survives_the_rebuild_where_it_fell() {
    if !corpus_available() {
        eprintln!("skip: KDR corpus not mounted");
        return;
    }
    let Some((device, queue)) = test_device() else {
        eprintln!("skip: no wgpu adapter");
        return;
    };
    let assets = Rc::new(Assets::new(game_dir()));
    let Ok(mut scene) = GameScene::load(assets, "h_house") else {
        eprintln!("skip: h_house did not load");
        return;
    };
    render_frame(&mut scene, &device, &queue);

    let Some((index, start_hex)) = scene
        .bodies()
        .find(|(index, placement)| {
            placement.movement.is_some()
                && placement.walk_speed.is_some()
                && scene.debug_drawn_body_index(*index).is_some()
        })
        .map(|(index, placement)| (index, placement.hex))
    else {
        eprintln!("skip: h_house offered no drawn body with a walk speed");
        return;
    };
    let drawn = scene.debug_drawn_body_index(index).expect("отобрано выше");
    let spawned_at = scene
        .debug_drawn_body_position(index)
        .expect("тело рисуется");

    let sealed = scene
        .debug_sealed_grid()
        .expect("у уровня есть сетка")
        .clone();
    let grid = scene.debug_grid().expect("у уровня есть сетка").clone();
    let field = PassField::compute(&sealed, start_hex, |_| None);
    let Some(target_hex) = (0..grid.hexes.len())
        .filter_map(|hex| field.distance(hex).map(|distance| (distance, hex)))
        .max_by_key(|&(distance, hex)| (distance, hex))
        .map(|(_, hex)| hex)
        .filter(|&hex| hex != start_hex)
    else {
        eprintln!("skip: nowhere to walk on h_house");
        return;
    };
    scene.set_possess_any(true);
    assert!(scene.debug_select_by_hex(start_hex), "тело выделяется");
    scene.debug_set_cursor_hex(Some(target_hex));
    scene.debug_start_move();
    for _ in 0..2000 {
        scene.debug_advance_movement(Duration::from_millis(16));
        if scene.active_movement_transform().is_none() {
            break;
        }
    }
    render_frame(&mut scene, &device, &queue);
    let fell_at = scene
        .debug_drawn_body_position(index)
        .expect("тело рисуется");
    assert!(
        (fell_at[0] - spawned_at[0]).hypot(fell_at[1] - spawned_at[1]) > 1.0,
        "тест бессмыслен, если тело не отошло от точки загрузки"
    );

    scene.debug_kill_body(index, None);
    assert!(
        scene.try_body(index).is_none(),
        "стратегия человека отвечает 1 — записи больше нет"
    );
    let laid = scene.debug_corpse_display(index);
    assert_eq!(laid.len(), 1, "труп лёг ровно один раз");
    assert_eq!(laid[0].0, Some(drawn), "в доме лежит номер РИСУЕМОГО тела");

    // ⭐ ПЕРЕСБОРКА: у трупа записи в реестре уже нет, и ехать в сборщики он обязан из дома.
    scene.debug_rebuild_level_next_frame();
    render_frame(&mut scene, &device, &queue);

    let after = scene
        .debug_gpu_body_position(drawn)
        .expect("труп рисуется и после пересборки");
    assert!(
        (after[0] - fell_at[0]).abs() < 1e-3 && (after[1] - fell_at[1]).abs() < 1e-3,
        "после пересборки труп уехал в точку загрузки: упал в {fell_at:?}, оказался в {after:?} \
         (загружался в {spawned_at:?})"
    );
}

/// ⭐ **`R4d`: тело, погибшее НА ХОДУ, перестаёт перебирать ногами — и продолжает не перебирать
/// после пересборки.**
///
/// ⛔ Дефект, найденный проверкой `R4c`: [`GameScene::retire_dead_body`] ставит
/// `just_stopped_movement`, а следом снимает запись, — и единственный пуш, который останавливал
/// клип (`Action::Stay`), терялся на переводе номера в рисуемое тело. Труп крутил ходьбу.
///
/// Правильный ответ взят не из «поставим Stay», а из оригинала: `[ДИЗ 0x5823B0..0x5823B9]`
/// стратегия гибели играет движение №3, строку `Death` ([`kdgame::logic::shoot_activity::
/// ANIM_DEATH`]).
#[test]
fn a_body_killed_mid_walk_stops_playing_the_walk_clip() {
    if !corpus_available() {
        eprintln!("skip: KDR corpus not mounted");
        return;
    }
    let Some((device, queue)) = test_device() else {
        eprintln!("skip: no wgpu adapter");
        return;
    };
    let assets = Rc::new(Assets::new(game_dir()));
    let Ok(mut scene) = GameScene::load(assets, "h_house") else {
        eprintln!("skip: h_house did not load");
        return;
    };
    render_frame(&mut scene, &device, &queue);

    let Some((index, start_hex)) = scene
        .bodies()
        .find(|(index, placement)| {
            placement.movement.is_some()
                && placement.walk_speed.is_some()
                && scene.debug_drawn_body_index(*index).is_some()
        })
        .map(|(index, placement)| (index, placement.hex))
    else {
        eprintln!("skip: h_house offered no drawn body with a walk speed");
        return;
    };
    let drawn = scene.debug_drawn_body_index(index).expect("отобрано выше");
    let sealed = scene
        .debug_sealed_grid()
        .expect("у уровня есть сетка")
        .clone();
    let grid = scene.debug_grid().expect("у уровня есть сетка").clone();
    let field = PassField::compute(&sealed, start_hex, |_| None);
    let Some(target_hex) = (0..grid.hexes.len())
        .filter_map(|hex| field.distance(hex).map(|distance| (distance, hex)))
        .max_by_key(|&(distance, hex)| (distance, hex))
        .map(|(_, hex)| hex)
        .filter(|&hex| hex != start_hex)
    else {
        eprintln!("skip: nowhere to walk on h_house");
        return;
    };
    scene.set_possess_any(true);
    assert!(scene.debug_select_by_hex(start_hex), "тело выделяется");
    scene.debug_set_cursor_hex(Some(target_hex));
    scene.debug_start_move();
    // Несколько кадров ПОСРЕДИ ходьбы: рендеру уже сказали, что тело шагает.
    for _ in 0..6 {
        scene.debug_advance_movement(Duration::from_millis(16));
        render_frame(&mut scene, &device, &queue);
    }
    assert!(scene.is_moving(), "тело обязано быть в середине ходьбы");
    let walking = scene
        .debug_drawn_action(index)
        .expect("идущее тело рисуется");
    assert_eq!(
        walking.0,
        Action::Walk,
        "до смерти рендер играет ходьбу — иначе проверять нечего"
    );

    scene.debug_kill_body(index, None);
    render_frame(&mut scene, &device, &queue);
    let dead = scene
        .debug_gpu_action(drawn)
        .expect("труп рисуется и после смерти");
    assert_ne!(
        dead.0,
        Action::Walk,
        "тело погибло на ходу и продолжает перебирать ногами"
    );

    // ...и пересборка это не теряет: движение трупа едет из его дома.
    scene.debug_rebuild_level_next_frame();
    render_frame(&mut scene, &device, &queue);
    let after = scene
        .debug_gpu_action(drawn)
        .expect("труп рисуется и после пересборки");
    assert_eq!(
        after.0, dead.0,
        "после пересборки труп вернулся к строке слепка загрузки: было {dead:?}, стало {after:?}"
    );
}

/// ⭐ **KDR-41: труп играет КЛИП СМЕРТИ — выбранный один раз, — и переигрывает его же через любое
/// число пересборок.**
///
/// Строка `Death` у порта теперь резолвится (`StancePools::death`), стратегия гибели заказывает её
/// (`[ДИЗ 0x5823B0..0x5823B9]`), а вариант клипа — `+0x160` оригинала (`[ДИЗ 0x44A107..0x44A10E]`)
/// — выбирается при смерти и едет в доме показа. Без этого труп менял бы позу смерти при каждом
/// переезде автобуса: на `china_town` `_bus_turn.act` пересобирает уровень КАЖДЫЙ ход.
#[test]
fn a_corpse_plays_a_death_clip_that_survives_every_rebuild() {
    if !corpus_available() {
        eprintln!("skip: KDR corpus not mounted");
        return;
    }
    let Some((device, queue)) = test_device() else {
        eprintln!("skip: no wgpu adapter");
        return;
    };
    let assets = Rc::new(Assets::new(game_dir()));
    let Ok(mut scene) = GameScene::load(assets, "h_house") else {
        eprintln!("skip: h_house did not load");
        return;
    };
    render_frame(&mut scene, &device, &queue);

    // Рисуемое тело с непустой death-ячейкой (`army.txt`: по 8 клипов Death в каждой колонке).
    // ⛔ Предусловие берётся у РЕНДЕРА, а не у логики: пересборка сверяется с тем, что реально
    // доезжает до фигуры.
    let Some((index, drawn)) = scene.bodies().find_map(|(index, placement)| {
        if placement.stance != kdgame::logic::movepoints::Stance::SimpleStand {
            return None;
        }
        let drawn = scene.debug_drawn_body_index(index)?;
        let pools = scene.debug_drawn_stance_pools(index)?;
        (!pools.death.is_empty()).then_some((index, drawn))
    }) else {
        eprintln!("skip: h_house offered no drawn body with a non-empty Death cell");
        return;
    };

    scene.debug_kill_body(index, None);
    render_frame(&mut scene, &device, &queue);

    // Который клип смерть выбрала, записан В ДОМЕ — с ним сверяется фигура.
    let pinned = scene
        .debug_corpse_display(index)
        .first()
        .and_then(|&(_, _, _, _, clip, _)| clip)
        .expect("у рисованного тела death-ячейка непуста, значит клип выбран");
    let (action, clip) = scene.debug_gpu_clip(drawn).expect("труп рисуется");
    assert_eq!(action, Action::Death, "труп обязан играть строку Death");
    assert_eq!(
        clip, pinned,
        "рендер обязан играть ВЫБРАННЫЙ клип смерти, а не свой жребий"
    );

    // Три пересборки подряд — то, что `china_town` переживает за три хода автобуса: поза смерти
    // обязана остаться ТОЙ ЖЕ, до последнего клипа.
    for step in 1..=3 {
        scene.debug_rebuild_level_next_frame();
        render_frame(&mut scene, &device, &queue);
        let after = scene
            .debug_gpu_clip(drawn)
            .expect("труп рисуется и после пересборки");
        assert_eq!(
            after,
            (Action::Death, pinned),
            "пересборка {step}: труп сменил позу смерти (было (Death, {pinned}), стало {after:?})"
        );
    }
}
