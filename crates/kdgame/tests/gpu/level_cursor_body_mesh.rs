//! **Курсор ловит тело треугольниками нарисованной позы, а не цилиндром.** Жалоба владельца 2026-10-16: «курсор часто промахивается по модели, пока не повернёшь камеру».
//! {ДИЗ 0x55DBB8} курсор строит трассер маской `0x67`; бит `8` (ящик) у неё снят ({ДИЗ 0x4994D6..0x4994DB} → `+0x63`; {ДИЗ 0x520DA8} → `sub_547DA0`; {ДИЗ 0x44AAA4}), тело трассируется перебором треугольников деформированного скина. На cityhall у машин корпус в метры шириной: курсор обязан ловить его далеко от оси, куда прежний цилиндр радиуса `0.5` не дотягивался.

use crate::common::game_dir;
use crate::common::gpu::test_device;
use std::rc::Rc;

use kdgame::data::Assets;
use kdgame::level::scene::GameScene;
use kdgame::logic::pick::Pick;
use skin_ui::audio::SoundPlayer;
use skin_ui::scene::{GpuFrame, GpuScene, SceneCtx, UiEvent};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8UnormSrgb;
const WIDTH: u32 = 320;
const HEIGHT: u32 = 240;

/// Нижний и верхний углы ящика позы.
type PosedBox = ([f32; 3], [f32; 3]);

struct SilentPlayer;

impl SoundPlayer for SilentPlayer {
    fn play_oneshot(&self, _path: &std::path::Path) {}
}

fn render_frame(scene: &mut GameScene, device: &wgpu::Device, queue: &wgpu::Queue) {
    let color = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("cursor-mesh-color"),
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

/// Машины cityhall: камера над машиной, курсор обходит кадр сеткой; среди точек, где курсор выбрал машину, есть точка в метре и дальше от её оси — корпус ловит курсор целиком. Машины перебираются от широкой к узкой: берётся первая, которую курсор вообще нашёл (часть закрыта геометрией).
#[test]
fn the_cursor_picks_a_machine_far_from_its_axis() {
    let (device, queue) = test_device();
    let assets = Rc::new(Assets::new(game_dir()));
    let mut scene = GameScene::load(assets, "cityhall").expect("cityhall must load");
    render_frame(&mut scene, &device, &queue);

    let width = |b: PosedBox| (b.1[0] - b.0[0]).max(b.1[1] - b.0[1]);
    let mut machines: Vec<(usize, PosedBox)> = scene
        .bodies()
        .filter(|(_, p)| p.is_vehicle && p.health.is_some())
        .map(|(i, _)| i)
        .collect::<Vec<_>>()
        .into_iter()
        .filter_map(|m| scene.debug_bullet_posed_box(m).map(|b| (m, b)))
        .collect();
    machines.sort_by(|a, b| width(b.1).total_cmp(&width(a.1)));
    assert!(
        machines.first().is_some_and(|&(_, b)| width(b) > 1.5),
        "на cityhall есть машина шире полутора метров: {machines:?}"
    );

    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    for &(machine, posed) in &machines {
        scene.debug_mark_ever_seen(machine);
        assert!(scene.debug_camera_to(scene.body(machine).hex));
        render_frame(&mut scene, &device, &queue);
        let axis = scene.body(machine).position;
        let (mut hits, mut farthest) = (0, 0.0_f32);
        for y in (0..HEIGHT).step_by(4) {
            for x in (0..WIDTH).step_by(4) {
                scene.on_event(
                    UiEvent::CursorPosition {
                        physical: (f64::from(x), f64::from(y)),
                    },
                    &mut ctx,
                );
                if let Some(Pick::Body { id, point, .. }) =
                    scene.debug_cursor_pick(WIDTH as i32, HEIGHT as i32)
                {
                    if id as usize == machine {
                        hits += 1;
                        farthest = farthest.max(
                            ((point[0] - axis[0]).powi(2) + (point[1] - axis[1]).powi(2)).sqrt(),
                        );
                    }
                }
            }
        }
        eprintln!(
            "machine #{machine} {}: posed {posed:?}, {hits} cursor hits, farthest {farthest:.2} m from the axis",
            scene.body(machine).sys_name
        );
        if hits == 0 {
            continue;
        }
        assert!(
            farthest > 1.0,
            "курсор ловит машину шириной {:.2} м только у оси (дальше всего {farthest:.2} м): цилиндр, а не меш",
            width(posed)
        );
        return;
    }
    panic!("курсор не выбрал ни одну машину cityhall");
}
