//! Интерфейс: значки HUD, картинки и шрифты.

use crate::level::scene::*;

impl GameScene {
    /// The weapon icon `sub_466B30` builds a path for is chosen at RUN TIME, so it cannot be in the
    /// load-time census: this pulls one in the first time a body holds that weapon.
    pub(in crate::level::scene) fn load_hud_icons(&mut self, state: &crate::level::hud::HudState) {
        let Some(stem) = state
            .selected
            .as_ref()
            .and_then(|body| body.weapon_icon.as_deref())
        else {
            return;
        };
        let logical = format!("{}{stem}.tga", crate::level::hud::ICON_PREFIX);
        self.ensure_picture(&logical);
    }

    #[must_use]
    pub(in crate::level::scene) fn icon_frame(
        &self,
        width: i32,
        height: i32,
    ) -> crate::level::enemy_icons::IconFrame {
        use crate::level::enemy_icons as icons;
        let Some(hud) = self.hud.as_ref() else {
            return icons::IconFrame::default();
        };
        let size = icons::ICON_SIZE;
        // ⛔ **Критерий «враг» — ТАБЛИЦА ОТНОШЕНИЙ, а не колонка `team`** (правка 2026-08-29).
        // `sub_56C300` спрашивает `EnemyDetector` (`sub_576080`, карты из
        // `Scripts/Logic/alignment.txt`), и порт уже умеет ровно этот вопрос —
        // [`Self::is_hostile_to_player`], снятый с `sub_576A80` дизассемблером.
        //
        // Здесь до сих пор стояло собственное изобретение порта `side_of_team == Enemy`, про
        // которое в доке `is_hostile_to_player` прямо написано, что оно расходится с оригиналом
        // на 101 расстановке из 3983. Замер владельца на живой игре: `Ctrl`+цифра возила камеру
        // к Джобу и к прочим НЕ врагам — и правда, в `Scripts/Spawn/china_town.txt` у `job`
        // стоит `team="enemy"`, хотя игрок берёт его в отряд.
        let hostile: HashSet<usize> = self
            .bodies()
            .map(|(index, _)| index)
            .filter(|index| self.is_hostile_to_player(*index))
            .collect();
        // Фильтр враждебности уходит ВНУТРЬ, а не применяется к ответу: `visible_targets`'s own
        // doc -- трассировка треугольниками стоит дороже всего на этом пути, и просеивать после
        // неё значит платить за каждого мирного на карте.
        let mut seen_by_squad: HashSet<usize> = HashSet::new();
        if !hostile.is_empty() {
            for (index, _) in self
                .bodies()
                .filter(|(_, placement)| placement.team == squad::PLAYER_TEAM)
            {
                if let Some(targets) =
                    self.visible_bodies_matching(index, |other| hostile.contains(&other))
                {
                    seen_by_squad.extend(targets);
                }
            }
        }
        let seen_by_selected: HashSet<usize> = self
            .selected
            .filter(|_| !seen_by_squad.is_empty())
            .and_then(|index| {
                self.visible_bodies_matching(index, |other| seen_by_squad.contains(&other))
            })
            .map(|list| list.into_iter().collect())
            .unwrap_or_default();
        let enemies: Vec<icons::EnemyEntry> = {
            // список-СОСТОЯНИЕ ([`Self::enemy_icon_roster`], ≙ форма +148):
            // порядок = порядок замечания (`sub_464BE0` дописывает в конец, номер на
            // значке — порядковый), значок держится без текущей видимости — значение
            // ячейки ([ДИЗ sub_585720]) «виден сейчас» не спрашивает. «Виден сейчас, но
            // ещё не в списке» добавляется в хвост: в оригинале значок ставится событием
            // в момент появления (`sub_570650` код 1), кадр ждать тика не обязан.
            let mut order: Vec<usize> = self.enemy_icon_roster.clone();
            let mut fresh: Vec<usize> = seen_by_squad
                .iter()
                .copied()
                .filter(|index| !order.contains(index))
                .collect();
            fresh.sort_unstable();
            order.extend(fresh);
            order
                .into_iter()
                // Честные гашения ([ДИЗ sub_5738A0], [ДИЗ sub_5C6960]): умер/исчез или
                // перестал быть враждебным — значка в кадре нет.
                .filter(|index| !self.is_gone(*index) && hostile.contains(index))
                .map(|index| icons::EnemyEntry {
                    body: index,
                    seen_by_selected: seen_by_selected.contains(&index),
                    name: self.body(index).sys_name.clone(),
                })
                .collect()
        };
        // W5c ≙ `HackVehicleMgr` (`GameScreen+152`): список-СОСТОЯНИЕ
        // ([`Self::hack_vehicle_roster`]), пополняемый ТОЛЬКО событием смены команды
        // (`sub_570D30` — три гейта проверены в момент добавления), — не предикат кадра.
        // Фильтр `is_gone` — страховка кадра (как у колонки врагов): в оригинале строку
        // снимает событие сущности 1/6, у порта — тот же честный проход
        // [`Self::observe_squad_sight`].
        let vehicles: Vec<icons::HackEntry> = self
            .hack_vehicle_roster
            .iter()
            .copied()
            .filter(|index| !self.is_gone(*index))
            .filter_map(|index| {
                let placement = self.body(index);
                Some(icons::HackEntry {
                    body: index,
                    is_selected_body: self.selected == Some(index),
                    name: placement.sys_name.clone(),
                    health: placement.health.map_or(0, |health| health.current),
                    max_health: placement.health.map_or(0, |health| health.max),
                })
            })
            .collect();
        icons::IconFrame {
            enemies: icons::place_enemies(
                &icons::EnemyGrid::new(width, height, hud.free_panel_top(), size),
                &enemies,
            ),
            vehicles: icons::place_vehicles(
                &icons::HackGrid::new(width, hud.monitor_panel_right(), size),
                &vehicles,
            ),
        }
    }

