//! GPU окна: поверхность, режим альфы, шейдер вывода, конвейер blit, выдача кадра и подложка.

use super::*;

/// Whether the surface currently has a nonzero physical extent and may be acquired/drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SurfaceState {
    pub(super) physical_size: (u32, u32),
}

impl SurfaceState {
    pub const fn new(physical_size: (u32, u32)) -> Self {
        Self { physical_size }
    }
    pub const fn physical_size(&self) -> (u32, u32) {
        self.physical_size
    }
    pub const fn drawable(&self) -> bool {
        self.physical_size.0 != 0 && self.physical_size.1 != 0
    }
    pub fn resize(&mut self, physical_size: (u32, u32)) {
        self.physical_size = physical_size;
    }
}

/// A surface is a texture, so its size must stay inside the device's texture-dimension limit.
/// Exceeding it makes `Surface::configure` fail validation, and because that happens inside a
/// non-unwinding platform callback the process aborts rather than returning an error. Clamping
/// keeps an oversized or HiDPI window renderable (letterboxed at the limit) instead of fatal.
pub(super) fn clamp_surface_size(device: &wgpu::Device, width: u32, height: u32) -> (u32, u32) {
    let max = device.limits().max_texture_dimension_2d.max(1);
    (width.clamp(1, max), height.clamp(1, max))
}

/// Режим composite alpha поверхности окна и нужна ли для него премультипликация холста.
/// **Прозрачному** (shaped) окну нужен блендящий режим; `PostMultiplied` предпочтителен — холст
/// хранит straight alpha. **Непрозрачное** обязано просить `Opaque`: блендовые стадии уровня
/// (стекло, дым, декали) оставляют альфу < 1, present-blit пробрасывает её, и неопаковый режим
/// пропускал РАБОЧИЙ СТОЛ в эти пиксели (`h_house`: 11.9% кадра с alpha < 255, стекло 191/255), а
/// живые кадры расходились с offscreen-съёмкой.
#[must_use]
pub fn choose_alpha_mode(
    transparent: bool,
    available: &[wgpu::CompositeAlphaMode],
) -> (wgpu::CompositeAlphaMode, bool) {
    let has = |mode| available.contains(&mode);
    if !transparent && has(wgpu::CompositeAlphaMode::Opaque) {
        return (wgpu::CompositeAlphaMode::Opaque, false);
    }
    if has(wgpu::CompositeAlphaMode::PostMultiplied) {
        // Straight alpha: the canvas needs no pre-multiplication.
        return (wgpu::CompositeAlphaMode::PostMultiplied, false);
    }
    if has(wgpu::CompositeAlphaMode::PreMultiplied) {
        return (wgpu::CompositeAlphaMode::PreMultiplied, true);
    }
    // Whatever the platform offers; transparency simply will not engage.
    (
        available
            .first()
            .copied()
            .unwrap_or(wgpu::CompositeAlphaMode::Auto),
        false,
    )
}

/// The explicit recovery policy for a failed wgpu surface acquire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SurfaceErrorAction {
    Reconfigure,
    Skip,
    Exit,
}

/// Что делать с результатом `Surface::get_current_texture`: кадр (`Ok`) или действие при неудаче.
/// В wgpu 30 вместо `Result<_, SurfaceError>` приходит перечисление `CurrentSurfaceTexture`;
/// нехватка памяти теперь паника/потеря устройства, а не вариант ошибки, поэтому `Exit` отсюда не возвращается.
pub fn surface_texture_or_action(
    current: wgpu::CurrentSurfaceTexture,
) -> Result<wgpu::SurfaceTexture, SurfaceErrorAction> {
    match current {
        wgpu::CurrentSurfaceTexture::Success(texture)
        | wgpu::CurrentSurfaceTexture::Suboptimal(texture) => Ok(texture),
        wgpu::CurrentSurfaceTexture::Lost | wgpu::CurrentSurfaceTexture::Outdated => {
            Err(SurfaceErrorAction::Reconfigure)
        }
        wgpu::CurrentSurfaceTexture::Timeout
        | wgpu::CurrentSurfaceTexture::Occluded
        | wgpu::CurrentSurfaceTexture::Validation => Err(SurfaceErrorAction::Skip),
    }
}

/// The screen-wide tone curve this presenter applies to every canvas it blits, ≙ the hardware gamma
/// ramp a DirectDraw app uploads with `IDirectDrawGammaControl::SetGammaRamp`.
pub(super) static PRESENT_GAMMA: std::sync::atomic::AtomicU32 =
    std::sync::atomic::AtomicU32::new(0x3f80_0000);

