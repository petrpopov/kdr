//! Реплика `say(<кто>,<ключ>)` — приёмка НА НАСТОЯЩЕЙ КАРТЕ.
//!
//! ⚠️ Ни один тест здесь не зовёт `act_say::update` напрямую: каждый ставит настоящую кампанию,
//! грузит `h_house` и крутит настоящие КАДРЫ, а окно закрывает настоящим событием ввода. Реестр
//! повторяющихся ошибок, №9: тест, зовущий внутреннюю функцию, покрывает формулу, а не путь к ней.
//!
//! Что здесь сторожится:
//!
//! * `wait(3)` сразу за репликой **съедается**, если игрок читал дольше — иначе сцена разъедется с
//!   оригиналом при внешне правильном окне (`recon` §2.3);

use crate::common::game_dir;
use kdgame::data::Assets;
use kdgame::level::scene::GameScene;
use kdgame::logic::campaign;
use kdgame::logic::pol::runtime::{self, PolRuntime};
use skin_ui::audio::SilentPlayer;
use skin_ui::scene::{GpuScene, SceneCtx, UiElementState, UiEvent, UiMouseButton};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use std::rc::Rc;
use std::time::Duration;
use winit::keyboard::KeyCode;

/// Уровень `h_house` с подставленной кампанией. `None`, когда файлов игры нет.
fn h_house(source: &str) -> Option<GameScene> {
    let base = game_dir();
    runtime::reset();
    campaign::reset();
    runtime::install(PolRuntime::from_sources(vec![(
        "e1.act".to_owned(),
        source.as_bytes().to_vec(),
    )]));
    let assets = Rc::new(Assets::new(base));
    GameScene::load(assets, "h_house").ok()
}

/// Прогнать `frames` настоящих кадров уровня по 50 мс.
fn run_frames(scene: &mut GameScene, frames: usize) {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    for _ in 0..frames {
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
            present: None,
        };
        scene.tick(Duration::from_millis(50), &mut ctx);
    }
}

/// Крутить кадры, пока окно не появится; `false`, если так и не появилось.
fn run_until_window(scene: &mut GameScene, limit: usize) -> bool {
    for _ in 0..limit {
        if scene.say_line().is_some() {
            return true;
        }
        run_frames(scene, 1);
    }
    false
}

/// Нажать клавишу настоящим событием ввода.
fn press(scene: &mut GameScene, code: KeyCode) {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    scene.on_event(
        UiEvent::Key {
            code,
            state: UiElementState::Pressed,
            repeat: false,
        },
        &mut ctx,
    );
}

/// Значение счётчика кампании.
fn counter(name: &str) -> Option<i32> {
    runtime::peek(|campaign| campaign.counter(name)).flatten()
}

/// Стоит ли очередь актов на модальном окне.
fn held() -> bool {
    runtime::peek(|campaign| campaign.queue().is_held()).unwrap_or(false)
}

// 1. Главный тест: окно открывается, держит очередь, закрывается клавишей

