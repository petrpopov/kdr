//! Загрузка уровня: статическая геометрия, размещённые меши, интерфейс, портреты, сетка.

use crate::level::scene::*;

/// Projects M2 world geometry.  A level's transient floor-basis meshes are already in world
/// coordinates; the safe object subset instances `shared_meshes` by applying its serialized
/// row-vector placement in map space before the shared asset's root transform.
/// Фолбэк-версия [`Self::project_placed_objects`]-пути: статические хранилища плюс
/// размещения. Каждый элемент — [`PlacedMeshes`]: рендер, индекс размещения (
/// нужен сборке для меток дроу) и, для анимируемой детали, локальные матрицы кусков —
/// см. KDR-97 у `project_placed_objects`.
#[derive(Debug)]
pub(in crate::level::scene) struct PlacedMeshes {
    pub(in crate::level::scene) render: RenderMesh,
    /// Индекс размещения в `document.object_placements`; `None` — запись статических
    /// хранилищ.
    pub(in crate::level::scene) placement: Option<usize>,
    /// Локальные матрицы кусков у размещения с непустой дорожкой ключей.
    pub(in crate::level::scene) local_worlds: Option<Vec<Matrix3>>,
}

pub(in crate::level::scene) fn project_static_and_placed_meshes(
    document: &LevelDocument,
) -> Vec<PlacedMeshes> {
    let mut renders = Vec::with_capacity(
        document
            .static_meshes
            .len()
            .saturating_add(document.object_placements.len()),
    );
    renders.extend(document.static_meshes.iter().map(|mesh| PlacedMeshes {
        render: mesh.render_mesh(),
        placement: None,
        local_worlds: None,
    }));
    renders.extend(project_placed_objects(document).into_iter().map(
        |(placement, render, local_worlds)| PlacedMeshes {
            render,
            placement: Some(placement),
            local_worlds,
        },
    ));
    renders
}

/// Just the placed object instances, without the floor-basis repositories.
///
/// The original loads world geometry (`general/basis`, step 7) and objects (step 13) from separate
/// sections, so rendering from `general/basis` must still draw these on top; the floor-basis
/// repositories are the part `general/basis` supersedes.
///
/// Каждый элемент несёт индекс размещения в `document.object_placements` и — для
/// размещения с непустой дорожкой ключей (анимируемая деталь, створка двери) — ЛОКАЛЬНЫЕ
/// матрицы кусков, снятые ДО наложения матрицы записи: сборка кадра кладёт поверх них
/// матрицу, выбранную из дорожки ([`super::keyanim::KeyTracks::sample_matrix`]), как
/// оригинал перезаписывает матрицу записи выборкой `phase × duration`
/// ([ДИЗ 0x43290E `call 0x428090`]).
pub(in crate::level::scene) fn project_placed_objects(
    document: &LevelDocument,
) -> Vec<(usize, RenderMesh, Option<Vec<Matrix3>>)> {
    let mut renders = Vec::with_capacity(document.object_placements.len());
    for (placement_index, placement) in document.object_placements.iter().enumerate() {
        // `LevelDocument` bounds-checks the index while parsing.  Keep this defensive guard so a
        // manually assembled public document cannot make scene projection panic.
        let Some(mesh) = document.shared_meshes.get(placement.shared_mesh_index) else {
            continue;
        };
        // Анимируемая деталь: ключи хранит размещение, локальные миры кусков пригодятся
        // сборке кадра. Непустая дорожка — тот же критерий, что у оригинала: объект с
        // длительностью <= 0.001 дверью не остаётся (`sub_4364D0`, [ДИЗ]).
        let animated = !placement.anim.is_empty();
        let mut local_worlds = animated.then(Vec::new);
        let mut render = mesh.render_mesh();
        let mut bounds = Obb3::empty();
        for piece in &mut render.pieces {
            if let Some(worlds) = &mut local_worlds {
                worlds.push(piece.world);
            }
            piece.world = mat_mul(&placement.world, &piece.world);
            bounds = obb_union(
                &bounds,
                &obb_transform(&obb_from_points(&piece.positions), &piece.world),
            );
        }
        render.bounds = bounds;
        renders.push((placement_index, render, local_worlds));
    }
    renders
}

