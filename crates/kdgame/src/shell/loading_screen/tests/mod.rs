use super::*;
use crate::level::load_progress::LoadStage;
use crate::level::scene::{LevelSource, LoadRequest};
use std::path::PathBuf;

/// Шипнутый `Scripts/loadprogress.txt`, байт в байт.
const RANGES: &[u8] = b"start\t0.0\r\ngeometry\t0.1\r\npass\t0.2\r\nobj\t0.22\r\n\
lightmap\t0.27\r\neffects\t0.37\r\nsounds\t0.385\r\ncache\t0.4\r\nend\t0.5\r\n";

/// Те же девять ключей `ld_*`, что в шипнутом `str_res.txt`, с теми же шаблонами.
const STRINGS: &str = "sys_name\tcontents\tdescription\r\n\
ld_loadlevel\t%s\t\r\n\
ld_loadlevelgeom\t%s: загрузка геометрии\t\r\n\
ld_loadlevelpass\t%s: загрузка проходимости\t\r\n\
ld_loadlevelobj\t%s: загрузка объектов\t\r\n\
ld_loadlevellght\t%s: загрузка освещения\t\r\n\
ld_loadleveleff\t%s: загрузка эффектов\t\r\n\
ld_loadlevelsound\t%s: загрузка звуков\t\r\n\
ld_loadlevelend\t%s: кэширование...\t\r\n\
ld_levelstart\tСтарт уровня\t\r\n";

fn shipped_rect() -> ProgressRect {
    ProgressRect::parse(b"114 391 714 408").expect("rect")
}

/// ⚠️ Таблицы `Scripts/Logic/` — CP1251, и читатель их так и декодирует. Фикстура в исходнике
/// живёт в UTF-8, поэтому кодируется обратно ЗДЕСЬ, а не пишется байтами: иначе тест сверял бы
/// экран с мусором, который в игре не встречается.
fn strings() -> StringTable {
    let bytes: Vec<u8> = STRINGS
        .chars()
        .filter_map(mll_core::text::encode_cp1251)
        .collect();
    StringTable::parse("str_res.txt", &bytes).expect("strings")
}

fn screen() -> LoadingScreen {
    LoadingScreen::from_parts(
        LoadProgressRanges::parse("loadprogress.txt", RANGES).expect("ranges"),
        shipped_rect(),
        strings(),
        "Жилая зона".to_owned(),
    )
}

fn picture(width: u32, height: u32, argb: u32) -> Canvas {
    let mut canvas = Canvas::new(width, height);
    canvas.fill(argb);
    canvas
}

fn dressed() -> LoadingScreen {
    let mut screen = screen();
    screen.set_pictures(
        Some(picture(800, 600, 0xFF20_3040)),
        Some(picture(601, 19, 0xFFC0_1020)),
    );
    screen
}

fn game_dir() -> Option<PathBuf> {
    let base = crate::test_support::paths::game_dir();
    base.exists().then_some(base)
}

/// Экран, догрузивший уровень, висит поверх мира ещё два кадра и снимается на третьем шаге насоса
/// форм: `+0x60` 1 → 2 (кадр загрузки, `0x474E16`), 2 → 3 и `Internal+0x10 = 1` (`0x474DFE`,
/// `0x47A539`), затем снятие раньше детей (`0x47B3C8` → `0x47A8B4`). Два первых такта очереди актов
/// идут под экраном — так `movie()` триггера входа поднимается раньше первого кадра уровня.
#[test]
fn the_loading_screen_outlives_the_load_by_two_frames() {
    let mut hold = LoadingHold::new(picture(800, 600, 0xFF12_3456));
    assert!(
        hold.advance(),
        "такт 1 (остаток кадра загрузки): экран на месте"
    );
    assert!(
        hold.advance(),
        "такт 2 (уведомление «снимите меня»): экран ещё на месте"
    );
    assert!(!hold.advance(), "такт 3: насос снимает экран, мир открыт");
    assert_eq!(
        hold.canvas().px[0],
        0xFF12_3456,
        "держится показанный кадр, не новый"
    );
}

fn hd_picture(logical_w: u32, logical_h: u32, argb: u32) -> Canvas {
    let mut canvas = Canvas::with_scale(logical_w, logical_h, 4);
    canvas.fill(argb);
    canvas
}

