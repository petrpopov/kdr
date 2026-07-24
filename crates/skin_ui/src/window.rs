//! Live winit + wgpu surface + event loop. Thin glue: it translates winit input
//! into `Hotspot` state transitions, runs the `SoundPlayer` on the resulting effects,
//! invokes `on_action` when a hotspot fires, and presents `SkinnedWindow::render()`.
//!
//! We present through wgpu (not softbuffer) so the shaped skin gets a *true transparent
//! surface*: softbuffer's macOS backend hardcodes `NoneSkipFirst` and ignores per-pixel
//! alpha, painting our outside-mask `0x00000000` pixels as opaque black. wgpu instead
//! configures the surface with a composite `alpha_mode`, so the OS compositor honours the
//! canvas alpha and the window reads as a real cut-out shape. wgpu's `create_surface` takes
//! an owned `Arc<Window>` (a `'static` window handle via `raw-window-handle` blanket impls)
//! and returns a `Result`, so this module still needs no `unsafe`.
use crate::app::{Flow, SkinnedWindow};
use crate::audio::SoundPlayer;
use crate::text::TextRenderer;
use std::sync::Arc;
use std::time::{Duration, Instant};
use wgpu::util::DeviceExt;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::{Window, WindowId};

/// Fullscreen-triangle blit. The OS compositor does the alpha blend (via the surface
/// `alpha_mode`), so the in-pass blend is REPLACE; `premultiply` only pre-multiplies the
/// canvas colour by alpha when the chosen `alpha_mode` is `PreMultiplied`.
const SHADER: &str = r#"
@group(0) @binding(0) var tex: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;
@group(0) @binding(2) var<uniform> premultiply: u32;
struct VsOut { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32> };
@vertex
fn vs(@builtin(vertex_index) vi: u32) -> VsOut {
    var p = array<vec2<f32>,3>(vec2<f32>(-1.0,-1.0), vec2<f32>(3.0,-1.0), vec2<f32>(-1.0,3.0));
    let xy = p[vi];
    var o: VsOut;
    o.pos = vec4<f32>(xy, 0.0, 1.0);
    o.uv = vec2<f32>((xy.x + 1.0) * 0.5, (1.0 - xy.y) * 0.5); // texture origin top-left
    return o;
}
@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    let c = textureSample(tex, samp, in.uv);
    if (premultiply == 1u) { return vec4<f32>(c.rgb * c.a, c.a); }
    return c;
}
"#;

/// Open the skinned window and run the event loop until a fired action returns `Flow::Close`
/// (or the OS requests close). Blocks the calling thread.
pub fn run<A: Clone, S: SoundPlayer, F: FnMut(A) -> Flow>(
    win: SkinnedWindow<A>,
    text: TextRenderer,
    sound: S,
    on_action: F,
) {
    let event_loop = EventLoop::new().expect("event loop");
    let mut app = Driver {
        win,
        text,
        sound,
        on_action,
        mouse: (0, 0),
        down: false,
        gfx: None,
        started: false,
        anim_last: Instant::now(),
    };
    event_loop.run_app(&mut app).expect("run");
}

/// All persistent wgpu state for the presentation path. The `texture` is `w×h` (the skin
/// size); every frame we upload the composited canvas into it and blit it fullscreen.
struct Gfx {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    texture: wgpu::Texture,
    // Kept alive for the lifetime of the surface; the bind group already refers to them
    // internally, so they're not read again after setup.
    #[allow(dead_code)]
    sampler: wgpu::Sampler,
    #[allow(dead_code)]
    uniform_buffer: wgpu::Buffer,
}

struct Driver<A, S, F> {
    win: SkinnedWindow<A>,
    text: TextRenderer,
    sound: S,
    on_action: F,
    mouse: (i32, i32),
    down: bool,
    gfx: Option<Gfx>,
    started: bool,
    anim_last: Instant,
}

impl<A: Clone, S: SoundPlayer, F: FnMut(A) -> Flow> ApplicationHandler for Driver<A, S, F> {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        let (w, h) = (self.win.background.w, self.win.background.h);
        // Decode the app icon (if any) and hand it to winit BEFORE creating the window: this
        // covers the Windows taskbar/window icon and the Linux/X11 window icon. macOS ignores
        // `with_window_icon` (its icon lives in the Dock), so we set that separately below.
        let icon = self.win.icon_png.as_deref().and_then(decode_icon);
        let attrs = Window::default_attributes()
            .with_decorations(false)
            .with_transparent(true)
            .with_resizable(false)
            .with_title(self.win.title.clone())
            .with_window_icon(icon)
            .with_inner_size(winit::dpi::PhysicalSize::new(w, h));
        let window = Arc::new(el.create_window(attrs).expect("window"));