/// Вся цепочка разом: объявление уровня → условие `context` → триггер → очередь актов →
/// `ScriptWorld::say_show` → поиск сущности по `sys_name` → `locale.txt` → окно.
#[test]
fn the_window_opens_holds_the_queue_and_the_space_key_closes_it() {
    let Some(mut scene) = h_house(
        "counter after_say = 0.\n\
         strigger e1 = context(h_house,0) : say(bartolomiu,bartolomiu_1_start) & inc(after_say).\n",
    ) else {
        return;
    };
    assert!(
        run_until_window(&mut scene, 20),
        "триггер `context(h_house,0)` обязан сработать и показать реплику"
    );

    let line = scene.say_line().expect("окно открыто").to_owned();
    assert!(
        line.contains(": "),
        "строка окна — «Имя: текст», разделитель — литерал 0x692BCC; получено {line:?}"
    );
    assert!(
        !line.starts_with("No such phrase"),
        "ключ `bartolomiu_1_start` есть в шипнутом locale.txt; получено {line:?}"
    );
    assert_eq!(
        scene.say_portrait().as_deref(),
        Some("Pictures/Interface/Portraits/bartolomiu_talk.tga"),
        "портрет разговора — отдельный файл `<sys_name>_talk.tga`"
    );
    assert_eq!(
        scene.current_screen(),
        Some("DialogScreen"),
        "реплика показывается ребёнком GameScreen с кодом 4 (`sub_4816D0`)"
    );

    // Очередь стоит. Двадцать кадров — секунда игры; счётчик не двигается.
    run_frames(&mut scene, 20);
    assert!(
        held(),
        "пока окно открыто, планировщик актов стоит на замке"
    );
    assert!(scene.say_line().is_some(), "само окно не закрывается");
    assert_eq!(
        counter("after_say"),
        Some(0),
        "акт `inc(after_say)` стоит ЗА репликой и не имеет права выполниться под окном"
    );

    // `Пробел` — DIK 0x39, одна из четырёх клавиш `sub_45F6F0`.
    press(&mut scene, KeyCode::Space);
    assert!(scene.say_line().is_none(), "клавиша взводит жетон +92");

    run_frames(&mut scene, 5);
    assert!(!held(), "очередь пошла дальше");
    assert_eq!(
        counter("after_say"),
        Some(1),
        "следующий акт цепочки выполняется сразу после закрытия окна"
    );
    assert_eq!(
        scene.current_screen(),
        None,
        "экран возвращается туда, где был до реплики"
    );
}

// 1б. L1: окно стоит по центру, и мышью в кнопку МОЖНО попасть

/// Окно стоит по центру, и мышью в кнопку МОЖНО попасть. `{ДИЗ}` `sub_461C70` регистрирует
/// `DialogScreen` ребёнком `GameScreen` с меткой `5` (`center`), слот 40 (`sub_45CC10`) на самом
/// окне не вызывается. Окно `0,0,500,300` стоит ПО ЦЕНТРУ устройства, `back` — на авторском месте
/// ВНУТРИ рамки; тест меряет то, что видит игрок: куда кадр рисует кнопку, туда попадает клик.
#[test]
fn the_window_is_centred_and_the_ok_button_takes_a_mouse_click() {
    let Some(mut scene) =
        h_house("strigger e1 = context(h_house,0) : say(bartolomiu,bartolomiu_1_start).\n")
    else {
        return;
    };
    assert!(run_until_window(&mut scene, 20), "окно не открылось");

    // 800×600 — разрешение, на котором снят скриншот оригинала.
    let rect = scene
        .debug_screen_widget_rect("DialogScreen", "back", 800, 600)
        .expect("виджет `back` есть в DialogScreen.txt");
    // Лист 500×300 в окне 800×600 -> угол (150, 150); кнопка авторски лежит в 418,263..486,291.
    assert_eq!(
        rect,
        [150 + 418, 150 + 263, 150 + 486, 150 + 291],
        "кнопка обязана стоять внутри рамки, а не в правом нижнем углу ЭКРАНА"
    );
    // ...и рамка целиком внутри экрана, по центру: до L1 она лежала в 0,0.
    let portrait = scene
        .debug_screen_widget_rect("DialogScreen", "portrait", 800, 600)
        .expect("виджет `portrait`");
    assert_eq!(portrait, [150 + 5, 150 + 155, 150 + 115, 150 + 284]);

    // Клик в центр кнопки — тем же путём, которым его обрабатывает кадр.
    let (cx, cy) = ((rect[0] + rect[2]) / 2, (rect[1] + rect[3]) / 2);
    assert!(
        scene.debug_screen_click(cx, cy, 800, 600),
        "открытый экран забирает клик себе"
    );
    // **«Кнопка ОК без анимации нажатия».** `{ДИЗ}` `sub_4BD3E0`: нажатие ставит `Pushed` и НЕ
    // делает действия — окно висит, кнопка уже вдавлена. У `back` в `DialogScreen.txt` (`{ДАН}`)
    // заполнена только `button_image_pushed` — эта картинка вся анимация.
    assert_eq!(
        scene.debug_screen_button_state("DialogScreen", "back"),
        Some(kdgame::logic::interface::ButtonState::Pushed),
        "нажатая кнопка обязана быть в состоянии `Pushed`"
    );
    assert!(
        scene.say_line().is_some(),
        "одно нажатие ничего не закрывает: действие за отпусканием (`sub_4BD3E0`)"
    );

    // ...и вот отпускание над той же кнопкой закрывает окно.
    scene.debug_screen_release(cx, cy, 800, 600);
    assert!(
        scene.say_line().is_none(),
        "клик по `back` обязан закрывать реплику — до L1 кнопка была не там, где её рисовали"
    );
}