/// Set the screen-wide tone curve exponent — see `PRESENT_GAMMA`. Values are used as `1/gamma`,
/// so `1.0` is the identity and larger values brighten.
pub fn set_present_gamma(gamma: f32) {
    PRESENT_GAMMA.store(gamma.to_bits(), std::sync::atomic::Ordering::Relaxed);
}

/// Хук «раз в кадр» хоста: зовётся из главного цикла перед тиком сцены (меню, загрузка и уровень — одно
/// место). Хост сам ограничивает частоту работы (проверка `system.cfg` раз в секунду).
pub(super) static FRAME_HOOK: std::sync::OnceLock<fn()> = std::sync::OnceLock::new();

/// Поставить хук кадра (повторный вызов ничего не меняет).
pub fn install_frame_hook(hook: fn()) {
    let _ = FRAME_HOOK.set(hook);
}

/// The current screen-wide tone curve exponent.
#[must_use]
pub fn present_gamma() -> f32 {
    f32::from_bits(PRESENT_GAMMA.load(std::sync::atomic::Ordering::Relaxed))
}

/// Blit полноэкранного треугольника. Альфа-бленд делает композитор ОС (через `alpha_mode`
/// поверхности), поэтому бленд в проходе — REPLACE; `premultiply` лишь премультиплицирует цвет
/// холста для `PreMultiplied`. `blit.x` — этот флаг (float, чтобы uniform был одним `vec4<f32>`),
/// `blit.y` — экспонента [`PRESENT_GAMMA`], `blit.z` — sRGB ли текстура холста. ⛔ `blit.z` важен:
/// на sRGB-поверхности `textureSample` возвращает уже ДЕКОДИРОВАННОЕ в линейное, а рампа оригинала
/// действует на 8-битный гамма-кодированный байт — значение кодируется обратно, пропускается через
/// рампу и декодируется снова.
pub(super) const SHADER: &str = r#"
@group(0) @binding(0) var tex: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;
@group(0) @binding(2) var<uniform> blit: vec4<f32>;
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
fn gamma_to_linear(c: vec3<f32>) -> vec3<f32> {
    let cutoff = c < vec3<f32>(0.04045);
    let low = c / 12.92;
    let high = pow((max(c, vec3<f32>(0.0)) + 0.055) / 1.055, vec3<f32>(2.4));
    return select(high, low, cutoff);
}
fn linear_to_gamma(c: vec3<f32>) -> vec3<f32> {
    let cutoff = c < vec3<f32>(0.0031308);
    let low = c * 12.92;
    let high = 1.055 * pow(max(c, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(high, low, cutoff);
}
@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    let c = textureSample(tex, samp, in.uv);
    var rgb = c.rgb;
    // ⛔ `gamma == 1.0` returns EXACTLY the sampled value -- not "almost". A host that never sets a
    // gamma must be bit-identical to this presenter before the ramp existed, and the sRGB round trip
    // below is only identity to float precision.
    if (blit.y != 1.0) {
        var encoded = rgb;
        if (blit.z > 0.5) { encoded = linear_to_gamma(rgb); }
        let ramped = clamp(pow(clamp(encoded, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0 / blit.y)), vec3<f32>(0.0), vec3<f32>(1.0));
        rgb = ramped;
        if (blit.z > 0.5) { rgb = gamma_to_linear(ramped); }
    }
    // Alpha is not part of a colour ramp and passes through untouched.
    if (blit.x > 0.5) { return vec4<f32>(rgb * c.a, c.a); }
    return vec4<f32>(rgb, c.a);
}
"#;

/// All persistent wgpu state for the presentation path. The `texture` is `w×h` (the skin
/// size); every frame we upload the composited canvas into it and blit it fullscreen.
pub(super) struct Gfx {
    pub(super) window: Arc<Window>,
    pub(super) surface: wgpu::Surface<'static>,
    pub(super) device: Arc<wgpu::Device>,
    pub(super) queue: Arc<wgpu::Queue>,
    pub(super) config: wgpu::SurfaceConfiguration,
    pub(super) pipeline: wgpu::RenderPipeline,
    pub(super) bind_group: wgpu::BindGroup,
    pub(super) texture: wgpu::Texture,
    /// Тот же холст с билинейным фильтром: родной размер при окне меньше холста вписывается вниз, а не Nearest-ом.
    pub(super) linear_bind_group: wgpu::BindGroup,
    /// Размытый фон за холстом меню и его текстура/группа привязок (пересоздаются при смене размера окна).
    pub(super) backdrop: Option<BackdropGpu>,
    /// Билинейный сэмплер фона (общий с [`Self::linear_bind_group`]).
    pub(super) linear_sampler: wgpu::Sampler,
    // Kept alive for the lifetime of the surface; the bind group already refers to them
    // internally, so they're not read again after setup.
    #[allow(dead_code)]
    pub(super) sampler: wgpu::Sampler,
    /// Rewritten every present, because its gamma half tracks [`PRESENT_GAMMA`] and the player can
    /// move that with a slider mid-frame.
    pub(super) uniform_buffer: wgpu::Buffer,
    /// The premultiply flag the chosen `alpha_mode` settled on, kept so the uniform can be rebuilt
    /// without re-deriving it.
    pub(super) premultiply: u32,
    /// Whether the presentation texture is an sRGB format, i.e. whether `textureSample` hands the
    /// shader a linear value. See [`SHADER`]'s own doc for why the ramp needs to know.
    pub(super) srgb_source: bool,
    /// Снимки показанных кадров для разработчика (`KDR_FRAME_SHOTS`, [`crate::frame_shots`]).
    pub(super) shots: Option<crate::frame_shots::FrameShots>,
    /// Что показывает поверхность после последнего показа холста; `None` — неизвестно (первый кадр, показ GPU-сцены, ошибка поверхности).
    pub(super) last_canvas: Option<CanvasStamp>,
    /// Поверхность нужно перерисовать, даже если холст не менялся (размер, expose, возврат окна). Снимается показом.
    pub(super) force_present: bool,
    /// Растёт при каждой смене [`Self::last_canvas`]: вызывающий, запомнивший номер после своего показа, по нему знает, что поверхность держит его холст, без сравнения пикселей.
    pub(super) canvas_serial: u64,
}

impl Gfx {
    /// Презентационная текстура ровно `w`×`h`: пересоздаётся (вместе с привязками), если размер другой. HD-кадр после уменьшения до вьюпорта имеет размер окна, а не 800×600.
    pub(super) fn ensure_texture(&mut self, w: u32, h: u32) {
        let (w, h) = (w.max(1), h.max(1));
        if self.texture.width() == w && self.texture.height() == h {
            return;
        }
        let format = if self.srgb_source {
            wgpu::TextureFormat::Bgra8UnormSrgb
        } else {
            wgpu::TextureFormat::Bgra8Unorm
        };
        self.texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("skin"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = self
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        self.bind_group = blit_bind_group(
            &self.device,
            &self.pipeline,
            &view,
            &self.sampler,
            &self.uniform_buffer,
        );
        self.linear_bind_group = blit_bind_group(
            &self.device,
            &self.pipeline,
            &view,
            &self.linear_sampler,
            &self.uniform_buffer,
        );
    }
}

/// Отпечаток показанного холста: точное содержимое и всё, от чего зависит итоговая картинка. Равный отпечаток — кадр тот же, заливку и показ можно пропустить.
pub(super) struct CanvasStamp {
    px: Vec<u32>,
    size: (u32, u32),
    viewport: Option<Viewport>,
    mode: crate::scene::CanvasPresentation,
    surface: (u32, u32),
    gamma_bits: u32,
}

impl CanvasStamp {
    /// Совпадает ли всё, кроме содержимого холста.
    fn same_setup(
        &self,
        size: (u32, u32),
        viewport: Option<Viewport>,
        mode: crate::scene::CanvasPresentation,
        surface: (u32, u32),
    ) -> bool {
        self.size == size
            && self.viewport == viewport
            && self.mode == mode
            && self.surface == surface
            && self.gamma_bits == present_gamma().to_bits()
    }
}

/// Текстура размытого фона и её привязки; размер — [`crate::backdrop::backdrop_size`] окна.
pub(super) struct BackdropGpu {
    pub(super) texture: wgpu::Texture,
    pub(super) bind_group: wgpu::BindGroup,
    pub(super) size: (u32, u32),
}

/// Поверхность, адаптер, устройство и очередь wgpu для окна.
pub(super) struct GpuContext {
    pub(super) surface: wgpu::Surface<'static>,
    pub(super) adapter: wgpu::Adapter,
    pub(super) device: Arc<wgpu::Device>,
    pub(super) queue: Arc<wgpu::Queue>,
}

/// Build all persistent wgpu state for a window whose presentation texture is `tex_w × tex_h`.
/// (Extracted verbatim from the original `Driver::resumed`; the only change is that the skin
/// dimensions become the `tex_w`/`tex_h` parameters and it returns the `Gfx` instead of storing it.)
pub(super) fn create_gfx(
    window: Arc<Window>,
    tex_w: u32,
    tex_h: u32,
    transparent: bool,
) -> Result<Gfx, WindowError> {
    let GpuContext {
        surface,
        adapter,
        device,
        queue,
    } = init_wgpu(&window)?;
    let (config, premultiply) =
        configure_surface(&window, &surface, &adapter, &device, transparent)?;
    crate::boot::mark("  gpu: surface configured");

    // ---- Skin texture (w×h), sampler, uniform, bind group, pipeline ----
    let tex_format = if config.format.is_srgb() {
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
        mipmap_filter: wgpu::MipmapFilterMode::Nearest,
        ..Default::default()
    });
    // One `vec4<f32>`: the premultiply flag, the present gamma, two words of padding.
    // `COPY_DST` because the gamma half moves at runtime -- the player drags a slider.
    let uniform_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("blit"),
        contents: &blit_uniform(premultiply, tex_format.is_srgb()),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });
    let (pipeline, bind_group) =
        create_blit_pipeline(&device, config.format, &tex_view, &sampler, &uniform_buffer);
    let linear_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("skin linear"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Nearest,
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        ..Default::default()
    });
    let linear_bind_group = blit_bind_group(
        &device,
        &pipeline,
        &tex_view,
        &linear_sampler,
        &uniform_buffer,
    );

    crate::boot::mark("  gpu: blit pipeline");
    let shots = crate::frame_shots::FrameShots::from_env()
        .filter(|_| config.usage.contains(wgpu::TextureUsages::COPY_SRC));
    Ok(Gfx {
        window,
        surface,
        device,
        queue,
        config,
        pipeline,
        bind_group,
        texture,
        linear_bind_group,
        backdrop: None,
        linear_sampler,
        sampler,
        uniform_buffer,
        premultiply,
        shots,
        last_canvas: None,
        canvas_serial: 0,
        force_present: true,
        srgb_source: tex_format.is_srgb(),
    })
}