        // macOS Dock icon: winit's window icon is a no-op here, so drive AppKit directly.
        #[cfg(target_os = "macos")]
        if let Some(png) = self.win.icon_png.as_deref() {
            set_macos_dock_icon(png);
        }

        self.gfx = Some(create_gfx(window, w, h));
        if !self.started {
            self.started = true;
            if let Some(p) = &self.win.start_sound {
                self.sound.play_oneshot(p);
            }
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, ev: WindowEvent) {
        match ev {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::Resized(size) => {
                if let Some(g) = &mut self.gfx {
                    g.config.width = size.width.max(1);
                    g.config.height = size.height.max(1);
                    g.surface.configure(&g.device, &g.config);
                    g.window.request_redraw();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.mouse = (position.x as i32, position.y as i32);
                self.dispatch_move();
                self.request_redraw();
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                self.down = state == ElementState::Pressed;
                if self.down {
                    // window drag if pressed outside all hotspots but inside the window
                    let (x, y) = self.mouse;
                    let on_hotspot = self.win.hotspots.iter().any(|h| h.rect.contains(x, y));
                    if !on_hotspot {
                        if let Some(g) = &self.gfx {
                            let _ = g.window.drag_window();
                        }
                    }
                    self.dispatch_move();
                } else {
                    self.dispatch_release(el);
                }
                self.request_redraw();
            }
            WindowEvent::RedrawRequested => self.present(),
            _ => {}
        }
    }

    /// Drive the slideshow's `delay`-second auto-advance (the profile's `animation { delay = N }`).
    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if let Some(ss) = &mut self.win.slideshow {
            if ss.images.len() > 1 {
                let delay = Duration::from_secs(ss.delay_secs.max(1));
                if self.anim_last.elapsed() >= delay {
                    ss.advance();
                    self.anim_last = Instant::now();
                    if let Some(g) = &self.gfx {
                        g.window.request_redraw();
                    }
                }
                el.set_control_flow(winit::event_loop::ControlFlow::WaitUntil(
                    self.anim_last + delay,
                ));
            }
        }
    }
}