/// Projects the level's `general/basis` geometry into renderer-neutral pieces, one per
/// `(material, floor)` pair, paired with the floor each piece belongs to.
///
/// This is the stream the original renders from (load step 7, `sub_418890`), and unlike the
/// `MASCEV04` floor repositories it carries a second (lightmap) UV set. Positions are already in
/// world space, so every piece's transform is the identity.
///
/// Faces are grouped by name-table material AND floor: the renderer binds one base texture
/// per draw, and splitting by floor is what lets [`FloorVisibility`] hide the upper floor without
/// hiding materials the ground floor also uses. A material used on both floors becomes two draws
/// instead of one -- see the corpus measurement in `level_corpus.rs` for how often that happens.
/// Indices are remapped per group.
///
/// (сток ВЗ): индексы кусков — u32. Старый гвард «уровень целиком ≤ 65535 вершин,
/// значит каждая группа влезает в u16» опровергнут стоковой поставкой ВЗ:ПИ: pd_5floor несёт
/// 74272 вершины basis (probe `docs/audit/probes/2026-09-22-mllev-10-vs-11.py`), и u16-гвард
/// отвергал карту целиком. Выбор сделан в пользу u32-индексов буфера (`IndexFormat::Uint32`)
/// — это НЕ-faithful по разбиению draw (оригинал держит пер-дро vertex-base в общей таблице,
/// порт ремапит индексы по группам), но наблюдаемо эквивалентно; faithful пер-дро vertex-base —
/// отдельная веха.
pub(in crate::level::scene) fn project_basis_geometry(
    basis: &BasisGeometry,
) -> Result<Vec<(RenderPiece, Floor)>, GameLoadError> {
    let mut faces_by_key: BTreeMap<(u32, Floor), Vec<&BasisFace>> = BTreeMap::new();
    for face in &basis.faces {
        faces_by_key
            .entry((face.material, Floor::Numbered(face.flags)))
            .or_default()
            .push(face);
    }

    // One scratch row reused across groups, reset through `touched` so the cost stays proportional
    // to the group rather than to the level's whole vertex table. сентинел и локальные
    // индексы u32 — группа может нести больше 65536 вершин (pd_5floor: 74272 в сумме).
    let mut local_of_global = vec![u32::MAX; basis.vertices.len()];
    let mut touched: Vec<u32> = Vec::new();
    let mut pieces = Vec::with_capacity(faces_by_key.len());

    for ((material, floor), faces) in faces_by_key {
        let mut indices: Vec<u32> = Vec::with_capacity(faces.len() * 3);
        let mut global_of_local: Vec<u32> = Vec::new();
        for face in faces {
            for global in face.indices {
                let slot = global as usize;
                let mut local = local_of_global[slot];
                if local == u32::MAX {
                    local = global_of_local.len() as u32;
                    local_of_global[slot] = local;
                    global_of_local.push(global);
                    touched.push(global);
                }
                indices.push(local);
            }
        }
        for global in touched.drain(..) {
            local_of_global[global as usize] = u32::MAX;
        }

        let mut positions = Vec::with_capacity(global_of_local.len());
        let mut normals = Vec::with_capacity(global_of_local.len());
        let mut tex_coords = Vec::with_capacity(global_of_local.len());
        let mut lightmap_uv = Vec::with_capacity(global_of_local.len());
        for global in &global_of_local {
            let vertex = &basis.vertices[*global as usize];
            positions.push(Point3(vertex.position));
            normals.push(Vector3(vertex.normal));
            tex_coords.push(Point2(vertex.uv));
            lightmap_uv.push(Point2(vertex.lightmap_uv));
        }
        let material_name = basis.names.get(material as usize).cloned();
        let piece = RenderPiece {
            name: material_name
                .clone()
                .unwrap_or_else(|| format!("basis_material_{material}")),
            positions,
            normals,
            tex_coords,
            lightmap_uv,
            indices,
            material_name,
            world: BASIS_WORLD,
        };
        pieces.push((piece, floor));
    }
    Ok(pieces)
}

/// The level's world-space AABB, expressed as the axis-aligned [`Obb3`] the camera framing uses.
/// `general/basis` geometry needs no per-piece transform, so the section's own derived bounds
/// (`sub_418890`'s AABB-expand over face vertices) are already in world space.
pub(in crate::level::scene) fn basis_bounds(basis: &BasisGeometry) -> Obb3 {
    let center = [
        (basis.bounds_min[0] + basis.bounds_max[0]) * 0.5,
        (basis.bounds_min[1] + basis.bounds_max[1]) * 0.5,
        (basis.bounds_min[2] + basis.bounds_max[2]) * 0.5,
    ];
    let half = [
        (basis.bounds_max[0] - basis.bounds_min[0]) * 0.5,
        (basis.bounds_max[1] - basis.bounds_min[1]) * 0.5,
        (basis.bounds_max[2] - basis.bounds_min[2]) * 0.5,
    ];
    Obb3::aabb(center, half)
}

/// The engine's row-major identity, used as every basis piece's transform: `general/basis`
/// positions are already in world space.
pub(in crate::level::scene) const BASIS_WORLD: Matrix3 = Matrix3([
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
]);