/// wgpu init (block on the async adapter/device requests).
pub(super) fn init_wgpu(window: &Arc<Window>) -> Result<GpuContext, WindowError> {
    let instance = wgpu::Instance::default();
    crate::boot::mark("  gpu: instance");
    let surface = instance.create_surface(window.clone())?;
    crate::boot::mark("  gpu: surface");
    let (adapter, device, queue) = pollster::block_on(async {
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::default(),
                force_fallback_adapter: false,
                compatible_surface: Some(&surface),
                ..Default::default()
            })
            .await
            .map_err(|_| WindowError::NoAdapter)?;
        // Лог игрока (`kdgame::core::logging`) должен называть видеокарту: без неё разбор «не запускается/артефакты» слеп.
        let info = adapter.get_info();
        eprintln!(
            "kdrport: GPU adapter: {} ({:?}, {:?}), driver \"{}\" {}",
            info.name, info.backend, info.device_type, info.driver, info.driver_info
        );
        crate::scene::publish_adapter_info(info.clone());
        crate::boot::mark("  gpu: adapter");
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("skin_ui"),
                // Кеш конвейеров драйвера (Vulkan; на Metal признака нет и ничего не запрашивается).
                required_features: adapter.features() & wgpu::Features::PIPELINE_CACHE,
                // Нижний downlevel-пол ради переносимости, но реальный потолок размера текстуры
                // адаптера: поверхность — текстура, а downlevel-лимит 2048 меньше обычного окна
                // рабочего стола на HiDPI и ронял валидацию `Surface::configure` (процесс падал
                // при ресайзе).
                required_limits: wgpu::Limits::downlevel_defaults()
                    .using_resolution(adapter.limits()),
                memory_hints: wgpu::MemoryHints::default(),
                ..Default::default()
            })
            .await?;
        Ok::<_, WindowError>((adapter, device, queue))
    })?;
    crate::boot::mark("  gpu: device");
    Ok(GpuContext {
        surface,
        adapter,
        device: Arc::new(device),
        queue: Arc::new(queue),
    })
}

