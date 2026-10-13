//! Методы `ShaderStage`: материал, генерации, смешивание, отсечение; разбор директив стадии.

use super::*;

impl ShaderStage {
    pub(super) fn base_material(&self) -> Option<BaseMaterial> {
        if self.has_lightmap() || self.has_reflection_tcgen() {
            return None;
        }
        let texture = self.directives.iter().find_map(|directive| {
            (is_word(&directive.name, "map") || is_word(&directive.name, "clampmap"))
                .then(|| directive.arguments.first())
                .flatten()
                .filter(|texture| !is_word(texture, "$lightmap"))
        })?;

        let uv_scale = self.accumulated_uv_scale();
        // Разбор отвергает директивы масштаба, чьё накопленное значение было бы нечисловым, так что это защитная проверка того же инварианта.
        if !uv_scale.iter().all(|value| value.is_finite()) {
            return None;
        }
        Some(BaseMaterial {
            texture: texture.clone(),
            uv_scale,
            no_mipmap: self.has_bare_directive("nomipmap"),
            no_picmip: self.has_bare_directive("nopicmip"),
        })
    }

    /// Каждая рисуемая стадия несёт текстуру (`map`/`clampmap` или маркер `$lightmap`), состояние `blendfunc`/альфа-теста/глубины, независимое от любой другой стадии, признак адресации `clampmap` (clamp), а не `map` (repeat), и аргумент `tcGen`. Стадия вовсе без `map` и `clampmap` (например, пустой блок `{ }`) рисовать нечего, она пропускается — как и требование [`Self::base_material`].
    pub(super) fn render_stage(&self) -> Option<RenderStage> {
        let (texture_directive, clamp) = self.directives.iter().find_map(|directive| {
            if is_word(&directive.name, "map") {
                Some((directive, false))
            } else if is_word(&directive.name, "clampmap") {
                Some((directive, true))
            } else {
                None
            }
        })?;
        let argument = texture_directive.arguments.first()?;
        let texture = if is_word(argument, "$lightmap") {
            StageTexture::Lightmap
        } else {
            StageTexture::Map(argument.clone())
        };
        let uv_scale = self.accumulated_uv_scale();
        if !uv_scale.iter().all(|value| value.is_finite()) {
            return None;
        }
        // Намеренно НЕ `Self::blend_mode`/`Self::state`: те применяют приближение `ModulateOpaqueFallback` для одной выбранной стадии («ранней непрозрачной стадии не рисовалось, поэтому рисуем эту dst_color-стадию непрозрачной»), а здесь оно неприменимо: многопроходный список стадий рисует каждую раннюю стадию по-настоящему, поэтому стадия `dst_color` здесь — настоящее смешивание с тем, что уже записала стадия 0, а не её замена.
        let blend = self.literal_blend_mode();
        let (alpha_test, _) = self.alpha_test();
        let (depth_equal, _) = self.depthfunc_equal();
        let explicit_depth_write = self
            .directives
            .iter()
            .any(|directive| is_word(&directive.name, "depthwrite"));
        // Собственное разрешение depthwrite этой стадии; рендерер дополнительно принудительно выключает его для каждой стадии после первой, а это требует позиции стадии в списке и потому применяется вызывающим, а не здесь.
        let depth_write = explicit_depth_write || matches!(blend, BlendMode::Opaque);
        Some(RenderStage {
            texture,
            blend,
            uv_scale,
            alpha_test,
            depth_write,
            depth_equal,
            clamp,
            tcgen: if self.has_reflection_tcgen() {
                TcGen::Reflection
            } else {
                TcGen::None
            },
            no_mipmap: self.has_bare_directive("nomipmap"),
            no_picmip: self.has_bare_directive("nopicmip"),
            rgb_gen: self.rgb_gen(),
            alpha_gen: self.alpha_gen(),
            tcmod: self.tcmod_chain(),
            zbias: self.zbias(),
        })
    }

    /// Аргумент `rgbGen`. Нераспознанный аргумент (например, ни разу не встретившиеся `identity`/`entity`/`lightingDiffuse` или битый `wave` без одного из четырёх числовых параметров) откатывается на [`RgbGen::None`], как отсутствующая директива.
    pub(super) fn rgb_gen(&self) -> RgbGen {
        gen_directive(
            &self.directives,
            "rgbgen",
            RgbGen::None,
            RgbGen::Wave,
            RgbGen::Vertex,
        )
    }

