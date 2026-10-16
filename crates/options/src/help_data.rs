//! Данные справки по настройкам (`docs/wiki/`): когда ключ подействует, подробности простыми словами, связи с другими ключами.
//!
//! Подпись, умолчание, диапазон, группа и «есть ли в оригинале» берутся из каталога ([`crate::catalog::OPTIONS`]); здесь только то, чего в нём нет. Сверка с кодом:
//! * «когда подействует» — те же сроки называет консольная `set` игры (`kdgame::level::scene::console`), она берёт их отсюда ([`Apply::console_text`]);
//! * тест `every_option_has_help` следит, чтобы у каждого ключа каталога была запись, а ссылки на другие ключи вели в каталог.

/// Когда правка ключа доходит до игры.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Apply {
    /// Сразу, пока игра идёт.
    Now,
    /// Со следующей загруженной карты.
    NextMap,
    /// Со следующего показа экрана загрузки.
    NextLoad,
    /// Со следующего перехода на другую карту.
    NextTransition,
    /// Только в новой игре.
    NewGame,
    /// После перезапуска игры.
    Restart,
}

impl Apply {
    /// Короткий ответ для справки.
    #[must_use]
    pub fn title(self) -> &'static str {
        match self {
            Apply::Now => "сразу",
            Apply::NextMap => "со следующей карты",
            Apply::NextLoad => "со следующей загрузки уровня",
            Apply::NextTransition => "со следующего перехода на другую карту",
            Apply::NewGame => "только в новой игре",
            Apply::Restart => "после перезапуска игры",
        }
    }

    /// Фраза, которой консольная `set` отвечает игроку (не менять без правки теста игры: ответы консоли закреплены тестами).
    #[must_use]
    pub fn console_text(self) -> &'static str {
        match self {
            Apply::Now => "действует сразу",
            Apply::NextMap => "действует со следующей карты",
            Apply::NextLoad => "действует со следующей загрузки",
            Apply::NextTransition => "действует со следующего перехода на карту",
            Apply::NewGame => "действует только в новой игре",
            Apply::Restart => "действует после перезапуска игры",
        }
    }
}

/// Справка по одному ключу.
#[derive(Clone, Copy, Debug)]
pub struct Help {
    pub key: &'static str,
    pub apply: Apply,
    /// Уточнение к сроку (пусто — нечего добавить).
    pub apply_note: &'static str,
    /// Что делает ключ простыми словами сверх короткой подсказки каталога (пусто — подсказки достаточно).
    pub details: &'static str,
    /// Связи: (другой ключ, как связаны).
    pub related: &'static [(&'static str, &'static str)],
}

const fn h(
    key: &'static str,
    apply: Apply,
    apply_note: &'static str,
    details: &'static str,
    related: &'static [(&'static str, &'static str)],
) -> Help {
    Help {
        key,
        apply,
        apply_note,
        details,
        related,
    }
}

use Apply::{NewGame, NextLoad, NextMap, NextTransition, Now, Restart};

const HIDDEN_NOTE: &str = "Выключено — камера не показывает тех, кого не видно.";

