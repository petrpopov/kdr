//! Загрузка уровня: статическая геометрия, размещённые меши, интерфейс, портреты, сетка.

use crate::core::game_dir::GameKind;
use crate::data::normalize_logical;
use crate::level::assets::{decode_textures, LevelAssets};
use crate::level::scene::*;
use crate::level::shader::{BlendFactor, SecondUnitOp, SecondUnitRules, StageList, StageUvSet};
use crate::level::ui_overlays::HiddenMovementDraw;
use crate::logic::placement::PopulationPlacement;

/// Проекция геометрии мира M2. Переходные меши пола-basis уровня уже в мировых координатах; безопасное подмножество объектов инстанцирует `shared_meshes`, применяя сериализованное построчное размещение в пространстве карты перед корневым трансформом общего ассета. Версия-фолбэк пути `Self::project_placed_objects`: статические хранилища плюс размещения. Каждый элемент — [`PlacedMeshes`]: рендер, индекс размещения (нужен сборке для меток дроу) и, для анимируемой детали, локальные матрицы кусков (см. `project_placed_objects`).
#[derive(Debug)]
pub(in crate::level::scene) struct PlacedMeshes {
    pub(in crate::level::scene) render: RenderMesh,
    /// Индекс размещения в `document.object_placements`; `None` — запись статических хранилищ.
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

/// Только размещённые объекты, без репозиториев пола-basis. Оригинал грузит геометрию мира (`general/basis`, шаг 7) и объекты (шаг 13) из разных секций, поэтому рендер из `general/basis` обязан дорисовать и их; репозитории пола — то, что `general/basis` вытесняет. Каждый элемент несёт индекс размещения в `document.object_placements` и, для размещения с непустой дорожкой ключей (анимируемая деталь, створка двери), ЛОКАЛЬНЫЕ матрицы кусков до наложения матрицы записи: сборка кадра кладёт поверх выбранную из дорожки матрицу ([`crate::data::level::keyanim::KeyTracks::sample_matrix`]), как оригинал перезаписывает матрицу записи выборкой `phase × duration` ({ДИЗ 0x43290E `call 0x428090`}).
pub(in crate::level::scene) fn project_placed_objects(
    document: &LevelDocument,
) -> Vec<(usize, RenderMesh, Option<Vec<Matrix3>>)> {
    project_placed_objects_with(document, obb_from_points)
}

fn project_placed_objects_with(
    document: &LevelDocument,
    mut local_obb: impl FnMut(&[Point3]) -> Obb3,
) -> Vec<(usize, RenderMesh, Option<Vec<Matrix3>>)> {
    let mut renders = Vec::with_capacity(document.object_placements.len());
    let mut local_bounds = vec![None; document.shared_meshes.len()];
    for (placement_index, placement) in document.object_placements.iter().enumerate() {
        // `LevelDocument` проверяет границы индекса при разборе; защитный гвард оставлен, чтобы вручную собранный публичный документ не мог уронить проекцию сцены.
        let Some(mesh) = document.shared_meshes.get(placement.shared_mesh_index) else {
            continue;
        };
        // Анимируемая деталь: ключи хранит размещение, локальные миры кусков нужны сборке кадра. Критерий оригинала тот же: объект с длительностью <= 0.001 дверью не остаётся (`sub_4364D0`, {ДИЗ}).
        let animated = !placement.anim.is_empty();
        let mut local_worlds = animated.then(Vec::new);
        let mut pieces = mesh.render_pieces();
        let local_bounds = local_bounds[placement.shared_mesh_index].get_or_insert_with(|| {
            pieces
                .iter()
                .map(|piece| local_obb(&piece.positions))
                .collect::<Vec<_>>()
        });
        // Нельзя переносить агрегированный OBB rest pose: обхват изменится при повороте.
        // Как раньше, трансформируем коробку каждой части и объединяем по порядку.
        let mut bounds = Obb3::empty();
        for (piece, local_bound) in pieces.iter_mut().zip(local_bounds) {
            if let Some(worlds) = &mut local_worlds {
                worlds.push(piece.world);
            }
            piece.world = mat_mul(&placement.world, &piece.world);
            bounds = obb_union(&bounds, &obb_transform(local_bound, &piece.world));
        }
        renders.push((placement_index, RenderMesh { pieces, bounds }, local_worlds));
    }
    renders
}

/// Проекция геометрии `general/basis` уровня в нейтральные к рендереру куски — по одному на пару `(материал, этаж)`, с этажом куска. Это поток, из которого рендерит оригинал (шаг загрузки 7, `sub_418890`), и в отличие от репозиториев пола `MASCEV04` он несёт второй (lightmap) набор UV. Позиции уже мировые, трансформ каждого куска — единичный.
/// Грани группируются по материалу таблицы имён И этажу: рендер биндит одну базовую текстуру на дроу, а деление по этажу позволяет [`FloorVisibility`] скрывать верхний этаж, не скрывая материалы нижнего. Материал на обоих этажах — два дроу вместо одного (частота — замер в `level_corpus.rs`). Индексы ремапятся по группам.
/// ОТСТУПЛЕНИЕ (сток ВЗ): индексы кусков — u32. Гвард «уровень ≤ 65535 вершин, значит группа влезает в u16» опровергнут стоковой поставкой ВЗ:ПИ: pd_5floor несёт 74272 вершины basis, u16-гвард отвергал карту целиком. Выбраны u32-индексы буфера (`IndexFormat::Uint32`): оригинал держит пер-дро vertex-base в общей таблице, порт ремапит индексы по группам — наблюдаемо эквивалентно.
/// Второй набор UV куска уже в координатах файла уровня (`.mllev`, меши): пересчёт — тождество.
pub(in crate::level::scene) const SECOND_UV_AS_IS: [f32; 4] = [1.0, 1.0, 0.0, 0.0];

/// Куски `general/basis` по `(материал, этаж)` с пересчётом второго набора UV материала в координаты файла ([`BasisGeometry::lightmap_uv_to_file`]).
pub(in crate::level::scene) fn project_basis_geometry(
    basis: &BasisGeometry,
) -> Result<Vec<(RenderPiece, Floor, [f32; 4])>, GameLoadError> {
    let mut faces_by_key: BTreeMap<(u32, Floor), Vec<&BasisFace>> = BTreeMap::new();
    for face in &basis.faces {
        faces_by_key
            .entry((face.material, Floor::Numbered(face.flags)))
            .or_default()
            .push(face);
    }

    // Одна временная строка на все группы, сброс через `touched`: стоимость пропорциональна группе, а не всей вершинной таблице уровня. Сентинел и локальные индексы u32: группа может нести больше 65536 вершин (pd_5floor: 74272 в сумме).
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
        pieces.push((piece, floor, basis.lightmap_uv_to_file(material)));
    }
    Ok(pieces)
}

