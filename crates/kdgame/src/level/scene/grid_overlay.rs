//! Слои оверлея сетки: путь, волна, метки, якорный оверлей, маршрут под курсором.

use crate::level::scene::*;

impl GameScene {
    /// Гекс, от которого строятся слои `front`/`path` [`Self::grid_overlay_layers`]: гекс [`World::selected`], когда что-то выбрано («оверлей от выделенного»), иначе [`Self::squad_anchor_hex`] — сессия без выбора сохраняет прежний предпросмотр.
    #[must_use]
    pub(in crate::level::scene) fn overlay_anchor_hex(&self) -> Option<usize> {
        self.selected_hex().or_else(|| self.squad_anchor_hex())
    }

    /// [`PopulationPlacement::movement`](crate::logic::placement::PopulationPlacement::movement) ЯКОРЯ оверлея — `None`, когда якоря нет вовсе ИЛИ у стоящего на нём тела снимка не было (нет `unit_inv.txt`, либо якорь `tech.txt`/торговец). Читает [`Self::cursor_route_cost`].
    /// Быстрый путь: если [`GridOverlay::anchored`] уже закэширован для ЭТОГО якоря, [`AnchoredOverlay::anchor_index`] берётся прямо с него — без выделений (поле объясняет, зачем: свежее выделение [`Self::occupancy_by_hex`] на каждый `cursor_route_cost` — то двойное выделение, которого [`Self::grid_overlay_layers`] избегает для `front`).
    /// Медленный путь: разовый [`Self::occupancy_by_hex`], когда свежего кэша ещё нет (зов до первого [`Self::grid_overlay_layers`] для этого якоря — тесты и вызывающий, которому нужна лишь статистика якоря).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub(in crate::level::scene) fn overlay_anchor_movement(
        &self,
    ) -> Option<&crate::logic::movepoints::CharacterMovement> {
        let index = self.overlay_anchor_index()?;
        self.try_body(index)
            .and_then(|placement| placement.movement.as_ref())
    }

    /// Какое тело держит гекс якоря оверлея — единый поиск для [`Self::overlay_anchor_movement`] и читателей живых ОД ниже, с тем же делением быстрый путь по кэшу / [`Self::occupancy_by_hex`].
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub(in crate::level::scene) fn overlay_anchor_index(&self) -> Option<usize> {
        let hex = self.overlay_anchor_hex()?;
        if let Some(cached) = self.overlay.cached_anchor_index(hex) {
            return cached;
        }
        let occupancy = self.occupancy_by_hex();
        let index = occupancy.get(hex).copied().flatten()?;
        usize::try_from(index).ok()
    }

    /// ЖИВОЙ баланс ОД якоря ([`PopulationPlacement::current_mp`](crate::logic::placement::PopulationPlacement::current_mp)) — по нему цену считает каждый потребитель ОД сцены, а не по снимку начала хода.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub(in crate::level::scene) fn overlay_anchor_current_mp(&self) -> Option<i32> {
        self.try_body(self.overlay_anchor_index()?)
            .and_then(|placement| placement.current_mp)
    }

    /// Лимит хода в гексах того, кто стоит на якоре оверлея, — см. [`GridOverlay::budget_hexes`].
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub(in crate::level::scene) fn overlay_anchor_budget_hexes(&self) -> u32 {
        let anchor = self
            .overlay_anchor_index()
            .and_then(|index| self.try_body(index));
        GridOverlay::budget_hexes(anchor, self.world.combat.current)
    }

    /// Гекс [`World::selected`] или `None`, когда ничего не выбрано (или номер тела освободился — `disappear` его освобождает, поэтому это остаётся поиском, а не предположением).
    #[must_use]
    pub(in crate::level::scene) fn selected_hex(&self) -> Option<usize> {
        self.world
            .selected
            .and_then(|index| self.try_body(index))
            .map(|placement| placement.hex)
    }

    /// Гекс, который сообщает [`CursorState::pick`], или `None`, когда курсор не над гексом (над телом, над ничем, [`CameraRig::tactical_cursor`] выключен с устаревшим/пустым пиком, пик ещё не считался): гекс и сущность взаимоисключающи ([`crate::logic::pick::Pick::hex`]) — `None` и при наведении на реальное тело.
    /// Читает то, что [`CursorState::pick`] держит СЕЙЧАС, а не выводит из состояния [`CameraRig::tactical_cursor`]: [`Self::debug_set_cursor_hex`] пишет [`CursorState::pick`] напрямую, минуя экранную проекцию [`Self::update_cursor_pick`], поэтому может вернуть `Some` и при `tactical_cursor == false` — на этом стоит хук `cursor=HEX` в `examples/shoot.rs` (предпросмотр маршрута без окна, мыши и тактического режима).
    #[must_use]
    pub(in crate::level::scene) fn cursor_target_hex(&self) -> Option<usize> {
        self.cursor.pick.as_ref().and_then(Pick::hex)
    }

    /// Четыре слоя оверлея гексов для сетки/отряда/выбора/курсора. `&mut self`: ведёт
    /// `GridOverlay::anchored`. Зовётся без [`Self::render`]/`KeyG`. Сборка слоёв — `GridOverlay::layers`;
    /// здесь только входы, которые знает одна сцена (форма, идущий маршрут, якорь, гекс под курсором).
    #[must_use]
    pub fn grid_overlay_layers(&mut self) -> GridOverlayLayers {
        let game_form = self.ui.forms.current() == crate::logic::hidden_movement_screen::Form::Game;
        let inputs = OverlayInputs {
            game_form,
            walking_route: if game_form {
                self.moving_route_hexes()
            } else {
                Vec::new()
            },
            anchor_hex: if game_form {
                self.overlay_anchor_hex()
            } else {
                None
            },
            cursor_hex: self.cursor_target_hex(),
            open_exits: self.open_exit_slots(),
        };
        self.overlay.layers(&self.world, &inputs)
    }

    /// ЦЕНА ОД (или нехватка) маршрута, который сейчас предпросматривает слой `path` [`Self::grid_overlay_layers`] — `logic::movepoints::route_cost`, по снимку `Self::overlay_anchor_movement` (`mp_per_hex`/`turn_start_mp`/`overloaded`) и числу шагов ЗАКЭШИРОВАННОГО [`PassField`] до `Self::cursor_target_hex` (то же поле, по которому `path` спускается, не пересчитывается).
    /// `current_mp` — ЖИВОЙ баланс якоря ([`PopulationPlacement::current_mp`](crate::logic::placement::PopulationPlacement::current_mp)), не снимок начала хода: красная НЕХВАТКА (`sub_572470`, отрицательное число) должна расти по мере трат тела, иначе недоступный уже маршрут ценился бы доступным.
    /// `None`: нет якоря оверлея, у тела якоря нет снимка движения (`Self::overlay_anchor_movement`), [`Self::grid_overlay_layers`] для этого якоря ещё не звался (нет `GridOverlay::anchored`, откуда взять шаги), либо курсор над гексом, до которого поле не достаёт. Учёт ОД — `CombatMode::current`: вне боя `sub_572470` показывает полную цену и нехватку не считает.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn cursor_route_cost(&self) -> Option<i32> {
        let current_mp = self.overlay_anchor_current_mp().unwrap_or(0);
        let movement = self.overlay_anchor_movement()?;
        let target = self
            .cursor_target_hex()
            .filter(|&hex| self.overlay.route_hexes(hex).is_some())?;
        let hexes = self.overlay.route_hexes(target)?;
        Some(movepoints::route_cost(
            hexes,
            movement.mp_per_hex,
            current_mp,
            self.world.combat.current,
            movement.overloaded,
        ))
    }
}