/// `Scripts/Logic/str_res.txt`, the text every message key resolves through.
///
/// Unreadable is not fatal, for the same reason a missing font is not: the table only decides what
/// the messages SAY, and `sub_5230E0` itself answers with a blank for anything it cannot find.
pub(in crate::level::scene) fn load_string_table(
    assets: &Assets,
) -> crate::logic::str_res::StringTable {
    match crate::logic::tables::load_logic_table(assets, "str_res") {
        Ok(table) => crate::logic::str_res::StringTable::from_table(&table),
        Err(error) => {
            eprintln!("kdr: no str_res.txt, every message will be blank: {error}");
            crate::logic::str_res::StringTable::default()
        }
    }
}

/// ≙ `WidgetFactory::Load("GameScreen")` (`sub_48B4D0`) plus the picture and font loads the
/// eight widget constructors do: the HUD, its art, and every face it names.
///
/// A missing table, picture or font is NOT a load failure. The original would have no interface at
/// all without them, but this port drew nothing over the frame for eight milestones and every
/// other subsystem still works; refusing to open a level because one `.tga` is gone would turn a
/// cosmetic gap into an unplayable one. Every reason goes to the log and the scene runs bare.
///
/// [`MESSAGE_FACE`] is loaded whether or not the HUD names it, because the message pane is this
/// port's own overlay and has no widget to ask for its font.
/// Прочитать `Scripts/interface/Flags.txt` — таблицу точек карт вкладки
/// navigation. ≙ `off_6F2678` («scripts/interface/Flags.txt») в `sub_46E790`; байндер
/// колонок у оригинала в корпусе не разобран, порт берёт колонки по имени
/// (`level color xy hint image description` [ДАН]), лишние/недостающие строки молча пропуская.
pub(in crate::level::scene) fn load_navigation_flag_rows(
    assets: &Assets,
) -> Vec<NavigationFlagRow> {
    // Проводка модуля: парсит [`crate::logic::flags`] — тот же файл, та же грамматика;
    // байндер колонок у оригинала в корпусе не разобран, порт берёт колонки по имени
    // (`level color xy hint image description` [ДАН]).
    match crate::logic::flags::Flags::load(assets) {
        Ok(flags) => flags
            .all()
            .iter()
            .map(|flag| NavigationFlagRow {
                level: flag.level.clone(),
                color: flag.color.clone(),
                x: flag.x,
                y: flag.y,
                // Колонки описания и картинки места — их читает `sub_470910`
                // при создании Flag-виджетов (колонка 5 → `Flag+17`, колонка 4 → `+23`).
                description: flag.description.trim().to_owned(),
                image: flag.image.trim().to_owned(),
            })
            .collect(),
        Err(crate::logic::tables::LogicError::Read { path, .. }) => {
            eprintln!(
                "kdr interface: no {} ({}), navigation maps will have no flag points",
                NAVIGATION_FLAG_TABLE,
                path.display()
            );
            Vec::new()
        }
        Err(error) => {
            eprintln!(
                "kdr interface: {} не парсится ({error}), точки карт пропущены",
                NAVIGATION_FLAG_TABLE
            );
            Vec::new()
        }
    }
}

