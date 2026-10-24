//! Методы `ShaderFile` и `ShaderDef`: поиск определений, выбор стадий.

use super::*;

impl ShaderFile {
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn parse(source: &str) -> Result<Self, ShaderError> {
        Self::parse_bytes(source.as_bytes())
    }

    /// Разбирает сырые байты файла шейдеров. Комментарии `//` и `/* ... */` пропускаются до декодирования, так что исходные комментарии CP1251 читаются безопасно. Не-комментарные токены декодируются детерминированно в UTF-8 с потерями (`U+FFFD` для неверных последовательностей); поставочные директивы и пути ассетов — ASCII.
    pub fn parse_bytes(source: &[u8]) -> Result<Self, ShaderError> {
        Parser::new(tokenize(source)?).parse_file()
    }

    /// Возвращает первое подходящее определение в порядке источника. Дубликаты не отбрасываются; осмотреть все — [`Self::definitions_named`].
    pub fn definition(&self, name: &str) -> Option<&ShaderDef> {
        let (built_for, index) = self.index.0.get_or_init(|| {
            let mut index = std::collections::HashMap::with_capacity(self.definitions.len());
            for (position, definition) in self.definitions.iter().enumerate() {
                // `entry().or_insert` — ПЕРВОЕ вхождение, как у перебора.
                index
                    .entry(definition.name.to_ascii_lowercase())
                    .or_insert(position);
            }
            (self.definitions.len(), index)
        });
        if *built_for != self.definitions.len() {
            return self
                .definitions
                .iter()
                .find(|definition| definition.name.eq_ignore_ascii_case(name));
        }
        index
            .get(&name.to_ascii_lowercase())
            .and_then(|&position| self.definitions.get(position))
    }

    /// Возвращает каждое определение с этим именем без учёта регистра ASCII, в порядке источника. Дубликаты определений становятся явными, а не затираются при разборе.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn definitions_named<'a>(
        &'a self,
        name: &'a str,
    ) -> impl Iterator<Item = &'a ShaderDef> + 'a {
        self.definitions
            .iter()
            .filter(move |definition| definition.name.eq_ignore_ascii_case(name))
    }

    /// Строит нормализованный поиск первого определения в порядке источника для каждого имени. Исходный вектор [`Self::definitions`] по-прежнему хранит дубликаты.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn first_definitions_by_normalized_name(&self) -> BTreeMap<String, &ShaderDef> {
        let mut result = BTreeMap::new();
        for definition in &self.definitions {
            result
                .entry(definition.name.to_ascii_lowercase())
                .or_insert(definition);
        }
        result
    }
}

impl ShaderDef {
    /// Выбирает пригодную базовую текстуру, не пытаясь эмулировать каждую унаследованную директиву шейдера. Равные оценки намеренно сохраняют порядок «первый в файле».
    pub fn base_material(&self) -> Option<BaseMaterial> {
        self.selected_base_stage().map(|(_, material)| material)
    }

    /// Каждая рисуемая стадия в порядке источника. Многопроходный рендерер рисует по одному draw на запись над той же геометрией, а не единственную стадию, которую выбирают [`Self::base_material`]/[`Self::material_state`]. Определение вовсе без рисуемой стадии (нет `map`/`clampmap`/`animmap` ни в одном блоке стадии) даёт пустой список; вызывающий откатывается на консервативную обработку «одна стадия/нет стадии» из [`Self::base_material`].
    #[must_use]
    pub fn stage_list(&self) -> StageList {
        StageList {
            stages: self
                .stages
                .iter()
                .filter_map(ShaderStage::render_stage)
                .collect(),
        }
    }