    /// Аргумент `alphaGen`. Структурно тождествен [`Self::rgb_gen`]; почему это всё же отдельный тип — док [`AlphaGen`].
    pub(super) fn alpha_gen(&self) -> AlphaGen {
        gen_directive(
            &self.directives,
            "alphagen",
            AlphaGen::None,
            AlphaGen::Wave,
            AlphaGen::Vertex,
        )
    }

    /// Вся цепочка `tcMod` стадии (`scale`/`rotate`/`scroll`) в исходном порядке ({ДИЗ sub_4FA280}: разбор дописывает записи в массив стадии по мере чтения). Битая запись (неверное число аргументов, нечисловое значение) пропускается, а не отвергает всю стадию — по общей установке парсера «сохранить что можно по директиве, которую мы решили не моделировать точно».
    pub(super) fn tcmod_chain(&self) -> Vec<TcModEntry> {
        let mut entries = Vec::new();
        for directive in &self.directives {
            if !is_word(&directive.name, "tcmod") {
                continue;
            }
            if let Some(scale_uv) = scale_values(directive) {
                entries.push(TcModEntry::Scale { scale_uv });
                continue;
            }
            match directive.arguments.as_slice() {
                [kind, speed] if is_word(kind, "rotate") => {
                    if let Ok(degrees_per_second) = speed.parse::<f32>() {
                        if degrees_per_second.is_finite() {
                            entries.push(TcModEntry::Rotate { degrees_per_second });
                        }
                    }
                }
                [kind, u, v] if is_word(kind, "scroll") => {
                    if let (Ok(u), Ok(v)) = (u.parse::<f32>(), v.parse::<f32>()) {
                        if u.is_finite() && v.is_finite() {
                            entries.push(TcModEntry::Scroll { speed_uv: [u, v] });
                        }
                    }
                }
                _ => {}
            }
        }
        entries
    }

    /// Буквальный целый аргумент `zbias`, скопированный как есть. `None`, когда отсутствует или не разбирается.
    pub(super) fn zbias(&self) -> Option<i32> {
        self.directives
            .iter()
            .find(|directive| is_word(&directive.name, "zbias"))
            .and_then(|directive| directive.arguments.first())
            .and_then(|argument| argument.parse::<i32>().ok())
    }

    /// Произведение всех директив `tcMod scale` этой стадии, `[1.0, 1.0]`, если их нет. Общее для [`Self::base_material`] и [`Self::render_stage`]; разбор уже отвергает нечисловое накопленное произведение (`Parser::validate_scale_product`), так что вызывающим достаточно лишь защитно перепроверить.
    pub(super) fn accumulated_uv_scale(&self) -> [f32; 2] {
        let mut uv_scale = [1.0_f32, 1.0_f32];
        for directive in &self.directives {
            let Some([x, y]) = scale_values(directive) else {
                continue;
            };
            uv_scale[0] *= x;
            uv_scale[1] *= y;
        }
        uv_scale
    }

    pub(super) fn base_score(&self) -> Option<u8> {
        if self.has_lightmap() || self.has_reflection_tcgen() {
            return None;
        }
        self.directives.iter().find_map(|directive| {
            (is_word(&directive.name, "map") || is_word(&directive.name, "clampmap"))
                .then(|| directive.arguments.first())
                .flatten()
                .filter(|texture| !is_word(texture, "$lightmap"))
        })?;

        if self.has_blend("one", "zero") {
            Some(3)
        } else if self.has_blend("src_alpha", "inv_src_alpha") {
            Some(2)
        } else {
            Some(1)
        }
    }

    /// Несёт ли эта стадия директиву без аргументов с именем `name` (`nomipmap`/`nopicmip`: обе в поставке — голые ключевые слова без аргументов, по поставочному корпусу `.shader`). Терпит случайный хвостовой аргумент у распознанного слова, а не отвергает ради него всю стадию: в поставочном корпусе такого нет, но парсер сохраняет все написанные аргументы как есть (док самого модуля), так что битый/модифицированный файл с таким аргументом всё равно должен засчитаться.
    pub(super) fn has_bare_directive(&self, name: &str) -> bool {
        self.directives
            .iter()
            .any(|directive| is_word(&directive.name, name))
    }