/// Мировой AABB уровня как осевой [`Obb3`] для кадрирования камеры. Геометрия `general/basis` не требует трансформа по куску, поэтому собственные границы секции (AABB-расширение `sub_418890` по вершинам граней) уже мировые.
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

/// Единичная построчная матрица движка — трансформ каждого куска basis: позиции `general/basis` уже мировые.
pub(in crate::level::scene) const BASIS_WORLD: Matrix3 = Matrix3([
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
]);

/// `Scripts/Logic/str_res.txt`, текст, через который разрешается каждый ключ сообщения. Нечитаемый файл не фатален, как отсутствующий шрифт: таблица решает лишь, что сообщения ГОВОРЯТ, а `sub_5230E0` сам отвечает пустотой на всё, чего не найдёт.
pub(in crate::level::scene) fn load_string_table(
    assets: &Assets,
) -> crate::data::str_res::StringTable {
    match crate::data::tables::load_logic_table(assets, "str_res") {
        Ok(table) => crate::data::str_res::StringTable::from_table(&table),
        Err(error) => {
            eprintln!("kdrport: no str_res.txt, every message will be blank: {error}");
            crate::data::str_res::StringTable::default()
        }
    }
}

/// Читает `Scripts/interface/Flags.txt` — таблицу точек карт вкладки navigation, ≙ `off_6F2678` («scripts/interface/Flags.txt») в `sub_46E790`; байндер колонок у оригинала не разобран, порт берёт колонки по имени (`level color xy hint image description` {ДАН}), лишние/недостающие строки молча пропуская.
pub(in crate::level::scene) fn load_navigation_flag_rows(
    assets: &Assets,
) -> Vec<NavigationFlagRow> {
    // Модуль [`crate::logic::flags`] парсит тот же файл той же грамматикой; колонки берутся по имени (`level color xy hint image description` {ДАН}), байндер оригинала не разобран.
    match crate::logic::flags::Flags::load(assets) {
        Ok(flags) => flags
            .all()
            .iter()
            .map(|flag| NavigationFlagRow {
                level: flag.level.clone(),
                color: flag.color.clone(),
                x: flag.x,
                y: flag.y,
                // Колонки описания и картинки места читает `sub_470910` при создании Flag-виджетов (колонка 5 → `Flag+17`, колонка 4 → `+23`).
                description: flag.description.trim().to_owned(),
                image: flag.image.trim().to_owned(),
            })
            .collect(),
        Err(crate::data::tables::LogicError::Read { path, .. }) => {
            eprintln!(
                "kdrport interface: no {} ({}), navigation maps will have no flag points",
                NAVIGATION_FLAG_TABLE,
                path.display()
            );
            Vec::new()
        }
        Err(error) => {
            eprintln!(
                "kdrport interface: {} не парсится ({error}), точки карт пропущены",
                NAVIGATION_FLAG_TABLE
            );
            Vec::new()
        }
    }
}