/// Build all persistent wgpu state for a window whose presentation texture is `tex_w × tex_h`.
/// (Extracted verbatim from the original `Driver::resumed`; the only change is that the skin
/// dimensions become the `tex_w`/`tex_h` parameters and it returns the `Gfx` instead of storing it.)
fn create_gfx(window: Arc<Window>, tex_w: u32, tex_h: u32) -> Gfx {
    // ---- wgpu init (block on the async adapter/device requests) ----
    let instance = wgpu::Instance::default();
    let surface = instance
        .create_surface(window.clone())
        .expect("create_surface");
    let (adapter, device, queue) = pollster::block_on(async {
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::default(),
                force_fallback_adapter: false,
                compatible_surface: Some(&surface),
            })
            .await
            .expect("no wgpu adapter");
        let (device, queue) = adapter
            .request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("skin_ui"),
                    required_features: wgpu::Features::empty(),
                    required_limits: wgpu::Limits::downlevel_defaults(),
                    memory_hints: wgpu::MemoryHints::default(),
                },
                None,
            )
            .await
            .expect("no wgpu device");
        (adapter, device, queue)
    });

    // Surface config: size = actual physical inner size (matches the window on any DPI).
    let size = window.inner_size();
    let (sw, sh) = (size.width.max(1), size.height.max(1));
    let caps = surface.get_capabilities(&adapter);
    let format = caps
        .formats
        .iter()
        .copied()
        .find(|f| *f == wgpu::TextureFormat::Bgra8UnormSrgb)
        .unwrap_or(caps.formats[0]);
    // Crux of the fix: pick a composite alpha_mode so the compositor honours our alpha.
    // Our canvas is STRAIGHT alpha → prefer PostMultiplied (no pre-multiply needed).
    let (alpha_mode, premultiply) = if caps
        .alpha_modes
        .contains(&wgpu::CompositeAlphaMode::PostMultiplied)
    {
        (wgpu::CompositeAlphaMode::PostMultiplied, 0u32)
    } else if caps
        .alpha_modes
        .contains(&wgpu::CompositeAlphaMode::PreMultiplied)
    {
        (wgpu::CompositeAlphaMode::PreMultiplied, 1u32)
    } else {
        // Likely Opaque only → transparency won't engage; report it below.
        (caps.alpha_modes[0], 0u32)
    };
    eprintln!(
        "skin_ui/wgpu: alpha_mode={alpha_mode:?} format={format:?} premultiply={premultiply} \
             (available alpha_modes={:?})",
        caps.alpha_modes
    );
    let config = wgpu::SurfaceConfiguration {
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        format,
        width: sw,
        height: sh,
        present_mode: wgpu::PresentMode::Fifo,
        desired_maximum_frame_latency: 2,
        alpha_mode,
        view_formats: vec![],
    };
    surface.configure(&device, &config);

    // ---- Skin texture (w×h), sampler, uniform, bind group, pipeline ----
    let tex_format = if format.is_srgb() {
        wgpu::TextureFormat::Bgra8UnormSrgb
    } else {
        wgpu::TextureFormat::Bgra8Unorm
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("skin"),
        size: wgpu::Extent3d {
            width: tex_w.max(1),
            height: tex_h.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: tex_format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let tex_view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("skin"),
        mag_filter: wgpu::FilterMode::Nearest,
        min_filter: wgpu::FilterMode::Nearest,
        mipmap_filter: wgpu::FilterMode::Nearest,
        ..Default::default()
    });
    // 16-byte padded uniform holding the premultiply flag in its first word.
    let mut uni_bytes = premultiply.to_le_bytes().to_vec();
    uni_bytes.resize(16, 0);
    let uniform_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("premultiply"),
        contents: &uni_bytes,
        usage: wgpu::BufferUsages::UNIFORM,
    });

    let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("skin"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
        ],
    });
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("skin"),
        layout: &bgl,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&tex_view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&sampler),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: uniform_buffer.as_entire_binding(),
            },
        ],
    });

    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("skin"),
        source: wgpu::ShaderSource::Wgsl(SHADER.into()),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("skin"),
        bind_group_layouts: &[&bgl],
        push_constant_ranges: &[],
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("skin"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: "vs",
            buffers: &[],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: "fs",
            targets: &[Some(wgpu::ColorTargetState {
                format: config.format,
                blend: Some(wgpu::BlendState::REPLACE),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
        cache: None,
    });

    Gfx {
        window,
        surface,
        device,
        queue,
        config,
        pipeline,
        bind_group,
        texture,
        sampler,
        uniform_buffer,
    }
}

impl<A: Clone, S: SoundPlayer, F: FnMut(A) -> Flow> Driver<A, S, F> {
    fn request_redraw(&self) {
        if let Some(g) = &self.gfx {
            g.window.request_redraw();
        }
    }

    fn dispatch_move(&mut self) {
        let (x, y) = self.mouse;
        let down = self.down;
        for h in &mut self.win.hotspots {
            let fx = h.on_mouse(x, y, down);
            if fx.play_over {
                if let Some(p) = &h.sounds.mouse_over {
                    self.sound.play_hover(p);
                }
            }
        }
    }

    fn dispatch_release(&mut self, el: &ActiveEventLoop) {
        let (x, y) = self.mouse;
        let mut fired: Option<A> = None;
        let mut click_snd: Option<std::path::PathBuf> = None;
        for h in &mut self.win.hotspots {
            let fx = h.on_release(x, y);
            if fx.play_click {
                click_snd = h.sounds.mouse_click.clone();
            }
            if fx.fire {
                fired = Some(h.action.clone());
            }
        }
        if let Some(p) = click_snd {
            self.sound.play_oneshot(&p);
        }
        if let Some(a) = fired {
            if (self.on_action)(a) == Flow::Close {
                el.exit();
            }
        }
    }

    fn present(&mut self) {
        let frame = self.win.render(&self.text);
        present_canvas(self.gfx.as_mut(), &frame);
    }
}

/// Upload a composited canvas into the presentation texture and blit it. Shared by both drivers.
fn present_canvas(gfx: Option<&mut Gfx>, frame: &crate::raster::Canvas) {
    let Some(g) = gfx else { return };
    // Canvas.px is 0xAARRGGBB little-endian == B,G,R,A bytes in memory, matching the
    // Bgra8 texture. No unsafe: expand each u32 to its 4 LE bytes.
    let bytes: Vec<u8> = frame.px.iter().flat_map(|p| p.to_le_bytes()).collect();
    g.queue.write_texture(
        wgpu::ImageCopyTexture {
            texture: &g.texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &bytes,
        wgpu::ImageDataLayout {
            offset: 0,
            bytes_per_row: Some(frame.w * 4),
            rows_per_image: Some(frame.h),
        },
        wgpu::Extent3d {
            width: frame.w,
            height: frame.h,
            depth_or_array_layers: 1,
        },
    );

    let output = match g.surface.get_current_texture() {
        Ok(o) => o,
        Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
            g.surface.configure(&g.device, &g.config);
            return;
        }
        Err(e) => {
            eprintln!("skin_ui/wgpu: surface error: {e:?}");
            return;
        }
    };
    let view = output
        .texture
        .create_view(&wgpu::TextureViewDescriptor::default());
    let mut encoder = g
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("skin"),
        });
    {
        let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("skin"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                resolve_target: None,
                ops: wgpu::Operations {
                    // Clear to fully transparent so any pixel the triangle doesn't
                    // cover stays see-through.
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: 0.0,
                        g: 0.0,
                        b: 0.0,
                        a: 0.0,
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        rpass.set_pipeline(&g.pipeline);
        rpass.set_bind_group(0, &g.bind_group, &[]);
        rpass.draw(0..3, 0..1);
    }
    g.queue.submit(std::iter::once(encoder.finish()));
    output.present();
}

// ---------------------------------------------------------------------------
// Scene driver: a swappable-`Scene` pump over the same wgpu presentation path.
// ---------------------------------------------------------------------------
use crate::scene::{Scene, SceneCmd, SceneCtx, UiEvent};

/// Run a swappable-`Scene` UI in a `size`-pixel transparent window until a scene returns
/// `SceneCmd::Quit` (or the OS closes it). Presents each `scene.render()` through the same wgpu
/// path as `run`. Uses `ControlFlow::Poll` + a per-frame `tick(dt)` so scenes can animate
/// (video/menus).
pub fn run_scenes<S: SoundPlayer>(
    initial: Box<dyn Scene>,
    text: TextRenderer,
    sound: S,
    size: (u32, u32),
) {
    let event_loop = EventLoop::new().expect("event loop");
    let mut app = SceneDriver {
        scene: Some(initial),
        text,
        sound,
        size,
        mouse: (0, 0),
        gfx: None,
        last: Instant::now(),
    };
    event_loop.run_app(&mut app).expect("run");
}

struct SceneDriver<S> {
    scene: Option<Box<dyn Scene>>,
    text: TextRenderer,
    sound: S,
    size: (u32, u32),
    mouse: (i32, i32),
    gfx: Option<Gfx>,
    last: Instant,
}

impl<S: SoundPlayer> SceneDriver<S> {
    fn apply(&mut self, cmd: SceneCmd, el: &ActiveEventLoop) {
        match cmd {
            SceneCmd::Continue => {}
            SceneCmd::Redraw => self.request_redraw(),
            SceneCmd::Switch(next) => {
                self.scene = Some(next);
                self.request_redraw();
            }
            SceneCmd::Quit => el.exit(),
        }
    }
    fn request_redraw(&self) {
        if let Some(g) = &self.gfx {
            g.window.request_redraw();
        }
    }
    fn present(&mut self) {
        let frame = {
            let mut ctx = SceneCtx {
                sound: &self.sound,
                text: &self.text,
            };
            match &mut self.scene {
                Some(s) => s.render(&mut ctx),
                None => return,
            }
        };
        present_canvas(self.gfx.as_mut(), &frame);
    }
}

impl<S: SoundPlayer> ApplicationHandler for SceneDriver<S> {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        let (w, h) = self.size;
        let attrs = Window::default_attributes()
            .with_decorations(false)
            .with_transparent(true)
            .with_resizable(false)
            .with_title("kdr")
            .with_inner_size(winit::dpi::PhysicalSize::new(w, h));
        let window = Arc::new(el.create_window(attrs).expect("window"));
        self.gfx = Some(create_gfx(window, w, h));
        el.set_control_flow(winit::event_loop::ControlFlow::Poll);
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, ev: WindowEvent) {
        let cmd = match ev {
            WindowEvent::CloseRequested => {
                el.exit();
                return;
            }
            WindowEvent::Resized(size) => {
                if let Some(g) = &mut self.gfx {
                    g.config.width = size.width.max(1);
                    g.config.height = size.height.max(1);
                    g.surface.configure(&g.device, &g.config);
                }
                self.request_redraw();
                return;
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.mouse = (position.x as i32, position.y as i32);
                let mut ctx = SceneCtx {
                    sound: &self.sound,
                    text: &self.text,
                };
                self.scene.as_mut().map(|s| {
                    s.on_event(
                        UiEvent::MouseMove {
                            x: self.mouse.0,
                            y: self.mouse.1,
                        },
                        &mut ctx,
                    )
                })
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                let ev = if state == ElementState::Pressed {
                    UiEvent::MouseDown
                } else {
                    UiEvent::MouseUp
                };
                let mut ctx = SceneCtx {
                    sound: &self.sound,
                    text: &self.text,
                };
                self.scene.as_mut().map(|s| s.on_event(ev, &mut ctx))
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                let mut ctx = SceneCtx {
                    sound: &self.sound,
                    text: &self.text,
                };
                self.scene
                    .as_mut()
                    .map(|s| s.on_event(UiEvent::Key(0), &mut ctx))
            }
            WindowEvent::RedrawRequested => {
                self.present();
                None
            }
            _ => None,
        };
        if let Some(cmd) = cmd {
            self.apply(cmd, el);
            self.request_redraw();
        }
    }

    fn about_to_wait(&mut self, _el: &ActiveEventLoop) {
        let dt = self.last.elapsed();
        self.last = Instant::now();
        let cmd = {
            let mut ctx = SceneCtx {
                sound: &self.sound,
                text: &self.text,
            };
            self.scene.as_mut().map(|s| s.tick(dt, &mut ctx))
        };
        if let Some(cmd) = cmd {
            let redraw = !matches!(cmd, SceneCmd::Continue);
            self.apply(cmd, _el);
            if redraw {
                self.request_redraw();
            }
        }
    }
}