    pub(super) fn has_lightmap(&self) -> bool {
        self.directives.iter().any(|directive| {
            (is_word(&directive.name, "map") || is_word(&directive.name, "clampmap"))
                && directive
                    .arguments
                    .first()
                    .is_some_and(|texture| is_word(texture, "$lightmap"))
        })
    }

    pub(super) fn has_reflection_tcgen(&self) -> bool {
        self.directives.iter().any(|directive| {
            is_word(&directive.name, "tcgen")
                && directive
                    .arguments
                    .first()
                    .is_some_and(|argument| is_word(argument, "reflection"))
        })
    }

    pub(super) fn has_blend(&self, source: &str, destination: &str) -> bool {
        self.directives.iter().any(|directive| {
            is_word(&directive.name, "blendfunc")
                && directive.arguments.len() >= 2
                && is_word(&directive.arguments[0], source)
                && is_word(&directive.arguments[1], destination)
        })
    }

    /// Всё, что [`ShaderDef::material_state`] читает из собственных директив выбранной базовой стадии, плюс какие из них откатились на умолчание, потому что директива была, но не распознана, а не отсутствовала.
    pub(super) fn state(&self) -> StageState {
        let (blend, blend_unmodeled) = self.blend_mode();
        let (alpha_test, alpha_test_unmodeled) = self.alpha_test();
        let (depth_equal, depth_compare_unmodeled) = self.depthfunc_equal();
        let explicit_depth_write = self
            .directives
            .iter()
            .any(|directive| is_word(&directive.name, "depthwrite"));
        // По умолчанию включено для непрозрачной выбранной стадии (включая откат семейства modulate, поскольку именно он реально рисуется), иначе выключено; явный `depthwrite` всегда включает.
        let depth_write = explicit_depth_write
            || matches!(
                blend,
                BlendMode::Opaque | BlendMode::ModulateOpaqueFallback { .. }
            );
        StageState {
            blend,
            blend_unmodeled,
            alpha_test,
            alpha_test_unmodeled,
            depth_write,
            depth_equal,
            depth_compare_unmodeled,
            clamp: self.is_clampmap(),
        }
    }

    /// Является ли директива текстуры этой стадии `clampmap` (clamp-to-edge), а не `map` (repeat) — то же определение по стадии, что использует [`Self::render_stage`], вынесенное, чтобы [`Self::state`] мог нести его в [`MaterialState::clamp`] для унаследованного одностадийного пути (у того пути раньше не было поля, чтобы это нести).
    pub(super) fn is_clampmap(&self) -> bool {
        self.directives
            .iter()
            .find_map(|directive| {
                if is_word(&directive.name, "map") {
                    Some(false)
                } else if is_word(&directive.name, "clampmap") {
                    Some(true)
                } else {
                    None
                }
            })
            .unwrap_or(false)
    }

    /// `depthfunc equal` -> `true`, плюс была ли директива `depthfunc` с аргументом, отличным от `equal` (например, `always` у поставочного `TipLayer`).
    pub(super) fn depthfunc_equal(&self) -> (bool, bool) {
        self.directives
            .iter()
            .find(|directive| is_word(&directive.name, "depthfunc"))
            .map_or((false, false), |directive| {
                match directive.arguments.first() {
                    Some(argument) if is_word(argument, "equal") => (true, false),
                    _ => (false, true),
                }
            })
    }

    /// Классификация буквальных множителей `blendfunc` одной стадии в [`StageList`]: `one zero` (или отсутствующий/нераспознанный `blendfunc`) непрозрачен, всё остальное — точное двухмножительное [`BlendMode::Blend`]. В отличие от [`Self::blend_mode`]/[`classify_blend`], источник `dst_color` здесь никогда не понижается до [`BlendMode::ModulateOpaqueFallback`] (почему это приближение не применяется по стадиям — док [`Self::render_stage`]).
    pub(super) fn literal_blend_mode(&self) -> BlendMode {
        let Some(directive) = self
            .directives
            .iter()
            .find(|directive| is_word(&directive.name, "blendfunc"))
        else {
            return BlendMode::Opaque;
        };
        let factors = match directive.arguments.as_slice() {
            [shorthand] if is_word(shorthand, "blend") => {
                Some((BlendFactor::SrcAlpha, BlendFactor::InvSrcAlpha))
            }
            [shorthand] if is_word(shorthand, "add") => Some((BlendFactor::One, BlendFactor::One)),
            [source, destination] => {
                match (parse_blend_factor(source), parse_blend_factor(destination)) {
                    (Some(source), Some(destination)) => Some((source, destination)),
                    _ => None,
                }
            }
            _ => None,
        };
        match factors {
            Some((BlendFactor::One, BlendFactor::Zero)) | None => BlendMode::Opaque,
            Some((source, destination)) => BlendMode::Blend {
                source,
                destination,
            },
        }
    }