/// HD-фон даёт HD-кадр: холст 3200×2400 с множителем 4; фон лёг на весь кадр, заливка полосы (1× или HD) — в логическом прямоугольнике, умноженном на 4, и режется по доле.
#[test]
fn an_hd_background_builds_a_four_times_frame_with_the_bar_in_logical_coordinates() {
    for fill in [
        picture(601, 19, 0xFFC0_1020),
        hd_picture(601, 19, 0xFFC0_1020),
    ] {
        let mut screen = screen();
        screen.set_pictures(Some(hd_picture(800, 600, 0xFF20_3040)), Some(fill));
        screen.set_progress(0.5);
        let frame = screen.render();
        assert_eq!((frame.w, frame.h, frame.scale), (3200, 2400, 4));
        let rect = shipped_rect();
        let right = screen.fill_right();
        assert!(right > rect.left && right < rect.right);
        let (y, x_in, x_out) = (
            (rect.top as u32 + 5) * 4,
            (right as u32 - 2) * 4,
            (right as u32 + 2) * 4,
        );
        assert_eq!(frame.get(x_in, y), 0xFFC0_1020, "внутри заливки");
        assert_eq!(frame.get(x_out, y), 0xFF20_3040, "правее доли — фон");
        assert_eq!(
            frame.get(x_in, (rect.top as u32 - 2) * 4),
            0xFF20_3040,
            "выше полосы — фон"
        );
        assert_eq!(frame.get(4, 4), 0xFF20_3040);
    }
}

/// Тот же кадр, дважды: второй раз фон берётся из кэша и результат совпадает побитово; смена размера холста пересобирает кэш.
#[test]
fn the_cached_background_gives_the_same_frame_and_follows_the_canvas_size() {
    let mut screen = screen();
    screen.set_pictures(Some(hd_picture(800, 600, 0xFF20_3040)), None);
    let first = screen.render();
    let second = screen.render();
    assert!(first.px == second.px);
    let mut small = Canvas::new(800, 600);
    screen.render_into(&mut small);
    assert_eq!(
        small.get(10, 10),
        0xFF20_3040,
        "кэш HD-размера не подсунут холсту 1×"
    );
}

/// Без HD-фона кадр прежний: 800×600 с множителем 1, а HD-заливка на 1× холсте усредняется.
#[test]
fn a_plain_background_keeps_the_plain_frame() {
    let screen = dressed();
    let frame = screen.render();
    assert_eq!((frame.w, frame.h, frame.scale), (800, 600, 1));
    let mut mixed = self::screen();
    mixed.set_pictures(
        Some(picture(800, 600, 0xFF20_3040)),
        Some(hd_picture(601, 19, 0xFFC0_1020)),
    );
    mixed.set_progress(1.0);
    let frame = mixed.render();
    let rect = shipped_rect();
    assert_eq!(
        frame.get(rect.left as u32 + 3, rect.top as u32 + 3),
        0xFFC0_1020
    );
}

/// Текст статуса на HD-кадре рисуется глифами HD-атласа в физических пикселях: там, где в 1× кадре есть чернила, в блоке 4×4 HD-кадра они тоже есть, а вне коробки строки HD-кадр чист.
#[test]
fn status_text_is_drawn_with_hd_glyphs_on_an_hd_frame() {
    let Some(base) = game_dir() else {
        return;
    };
    let assets = Assets::new(base);
    let Some(font) = load_font(&assets, TITLE_FONT) else {
        return;
    };
    let build = |hd: bool| {
        let mut screen = screen();
        let background = if hd {
            hd_picture(800, 600, 0xFF00_0000)
        } else {
            picture(800, 600, 0xFF00_0000)
        };
        screen.set_pictures(Some(background), None);
        screen.set_font(Some(
            load_font(&assets, TITLE_FONT).unwrap_or_else(|| font.clone()),
        ));
        screen.set_status("Старт уровня".to_owned());
        screen.render()
    };
    let (plain, hd) = (build(false), build(true));
    let rect = shipped_rect();
    let mut lit = 0;
    for y in rect.top as u32..rect.bottom as u32 {
        for x in rect.left as u32..rect.right as u32 {
            if plain.get(x, y) == 0xFF00_0000 {
                continue;
            }
            lit += 1;
            let ink = (0..16).any(|i| hd.get(x * 4 + i % 4, y * 4 + i / 4) != 0xFF00_0000);
            assert!(ink, "в блоке ({x},{y}) HD-кадра нет чернил");
        }
    }
    let outside = (0..hd.h)
        .flat_map(|y| (0..hd.w).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let (lx, ly) = ((x / 4) as i32, (y / 4) as i32);
            (lx < rect.left - 1 || lx > rect.right || ly < rect.top - 1 || ly > rect.bottom)
                && hd.get(x, y) != 0xFF00_0000
        })
        .count();
    assert_eq!(outside, 0, "текст не вылез из коробки строки");
    assert!(lit > 20, "текст нарисован: {lit}");
}

