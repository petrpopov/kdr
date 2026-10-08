//! **Дуло и прицел по костям на настоящей карте** — `{ПСК sub_444CB0}` слот 5 человека и `{ПСК sub_5BDB10}` перебор `shot_bone`.
//!
//! ⛔ Причина: трассеры шли из головы — пуля стартовала с высоты глаз над ногами (`vision::eye_height`), хотя оригинал на каждой пуле кладёт в `mgr+12` точку `barrel` оружия в кости `Bip01 R Hand`.
//! Безоконный прогон кости не имеет и честно падает на глаза (`level::scene::tests::line_of_fire`); здесь тело позировано кадром рендера.

use crate::common::game_dir;
use crate::common::gpu::test_device;
use std::rc::Rc;

use kdgame::data::Assets;
use kdgame::level::scene::GameScene;
use skin_ui::audio::SoundPlayer;
use skin_ui::scene::{GpuFrame, GpuScene, SceneCtx};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

struct SilentPlayer;

impl SoundPlayer for SilentPlayer {
    fn play_oneshot(&self, _path: &std::path::Path) {}
}

fn render_frame(scene: &mut GameScene, device: &wgpu::Device, queue: &wgpu::Queue) {
    let color = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("muzzle-color"),
        size: wgpu::Extent3d {
            width: 320,
            height: 240,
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
        width: 320,
        height: 240,
        scale_factor: 1.0,
    };
    scene.render(&mut ctx, &mut frame);
    queue.submit([encoder.finish()]);
    let _ = device.poll(wgpu::Maintain::Wait);
}

/// Пуля стартует из руки, а не из головы; цель отдаёт точки по костям `shot_bone`, а не одну на высоте глаз.
#[test]
fn the_bullet_leaves_the_hand_and_aims_at_the_shot_bones() {
    let (device, queue) = test_device();
    let assets = Rc::new(Assets::new(game_dir()));
    let Ok(mut scene) = GameScene::load(assets, "h_house") else {
        eprintln!("skip: h_house did not load");
        return;
    };
    // Первый кадр собирает уровень и позирует тела: без позы у кости нет мировой матрицы.
    render_frame(&mut scene, &device, &queue);

    let Some(shooter) = scene.selected() else {
        eprintln!("skip: h_house entered with nobody selected");
        return;
    };
    let Some(muzzle) = scene.debug_bullet_muzzle(shooter) else {
        eprintln!("skip: the selected body holds no weapon");
        return;
    };
    let body = scene.body(shooter);
    let eye = [body.position[0], body.position[1], body.position[2] + 1.8];
    let to_eye = glam::Vec3::from(muzzle).distance(glam::Vec3::from(eye));
    assert!(
        to_eye > 0.3,
        "дуло {muzzle:?} совпало с высотой глаз {eye:?} -- пуля опять из головы"
    );
    assert!(
        muzzle[2] < eye[2] && muzzle[2] > body.position[2],
        "рука ниже головы и выше пола: дуло {muzzle:?}, глаза {eye:?}"
    );
    let flat = glam::Vec2::new(muzzle[0] - body.position[0], muzzle[1] - body.position[1]);
    assert!(
        flat.length() < 1.5,
        "дуло в пределах вытянутой руки от тела, а не на краю карты: {muzzle:?}"
    );

    // Цель отдаёт точки по костям (`Bip01 Spine2,Bip01 Head`): голова выше груди, обе — не высота глаз над ногами.
    let target = scene
        .body_numbers()
        .find(|&n| n != shooter && !scene.body(n).is_vehicle && scene.body(n).shot_bones.len() >= 2)
        .expect("на h_house есть тело с двумя костями прицеливания");
    let aims = scene.debug_aim_candidates(target);
    assert!(aims.len() >= 2, "ждали точки по костям, а их {aims:?}");
    assert!(
        aims[1][2] > aims[0][2],
        "вторая кость (голова) выше первой (грудь): {aims:?}"
    );
}

/// Вспышка машины стоит на ДРУГОЙ кости дула, чем начало пули: `sub_5BA440` спрашивает слот 5 стрелка отдельным вызовом, а `sub_444DC0` переключает `Bone one`/`Bone two` на каждом вызове. У паука это две пушки, у ракетного танка — две трубы.
#[test]
fn the_flash_of_a_machine_stands_on_its_second_muzzle_bone() {
    use kdgame::logic::people::PeopleTables;
    let (device, queue) = test_device();
    let assets = Rc::new(Assets::new(game_dir()));
    let people = PeopleTables::load(&assets).expect("таблицы тел");
    let mut checked = 0;
    for level in ["cityhall", "crossroad", "radar", "final"] {
        let Ok(mut scene) = GameScene::load(assets.clone(), level) else {
            continue;
        };
        render_frame(&mut scene, &device, &queue);
        for machine in scene.body_numbers().collect::<Vec<_>>() {
            let body = scene.body(machine);
            if !body.is_vehicle || body.tech_weapon.is_none() {
                continue;
            }
            let Some(tech) = people.tech.get(&body.sys_name) else {
                continue;
            };
            let Some(vehicle) = people.vehicle_of(tech) else {
                continue;
            };
            let (one, two) = (vehicle.bone_one.clone(), vehicle.bone_two.clone());
            let (Some(first), Some(second)) = (
                scene.debug_bone_origin(machine, &one),
                scene.debug_bone_origin(machine, &two),
            ) else {
                continue;
            };
            let flash = scene.debug_flash_muzzle(machine);
            let near =
                |a: [f32; 3], b: [f32; 3]| glam::Vec3::from(a).distance(glam::Vec3::from(b)) < 1e-3;
            assert!(
                near(flash, second),
                "{}: вспышка {flash:?} не на второй кости {two} ({second:?})",
                body.sys_name
            );
            if one != two {
                assert!(
                    !near(flash, first),
                    "{}: вспышка совпала с началом пули ({one})",
                    body.sys_name
                );
            }
            checked += 1;
        }
    }
    assert!(
        checked > 0,
        "ни одной вооружённой машины с позой не нашлось"
    );
}
