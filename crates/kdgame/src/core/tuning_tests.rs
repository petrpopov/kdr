use super::*;

/// Прежние константы кода, литералами: умолчания таблицы обязаны совпасть с ними бит в бит.
#[test]
fn defaults_equal_the_former_constants() {
    let d = Tuning::DEFAULT;
    assert_eq!(d.camera.wheel_zoom_step.to_bits(), 2.0_f32.to_bits());
    assert_eq!(d.camera.camera_speed_min.to_bits(), 0.05_f32.to_bits());
    assert_eq!(d.camera.camera_speed_max.to_bits(), 20.0_f32.to_bits());
    assert_eq!(
        d.camera.mouse_look_radians_per_count.to_bits(),
        0.003_f32.to_bits()
    );
    assert_eq!(
        d.camera.freelook_speed_initial.to_bits(),
        12.0_f32.to_bits()
    );
    assert_eq!(d.camera.freelook_speed_min.to_bits(), 0.25_f32.to_bits());
    assert_eq!(d.camera.freelook_speed_max.to_bits(), 4_096.0_f32.to_bits());
    assert_eq!(d.ui.double_click_ms, 500);
    assert_eq!(d.ai.max_frames_per_turn, 900);
    assert_eq!(d.ai.max_frames_while_action_plays, 5400);
    assert_eq!(d.stall_log.after_seconds.to_bits(), 5.0_f64.to_bits());
    assert_eq!(d.stall_log.repeat_seconds.to_bits(), 10.0_f64.to_bits());
    assert_eq!(d.tactical.group_wait_seconds.to_bits(), 1.5_f32.to_bits());
    assert_eq!(d.tactical.undo_depth, 8);
    assert_eq!(d.limits.glass_shards_per_object, 512);
    assert_eq!(d.limits.debris_per_object, 384);
    assert_eq!(d.console.max_lines, 500);
    assert_eq!(d.console.max_history, 100);
    assert_eq!(d.console.page_lines, 8);
    assert_eq!(d.console.panel_fraction.to_bits(), 0.5_f32.to_bits());
    assert_eq!(d.console.panel_alpha.to_bits(), 0.9_f32.to_bits());
    assert_eq!(d.overlay.fps_period_ms, 500);
    assert_eq!(PARAMS.len(), 22, "новый параметр — добавь его сюда");
}

#[test]
fn every_default_is_inside_its_range_and_names_are_unique() {
    for param in PARAMS {
        assert!(
            param.min <= param.default && param.default <= param.max,
            "{}",
            param.path()
        );
        assert_eq!(
            param.value(&Tuning::DEFAULT).to_bits(),
            param.default.to_bits(),
            "{}",
            param.path()
        );
        assert!(!param.doc.is_empty(), "{}: нет справки", param.path());
        assert_eq!(
            PARAMS.iter().filter(|p| p.path() == param.path()).count(),
            1
        );
    }
}

#[test]
fn tests_run_on_defaults_and_the_thread_override_wins() {
    assert_eq!(*tuning(), Tuning::DEFAULT);
    let mut changed = Tuning::DEFAULT;
    changed.console.max_lines = 42;
    set_thread_tuning(Some(changed));
    assert_eq!(tuning().console.max_lines, 42);
    set_thread_tuning(None);
    assert_eq!(*tuning(), Tuning::DEFAULT);
}

#[test]
fn empty_file_is_the_defaults() {
    let parsed = parse("", None);
    assert_eq!(parsed.tuning, Tuning::DEFAULT);
    assert!(parsed.warnings.is_empty());
    assert!(differences(&parsed.tuning).is_empty());
}

#[test]
fn sections_set_values_and_floats_accept_integers() {
    let parsed = parse(
        "[camera]\nwheel_zoom_step = 3\nmouse_look_radians_per_count = 0.004\n\
         [ai]\nmax_frames_per_turn = 1200\n",
        None,
    );
    assert!(parsed.warnings.is_empty(), "{:?}", parsed.warnings);
    assert_eq!(parsed.tuning.camera.wheel_zoom_step, 3.0);
    assert_eq!(parsed.tuning.camera.mouse_look_radians_per_count, 0.004);
    assert_eq!(parsed.tuning.ai.max_frames_per_turn, 1200);
    assert_eq!(differences(&parsed.tuning).len(), 3);
}

#[test]
fn game_section_overrides_only_its_own_game() {
    let text = "[camera]\nwheel_zoom_step = 3.0\n\
                [game.vz.camera]\nwheel_zoom_step = 5.0\n\
                [game.remaster.ui]\ndouble_click_ms = 700\n";
    let vz = parse(text, Some(GameKind::PowerOfLaw));
    assert!(vz.warnings.is_empty(), "{:?}", vz.warnings);
    assert_eq!(vz.tuning.camera.wheel_zoom_step, 5.0);
    assert_eq!(vz.tuning.ui.double_click_ms, 500);

    let kdr = parse(text, Some(GameKind::KdrRemaster));
    assert_eq!(kdr.tuning.camera.wheel_zoom_step, 3.0);
    assert_eq!(kdr.tuning.ui.double_click_ms, 700);

    let none = parse(text, None);
    assert_eq!(none.tuning.camera.wheel_zoom_step, 3.0);
    assert_eq!(none.tuning.ui.double_click_ms, 500);
}

#[test]
fn game_override_wins_regardless_of_file_order() {
    let text = "[game.pc18.camera]\nwheel_zoom_step = 5.0\n[camera]\nwheel_zoom_step = 3.0\n";
    let parsed = parse(text, Some(GameKind::PreRemaster18));
    assert_eq!(parsed.tuning.camera.wheel_zoom_step, 5.0);
}