/// Экран по НАСТОЯЩИМ данным с HD-слоем игры (`kdrport_hd/`): HD-фон и HD-заливка полосы — кадр 3200×2400, а HD-песочные часы — HD-кадр заглушки. Там, где у машины HD-файлов нет, тест честно пропускается.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_shipped_hd_layer_gives_a_four_times_loading_frame() {
    let Some(base) = game_dir() else {
        panic!("дерево игры не смонтировано");
    };
    let assets = Assets::new(base);
    let (backgrounds, _) = loading_pictures(&assets);
    if backgrounds.is_empty()
        || backgrounds
            .iter()
            .any(|path| assets.hd_picture(path).is_none())
    {
        crate::testkit::skip::no_data("kdrport_hd/ с HD-фонами загрузки");
        return;
    }
    let _hd = crate::shell::force_hd_art(true);
    let mut screen = LoadingScreen::open(&assets, "h_house").expect("экран");
    screen.on_progress(LoadStage::Geometry, 1.0);
    let frame = screen.render();
    assert_eq!((frame.w, frame.h, frame.scale), (3200, 2400, 4));
    let opaque = frame.px.iter().filter(|pixel| *pixel >> 24 == 0xFF).count();
    assert!(opaque > 6_400_000, "фон лёг на весь кадр: {opaque}");
    if assets.hd_picture(HOURGLASS).is_some() {
        let stand_by = stand_by_frame(&assets);
        assert_eq!((stand_by.w, stand_by.scale), (3200, 4));
    }
    // Те же данные с выключенной опцией: прежний кадр 800×600.
    drop(_hd);
    let _plain = crate::shell::force_hd_art(false);
    let screen = LoadingScreen::open(&assets, "h_house").expect("экран");
    let frame = screen.render();
    assert_eq!((frame.w, frame.h, frame.scale), (800, 600, 1));
}

/// ⛔ Тот самый `rand() % (n - 1)`: последний файл не выпадает никогда.
#[test]
fn the_last_picture_of_a_list_is_never_drawn() {
    // Десять фонов: индекс 9 недостижим при ЛЮБОМ розыгрыше.
    for draw in 0..1000 {
        assert!(shipped_pick(10, draw) < 9, "розыгрыш {draw}");
    }
    // Четыре заливки: недостижим индекс 3, то есть `progress_04.tga`.
    for draw in 0..1000 {
        assert!(shipped_pick(4, draw) < 3, "розыгрыш {draw}");
    }
    // ...и каждый из достижимых достижим -- баг режет ровно последний, а не половину списка.
    let reachable: std::collections::BTreeSet<usize> =
        (0..1000).map(|draw| shipped_pick(10, draw)).collect();
    assert_eq!(reachable, (0..9).collect());
}

#[test]
fn a_single_file_list_needs_no_draw_at_all() {
    assert_eq!(shipped_pick(1, 7), 0);
    assert_eq!(shipped_pick(0, 7), 0);
}

/// Розыгрыш через настоящий генератор: индекс всегда в списке и всегда мимо последнего.
#[test]
fn the_live_draw_stays_inside_the_list_and_off_its_last_entry() {
    let files: Vec<String> = (0..10)
        .map(|index| format!("loading_0{index}.tga"))
        .collect();
    crate::logic::rng::crt_srand(2026);
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..500 {
        let index = pick_picture(&files).expect("непустой список");
        assert!(index < files.len() - 1);
        seen.insert(index);
    }
    assert_eq!(seen, (0..9).collect(), "все девять достижимых выпадают");
    assert_eq!(pick_picture(&[]), None);
    assert_eq!(pick_picture(&["one.tga".to_owned()]), Some(0));
}

/// Через ПУТЬ СНАРУЖИ: тот самый вызов, который сделает загрузчик уровня, и кадр как
/// результат. Не формула в вакууме.
#[test]
fn a_progress_emission_moves_the_fill_edge_and_writes_the_status_line() {
    let mut screen = dressed();
    screen.on_progress(LoadStage::Geometry, 0.5);
    // 0.1 + 0.5 * (0.2 - 0.1) = 0.15, и правый край -- 114 + 600 * 0.15.
    assert_eq!(screen.value(), 0.15);
    assert_eq!(screen.fill_right(), 204);
    assert_eq!(screen.status(), "Жилая зона: загрузка геометрии");

    let frame = screen.render();
    assert_eq!((frame.w, frame.h), (800, 600));
    // Фон везде, кроме полосы.
    assert_eq!(frame.get(400, 100), 0xFF20_3040);
    // Заливка -- от левого края прямоугольника до посчитанного правого, и ни пикселем дальше.
    assert_eq!(frame.get(114, 391), 0xFFC0_1020);
    assert_eq!(frame.get(203, 400), 0xFFC0_1020);
    assert_eq!(frame.get(204, 400), 0xFF20_3040, "правый край исключающий");
    // ...и по высоте она обрезана прямоугольником (17), а не своей картинкой (19).
    assert_eq!(frame.get(150, 407), 0xFFC0_1020);
    assert_eq!(frame.get(150, 408), 0xFF20_3040);
    assert_eq!(frame.get(150, 390), 0xFF20_3040);
}