/// Surface config: size = actual physical inner size (matches the window on any DPI).
/// Возвращает конфигурацию и флаг premultiply выбранного `alpha_mode`.
pub(super) fn configure_surface(
    window: &Window,
    surface: &wgpu::Surface<'static>,
    adapter: &wgpu::Adapter,
    device: &wgpu::Device,
    transparent: bool,
) -> Result<(wgpu::SurfaceConfiguration, u32), WindowError> {
    let size = window.inner_size();
    let (sw, sh) = (size.width.max(1), size.height.max(1));
    let caps = surface.get_capabilities(adapter);
    let format = caps
        .formats
        .iter()
        .copied()
        .find(|f| *f == wgpu::TextureFormat::Bgra8UnormSrgb)
        .or_else(|| caps.formats.first().copied())
        .ok_or(WindowError::NoSurfaceFormat)?;
    // A transparent (shaped) window needs the compositor to honour per-pixel alpha; an opaque one
    // must NOT be composited by alpha at all. See `choose_alpha_mode`.
    let (alpha_mode, premultiply) = {
        let (mode, premultiply) = choose_alpha_mode(transparent, &caps.alpha_modes);
        (mode, u32::from(premultiply))
    };
    eprintln!(
        "skin_ui/wgpu: alpha_mode={alpha_mode:?} format={format:?} premultiply={premultiply} \
             (available alpha_modes={:?})",
        caps.alpha_modes
    );
    let (sw, sh) = clamp_surface_size(device, sw, sh);
    // Снимки кадров (`KDR_FRAME_SHOTS`) читают поверхность обратно: только по просьбе разработчика и если ОС это позволяет.
    let usage = if std::env::var_os(crate::frame_shots::DIR_VAR).is_some()
        && caps.usages.contains(wgpu::TextureUsages::COPY_SRC)
    {
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC
    } else {
        wgpu::TextureUsages::RENDER_ATTACHMENT
    };
    let config = wgpu::SurfaceConfiguration {
        usage,
        format,
        color_space: wgpu::SurfaceColorSpace::Auto,
        width: sw,
        height: sh,
        present_mode: wgpu::PresentMode::Fifo,
        desired_maximum_frame_latency: 2,
        alpha_mode,
        view_formats: vec![],
    };
    surface.configure(device, &config);
    Ok((config, premultiply))
}