    /// Полное состояние рендера на draw: директивы уровня материала `cull`/`surfaceparam` плюс поля смешивания/альфа-теста/глубины той же стадии, которую выбирает [`Self::base_material`]. Определение вовсе без пригодной базовой стадии (например, только лайтмап или только отражение, см. `ShaderStage::base_material`) всё равно получает определённое консервативное состояние: непрозрачное, без альфа-теста, с записью глубины.
    #[must_use]
    pub fn material_state(&self) -> MaterialState {
        let stage_state = self.selected_base_stage().map(|(stage, _)| stage.state());
        let (blend, alpha_test, depth_write, depth_equal, clamp, stage_unmodeled) = stage_state
            .map_or(
                (
                    BlendMode::Opaque,
                    None,
                    true,
                    false,
                    false,
                    UnmodeledDirectives::default(),
                ),
                |state| {
                    (
                        state.blend,
                        state.alpha_test,
                        state.depth_write,
                        state.depth_equal,
                        state.clamp,
                        UnmodeledDirectives {
                            blend: state.blend_unmodeled,
                            cull: false,
                            alpha_test: state.alpha_test_unmodeled,
                            depth_compare: state.depth_compare_unmodeled,
                        },
                    )
                },
            );
        let (cull, cull_unmodeled) = self.cull();
        // Читается прямо с выбранной стадии, а не тянется через `StageState`: `no_mipmap`/`no_picmip` не взаимодействуют с разрешением смешивания/альфы/глубины, так что отдельному слоту кортежа нечего больше нести.
        let (no_mipmap, no_picmip) =
            self.selected_base_stage()
                .map_or((false, false), |(stage, _)| {
                    (
                        stage.has_bare_directive("nomipmap"),
                        stage.has_bare_directive("nopicmip"),
                    )
                });
        MaterialState {
            blend,
            cull,
            alpha_test,
            depth_write,
            depth_equal,
            lightmapped: !self.has_surfaceparam("nolightmap"),
            trans: self.has_surfaceparam("trans"),
            nonsolid: self.has_surfaceparam("nonsolid"),
            no_mipmap,
            no_picmip,
            clamp,
            unmodeled: UnmodeledDirectives {
                cull: cull_unmodeled,
                ..stage_unmodeled
            },
        }
    }

    /// Стадия, о которой согласны `base_material`/`material_state`, ранжированная по [`ShaderStage::base_score`]. Равные оценки намеренно сохраняют порядок «первый в файле».
    pub(super) fn selected_base_stage(&self) -> Option<(&ShaderStage, BaseMaterial)> {
        let mut best: Option<(u8, &ShaderStage, BaseMaterial)> = None;
        for stage in &self.stages {
            let (Some(material), Some(score)) = (stage.base_material(), stage.base_score()) else {
                continue;
            };
            if best
                .as_ref()
                .is_none_or(|(best_score, _, _)| score > *best_score)
            {
                best = Some((score, stage, material));
            }
        }
        best.map(|(_, stage, material)| (stage, material))
    }

    /// `cull` уровня материала; в поставочном корпусе только аргументы `back`/`none`, `front` смоделирован для полноты (таблица токенов). Нераспознанный аргумент (или директива `cull` вовсе без него) всё равно разрешается в умолчание самого устройства [`CullMode::None`], как отсутствующая директива, но сообщается через возвращаемый `bool`, чтобы корпусная перепись могла их различить.
    pub(super) fn cull(&self) -> (CullMode, bool) {
        self.directives
            .iter()
            .find(|directive| is_word(&directive.name, "cull"))
            .map_or((CullMode::None, false), |directive| {
                match directive.arguments.first() {
                    Some(argument) if is_word(argument, "back") => (CullMode::Back, false),
                    Some(argument) if is_word(argument, "front") => (CullMode::Front, false),
                    Some(argument) if is_word(argument, "none") => (CullMode::None, false),
                    _ => (CullMode::None, true),
                }
            })
    }

    /// Называет ли какая-нибудь директива `surfaceparam` уровня материала `flag` среди своих аргументов. Поставочный корпус пишет по одному флагу на директиву (`surfaceparam nolightmap`), но допускается и несколько на строке.
    pub(super) fn has_surfaceparam(&self, flag: &str) -> bool {
        self.directives.iter().any(|directive| {
            is_word(&directive.name, "surfaceparam")
                && directive
                    .arguments
                    .iter()
                    .any(|argument| is_word(argument, flag))
        })
    }
}