/// Decode raw PNG bytes into a winit `Icon` (RGBA8). Best-effort: any decode error or an
/// unsupported colour type yields `None`, so a bad icon never breaks window creation.
fn decode_icon(png_bytes: &[u8]) -> Option<winit::window::Icon> {
    let decoder = png::Decoder::new(png_bytes);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    if info.bit_depth != png::BitDepth::Eight {
        return None; // winit wants 8-bit RGBA; our shipped icon is exactly that.
    }
    let frame = &buf[..info.buffer_size()];
    let rgba: Vec<u8> = match info.color_type {
        png::ColorType::Rgba => frame.to_vec(),
        // Expand opaque RGB to RGBA so odd source formats still work.
        png::ColorType::Rgb => frame
            .chunks_exact(3)
            .flat_map(|p| [p[0], p[1], p[2], 0xFF])
            .collect(),
        _ => return None,
    };
    winit::window::Icon::from_rgba(rgba, info.width, info.height).ok()
}

/// Set the macOS Dock / application icon from raw PNG bytes via AppKit.
///
/// Best-effort and silent on failure. Must run on the AppKit main thread — winit's event loop
/// (and therefore `resumed`) already does, and `MainThreadMarker::new()` re-checks it.
#[cfg(target_os = "macos")]
fn set_macos_dock_icon(png: &[u8]) {
    use objc2::ClassType;
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::{MainThreadMarker, NSData};

    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let data = NSData::with_bytes(png);
    if let Some(img) = NSImage::initWithData(NSImage::alloc(), &data) {
        // SAFETY: `setApplicationIconImage:` updates the shared app's Dock icon. We hold a
        // `MainThreadMarker` proving we're on the AppKit main thread (its precondition), and
        // `img` is a valid, retained `NSImage` we just constructed from the PNG data.
        unsafe {
            NSApplication::sharedApplication(mtm).setApplicationIconImage(Some(&img));
        }
    }
}
