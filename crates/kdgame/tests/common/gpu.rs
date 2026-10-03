//! Общее для GPU-тестов: устройство wgpu.

#![allow(dead_code)]

/// Устройство для внеэкранной отрисовки. Адаптера нет — паника: GPU-слой включают осознанно
/// (`--features gpu`), и молчаливый пропуск превращал бы зелёный прогон в пустой.
///
/// # Panics
/// Если ни один адаптер wgpu не нашёлся или устройство не создалось.
pub fn test_device() -> (wgpu::Device, wgpu::Queue) {
    let device = pollster::block_on(async {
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
                    label: Some("kdgame-test"),
                    required_features: wgpu::Features::empty(),
                    required_limits: adapter.limits(),
                    memory_hints: wgpu::MemoryHints::MemoryUsage,
                },
                None,
            )
            .await
            .ok()
    });
    device.expect("нет адаптера wgpu: GPU-тесты требуют настоящего устройства (Metal/Vulkan/DX12)")
}