/// ≙ `WidgetFactory::Load("GameScreen")` (`sub_48B4D0`) плюс загрузки картинок и шрифтов восьми конструкторов виджетов: HUD, его графика и каждая названная гарнитура. Отсутствие таблицы, картинки или шрифта НЕ отказ загрузки: оригинал без них остался бы вовсе без интерфейса, а порт восемь вех не рисовал ничего поверх кадра, и остальное работает; отказ открыть уровень из-за пропавшего `.tga` превратил бы косметический пробел в неиграбельность. Причины идут в лог, сцена работает «голой». [`MESSAGE_FACE`] грузится, называет ли его HUD или нет: панель сообщений — собственный оверлей порта без виджета, который спросил бы шрифт.
pub(in crate::level::scene) fn load_interface(
    assets: &Assets,
    strings: &crate::data::str_res::StringTable,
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
    use crate::model::font_mgr::FontMgr;

    let mut resources = ui::UiResources::new();
    let mut fonts = FontMgr::new();
    load_interface_face(assets, MESSAGE_FACE, &mut fonts, &mut resources);
    let sheet = |stem: &str| load_interface_sheet(assets, strings, stem);

    // ≙ `sub_461C70`: HUD — ЧЕТЫРЕ листа, не один: `GameScreen.txt` плюс три вложенных `Dialog` его конструктора (`MessageWindow`, шесть `PersonIconMgr::Monitor` и монитор техники, который порту нечем заполнять без посаженного тела). Лист `VehicleMonitor.txt` читается тем же `sheet(...)`; его отсутствие не отказ HUD (панели просто не строятся), как отсутствие любой вложенной панели.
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
                "kdrport interface: no HUD (GameScreen={} PersonMonitor={} MessageWindow={})",
                screen.is_some(),
                monitor.is_some(),
                message.is_some(),
            );
            None
        }
    };

    // Пять других внутриигровых экранов — как рамки.
    let mut in_game_screens: BTreeMap<String, Screen> = BTreeMap::new();
    for stem in IN_GAME_SCREENS {
        if let Some(mut screen) = sheet(stem) {
            // ≙ хвост конструктора `sub_46F210` (`{ДИЗ 0046F210_sub:148-152}`, SetVisible(0) слотом 17): виджеты РЕДАКТОРА дневника (`theme_edit`, `content_edit`, `ok`, `cancel`) рождаются СКРЫТЫМИ, режим редактора (`sub_470CF0`) показывает их. Порт грузил их как обычные: `content_edit` (113,134,599,422 — тот же регион, что `content`) стоял позже по таблице, `Screen::hit_test` с хвоста отдавал ЕГО, и все клики по тексту квеста уходили в необрабатываемое имя; `theme_edit` так же накрывал `theme_name`.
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

    // ≙ вызов `sub_473E10` из `sub_461C70`: фабрика экранов уровня строит занавес скрытого движения рядом с остальными внутриигровыми экранами. Он НЕ из `IN_GAME_SCREENS`: это не рамка, которую открывает игрок, а собранный (`HiddenMovementScreen::new` вынимает полосу из списка детей) и ведомый машиной форм экран, не одним `Screens::show`.
    let forms = crate::logic::hidden_movement_screen::FormMgr::new(
        sheet(HIDDEN_MOVEMENT_SCREEN)
            .map(crate::logic::hidden_movement_screen::HiddenMovementScreen::new),
    );

    // ≙ `MenuMgr::ic_MouseCursor::ctor` (`0x478430`): двенадцать строк курсора читаются там же, где остальные листы интерфейса (раньше файл не читал никто, и в игре был виден системный курсор).
    let cursor_table = load_cursor_table(assets);

    preload_interface_pictures(
        assets,
        hud.as_ref(),
        &in_game_screens,
        &forms,
        &cursor_table,
        &mut fonts,
        &mut resources,
    );
    (hud, in_game_screens, resources, fonts, forms, cursor_table)
}

/// Гарнитура интерфейса: строится из `fonts/<name>.mlf` и попадает и в `FontMgr`, и в ресурсы кадра.
fn load_interface_face(
    assets: &Assets,
    name: &str,
    fonts: &mut crate::model::font_mgr::FontMgr,
    resources: &mut crate::level::ui::UiResources,
) {
    if fonts.is_resolved(name) {
        return;
    }
    // `FontMgr::Get` сам строит `fonts/<name>.mlf` (`sub_4B9130`); разрешение через индекс оверлея позволяет моду поставлять собственную гарнитуру.
    let font = crate::model::font_mgr::load_face_logged(assets, name);
    if let Some(font) = font.clone() {
        let hd = crate::data::hd::hd_art_enabled() && assets.has_hd_layer();
        resources.insert_font_hd(name, font, hd);
    }
    fonts.insert(name, font);
}

/// Лист интерфейса `Scripts/interface/<stem>.txt` с разрешёнными подсказками; промах — `None` и строка в лог.
fn load_interface_sheet(
    assets: &Assets,
    strings: &crate::data::str_res::StringTable,
    stem: &str,
) -> Option<crate::logic::interface::Screen> {
    use crate::logic::interface::Screen;
    let path = assets.screen_file(stem);
    match std::fs::read(&path) {
        Ok(bytes) => match Screen::parse(&format!("{stem}.txt"), &bytes) {
            Ok(mut screen) => {
                // `sub_48C2B0`: каждая ячейка `tip` — КЛЮЧ строкового ресурса, разрешается при загрузке.
                screen.resolve_tips(strings);
                Some(screen)
            }
            Err(error) => {
                eprintln!("kdrport interface: {stem} unreadable: {error}");
                None
            }
        },
        Err(error) => {
            eprintln!("kdrport interface: no {} ({error})", path.display());
            None
        }
    }
}

/// `Cursors.txt`: двенадцать строк курсора; нечитаемый файл — пустая таблица и строка в лог.
fn load_cursor_table(assets: &Assets) -> crate::logic::cursors::CursorTable {
    match assets.asset_bytes(crate::logic::cursors::LOGICAL_PATH) {
        Ok(bytes) => match crate::logic::cursors::CursorTable::parse_with(
            &bytes,
            // Правило движка для общего шрифта подсказки (`cursors::FontRow`): 1.8 — первая строка.
            if assets.game() == crate::core::game_dir::GameKind::PreRemaster18 {
                crate::logic::cursors::FontRow::First
            } else {
                crate::logic::cursors::FontRow::Last
            },
        ) {
            Ok(table) => table,
            Err(error) => {
                eprintln!("kdrport interface: Cursors.txt unreadable: {error}");
                crate::logic::cursors::CursorTable::default()
            }
        },
        Err(error) => {
            eprintln!("kdrport interface: no Cursors.txt: {error}");
            crate::logic::cursors::CursorTable::default()
        }
    }
}

/// Картинки и гарнитуры, которые называют HUD и экраны: перепись и загрузка в ресурсы кадра.
fn preload_interface_pictures(
    assets: &Assets,
    hud: Option<&crate::level::hud::Hud>,
    in_game_screens: &BTreeMap<String, crate::logic::interface::Screen>,
    forms: &crate::logic::hidden_movement_screen::FormMgr,
    cursor_table: &crate::logic::cursors::CursorTable,
    fonts: &mut crate::model::font_mgr::FontMgr,
    resources: &mut crate::level::ui::UiResources,
) {
    use crate::level::ui;
    // HUD нужен с первого кадра: его картинки грузятся сразу. Листы внутриигровых экранов и занавес открываются по требованию: их тяжёлые HD-картинки (фоны на весь экран, по 20-40 МиБ) ждут, пока кадр о них спросит (`GameScene::interface_overlay`), иначе вход на уровень держал бы в памяти все двенадцать фонов скрытого хода.
    let mut census = ui::ScreenAssets::default();
    if let Some(hud) = hud.as_ref() {
        census = hud.assets();
    }
    let mut on_demand = ui::ScreenAssets::default();
    for screen in in_game_screens.values() {
        let more = ui::screen_assets(screen);
        on_demand.pictures.extend(more.pictures);
        on_demand.fonts.extend(more.fonts);
    }
    if let Some(curtain) = forms.screen() {
        let more = curtain.assets();
        on_demand.pictures.extend(more.pictures);
        on_demand.fonts.extend(more.fonts);
    }
    let hd = crate::data::hd::hd_art_enabled();
    for picture in on_demand.pictures {
        if census.pictures.contains(&picture) {
            continue;
        }
        if hd && crate::data::hd::is_heavy(assets, &picture) {
            resources.defer_picture(&picture);
        } else {
            census.pictures.insert(picture);
        }
    }
    census.fonts.extend(on_demand.fonts);
    for face in &census.fonts {
        load_interface_face(assets, face, fonts, resources);
    }
    let missing = load_pictures_parallel(assets, census.pictures.iter(), resources);
    eprintln!(
        "kdrport interface: hud={} screens={} curtain={} pictures={}/{} deferred={} fonts={} cursors={}",
        hud.is_some(),
        in_game_screens.len(),
        forms.screen().is_some(),
        resources.picture_count(),
        census.pictures.len(),
        resources.deferred_count(),
        resources.font_count(),
        cursor_table.pictures().len(),
    );
    if missing > 0 {
        eprintln!("kdrport interface: {missing} interface picture(s) did not load");
    }
}

/// Картинка интерфейса с наложенным ключом прозрачности — из кеша запуска либо декодированная и запомненная (ключ накладывается один раз). `None` — не загрузилась (отсутствие отмечает сам `texture_rgba`). `hd` — опция HD-картинок, прочитанная вызывающим (рабочие потоки принудительного значения главного не видят); HD и обычная версии лежат в кеше под разными ключами. Зовётся из рабочих потоков.
pub(in crate::level::scene) fn keyed_picture(
    assets: &Assets,
    logical: &str,
    hd: bool,
    cache: bool,
) -> Option<Arc<DecodedTexture>> {
    let key = format!(
        "picture{}\0{}",
        if hd { "-hd" } else { "" },
        crate::data::normalize_logical(logical)
    );
    if let Some(hit) = assets.memo().get_heavy::<DecodedTexture>(&key) {
        return Some(hit);
    }
    let mut image = assets.interface_texture_with(logical, hd).ok()?;
    crate::level::ui::apply_picture_color_key(&mut image);
    // Mip-цепочку HD-картинки считаем тут же, в рабочем потоке, а не при заливке в видеопамять в главном.
    let mips: usize = if image.scale > 1 {
        image
            .generated_mips()
            .iter()
            .map(|mip| mip.rgba.len())
            .sum()
    } else {
        0
    };
    let weight = image.rgba.len() + mips;
    let image = Arc::new(image);
    if cache {
        assets.memo().put_heavy(&key, Arc::clone(&image), weight);
    }
    Some(image)
}

/// Декодирует картинки интерфейса параллельно (rayon), накладывает ключ прозрачности там же и кладёт в ресурсы в порядке `logicals`. Возвращает число не загрузившихся. Каждая картинка декодируется отдельным заданием, потому что до кадра их сотни.
fn load_pictures_parallel<'a>(
    assets: &Assets,
    logicals: impl Iterator<Item = &'a String>,
    resources: &mut crate::level::ui::UiResources,
) -> usize {
    use rayon::prelude::*;
    let logicals: Vec<&String> = logicals.collect();
    let hd = crate::data::hd::hd_art_enabled();
    let decoded: Vec<Option<Arc<DecodedTexture>>> = logicals
        .par_iter()
        .map(|logical| keyed_picture(assets, logical, hd, true))
        .collect();
    let mut missing = 0usize;
    for (logical, image) in logicals.into_iter().zip(decoded) {
        match image {
            Some(image) => resources.insert_shared_picture(logical, image),
            None => missing += 1,
        }
    }
    missing
}