    /// Точное отображение множителей `blendfunc` плюс две встреченные сокращённые формы, плюс была ли директива `blendfunc`, но не классифицирована. `filter`/`modulate2x` — сокращения уровня грамматики с нулём вхождений в поставочном корпусе; не моделируются, падают в [`BlendMode::Opaque`] как любое другое нераспознанное написание или число аргументов, а не гадают их раскрытие, — но в отличие от действительно отсутствующей директивы или буквального `one zero`, это сообщается как немоделируемое.
    pub(super) fn blend_mode(&self) -> (BlendMode, bool) {
        let Some(directive) = self
            .directives
            .iter()
            .find(|directive| is_word(&directive.name, "blendfunc"))
        else {
            return (BlendMode::Opaque, false);
        };
        match directive.arguments.as_slice() {
            [shorthand] if is_word(shorthand, "blend") => (
                BlendMode::Blend {
                    source: BlendFactor::SrcAlpha,
                    destination: BlendFactor::InvSrcAlpha,
                },
                false,
            ),
            [shorthand] if is_word(shorthand, "add") => (
                BlendMode::Blend {
                    source: BlendFactor::One,
                    destination: BlendFactor::One,
                },
                false,
            ),
            [source, destination] => {
                match (parse_blend_factor(source), parse_blend_factor(destination)) {
                    (Some(source), Some(destination)) => {
                        (classify_blend(source, destination), false)
                    }
                    _ => (BlendMode::Opaque, true),
                }
            }
            _ => (BlendMode::Opaque, true),
        }
    }

    /// `alphaFunc` -> порог отбрасывания, плюс была ли директива `alphaFunc`, но не из двух написаний, встреченных в поставочном корпусе; см. [`MaterialState::alpha_test`].
    pub(super) fn alpha_test(&self) -> (Option<f32>, bool) {
        let Some(directive) = self
            .directives
            .iter()
            .find(|directive| is_word(&directive.name, "alphafunc"))
        else {
            return (None, false);
        };
        match directive.arguments.first() {
            Some(argument) if is_word(argument, "gt0") => (Some(0.0), false),
            Some(argument) if is_word(argument, "ge128") => (Some(127.5 / 255.0), false),
            // `lt128` (уровень грамматики) в поставочном корпусе не используется, а его смысл «оставить, если МЕНЬШЕ» не вписывается в однопороговую модель «отбросить при alpha <= alpha_test», которой пользуется порт; не моделируется, а не угадывается, но помечается.
            _ => (None, true),
        }
    }
}

/// Всё, что [`ShaderStage::state`] считывает со стадии, плюс один флаг «не моделируется» на каждое поле, способное молча откатиться на умолчание (см. [`UnmodeledDirectives`]).
pub(super) struct StageState {
    pub(super) blend: BlendMode,
    pub(super) blend_unmodeled: bool,
    pub(super) alpha_test: Option<f32>,
    pub(super) alpha_test_unmodeled: bool,
    pub(super) depth_write: bool,
    pub(super) depth_equal: bool,
    pub(super) depth_compare_unmodeled: bool,
    pub(super) clamp: bool,
}