/// Обе крайние доли: пусто и во всю ширину прямоугольника.
#[test]
fn the_bar_is_empty_at_zero_and_spans_the_whole_rect_at_one() {
    let mut screen = dressed();
    screen.set_progress(0.0);
    assert_eq!(screen.fill_right(), 114);
    let frame = screen.render();
    assert_eq!(
        frame.get(114, 400),
        0xFF20_3040,
        "на нуле не видно ни столбца"
    );

    screen.set_progress(1.0);
    assert_eq!(screen.fill_right(), 714);
    let frame = screen.render();
    assert_eq!(frame.get(713, 400), 0xFFC0_1020);
    assert_eq!(frame.get(714, 400), 0xFF20_3040);
}

/// ⛔ Shipped-баг фазы эффектов, увиденный ЧЕРЕЗ ЭКРАН: полоса едет назад.
///
/// Ровно тот же счёт, что держит ядро: один строгий откат (`0.5 → 0.385`) и участок
/// `0.4 → 0.5`, проезжаемый дважды. Правка «чтобы росло монотонно» уронит этот тест.
#[test]
fn the_bar_runs_backwards_on_the_screen_too() {
    let mut screen = dressed();
    let mut trail = Vec::new();
    for stage in LoadStage::ALL {
        screen.on_progress(stage, 0.0);
        trail.push(screen.fill_right());
        screen.on_progress(stage, 1.0);
        trail.push(screen.fill_right());
    }
    assert_eq!(
        trail,
        [114, 174, 174, 234, 234, 246, 246, 276, 276, 336, 354, 414, 345, 354, 354, 414]
    );
    let backwards: Vec<(i32, i32)> = trail
        .windows(2)
        .filter(|pair| pair[1] < pair[0])
        .map(|pair| (pair[0], pair[1]))
        .collect();
    assert_eq!(backwards, [(414, 345)], "строгий откат ровно один");
}

/// Зажима нет ни в ядре, ни здесь: отрицательная доля даёт край ЛЕВЕЕ прямоугольника, и экран
/// от этого не падает и ничего не рисует.
#[test]
fn a_negative_position_draws_nothing_instead_of_panicking() {
    let mut screen = dressed();
    screen.set_progress(-0.5);
    assert_eq!(screen.fill_right(), -186);
    let frame = screen.render();
    assert_eq!(frame.get(114, 400), 0xFF20_3040);
    // ...а доля больше единицы упирается в правый край прямоугольника, а не лезет за него.
    screen.set_progress(2.0);
    assert_eq!(screen.fill_right(), 1314);
    let frame = screen.render();
    assert_eq!(frame.get(713, 400), 0xFFC0_1020);
    assert_eq!(frame.get(714, 400), 0xFF20_3040);
}

/// Все восемь шаблонов, отформатированных именем уровня. `ld_loadlevel` -- голый `%s`.
#[test]
fn every_stage_names_the_level_and_the_first_one_is_the_bare_name() {
    let screen = screen();
    let lines: Vec<String> = LoadStage::ALL
        .iter()
        .map(|stage| screen.status_for(*stage))
        .collect();
    assert_eq!(
        lines,
        [
            "Жилая зона",
            "Жилая зона: загрузка геометрии",
            "Жилая зона: загрузка проходимости",
            "Жилая зона: загрузка объектов",
            "Жилая зона: загрузка освещения",
            "Жилая зона: загрузка эффектов",
            "Жилая зона: загрузка звуков",
            "Жилая зона: кэширование...",
        ]
    );
}

/// «Старт уровня» -- ТОТ ЖЕ экран: текст меняется, полоса стоит.
#[test]
fn the_level_start_line_moves_the_text_and_not_the_bar() {
    let mut screen = screen();
    screen.on_progress(LoadStage::Cache, 1.0);
    let before = screen.value();
    screen.level_start();
    assert_eq!(screen.status(), "Старт уровня");
    assert_eq!(screen.value(), before, "полосу эта строка не трогает");
}

/// Пропавший ключ -- пустая строка, а не выдуманная заглушка: так отвечает `sub_5230E0`.
#[test]
fn a_missing_string_resource_is_blank_rather_than_invented() {
    let screen = LoadingScreen::from_parts(
        LoadProgressRanges::parse("loadprogress.txt", RANGES).expect("ranges"),
        shipped_rect(),
        StringTable::default(),
        "Жилая зона".to_owned(),
    );
    assert_eq!(screen.status_for(LoadStage::Geometry), "");
}