    /// Блок G ≙ `sub_4654A0` (`0x4654A0`, слот 12 `EnemyIconAsWidget`) и `sub_465730`
    /// (`0x465730`, слот 12 `HackVehicleMgr::IconAsWidget`): что делает клик по иконке.
    ///
    /// [ДИЗ] Словарь кодов события виджета снят с писателя — `sub_4BBF40` (слот 33 `Static`,
    /// он же вычисляет код в поле отправителя `+0x50` и уведомляет родителя слотом 12):
    /// `2` = фронт нажатия ЛКМ (одинарный клик), `8` = двойной клик ЛКМ (флаг `0x70DA78`),
    /// `9` = двойной ПКМ, `5/3/4/6/7` = прочие события ПКМ/ЛКМ, `1` = только наведение.
    /// Значок ВРАГА отвечает только на `8` (`cmp dword ptr [eax+0x50], 8` @ `0x4654a6`) —
    /// камера `sub_56E030` → `sub_52B850` с `0.2f`; одинарный клик он игнорирует целиком.
    /// Значок ТЕХНИКИ переводит коды в словарь контроллера (`sub_465730`: 2→1, 5→2, 8→3,
    /// 9→4) и исполняет `sub_56E060`: код 1 — ВЫДЕЛИТЬ (`sub_56B0E0`), код 3 — та же камера
    /// `0.2f`; правая кнопка (перевод в 2/4) игнорируется. Итог двойного клика по технике —
    /// «выделено И камера»: выделение уже случилось на первом клике пары.
    ///
    /// Спека: `docs/superpowers/specs/2026-09-04-kdr68-icon-click-single-vs-double.md`.
    /// Детектор пары — [`Self::double_click`] ≙ `CMouse` ([`crate::level::double_click`]).
    ///
    /// Выделение идёт через обычный [`Self::try_select`], поэтому НЕвзломанного робота клик по
    /// его иконке не выделяет (`squad::can_select` отказывает чужой стороне) — но по списку
    /// такие и не проходят, а камера при двойном клике переводится в любом случае.
    pub(in crate::level::scene) fn click_icon(
        &mut self,
        body: usize,
        kind: crate::level::enemy_icons::IconKind,
        was_double: bool,
    ) {
        use crate::level::enemy_icons::IconKind;
        if self.try_body(body).is_none() {
            return;
        }
        match kind {
            // `sub_4654A0`: у врага жив только код 8 — двойной клик ведёт камеру.
            IconKind::Enemy => {
                if was_double {
                    self.center_camera_on_icon_body(body);
                }
            }
            // `sub_465730` -> `sub_56E060`: клик выделяет, двойной ведёт камеру.
            IconKind::Vehicle => {
                if was_double {
                    self.center_camera_on_icon_body(body);
                } else {
                    self.try_select(body);
                }
            }
        }
    }