pub(in crate::level::scene) fn load_interface(
    assets: &Assets,
    strings: &crate::logic::str_res::StringTable,
) -> (
    Option<crate::level::hud::Hud>,
    BTreeMap<String, crate::logic::interface::Screen>,
    crate::level::ui::UiResources,
    crate::model::font_mgr::FontMgr,
    crate::logic::hidden_movement_screen::FormMgr,
    crate::logic::cursors::CursorTable,
) {
    use crate::level::ui;
    use crate::logic::interface::Screen;
    use crate::model::font::Font;
    use crate::model::font_mgr::FontMgr;

    let mut resources = ui::UiResources::new();
    let mut fonts = FontMgr::new();
    let load_face = |name: &str, fonts: &mut FontMgr, resources: &mut ui::UiResources| {
        if fonts.is_resolved(name) {
            return;
        }
        // `FontMgr::Get` builds `fonts/<name>.mlf` itself (`sub_4B9130`); resolving it through the
        // overlay index is what lets a mod ship its own face.
        let path = assets.asset(&FontMgr::path(name));
        let font = match std::fs::read(&path) {
            Ok(bytes) => match Font::parse(name, &bytes) {
                Ok(font) => Some(font),
                Err(error) => {
                    eprintln!("kdr: interface font unreadable: {error}");
                    None
                }
            },
            Err(error) => {
                eprintln!("kdr: no interface font ({}): {error}", path.display());
                None
            }
        };
        if let Some(font) = font.clone() {
            resources.insert_font(name, font);
        }
        fonts.insert(name, font);
    };
    load_face(MESSAGE_FACE, &mut fonts, &mut resources);

    let sheet = |stem: &str| -> Option<Screen> {
        let path = assets.screen_file(stem);
        match std::fs::read(&path) {
            Ok(bytes) => match Screen::parse(&format!("{stem}.txt"), &bytes) {
                Ok(mut screen) => {
                    // `sub_48C2B0`: every `tip` cell is a string-resource KEY, resolved at load.
                    screen.resolve_tips(strings);
                    Some(screen)
                }
                Err(error) => {
                    eprintln!("kdr interface: {stem} unreadable: {error}");
                    None
                }
            },
            Err(error) => {
                eprintln!("kdr interface: no {} ({error})", path.display());
                None
            }
        }
    };

    // ≙ `sub_461C70`: the HUD is FOUR sheets, not one -- `GameScreen.txt` plus the three nested
    // `Dialog`s its constructor news (`MessageWindow`, six `PersonIconMgr::Monitor`, and the
    // vehicle monitor this port has no seated body to fill).
    // W5c: лист `VehicleMonitor.txt` читается тем же `sheet(...)`; его отсутствие — не
    // отказ HUD (панели просто не строятся), как отсутствие любой другой вложенной панели
    // не отказывало бы экран.
    let vehicle_monitor_sheet = sheet(VEHICLE_MONITOR_SCREEN);
    let hud = match (
        sheet(HUD_SCREEN),
        sheet(MONITOR_SCREEN),
        sheet(MESSAGE_SCREEN),
    ) {
        (Some(screen), Some(monitor), Some(message)) => Some(crate::level::hud::Hud::new(
            screen,
            &monitor,
            message,
            vehicle_monitor_sheet.as_ref(),
        )),
        (screen, monitor, message) => {
            eprintln!(
                "kdr interface: no HUD (GameScreen={} PersonMonitor={} MessageWindow={})",
                screen.is_some(),
                monitor.is_some(),
                message.is_some(),
            );
            None
        }
    };

    // M8 block 4, part B: the five other in-game screens, as frames.
    let mut in_game_screens: BTreeMap<String, Screen> = BTreeMap::new();
    for stem in IN_GAME_SCREENS {
        if let Some(mut screen) = sheet(stem) {
            // ≙ хвост конструктора `sub_46F210` (`[ДИЗ 0046F210_sub:148-152]`,
            // SetVisible(0) слотом 17): виджеты РЕДАКТОРА дневника (`theme_edit`,
            // `content_edit`, `ok`, `cancel`) рождаются СКРЫТЫМИ — режим редактора
            // (`sub_470CF0`) показывает их. Порт грузил их как обычные виджеты, и
            // `content_edit` (113,134,599,422 — тот же регион, что у `content`) стоял позже
            // по таблице: `Screen::hit_test` с хвоста отдавал ЕГО — все клики по тексту
            // квеста уходили в ничем не обрабатываемое имя (проба
            // `docs/audit/probes/2026-09-19-journal-probe.rs`: hit_test центра content ==
            // "content_edit"); `theme_edit` так же накрывал `theme_name`.
            if *stem == "JournalSheet" {
                for name in ["theme_edit", "content_edit", "ok", "cancel"] {
                    if let Some(widget) = screen.widget_mut(name) {
                        widget.visible = false;
                    }
                }
            }
            in_game_screens.insert((*stem).to_owned(), screen);
        }
    }

    // M8 block 9 ≙ `sub_461C70`'s call to `sub_473E10`: the level's screen factory builds the
    // hidden-movement curtain alongside every other in-game screen. It is NOT one of
    // `IN_GAME_SCREENS` because it is not a frame the player opens -- it is assembled
    // (`HiddenMovementScreen::new` pulls the bar out of the child list) and driven by the form
    // machine, not by `Screens::show` alone.
    let forms = crate::logic::hidden_movement_screen::FormMgr::new(
        sheet(HIDDEN_MOVEMENT_SCREEN)
            .map(crate::logic::hidden_movement_screen::HiddenMovementScreen::new),
    );

    // Блок B ≙ `MenuMgr::ic_MouseCursor::ctor` (`0x478430`): двенадцать строк курсора читаются
    // ровно там же, где остальные листы интерфейса. До 2026-08-13 этот файл не читал никто, и в
    // игре был виден системный курсор.
    let cursor_table = match assets.asset_bytes(crate::logic::cursors::LOGICAL_PATH) {
        Ok(bytes) => match crate::logic::cursors::CursorTable::parse(&bytes) {
            Ok(table) => table,
            Err(error) => {
                eprintln!("kdr interface: Cursors.txt unreadable: {error}");
                crate::logic::cursors::CursorTable::default()
            }
        },
        Err(error) => {
            eprintln!("kdr interface: no Cursors.txt: {error}");
            crate::logic::cursors::CursorTable::default()
        }
    };

    let mut census = ui::ScreenAssets::default();
    if let Some(hud) = hud.as_ref() {
        census = hud.assets();
    }
    for screen in in_game_screens.values() {
        let more = ui::screen_assets(screen);
        census.pictures.extend(more.pictures);
        census.fonts.extend(more.fonts);
    }
    if let Some(curtain) = forms.screen() {
        let more = curtain.assets();
        census.pictures.extend(more.pictures);
        census.fonts.extend(more.fonts);
    }
    for face in &census.fonts {
        load_face(face, &mut fonts, &mut resources);
    }
    let mut missing = 0usize;
    for logical in &census.pictures {
        match assets.texture_rgba(logical) {
            Ok(image) => resources.insert_picture(logical, image),
            Err(_) => missing += 1,
        }
    }
    eprintln!(
        "kdr interface: hud={} screens={} curtain={} pictures={}/{} fonts={} cursors={}",
        hud.is_some(),
        in_game_screens.len(),
        forms.screen().is_some(),
        resources.picture_count(),
        census.pictures.len(),
        resources.font_count(),
        cursor_table.pictures().len(),
    );
    if missing > 0 {
        eprintln!("kdr interface: {missing} interface picture(s) did not load");
    }
    (hud, in_game_screens, resources, fonts, forms, cursor_table)
}

