//! Интерфейс: окно реплики.

use crate::level::scene::*;

impl GameScene {
    /// Строка, которую показывает открытое окно реплики, — `«Имя: текст»` целиком; `None`, когда окна нет. Наблюдаемый выход всей цепочки `say` для тестов и снимков.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn say_line(&self) -> Option<&str> {
        self.say.line()
    }

    /// Что стоит в текстбоксе ПРЯМО СЕЙЧАС — набранная часть строки плюс курсор `_`. Наблюдаемый выход [`crate::logic::say::SayWindow::advance_typing`], где и стоит разбор стратегии `console`.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn say_visible_line(&self) -> Option<String> {
        self.say.visible_line()
    }

    /// Набралась ли реплика целиком.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn say_fully_typed(&self) -> bool {
        self.say.fully_typed()
    }

    /// Путь к портрету открытого окна — `<sys_name>_talk.tga`.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn say_portrait(&self) -> Option<String> {
        self.say.portrait()
    }

    /// ≙ `sub_550FB0` (`0x550FB0`) — единственная «покажи реплику» в образе, до блокирующего вызова
    /// включительно; порядок наблюдаем: камера уезжает к говорящему ДО того, как экран закроет
    /// кадр:
    ///
    /// | # | оригинал | здесь |
    /// |---|---|---|
    /// | 1 | `sub_5C6A50(sys_name)` | [`Self::body_by_sys_name`] |
    /// | 2 | `sub_5CFA30(&tmp, key)` | `SayWindow::phrases` — промах ключа ПОКАЗЫВАЕТСЯ игроком |
    /// | 3 | `sub_52B5B0` + литерал `": "` | [`crate::logic::say::SayRecord::compose`] |
    /// | 4 | `sub_40CE40(vol * 0.5)` | `Self::set_master_volume` |
    /// | 5 | `sub_52B850()->vt[2](e, 0.2f)` | [`Self::center_camera_on_over`] |
    /// | 6 | `sub_48CAC0(wav, "COMMON", 2.0f)` | [`crate::logic::sound::SoundBridge::speak`] |
    /// | 7 | `sub_45D720(экран, &запись)` | [`Self::open_screen`] с кодом 4 |
    ///
    /// `false` — показывать нечего (нет сущности/экрана), акт кончается в том же кадре. ⚠️ Ждать
    /// конца WAV НЕЛЬЗЯ: `sub_45EBF0` результат `sub_48CAC0` не сохраняет, длительность не
    /// опрашивается нигде; звук fire-and-forget.
    pub(in crate::level::scene) fn show_say_window(
        &mut self,
        who: &str,
        phrase_key: &str,
        owner: crate::logic::say::SayOwner,
        speaker: Option<usize>,
    ) -> bool {
        use crate::logic::say::{SayRecord, SPEECH_GROUP, VOLUME_SCALE};
        use crate::logic::screens::GameScreenState;

        // {ДИЗ sub_5D0D00} болтовня получает САМУ сущность (`sub_5C6A30(id)`), а не имя: у десятка полицейских один `sys_name`, и поиск по имени (`sub_5C6A50`, первый по номеру) уводил камеру к чужому. Реплика скрипта идёт по имени.
        let found = speaker.filter(|&index| !self.is_gone(index));
        let Some(body) = found.or_else(|| self.body_by_sys_name(who)) else {
            eprintln!(
                "kdrport level {}: say({who},{phrase_key}) -- нет сущности с таким sys_name; \
                 реплика молча не показывается",
                self.level.name
            );
            return false;
        };
        // Реплика поверх реплики: у оригинала это вложенный `ModalLoop` (жетоны цепляются через `+4`, `sub_4AF750` рекурсивна), но очередь актов стоит на замке `+8`, и второй `SayAct` физически не может начаться — значит, и здесь второго окна быть не может.
        if self.say.window.is_some() {
            eprintln!(
                "kdrport level {}: say({who},{phrase_key}) -- окно реплики уже открыто; это дефект \
                 планировщика, а не данных",
                self.level.name
            );
            return false;
        }
        let phrase = self.say.phrases.say(phrase_key);
        let display = self
            .try_body(body)
            .map(|placement| placement.display_name.clone())
            .unwrap_or_default();
        let record = SayRecord::compose(who, &display, &phrase);

        let before = self.ui.screens.current();
        self.open_screen(GameScreenState::Dialog);
        if self.ui.screens.current() != GameScreenState::Dialog {
            // `DialogScreen.txt` не загрузился — `Self::open_screen` уже сказал об этом. Реплики не будет, и держать очередь ради несуществующего окна нельзя.
            return false;
        }
        self.say.screen_before = before;
        // Портрет `<sys_name>_talk.tga` не назван ни одним виджетом `DialogScreen.txt` (`portrait` там — пустой `widget`, картинку ставит код), поэтому предзагрузка по `ui::screen_assets` его не видит: догружаем лениво, как иконки инвентаря.
        self.ensure_picture(&record.portrait_path());
        crate::logic::say::set_master_volume(VOLUME_SCALE);
        if let Some(position) = self.entity_world_position(body) {
            self.center_camera_on_body_over(position, crate::logic::say::CAMERA_SECONDS);
        }
        // Дескриптор голоса ХРАНИТСЯ: `sub_45EBF0` кладёт ответ `sub_48CAC0` в поле окна `+0x64`, чтобы хвост `sub_45D720` мог его оборвать. Раньше порт стрелял звуком «в никуда», и реплика Бартоломью доигрывала уже на следующей карте.
        if record.has_sound() {
            self.audio.sound.speak(SPEECH_GROUP, &record.sound);
        }
        eprintln!(
            "kdrport level {}: say({who},{phrase_key}) -- {}",
            self.level.name, record.line
        );
        self.say.window = Some(crate::logic::say::SayWindow::new(record, owner));
        true
    }

    /// ≙ `sub_5D0D00` (`0x5D0D00`) — болтовня NPC, когда скрипт про него промолчал:
    ///
    /// ```text
    /// row  = random_phrases[sys_name]                  // sub_5CD4C0, ленивая загрузка
    /// key  = row[фаза][rand() % size]                  // sub_5CF490
    /// показ = sub_550FB0(entity, sub_5CFA30(key))      // ТОТ ЖЕ DialogScreen, что и у say()
    /// ```
    ///
    /// Для игрока неотличима от сюжетной реплики (окно, портрет, озвучка); показ СИНХРОННО из
    /// события разговора мимо очереди актов — убирает за окном [`Self::settle_unowned_line`], не
    /// акт ([`crate::logic::say::SayOwner`]). Три условия оригинала стоят у вызывающего: два —
    /// [`crate::logic::pol::runtime::PolRuntime::talk`], третье у порта вырождено (вступление в
    /// отряд не умеет).
    pub(in crate::level::scene) fn play_random_phrase(&mut self, speaker: usize, sys_name: &str) {
        // Корзина — по ФАЗЕ кампании (`sub_5C6B30` → `GetPhase`), не по эпизоду. У таблицы 1.8
        // (переводчик) ещё и по эпизоду: файл `phrases_<эпизод+1>.txt` {ПСК sub_4FD0F0}.
        let phase =
            crate::logic::campaign::peek(crate::logic::random_phrases::bucket_index).unwrap_or(0);
        let episode = usize::try_from(
            crate::logic::campaign::peek(crate::logic::campaign::Campaign::episode)
                .unwrap_or(0)
                .max(0),
        )
        .unwrap_or(0);
        // Запасная строка 1.8 по роли тела (`+320`, колонка `type` `people.txt`) {ПСК sub_4FDDD0}.
        let role = self
            .try_body(speaker)
            .and_then(|body| body.role)
            .and_then(|role| match role {
                crate::logic::people::PersonRole::Hero => Some("hero"),
                crate::logic::people::PersonRole::Enemy => Some("enemy"),
                crate::logic::people::PersonRole::Civilian => Some("civilian"),
                crate::logic::people::PersonRole::Antihero => Some("antihero"),
                crate::logic::people::PersonRole::Unknown => None,
            });
        // Кубик ОБЩИЙ — `rand()` библиотеки, а не собственный поток порта. {ДИЗ} `sub_5CF490` (`0x5CF490`), хвост выбора фразы: `v9 = (конец - начало) / 12; v10 = rand() % v9`. Никакого `Lehmer` тут нет, это тот же `rand()`, из которого тянут числа звук и экран загрузки. Жребий тратится ДАЖЕ при одном варианте: `rand()` зовётся ДО деления (прежний порт на одном варианте бросок пропускал и сдвигал всё, что читало числа следом).
        let Some(key) = self
            .say
            .pick_chatter(sys_name, (episode, phase), role, &self.level.name)
        else {
            return;
        };
        self.show_say_window(
            sys_name,
            &key,
            crate::logic::say::SayOwner::Chatter,
            Some(speaker),
        );
    }

    /// Прибрать за окном, у которого нет акта-хозяина. Болтовню оригинал показывает синхронно, и громкость возвращает хвост той же `sub_550FB0`; у порта окно живёт до нажатия, а нажатие приходит кадрами позже, поэтому уборку делает кадр. Окно, открытое `PoL::SayAct`, сюда не попадает: за ним приходит сам акт, и делать это дважды нельзя (второй раз вернул бы громкость поверх уже вернувшейся и снял бы чужой экран).
    pub(in crate::level::scene) fn settle_unowned_line(&mut self) {
        let unowned = self.say.has_unowned_line();
        if unowned {
            self.finish_say_window();
        }
    }

    /// ≙ взведение жетона `DialogScreen+92` — то, что делают клик по `back` (`sub_45E870`) и четыре клавиши (`sub_45F6F0`), и НИЧТО другое: ни таймер, ни конец звука. Уборку (громкость, экран) делает [`Self::finish_say_window`] в следующем кадре скриптовой очереди — у оригинала она стоит ПОСЛЕ возврата из вложенного цикла, то есть внутри того же `SayAct::update`. `true`, когда закрывать было что.
    pub(in crate::level::scene) fn close_say_window(&mut self) -> bool {
        self.say.close(&self.level.name)
    }

    /// Скан-код этой клавиши, если она из тех, которыми оригинал закрывает реплику. Перевод `winit` → DIK стоит здесь, а не в [`crate::logic::say`]: тот модуль знает четыре НОМЕРА оригинала (`sub_45F6F0`), и знать про оконную библиотеку ему незачем.
    #[must_use]
    pub(in crate::level::scene) fn say_closing_key(code: KeyCode) -> Option<u8> {
        let dik = match code {
            KeyCode::Escape => 0x01,
            KeyCode::Enter => 0x1C,
            KeyCode::Space => 0x39,
            KeyCode::NumpadEnter => 0x9C,
            _ => return None,
        };
        crate::logic::say::closes_window(dik).then_some(dik)
    }

    /// ≙ хвост `sub_45D720` + хвост `sub_550FB0`: вернуть громкость, вернуть экран, отметить «этот говорил» (`sub_5CECF0`).
    pub(in crate::level::scene) fn finish_say_window(&mut self) {
        // ≙ `0x45DB29..0x45DB42`: `Player::vt[2]` гасит голос и дескриптор освобождается РОВНО при выходе из вложенного цикла, то есть при закрытии окна. Замер владельца по оригиналу («звук прекращается как будто с очень коротким фейдом») оказался прав против отчёта `recon-script-10` §2.2 R10: настоящего затухания в коде нет, короткий спад — снятие голоса микшером без щелчка.
        self.audio.sound.stop_speech();
        crate::logic::say::set_master_volume(1.0);
        // Отметки «этот произнёс реплику» (`sub_5CECF0` → множество `QuestServer+152`) здесь НЕТ, и это не пропуск. Множество гасит болтовню `random_phrases.txt` для того, кто уже сказал сюжетную фразу ВНУТРИ одного события разговора; но у оригинала реплики попадают в ОЧЕРЕДЬ актов и играются кадрами позже, а проверка стоит внутри `sub_5D04B0`, то есть до того, как хоть одна из них показалась. Работает там третье условие — «очередь актов не пуста» (`sub_5C2060`), оно у порта реализовано ([`crate::logic::pol::runtime`]). Зеркало множества, в которое никто не успевает заглянуть, было бы мёртвым кодом.
        // Экран возвращается туда, где был. У оригинала это битовая маска состояний братьев; у порта братьев нет, есть один текущий экран.
        let before = self.say.take_finished();
        if self.ui.screens.current() == crate::logic::screens::GameScreenState::Dialog {
            // Занавес хода ИИ — не рамка из `IN_GAME_SCREENS` (его строит `sub_473E10` и ведёт машина форм), открыватель ему отказывает, и пустая рамка реплики оставалась висеть. {ПСК sub_45D720} хвост возвращает только видимость братьев, флаги мира не трогает — значит, голый `show`.
            if before == crate::logic::screens::GameScreenState::HiddenMovement {
                self.ui.screens.show(before);
            } else {
                self.open_screen(before);
            }
        }
    }
}