/// Текст живёт В ТОМ ЖЕ прямоугольнике, что и полоса, и ложится ПОВЕРХ заливки.
#[test]
fn the_status_line_is_drawn_over_the_fill_inside_the_bar_rectangle() {
    let mut screen = dressed();
    // Шрифт-заглушка: один сплошной глиф 4x6 на каждый байт, чтобы пиксели были предсказуемы.
    screen.set_font(Some(solid_font()));
    screen.set_progress(1.0);
    screen.set_status("aaa".to_owned());
    let frame = screen.render();

    let rect = screen.rect();
    // Абзац центрирован: три глифа по 4 пикселя = 12, значит `x = 114 + (600 - 12) / 2`.
    let x = rect.left + (rect.width() - 12) / 2;
    let y = rect.top + (rect.height() - 6) / 2;
    assert_eq!(frame.get(x as u32, y as u32), TITLE_COLOR | 0xFF00_0000);
    // Соседний пиксель внутри прямоугольника -- всё ещё заливка, то есть текст лёг ПОВЕРХ неё.
    assert_eq!(frame.get(rect.left as u32 + 1, y as u32), 0xFFC0_1020);
    // ...и наружу прямоугольника текст не вышел.
    assert_eq!(frame.get(x as u32, rect.top as u32 - 1), 0xFF20_3040);
    assert_eq!(frame.get(x as u32, rect.bottom as u32), 0xFF20_3040);
}

/// Без шрифта экран рисует полосу и молчит, а не падает.
#[test]
fn a_screen_with_no_face_still_draws_its_bar() {
    let mut screen = dressed();
    screen.set_status("Жилая зона".to_owned());
    screen.set_progress(0.5);
    let frame = screen.render();
    assert_eq!(frame.get(400, 400), 0xFFC0_1020);
}

/// Шрифт, у которого каждый байт -- сплошной квадрат 4x6 в одном месте атласа.
fn solid_font() -> Font {
    use crate::model::font::{Glyph, GLYPHS};
    Font {
        line_height: 6,
        glyphs: (0..GLYPHS)
            .map(|_| Glyph {
                x: 0,
                y: 0,
                width: 4,
                height: 6,
                left: 0,
                ink: 4,
                right: 0,
            })
            .collect(),
        atlas_width: 4,
        atlas_height: 6,
        atlas: vec![0xFF; 24],
        hd: Default::default(),
    }
}

/// Кадр заглушки: чёрный, картинка по центру. Без данных проверяется хотя бы чернота и размер.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_stand_by_frame_is_black_with_the_hourglass_centred() {
    let _plain = crate::shell::force_hd_art(false);
    let assets = Assets::new("/nonexistent".into());
    let frame = stand_by_frame(&assets);
    assert_eq!((frame.w, frame.h), (800, 600));
    assert_eq!(frame.get(0, 0), CLEAR_COLOR);
    assert_eq!(
        frame.get(400, 300),
        CLEAR_COLOR,
        "картинки нет -- всё чёрное"
    );

    let Some(base) = game_dir() else {
        panic!("дерево игры не смонтировано");
    };
    let assets = Assets::new(base);
    let frame = stand_by_frame(&assets);
    // Углы чёрные, центр -- нет: 340x430 по центру 800x600 это (230, 85)..(570, 515).
    assert_eq!(frame.get(0, 0), CLEAR_COLOR);
    assert_eq!(frame.get(229, 300), CLEAR_COLOR);
    assert_eq!(frame.get(400, 84), CLEAR_COLOR);
    assert_ne!(
        (230..570)
            .flat_map(|x| (85..515).map(move |y| (x, y)))
            .filter(|(x, y)| frame.get(*x, *y) != CLEAR_COLOR)
            .count(),
        0,
        "hourglass.tga должна была лечь в центр"
    );
}

/// Приёмник ручного Present'а: кадры целиком не хранит, берёт с каждого отпечаток.
struct FrameLog {
    prints: Vec<(u32, u32, u32, u64)>,
}

impl skin_ui::scene::Presenter for FrameLog {
    fn present(&mut self, canvas: &Canvas) {
        self.prints.push((
            canvas.w,
            canvas.h,
            canvas.get(0, 0),
            canvas.px.iter().fold(0u64, |acc, pixel| {
                acc.wrapping_mul(31).wrapping_add(u64::from(*pixel))
            }),
        ));
    }
}