/// **Обратная половина:** нажал на кнопку, увёл
/// курсор, отпустил — действия НЕТ, и кнопка возвращается в `Normal`.
///
/// `{ДИЗ}` `sub_4BD5F0` (`0x4BD5F0`): уход курсора роняет состояние в `Normal`, а действие (слот
/// 48) выполняет только ветка отпускания в `sub_4BD3E0`, до которой в этом случае не доходит.
#[test]
fn a_press_released_off_the_button_does_nothing_at_all() {
    let Some(mut scene) =
        h_house("strigger e1 = context(h_house,0) : say(bartolomiu,bartolomiu_1_start).\n")
    else {
        return;
    };
    assert!(run_until_window(&mut scene, 20), "окно не открылось");
    let rect = scene
        .debug_screen_widget_rect("DialogScreen", "back", 800, 600)
        .expect("виджет `back`");
    let (cx, cy) = ((rect[0] + rect[2]) / 2, (rect[1] + rect[3]) / 2);
    assert!(scene.debug_screen_click(cx, cy, 800, 600));
    // Отпускание в стороне от кнопки — внутри рамки окна, но не на кнопке.
    scene.debug_screen_release(rect[0] - 40, cy, 800, 600);
    assert!(
        scene.say_line().is_some(),
        "отпускание мимо кнопки не выполняет её действия"
    );
    assert_eq!(
        scene.debug_screen_button_state("DialogScreen", "back"),
        Some(kdgame::logic::interface::ButtonState::Normal),
        "и кнопка возвращается в обычное состояние"
    );
}

/// Обратная половина того же: клик по левому верхнему углу экрана, где окно лежало ДО L1,
/// не закрывает ничего. Иначе тест выше прошёл бы и при экране, растянутом на весь кадр.
#[test]
fn a_click_where_the_window_used_to_sit_closes_nothing() {
    let Some(mut scene) =
        h_house("strigger e1 = context(h_house,0) : say(bartolomiu,bartolomiu_1_start).\n")
    else {
        return;
    };
    assert!(run_until_window(&mut scene, 20), "окно не открылось");
    scene.debug_screen_click(450, 275, 800, 600);
    assert!(
        scene.say_line().is_some(),
        "в 450,275 теперь фон окна, а не кнопка"
    );
    scene.debug_screen_click(5, 5, 800, 600);
    assert!(
        scene.say_line().is_some(),
        "угол экрана вне окна вообще: там больше нет ни рамки, ни кнопки"
    );
}

// 1в. L2/L2б: голос обрывается ровно при закрытии окна

/// Замер владельца по оригиналу: «звук после закрытия диалога прекращается
/// как будто с очень коротким фейдом».
///
/// `{ДИЗ}` `sub_45EBF0` кладёт дескриптор в поле окна `+0x64`, хвост `sub_45D720` после выхода из
/// вложенного цикла зовёт `Player::vt[2]` (`sub_48D110` — прямой `Stop`) и освобождает дескриптор.
#[test]
fn the_voice_is_held_while_the_window_is_up_and_dropped_when_it_closes() {
    let Some(mut scene) =
        h_house("strigger e1 = context(h_house,0) : say(bartolomiu,bartolomiu_1_start).\n")
    else {
        return;
    };
    assert!(run_until_window(&mut scene, 20), "окно не открылось");
    let held_sound = scene
        .debug_speech_held()
        .map(str::to_owned)
        .expect("у `bartolomiu_1_start` в locale.txt есть колонка sound -- дескриптор заведён");
    assert!(
        held_sound.starts_with("sounds/"),
        "дескриптор держит путь образца из locale.txt; получено {held_sound:?}"
    );

    // Окно висит -- голос продолжается: ни таймер, ни конец звука его не снимают.
    run_frames(&mut scene, 20);
    assert_eq!(
        scene.debug_speech_held().map(str::to_owned),
        Some(held_sound),
        "пока окно открыто, оригинал ничего не глушит"
    );

    press(&mut scene, KeyCode::Escape);
    run_frames(&mut scene, 5);
    assert_eq!(
        scene.debug_speech_held(),
        None,
        "закрытие окна обязано оборвать голос -- до L2б реплика доигрывала уже на другой карте"
    );
}