/// Все записи справки, по алфавиту ключей (как каталог).
pub const HELP: &[Help] = &[
    h("game.animaquality", NextMap, "", "При повороте на месте тела обновляются с небольшим случайным разбросом; чем выше качество, тем он меньше. На скорость не влияет.", &[("game.anispeed", "скорость анимации — другое: она ускоряет или замедляет движения")]),
    h("game.anispeed", Now, "Начатый шаг доигрывается со старой скоростью.", "Во сколько раз быстрее или медленнее движутся персонажи. Ходьба ускоряется вместе с анимацией.", &[("game.animaquality", "качество анимации — про ровность, не про скорость")]),
    h("game.camera_speed", Now, "", "Как быстро камера едет от края экрана или клавиш.", &[("system.input.sensitivity", "чувствительность мыши отвечает только за поворот камеры мышью, а не за её движение")]),
    h("game.dynamic_lights", Now, "Для новых следов и вспышек.", "Светлые пятна от вспышек и взрывов, которые тают, и плавное появление и исчезновение следов. Настоящих ламп в игре нет.", &[("game.marks_on_walls", "если следы на стенах выключены, нечему проявляться и таять")]),
    h("game.environment", NextMap, "", "Выключено — за краем карты пусто.", &[]),
    h("game.helper", Now, "Новая игра включает подсказки заново.", "Окна-подсказки для новичка в КДР 1.8: новая игра, игровой экран, журнал, первый враг. В ремастере и «Власти Закона» их нет.", &[]),
    h("game.hidden_movement.civilian_humans_traders.move", Now, "", HIDDEN_NOTE, &[("game.hidden_movement.civilian_humans_traders.shoot", "то же про стрельбу")]),
    h("game.hidden_movement.civilian_humans_traders.shoot", Now, "", HIDDEN_NOTE, &[("game.hidden_movement.civilian_humans_traders.move", "то же про движение")]),
    h("game.hidden_movement.civilian_vehicles.move", Now, "", HIDDEN_NOTE, &[("game.hidden_movement.civilian_vehicles.shoot", "то же про стрельбу")]),
    h("game.hidden_movement.civilian_vehicles.shoot", Now, "", HIDDEN_NOTE, &[("game.hidden_movement.civilian_vehicles.move", "то же про движение")]),
    h("game.hidden_movement.enemy_related.move", Now, "", "Эта галка решает и показ выстрелов врагов: так в оригинале.", &[("game.hidden_movement.enemy_related.shoot", "своей силы не имеет, повторяет эту галку")]),
    h("game.hidden_movement.enemy_related.shoot", Now, "Галка читается, но ничего не меняет.", "Ошибка оригинала, порт её повторяет: выстрелы врагов показываются по галке «Следить за движением: враги».", &[("game.hidden_movement.enemy_related.move", "именно она решает, показывать ли выстрелы врагов")]),
    h("game.hidden_movement.friend_related.move", Now, "", HIDDEN_NOTE, &[("game.hidden_movement.friend_related.shoot", "то же про стрельбу")]),
    h("game.hidden_movement.friend_related.shoot", Now, "", HIDDEN_NOTE, &[("game.hidden_movement.friend_related.move", "то же про движение")]),
    h("game.hidden_movement.neutral_related.move", Now, "", HIDDEN_NOTE, &[("game.hidden_movement.neutral_related.shoot", "то же про стрельбу")]),
    h("game.hidden_movement.neutral_related.shoot", Now, "", HIDDEN_NOTE, &[("game.hidden_movement.neutral_related.move", "то же про движение")]),
    h("game.mark_path", Now, "", "Пока боец идёт, на земле светится его маршрут.", &[("game.mark_wave_front", "подсветка доступной области — отдельная галка")]),
    h("game.mark_wave_front", Now, "", "Подсвечивает клетки, до которых боец дойдёт за оставшиеся очки хода.", &[("game.mark_path", "подсветка маршрута — отдельная галка")]),
    h("game.marks_on_walls", Now, "Для новых следов.", "Выключено — пули и взрывы не оставляют следов, кровь не пятнает землю.", &[("game.dynamic_lights", "отвечает за свечение и таяние следов")]),
    h("game.mod", Restart, "Выбирается на вкладке «Модификации».", "Папка модификации внутри `Mods/`. Пусто — обычная игра.", &[]),
    h("game.movies", Now, "Руками не правится.", "Какие ролики вы уже видели: в меню «Ролики» открыты только они.", &[]),
    h("game.sound.ambientvol", Now, "", "", &[]),
    h("game.sound.effectsvol", Now, "", "", &[]),
    h("game.sound.musicvol", Now, "", "", &[("system.sound.themes", "если музыкальные темы выключены, музыки нет, и громкость ничего не меняет")]),
    h("game.sound.voicesvol", Now, "", "", &[]),
    h("game.type", NewGame, "Начатая игра сохраняет свою сложность.", "Сложность новой игры.", &[]),
    h("port.console.enabled", Now, "", "Консоль сверху открывается клавишей «Открыть консоль» (по умолчанию ~). Без режима разработчика в ней работают только безопасные команды: справка, поиск, списки врагов, оружия и имплантов.", &[("port.debug.enabled", "режим разработчика открывает консоль сам и разрешает читерские команды")]),
    h("port.debug.enabled", Now, "Любой отладочный флаг запуска включает режим на этот запуск.", "Отладочные клавиши: читы, консоль, снимок сцены, осмотр клетки под курсором. Игроку не нужен.", &[("port.console.enabled", "консоль можно открыть и этим ключом, без остальных отладочных клавиш")]),
    h("port.loading.blur_background", NextLoad, "", "Поля вокруг картинки загрузки — её размытая копия, а не чёрные.", &[("port.loading.native_size", "поля появляются именно при родном размере"), ("port.menu.blur_brightness", "яркость размытия общая с меню")]),
    h("port.loading.native_size", NextLoad, "", "Картинка загрузки 1:1 по центру окна. Выключено — растягивается целым множителем.", &[("port.loading.blur_background", "чем заполнить поля вокруг")]),
    h("port.log.enabled", Restart, "Читается до старта игры.", "Каждый запуск пишет файл в папку `kdrport_logs/` рядом с игрой. Если игра сломалась, пришлите эту папку. На один запуск то же даёт флаг `-nolog`.", &[]),
    h("port.menu.blur_background", Now, "", "Поля вокруг главного меню — его размытая копия. Выключено — чёрные.", &[("port.menu.native_size", "поля появляются именно при родном размере"), ("port.menu.blur_brightness", "яркость размытого фона")]),
    h("port.menu.blur_brightness", Now, "Работает, пока размытие включено.", "100 — яркость самой картинки, 20 — совсем тёмный фон.", &[("port.menu.blur_background", "размытие меню"), ("port.loading.blur_background", "размытие экрана загрузки")]),
    h("port.menu.native_size", Now, "", "Меню 1:1 по центру окна: мельче, но без ступенек. Выключено — растягивается целым множителем.", &[("port.menu.blur_background", "чем заполнить поля вокруг")]),
    h("port.overlay.fps_shown", Now, "Руками не правится: его переключает клавиша.", "", &[("port.yolo.fps_counter", "без этой галки клавиша мертва и счётчика нет")]),
    h("port.overlay.stats_shown", Now, "Руками не правится: его переключает клавиша.", "", &[("port.yolo.game_stats", "без этой галки клавиша мертва и статистики нет")]),
    h("port.sound.hover_fallback", Now, "", "Часть кнопок в оригинале молчит при наведении; с галкой они щёлкают, как кнопки журнала.", &[]),
    h("port.ui.scale", Now, "", "Размер панелей, значков и окон на карте. Только целый множитель, чтобы картинка не мылилась. Главное меню от ключа не зависит.", &[("port.window.width", "авто-режим смотрит на размер окна"), ("port.window.height", "авто-режим смотрит на размер окна")]),
    h("port.window.height", Restart, "Окно игры можно потянуть мышью — размер запомнится, если включён `port.window.remember_size`.", "0 — по экрану. На весь экран это размер картинки, растянутой до экрана: меньше — быстрее.", &[("port.window.mode", "от режима зависит, окно это или картинка"), ("port.window.width", "ширина"), ("port.window.remember_size", "запоминание размера")]),
    h("port.window.maximized", Restart, "Только в режиме «Окно».", "Окно сразу на весь рабочий стол, с рамкой и заголовком.", &[("port.window.mode", "в полноэкранных режимах ключ не нужен")]),
    h("port.window.mode", Restart, "Флаг `-fs` или `-windowed` выбирает режим на один запуск.", "", &[("port.window.width", "размер окна или картинки"), ("port.window.height", "размер окна или картинки"), ("port.window.maximized", "развёрнутое окно")]),
    h("port.window.remember_size", Now, "Записывается при выходе из игры.", "Растянутое мышью окно запоминает размер в `port.window.width` и `port.window.height`.", &[("port.window.width", "куда записывается ширина"), ("port.window.height", "куда записывается высота")]),
    h("port.window.width", Restart, "Окно игры можно потянуть мышью — размер запомнится, если включён `port.window.remember_size`.", "0 — по экрану. В окне это размер окна, на весь экран — размер картинки.", &[("port.window.mode", "от режима зависит, окно это или картинка"), ("port.window.height", "высота"), ("port.window.remember_size", "запоминание размера")]),
    h("port.yolo.big_squad", Now, "", "В отряд можно набрать всех героев игры. Клетки выхода дорисовываются, значки сверх шести идут во втором столбике.", &[]),
    h("port.yolo.carry_transport", NextTransition, "", "Машина или робот, где ехал боец, переезжает с отрядом на новую карту и встаёт у входа. В оригинале техника при переходе пропадает.", &[]),
    h("port.yolo.concurrent_orders", Now, "", "Пока один боец идёт, можно выбрать другого и сразу приказать ему идти или стрелять. Чужие пути второй боец обходит, на одну клетку двое не встают. Камера смотрит на последний приказ. Конец хода ждёт, пока все дойдут. Если в пути начался бой, идущие останавливаются на ближайшей клетке. Остальные действия (дверь, лечение, бросок, посадка) по-прежнему ждут конца всех движений.", &[]),
    h("port.yolo.enabled", Now, "", "Главный выключатель разделов «Тактика» и «Затеи YOLO». Разделы «Вид», «Звук», «Отладка и журнал» и «Консоль» от него не зависят.", &[]),
    h("port.yolo.fps_counter", Now, "Показ включается и выключается клавишей «Счётчик кадров» (по умолчанию U); игра помнит, был ли он показан.", "Справа на экране, посередине по высоте, полупрозрачным белым текстом: сколько кадров в секунду рисует игра. Щелчкам не мешает. Клавишу можно сменить в «Управлении», раздел «Добавки порта».", &[("port.yolo.game_stats", "строка кадров стоит над статистикой, если показаны обе")]),
    h("port.yolo.game_stats", Now, "Показ включается и выключается клавишей «Статистика игры» (по умолчанию P); игра помнит, был ли он показан.", "Справа на экране: сколько врагов убил ваш отряд за всю игру — всего, по фракциям, по видам (люди, роботы, техника) и по персонажам (именные по имени, остальные «Полицейский x12»), и сколько заданий из журнала выполнено и провалено. Засчитываются убийства бойцами отряда, напарниками и вашей техникой; чужие перестрелки, смерти по сценарию и ваши собственные погибшие не считаются. Счёт идёт всегда, даже когда галка выключена, хранится в сохранении и переходит с карты на карту. Старые сохранения и сохранения оригинальной игры начинают счёт с нуля.", &[]),
    h("port.yolo.implant_extraction", Now, "", "Вынуть имплант можно только после вопроса. Бонус пропадает, боец до конца хода не действует, потом три хода характеристика ниже обычной: на весь бонус, на две трети, на треть. Вне боя штраф спадает каждые 10 секунд. Вынутый имплант уничтожается.", &[]),
    h("port.yolo.music_no_heavy", Now, "Тема пересчитывается раз в несколько секунд.", "Вместо третьей, самой тяжёлой темы боя играет вторая.", &[("port.yolo.music_peace_only", "перекрывает этот ключ"), ("system.sound.themes", "без музыкальных тем музыки нет вовсе")]),
    h("port.yolo.music_peace_only", Now, "Тема пересчитывается раз в несколько секунд.", "Боевая музыка не включается, сколько бы врагов ни было видно.", &[("port.yolo.music_no_heavy", "этот ключ его перекрывает"), ("system.sound.themes", "без музыкальных тем музыки нет вовсе")]),
    h("port.yolo.pathfinding", Now, "", "«Как в оригинале» — родной способ игры. «A*» и «Меньше поворотов» дают путь той же длины и цены, но другой формы; «Меньше поворотов» старается идти прямо.", &[]),
    h("port.yolo.push_ally", Now, "", "Зажмите «Подвинуть» (по умолчанию D) и щёлкните по своему бойцу или мирному персонажу рядом с выбранным — он шагнёт на соседнюю свободную клетку. В бою шаг стоит очков обоим. Врагов двигать нельзя.", &[]),
    h("port.yolo.run_accuracy_penalty", Now, "Со следующей пробежки.", "После бега точность падает на единицу за каждую клетку после первой и возвращается в начале хода, до 20 за ход. Ползунок меняет это падение: 100 — как в оригинале, 0 — без потери, 200–300 — сильнее и дольше. Шаг точность не сбивает, противники за бег не штрафуются.", &[]),
    h("port.yolo.script_doors_no_wait", Now, "", "Двери, которые сюжет открывает сам (например, при каждом заходе в Чайна-таун двери в доме Тоши или дверь на третьем ходу), в оригинале открываются по одной, и всё это время отряд не слушается клавиш и щелчков: до 10 секунд и больше. С галкой створка едет так же, но управление не ждёт. В сценках двери по-прежнему ждут.", &[("port.yolo.enabled", "без него галка не действует")]),
    h("port.yolo.undo_move", Now, "", "«Отменить ход» (по умолчанию Ctrl+Z) возвращает бойца на место до приказа идти и отдаёт очки, пока не было выстрела, двери, подбора, замеченного врага и другого необратимого.", &[]),
    h("port.yolo.voice_command_chance", Now, "", "", &[("port.yolo.voice_one_at_a_time", "арбитраж реплик")]),
    h("port.yolo.voice_lazy_npc_chance", Now, "", "", &[("port.yolo.voice_lazy_player_chance", "то же для отряда")]),
    h("port.yolo.voice_lazy_player_chance", Now, "", "", &[("port.yolo.voice_lazy_npc_chance", "то же для NPC")]),
    h("port.yolo.voice_miss_chance", Now, "", "", &[]),
    h("port.yolo.voice_one_at_a_time", Now, "", "", &[]),
    h("system.input.sensitivity", Now, "Во внутриигровом окне — после «ОК».", "Скорость поворота камеры мышью (вид из глаз, свободный осмотр). Курсор ведёт система, движение камеры — «Скорость камеры».", &[("game.camera_speed", "скорость движения камеры")]),
    h("system.sound.themes", Now, "", "", &[("game.sound.musicvol", "громкость музыки"), ("port.yolo.music_no_heavy", "затея YOLO про музыку"), ("port.yolo.music_peace_only", "затея YOLO про музыку")]),
    h("system.video.effectsquality", NextMap, "Во внутриигровом окне — после «ОК»: карта перестраивается.", "Меньше — меньше частиц у дыма, взрывов и следов. Снижайте, если игра тормозит.", &[]),
    h("system.video.gamma", Now, "", "Больше — светлее.", &[]),
    h("system.video.lightmaps", NextMap, "", "Запечённые свет и тени на картах. Выключено — карты плоские, игра чуть легче.", &[]),
    h("system.video.reflection", NextMap, "", "Выключено — поверхности без отражений.", &[]),
    h("system.video.shadowquality", NextMap, "", "0 — теней нет, 1 — пятно под персонажем, 2–6 — тень по форме тела (6 — чётче всего).", &[("system.video.shadowrate", "как часто тень пересчитывается")]),
    h("system.video.shadowrate", NextMap, "В настройках оригинала этого ползунка нет.", "Через сколько секунд тень пересчитывается: меньше — плавнее, но дороже.", &[("system.video.shadowquality", "качество теней")]),
];