/// Настоящий загрузчик (`GameScene::open` на шипнутом `h_house`) шлёт ВТОРУЮ половину, а не только первую. Проверяется ПУТЬ до приёмника, а не арифметика (её пиннят юнит-тесты `load_progress.rs` и золотая таблица): состав шагов, порядок вокруг первой половины, равные шаги по телам и финальная 1.0.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_real_loader_emits_the_logic_half_after_the_first_one() {
    use std::rc::Rc;

    let Some(base) = game_dir() else {
        panic!("дерево игры не смонтировано");
    };
    let mut ticks: Vec<ProgressTick> = Vec::new();
    {
        let mut sink = |tick: ProgressTick| ticks.push(tick);
        let scene = GameScene::open(
            Rc::new(Assets::new(base)),
            LoadRequest::new(LevelSource::Name("h_house"))
                .debug(&DebugOptions::default())
                .config(&SystemConfig::default())
                .progress(&mut sink),
        );
        // Тиков «тело расставлено» — ровно по числу поставленных тел сцены: один вызов
        // на тело ({ПСК sub_54BF60}, слот 4 билдера).
        let bodies = scene
            .as_ref()
            .map_or(0, |scene| scene.body_numbers().count());
        let spawned = ticks
            .iter()
            .filter(|tick| matches!(tick, ProgressTick::Logic(LogicStage::EntitySpawned, _)))
            .count();
        assert!(
            spawned > 0 && spawned == bodies,
            "тик «расставлено» обязан быть один на тело: тел {bodies}, тиков {spawned}"
        );
    }

    // Первая половина: `Stage`-тики, первый — `Level`.
    assert!(matches!(
        ticks.first(),
        Some(ProgressTick::Stage(LoadStage::Level, _))
    ));
    // Вторая половина идёт ПОСЛЕ всей первой (у порта порядок фаз другой, чем у
    // оригинала, — «звук» последний, расхождение записано в доке загрузчика): `Begin`
    // стоит после ПОСЛЕДНЕГО `Stage`-тика.
    let begin = ticks
        .iter()
        .position(|tick| matches!(tick, ProgressTick::Logic(LogicStage::Begin, _)))
        .expect("вторая половина обязана начаться");
    let last_stage = ticks
        .iter()
        .rposition(|tick| matches!(tick, ProgressTick::Stage(..)))
        .expect("первая половина обязана быть");
    assert!(
        begin > last_stage,
        "вторая половина обязана начаться только после того, как кончилась первая"
    );
    let logic: Vec<(LogicStage, f32)> = ticks[begin..]
        .iter()
        .filter_map(|tick| match tick {
            ProgressTick::Logic(stage, local) => Some((*stage, *local)),
            ProgressTick::Stage(..) => None,
        })
        .collect();
    // Состав: Begin, PlayersReady, PrepareSpawn, N тел, InitEntities, Done — и ничего.
    assert_eq!(
        logic.first(),
        Some(&(LogicStage::Begin, 0.0)),
        "вторая половина начинается с 0.0"
    );
    assert_eq!(
        logic
            .iter()
            .filter(|(stage, _)| *stage == LogicStage::PlayersReady)
            .count(),
        1
    );
    assert_eq!(
        logic
            .iter()
            .filter(|(stage, _)| *stage == LogicStage::PrepareSpawn)
            .count(),
        1
    );
    assert_eq!(
        logic.last(),
        Some(&(LogicStage::Done, 1.0)),
        "финал второй половины — ровно 1.0"
    );
    // Шаги по телам равны и монотонны: знаменатель один, накопление одно.
    let spawned_values: Vec<f32> = logic
        .iter()
        .filter(|(stage, _)| *stage == LogicStage::EntitySpawned)
        .map(|(_, local)| *local)
        .collect();
    // Равенство шага — с допуском в несколько ulp: `current += step` в одинарной точности
    // копит ошибку (юнит-тесты `load_progress.rs` показывают то же на золотой траектории).
    let deltas: Vec<f32> = spawned_values
        .windows(2)
        .map(|pair| pair[1] - pair[0])
        .collect();
    let first_step = deltas[0];
    assert!(
        deltas
            .iter()
            .all(|delta| (delta - first_step).abs() <= first_step.abs() * 1e-5),
        "шаг на тело обязан быть одним и тем же (в пределах точности f32)"
    );
    assert!(
        spawned_values.windows(2).all(|pair| pair[1] > pair[0]),
        "полоса обязана ехать вперёд"
    );
}