/// Вторая реплика обрывает первую: `sub_45EBF0` гасит `this[25]` ДО того, как записать новый
/// дескриптор. У порта это же делает первая строка `SoundBridge::speak`.
#[test]
fn a_second_line_replaces_the_voice_of_the_first() {
    let Some(mut scene) = h_house(
        "strigger e1 = context(h_house,0) : say(bartolomiu,bartolomiu_1_start).\n         strigger e2 = context(h_house,0) : say(bartolomiu,bartolomiu_1_success).\n",
    ) else {
        return;
    };
    assert!(run_until_window(&mut scene, 20), "первая реплика не пришла");
    let first = scene
        .debug_speech_held()
        .map(str::to_owned)
        .expect("первая реплика озвучена");
    press(&mut scene, KeyCode::Escape);
    assert!(
        run_until_window(&mut scene, 20),
        "вторая реплика не пришла -- сравнивать нечего"
    );
    let second = scene
        .debug_speech_held()
        .map(str::to_owned)
        .expect("вторая реплика заводит СВОЙ дескриптор");
    assert_ne!(
        second, first,
        "второй голос обязан заместить первый, а не доигрывать поверх него"
    );
}

// 1г. L8: реплика набирается по знакам, за строкой стоит курсор

/// Сверка владельца с оригиналом: «текст... в одну строку, с курсором-подчёркиванием `_` в конце».
/// `{ДАН}` `DialogScreen.txt`: у текстбокса `content` `textbox_mode=console` —
/// `TextBox::ConsoleStrategy`; `{ДИЗ}` `sub_487360` даёт ей скорость `0x41A00000` = 20 знаков/с и
/// заводит виджет `caret` со строкой `"_"` (`0x68903C`); печатает `sub_4885F0`.
#[test]
fn the_line_is_typed_out_character_by_character_with_a_caret_behind_it() {
    let Some(mut scene) =
        h_house("strigger e1 = context(h_house,0) : say(bartolomiu,bartolomiu_1_start).\n")
    else {
        return;
    };
    assert!(run_until_window(&mut scene, 20), "окно не открылось");
    let full = scene.say_line().expect("окно открыто").to_owned();
    assert!(
        full.chars().count() > 40,
        "реплика Бартоломью длинная -- иначе набор кончится за первый же кадр"
    );

    // Первые кадры: показана только ЧАСТЬ строки, и за ней курсор.
    run_frames(&mut scene, 2);
    let early = scene.say_visible_line().expect("окно открыто");
    assert!(
        early.ends_with('_'),
        "за набираемой строкой обязан стоять курсор: {early:?}"
    );
    assert!(
        early.chars().count() < full.chars().count(),
        "строка обязана появляться по знакам, а не целиком: {early:?}"
    );
    assert!(
        full.starts_with(early.trim_end_matches('_')),
        "показанное -- ПРЕФИКС реплики, а не что-то своё: {early:?}"
    );
    assert!(!scene.say_fully_typed(), "набор ещё идёт");

    // ...и через несколько секунд игрового времени она набрана целиком.
    for _ in 0..40 {
        if scene.say_fully_typed() {
            break;
        }
        run_frames(&mut scene, 10);
    }
    assert!(scene.say_fully_typed(), "набор обязан закончиться сам");
    let done = scene.say_visible_line().expect("окно открыто");
    assert!(
        done == format!("{full}_") || done == full,
        "по концу набора видна вся реплика (курсор мигает): {done:?}"
    );
}

