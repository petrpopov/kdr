//! Кеш видеотекстур на запуск: между картами и при повторном заходе текстура, уже залитая на видеокарту, не заливается снова.
//!
//! Ключ — адрес декодированной текстуры плюс выбор `nomipmap`. Запись держит `Weak<DecodedTexture>`: блок `Arc` не освобождается, пока жив `Weak`, поэтому адрес не может достаться чужой текстуре, а пиксели на процессоре запись не удерживает. Память ограничена: после каждой полной сборки уровня остаются записи этой и предыдущей сборок (повторный заход на соседнюю карту и возврат), старше выбрасываются, а сверх [`BUDGET_BYTES`] выбрасываются самые старые из не нужных текущей карте.
//!
//! Кеш работает только для УСТРОЙСТВ, ЗАРЕГИСТРИРОВАННЫХ хозяином ([`register`], общий `Arc<Device>` из [`skin_ui::scene::Presenter::gpu`]): устройство опознаётся по адресу внутри `Arc`, который кеш держит живым, поэтому чужое устройство (пересоздание окна, другой тест с другим `wgpu::Instance`, у которых `global_id` совпадает) ничего из чужого кеша не получит. Для незарегистрированного устройства всё идёт как без кеша.
//!
//! Один и тот же `wgpu::Texture` служит и пулу уровня, и телам (вид ограничен нулевым mip-уровнем, [`skin_view`]), и частицам: «один пул на всё», вместо отдельной заливки того же пиксельного массива у каждого прохода.

use super::*;
use std::sync::{Mutex, OnceLock};

/// Потолок видеопамяти кеша сверх текущей карты (оценка по байтам mip-цепочки).
const BUDGET_BYTES: usize = 512 * 1024 * 1024;

/// Сколько устройств держит кеш одновременно: у игры одно, остальные — пересозданные и забытые.
const MAX_DEVICES: usize = 4;

/// Текстура на видеокарте, разделяемая проходами и картами.
pub(in crate::level) struct CachedTexture {
    pub(in crate::level) texture: wgpu::Texture,
    bytes: usize,
    /// Держит АДРЕС ключа занятым без удержания пикселей (см. доку модуля). `None` — текстура вне кеша.
    source: Option<std::sync::Weak<DecodedTexture>>,
}

impl CachedTexture {
    /// Текстура без записи в кеше (шахматка-заглушка, незарегистрированное устройство).
    pub(super) fn uncached(texture: wgpu::Texture, bytes: usize) -> Arc<Self> {
        Arc::new(Self {
            texture,
            bytes,
            source: None,
        })
    }
}

struct Slot {
    texture: Arc<CachedTexture>,
    /// Поколение сборки, в котором запись последний раз понадобилась.
    generation: u64,
}

struct DeviceCache {
    /// Держит устройство живым, а его адрес — уникальным.
    device: Arc<wgpu::Device>,
    generation: u64,
    /// Сколько заливок прошло через кеш (для проверок).
    uploads: usize,
    textures: HashMap<(usize, bool), Slot>,
}

fn caches() -> &'static Mutex<Vec<DeviceCache>> {
    static CACHES: OnceLock<Mutex<Vec<DeviceCache>>> = OnceLock::new();
    CACHES.get_or_init(|| Mutex::new(Vec::new()))
}

/// Регистрирует устройство хозяина: с этого момента кеш для него работает. Повторная регистрация того же устройства ничего не меняет; сверх [`MAX_DEVICES`] вытесняется самое давнее.
pub fn register(device: &Arc<wgpu::Device>) {
    let mut all = caches()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if all.iter().any(|cache| Arc::ptr_eq(&cache.device, device)) {
        return;
    }
    if all.len() >= MAX_DEVICES {
        all.remove(0);
    }
    all.push(DeviceCache {
        device: Arc::clone(device),
        generation: 0,
        uploads: 0,
        textures: HashMap::new(),
    });
}

/// Выполняет `action` над кешем устройства `device`; `None` — устройство не зарегистрировано. Отравленный замок (паника другого потока) не мешает.
fn with_cache<R>(device: &wgpu::Device, action: impl FnOnce(&mut DeviceCache) -> R) -> Option<R> {
    let mut all = caches()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    all.iter_mut()
        .find(|cache| std::ptr::eq(Arc::as_ptr(&cache.device), device))
        .map(action)
}

/// Начало полной сборки уровня: новое поколение.
pub(super) fn begin_build(device: &wgpu::Device) {
    with_cache(device, |cache| cache.generation += 1);
}

