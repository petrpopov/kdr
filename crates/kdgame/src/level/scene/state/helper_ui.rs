/// «Помощник»: открытое окно-подсказка, очередь ожидающих и защёлка F1 (`docs/spec-b3a-helper.md`).
#[derive(Default)]
pub(in crate::level::scene) struct HelperUi {
    /// Открытое окно `HelperScreen` — модальный слой над всем (в оригинале вложенный цикл `sub_4BA970`).
    pub(in crate::level::scene) window: Option<HelperWindow>,
    /// Окна, которым пора показаться, но предыдущее ещё открыто: показываются по одному (две строки `new_hero` — два окна подряд).
    pub(in crate::level::scene) queue: std::collections::VecDeque<crate::logic::helper::Show>,
    /// F1 отпущена с прошлого кадра ≙ `byte_6CAB8B` (массив отпусканий `0x6CAB50` + DIK `0x3B`), который менеджер читает каждый тик (`sub_50B130`).
    pub(in crate::level::scene) f1: bool,
    /// Форма, в которой игра стояла на прошлом кадре: смена — событие 11 «вход в форму». `None` — кадров уровня ещё не было.
    pub(in crate::level::scene) form: Option<crate::level::scene::ui::HelperForm>,
    /// Остаток колеса, не добравший до шага строки (`sub_4879E0`).
    pub(in crate::level::scene) wheel_carry: f32,
    /// Левая кнопка нажата над `ok` / над галкой: действует отпускание над тем же виджетом.
    pub(in crate::level::scene) pressed_widget: Option<String>,
    /// Было ли непрочитанное в журнале на прошлом кадре: фронт «нет → есть» — «новый квест» (кнопка журнала начинает мигать, текст `new_quest`). `None` — первый кадр.
    pub(in crate::level::scene) unread_before: Option<bool>,
}

/// Окно подсказки: лист `HelperScreen.txt` со сдвигом, картинка и галки.
pub(in crate::level::scene) struct HelperWindow {
    /// Лист `Scripts/Interface/HelperScreen.txt`.
    pub(in crate::level::scene) screen: crate::logic::interface::Screen,
    /// Сдвиг листа: окно по центру холста.
    pub(in crate::level::scene) offset: (i32, i32),
    /// Картинка `Pictures/Interface/HelperScreen/Images/<image>.tga` — по центру `image_place`.
    pub(in crate::level::scene) image: Option<String>,
    /// Какой помощник показан.
    pub(in crate::level::scene) show: crate::logic::helper::Show,
    /// Состояние двух галок.
    pub(in crate::level::scene) checks: crate::logic::helper::WindowChecks,
}