// 2. Четыре клавиши оригинала — и только они

// 4. клик по окну реплики добивает печать, окно не закрывает

/// `{ДИЗ}` `sub_45F8C0` (+ сёстры 0x45F7E0/0x45F9A0): каждый кадр при нажатой ЛКМ (`dword_70DA54`)
/// форма спрашивает виджет под курсором (`vt+36` от `70DA40/70DA44`), и если это `content` -- или
/// вообще не виджет -- зовёт у текстбокса слот 59 (vt+236): дописать строку до конца.
#[test]
fn a_left_click_on_the_dialog_window_finishes_the_typing_and_keeps_it_open() {
    let Some(mut scene) =
        h_house("strigger e1 = context(h_house,0) : say(bartolomiu,bartolomiu_1_start).\n")
    else {
        return;
    };
    scene.debug_set_frame_size(1280, 720);
    assert!(run_until_window(&mut scene, 20), "окно не открылось");
    run_frames(&mut scene, 2);
    assert!(!scene.say_fully_typed(), "перед кликом набор ещё идёт");
    let full = scene.say_line().expect("окно открыто").to_owned();

    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    // Курсор в центр окна реплики: лист 800x600 стоит по центру 1280x720 (origin 240,60),
    // окно реплики 0,0,500,300 -> центр (490,210) устройства -- область текстбокса `content`.
    scene.on_event(UiEvent::MouseMove { x: 490, y: 210 }, &mut ctx);
    scene.on_event(
        UiEvent::MouseButton {
            button: UiMouseButton::Left,
            state: UiElementState::Pressed,
        },
        &mut ctx,
    );
    scene.on_event(
        UiEvent::MouseButton {
            button: UiMouseButton::Left,
            state: UiElementState::Released,
        },
        &mut ctx,
    );

    assert!(
        scene.say_fully_typed(),
        "клик по окну добивает печать: {:?}",
        scene.say_visible_line()
    );
    assert_eq!(
        scene.say_line(),
        Some(full.as_str()),
        "окно НЕ закрывается кликом по тексту"
    );
    assert_eq!(
        scene.current_screen(),
        Some("DialogScreen"),
        "экран реплики остаётся поднятым"
    );
}

/// `{ПСК}` `sub_45F6F0`: `Esc` (0x01), `Enter` (0x1C), `Пробел` (0x39), `NumEnter` (0x9C).
#[test]
fn each_of_the_four_original_keys_closes_the_window() {
    for code in [
        KeyCode::Escape,
        KeyCode::Enter,
        KeyCode::NumpadEnter,
        KeyCode::Space,
    ] {
        let Some(mut scene) =
            h_house("strigger e1 = context(h_house,0) : say(bartolomiu,bartolomiu_1_start).\n")
        else {
            return;
        };
        assert!(
            run_until_window(&mut scene, 20),
            "{code:?}: окно не открылось"
        );
        press(&mut scene, code);
        assert!(
            scene.say_line().is_none(),
            "{code:?} обязана закрывать реплику"
        );
    }
}

/// Клавиша НЕ из четвёрки под окном не делает ничего — ни закрытия, ни своего обычного действия.
#[test]
fn a_key_outside_the_four_neither_closes_the_window_nor_reaches_the_game() {
    let Some(mut scene) =
        h_house("strigger e1 = context(h_house,0) : say(bartolomiu,bartolomiu_1_start).\n")
    else {
        return;
    };
    assert!(run_until_window(&mut scene, 20));
    // `I` открывает инвентарь — единственная клавиша, которая это делает.
    press(&mut scene, KeyCode::KeyI);
    assert!(scene.say_line().is_some(), "реплика осталась на экране");
    assert_eq!(
        scene.current_screen(),
        Some("DialogScreen"),
        "инвентарь под открытой репликой не открывается"
    );
}

// 3. Съеденный `wait`