/// Что сцена сообщает [`GridOverlay::layers`]: то, что живёт вне [`World`] (форма экрана, идущая ходьба, курсор) или считается от отряда.
pub(in crate::level::scene) struct OverlayInputs {
    /// Текущая форма — игровая (не `HMForm` хода компьютера).
    pub(in crate::level::scene) game_form: bool,
    /// Гексы маршрута идущих тел ([`GameScene::moving_route_hexes`]); пуст вне игровой формы.
    pub(in crate::level::scene) walking_route: Vec<usize>,
    /// Гекс якоря оверлея ([`GameScene::overlay_anchor_hex`]); `None` вне игровой формы.
    pub(in crate::level::scene) anchor_hex: Option<usize>,
    /// Гекс под курсором ([`GameScene::cursor_target_hex`]).
    pub(in crate::level::scene) cursor_hex: Option<usize>,
    /// Слоты выходов, открытых сейчас ([`GameScene::open_exit_slots`]): слой `joint` рисует только их.
    pub(in crate::level::scene) open_exits: Vec<u8>,
}

/// Ключ кэша [`GridOverlay::cache`]: пересчёт [`GameScene::grid_overlay_layers`] (волна по всей сетке) нужен, лишь когда реально меняется один из входов, а не на каждый вызов render при видимом оверлее. Именованная структура с запасом на рост, а не голый `Option<usize>`.
/// Поля `limit` по-прежнему нет, хотя ОД стали живым балансом: лимит — живое число, которое один якорь НЕ определяет, но ключ по нему оказался неверным исправлением: флуд `O(grid)`, пересчёт на каждое тиканье баланса стоил 87.2 мс против 15.1 мс на `radar`.
/// Поэтому каждый производитель смены лимита сбрасывает кэш ЯВНО — [`GameScene::invalidate_move_range`] из [`GameScene::set_gait`]/[`GameScene::set_stance`] и парные строки на границах ходьбы/поворота; поле `limit` здесь вернуло бы эту цену, а не починило устаревание. Инвариант: «каждая запись баланса или цены гекса сопровождается явным сбросом» — `tests/logic_stance.rs::crouching_shrinks_the_highlighted_move_range`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::level::scene) struct GridOverlayKey {
    /// [`GameScene::overlay_anchor_hex`] на момент последнего расчёта [`GridOverlay::cache`] — выбранное тело, если есть, иначе [`GameScene::squad_anchor_hex`].
    pub(in crate::level::scene) anchor: Option<usize>,
    /// [`GameScene::cursor_target_hex`] на тот момент — гекс, К которому идёт предпросмотр порта ([`GridOverlay::path_preview`]); `None`, когда курсор не над гексом (тело, ничто, `Self::tactical_cursor` выключен): предпросмотр откатывается к форме «дальнейший достижимый гекс».
    /// В ключе и при выключенном предпросмотре (по умолчанию): сравнение одного `Option<usize>` за кадр дёшево, а ключ, меняющий форму с отладочной опцией, — условное кэширование, прячущее устаревание.
    pub(in crate::level::scene) cursor: Option<usize>,
    /// Идущее тело и сколько гексов его маршрута уже пройдено — `(index, hexes_traveled)`, `None`, когда никто не идёт. Это заставляет слой 0 СЖИМАТЬСЯ на экране: оригинал перезаполняет его раз на шаг (слот 2, {ДИЗ} `0x5C032D`/`0x5C033D`), а ключ без поля посчитал бы маршрут один раз у приказа и серые гексы под телом горели бы до конца ходьбы.
    pub(in crate::level::scene) walk: Option<(usize, u32)>,
}