#[test]
fn unknown_names_warn_and_change_nothing() {
    let parsed = parse(
        "[camera]\nzoom = 3.0\n[nonsense]\nx = 1\n[game.doom.camera]\nwheel_zoom_step = 3.0\n\
         [game.vz.camera]\nfov = 1.0\n",
        Some(GameKind::KdrRemaster),
    );
    assert_eq!(parsed.tuning, Tuning::DEFAULT);
    let all = parsed.warnings.join("\n");
    assert!(all.contains("camera.zoom: неизвестный ключ"), "{all}");
    assert!(all.contains("[nonsense]: неизвестный раздел"), "{all}");
    assert!(all.contains("[game.doom]: неизвестная игра"), "{all}");
    // Опечатка в разделе чужой игры видна тоже.
    assert!(
        all.contains("game.vz.camera.fov: неизвестный ключ"),
        "{all}"
    );
    assert_eq!(parsed.warnings.len(), 4, "{all}");
}

#[test]
fn bad_values_warn_and_keep_the_previous_value() {
    let parsed = parse(
        "[camera]\nwheel_zoom_step = 500.0\nmouse_look_radians_per_count = \"fast\"\n\
         [ai]\nmax_frames_per_turn = 900.5\n[console]\npanel_alpha = 3.0\npanel_fraction = 0.25\n\
         [game.vz.console]\npanel_fraction = -1\n",
        Some(GameKind::PowerOfLaw),
    );
    assert_eq!(parsed.tuning.camera.wheel_zoom_step, 2.0);
    assert_eq!(parsed.tuning.camera.mouse_look_radians_per_count, 0.003);
    assert_eq!(parsed.tuning.ai.max_frames_per_turn, 900);
    assert_eq!(parsed.tuning.console.panel_alpha, 0.9);
    // Плохое перекрытие игры оставляет значение общего раздела.
    assert_eq!(parsed.tuning.console.panel_fraction, 0.25);
    let all = parsed.warnings.join("\n");
    assert!(
        all.contains("camera.wheel_zoom_step: 500.0 вне диапазона"),
        "{all}"
    );
    assert!(all.contains("нужно число"), "{all}");
    assert!(all.contains("нужно целое"), "{all}");
    assert!(all.contains("game.vz.console.panel_fraction"), "{all}");
    assert_eq!(parsed.warnings.len(), 5, "{all}");
}

#[test]
fn crossed_bounds_fall_back_to_defaults() {
    let parsed = parse(
        "[camera]\ncamera_speed_min = 0.9\ncamera_speed_max = 1.0\nfreelook_speed_min = 50\nfreelook_speed_max = 10\n",
        None,
    );
    assert_eq!(parsed.tuning.camera.camera_speed_min, 0.9);
    assert_eq!(parsed.tuning.camera.freelook_speed_min, 0.25);
    assert_eq!(parsed.tuning.camera.freelook_speed_max, 4096.0);
    assert_eq!(parsed.warnings.len(), 1, "{:?}", parsed.warnings);
}

#[test]
fn broken_file_is_the_defaults_with_one_warning() {
    let parsed = parse("[camera\nwheel_zoom_step = ", None);
    assert_eq!(parsed.tuning, Tuning::DEFAULT);
    assert_eq!(parsed.warnings.len(), 1);
}

#[test]
fn template_reads_back_into_the_same_values() {
    let defaults = parse(&template(&Tuning::DEFAULT), None);
    assert!(defaults.warnings.is_empty(), "{:?}", defaults.warnings);
    assert_eq!(defaults.tuning, Tuning::DEFAULT);

    let mut changed = Tuning::DEFAULT;
    changed.camera.mouse_look_radians_per_count = 0.0041;
    changed.stall_log.after_seconds = 7.25;
    changed.limits.debris_per_object = 99;
    let back = parse(&template(&changed), Some(GameKind::PowerOfLaw));
    assert!(back.warnings.is_empty(), "{:?}", back.warnings);
    assert_eq!(back.tuning, changed);
}

#[test]
fn template_carries_every_key_with_its_doc_and_range() {
    let text = template(&Tuning::DEFAULT);
    for param in PARAMS {
        assert!(
            text.contains(&format!("\n{} = ", param.key)),
            "{}",
            param.path()
        );
    }
    assert!(text.contains("[game.vz.camera]"));
    assert!(text.contains("# умолчание 900, диапазон 60..1000000"));
    assert!(text.contains("Число порта"));
}

fn scratch_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("kdr_tuning_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn dump_then_read_gives_the_same_values_and_never_overwrites_a_users_file() {
    let dir = scratch_dir("dump");
    let mut current = Tuning::DEFAULT;
    current.ui.double_click_ms = 650;
    let written = dump_into(&dir, &current).expect("шаблон записан");
    assert_eq!(written, dir.join(FILE_NAME));
    let (read, lines) = read_file(&written, None);
    assert_eq!(read, current);
    assert!(
        lines
            .last()
            .is_some_and(|line| line.contains("ui.double_click_ms = 650")),
        "{lines:?}"
    );

    // Второй dump свой файл не трогает: умолчания уходят рядом.
    let again = dump_into(&dir, &Tuning::DEFAULT).expect("шаблон записан");
    assert_eq!(again, dir.join(DEFAULT_TEMPLATE_NAME));
    assert_eq!(read_file(&written, None).0, current);
    assert_eq!(read_file(&again, None).0, Tuning::DEFAULT);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn missing_file_is_the_defaults_and_is_not_created() {
    let dir = scratch_dir("missing");
    let path = dir.join(FILE_NAME);
    let (read, lines) = read_file(&path, None);
    assert_eq!(read, Tuning::DEFAULT);
    assert_eq!(lines.len(), 1);
    assert!(!path.exists());
    assert!(!dir.exists());
}
