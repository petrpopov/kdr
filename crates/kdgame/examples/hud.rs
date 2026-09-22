//! M8.4: offscreen capture of the interface overlay over a real level, through the REAL
//! `GpuScene::render` path — the same call the window driver makes every frame.
//!
//! This exists for step 6 of `docs/06-spec-driven-porting.md` ("run it and look"). Unlike
//! `examples/walk.rs` and `examples/shoot.rs`, which build a `GpuLevel` by hand and bypass
//! `GameScene`'s trait methods, this one goes through `GameScene::render` itself — because the
//! HUD is assembled INSIDE that method (`GameScene::interface_overlay` → `GpuLevel::set_ui`), and
//! a capture that skipped it would prove nothing about the wiring.
//!
//! Usage:
//!   cargo run -p kdgame --example hud -- <level> <out.png> [width height] [message ...]
//!
//! Any trailing words are posted to the message pane, so the text tract can be seen too.

use std::path::PathBuf;
use std::rc::Rc;

use kdgame::level::scene::GameScene;
use kdgame::shell::Assets;
use skin_ui::audio::SoundPlayer;
use skin_ui::scene::{GpuFrame, GpuScene, SceneCtx, UiElementState, UiEvent};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

struct SilentPlayer;

impl SoundPlayer for SilentPlayer {
    fn play_oneshot(&self, _path: &std::path::Path) {}
}

fn device() -> (wgpu::Device, wgpu::Queue) {
    pollster::block_on(async {
        let instance = wgpu::Instance::default();
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions::default())
            .await
            .expect("adapter");
        adapter
            .request_device(&wgpu::DeviceDescriptor::default(), None)
            .await
            .expect("device")
    })
}