/// Ключи, которые показывает внутриигровое окно настроек (его «ОК» пишет их в реестр и в файл): 25 ключей оригинала (`kdgame::logic::ui::options`).
pub const IN_GAME_WINDOW_KEYS: &[&str] = &[
    "game.anispeed",
    "game.camera_speed",
    "game.dynamic_lights",
    "game.environment",
    "game.hidden_movement.civilian_humans_traders.move",
    "game.hidden_movement.civilian_humans_traders.shoot",
    "game.hidden_movement.civilian_vehicles.move",
    "game.hidden_movement.civilian_vehicles.shoot",
    "game.hidden_movement.enemy_related.move",
    "game.hidden_movement.enemy_related.shoot",
    "game.hidden_movement.friend_related.move",
    "game.hidden_movement.friend_related.shoot",
    "game.hidden_movement.neutral_related.move",
    "game.hidden_movement.neutral_related.shoot",
    "game.mark_path",
    "game.mark_wave_front",
    "game.marks_on_walls",
    "game.sound.ambientvol",
    "game.sound.effectsvol",
    "game.sound.musicvol",
    "game.sound.voicesvol",
    "system.input.sensitivity",
    "system.video.effectsquality",
    "system.video.gamma",
    "system.video.shadowquality",
];

/// Справка по ключу.
#[must_use]
pub fn help(key: &str) -> Option<&'static Help> {
    HELP.iter().find(|entry| entry.key == key)
}