/// Общий разбор аргумента `rgbGen`/`alphaGen`: обе директивы разрешаются в три одинаковые формы (`none`/`wave <func> <base> <amp> <phase> <freq>`/`vertex`), различаясь лишь тем, какой конкретный enum дают. Пять аргументов `wave` (имя функции и четыре числовых параметра) все должны разобраться и быть конечными, иначе вся директива откатывается на `none`.
pub(super) fn gen_directive<T: Copy>(
    directives: &[Directive],
    name: &str,
    none: T,
    wave: fn(WaveSpec) -> T,
    vertex: T,
) -> T {
    let Some(directive) = directives
        .iter()
        .find(|directive| is_word(&directive.name, name))
    else {
        return none;
    };
    match directive.arguments.as_slice() {
        [kind] if is_word(kind, "vertex") => vertex,
        [kind, func, base, amp, phase, freq] if is_word(kind, "wave") => {
            let parsed = WaveFunc::parse(func).zip(
                base.parse::<f32>()
                    .ok()
                    .zip(amp.parse::<f32>().ok())
                    .zip(phase.parse::<f32>().ok().zip(freq.parse::<f32>().ok())),
            );
            match parsed {
                Some((func, ((base, amp), (phase, freq))))
                    if [base, amp, phase, freq].into_iter().all(f32::is_finite) =>
                {
                    wave(WaveSpec {
                        func,
                        params: WaveParams {
                            base,
                            amp,
                            phase,
                            freq,
                        },
                    })
                }
                _ => none,
            }
        }
        _ => none,
    }
}

/// Ключевое слово `blendFunc` → множитель, который движок ставит устройству.
///
/// {ДИЗ} Имена `INV_SRC_COLOR`/`INV_DST_COLOR` движок путает местами: лексер `ShdLexer` (таблицы
/// DFA `0x6F4FE8`, действия `0x4F67D0`/`0x4F67E0`) даёт слову `INV_SRC_COLOR` токен 68, слову
/// `INV_DST_COLOR` — 69; `sub_4F94F0` переводит 68 → 8, 69 → 7; `sub_4B2E00` (`0x4B3090`/`0x4B309D`)
/// пишет 7 → `D3DBLEND_INVSRCCOLOR` (4), 8 → `D3DBLEND_INVDESTCOLOR` (10); `sub_4B36B0` ставит поле
/// как есть (`SRCBLEND`/`DESTBLEND`). Итог: `INV_SRC_COLOR` = `1 − dst`, `INV_DST_COLOR` = `1 − src`.
/// Так же у 1.8 (`game.exe` `sub_488450`, `sub_47ED40`) и у 2.1 (`sub_5A1E30`, `sub_55B6A0`) —
/// развилки по версии нет. Подробно — `docs/render-tcmod-and-uv-sets.md` §3.
pub(super) fn parse_blend_factor(word: &str) -> Option<BlendFactor> {
    if is_word(word, "one") {
        Some(BlendFactor::One)
    } else if is_word(word, "zero") {
        Some(BlendFactor::Zero)
    } else if is_word(word, "src_color") {
        Some(BlendFactor::SrcColor)
    } else if is_word(word, "inv_src_color") {
        Some(BlendFactor::InvDstColor)
    } else if is_word(word, "src_alpha") {
        Some(BlendFactor::SrcAlpha)
    } else if is_word(word, "inv_src_alpha") {
        Some(BlendFactor::InvSrcAlpha)
    } else if is_word(word, "dst_color") {
        Some(BlendFactor::DstColor)
    } else if is_word(word, "inv_dst_color") {
        Some(BlendFactor::InvSrcColor)
    } else {
        None
    }
}

/// `one zero` (или стадия без `blendfunc`, обрабатываемая вызывающим) непрозрачна; источник `dst_color` без выбранной ранней непрозрачной стадии — исключение отката семейства modulate; всё остальное — точное двухмножительное смешивание.
pub(super) fn classify_blend(source: BlendFactor, destination: BlendFactor) -> BlendMode {
    if matches!(source, BlendFactor::One) && matches!(destination, BlendFactor::Zero) {
        BlendMode::Opaque
    } else if matches!(source, BlendFactor::DstColor) {
        BlendMode::ModulateOpaqueFallback {
            source,
            destination,
        }
    } else {
        BlendMode::Blend {
            source,
            destination,
        }
    }
}

pub(super) fn is_word(value: &str, expected: &str) -> bool {
    value.eq_ignore_ascii_case(expected)
}

pub(super) fn scale_values(directive: &Directive) -> Option<[f32; 2]> {
    if !is_word(&directive.name, "tcmod")
        || directive.arguments.len() != 3
        || !is_word(&directive.arguments[0], "scale")
    {
        return None;
    }
    let x = directive.arguments[1].parse::<f32>().ok()?;
    let y = directive.arguments[2].parse::<f32>().ok()?;
    (x.is_finite() && y.is_finite()).then_some([x, y])
}