    /// Цифра С МОДИФИКАТОРОМ: `Ctrl` ведёт камеру к замеченному врагу, `Alt` выделяет взломанную
    /// технику. Отвечает `true`, если клавишу забрал один из этих двух списков.
    ///
    /// [ДИЗ] `0x56A420`, участок сразу за `sub_569D80` (какая цифра нажата, `1`..`0` → `0`..`9`):
    ///
    /// * `Ctrl` (`byte_70DCA5` / `byte_70DD25`) → `v29 = sub_56B830(n)`; при ненулевом ответе
    ///   `sub_52B850()` слот `+8` с `(v29, 0x3E4CCCCD)`. Это КАМЕРА, выделение не трогается вовсе.
    ///   `sub_56B830` берёт `n`-й элемент списка `GameScreen+148` (`sub_465130` — обход связного
    ///   списка), у элемента поле `+16`, дальше слот `4` → сущность. Что в списке `+148` — значки
    ///   ЗАМЕЧЕННЫХ ВРАГОВ: `sub_56C300` кладёт их туда, а `sub_56EF20` держит у каждого флаг из
    ///   карты видимости `sub_554F60`.
    /// * `Alt` (`byte_70DD40` / `byte_70DCC0`) → `v27 = sub_56B990(n)`, список `GameScreen+152`,
    ///   поле `+16` — сама сущность. Дальше общий хвост `LABEL_53`: если это УЖЕ выделенное тело —
    ///   камера, иначе `sub_56B0E0(v27, 1)`, то есть выделить. Что в списке `+152` — доказано по
    ///   имени класса: `sub_56C750` строит элемент с `vftable`
    ///   `GameScreen::HackVehicleMgr::Icon` и кладёт его туда.
    ///
    /// ⚠️ Константа полёта камеры взята из псевдокода (`1045220557` = `0x3E4CCCCD` = `0.2f`) и
    /// дизассемблером ОТДЕЛЬНО не сверялась; на неё же указывает разобранный клик по значку
    /// ([`crate::level::enemy_icons::CAMERA_SECONDS`]), поэтому расхождению взяться неоткуда.
    ///
    /// ⛔ Клик по значку ([`Self::click_icon`]) и эта клавиша — РАЗНЫЕ действия, и сводить их в
    /// одно нельзя: `Alt`+цифра делает ровно одно из двух (выделить ИЛИ камера), а клик по
    /// значку техники выделяет на одинарный клик и ведёт камеру только на двойной (
    /// словарь кодов `sub_465730`/`sub_56E060`, спека в модульном доке [`Self::click_icon`]).
    pub(in crate::level::scene) fn digit_icon_key(
        &mut self,
        slot: usize,
        ctrl: bool,
        alt: bool,
    ) -> bool {
        if !ctrl && !alt {
            return false;
        }
        // `sub_569D80` отдаёт `0`-based номер, а [`digit_hero_slot`] — `1`-based.
        let index = slot.saturating_sub(1);
        let (width, height) = self.ui_canvas_i32();
        let frame = self.icon_frame(width.max(1), height.max(1));
        let list = if ctrl {
            &frame.enemies
        } else {
            &frame.vehicles
        };
        // Клавиша СЪЕДЕНА в любом случае: у оригинала обе ветки уходят на `LABEL_60`, минуя
        // выделение бойца, даже когда список короче нажатой цифры (`sub_465130` вернул `0`).
        let Some(body) = list.get(index).map(|icon| icon.body) else {
            return true;
        };
        if ctrl {
            self.center_camera_on_icon_body(body);
            return true;
        }
        if self.selected == Some(body) {
            self.center_camera_on_icon_body(body);
        } else {
            self.try_select(body);
        }
        true
    }