fn main() {
    let mut args = std::env::args().skip(1);
    let level = args.next().expect("level");
    let out = PathBuf::from(args.next().expect("out.png"));
    let width: u32 = args.next().and_then(|v| v.parse().ok()).unwrap_or(1280);
    let height: u32 = args.next().and_then(|v| v.parse().ok()).unwrap_or(720);
    let messages: Vec<String> = args.collect();

    let base = PathBuf::from(
        std::env::var("KDR_GAME_DIR")
            .unwrap_or_else(|_| "/Volumes/T7/Games/ParadiseCrackedRemaster".to_owned()),
    );
    let maps = base.join("Data_unpacked/kdr_maps/Maps");
    let assets = Rc::new(Assets::new(base));
    let bytes = std::fs::read(maps.join(format!("{level}.mllev"))).expect("read level");
    let mut scene = GameScene::load_from_bytes(assets, &level, &bytes).expect("load");
    // M8 block 4: the HUD only has anything to SAY about a selected body -- `sub_56BEC0` is the
    // whole "nothing selected" path and it greys the panel out. Select the first body the ordinary
    // gate accepts, exactly as a click would (`GameScene::debug_select` is `try_select`).
    // `KDR_HUD_TICKS=<n>` прокручивает n кадров логики ДО съёмки — так в кадр попадает то, что
    // сделала вступительная сцена уровня.
    // ⭐ `R7` съёмка: `KDR_HUD_POSSESS=1` снимает ограничение «выделять только своих» (та же
    // отладочная одержимость, что и клавиша `P`), `KDR_HUD_BODY=<номер>` выделяет конкретное тело.
    // Нужны там, где отряда на карте нет вовсе, а посмотреть надо на охрану.
    if std::env::var("KDR_HUD_POSSESS").as_deref() == Ok("1") {
        scene.debug_possess_any(true);
    }
    let forced: Option<usize> = std::env::var("KDR_HUD_BODY")
        .ok()
        .and_then(|value| value.parse().ok())
        .filter(|&number: &usize| scene.debug_select(number));
    // `KDR_HUD_FORCE_SIMPLE=1` сбрасывает выделенному телу боевую стойку в обычную — снимок
    // «как выглядело бы без пересчёта `R7`».
    if std::env::var("KDR_HUD_FORCE_SIMPLE").as_deref() == Ok("1") {
        if let Some(index) = forced {
            scene.debug_set_alert(index, false);
        }
    }
    if let Ok(ticks) = std::env::var("KDR_HUD_TICKS") {
        let ticks: u32 = ticks.parse().unwrap_or(0);
        let sound = SilentPlayer;
        let text = TextRenderer::from_bytes(BUNDLED_FONT);
        for _ in 0..ticks {
            let mut ctx = SceneCtx {
                sound: &sound,
                text: &text,
                present: None,
            };
            scene.tick(std::time::Duration::from_millis(16), &mut ctx);
        }
    }
    // ⛔ **`R4a1b`: перебирается ОБХОД РЕЕСТРА, а не диапазон по счёту.** Номера сущностей идут
    // с единицы и в них бывают дыры, так что `0..count` и ноль пробовал впустую, и старший номер
    // не пробовал вовсе.
    let numbers: Vec<usize> = scene.body_numbers().collect();
    let selected = forced.or_else(|| {
        numbers
            .into_iter()
            .find(|&number| scene.debug_select(number))
    });
    println!("selected body: {selected:?}");
    // ⭐ `R7`: числа, идущие вместе с картинкой стойки — подрежим и то, из какой строки матрицы
    // клипов тело играет.
    if let Some(index) = selected {
        let body = scene.body(index);
        println!(
            "стойка: тело #{index} {:?} команда {:?} подрежим={:?} стойка={:?} клипов покоя={}",
            body.sys_name,
            body.team,
            scene.debug_alert(index),
            body.stance,
            scene.debug_action_clip_count(index, kdgame::model::species::Action::Lazy),
        );
    }
    // ⭐ M8 (camera block): `KDR_HUD_FOCUS=1` runs the `Space` key's own camera focus
    // (`GameScene::center_camera_on` -> `Camera::focus_on`, the original's `sub_494300`) and
    // `KDR_HUD_ZOOM=<notches>` the mouse wheel's zoom (`sub_4C63D0`), so a capture can show what
    // the player sees after each -- and print the numbers that go with the picture.
    if std::env::var("KDR_HUD_FOCUS").as_deref() == Ok("1") {
        // Printed BEFORE the focus, because the search scores candidates from where the camera is
        // when it is asked -- reading them afterwards would answer a different question.
        if let Some(index) = selected {
            // ⭐ L7-в: `KDR_HUD_FOCUS_ENTRY=1` asks the ENTRY question -- the camera is put back in
            // the engine's own start pose first, because the sixteen candidates are laid out from
            // `atan2(target - eye)` and the entry focus has already moved the eye by now.
            if std::env::var("KDR_HUD_FOCUS_ENTRY").as_deref() == Ok("1") {
                scene.debug_place_camera_at_engine_start();
            }
            // ⭐ L7-в: the metre the original's `EntityFocus` adds (`sub_530660`) -- the search
            // fires its sixteen rays from THIS point, so a table printed from the body's feet
            // would be a different measurement than the one the camera actually made.
            let position =
                kdgame::logic::camera_take::EntityTake::focus_point(scene.body(index).position);
            let measured = scene.debug_focus_clearances(position);
            // Scores and the winner, not just the raw distances: the previous round's report read a
            // clearance table and guessed which candidate it implied, and the guess was wrong.
            let eye = scene.camera().position();
            let target = glam::Vec3::from_array(position);
            let base = kdgame::logic::camera_focus::base_azimuth_radians(eye, target);
            let away = (eye - target).normalize_or_zero();
            let mut scores = [0.0_f32; kdgame::logic::camera_focus::CANDIDATE_COUNT];
            for (k, slot) in scores.iter_mut().enumerate() {
                let candidate = kdgame::logic::camera_focus::candidate_direction(base, k);
                *slot = kdgame::logic::camera_focus::candidate_score(
                    away.dot(candidate),
                    measured[k].1,
                );
            }
            let smoothed = kdgame::logic::camera_focus::smooth_scores(&scores);
            let best = kdgame::logic::camera_focus::best_candidate(&smoothed);
            for (k, (azimuth, clearance)) in measured.iter().enumerate() {
                let distance = match clearance {
                    Some(distance) => format!("{distance:8.2}"),
                    None => "    free".to_owned(),
                };
                println!(
                    "  k={k:<2} az={azimuth:>7.1} clearance={distance} score={:9.2} smoothed={:9.2}{}",
                    scores[k],
                    smoothed[k],
                    if k == best { "  <== WINNER" } else { "" }
                );
            }
        }
        println!("focus: {}", scene.debug_focus_camera_on_selected());
    }
    // `KDR_HUD_ROOF=0` is the `Home` key: a camera focused on a body INSIDE a building looks
    // through the roof otherwise (this port hides roofs only on demand, `KNOWN_DIVERGENCES.md`).
    if std::env::var("KDR_HUD_ROOF").as_deref() == Ok("0") {
        scene.debug_toggle_roofs();
    }
    if let Ok(notches) = std::env::var("KDR_HUD_ZOOM") {
        if let Ok(notches) = notches.parse::<f32>() {
            scene.debug_zoom_camera(notches);
        }
    }
    // ⭐ M8 (A): `KDR_HUD_EYES=1` presses the HUD's own `eyes` button
    // (`GameScene::toggle_person_camera`, the original's `sub_56FF10`). The pose it produces is
    // rebuilt from the body's bone inside `render`, so the number printed below is one frame old on
    // the FIRST capture -- which is exactly what the live game shows too, and why this prints the
    // attachment rather than only the picture.
    if std::env::var("KDR_HUD_EYES").as_deref() == Ok("1") {
        scene.debug_toggle_person_camera();
        println!("eyes: attached_body={:?}", scene.debug_person_camera_body());
    }
    if let Some(index) = selected {
        let target = glam::Vec3::from_array(scene.body(index).position);
        let camera = scene.camera();
        // Where the selected body lands ON SCREEN: `(0.5, 0.5)` is dead centre, and that is what a
        // focus has to produce -- a number the picture cannot argue with.
        let clip = camera.view_projection_matrix(width as f32 / height as f32) * target.extend(1.0);
        let ndc = clip.truncate() / clip.w;
        println!(
            "camera: eye={:?} yaw={:.2}deg pitch={:.2}deg orbit_distance={:.3} \
             distance_to_selected={:.3} selected_on_screen=({:.3}, {:.3}) of 1.0",
            camera.position(),
            camera.pose().yaw_radians.to_degrees(),
            camera.pose().pitch_radians.to_degrees(),
            camera.orbit_distance(),
            camera.position().distance(target),
            (ndc.x + 1.0) / 2.0,
            (1.0 - ndc.y) / 2.0,
        );
    }
    for message in &messages {
        scene.post_message(message.clone());
    }
    // `KDR_HUD_SCREEN=Inventory|Journal|HeroInfo|Description|Trade` opens one of the five frames of
    // part B over the HUD, through the real `Screens::show` (`sub_4816D0`).
    //
    // M8 block 9: `KDR_HUD_SCREEN=HiddenMovement` is the odd one out. The curtain is not a frame
    // the player opens -- it is raised by `FormMgr::enter_hm` (`sub_550550`) when a computer side's
    // turn begins -- so it goes through that call instead. `KDR_HM_SIDE` picks which half of the
    // backdrop set is drawn from (`2` enemy, `8` civilian), `KDR_HM_PROGRESS` sets the bar's
    // fraction (`sub_5511D0`), and `KDR_HM_BAR_ONLY=1` is the console command `hm 0`.
    if let Ok(name) = std::env::var("KDR_HUD_SCREEN") {
        use kdgame::logic::screens::GameScreenState;
        let state = GameScreenState::ALL
            .into_iter()
            .find(|state| format!("{state:?}").eq_ignore_ascii_case(&name));
        match state {
            Some(GameScreenState::HiddenMovement) => {
                let side: i32 = std::env::var("KDR_HM_SIDE")
                    .ok()
                    .and_then(|value| value.parse().ok())
                    .unwrap_or(2);
                scene.debug_set_hidden_movement_bar_only(
                    std::env::var("KDR_HM_BAR_ONLY").as_deref() == Ok("1"),
                );
                scene.debug_enter_hidden_movement(side);
                let fraction: f32 = std::env::var("KDR_HM_PROGRESS")
                    .ok()
                    .and_then(|value| value.parse().ok())
                    .unwrap_or(0.5);
                scene.debug_set_hidden_movement_progress(fraction);
                let curtain = scene.forms().screen().expect("the curtain sheet loaded");
                println!(
                    "curtain: side={side} backdrop={:?} bar={:?} full_width={} progress={fraction}",
                    curtain.backdrop_state(),
                    curtain.bar_clip(),
                    curtain.full_width(),
                );
            }
            Some(state) => scene.debug_open_screen(state),
            None => eprintln!("unknown screen {name}"),
        }
    }
    // ⭐ Блок F: `KDR_HUD_ICON_HOVER=<группа>,<номер>` ставит курсор на предмет инвентаря и
    // «состаривает» наведение, чтобы одним кадром снять подсветку «патрон подходит стволу»
    // (`sub_486360` + синтез `0x484A70`/`0x484B50`/`0x484C30`). Без него всё рисуется базовым
    // растром: подсветка -- временное состояние, а снимок делается одним кадром.
    if let Ok(spec) = std::env::var("KDR_HUD_ICON_HOVER") {
        let mut parts = spec.split(',').map(|part| part.trim().parse::<usize>());
        match (parts.next(), parts.next()) {
            (Some(Ok(group)), Some(Ok(item))) => {
                println!("icon hover: {:?}", scene.debug_hover_slot_item(group, item));
            }
            _ => eprintln!("KDR_HUD_ICON_HOVER wants <group>,<item>"),
        }
    }

    let (device, queue) = device();
    let color = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("hud-color"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = color.create_view(&Default::default());
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut encoder = device.create_command_encoder(&Default::default());
    // Three frames for the same reason `examples/walk.rs` renders three: halos fade in over the
    // first half second, so a single frame at t = 0 shows a level with none of them.
    // ⭐ `R7` съёмка: `KDR_HUD_FRAMES=<n>` рисует n кадров вместо трёх и ТИКАЕТ между ними. Нужно
    // тому, что меняется уже после загрузки: смена набора клипов начинает ПЕРЕХОД от старой позы,
    // и при стоящих часах он навсегда замирает на нулевой фазе, то есть на старой позе.
    let frames: u32 = std::env::var("KDR_HUD_FRAMES")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(3);
    for frame_index in 0..frames {
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
            present: None,
        };
        if frame_index > 0 {
            scene.tick(std::time::Duration::from_millis(16), &mut ctx);
        }
        // `KDR_HUD_TAB=1` держит `Tab`: над каждой нарисованной фигурой встаёт её имя.
        if std::env::var("KDR_HUD_TAB").as_deref() == Ok("1") {
            scene.on_event(
                UiEvent::Key {
                    code: winit::keyboard::KeyCode::Tab,
                    state: UiElementState::Pressed,
                    repeat: false,
                },
                &mut ctx,
            );
        }
        let mut frame = GpuFrame {
            device: &device,
            queue: &queue,
            encoder: &mut encoder,
            color: &view,
            format: FORMAT,
            width,
            height,
            scale_factor: 1.0,
        };
        scene.render(&mut ctx, &mut frame);
    }
    // ⭐ Блок F: числа, идущие вместе с картинкой инвентаря — какой из четырёх растров выбран
    // каждому предмету. Печатается ПОСЛЕ цикла отрисовки: до него таблица слотов ещё не
    // загружена (её грузит `interface_overlay`), и раскладки не существует вовсе.
    if std::env::var("KDR_HUD_SCREEN").as_deref() == Ok("Inventory") {
        for (group, variants) in scene.debug_icon_variants().into_iter().enumerate() {
            if !variants.is_empty() {
                println!("icon variants: group {group} = {variants:?}");
            }
        }
    }
    // ⭐ M8 (A): the numbers that go with the eye-view picture, printed AFTER the render loop
    // because that is the only place the bone pose exists (`GameScene::drive_person_camera` runs
    // inside `render`). `facing_degrees` is the body's own stored heading, so the two together say
    // whether the camera looks where the body looks.
    if let (Some(index), Some(attached)) = (selected, scene.debug_person_camera_body()) {
        let placement = scene.body(index);
        let camera = scene.camera();
        println!(
            "eyes: body={attached} bone={:?} eye={:?} yaw={:.1}deg pitch={:.1}deg \
             body_facing={:.1}deg body_z={:.2}",
            placement.view_bone,
            camera.position(),
            camera.pose().yaw_radians.to_degrees(),
            camera.pose().pitch_radians.to_degrees(),
            placement.facing_degrees,
            placement.position[2],
        );
    }

    let padded = (width * 4).div_ceil(256) * 256;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("hud-readback"),
        size: u64::from(padded) * u64::from(height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        wgpu::ImageCopyTexture {
            texture: &color,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::ImageCopyBuffer {
            buffer: &buffer,
            layout: wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(padded),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    queue.submit([encoder.finish()]);
    let slice = buffer.slice(..);
    slice.map_async(wgpu::MapMode::Read, |_| {});
    device.poll(wgpu::Maintain::Wait);
    let mapped = slice.get_mapped_range();
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for row in 0..height {
        let start = (row * padded) as usize;
        pixels.extend_from_slice(&mapped[start..start + (width * 4) as usize]);
    }
    drop(mapped);
    buffer.unmap();

    let file = std::fs::File::create(&out).expect("create png");
    let mut png_encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
    png_encoder.set_color(png::ColorType::Rgba);
    png_encoder.set_depth(png::BitDepth::Eight);
    png_encoder
        .write_header()
        .expect("png header")
        .write_image_data(&pixels)
        .expect("png data");
    // ⭐ `R7`: то же, но ПОСЛЕ кадра — сперва «дошёл ли набор клипов до рендера», затем поза правой
    // руки. Второе важнее первого: набор доезжает сразу, а поза меняется только когда часы успели
    // прокрутить переход (`KDR_HUD_FRAMES`), и на этом легко обмануться.
    if let Some(index) = selected {
        println!(
            "стойка после кадра: в рендере клипов покоя={} (в логике {})",
            scene
                .debug_drawn_stance_pools(index)
                .map_or(0, |pools| pools.lazy.len()),
            scene.debug_action_clip_count(index, kdgame::model::species::Action::Lazy),
        );
        if let (Some(drawn), Some(gpu)) = (scene.debug_drawn_body_index(index), scene.debug_gpu()) {
            if let Some(matrix) = gpu.character_bone_world(drawn, "Bip01 R Hand") {
                let hand = matrix.w_axis;
                println!(
                    "стойка после кадра: правая рука ({:.3}, {:.3}, {:.3})",
                    hand.x, hand.y, hand.z
                );
            }
        }
    }
    println!("wrote {} ({width}x{height})", out.display());
}
