//! Кеш видеотекстур на запуск: между картами и при повторном заходе текстура, уже залитая на видеокарту, не заливается снова.
//!
//! Ключ — адрес декодированной текстуры плюс выбор `nomipmap`. Запись держит `Arc<DecodedTexture>`, поэтому адрес не может достаться чужой текстуре, пока запись жива. Кеш один на устройство (`wgpu::Id`): смена устройства сбрасывает всё. Память ограничена: после каждой полной сборки уровня остаются записи этой и предыдущей сборок (повторный заход на соседнюю карту и возврат), старше выбрасываются, а сверх [`BUDGET_BYTES`] выбрасываются самые старые из не нужных текущей карте.
//!
//! Один и тот же `wgpu::Texture` служит и пулу уровня, и телам (вид ограничен нулевым mip-уровнем, [`skin_view`]), и частицам: «один пул на всё», вместо отдельной заливки того же пиксельного массива у каждого прохода.

use super::*;
use std::sync::{Mutex, MutexGuard, OnceLock};

/// Потолок видеопамяти кеша сверх текущей карты (оценка по байтам mip-цепочки).
const BUDGET_BYTES: usize = 512 * 1024 * 1024;

/// Текстура на видеокарте, разделяемая проходами и картами.
pub(in crate::level) struct CachedTexture {
    pub(in crate::level) texture: wgpu::Texture,
    bytes: usize,
    /// Держит адрес ключа занятым: пока жива запись, чужая текстура по этому адресу не появится.
    _source: Option<Arc<DecodedTexture>>,
}

impl CachedTexture {
    /// Текстура без записи в кеше (шахматка-заглушка, текстура без `Arc`-владельца).
    pub(super) fn uncached(texture: wgpu::Texture, bytes: usize) -> Arc<Self> {
        Arc::new(Self {
            texture,
            bytes,
            _source: None,
        })
    }
}

struct Slot {
    texture: Arc<CachedTexture>,
    /// Поколение сборки, в котором запись последний раз понадобилась.
    generation: u64,
}

#[derive(Default)]
struct DeviceCache {
    device: Option<wgpu::Id<wgpu::Device>>,
    generation: u64,
    textures: HashMap<(usize, bool), Slot>,
}

fn cache() -> &'static Mutex<DeviceCache> {
    static CACHE: OnceLock<Mutex<DeviceCache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(DeviceCache::default()))
}

/// Замок кеша для устройства `device`; чужое устройство (пересоздание, другой тест) сбрасывает записи. Отравленный замок (паника другого потока) не мешает: кеш можно просто пересоздать.
fn lock(device: &wgpu::Device) -> MutexGuard<'_, DeviceCache> {
    let mut guard = cache()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let id = device.global_id();
    if guard.device != Some(id) {
        guard.textures.clear();
        guard.generation = 0;
        guard.device = Some(id);
    }
    guard
}

/// Начало полной сборки уровня: новое поколение.
pub(super) fn begin_build(device: &wgpu::Device) {
    lock(device).generation += 1;
}

/// Конец полной сборки уровня: выбросить записи старше предыдущей сборки и держать бюджет.
pub(super) fn finish_build(device: &wgpu::Device) {
    let mut guard = lock(device);
    let current = guard.generation;
    guard
        .textures
        .retain(|_, slot| slot.generation + 1 >= current);
    let mut total: usize = guard.textures.values().map(|slot| slot.texture.bytes).sum();
    if total <= BUDGET_BYTES {
        return;
    }
    let mut old: Vec<((usize, bool), u64, usize)> = guard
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
        guard.textures.remove(&key);
        total -= bytes;
    }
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
    {
        let mut guard = lock(device);
        let generation = guard.generation;
        if let Some(slot) = guard.textures.get_mut(&key) {
            slot.generation = generation;
            return Ok(Arc::clone(&slot.texture));
        }
    }
    // Заливка идёт без замка: она долгая, а кеш читают и из других мест.
    let (texture, bytes) = make()?;
    let cached = Arc::new(CachedTexture {
        texture,
        bytes,
        _source: Some(Arc::clone(source)),
    });
    let mut guard = lock(device);
    let generation = guard.generation;
    guard.textures.insert(
        key,
        Slot {
            texture: Arc::clone(&cached),
            generation,
        },
    );
    Ok(cached)
}

/// Уже залитая текстура для `decoded` (любой вариант `nomipmap`), только из кеша: так находят её тела и частицы. Нет записи — `None`, вызывающий заливает сам, как раньше.
pub(in crate::level) fn find(
    device: &wgpu::Device,
    decoded: &DecodedTexture,
    want_mips: bool,
) -> Option<Arc<CachedTexture>> {
    let address = std::ptr::from_ref(decoded) as usize;
    let mut guard = lock(device);
    let generation = guard.generation;
    // Сначала вариант с mip-уровнями (его же берут частицы), затем одноуровневый; телу годится любой (вид режется до нулевого уровня), частицам — только с mip-уровнями.
    let order: &[bool] = if want_mips { &[false] } else { &[false, true] };
    for &no_mipmap in order {
        if let Some(slot) = guard.textures.get_mut(&(address, no_mipmap)) {
            slot.generation = generation;
            return Some(Arc::clone(&slot.texture));
        }
    }
    None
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

/// Сколько текстур сейчас в видеокеше устройства: шов тестов, повторный заход не должен его растить.
#[must_use]
pub fn cached_texture_count(device: &wgpu::Device) -> usize {
    lock(device).textures.len()
}