/// Шов целиком на ШИПНУТЫХ данных: заглушка, восемь эмиссий, «Старт уровня» — десять Present'ов, и все девять кадров экрана РАЗНЫЕ.
///
/// Различие кадров и есть проверка того, что каждая эмиссия действительно доехала до пикселей: у фаз эффектов и кэша полоса стоит в одной точке (`0.4`, shipped-баг), и различает их только строка статуса. Арифметику самой полосы держит [`tests::the_bar_runs_backwards_on_the_screen_too`], здесь проверяется ДОСТАВКА.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_loading_seam_presents_the_stand_by_frame_every_phase_and_the_level_start_line() {
    let _plain = crate::shell::force_hd_art(false);
    let Some(base) = game_dir() else {
        panic!("дерево игры не смонтировано");
    };
    let assets = Assets::new(base);
    let mut log = FrameLog { prints: Vec::new() };
    let seen = with_loading_screen(&assets, "h_house", Some(&mut log), |progress| {
        let mut stages = Vec::new();
        for stage in LoadStage::ALL {
            progress(ProgressTick::Stage(stage, 0.0));
            stages.push(stage);
            // Present идёт не чаще раза за интервал: ждём, чтобы каждая эмиссия дошла до экрана.
            std::thread::sleep(super::PRESENT_INTERVAL);
        }
        stages
    });
    assert_eq!(seen.len(), 8, "загрузчику отдан живой приёмник");
    // Заглушка + восемь фаз + «Старт уровня».
    assert_eq!(log.prints.len(), 10);
    assert!(log
        .prints
        .iter()
        .all(|print| (print.0, print.1) == (800, 600)));
    assert_eq!(log.prints[0].2, CLEAR_COLOR, "первым идёт кадр заглушки");
    let distinct: std::collections::BTreeSet<u64> =
        log.prints[1..].iter().map(|print| print.3).collect();
    assert_eq!(
        distinct.len(),
        9,
        "девять кадров экрана обязаны различаться: полоса и/или строка статуса"
    );
    assert!(
        !distinct.contains(&log.prints[0].3),
        "ни один кадр экрана не равен заглушке"
    );
}

/// Быстрые эмиссии подряд не дают Present на каждую: показаны первый кадр экрана и «Старт уровня», а состояние (полоса, текст) обновляется на каждой.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn rapid_emissions_present_only_the_first_frame_and_the_level_start() {
    let Some(base) = game_dir() else {
        panic!("дерево игры не смонтировано");
    };
    let assets = Assets::new(base);
    let mut log = FrameLog { prints: Vec::new() };
    with_loading_screen(&assets, "h_house", Some(&mut log), |progress| {
        for stage in LoadStage::ALL {
            progress(ProgressTick::Stage(stage, 0.0));
        }
    });
    let shown = log.prints.len();
    assert!((3..10).contains(&shown), "показано {shown} кадров");
    assert_eq!(log.prints[0].2, CLEAR_COLOR, "первым идёт кадр заглушки");
    assert_ne!(
        log.prints[shown - 1].3,
        log.prints[1].3,
        "последний кадр — «Старт уровня»"
    );
}

/// Без данных экрана нет, но загрузка идёт: заглушка показана, загрузчик отработал, и ни одна
/// эмиссия ничего не уронила.
#[test]
fn a_screen_that_cannot_open_still_lets_the_level_load() {
    struct Counter(usize);
    impl skin_ui::scene::Presenter for Counter {
        fn present(&mut self, _canvas: &Canvas) {
            self.0 += 1;
        }
    }
    let assets = Assets::new("/nonexistent".into());
    let mut counter = Counter(0);
    let done = with_loading_screen(&assets, "h_house", Some(&mut counter), |progress| {
        for stage in LoadStage::ALL {
            progress(ProgressTick::Stage(stage, 0.5));
        }
        "загружено"
    });
    assert_eq!(done, "загружено");
    assert_eq!(counter.0, 1, "показана только заглушка");
}

/// Каталог `Loading` разбирается на 10 фонов и 4 заливки, и последние -- ровно те, что
/// родной баг делает недостижимыми.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_shipped_loading_directory_splits_into_ten_backgrounds_and_four_fills() {
    let Some(base) = game_dir() else {
        panic!("дерево игры не смонтировано");
    };
    let assets = Assets::new(base);
    let (backgrounds, fills) = loading_pictures(&assets);
    assert_eq!(backgrounds.len(), 10);
    assert_eq!(fills.len(), 4);
    assert!(
        backgrounds[0].ends_with("loading_00.tga"),
        "{backgrounds:?}"
    );
    assert!(
        backgrounds[9].ends_with("loading_09.tga"),
        "{backgrounds:?}"
    );
    assert!(fills[3].ends_with("progress_04.tga"), "{fills:?}");
    // ⛔ Ровно эти два файла оригинал не показывает никогда.
    crate::logic::rng::crt_srand(11);
    for _ in 0..200 {
        assert_ne!(pick_picture(&backgrounds), Some(9));
        assert_ne!(pick_picture(&fills), Some(3));
    }
}

