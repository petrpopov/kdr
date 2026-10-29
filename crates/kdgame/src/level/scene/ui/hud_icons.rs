//! Интерфейс: значки HUD, картинки и шрифты.

use crate::level::assets::LevelAssets;
use crate::level::scene::*;

impl GameScene {
    /// Иконку оружия, путь которой строит `sub_466B30`, выбирает РАНТАЙМ, поэтому её нет в загрузочной переписи: метод подтягивает её, когда тело впервые держит это оружие.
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

    /// Оба списка иконок кадра — видимые ВРАГИ (`EnemyIconMgr`, `GameScreen+148`) и взламываемая
    /// ТЕХНИКА (`HackVehicleMgr`, `GameScreen+152`); раскладка — [`crate::level::enemy_icons`],
    /// здесь отбор. {ДИЗ} `sub_56C300` (`0x56C300`): отношение к `"player"` = «враг» **и** видит
    /// отряд. {ДИЗ} `sub_570D30` (`0x570D30`): `vehicle_size == robot` (`0x570D7B` → `0x517302`:
    /// `cmp [ecx+0x34], 1` / `sete al`) **и** команда РОВНО `player` (`0x570D86` → `sub_516670`,
    /// `cmp eax, 4` / `jne` @ `0x570D8B`; `2` = enemy, `8` = civilian); видимость для техники не
    /// играет. {ВЫВОД} в порте: «враг» — [`turn::side_of_team`]` == Some(`[`turn::Side::Enemy`]`)`
    /// (как [`Self::recompute_combat_mode`]); «виден отряду» — ОБЪЕДИНЕНИЕ
    /// [`Self::visible_bodies_matching`] по [`squad::PLAYER_TEAM`]; «техника» —
    /// [`PopulationPlacement::is_vehicle`](crate::logic::placement::PopulationPlacement::is_vehicle) и [`PopulationPlacement::is_robot`](crate::logic::placement::PopulationPlacement::is_robot) (`sub_517300`,
    /// `tech.txt::type == robot`) **и** `team == `[`squad::PLAYER_TEAM`] (иначе один взломанный
    /// робот зажигал иконки всех); «жёлтая рамка» — `self.world.selected == Some(index)`
    /// (`sub_572F80`/`sub_571F50` через `ActiveContext::SetActive` `0x51F950` → событие `11` →
    /// `sub_570CE0`), признаком «взломана» быть не может (флаг был бы константой). ⚠️ Подсветка и
    /// наличие в списке — РАЗНЫЕ условия: наличие — пока ячейка `PlayerTeamSpectator`
    /// равна 1, «нарисован на ходу игрока» ([`Sighting::enemy_icon_roster`]), рамка — когда врага видит [`World::selected`]
    /// сейчас.
    /// ОТСТУПЛЕНИЕ: мёртвые исключены из ОБОИХ списков (критерии про смерть молчат; оригинал ведёт
    /// списки по СОБЫТИЯМ, порт перебирает — оставил бы иконку на трупе); у врагов колонка из
    /// [`Sighting::enemy_icon_roster`] ([`Self::memorize_sighted`], [`Self::observe_squad_sight`]),
    /// фильтр — страховка (ctor-восстановление `sub_55DD70` идёт по ключам матрицы, ключи умершего
    /// снимают `sub_5553C0`/`sub_555470`). ОТСТУПЛЕНИЕ: событийной модели видимости нет —
    /// [`Self::visible_bodies`] заново на вызов, кеша и тумана нет; для техники расхождение
    /// сильнее: оригинал ведёт СПИСОК, порт — предикат; `seen_by_selected` — живая видимость
    /// выбранного (оригинал — ячейка строки выделенного, ленивый кэш, {ДИЗ sub_56EF20}).
    #[must_use]
    pub(in crate::level::scene) fn icon_frame(
        &self,
        width: i32,
        height: i32,
    ) -> crate::level::enemy_icons::IconFrame {
        use crate::level::enemy_icons as icons;
        let Some(hud) = self.ui.hud.as_ref() else {
            return icons::IconFrame::default();
        };
        let size = icons::ICON_SIZE;
        // Критерий «враг» — ТАБЛИЦА ОТНОШЕНИЙ, а не колонка `team`. `sub_56C300` спрашивает `EnemyDetector` (`sub_576080`, карты из `Scripts/Logic/alignment.txt`), и порт уже умеет ровно этот вопрос — [`Self::is_hostile_to_player`], снятый с `sub_576A80` дизассемблером. Прежнее `side_of_team == Enemy` — выдумка порта, расходящаяся с оригиналом на 101 расстановке из 3983 (док `is_hostile_to_player`); замер владельца: `Ctrl`+цифра возила камеру к Джобу и прочим НЕ врагам — в `Scripts/Spawn/china_town.txt` у `job` `team="enemy"`, хотя игрок берёт его в отряд.
        let hostile: HashSet<usize> = self
            .bodies()
            .map(|(index, _)| index)
            .filter(|index| self.is_hostile_to_player(*index))
            .collect();
        // Фильтр враждебности уходит ВНУТРЬ, а не применяется к ответу ([`Self::visible_targets`]): трассировка треугольниками дороже всего на этом пути, просеивать после неё значит платить за каждого мирного на карте.
        let mut seen_by_squad: HashSet<usize> = HashSet::new();
        if !hostile.is_empty() {
            let members: Vec<usize> = self
                .bodies()
                .filter(|(_, placement)| placement.team == squad::PLAYER_TEAM)
                .map(|(index, _)| index)
                .collect();
            for targets in self
                .visible_bodies_batch(
                    &members,
                    |_, other| hostile.contains(&other),
                    SightMode::Auto,
                )
                .into_iter()
                .flatten()
            {
                seen_by_squad.extend(targets);
            }
        }
        let seen_by_selected: HashSet<usize> = self
            .world
            .selected
            .filter(|_| !seen_by_squad.is_empty())
            .and_then(|index| {
                self.visible_bodies_matching(index, |other| seen_by_squad.contains(&other))
            })
            .map(|list| list.into_iter().collect())
            .unwrap_or_default();
        let enemies: Vec<icons::EnemyEntry> = {
            // Список-СОСТОЯНИЕ ([`Sighting::enemy_icon_roster`], ≙ форма +148): порядок = порядок добавления (`sub_464BE0` дописывает в конец, номер на значке порядковый). Значок держится, пока ячейка `PlayerTeamSpectator` равна 1 ([`Self::squad_icon_cell`], {ДИЗ sub_585720}). «Виден сейчас, но ещё не в списке» добавляется в хвост только на ходу игрока: у оригинала значок ставится событием в момент появления (`sub_570650` код 1), на чужом ходу ячейка 0.
            let mut order: Vec<usize> = self.sighting.enemy_icon_roster.clone();
            let mut fresh: Vec<usize> = seen_by_squad
                .iter()
                .copied()
                .filter(|index| self.squad_turn_flag() && !order.contains(index))
                .collect();
            fresh.sort_unstable();
            order.extend(fresh);
            order
                .into_iter()
                // Честные гашения ({ДИЗ sub_5738A0}, {ДИЗ sub_5C6960}): умер/исчез или перестал быть враждебным — значка в кадре нет.
                .filter(|index| {
                    !self.is_gone(*index)
                        && hostile.contains(index)
                        && (self.squad_icon_cell(*index)
                            || (self.squad_turn_flag() && seen_by_squad.contains(index)))
                })
                .map(|index| icons::EnemyEntry {
                    body: index,
                    seen_by_selected: seen_by_selected.contains(&index),
                    name: self.body(index).sys_name.clone(),
                })
                .collect()
        };
        // ≙ `HackVehicleMgr` (`GameScreen+152`): список-СОСТОЯНИЕ ([`Sighting::hack_vehicle_roster`]), пополняемый ТОЛЬКО событием смены команды (`sub_570D30` — три гейта проверены в момент добавления), а не предикат кадра. Фильтр `is_gone` — страховка кадра (как у колонки врагов): у оригинала строку снимает событие сущности 1/6, у порта — тот же честный проход [`Self::observe_squad_sight`].
        let vehicles: Vec<icons::HackEntry> = self
            .sighting
            .hack_vehicle_roster
            .iter()
            .copied()
            .filter(|index| !self.is_gone(*index))
            .map(|index| {
                let placement = self.body(index);
                icons::HackEntry {
                    body: index,
                    is_selected_body: self.world.selected == Some(index),
                    name: placement.sys_name.clone(),
                    health: placement.health.map_or(0, |health| health.current),
                    max_health: placement.health.map_or(0, |health| health.max),
                }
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

    /// ≙ `sub_4654A0` (`0x4654A0`, слот 12 `EnemyIconAsWidget`) и `sub_465730` (`0x465730`, слот 12 `HackVehicleMgr::IconAsWidget`): что делает клик по иконке. {ДИЗ} Словарь кодов события виджета снят с писателя `sub_4BBF40` (слот 33 `Static`, он же вычисляет код в поле отправителя `+0x50` и уведомляет родителя слотом 12): `2` = фронт нажатия ЛКМ (одинарный клик), `8` = двойной клик ЛКМ (флаг `0x70DA78`), `9` = двойной ПКМ, `5/3/4/6/7` = прочие события ПКМ/ЛКМ, `1` = только наведение. Значок ВРАГА отвечает только на `8` (`cmp dword ptr [eax+0x50], 8` @ `0x4654a6`): камера `sub_56E030` → `sub_52B850` с `0.2f`; одинарный клик он игнорирует целиком. Значок ТЕХНИКИ переводит коды в словарь контроллера (`sub_465730`: 2→1, 5→2, 8→3, 9→4) и исполняет `sub_56E060`: код 1 — ВЫДЕЛИТЬ (`sub_56B0E0`), код 3 — та же камера `0.2f`; правая кнопка (перевод в 2/4) игнорируется. Итог двойного клика по технике — «выделено И камера»: выделение случилось на первом клике пары.
    /// Детектор пары — [`InputState::double_click`] ≙ `CMouse` ([`crate::level::double_click`]). Выделение идёт через [`Self::try_select`], поэтому НЕвзломанного робота клик по иконке не выделяет (`squad::can_select` отказывает чужой стороне), но по списку такие и не проходят; камера при двойном клике переводится в любом случае.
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
            // `sub_465730` → `sub_56E060`: клик выделяет, двойной ведёт камеру.
            IconKind::Vehicle => {
                if was_double {
                    self.center_camera_on_icon_body(body);
                } else {
                    self.try_select_by_player(body);
                }
            }
        }
    }

    /// Цифра С МОДИФИКАТОРОМ: `Ctrl` ведёт камеру к замеченному врагу, `Alt` выделяет взломанную технику. Отвечает `true`, если клавишу забрал один из двух списков. {ДИЗ} `0x56A420`, участок за `sub_569D80` (какая цифра нажата, `1`..`0` → `0`..`9`):
    /// * `Ctrl` (`byte_70DCA5` / `byte_70DD25`) → `v29 = sub_56B830(n)`; при ненулевом ответе `sub_52B850()` слот `+8` с `(v29, 0x3E4CCCCD)`. Это КАМЕРА, выделение не трогается вовсе. `sub_56B830` берёт `n`-й элемент списка `GameScreen+148` (`sub_465130` — обход связного списка), у элемента поле `+16`, дальше слот `4` → сущность. В списке `+148` значки ЗАМЕЧЕННЫХ ВРАГОВ: `sub_56C300` кладёт их туда, а `sub_56EF20` держит у каждого флаг из карты видимости `sub_554F60`;
    /// * `Alt` (`byte_70DD40` / `byte_70DCC0`) → `v27 = sub_56B990(n)`, список `GameScreen+152`, поле `+16` — сама сущность. Дальше общий хвост `LABEL_53`: если это УЖЕ выделенное тело — камера, иначе `sub_56B0E0(v27, 1)`, то есть выделить. Что в списке `+152` — доказано по имени класса: `sub_56C750` строит элемент с `vftable` `GameScreen::HackVehicleMgr::Icon` и кладёт его туда.
    ///   ⚠️ Константа полёта камеры взята из псевдокода (`1045220557` = `0x3E4CCCCD` = `0.2f`) и дизассемблером ОТДЕЛЬНО не сверялась; на неё же указывает разобранный клик по значку ([`crate::level::enemy_icons::CAMERA_SECONDS`]), расхождению взяться неоткуда.
    ///   Клик по значку ([`Self::click_icon`]) и эта клавиша — РАЗНЫЕ действия, сводить в одно нельзя: `Alt`+цифра делает ровно одно из двух (выделить ИЛИ камера), а клик по значку техники выделяет на одинарный клик и ведёт камеру только на двойной (словарь кодов `sub_465730`/`sub_56E060`, см. [`Self::click_icon`]).
    pub(in crate::level::scene) fn digit_icon_key(
        &mut self,
        slot: usize,
        ctrl: bool,
        alt: bool,
    ) -> bool {
        if !ctrl && !alt {
            return false;
        }
        // `sub_569D80` отдаёт `0`-based номер, а [`SceneKeymap::hero_slot`] — `1`-based.
        let index = slot.saturating_sub(1);
        let (width, height) = self.ui_canvas_i32();
        let frame = self.icon_frame(width.max(1), height.max(1));
        let list = if ctrl {
            &frame.enemies
        } else {
            &frame.vehicles
        };
        // Клавиша СЪЕДЕНА в любом случае: у оригинала обе ветки уходят на `LABEL_60`, минуя выделение бойца, даже когда список короче нажатой цифры (`sub_465130` вернул `0`).
        let Some(body) = list.get(index).map(|icon| icon.body) else {
            return true;
        };
        if ctrl {
            self.center_camera_on_icon_body(body);
            return true;
        }
        if self.world.selected == Some(body) {
            self.center_camera_on_icon_body(body);
        } else {
            self.try_select_by_player(body);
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

    /// Кадры значка журнала: `binks-kdr/sign.bik` оригинала играет Bink поверх виджета, порт декодирует тот же `.bik` (`crate::data::clip::ClipSource`) ОДИН раз в картинки `binks-kdr/sign.bik/<n>`. Нет ролика — значок молчит (кадров нет), как незагруженный `WidgetImage`.
    pub(in crate::level::scene) fn ensure_journal_sign(&mut self) {
        use skin_ui::scene::FrameSource;
        if self.ui.journal_sign.is_some() {
            return;
        }
        // {ДАН} путь ролика — третья картинка строки `journal` в `GameScreen.txt`, не константа порта.
        let Some(clip) = self.ui.hud.as_ref().and_then(|hud| hud.journal_sign_clip()) else {
            return;
        };
        let clip = clip.to_owned();
        let path = self.level.assets.clip(&clip);
        let mut keys = Vec::new();
        let mut period = 0.1_f32;
        if let Some(mut source) =
            crate::data::clip::ClipSource::open_clip(&self.level.assets, &clip)
        {
            // HD-кадры плотнее оригинала в `scale` раз: раскладка остаётся в логических пикселях.
            let scale = source.scale();
            period = source.frame_period().as_secs_f32();
            // Первый кадр отдаётся сразу, остальные — по одному на период; ролик в десять кадров, потолок защищает от немого зацикливания.
            // HD-ролик декодируется фоновым потоком: «кадра ещё нет» — не конец ролика. Ждём его (время источника копится, повтор с нулевым шагом), иначе значок застывал на первом кадре.
            let frame_period = source.frame_period();
            let mut dt = frame_period;
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
            while keys.len() < 600 {
                let Some((rgba, width, height)) = source.next_rgba(dt) else {
                    if source.finished() || std::time::Instant::now() > deadline {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(1));
                    dt = std::time::Duration::ZERO;
                    continue;
                };
                dt = frame_period;
                let Ok(mut image) =
                    crate::level::assets::DecodedTexture::new(width, height, rgba.to_vec())
                else {
                    break;
                };
                image.scale = scale;
                let key = format!("{clip}/{}", keys.len());
                self.ui.resources.insert_picture(&key, image);
                keys.push(key);
            }
        } else {
            eprintln!("kdrport interface: нет ролика {}", path.display());
        }
        self.ui.journal_sign = Some((keys, period));
    }

    /// Ключ кадра значка журнала на этот момент часов уровня; `None`, пока кадры не загружены.
    pub(in crate::level::scene) fn journal_sign_frame(&self) -> Option<&str> {
        let (keys, period) = self.ui.journal_sign.as_ref()?;
        if keys.is_empty() {
            return None;
        }
        let index = (self.world.clock_seconds / period.max(0.001)) as usize % keys.len();
        keys.get(index).map(String::as_str)
    }

    /// Догрузить одну картинку в [`UiRoot::resources`], если её там ещё нет. Нужна всему, что рисуется НЕ по виджету: предзагрузка ходит по `ui::screen_assets` и видит только пути, названные в `Scripts/interface/*.txt`; иконки предметов и подсветки слотов названы в `InventorySlots.txt`, которого она не касается.
    pub(in crate::level::scene) fn ensure_picture(&mut self, logical: &str) {
        if logical.is_empty() || self.ui.resources.picture(logical).is_some() {
            return;
        }
        match self.level.assets.interface_texture(logical) {
            Ok(image) => self.ui.resources.insert_picture(logical, image),
            Err(error) => {
                // Ничего не вставляем и говорим об этом один раз: виджет тогда не рисует ничего — как незагруженный `WidgetImage` оригинала (`sub_460320` отвечает 0).
                eprintln!("kdrport interface: no picture {logical}: {error}");
                // Прозрачная заглушка 1×1 не даёт промаху повторяться каждый кадр.
                if let Ok(blank) = crate::level::assets::DecodedTexture::new(1, 1, vec![0; 4]) {
                    self.ui.resources.insert_picture(logical, blank);
                }
            }
        }
    }

    /// Догрузить отложенную тяжёлую HD-картинку ([`crate::level::ui::UiResources::defer_picture`]) тем же путём, что при заходе на уровень, но мимо кеша запуска: выгружать её из ресурсов можно, только если на неё больше никто не держит ссылку. Не загрузилась — прозрачная заглушка, чтобы промах не повторялся каждый кадр.
    pub(in crate::level::scene) fn load_deferred_picture(&mut self, logical: &str) {
        let hd = crate::data::hd::hd_art_enabled();
        match crate::level::scene::load::keyed_picture(&self.level.assets, logical, hd, false) {
            Some(image) => self.ui.resources.insert_lazy_picture(logical, image),
            None => {
                eprintln!("kdrport interface: no picture {logical}");
                if let Ok(blank) = crate::level::assets::DecodedTexture::new(1, 1, vec![0; 4]) {
                    self.ui.resources.insert_picture(logical, blank);
                }
                self.ui.resources.forget_deferred(logical);
            }
        }
    }

    /// {ВЫВ решение порта} YOLO «группа отряда»: собрать в [`UiRoot::resources`] половинные картинки, которые HUD показывает в этом кадре ([`crate::level::hud::Hud::half_pictures`]), — один раз на ключ, из двух картинок кнопки ([`crate::level::ui::diagonal_half`]).
    pub(in crate::level::scene) fn ensure_half_pictures(&mut self) {
        let Some(requests) = self
            .ui
            .hud
            .as_ref()
            .map(crate::level::hud::Hud::half_pictures)
        else {
            return;
        };
        for request in requests {
            if self.ui.resources.picture(&request.key).is_some() {
                continue;
            }
            self.ensure_picture(&request.on);
            self.ensure_picture(&request.off);
            let Some(on) = self.ui.resources.picture(&request.on).cloned() else {
                continue;
            };
            let off = self.ui.resources.picture(&request.off).cloned();
            let half = crate::level::ui::diagonal_half(&on, off.as_deref());
            self.ui.resources.insert_picture(&request.key, half);
        }
    }

    /// Догрузить одну ГАРНИТУРУ в [`UiRoot::resources`], если её там ещё нет. Брат [`Self::ensure_picture`], по той же причине: загрузочная перепись (`ui::screen_assets`) ходит только по листам, которые знает `load_interface`, а листы внутриигрового меню (`OptionsScreen`, четыре страницы, `TipOfTheDay`, `QuestionBox`) строятся по требованию. Заполняются оба кэша, как у `load_face` самого `load_interface`: [`UiRoot::fonts`] — `FontMgr` (мемо `sub_4B9130` оригинала, включая ОТРИЦАТЕЛЬНЫЕ записи) и [`UiRoot::resources`] — атлас, из которого сэмплирует построитель квадов.
    pub(in crate::level::scene) fn ensure_font(&mut self, name: &str) {
        if name.is_empty() || self.ui.fonts.is_resolved(name) {
            return;
        }
        let font = crate::model::font_mgr::load_face_logged(&self.level.assets, name);
        if let Some(font) = font.clone() {
            let hd = crate::data::hd::hd_art_enabled() && self.level.assets.has_hd_layer();
            self.ui.resources.insert_font_hd(name, font, hd);
        }
        self.ui.fonts.insert(name, font);
    }

    /// Перецентрировать оба диалога оверлея на ТЕКУЩИЙ размер кадра. Парна `Hud::layout` и [`crate::logic::screens::apply_anchors`]: порт раскладывает каждый внутриигровой лист по живому размеру окна и хит-тестит в пикселях окна, поэтому центрированный диалог перецентрируется при каждой смене размера — и до любого хит-теста, потому что событие может прийти раньше первого `render` нового размера.
    pub(in crate::level::scene) fn layout_overlays(&mut self) {
        // HiDPI: центрирование диалогов — в логическом холсте.
        let (width, height) = self.ui_canvas_i32();
        if width <= 0 || height <= 0 {
            return;
        }
        if let Some(view) = self.shell.options.as_mut() {
            view.layout(width, height);
        }
        if let Some(menu) = self.questions.menu.as_mut() {
            menu.question.layout(width, height);
        }
        if let Some(pending) = self.questions.exit.as_mut() {
            pending.question.layout(width, height);
        }
        if let Some(pending) = self.questions.recruit.as_mut() {
            pending.question.layout(width, height);
        }
        // Вопрос выдачи раскладывается вместе с остальными модальными формами: ввод ([`Self::pump_bring_question`]) попадает по кнопкам только после раскладки.
        if let Some(pending) = self.questions.bring.as_mut() {
            pending.question.layout(width, height);
        }
    }

    /// Догрузить или СИНТЕЗИРОВАТЬ один дополнительный растр иконки предмета. Порядок оригинала: сперва ищется ФАЙЛ с суффиксом (`..._hl.tga`), и только если его нет — синтез ([`crate::level::ui::tint_icon_variant`], `0x484A70`/`0x484B50`/`0x484C30`). В ресурсах КДР таких файлов нет ни одного, ветка файла не срабатывает ни разу; она здесь, потому что входит в оригинальный алгоритм и потому что мод со своим `_hl` обязан выигрывать у синтеза. Тихо ничего не делает, если базовая картинка не загружена: красить нечего, а [`crate::level::ui::UiBuilder::picture`] на отсутствующий ключ рисует пустоту, как `sub_460320` оригинала на нулевой поверхности.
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
        if self.ui.resources.picture(&logical).is_some() {
            return;
        }
        if let Ok(image) = self.level.assets.interface_texture(&logical) {
            self.ui.resources.insert_picture(&logical, image);
            return;
        }
        let Some(source) = self.ui.resources.picture(base) else {
            return;
        };
        let tinted = crate::level::ui::tint_icon_variant(source, fill);
        self.ui.resources.insert_picture(&logical, tinted);
    }

    /// ≙ `sub_486360` (`0x486360`) по всей раскладке: какой из четырёх растров показать у каждого предмета, и догрузка нужных. Возвращает вариант на каждый [`crate::logic::slot_view::SlotItem`] в нумерации `[группа][предмет]`, как их держит раскладка. Предмет-«интерес», с которым сравниваются остальные, берётся в порядке оригинала: сначала предмет НА КУРСОРЕ (подъём зажигает подсветку на всё время перетаскивания, таймера в ветке нет), иначе тот, над которым курсор провисел дольше [`crate::logic::slot_view::HIGHLIGHT_HOVER_SECONDS`].
    /// ОТСТУПЛЕНИЕ (решение порта): кто такой «боец» для проверки требований — `sub_486360` получает уже готовые биты, а кто их выставил, разведкой не закрыто; здесь это [`World::selected`] — тело, чей инвентарь показывает экран. Для прилавка торговца товар сереет по силе/интеллекту ПОКУПАТЕЛЯ — единственное осмысленное чтение.
    pub(in crate::level::scene) fn icon_variants(
        &mut self,
        layout: &crate::logic::slot_view::SlotLayout,
    ) -> Vec<Vec<crate::logic::slot_view::IconVariant>> {
        use crate::logic::slot_view::{icon_variant, IconVariant};
        let taker = self
            .world
            .selected
            .and_then(|index| Some((self.try_body(index)?, self.can_use_scuba_of(index))))
            .map(|(placement, can_use_scuba)| crate::logic::slots::Taker {
                move_points: placement.current_mp.unwrap_or(0),
                wisdom: placement.wisdom + placement.wisdom_bonus,
                strength: placement.effective_strength(),
                can_use_scuba,
                pick_up_mps_per_kg: self.level.unit_inv_extra().pick_up_mps_per_kg,
            });
        // Что под курсором СЕЙЧАС — та же пара «группа, номер», которой отвечает клик.
        let hovered = self
            .input
            .cursor_screen
            .map(|(x, y)| (x as i32, y as i32))
            .and_then(|(x, y)| layout.hit(x, y))
            .and_then(|hit| match hit {
                crate::logic::slot_view::SlotHit::Item { group, item } => Some((group, item)),
                crate::logic::slot_view::SlotHit::Cell { .. } => None,
            });
        let ripe = self
            .inventory
            .icon_interest
            .update(self.world.clock_seconds, hovered);
        let interest: Option<crate::logic::carried::Carried> = match self.inventory.held.as_ref() {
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
                        icon_variant(
                            taker.as_ref(),
                            &item,
                            interest.as_ref(),
                            &self.level.item_tables,
                        )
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

    /// Сам предмет, стоящий за одной клеткой раскладки — то, чего [`crate::logic::slot_view::SlotItem`] не несёт (он держит геометрию и путь картинки). Три источника, те же, что разбирает [`Self::click_inventory_slot`]: инвентарь выбранного тела, земля под ним и прилавок торговца.
    pub(in crate::level::scene) fn item_at(
        &self,
        layout: &crate::logic::slot_view::SlotLayout,
        group: usize,
        slot: usize,
    ) -> Option<crate::logic::carried::Carried> {
        let view = layout.groups.get(group)?;
        if view.strategy.group.is_some() {
            let placement = self.try_body(self.world.selected?)?;
            return placement.inventory.slot(slot).cloned();
        }
        // Группа без хранилища -- земля или прилавок. Их ровно две на весь порт, и различает их
        // ИМЯ строки таблицы, а не индекс: `TRADE_SLOT_BINDINGS` держит обе, `INVENTORY_SLOT_
        // BINDINGS` -- только `S_GROUND`.
        if view.def.name.trim() == "S_TRADE" {
            return self.trade.counter.get(slot).map(|lot| lot.item.clone());
        }
        let placement = self.try_body(self.world.selected?)?;
        self.ground_under(placement).get(slot).cloned()
    }
}