/// Portraits the person monitors will need on this level.
///
/// The static census `ui::screen_assets` does not see them: `icon` in `PersonMonitor.txt` has
/// `static_states = 0`; the runtime (`sub_4682A0`) sets the picture.  The original loads it at the
/// moment it builds the path; the port loads all of them up front at level load — the same
/// pictures, just before the first frame, and there are not many.
pub(in crate::level::scene) fn load_portraits<'a>(
    assets: &Assets,
    placements: impl Iterator<Item = &'a PopulationPlacement>,
    resources: &mut crate::level::ui::UiResources,
) {
    use crate::level::hud::portrait_path;
    use crate::level::hud::PortraitState;

    let mut paths = BTreeSet::new();
    for placement in placements {
        if placement.team != crate::logic::squad::PLAYER_TEAM || placement.is_vehicle {
            continue;
        }
        // Состояния ТРИ, а не два. `_gray` («жив, но не выделен») грузится наравне с
        // остальными — [ДАН] тройка `X.tga`/`X_gray.tga`/`X_dead.tga` шипнута на каждого из 13
        // героев. ⛔ До раунда 9 здесь было два состояния, и это вторая половина дефекта «портрет не
        // сереет»: даже с верным выбором состояния картинки не оказалось бы в ресурсах, и портрет
        // невыделенного бойца просто ИСЧЕЗ бы вместо того, чтобы стать серым.
        for state in [
            PortraitState::Normal,
            PortraitState::Gray,
            PortraitState::Dead,
        ] {
            let logical = portrait_path(&placement.sys_name, state);
            if !logical.is_empty() {
                paths.insert(logical);
            }
        }
        // И большой портрет листа персонажа (`hero_portrait`, `_big.tga`) — тем же
        // предзагрузчиком и по тому же отбору, иначе экран инвентаря показывал бы пустое место,
        // как он и показывал до сих пор.
        let big = crate::level::hud::hero_portrait_path(&placement.sys_name);
        if !big.is_empty() {
            paths.insert(big);
        }
    }
    let mut missing = 0usize;
    for logical in &paths {
        match assets.texture_rgba(logical) {
            Ok(image) => resources.insert_picture(logical, image),
            Err(_) => missing += 1,
        }
    }
    if missing > 0 {
        eprintln!("kdr interface: {missing} portrait(s) did not load");
    }
}

pub(in crate::level::scene) fn load_level_shader_or_fallback(
    assets: &Assets,
    level_name: &str,
    diagnostics: &mut BTreeSet<String>,
) -> Result<ShaderFile, GameLoadError> {
    match assets.level_shader_bytes(level_name) {
        Ok(bytes) => ShaderFile::parse_bytes(&bytes).map_err(|source| GameLoadError::Shader {
            level: level_name.to_owned(),
            source,
        }),
        Err(AssetError::Missing { logical }) => {
            diagnostics.insert(format!(
                "missing shader {logical:?}; using empty material set"
            ));
            Ok(ShaderFile::default())
        }
        Err(error) => Err(GameLoadError::Asset(error)),
    }
}