/// Портреты, нужные мониторам персонажей этого уровня. Статическая перепись `ui::screen_assets` их не видит: у `icon` в `PersonMonitor.txt` `static_states = 0`, картинку ставит рантайм (`sub_4682A0`). Оригинал грузит её в момент построения пути; порт — все сразу при загрузке уровня, до первого кадра (их немного).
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
        // Состояний ТРИ, а не два: `_gray` («жив, но не выделен») грузится наравне с остальными — {ДАН} тройка `X.tga`/`X_gray.tga`/`X_dead.tga` шипнута на каждого из 13 героев. С двумя состояниями портрет невыделенного бойца не сереет, а ИСЧЕЗАЕТ: картинки не оказалось бы в ресурсах.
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
        // И большой портрет листа персонажа (`hero_portrait`, `_big.tga`) — тем же предзагрузчиком и по тому же отбору, иначе экран инвентаря показывал бы пустое место.
        let big = crate::level::hud::hero_portrait_path(&placement.sys_name);
        if !big.is_empty() {
            paths.insert(big);
        }
    }
    let missing = load_pictures_parallel(assets, paths.iter(), resources);
    if missing > 0 {
        eprintln!("kdrport interface: {missing} portrait(s) did not load");
    }
}

/// Набор материалов, по которому разрешаются куски `general/basis` и размещённые объекты карты. {ДИЗ sub_41EF70/sub_497750} У оригинала реестр материалов один (`GraphPipe`): шаг «шейдеры» грузит в него `shaders.sys/effects.shader`, затем `shaders.sys/units.shader`, затем шейдер карты. {ДИЗ sub_4F92F0/sub_497330/sub_4F9440} Повтор имени отбрасывается: начало определения спрашивает реестр «уже есть?», при «да» снимает флаг, и конец определения его не добавляет — побеждает ПЕРВОЕ загруженное. Склейка в этом порядке и поиск [`ShaderFile::definition`] (первое совпадение) дают то же. {ДАН} На второй миссии ВЗ (`hover`) припаркованные полицейские машины и автобусы — объекты карты с материалами `new_police_car_shad`/`new_police_bus_shad` из `units.shader`: без общего набора они рисовались шахматкой.
pub(in crate::level::scene) fn load_material_registry(
    assets: &Assets,
    level_name: &str,
    diagnostics: &mut BTreeSet<String>,
) -> Result<ShaderFile, GameLoadError> {
    let mut registry = ShaderFile::default();
    for path in [EFFECT_SHADER_PATH, UNITS_SHADER_PATH] {
        match shared_shader(assets, path) {
            Ok(file) => {
                registry
                    .definitions
                    .extend(file.definitions.iter().cloned());
                registry
                    .diagnostics
                    .extend(file.diagnostics.iter().cloned());
            }
            Err(error) => {
                diagnostics.insert(format!("shared shader {path:?} not loaded: {error}"));
            }
        }
    }
    let level = load_level_shader_or_fallback(assets, level_name, diagnostics)?;
    registry.definitions.extend(level.definitions);
    registry.diagnostics.extend(level.diagnostics);
    Ok(registry)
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

/// Делит кусок между быстрым однопроходным путём (свёрнутая пара base+lightmap) и общим многопроходным: материал, чей `StageList` — ровно свёрнутая пара base+lightmap либо даёт не больше одного прохода, остаётся на нетронутом legacy-пути — [`ShaderDef::base_material`]/[`ShaderDef::material_state`] уже дают верный результат (включая 19 расходящихся материалов «placeholder отражения, затем настоящая текстура», чей выбранный одиночный проход никогда не placeholder: `ShaderStage::base_material` исключает проход с `tcGen reflection`). Всё остальное, ВКЛЮЧАЯ любой материал с `tcGen reflection` где угодно (`folds_to_lightmap_pair` его больше не отбрасывает первым), идёт через [`PreparedLevel::from_multistage_pieces`], рисующий каждый проход по-настоящему.
pub(in crate::level::scene) enum PiecePlan {
    /// `texture` — логический путь базовой текстуры; `None` — у материала нет пригодного прохода (шахматка, диагностика уже записана).
    Legacy {
        texture: Option<String>,
        uv_scale: [f32; 2],
    },
    /// Текстуры стадий названы путями (`texture: ()`): декодирует их позже [`assemble_static_level_with`] один раз на уникальный путь.
    Multistage {
        stage_inputs: Vec<StageInput<String, ()>>,
    },
}

/// Ключ шахматки — подмена текстуры, которую не удалось декодировать.
const CHECKERBOARD_KEY: &str = "__kdr_checkerboard__";

/// Метка куска геометрии размещения объектов уровня: чьё это размещение в `document.object_placements` и, только у АНИМИРУЕМОЙ детали (створки двери), какая локальная матрица куска была ДО наложения матрицы записи. Сборка (`assemble_static_level`) по меткам возвращает индексы дроу: анимируемые — в [`StaticAssembly::anim_draws`] (сцена кладёт на них выборку дорожки), ВСЕ размещённые — в [`StaticAssembly::object_draws`] (разрушение опустошает их геометрию).
#[derive(Clone, Copy, Debug)]
pub(in crate::level::scene) struct PartTag {
    pub(in crate::level::scene) placement: usize,
    pub(in crate::level::scene) local: Option<Matrix3>,
}

/// Анимируемая деталь уровня — редакторское имя, дорожки ключей размещения и куски геометрии (`(индекс дроу, локальная матрица куска)`). `draws` пуст у детали, чья геометрия не дала дроу (текстура не разрешилась): фаза и выборка продолжают работать, двигать нечего.
#[derive(Debug)]
pub(in crate::level::scene) struct AnimatedPart {
    /// `Name` размещения в нижнем регистре — ключ реестра дверей.
    pub(in crate::level::scene) name: String,
    /// Номер размещения в `document.object_placements` — он же номер записи [`crate::logic::objects::LevelObjects`]: флаги `ghost`/`transparent` объекта, чью деталь трассирует объектный проход ([`crate::level::scene::FireTrace`]).
    pub(in crate::level::scene) placement: usize,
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
    I: IntoIterator<Item = (RenderPiece, Floor, Option<PartTag>, [f32; 4])>,
{
    assemble_static_level_with(
        assets,
        render_pieces,
        bounds,
        shader,
        lightmap,
        reflection_enabled(),
    )
}

/// [`assemble_static_level`] с явным `system.video.reflection` (шов тестов: реестр процесса общий для параллельных тестов).
pub(in crate::level::scene) fn assemble_static_level_with<I>(
    assets: &Assets,
    render_pieces: I,
    bounds: Obb3,
    shader: &ShaderFile,
    lightmap: Option<DecodedTexture>,
    reflection: bool,
) -> Result<StaticAssembly, GameLoadError>
where
    I: IntoIterator<Item = (RenderPiece, Floor, Option<PartTag>, [f32; 4])>,
{
    // Фаза 1: план каждого куска без декодирования — только пути текстур.
    let mut legacy_planned = Vec::new();
    let mut multistage_planned = Vec::new();
    // Метки идут ПАРАЛЛЕЛЬНО кускам каждого плана: позиция в векторе станет индексом дроу этого плана (legacy-пакеты нумеруются первыми, multipass следом).
    let mut legacy_tags: Vec<Option<PartTag>> = Vec::new();
    let mut multistage_tags: Vec<Option<PartTag>> = Vec::new();
    let mut tally = AssemblyTally::default();
    for (piece, floor, part, second_uv_to_file) in render_pieces {
        tally.triangle_count = tally.triangle_count.saturating_add(piece.indices.len() / 3);
        let (plan, material_state) = plan_piece(
            assets,
            shader,
            &piece,
            PieceContext {
                has_lightmap: lightmap.is_some(),
                reflection,
                second_uv_to_file,
            },
            &mut tally,
        );
        match plan {
            PiecePlan::Legacy { texture, uv_scale } => {
                legacy_planned.push((piece, texture, uv_scale, material_state, floor));
                legacy_tags.push(part);
            }
            PiecePlan::Multistage { stage_inputs } => {
                multistage_planned.push((piece, material_state, stage_inputs, floor));
                multistage_tags.push(part);
            }
        }
    }
    // Фаза 2: каждая уникальная текстура декодируется один раз, параллельно; куски делят её через `Arc`.
    let wanted = legacy_planned
        .iter()
        .filter_map(|(_, texture, ..)| texture.as_deref())
        .chain(
            multistage_planned
                .iter()
                .flat_map(|(_, _, inputs, _)| inputs.iter())
                .filter_map(|input| match &input.texture {
                    StageTextureInput::Map { key, .. } => Some(key.as_str()),
                    StageTextureInput::Lightmap => None,
                }),
        );
    let decoded = decode_textures(assets, wanted);
    // Пул уровня уйдёт на видеокарту фоновым потоком, пока грузится остальное ([`crate::level::gpu::EarlyUploader`]).
    crate::level::gpu::offer_early_upload(
        decoded.iter().filter_map(|(key, texture)| {
            texture.as_ref().ok().map(|texture| (key.as_str(), texture))
        }),
        false,
    );
    let checkerboard = Arc::new(DecodedTexture::checkerboard());
    // Фаза 3: в прежнем порядке кусков — счётчики и диагностика, как при декодировании по месту.
    let resolve = |name: &str, tally: &mut AssemblyTally| -> (String, Arc<DecodedTexture>) {
        match decoded.get(&normalize_logical(name)) {
            Some(Ok(texture)) => (name.to_owned(), Arc::clone(texture)),
            other => {
                tally.fallback_count = tally.fallback_count.saturating_add(1);
                if let Some(Err(error)) = other {
                    tally.diagnostics.insert(format!("texture error: {error}"));
                }
                (CHECKERBOARD_KEY.to_owned(), Arc::clone(&checkerboard))
            }
        }
    };
    let legacy_pieces: Vec<_> = legacy_planned
        .into_iter()
        .map(|(piece, texture, uv_scale, material_state, floor)| {
            let (key, texture) = match texture {
                Some(name) => resolve(&name, &mut tally),
                None => (CHECKERBOARD_KEY.to_owned(), Arc::clone(&checkerboard)),
            };
            (piece, key, texture, uv_scale, material_state, floor)
        })
        .collect();
    let multistage_pieces: Vec<_> = multistage_planned
        .into_iter()
        .map(|(piece, material_state, inputs, floor)| {
            let inputs = inputs
                .into_iter()
                .map(|input| {
                    let texture = match input.texture {
                        StageTextureInput::Map { key, .. } => {
                            let (key, texture) = resolve(&key, &mut tally);
                            StageTextureInput::Map { key, texture }
                        }
                        StageTextureInput::Lightmap => StageTextureInput::Lightmap,
                    };
                    StageInput {
                        texture,
                        blend: input.blend,
                        uv_scale: input.uv_scale,
                        alpha_test: input.alpha_test,
                        depth_write: input.depth_write,
                        depth_equal: input.depth_equal,
                        clamp: input.clamp,
                        reflection: input.reflection,
                        no_mipmap: input.no_mipmap,
                        rgb_gen: input.rgb_gen,
                        alpha_gen: input.alpha_gen,
                        tcmod: input.tcmod,
                        zbias: input.zbias,
                        uv_set: input.uv_set,
                        fold: input.fold,
                    }
                })
                .collect::<Vec<_>>();
            (piece, material_state, inputs, floor)
        })
        .collect();
    let mut prepared =
        PreparedLevel::from_pieces(legacy_pieces, bounds).map_err(GameLoadError::Prepare)?;
    if !multistage_pieces.is_empty() {
        // YOLO «современное стекло»: галка читается при сборке уровня (применяется со следующей загруженной карты).
        let modern_glass = crate::core::yolo::flag(crate::core::config::YOLO_MODERN_GLASS_KEY);
        let general =
            PreparedLevel::from_multistage_pieces_with(multistage_pieces, bounds, modern_glass)
                .map_err(GameLoadError::Prepare)?;
        prepared = prepared.merge(general).map_err(GameLoadError::Prepare)?;
        if crate::core::yolo::flag(crate::core::config::YOLO_MODERN_GLASS_KEY) {
            prepared.modernize_opaque_panes();
        }
    }
    if let Some(atlas) = lightmap {
        prepared = prepared
            .with_lightmap(atlas)
            .map_err(GameLoadError::Prepare)?;
    }
    let (anim_draws, object_draws) = index_part_draws(legacy_tags, multistage_tags);
    Ok(StaticAssembly {
        prepared,
        diagnostics: tally.diagnostics,
        material_count: tally.material_count,
        fallback_count: tally.fallback_count,
        triangle_count: tally.triangle_count,
        folded_count: tally.folded_count,
        general_multipass_count: tally.general_multipass_count,
        anim_draws,
        object_draws,
    })
}

/// `system.video.reflection` (умолчание `1`): рисовать ли проходы `tcGen reflection`. Читается из реестра процесса при сборке уровня, как флаг `byte_70E799` оригинала при создании материалов.
fn reflection_enabled() -> bool {
    crate::core::config::registry_flag("system.video.reflection")
}

/// Что [`plan_piece`] знает о куске помимо него самого.
#[derive(Clone, Copy)]
struct PieceContext {
    /// У уровня есть атлас лайтмапов.
    has_lightmap: bool,
    /// `system.video.reflection`.
    reflection: bool,
    /// Пересчёт второго набора UV куска в координаты файла ([`BasisGeometry::lightmap_uv_to_file`]).
    second_uv_to_file: [f32; 4],
}

/// Правила второй стадии устройства: `(base_tcgen_blocks, reads_second_set)` — гасит ли сложение `tcGen` первой стадии и читает ли слой с картой второй набор UV.
///
/// {ДИЗ} 1.64 (`sub_4B4A90` `0x4B4AAC`: `TEXCOORDINDEX = номер стадии`) — ремастер и «Власть Закона»; доремастер (`game.exe` `sub_480040`) — то же, плюс проверка `tcGen` у первой стадии (`sub_4806D0`); пересобранный движок ремастера (`sub_55B1F0` `0x55B24B`: `push 0`) — всегда первый набор, правила сложения те же (`sub_55B060`); его данные узнаются по ключу паков ([`options::game_kind::Detection::second_stage_first_uv`]). Неузнанные данные — как 1.64.
fn second_unit_rules(game: GameKind, first_uv: bool) -> (bool, bool) {
    match game {
        GameKind::PreRemaster18 => (true, true),
        GameKind::KdrRemaster | GameKind::PowerOfLaw | GameKind::Unknown => (false, !first_uv),
    }
}

/// Нужно ли слою на второй стадии рисоваться в ОДНОМ проходе с первой стадией `base`, а не своим.
///
/// {ДИЗ sub_4B36B0} Проход сложенной пары смешивается с кадром и проверяет альфу по состояниям первой стадии, а альфа пары — произведение альф ([`SecondUnitOp`]). {ВЫВ} Отдельный проход слоя с его `blendFunc` даёт тот же кадр, только когда первая стадия пишет цвет как есть: без смешивания и без проверки альфы (док [`crate::level::gpu::SecondLayer`]). Иначе отдельный проход красит всю поверхность, а не то, что пропустила первая стадия: у `met_constr` («Власть Закона», `pd_5floor`) бегущая полоса `run_eff01` (альфа 255) заливала всю решётку шахты красно-белым вместо огоньков по маске.
fn needs_single_pass(base: &RenderStage) -> bool {
    matches!(base.blend, BlendMode::Blend { .. }) || base.alpha_test.is_some()
}

/// План одного куска: legacy-текстура или многопроходный набор стадий, плюс состояние материала,
/// согласованное с реально рисуемым. Счётчики и диагностика копятся в `tally`.
fn plan_piece(
    assets: &Assets,
    shader: &ShaderFile,
    piece: &RenderPiece,
    context: PieceContext,
    tally: &mut AssemblyTally,
) -> (PiecePlan, MaterialState) {
    let PieceContext {
        has_lightmap,
        reflection,
        second_uv_to_file,
    } = context;
    let definition = piece
        .material_name
        .as_deref()
        .and_then(|name| shader.definition(name));
    // Извлекается, даже когда у материала нет пригодного прохода: определение лишь с lightmap-only/reflection-only проходами всё равно несёт настоящие директивы `cull`/`surfaceparam` уровня материала, хотя текстура падает на шахматку ниже. Кусок без разрешимого определения получает консервативный дефолт.
    let material_state = definition.map_or_else(MaterialState::default, ShaderDef::material_state);
    let mut stage_list = definition.map_or_else(StageList::default, ShaderDef::stage_list);
    // {ДИЗ sub_4B2E00} При выключенных лайтмапах (`system.video.lightmaps = 0`) компилятор материала выбрасывает стадии `$lightmap` из блока: номера остальных сдвигаются, и правила сложения ниже видят уже их. Атласа нет — порт считает так же.
    if !has_lightmap {
        stage_list
            .stages
            .retain(|stage| !matches!(stage.texture, StageTexture::Lightmap));
    }
    // Второй набор UV у слоя, сложенного на вторую стадию устройства: считается по ПОЛНОМУ списку (номера стадий — как в блоке материала движка), до того как порт выбросит то, что не рисует.
    let carries_lightmap_uv = !piece.lightmap_uv.is_empty();
    let (base_tcgen_blocks, reads_second_set) =
        second_unit_rules(assets.game(), assets.game_detection().second_stage_first_uv);
    let second_unit = stage_list.second_unit_stages(SecondUnitRules {
        lightmap_bound: carries_lightmap_uv,
        skip_reflection: !reflection,
        base_tcgen_blocks,
    });
    let second_set = StageUvSet::Second {
        scale: [second_uv_to_file[0], second_uv_to_file[1]],
        offset: [second_uv_to_file[2], second_uv_to_file[3]],
    };
    // Первая стадия прохода сложенного слоя `index` — ближайшая предыдущая, которую перебор рисует (`sub_4B4CA0` перешагивает отражение при `system.video.reflection = 0`).
    let pass_base = |index: usize| {
        stage_list.stages[..index]
            .iter()
            .rev()
            .find(|stage| reflection || stage.tcgen != TcGen::Reflection)
    };
    let fold_ops: Vec<Option<SecondUnitOp>> = (0..stage_list.stages.len())
        .map(|index| {
            if !second_unit.get(index).copied().unwrap_or(false) {
                return None;
            }
            let base = pass_base(index)?;
            // Проход двух текстур порта: первая стадия — карта без `tcGen` (так у всех сложенных пар поставок).
            let base_drawable =
                matches!(base.texture, StageTexture::Map(_)) && base.tcgen == TcGen::None;
            if !base_drawable || !needs_single_pass(base) {
                return None;
            }
            SecondUnitOp::for_stage(&stage_list.stages[index])
        })
        .collect();
    let mut stages: Vec<(RenderStage, StageUvSet, Option<SecondUnitOp>)> = stage_list
        .stages
        .into_iter()
        .zip(fold_ops)
        .enumerate()
        .map(|(index, (stage, fold))| {
            let folded = second_unit.get(index).copied().unwrap_or(false);
            let uv_set =
                if folded && reads_second_set && matches!(stage.texture, StageTexture::Map(_)) {
                    second_set
                } else {
                    StageUvSet::Surface
                };
            (stage, uv_set, fold)
        })
        .collect();
    // {ДИЗ sub_4B2E00/sub_4B4CA0} `system.video.reflection = 0` кладёт флаг `byte_70E799`, а перебор проходов материала (`sub_4B4CA0`) пропускает проход с `tcGen reflection`: у порта такой проход не попадает в план куска.
    if !reflection {
        stages.retain(|(stage, _, _)| stage.tcgen != TcGen::Reflection);
    }
    // Модулирует ли запечённый атлас материал, решает наличие `$lightmap` ПРОХОДА, а не `surfaceparam nolightmap` — тот подсказка оффлайн-запекальщику, не состояние рендера (`MaterialState::lightmapped` несёт surfaceparam и пересекается с этим). Различие невидимо для стен и полов `general/basis` (почти все несут проход) и решающе для размещённых объектов, у которых второго набора UV НЕТ: каждый шипнутый `[Vis.Shape]` владеет ровно одним `TexCoord2`, их `lm_uv` занулён, и модуляция брала бы один произвольный тексель атласа, затемняя каждый предмет, вывеску и ящик уровня на константу. Оригинал так не может: его `$lightmap` читает `TEXCOORDINDEX = 1`, которого у этих мешей нет.
    let has_lightmap_stage = stages
        .iter()
        .any(|(stage, _, _)| matches!(stage.texture, StageTexture::Lightmap));
    // Вторая половина того же вопроса, снятая разведкой (аннотация на `0x4B3900`): КАКУЮ геометрию оригинал вообще готов отдать атласу. Три драйвера отрисовки проходов не эквивалентны: `general/basis` идёт в `sub_4B4020`, рисующий каждый проход, включая тип 3 (`$lightmap`); меши идут в `sub_4B3900`/`sub_4B40D0`, оба пропускают проход типа 3 целиком И ставят материалу `+1836` в `-1` — флаг, по которому `sub_4B36B0` отказывает и свёрнутой паре base+lightmap. Размещённый объект не получает атлас ни одним путём, как бы ни был записан его материал. Зеркалить раздел драйверов порту не нужно: `general/basis` — единственный контейнер со вторым набором UV, поэтому пустой `lightmap_uv` — ровно геометрия, которую оригинал рисовал бы через драйвер мешей.
    let folds =
        definition.is_some_and(|definition| definition.stage_list().folds_to_lightmap_pair());
    // Проход с ЛЮБЫМ динамическим состоянием (`rgbGen`/`alphaGen` wave/vertex, динамический `tcMod`, `zbias`) заставляет идти общим многопроходным путём, даже когда он ЕДИНСТВЕННЫЙ проход: `MaterialState` legacy-пути не может нести это состояние (то же рассуждение, что для `tcGen reflection`). Поэтому одинарный анимированный материал вроде `NS_Dragon_signShad` из `china_town.shader` (вращающаяся вывеска, один проход, только `tcMod rotate`) действительно анимируется.
    let any_dynamic = stages.iter().any(|(stage, _, _)| stage.has_dynamic_state());
    // Слой, читающий второй набор UV, legacy-путь не несёт: у него один набор на материал.
    let any_second_set = stages
        .iter()
        .any(|(_, uv_set, _)| !matches!(uv_set, StageUvSet::Surface));
    // Единственный слой с источником `dst_color` legacy-путь рисует непрозрачным (`ModulateOpaqueFallback` — приближение для слоя, перед которым пропущен непрозрачный). {ДИЗ sub_4B2E00} Оригинал решает смешивание по самому слою: выключено только у «нет `blendFunc`» и `ONE ZERO`. {ДАН} Таких материалов четыре (`destr_mask` у `pd_5floor_ua`, `light_grad` у `to_mars01`, `P_Roof` у `prison`, `SPark_G_2Shad` у `stone_park`); на `pd_5floor_ua` они были серыми квадратами с кляксой.
    let lone_modulate = stages.len() == 1
        && matches!(
            stages[0].0.blend,
            BlendMode::Blend {
                source: BlendFactor::DstColor,
                ..
            }
        );
    let plan = if folds || (stages.len() <= 1 && !any_dynamic && !any_second_set && !lone_modulate)
    {
        if folds {
            tally.folded_count = tally.folded_count.saturating_add(1);
        }
        let material = definition.and_then(ShaderDef::base_material);
        let (texture, uv_scale) = match material {
            Some(material) => {
                tally.material_count = tally.material_count.saturating_add(1);
                (Some(material.texture), material.uv_scale)
            }
            None => {
                tally.fallback_count = tally.fallback_count.saturating_add(1);
                let name = piece.material_name.as_deref().unwrap_or("<none>");
                tally
                    .diagnostics
                    .insert(format!("no usable base material {name:?}"));
                (None, [1.0, 1.0])
            }
        };
        PiecePlan::Legacy { texture, uv_scale }
    } else {
        tally.general_multipass_count = tally.general_multipass_count.saturating_add(1);
        tally.material_count = tally.material_count.saturating_add(1);
        let mut stage_inputs = Vec::with_capacity(stages.len());
        for (stage, uv_set, fold) in stages {
            let texture = match stage.texture {
                StageTexture::Map(name) => StageTextureInput::Map {
                    key: name,
                    texture: (),
                },
                // На уровне нет атласа (выключен или карта его не несёт): стадии не с чем сэмплировать, её отбрасывают, а не оставляют висячей ссылкой — то же структурное рассуждение, что у переключателя `lightmapped` legacy-пути.
                StageTexture::Lightmap if !has_lightmap || !carries_lightmap_uv => {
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
                // Проход с `tcGen reflection` рисует view-space UV отражения вместо вершинного (`gpu.rs`, `ShaderKind::Reflection`); с `clamp` вместе в шипнутом корпусе не встречается (`SHADER-CORPUS-CENSUS.md` §4).
                reflection: stage.tcgen == TcGen::Reflection,
                no_mipmap: stage.no_mipmap,
                rgb_gen: stage.rgb_gen,
                alpha_gen: stage.alpha_gen,
                tcmod: stage.tcmod,
                zbias: stage.zbias,
                uv_set,
                fold,
            });
        }
        PiecePlan::Multistage { stage_inputs }
    };
    // Считается один раз для обоих планов, чтобы флаг не расходился с реально рисуемым: свёрнутый конвейер читает его как переключатель lightmap, а multipass-дро несёт лишь как состояние материала, где устаревшее `true` ложно сообщило бы о дро, чей `$lightmap`-проход только что отброшен.
    let material_state = MaterialState {
        lightmapped: material_state.lightmapped && has_lightmap_stage && carries_lightmap_uv,
        ..material_state
    };
    (plan, material_state)
}

/// Индексы дроу по меткам кусков: позиция куска в своём плане даёт индекс, multipass-пакеты идут
/// после legacy. Возвращает `(анимируемые, все размещённые)`.
#[allow(
    clippy::type_complexity,
    reason = "пара индексов живёт только между загрузчиком и его вызывающим"
)]
fn index_part_draws(
    legacy_tags: Vec<Option<PartTag>>,
    multistage_tags: Vec<Option<PartTag>>,
) -> (
    BTreeMap<usize, Vec<(usize, Matrix3)>>,
    BTreeMap<usize, Vec<usize>>,
) {
    // Позиция куска в своём плане = индекс его дроу; multipass-пакеты идут следом за legacy (`merge` дописывает в конец). Меши неба/эффектов тоже дописывают и базовые индексы не трогают.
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
    (anim_draws, object_draws)
}