/// **`wait(3)` сразу за репликой обнуляется, если окно висело дольше трёх секунд.**
///
/// `{ДИЗ}` `sub_5C27D0` берёт `dt = now − this[+4]`, а `this[+4]` пишется ДО вызова `update` —
/// значит всё время показа окна попадает в `dt` следующего акта (`recon` §2.3).
#[test]
fn a_wait_right_after_a_line_is_eaten_by_the_time_the_player_spent_reading() {
    let Some(mut scene) = h_house(
        "counter after_wait = 0.\n\
         strigger e1 = context(h_house,0) : \
           say(bartolomiu,bartolomiu_1_start) & wait(3) & inc(after_wait).\n",
    ) else {
        return;
    };
    assert!(run_until_window(&mut scene, 20));

    // Игрок читает: 100 кадров по 50 мс = 5 секунд, больше трёх.
    run_frames(&mut scene, 100);
    assert_eq!(counter("after_wait"), Some(0));

    press(&mut scene, KeyCode::Enter);
    // Три кадра = 150 мс. Если бы время показа не попало в `dt`, `wait(3)` отсчитал бы честные
    // три секунды и счётчик остался бы на нуле ещё шестьдесят кадров.
    run_frames(&mut scene, 3);
    assert_eq!(
        counter("after_wait"),
        Some(1),
        "wait(3) обязан быть съеден пятью секундами чтения"
    );
}

/// Обратная сторона того же правила: если игрок закрыл окно БЫСТРО, `wait` отрабатывает остаток.
/// Иначе «съедание» превратилось бы в «wait после say не работает никогда».
#[test]
fn a_wait_after_a_quickly_closed_line_still_waits_out_the_remainder() {
    let Some(mut scene) = h_house(
        "counter after_wait = 0.\n\
         strigger e1 = context(h_house,0) : \
           say(bartolomiu,bartolomiu_1_start) & wait(3) & inc(after_wait).\n",
    ) else {
        return;
    };
    assert!(run_until_window(&mut scene, 20));
    // Один кадр чтения — 50 мс.
    run_frames(&mut scene, 1);
    press(&mut scene, KeyCode::Escape);
    run_frames(&mut scene, 10); // полсекунды
    assert_eq!(
        counter("after_wait"),
        Some(0),
        "трёхсекундная пауза ещё идёт"
    );
    run_frames(&mut scene, 60); // ещё три секунды
    assert_eq!(counter("after_wait"), Some(1), "и она кончается");
}

// 4. Молчаливые ветки оригинала

/// `{ПСК}` `sub_62FCD0`: сущность ищется по `sys_name` (`sub_5C6A50`), и если её на уровне нет —
/// не показывается НИЧЕГО, а акт всё равно готов (`+9 = 1` стоит без ветки).
#[test]
fn a_line_from_somebody_who_is_not_on_the_map_shows_nothing_and_ends_at_once() {
    let Some(mut scene) = h_house(
        "counter after_say = 0.\n\
         strigger e1 = context(h_house,0) : \
           say(nobody_of_that_name,bartolomiu_1_start) & inc(after_say).\n",
    ) else {
        return;
    };
    run_frames(&mut scene, 10);
    assert!(scene.say_line().is_none(), "окна нет");
    assert!(!held(), "и очередь никто не держит");
    assert_eq!(
        counter("after_say"),
        Some(1),
        "цепочка идёт дальше без паузы"
    );
}

/// Промах ключа локали ПОКАЗЫВАЕТСЯ игроку: `sub_5C5930` возвращает текст
/// `No such phrase: <key>`, и это единственный словарь порта, который печатает свои промахи.
#[test]
fn a_missing_phrase_key_is_shown_rather_than_swallowed() {
    let Some(mut scene) =
        h_house("strigger e1 = context(h_house,0) : say(bartolomiu,no_such_key_at_all).\n")
    else {
        return;
    };
    assert!(run_until_window(&mut scene, 20));
    let line = scene.say_line().expect("окно открыто").to_owned();
    assert!(
        line.contains("No such phrase: no_such_key_at_all"),
        "получено {line:?}"
    );
}

// 9. Длинная реплика листается стрелками окна