/// Часть работы [`GameScene::grid_overlay_layers`], зависящая ТОЛЬКО от [`GameScene::overlay_anchor_hex`] (и сетки/занятости), кэшируемая отдельно от `path`: наведение на НОВЫЙ гекс меняет лишь `path`, а без разделения каждое движение мыши пересчитывало `CrossingPoints::from_grid` (полный проход по сетке),
/// [`GameScene::occupancy_by_hex`] (выделение размером с сетку), весь флуд [`PassField::compute`] и проход [`PassField::border`] — несколько полных проходов в секунду при простом перетаскивании мыши по уровню. [`GridOverlay::anchored`] держит последний построенный; перестраивает его только промах кэша (сменился якорь).
/// `path` дёшев (`PassField::path_to`: `O(длина маршрута)`, спуск по УЖЕ заполненному полю) и пересчитывается на каждый вызов прямо с `self.field`.
pub(in crate::level::scene) struct AnchoredOverlay {
    /// [`GameScene::overlay_anchor_hex`], для которого построено: расхождение — сигнал инвалидации этого кэша, как [`GridOverlayKey::anchor`], но БЕЗ `cursor` (ради которого разделение и делалось: не инвалидировать эту половину).
    pub(in crate::level::scene) anchor: usize,
    /// Законченный флуд — хранится, а не только выходы `front`/`path`, чтобы [`PassField::path_to`] спускался по нему заново на каждый вызов без [`PassField::compute`].
    pub(in crate::level::scene) field: PassField,
    pub(in crate::level::scene) front: Vec<[f32; 3]>,
    /// Все гексы точек перехода уровня — только из сетки, пересчитываются вместе с `front`, а не получают свой ключ: на загруженном уровне [`CrossingPoints::from_grid`] не меняется; ключ по [`Self::anchor`] ничего не стоит (инвалидируется не чаще `front`) и избавляет от ТРЕТЬЕЙ формы кэша ради такой дешёвой величины.
    pub(in crate::level::scene) joint: Vec<[f32; 3]>,
    /// Какое тело занимает [`Self::anchor`], разрешённое ОДИН раз вместе с `front`/`joint` (переиспользуя тот же `occupancy`, что ветка промаха уже построила для `occupant_lookup`), чтобы [`GameScene::overlay_anchor_movement`] — а значит [`GameScene::cursor_route_cost`], горячий путь покадрового HUD — не платил свежим выделением [`GameScene::occupancy_by_hex`] размером с сетку на каждый вызов.
    /// Хранится ИНДЕКС, а не клон снимка `movement`: ОД — живой баланс ([`PopulationPlacement::current_mp`](crate::logic::placement::PopulationPlacement::current_mp)), клон на момент наполнения кэша был бы тем самым устаревшим снимком; чтение через индекс — один проверяемый индекс `Vec`, с телом не расходится.
    pub(in crate::level::scene) anchor_index: Option<usize>,
}

/// Фиксированный ЗАПАСНОЙ лимит хода отладочных слоёв `front_grid`/`path_grid`, в гексах — только когда настоящего [`crate::logic::movepoints::CharacterMovement`] нет (`Self::overlay_anchor_movement`: нет `unit_inv.txt` или якорь не тело `people.txt`); при наличии снимка движения якоря берётся настоящий `MP / mp_per_hex` ([`crate::logic::movepoints::hex_budget`], [`GameScene::grid_overlay_layers`]).
/// Выбран, чтобы `front_grid` был виден на типичном уровне и не накрывал всю карту, когда настоящего числа нет — не замеренное значение.
pub(in crate::level::scene) const GRID_OVERLAY_DEBUG_MOVE_LIMIT_HEXES: u32 = 6;