/// Раскладка привязок, bind group и конвейер fullscreen-блита текстуры скина.
/// Привязки блита (текстура, сэмплер, uniform) к уже созданному конвейеру: раскладка берётся у него.
pub(super) fn blit_bind_group(
    device: &wgpu::Device,
    pipeline: &wgpu::RenderPipeline,
    tex_view: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
    uniform_buffer: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("skin extra"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(tex_view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: uniform_buffer.as_entire_binding(),
            },
        ],
    })
}

pub(super) fn create_blit_pipeline(
    device: &wgpu::Device,
    target_format: wgpu::TextureFormat,
    tex_view: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
    uniform_buffer: &wgpu::Buffer,
) -> (wgpu::RenderPipeline, wgpu::BindGroup) {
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
                resource: wgpu::BindingResource::TextureView(tex_view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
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
        bind_group_layouts: &[Some(&bgl)],
        immediate_size: 0,
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("skin"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs"),
            buffers: &[],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs"),
            targets: &[Some(wgpu::ColorTargetState {
                format: target_format,
                blend: Some(wgpu::BlendState::REPLACE),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    });
    (pipeline, bind_group)
}

/// The 16 bytes behind the shader's `blit` uniform: premultiply flag, present gamma, whether the
/// canvas texture is sRGB, padding.
pub(super) fn blit_uniform(premultiply: u32, srgb_source: bool) -> [u8; 16] {
    let mut bytes = [0u8; 16];
    bytes[0..4].copy_from_slice(&(premultiply as f32).to_le_bytes());
    bytes[4..8].copy_from_slice(&present_gamma().to_le_bytes());
    bytes[8..12].copy_from_slice(&f32::from(u8::from(srgb_source)).to_le_bytes());
    bytes
}

/// Upload a composited canvas into the presentation texture and blit it. Shared by both drivers.
pub(super) fn present_canvas(
    gfx: Option<&mut Gfx>,
    frame: &crate::raster::Canvas,
    viewport: Option<Viewport>,
    mode: crate::scene::CanvasPresentation,
    drawable: bool,
    // Номер [`Gfx::canvas_serial`] после прошлого показа ЭТОГО ЖЕ холста, если вызывающий знает, что холст с тех пор не менялся: тогда пиксели не сравниваются.
    unchanged_since: Option<u64>,
) -> Option<SurfaceErrorAction> {
    let g = gfx?;
    let surface_size = (g.config.width, g.config.height);
    // HD-холст (множитель больше 1) показывается уменьшенным до вьюпорта усреднением по площади: размер того, что реально уходит на видеокарту, равен вьюпорту, и рисуется оно 1:1.
    let hd_target = viewport
        .filter(|v| frame.scale > 1 && v.width != 0 && v.height != 0)
        .map(|v| (v.width, v.height));
    let shown_size = hd_target.unwrap_or((frame.w, frame.h));
    // Холст не менялся (содержимое, окно, режим, гамма), никто не требует перерисовки и снимок не пора делать: поверхность уже держит этот кадр, ни заливка, ни размытие, ни показ не нужны.
    let same_setup = g
        .last_canvas
        .as_ref()
        .is_some_and(|s| s.same_setup(shown_size, viewport, mode, surface_size));
    let known_unchanged = same_setup && unchanged_since == Some(g.canvas_serial);
    // Уменьшение HD-холста дорого; когда вызывающий ручается, что холст тот же, его не делаем.
    let reduced = hd_target
        .filter(|_| !known_unchanged)
        .map(|(w, h)| crate::raster::downscale_area(frame, w, h));
    let frame = reduced.as_ref().unwrap_or(frame);
    let same_pixels =
        same_setup && (known_unchanged || g.last_canvas.as_ref().is_some_and(|s| s.px == frame.px));
    let shot_due = g.shots.as_ref().is_some_and(|s| s.is_due());
    if same_pixels && !g.force_present && !shot_due {
        return None;
    }
    g.force_present = false;
    // Пока кадр не показан целиком, считаем, что поверхность его не держит.
    if same_pixels {
        // Те же пиксели (expose, снимок): текстуры и размытый фон уже верны.
    } else {
        g.canvas_serial += 1;
        match g.last_canvas.as_mut() {
            Some(stamp) => {
                stamp.px.clear();
                stamp.px.extend_from_slice(&frame.px);
                stamp.size = (frame.w, frame.h);
                stamp.viewport = viewport;
                stamp.mode = mode;
                stamp.surface = surface_size;
                stamp.gamma_bits = present_gamma().to_bits();
            }
            None => {
                g.last_canvas = Some(CanvasStamp {
                    px: frame.px.clone(),
                    size: (frame.w, frame.h),
                    viewport,
                    mode,
                    surface: surface_size,
                    gamma_bits: present_gamma().to_bits(),
                });
            }
        }
    }
    // The tone curve can have moved since the last frame (the player is dragging the gamma slider),
    // so the uniform is refreshed here rather than only at setup.
    g.queue.write_buffer(
        &g.uniform_buffer,
        0,
        &blit_uniform(g.premultiply, g.srgb_source),
    );
    // Canvas.px is 0xAARRGGBB little-endian == B,G,R,A bytes in memory, matching the
    // Bgra8 texture. No unsafe: expand each u32 to its 4 LE bytes.
    if !same_pixels {
        g.ensure_texture(frame.w, frame.h);
        let mut bytes = vec![0u8; frame.px.len() * 4];
        for (chunk, p) in bytes.chunks_exact_mut(4).zip(&frame.px) {
            chunk.copy_from_slice(&p.to_le_bytes());
        }
        g.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &g.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &bytes,
            wgpu::TexelCopyBufferLayout {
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
    }

    // Размытый фон нужен, только когда у холста меню есть поля: на кратном холсту окне (1600×1200) он не строится вовсе.
    let backdrop_percent = mode.backdrop_percent();
    let wants_backdrop = backdrop_percent.is_some()
        && viewport.is_some_and(|v| {
            v.width != 0 && v.height != 0 && (v.width < surface_size.0 || v.height < surface_size.1)
        });
    // Размытие — самое дорогое: строим заново, только когда холст или окно изменились (или фона ещё нет).
    if wants_backdrop && (!same_pixels || g.backdrop.is_none()) {
        upload_backdrop(g, frame, surface_size, backdrop_percent.unwrap_or(100));
    }
    let output = match surface_texture_or_action(g.surface.get_current_texture()) {
        Ok(o) => o,
        Err(action) => {
            // Кадр не показан: в следующий раз рисуем заново.
            g.last_canvas = None;
            g.canvas_serial += 1;
            match action {
                SurfaceErrorAction::Reconfigure if drawable => {
                    g.surface.configure(&g.device, &g.config)
                }
                SurfaceErrorAction::Exit => eprintln!("skin_ui/wgpu: out of memory"),
                SurfaceErrorAction::Reconfigure | SurfaceErrorAction::Skip => {}
            }
            return Some(action);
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
                depth_slice: None,
                ops: wgpu::Operations {
                    // Legacy shaped windows retain transparent clearing; letterboxed Canvas scenes
                    // explicitly clear their complete surface black before drawing the viewport.
                    load: wgpu::LoadOp::Clear(if viewport.is_some() {
                        wgpu::Color::BLACK
                    } else {
                        wgpu::Color {
                            r: 0.0,
                            g: 0.0,
                            b: 0.0,
                            a: 0.0,
                        }
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        let drawable = viewport.is_none_or(|viewport| viewport.width != 0 && viewport.height != 0);
        if let Some(viewport) =
            viewport.filter(|viewport| viewport.width != 0 && viewport.height != 0)
        {
            rpass.set_viewport(
                viewport.x as f32,
                viewport.y as f32,
                viewport.width as f32,
                viewport.height as f32,
                0.0,
                1.0,
            );
        }
        if drawable {
            rpass.set_pipeline(&g.pipeline);
            if let (true, Some(backdrop)) = (wants_backdrop, g.backdrop.as_ref()) {
                // Сначала фон на всё окно (билинейно растянутая маленькая картинка), затем чёткий холст поверх.
                rpass.set_viewport(
                    0.0,
                    0.0,
                    surface_size.0 as f32,
                    surface_size.1 as f32,
                    0.0,
                    1.0,
                );
                rpass.set_bind_group(0, &backdrop.bind_group, &[]);
                rpass.draw(0..3, 0..1);
                if let Some(viewport) = viewport {
                    rpass.set_viewport(
                        viewport.x as f32,
                        viewport.y as f32,
                        viewport.width as f32,
                        viewport.height as f32,
                        0.0,
                        1.0,
                    );
                }
            }
            // Родной размер вписывается ВНИЗ билинейно (окно меньше холста); во всех прочих случаях целый множитель — Nearest.
            let downscaled = matches!(
                mode,
                crate::scene::CanvasPresentation::Native
                    | crate::scene::CanvasPresentation::NativeBlurred(_)
            ) && viewport.is_some_and(|v| v.width < frame.w || v.height < frame.h);
            rpass.set_bind_group(
                0,
                if downscaled {
                    &g.linear_bind_group
                } else {
                    &g.bind_group
                },
                &[],
            );
            rpass.draw(0..3, 0..1);
        }
    }
    let shot = g
        .shots
        .as_mut()
        .and_then(crate::frame_shots::FrameShots::due)
        .and_then(|path| {
            crate::frame_shots::copy_frame(&g.device, &mut encoder, &output.texture, path)
        });
    g.queue.submit(std::iter::once(encoder.finish()));
    if let Some(shot) = shot {
        shot.finish(&g.device);
    }
    g.queue.present(output);
    None
}

/// Строит размытый фон из `frame` для окна `surface_size` и кладёт в текстуру [`BackdropGpu`] (создаёт заново при смене размера).
pub(super) fn upload_backdrop(
    g: &mut Gfx,
    frame: &crate::raster::Canvas,
    surface_size: (u32, u32),
    percent: u8,
) {
    let small = crate::backdrop::blurred_backdrop(frame, surface_size, percent);
    if g.backdrop
        .as_ref()
        .is_none_or(|b| b.size != (small.w, small.h))
    {
        let texture = g.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("skin backdrop"),
            size: wgpu::Extent3d {
                width: small.w,
                height: small.h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: g.texture.format(),
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = blit_bind_group(
            &g.device,
            &g.pipeline,
            &view,
            &g.linear_sampler,
            &g.uniform_buffer,
        );
        g.backdrop = Some(BackdropGpu {
            texture,
            bind_group,
            size: (small.w, small.h),
        });
    }
    if let Some(backdrop) = g.backdrop.as_ref() {
        let bytes: Vec<u8> = small.px.iter().flat_map(|p| p.to_le_bytes()).collect();
        g.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &backdrop.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &bytes,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(small.w * 4),
                rows_per_image: Some(small.h),
            },
            wgpu::Extent3d {
                width: small.w,
                height: small.h,
                depth_or_array_layers: 1,
            },
        );
    }
}

#[cfg(test)]
mod blit_uniform_tests {
    use super::{blit_uniform, present_gamma, set_present_gamma};

    /// The uniform the presenter hands the shader is `vec4<f32>`: premultiply flag, present gamma,
    /// padding. A layout slip here is invisible in a test that only checks pixels on a machine with
    /// a GPU, and this crate's suite has none.
    #[test]
    fn the_blit_uniform_carries_the_flag_and_the_live_gamma() {
        // Default is the identity curve, so a host that never mentions gamma pays nothing.
        assert_eq!(present_gamma(), 1.0);
        let bytes = blit_uniform(0, false);
        assert_eq!(f32::from_le_bytes(bytes[0..4].try_into().unwrap()), 0.0);
        assert_eq!(f32::from_le_bytes(bytes[4..8].try_into().unwrap()), 1.0);
        assert_eq!(f32::from_le_bytes(bytes[8..12].try_into().unwrap()), 0.0);
        assert_eq!(&bytes[12..16], &[0u8; 4], "the padding stays zero");

        // ...and all three move independently.
        set_present_gamma(2.5);
        let bytes = blit_uniform(1, true);
        assert_eq!(f32::from_le_bytes(bytes[0..4].try_into().unwrap()), 1.0);
        assert_eq!(f32::from_le_bytes(bytes[4..8].try_into().unwrap()), 2.5);
        assert_eq!(f32::from_le_bytes(bytes[8..12].try_into().unwrap()), 1.0);
        set_present_gamma(1.0);
    }
}

#[cfg(test)]
mod alpha_mode_tests {
    use super::choose_alpha_mode;
    use wgpu::CompositeAlphaMode::{Auto, Opaque, PostMultiplied, PreMultiplied};

    /// The regression this exists for: the game window is opaque, and composing it by alpha let the
    /// desktop through every blended pixel of the level (glass at alpha 191/255 on `h_house`).
    #[test]
    fn an_opaque_window_is_never_composited_by_alpha() {
        for available in [
            vec![Opaque, PostMultiplied],
            vec![PostMultiplied, Opaque],
            vec![Opaque, PreMultiplied, PostMultiplied],
            vec![Opaque],
        ] {
            assert_eq!(
                choose_alpha_mode(false, &available),
                (Opaque, false),
                "{available:?}"
            );
        }
    }

    #[test]
    fn a_transparent_window_prefers_straight_alpha() {
        assert_eq!(
            choose_alpha_mode(true, &[Opaque, PreMultiplied, PostMultiplied]),
            (PostMultiplied, false)
        );
    }

    /// Pre-multiplied is the fallback for a shaped window, and it is the only mode that asks the
    /// canvas to be pre-multiplied.
    #[test]
    fn a_transparent_window_falls_back_to_premultiplied() {
        assert_eq!(
            choose_alpha_mode(true, &[Opaque, PreMultiplied]),
            (PreMultiplied, true)
        );
    }

    /// An opaque window on a platform that does not offer `Opaque` still has to configure
    /// something, and a shaped window on a platform with no blending mode simply will not be
    /// transparent — neither case may panic.
    #[test]
    fn falls_back_to_whatever_the_platform_offers() {
        assert_eq!(
            choose_alpha_mode(false, &[PostMultiplied]),
            (PostMultiplied, false)
        );
        assert_eq!(choose_alpha_mode(true, &[Opaque]), (Opaque, false));
        assert_eq!(choose_alpha_mode(false, &[]), (Auto, false));
    }
}

#[cfg(test)]
mod shader_tests {
    /// Шейдер окна создаётся только при запуске игры, ни один другой тест его не компилирует:
    /// правка текста (однажды разрезка файла вписала `pub(super)` внутрь WGSL) роняла игру на старте.
    #[test]
    fn the_window_shader_parses_and_validates() {
        let module = naga::front::wgsl::parse_str(super::SHADER).expect("WGSL окна разбирается");
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty(),
        )
        .validate(&module)
        .expect("WGSL окна проходит проверку");
    }
}

#[cfg(test)]
mod canvas_stamp_tests {
    use super::CanvasStamp;
    use crate::scene::CanvasPresentation::{Letterbox, Native};

    fn stamp(frame: &crate::raster::Canvas) -> CanvasStamp {
        CanvasStamp {
            px: frame.px.clone(),
            size: (frame.w, frame.h),
            viewport: None,
            mode: Letterbox,
            surface: (800, 600),
            gamma_bits: super::present_gamma().to_bits(),
        }
    }

    /// Отпечаток равен только при тех же размере холста, режиме и окне: иначе кадр показывают заново.
    #[test]
    fn the_stamp_matches_only_an_identical_setup() {
        let frame = crate::raster::Canvas::new(4, 3);
        let stamp = stamp(&frame);
        assert!(stamp.same_setup((frame.w, frame.h), None, Letterbox, (800, 600)));
        assert!(!stamp.same_setup((frame.w, frame.h), None, Native, (800, 600)));
        assert!(!stamp.same_setup((frame.w, frame.h), None, Letterbox, (801, 600)));
        let other = crate::raster::Canvas::new(5, 3);
        assert!(!stamp.same_setup((other.w, other.h), None, Letterbox, (800, 600)));
    }
}