/// Событие ввода настоящим путём `on_event`.
fn send(scene: &mut GameScene, event: UiEvent) {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    scene.on_event(event, &mut ctx);
}

/// Мышь: сдвинуть курсор в `(x, y)`.
fn move_mouse(scene: &mut GameScene, x: i32, y: i32) {
    send(
        scene,
        UiEvent::CursorPosition {
            physical: (f64::from(x), f64::from(y)),
        },
    );
}

/// Левая кнопка: нажать или отпустить.
fn left(scene: &mut GameScene, state: UiElementState) {
    send(
        scene,
        UiEvent::MouseButton {
            button: UiMouseButton::Left,
            state,
        },
    );
}

/// `{ДИЗ}` `sub_45E930`: статики `up`/`down` окна реплики листают `content` строкой (`sub_487B60`, режимы 0/1; удержание повторяет шаг раз в 0.09 с). Реплика `helen_wily_3_start` (1083 знака) в рамку не влезает. Всё идёт настоящими событиями мыши, с ДРЕБЕЗГОМ: курсор сдвигается на пиксель между нажатием и отпусканием — без движения мыши тест слеп к тому, что кнопка вообще не работает.
#[test]
fn a_long_line_scrolls_with_the_dialog_arrows_and_stops_at_both_ends() {
    let Some(mut scene) =
        h_house("strigger e1 = context(h_house,0) : say(bartolomiu,helen_wily_3_start).\n")
    else {
        return;
    };
    scene.debug_set_frame_size(800, 600);
    assert!(run_until_window(&mut scene, 20), "окно не открылось");
    scene.debug_sync_screens();
    // ЛКМ по `content` дописывает строку до конца (`sub_45F6F0`), НЕ листая.
    let content = scene
        .debug_screen_widget_rect("DialogScreen", "content", 800, 600)
        .expect("`content` есть в DialogScreen.txt");
    let centre = |rect: [i32; 4]| ((rect[0] + rect[2]) / 2, (rect[1] + rect[3]) / 2);
    let (cx, cy) = centre(content);
    move_mouse(&mut scene, cx, cy);
    left(&mut scene, UiElementState::Pressed);
    left(&mut scene, UiElementState::Released);
    run_frames(&mut scene, 2);
    assert!(scene.say_fully_typed(), "реплика набралась целиком");
    scene.debug_sync_screens();
    assert_eq!(scene.debug_dialog_scroll_offset(), Some(0));

    let down = scene
        .debug_screen_widget_rect("DialogScreen", "down", 800, 600)
        .expect("`down` есть в DialogScreen.txt");
    let up = scene
        .debug_screen_widget_rect("DialogScreen", "up", 800, 600)
        .expect("`up` есть в DialogScreen.txt");
    let (dx, dy) = centre(down);
    let (ux, uy) = centre(up);

    // Вверх с самого начала — идти некуда.
    move_mouse(&mut scene, ux, uy);
    left(&mut scene, UiElementState::Pressed);
    left(&mut scene, UiElementState::Released);
    assert_eq!(scene.debug_dialog_scroll_offset(), Some(0));

    // Нажатие на `down` — ровно строка; дребезг курсора на пиксель до отпускания шага не добавляет.
    move_mouse(&mut scene, dx, dy);
    left(&mut scene, UiElementState::Pressed);
    move_mouse(&mut scene, dx + 1, dy + 1);
    left(&mut scene, UiElementState::Released);
    let one_line = scene.debug_dialog_scroll_offset().expect("окно открыто");
    assert!(
        one_line < 0,
        "текст уехал вверх на строку; получено {one_line}"
    );
    assert!(scene.say_line().is_some(), "стрелка не закрывает окно");
    run_frames(&mut scene, 10);
    assert_eq!(
        scene.debug_dialog_scroll_offset(),
        Some(one_line),
        "после отпускания шаги прекращаются"
    );

    // Удержание повторяет шаг (раз в 0.09 с) до конца текста и дальше не уходит.
    move_mouse(&mut scene, dx, dy);
    left(&mut scene, UiElementState::Pressed);
    run_frames(&mut scene, 6);
    let held = scene.debug_dialog_scroll_offset().expect("окно открыто");
    assert!(
        held < 2 * one_line,
        "удержание листает дальше одной строки: {held} против {one_line}"
    );
    run_frames(&mut scene, 400);
    left(&mut scene, UiElementState::Released);
    let bottom = scene.debug_dialog_scroll_offset().expect("окно открыто");
    run_frames(&mut scene, 20);
    assert_eq!(
        scene.debug_dialog_scroll_offset(),
        Some(bottom),
        "конец текста"
    );
    left(&mut scene, UiElementState::Pressed);
    left(&mut scene, UiElementState::Released);
    assert_eq!(
        scene.debug_dialog_scroll_offset(),
        Some(bottom),
        "дальше конца не идти"
    );

    // Обратно к началу стрелкой `up` с удержанием.
    move_mouse(&mut scene, ux, uy);
    left(&mut scene, UiElementState::Pressed);
    run_frames(&mut scene, 400);
    left(&mut scene, UiElementState::Released);
    assert_eq!(
        scene.debug_dialog_scroll_offset(),
        Some(0),
        "вернулись к началу"
    );

    // Колесо над `content` (`sub_4879E0`, без проверки `scrollrequire`): щелчок «на себя» листает вниз, «от себя» — к началу.
    move_mouse(&mut scene, cx, cy);
    send(
        &mut scene,
        UiEvent::Wheel(skin_ui::scene::UiWheelDelta::Lines(0.0, -1.0)),
    );
    let wheel_down = scene.debug_dialog_scroll_offset().expect("окно открыто");
    assert!(
        wheel_down < 0,
        "колесо на себя листает вниз; получено {wheel_down}"
    );
    send(
        &mut scene,
        UiEvent::Wheel(skin_ui::scene::UiWheelDelta::Lines(0.0, 1.0)),
    );
    assert_eq!(
        scene.debug_dialog_scroll_offset(),
        Some(0),
        "колесо от себя вернуло к началу"
    );
}