/// Splits a piece between M2.1's folded single-stage fast path and M2.5's general multipass path
/// (design doc §3): a material whose [`StageList`](super::shader::StageList) is exactly the folded
/// base+lightmap pair, or resolves to at most one stage, keeps rendering through the untouched
/// legacy path -- [`ShaderDef::base_material`]/[`ShaderDef::material_state`] already produce the
/// right result for both cases (including the 19 divergent reflection-placeholder-then-real-texture
/// materials the census found, whose selected single stage is never the reflection placeholder
/// itself -- `ShaderStage::base_material` excludes any stage carrying `tcGen reflection`).
/// Everything else, INCLUDING every material that carries a `tcGen reflection` stage anywhere
/// (Chunk 2: `folds_to_lightmap_pair` no longer drops it first, `oracle/KNOWN_DIVERGENCES.md`),
/// goes through [`PreparedLevel::from_multistage_pieces`], which draws every stage for real.
pub(in crate::level::scene) enum PiecePlan {
    Legacy {
        texture_key: String,
        texture: DecodedTexture,
        uv_scale: [f32; 2],
    },
    Multistage {
        stage_inputs: Vec<StageInput<String>>,
    },
}

#[allow(clippy::too_many_arguments)]
/// Метка куска геометрии, принадлежащего размещению объектов уровня: чьё это
/// размещение в `document.object_placements` и — только у АНИМИРУЕМОЙ детали (створки
/// двери) — какая локальная матрица куска была ДО наложения матрицы записи. Сборка
/// (`assemble_static_level`) по меткам возвращает индексы дроу: анимируемые — в
/// [`StaticAssembly::anim_draws`] (сцена кладёт на них выборку дорожки), ВСЕ размещённые —
/// в [`StaticAssembly::object_draws`] (разрушение опустошает их геометрию).
#[derive(Clone, Copy, Debug)]
pub(in crate::level::scene) struct PartTag {
    pub(in crate::level::scene) placement: usize,
    pub(in crate::level::scene) local: Option<Matrix3>,
}

/// Анимируемая деталь уровня — редакторское имя, дорожки ключей размещения и
/// куски геометрии, которыми она рисуется (`(индекс дроу, локальная матрица куска)`).
/// `draws` пуст у детали, чья геометрия не дала дроу (текстура не разрешилась): фаза
/// и выборка продолжают работать, двигать нечего.
#[derive(Debug)]
pub(in crate::level::scene) struct AnimatedPart {
    /// `Name` размещения, приведённый к нижнему регистру — ключ реестра дверей.
    pub(in crate::level::scene) name: String,
    pub(in crate::level::scene) tracks: KeyTracks,
    pub(in crate::level::scene) draws: Vec<(usize, Matrix3)>,
}