/// Счётчики и диагностика сборки: растут по куску за раз и уходят в [`StaticAssembly`].
#[derive(Default)]
struct AssemblyTally {
    diagnostics: BTreeSet<String>,
    material_count: usize,
    fallback_count: usize,
    triangle_count: usize,
    folded_count: usize,
    general_multipass_count: usize,
}

/// Читает и разбирает `Models/<level>.grid` один раз в форму, нужную и [`load_population`], и [`GameScene::aim_camera_at_entry`]. Любой отказ идёт строкой `String`, а не пробрасывается: уровень без годной сетки никого не расставляет и не отвечает на `-entry N`, но загружается (контракт [`load_effects`]: каждый пробел диагностируется, ни один не роняет уровень). `String` всегда начинается с `"cannot read grid"` или `"cannot parse grid"`, их дословно ждёт `tests/debug_flags.rs`.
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

#[cfg(test)]
mod placement_tests {
    use super::*;
    use crate::data::level::document::ObjectPlacement;
    use crate::data::level::keyanim::TransKey;
    use vis_mesh::mesh::{Mesh, RawPiece};
    const IDENTITY: Matrix3 = Matrix3([
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]);

    #[test]
    fn repeated_reflected_placement_scans_each_local_piece_once() {
        let triangle = RawPiece {
            name: "triangle".into(),
            node_index: 0,
            material_index: u32::MAX,
            vertices: vec![
                Point3([1.0, 0.0, 0.0]),
                Point3([4.0, 0.0, 0.0]),
                Point3([1.0, 2.0, 0.0]),
            ],
            normals: vec![],
            tex_coords: vec![],
            indices: vec![0, 1, 2],
        };
        let placement = ObjectPlacement {
            path: "static".into(),
            shared_mesh_index: 0,
            world: IDENTITY,
            anim: Default::default(),
            properties: vec![],
        };
        let mut reflected = placement.clone();
        reflected.world.0[0] = -1.0;
        reflected.world.0[12] = 10.0;
        reflected.anim.trans.push(TransKey {
            t: 1.0,
            pos: [0.0; 3],
        });
        let mut invalid = placement.clone();
        invalid.shared_mesh_index = 100;
        let document = LevelDocument {
            shared_meshes: vec![Mesh {
                name: "shared".into(),
                nodes: vec![],
                materials: vec![],
                poly_groups: vec![],
                raw_pieces: vec![triangle],
            }],
            static_meshes: vec![],
            deferred_object_placements: vec![],
            effect_placements: vec![],
            deferred_effect_placements: vec![],
            sound_placements: vec![],
            deferred_sound_placements: vec![],
            object_placements: vec![placement, invalid, reflected],
            basis: None,
            lightmap: None,
            sections: vec![],
            routes: vec![],
            consumed: 0,
        };

        let mut scans = 0;
        let renders = project_placed_objects_with(&document, |positions| {
            scans += 1;
            obb_from_points(positions)
        });
        let [(first_id, first, first_local), (second_id, second, second_local)] =
            renders.as_slice()
        else {
            panic!("expected the two valid placements, got {}", renders.len());
        };
        assert_eq!((*first_id, *second_id), (0, 2));
        assert_eq!(first.bounds.center, [2.5, 1.0, 0.0]);
        assert_eq!(second.bounds.center, [7.5, 1.0, 0.0]);
        assert_eq!(first.bounds.half, second.bounds.half);
        let mut expected = first.pieces[0].clone();
        expected.world = document.object_placements[2].world;
        assert_eq!(second.pieces[0], expected);
        assert!(first_local.is_none());
        assert_eq!(second_local.as_deref(), Some(&[IDENTITY][..]));
        assert_eq!(
            scans, 1,
            "local OBB was recomputed for the same shared mesh"
        );
    }
}