/// Стрелки окна реплики играют `static_sound_click` из `DialogScreen.txt` (`up` → `mw_scroll_down`, `down` → `mw_scroll_up`) ОДИН раз на нажатие (`{ДИЗ}` `sub_4BBF40`); удержание звука не повторяет, шаги листания идут молча.
#[test]
fn the_dialog_arrows_play_their_static_click_sound_once_per_press() {
    let Some(mut scene) =
        h_house("strigger e1 = context(h_house,0) : say(bartolomiu,helen_wily_3_start).\n")
    else {
        return;
    };
    scene.debug_set_frame_size(800, 600);
    assert!(run_until_window(&mut scene, 20), "окно не открылось");
    scene.debug_sync_screens();
    let centre = |rect: [i32; 4]| ((rect[0] + rect[2]) / 2, (rect[1] + rect[3]) / 2);
    let content = scene
        .debug_screen_widget_rect("DialogScreen", "content", 800, 600)
        .expect("`content` есть");
    let (cx, cy) = centre(content);
    move_mouse(&mut scene, cx, cy);
    left(&mut scene, UiElementState::Pressed);
    left(&mut scene, UiElementState::Released);
    run_frames(&mut scene, 2);
    scene.debug_sync_screens();

    let down = scene
        .debug_screen_widget_rect("DialogScreen", "down", 800, 600)
        .expect("`down` есть");
    let (dx, dy) = centre(down);
    let before = scene.debug_widget_sound_log().len();
    move_mouse(&mut scene, dx, dy);
    left(&mut scene, UiElementState::Pressed);
    run_frames(&mut scene, 8);
    left(&mut scene, UiElementState::Released);
    let log = scene.debug_widget_sound_log();
    let arrow = log[before..]
        .iter()
        .filter(|name| name.as_str() == "mw_scroll_up")
        .count();
    assert_eq!(
        arrow,
        1,
        "`down` играет mw_scroll_up один раз за нажатие, удержание не повторяет: {:?}",
        &log[before..]
    );
}