    /// Полёт камеры к телу значка — общий хвост [`Self::click_icon`] и [`Self::digit_icon_key`].
    pub(in crate::level::scene) fn center_camera_on_icon_body(&mut self, body: usize) {
        use crate::level::enemy_icons::CAMERA_SECONDS;
        let Some(position) = self.try_body(body).map(|placement| placement.position) else {
            return;
        };
        self.center_camera_on_body_over(position, CAMERA_SECONDS);
    }

    /// Догрузить одну картинку в [`Self::ui_resources`], если её там ещё нет.
    ///
    /// Нужна всему, что рисуется НЕ по виджету: предзагрузка ходит по `ui::screen_assets`, то есть
    /// видит только пути, названные в самом `Scripts/interface/*.txt`. Иконки предметов и подсветки
    /// слотов названы в `InventorySlots.txt`, которого та предзагрузка не касается.
    pub(in crate::level::scene) fn ensure_picture(&mut self, logical: &str) {
        if logical.is_empty() || self.ui_resources.picture(logical).is_some() {
            return;
        }
        match self.assets.texture_rgba(logical) {
            Ok(image) => self.ui_resources.insert_picture(logical, image),
            Err(error) => {
                // Insert nothing and say so once: the widget then draws nothing, which is what an
                // unloaded `WidgetImage` does in the original too (`sub_460320` answers 0).
                eprintln!("kdr interface: no picture {logical}: {error}");
                // A one-pixel transparent stand-in stops the miss being retried every frame.
                if let Ok(blank) = crate::level::assets::DecodedTexture::new(1, 1, vec![0; 4]) {
                    self.ui_resources.insert_picture(logical, blank);
                }
            }
        }
    }

