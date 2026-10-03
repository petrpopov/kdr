use crate::level::scene::*;

/// Разрушение: обломки, осколки, трассы разрушаемых объектов и виды разбросанных предметов (трогает только combat/destruction.rs).
pub(in crate::level::scene) struct Destruction {
    /// Обломки разрушенных объектов — скины `Animations/skins/items/{wood|metal|stone}_{1..5}.skin` ([ДАН], все пятнадцать в поставке).
    /// Рисуются как дроп с трупа ([`GameScene::scattered_item_frame`]); полёт — [ДИЗ] ctor `sub_4EE760` + тик `sub_4EF230` (слои `ModelDestructEffect`), двигает [`GameScene::advance_destruction`].
    pub(in crate::level::scene) debris: Vec<Debris>,
    /// ОСКОЛКИ стекла — треугольники меша разрушенного объекта ([ДИЗ] ctor `sub_4D0430` + тик `sub_4D1570`, слой `GlassDestruct` системы `wood_destruct`).
    /// Геометрия — отдельный дроу в [`GameScene::prepared`] (`shard:{obj}:{i}`), матрица пушится каждый кадр ([`GameScene::shard_pushes`] → [`crate::level::gpu::GpuLevel::set_draw_model_override`]); тик — [`GameScene::advance_destruction`].
    pub(in crate::level::scene) shards: Vec<Shard>,
    /// Ленивые трейсы мешей destructible-размещений: `индекс размещения → WorldTrace` мировых треугольников его дроу.
    /// Строится по первому запросу пули ([`GameScene::destructible_mesh_hit`]) из [`crate::level::gpu::draw_raw_triangles`]; геометрия статична, кэш не инвалидируется.
    pub(in crate::level::scene) object_traces: BTreeMap<usize, WorldTrace>,
    /// Случайные угол и масштаб каждой лежащей вещи, по одному броску на предмет
    /// (`[ДИЗ 0x40F5CF..0x40F604]`). Ключ -- номер записи реестра; записи, которых больше нет,
    /// выгляд вместе с моделью (`sub_545B60` -> `sub_401720`), что и делает
    /// [`GameScene::scattered_item_frame`]'s `retain`.
    pub(in crate::level::scene) scattered_looks: BTreeMap<usize, ScatteredLook>,
    /// Разрешённые виды лежащих предметов по ключу скина; `None` — не открылся даже What_is (диагностика один раз на ключ). Кэш на сцене: вид грузится один раз на предмет, как у оригинала.
    pub(in crate::level::scene) scattered_kinds:
        BTreeMap<String, Option<std::sync::Arc<crate::level::gpu::ScatteredItemKind>>>,
}