/// Экран, собранный из НАСТОЯЩИХ данных: прямоугольник из `progress.txt`, картинки из
/// каталога, шрифт `mila_s`, имя уровня из `levels.txt` + `locale2`.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_shipped_screen_opens_with_the_real_rectangle_pictures_and_level_name() {
    let _plain = crate::shell::force_hd_art(false);
    let Some(base) = game_dir() else {
        panic!("дерево игры не смонтировано");
    };
    let assets = Assets::new(base);
    crate::logic::rng::crt_srand(4);
    let mut screen = LoadingScreen::open(&assets, "h_house").expect("экран");
    assert_eq!(screen.rect(), shipped_rect());
    assert_eq!(screen.level_name(), "Жилая зона");
    let (background, fill) = screen.pictures();
    assert!(background.contains("loading_0"), "{background}");
    assert!(fill.contains("progress_0"), "{fill}");

    screen.on_progress(LoadStage::Geometry, 1.0);
    assert_eq!(screen.status(), "Жилая зона: загрузка геометрии");
    let frame = screen.render();
    assert_eq!((frame.w, frame.h), (800, 600));
    // Фон реально лёг: непрозрачных пикселей в кадре подавляющее большинство.
    let opaque = frame.px.iter().filter(|pixel| *pixel >> 24 == 0xFF).count();
    assert!(opaque > 400_000, "{opaque}");
    // ...и строка статуса что-то нарисовала своим цветом.
    let title = frame
        .px
        .iter()
        .filter(|pixel| **pixel == (TITLE_COLOR | 0xFF00_0000))
        .count();
    assert!(title > 0, "mila_s должен был нарисовать статус");
}

/// Незнакомый уровень получает фолбэк `sub_408F40`, а не пустую строку.
#[test]
fn an_unknown_level_falls_back_to_the_hashed_map_name() {
    let assets = Assets::new("/nonexistent".into());
    assert_eq!(level_display_name(&assets, "nowhere"), "# nowhere #");
}

/// Текст на HD-холсте рисуется глифами в физических пикселях: прямоугольник глифа в `scale` раз больше, позиция та же логическая, а на холсте с множителем 1 — оригинальное покрытие один к одному.
#[test]
fn a_glyph_on_an_hd_canvas_is_drawn_four_times_bigger_at_the_same_logical_place() {
    use crate::model::text::{layout_paragraph, HAlign, VAlign};
    let font = solid_font();
    let paragraph = layout_paragraph(&font, b"A", HAlign::Left, VAlign::Top, 20, 8, 0);
    let mut small = Canvas::new(20, 8);
    draw_paragraph(&mut small, &font, &paragraph, 2, 1, 8, 0, 0x00FF_FFFF);
    let mut big = Canvas::with_scale(20, 8, 4);
    draw_paragraph(&mut big, &font, &paragraph, 2, 1, 8, 0, 0x00FF_FFFF);
    let lit = |canvas: &Canvas| -> Vec<(u32, u32)> {
        (0..canvas.h)
            .flat_map(|y| (0..canvas.w).map(move |x| (x, y)))
            .filter(|&(x, y)| canvas.get(x, y) >> 24 != 0)
            .collect()
    };
    let (small_lit, big_lit) = (lit(&small), lit(&big));
    assert_eq!(small_lit.len(), 4 * 6, "оригинал: квадрат 4x6");
    assert_eq!(big_lit.len(), 16 * 24, "HD: квадрат 16x24");
    let min_x = big_lit.iter().map(|p| p.0).min().unwrap();
    let min_y = big_lit.iter().map(|p| p.1).min().unwrap();
    assert_eq!(
        (min_x, min_y),
        (8, 4),
        "левый верхний угол в (2, 1) логических"
    );
    // Построенный из оригинала HD-атлас того же размера, что и холст: сплошной глиф остаётся сплошным.
    assert_eq!(font.hd_atlas(4).scale, 4);
}

/// Готовый HD-атлас из файла побеждает построенный: рисуется ровно его покрытие.
#[test]
fn a_premade_hd_atlas_replaces_the_upscaled_one() {
    use crate::model::font_hd::HdAtlas;
    use crate::model::text::{layout_paragraph, HAlign, VAlign};
    let font = solid_font();
    // Атлас 16x24: покрытие `0x80` вместо сплошного.
    let mut picture = Canvas::new(16, 24);
    picture.fill(0xFF00_8000);
    let atlas = HdAtlas::from_picture(&picture, &font, 4).expect("размер x4");
    assert!(font.set_hd_atlas(atlas));
    let paragraph = layout_paragraph(&font, b"A", HAlign::Left, VAlign::Top, 20, 8, 0);
    let mut big = Canvas::with_scale(20, 8, 4);
    draw_paragraph(&mut big, &font, &paragraph, 0, 0, 8, 0, 0x00FF_FFFF);
    assert_eq!(big.get(0, 0) >> 24, 0x80, "покрытие из положенного атласа");
    // Картинка не того размера не годится.
    assert!(HdAtlas::from_picture(&Canvas::new(8, 12), &font, 4).is_none());
}