    /// Догрузить одну ГАРНИТУРУ в [`Self::ui_resources`], если её там ещё нет.
    ///
    /// The sibling of [`Self::ensure_picture`], and needed for the same reason: the load-time census
    /// (`ui::screen_assets`) walks only the sheets `load_interface` knows about, and the in-game
    /// menu's own sheets (`OptionsScreen`, its four pages, `TipOfTheDay`, `QuestionBox`) are built
    /// on demand. Both caches are filled, exactly as `load_interface`'s own `load_face` does:
    /// [`Self::fonts`] is `FontMgr` (the original's `sub_4B9130` memo, including its NEGATIVE
    /// entries) and [`Self::ui_resources`] is the atlas the quad builder samples.
    pub(in crate::level::scene) fn ensure_font(&mut self, name: &str) {
        if name.is_empty() || self.fonts.is_resolved(name) {
            return;
        }
        let path = self
            .assets
            .asset(&crate::model::font_mgr::FontMgr::path(name));
        let font = match std::fs::read(&path) {
            Ok(bytes) => match crate::model::font::Font::parse(name, &bytes) {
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
            self.ui_resources.insert_font(name, font);
        }
        self.fonts.insert(name, font);
    }

    /// Re-centre both overlay dialogs on the CURRENT frame size.
    ///
    /// The counterpart of `Hud::layout` and [`crate::logic::screens::apply_anchors`]: this port
    /// lays every in-game sheet out at the live window size and hit-tests in window pixels, so a
    /// centred dialog has to be re-centred whenever that size changes — and before any hit test,
    /// because an event can arrive before the first `render` of a new size.
    pub(in crate::level::scene) fn layout_overlays(&mut self) {
        // HiDPI: центрирование диалогов — в логическом холсте.
        let (width, height) = self.ui_canvas_i32();
        if width <= 0 || height <= 0 {
            return;
        }
        if let Some(view) = self.options.as_mut() {
            view.layout(width, height);
        }
        if let Some(question) = self.question.as_mut() {
            question.layout(width, height);
        }
        if let Some(pending) = self.exit_question.as_mut() {
            pending.question.layout(width, height);
        }
        if let Some(pending) = self.recruit_question.as_mut() {
            pending.question.layout(width, height);
        }
        // Вопрос выдачи раскладывается вместе с остальными модальными формами —
        // ввод ([`Self::pump_bring_question`]) попадает по кнопкам только после раскладки.
        if let Some(pending) = self.bring_question.as_mut() {
            pending.question.layout(width, height);
        }
    }

    /// Блок F: догрузить или СИНТЕЗИРОВАТЬ один дополнительный растр иконки предмета.
    ///
    /// Порядок — оригинала: сперва ищется ФАЙЛ с суффиксом (`..._hl.tga`), и только если его нет —
    /// работает синтез ([`crate::level::ui::tint_icon_variant`], `0x484A70`/`0x484B50`/`0x484C30`).
    /// ⛔ В ресурсах КДР таких файлов нет ни одного, так что в этой игре ветка файла не
    /// срабатывает ни разу; она здесь потому, что её наличие — часть оригинального алгоритма, и
    /// потому что мод, положивший свой `_hl`, обязан выигрывать у синтеза.
    ///
    /// Тихо ничего не делает, если базовая картинка ещё не загружена: красить нечего, а
    /// [`crate::level::ui::UiBuilder::picture`] на отсутствующий ключ рисует пустоту ровно так же,
    /// как это делает `sub_460320` оригинала на нулевой поверхности.
    pub(in crate::level::scene) fn ensure_icon_variant(
        &mut self,
        base: &str,
        variant: crate::logic::slot_view::IconVariant,
    ) {
        use crate::logic::slot_view::variant_path;
        let Some(fill) = variant.fill() else {
            return;
        };
        let logical = variant_path(base, variant);
        if self.ui_resources.picture(&logical).is_some() {
            return;
        }
        if let Ok(image) = self.assets.texture_rgba(&logical) {
            self.ui_resources.insert_picture(&logical, image);
            return;
        }
        let Some(source) = self.ui_resources.picture(base) else {
            return;
        };
        let tinted = crate::level::ui::tint_icon_variant(source, fill);
        self.ui_resources.insert_picture(&logical, tinted);
    }

    /// Блок F ≙ `sub_486360` (`0x486360`) по всей раскладке: какой из четырёх растров показать
    /// у каждого предмета, и догрузка тех растров, что понадобились.
    ///
    /// Возвращает вариант на каждый [`crate::logic::slot_view::SlotItem`], в той же нумерации
    /// `[группа][предмет]`, в которой их держит раскладка.
    ///
    /// **Предмет-«интерес»** — тот, с которым сравниваются остальные, — берётся в порядке
    /// оригинала: сначала предмет НА КУРСОРЕ (подъём зажигает подсветку на всё время
    /// перетаскивания, таймера в этой ветке нет), иначе тот, над которым курсор провисел дольше
    /// [`crate::logic::slot_view::HIGHLIGHT_HOVER_SECONDS`].
    ///
    /// ⚠️ **Кто такой «боец» для проверки требований — решение порта.** `sub_486360` получает уже
    /// готовые биты, а кто их выставил, разведкой не закрыто; здесь это
    /// [`Self::selected`] — тело, чей инвентарь экран и показывает. Для прилавка торговца это
    /// значит, что товар сереет по силе/интеллекту ПОКУПАТЕЛЯ, что и есть единственное осмысленное
    /// чтение.
    pub(in crate::level::scene) fn icon_variants(
        &mut self,
        layout: &crate::logic::slot_view::SlotLayout,
    ) -> Vec<Vec<crate::logic::slot_view::IconVariant>> {
        use crate::logic::slot_view::{icon_variant, IconVariant};
        let taker = self
            .selected
            .and_then(|index| self.try_body(index))
            .map(|placement| crate::logic::slots::Taker {
                move_points: placement.current_mp.unwrap_or(0),
                wisdom: placement.wisdom + placement.wisdom_bonus,
                strength: placement.strength.unwrap_or(0),
                can_use_scuba: false, // тот же пробел, что у `Self::click_inventory_slot`
            });
        // Что под курсором СЕЙЧАС -- та же самая пара «группа, номер», которой отвечает клик.
        let hovered = self
            .cursor_screen
            .map(|(x, y)| (x as i32, y as i32))
            .and_then(|(x, y)| layout.hit(x, y))
            .and_then(|hit| match hit {
                crate::logic::slot_view::SlotHit::Item { group, item } => Some((group, item)),
                crate::logic::slot_view::SlotHit::Cell { .. } => None,
            });
        let ripe = self.icon_interest.update(self.clock_seconds, hovered);
        let interest: Option<crate::logic::carried::Carried> = match self.held_item.as_ref() {
            Some(held) => Some(held.item.clone()),
            None => ripe.and_then(|(group, item)| {
                let slot_item = layout.groups.get(group)?.items.get(item)?;
                self.item_at(layout, group, slot_item.inventory_slot)
            }),
        };
        let variants: Vec<Vec<IconVariant>> = layout
            .groups
            .iter()
            .enumerate()
            .map(|(group_index, group)| {
                group
                    .items
                    .iter()
                    .map(|slot_item| {
                        let Some(item) =
                            self.item_at(layout, group_index, slot_item.inventory_slot)
                        else {
                            return IconVariant::Base;
                        };
                        icon_variant(taker.as_ref(), &item, interest.as_ref(), &self.item_tables)
                    })
                    .collect()
            })
            .collect();
        for (group, group_variants) in variants.iter().enumerate() {
            for (item, variant) in group_variants.iter().enumerate() {
                let Some(icon) = layout
                    .groups
                    .get(group)
                    .and_then(|view| view.items.get(item))
                    .map(|slot_item| slot_item.icon.clone())
                else {
                    continue;
                };
                self.ensure_icon_variant(&icon, *variant);
            }
        }
        variants
    }

    /// Блок F: сам предмет, стоящий за одной клеткой раскладки — то, чего
    /// [`crate::logic::slot_view::SlotItem`] не носит (он держит геометрию и путь картинки).
    ///
    /// Три источника, ровно те же три, что уже разбирает [`Self::click_inventory_slot`]:
    /// инвентарь выбранного тела, земля под ним и прилавок торговца.
    pub(in crate::level::scene) fn item_at(
        &self,
        layout: &crate::logic::slot_view::SlotLayout,
        group: usize,
        slot: usize,
    ) -> Option<crate::logic::carried::Carried> {
        let view = layout.groups.get(group)?;
        if view.strategy.group.is_some() {
            let placement = self.try_body(self.selected?)?;
            return placement.inventory.slot(slot).cloned();
        }
        // Группа без хранилища -- земля или прилавок. Их ровно две на весь порт, и различает их
        // ИМЯ строки таблицы, а не индекс: `TRADE_SLOT_BINDINGS` держит обе, `INVENTORY_SLOT_
        // BINDINGS` -- только `S_GROUND`.
        if view.def.name.trim() == "S_TRADE" {
            return self.trade_counter.get(slot).map(|lot| lot.item.clone());
        }
        let placement = self.try_body(self.selected?)?;
        self.ground_under(placement).get(slot).cloned()
    }
}