pub(in crate::level::scene) fn assemble_static_level<I>(
    assets: &Assets,
    render_pieces: I,
    bounds: Obb3,
    shader: &ShaderFile,
    lightmap: Option<DecodedTexture>,
) -> Result<StaticAssembly, GameLoadError>
where
    I: IntoIterator<Item = (RenderPiece, Floor, Option<PartTag>)>,
{
    let mut legacy_pieces = Vec::new();
    let mut multistage_pieces = Vec::new();
    // Метки идут ПАРАЛЛЕЛЬНО кускам каждого плана — позиция в векторе станет
    // индексом дроу этого плана (legacy-пакеты нумеруются первыми, multipass следом).
    let mut legacy_tags: Vec<Option<PartTag>> = Vec::new();
    let mut multistage_tags: Vec<Option<PartTag>> = Vec::new();
    let mut diagnostics = BTreeSet::new();
    let mut material_count = 0_usize;
    let mut fallback_count = 0_usize;
    let mut triangle_count = 0_usize;
    let mut folded_count = 0_usize;
    let mut general_multipass_count = 0_usize;
    for (piece, floor, part) in render_pieces {
        triangle_count = triangle_count.saturating_add(piece.indices.len() / 3);
        let definition = piece
            .material_name
            .as_deref()
            .and_then(|name| shader.definition(name));
        // Extracted even when the material has no usable stage at all: a definition that only has
        // lightmap-only/reflection-only stages still has real material-level `cull`/`surfaceparam`
        // directives worth keeping, even though its texture falls back to the checkerboard below.
        // A piece with no resolvable definition at all gets the conservative default.
        let material_state =
            definition.map_or_else(MaterialState::default, ShaderDef::material_state);
        let stages = definition.map_or_else(Vec::new, |definition| definition.stage_list().stages);
        // What actually decides whether the baked atlas modulates this material is whether it has
        // a `$lightmap` STAGE -- not `surfaceparam nolightmap`, which is a hint to the offline
        // baker rather than a render state (`MaterialState::lightmapped` carries the surfaceparam
        // and is intersected with this). The distinction is invisible for `general/basis` walls
        // and floors, which nearly all carry the stage, and decisive for placed objects, which
        // carry NO second UV set at all: every shipped `[Vis.Shape]` owns exactly one `TexCoord2`,
        // so their `lm_uv` is zeroed and modulating them samples one arbitrary atlas texel,
        // darkening every prop, sign and crate in the level by a constant. The original cannot do
        // that -- its `$lightmap` stage reads `TEXCOORDINDEX = 1`, which those meshes do not have.
        let has_lightmap_stage = stages
            .iter()
            .any(|stage| matches!(stage.texture, StageTexture::Lightmap));
        // ...and the other half of the same question, settled by recon (annotation on `0x4B3900`):
        // WHICH geometry the original is even willing to hand the atlas to. It has three stage-draw
        // drivers and they are not equivalent. `general/basis` reaches `sub_4B4020`, which draws
        // every stage including type 3 (`$lightmap`). Meshes reach `sub_4B3900`/`sub_4B40D0`, and
        // both skip a type-3 stage outright AND set the material's `+1836` to `-1`, which is the
        // flag `sub_4B36B0` reads to also refuse the folded base+lightmap pair. So a placed object
        // never receives the atlas by either route, however its material happens to be written.
        // The port has no draw-path split to mirror, but it does not need one: `general/basis` is
        // the only container carrying a second UV set, so an empty `lightmap_uv` is exactly the
        // geometry the original would have drawn through a mesh driver.
        let carries_lightmap_uv = !piece.lightmap_uv.is_empty();
        let folds =
            definition.is_some_and(|definition| definition.stage_list().folds_to_lightmap_pair());
        // A stage carrying ANY dynamic state (`rgbGen`/`alphaGen` wave/vertex, dynamic
        // `tcMod`, `zbias`) forces the general multipass path even when it is the material's ONLY
        // stage -- the legacy path's `MaterialState` has nowhere to carry that state at all (the
        // same reasoning M2.5 Chunk 2 already applied to `tcGen reflection`). This is what lets a
        // single-stage animated material like `china_town.shader`'s `NS_Dragon_signShad` (a
        // `tcMod rotate`-only rotating sign, one stage) actually animate; see the M2.6 report.
        let any_dynamic = stages.iter().any(RenderStage::has_dynamic_state);
        let plan = if folds || (stages.len() <= 1 && !any_dynamic) {
            if folds {
                folded_count = folded_count.saturating_add(1);
            }
            let material = definition.and_then(ShaderDef::base_material);
            let (texture_key, texture, uv_scale) = match material {
                Some(material) => {
                    material_count = material_count.saturating_add(1);
                    match assets.texture_rgba(&material.texture) {
                        Ok(texture) => (material.texture, texture, material.uv_scale),
                        Err(error) => {
                            fallback_count = fallback_count.saturating_add(1);
                            diagnostics.insert(format!("texture error: {error}"));
                            (
                                "__kdr_checkerboard__".to_owned(),
                                DecodedTexture::checkerboard(),
                                material.uv_scale,
                            )
                        }
                    }
                }
                None => {
                    fallback_count = fallback_count.saturating_add(1);
                    let name = piece.material_name.as_deref().unwrap_or("<none>");
                    diagnostics.insert(format!("no usable base material {name:?}"));
                    (
                        "__kdr_checkerboard__".to_owned(),
                        DecodedTexture::checkerboard(),
                        [1.0, 1.0],
                    )
                }
            };
            PiecePlan::Legacy {
                texture_key,
                texture,
                uv_scale,
            }
        } else {
            general_multipass_count = general_multipass_count.saturating_add(1);
            material_count = material_count.saturating_add(1);
            let mut stage_inputs = Vec::with_capacity(stages.len());
            for stage in stages {
                let texture = match stage.texture {
                    StageTexture::Map(name) => match assets.texture_rgba(&name) {
                        Ok(texture) => StageTextureInput::Map { key: name, texture },
                        Err(error) => {
                            fallback_count = fallback_count.saturating_add(1);
                            diagnostics.insert(format!("texture error: {error}"));
                            StageTextureInput::Map {
                                key: "__kdr_checkerboard__".to_owned(),
                                texture: DecodedTexture::checkerboard(),
                            }
                        }
                    },
                    // No atlas at this level (disabled, or the map ships none): there is nothing
                    // for this stage to sample, so it is dropped rather than kept as a dangling
                    // reference -- the same structural reasoning M2.1 already applies to the
                    // legacy path's `lightmapped` toggle.
                    StageTexture::Lightmap if lightmap.is_none() || !carries_lightmap_uv => {
                        continue;
                    }
                    StageTexture::Lightmap => StageTextureInput::Lightmap,
                };
                stage_inputs.push(StageInput {
                    texture,
                    blend: stage.blend,
                    uv_scale: stage.uv_scale,
                    alpha_test: stage.alpha_test,
                    depth_write: stage.depth_write,
                    depth_equal: stage.depth_equal,
                    clamp: stage.clamp,
                    // Task 6 (§5): a stage carrying `tcGen reflection` renders a view-space
                    // reflection UV instead of its stored vertex UV (`gpu.rs`'s
                    // `ShaderKind::Reflection`); never `true` together with `clamp` in the shipped
                    // corpus (`SHADER-CORPUS-CENSUS.md` §4).
                    reflection: stage.tcgen == TcGen::Reflection,
                    no_mipmap: stage.no_mipmap,
                    rgb_gen: stage.rgb_gen,
                    alpha_gen: stage.alpha_gen,
                    tcmod: stage.tcmod,
                    zbias: stage.zbias,
                });
            }
            PiecePlan::Multistage { stage_inputs }
        };
        // Resolved once for both plans so the flag never disagrees with what is actually drawn:
        // the folded pipeline reads it as its lightmap toggle, and a multipass draw carries it
        // only as material state, where a stale `true` would misreport a draw whose `$lightmap`
        // stage was just dropped.
        let material_state = MaterialState {
            lightmapped: material_state.lightmapped && has_lightmap_stage && carries_lightmap_uv,
            ..material_state
        };
        match plan {
            PiecePlan::Legacy {
                texture_key,
                texture,
                uv_scale,
            } => {
                legacy_pieces.push((piece, texture_key, texture, uv_scale, material_state, floor));
                legacy_tags.push(part);
            }
            PiecePlan::Multistage { stage_inputs } => {
                multistage_pieces.push((piece, material_state, stage_inputs, floor));
                multistage_tags.push(part);
            }
        }
    }
    let mut prepared =
        PreparedLevel::from_pieces(legacy_pieces, bounds).map_err(GameLoadError::Prepare)?;
    if !multistage_pieces.is_empty() {
        let general = PreparedLevel::from_multistage_pieces(multistage_pieces, bounds)
            .map_err(GameLoadError::Prepare)?;
        prepared = prepared.merge(general).map_err(GameLoadError::Prepare)?;
    }
    if let Some(atlas) = lightmap {
        prepared = prepared
            .with_lightmap(atlas)
            .map_err(GameLoadError::Prepare)?;
    }
    // Позиция куска в своём плане = индекс его дроу; multipass-пакеты идут
    // следом за legacy (`merge` дописывает в конец). Мепги с небом/эффектами тоже
    // дописывают, базовые индексы не трогают.
    let legacy_draw_count = legacy_tags.len();
    let mut anim_draws: BTreeMap<usize, Vec<(usize, Matrix3)>> = BTreeMap::new();
    // Те же метки для ВСЕХ размещений — с локальной матрицей или без неё.
    let mut object_draws: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (position, tag) in legacy_tags.into_iter().enumerate() {
        if let Some(PartTag { placement, local }) = tag {
            if let Some(local) = local {
                anim_draws
                    .entry(placement)
                    .or_default()
                    .push((position, local));
            }
            object_draws.entry(placement).or_default().push(position);
        }
    }
    for (position, tag) in multistage_tags.into_iter().enumerate() {
        if let Some(PartTag { placement, local }) = tag {
            let draw_index = legacy_draw_count + position;
            if let Some(local) = local {
                anim_draws
                    .entry(placement)
                    .or_default()
                    .push((draw_index, local));
            }
            object_draws.entry(placement).or_default().push(draw_index);
        }
    }
    Ok(StaticAssembly {
        prepared,
        diagnostics,
        material_count,
        fallback_count,
        triangle_count,
        folded_count,
        general_multipass_count,
        anim_draws,
        object_draws,
    })
}

/// Reads and parses `Models/<level>.grid`, once, into the shape both [`load_population`] and
/// [`GameScene::aim_camera_at_entry`] need. Every failure is reported through the returned
/// `String` rather than propagated: a level with no usable grid places nobody and cannot answer
/// `-entry N`, but still loads (mirrors [`load_effects`]'s own "every gap is diagnosed, none of
/// them fails the level" contract). The `String` always starts with either `"cannot read grid"`
/// or `"cannot parse grid"`, matched verbatim by `tests/debug_flags.rs`.
pub(in crate::level::scene) fn load_grid(
    assets: &Assets,
    level_name: &str,
) -> (Option<Grid>, Option<String>) {
    let bytes = match assets.grid_bytes(level_name) {
        Ok(bytes) => bytes,
        Err(error) => return (None, Some(format!("cannot read grid: {error}"))),
    };
    match Grid::parse(level_name, &bytes) {
        Ok(grid) => (Some(grid), None),
        Err(error) => (None, Some(format!("cannot parse grid: {error}"))),
    }
}
