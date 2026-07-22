/// Index of a class in a `Registry` (stable within one registry; = `mutual`'s registration ordinal).
pub type ClassId = usize;

/// A registered engine class — the port of `mutual::class_info`.
#[derive(Debug, Clone)]
pub struct ClassInfo {
    /// The serialized name, e.g. `"[Vis.Node]"` (= `class_info::name()`).
    pub name: String,
    /// Parent class, or `None` for a root class (= `class_info::parent()`).
    pub parent: Option<ClassId>,
    /// Depth in the single-inheritance chain (= `class_info::level()`).
    pub level: u32,
}