/// Конец полной сборки уровня: выбросить записи старше предыдущей сборки и держать бюджет.
pub(super) fn finish_build(device: &wgpu::Device) {
    with_cache(device, |cache| {
        let current = cache.generation;
        cache.textures.retain(|_, slot| {
            let alive = slot
                .texture
                .source
                .as_ref()
                .is_none_or(|source| source.strong_count() > 0);
            alive && slot.generation + 1 >= current
        });
        let mut total: usize = cache.textures.values().map(|slot| slot.texture.bytes).sum();
        if total <= BUDGET_BYTES {
            return;
        }
        let mut old: Vec<((usize, bool), u64, usize)> = cache
            .textures
            .iter()
            .filter(|(_, slot)| slot.generation < current)
            .map(|(key, slot)| (*key, slot.generation, slot.texture.bytes))
            .collect();
        old.sort_by_key(|(_, generation, _)| *generation);
        for (key, _, bytes) in old {
            if total <= BUDGET_BYTES {
                break;
            }
            cache.textures.remove(&key);
            total -= bytes;
        }
    });
}

fn address(source: &Arc<DecodedTexture>) -> usize {
    Arc::as_ptr(source) as usize
}

/// Текстура из кеша либо созданная `make` и запомненная.
pub(super) fn texture(
    device: &wgpu::Device,
    source: &Arc<DecodedTexture>,
    no_mipmap: bool,
    make: impl FnOnce() -> Result<(wgpu::Texture, usize), GpuError>,
) -> Result<Arc<CachedTexture>, GpuError> {
    let key = (address(source), no_mipmap);
    let lookup = with_cache(device, |cache| {
        let generation = cache.generation;
        cache.textures.get_mut(&key).map(|slot| {
            slot.generation = generation;
            Arc::clone(&slot.texture)
        })
    });
    let Some(found) = lookup else {
        // Устройство не зарегистрировано: без кеша.
        let (texture, bytes) = make()?;
        return Ok(CachedTexture::uncached(texture, bytes));
    };
    if let Some(hit) = found {
        return Ok(hit);
    }
    // Заливка идёт без замка: она долгая, а кеш читают и из других мест.
    let (texture, bytes) = make()?;
    let cached = Arc::new(CachedTexture {
        texture,
        bytes,
        source: Some(Arc::downgrade(source)),
    });
    with_cache(device, |cache| {
        let generation = cache.generation;
        cache.uploads += 1;
        cache.textures.insert(
            key,
            Slot {
                texture: Arc::clone(&cached),
                generation,
            },
        );
    });
    Ok(cached)
}

/// Уже залитая текстура для `decoded` (любой вариант `nomipmap`), только из кеша: так находят её тела и частицы. Нет записи или устройство не зарегистрировано — `None`, вызывающий заливает сам, как раньше.
pub(in crate::level) fn find(
    device: &wgpu::Device,
    decoded: &DecodedTexture,
    want_mips: bool,
) -> Option<Arc<CachedTexture>> {
    let address = std::ptr::from_ref(decoded) as usize;
    with_cache(device, |cache| {
        let generation = cache.generation;
        // Сначала вариант с mip-уровнями (его же берут частицы), затем одноуровневый; телу годится любой (вид режется до нулевого уровня), частицам — только с mip-уровнями.
        let order: &[bool] = if want_mips { &[false] } else { &[false, true] };
        for &no_mipmap in order {
            if let Some(slot) = cache.textures.get_mut(&(address, no_mipmap)) {
                slot.generation = generation;
                return Some(Arc::clone(&slot.texture));
            }
        }
        None
    })
    .flatten()
}

/// Вид только нулевого mip-уровня: точно то, что видела бы одноуровневая текстура тела (сэмплер тела берёт уровень 0 и без mip-уровней).
#[must_use]
pub(in crate::level) fn skin_view(texture: &wgpu::Texture) -> wgpu::TextureView {
    texture.create_view(&wgpu::TextureViewDescriptor {
        base_mip_level: 0,
        mip_level_count: Some(1),
        ..Default::default()
    })
}

/// Сколько текстур сейчас в видеокеше устройства (0 — устройство не зарегистрировано): шов тестов.
#[must_use]
pub fn cached_texture_count(device: &wgpu::Device) -> usize {
    with_cache(device, |cache| cache.textures.len()).unwrap_or(0)
}

/// Сколько текстур заливал кеш зарегистрированного устройства с начала его работы: шов тестов, повторный заход не должен его растить.
#[must_use]
pub fn texture_upload_count(device: &wgpu::Device) -> usize {
    with_cache(device, |cache| cache.uploads).unwrap_or(0)
}
