//! Интерфейс: окно реплики.

use crate::level::scene::*;

impl GameScene {
    /// **E1:** строка, которую показывает открытое окно реплики, — `«Имя: текст»` целиком.
    /// `None`, когда окна нет. Наблюдаемый выход всей цепочки `say`, для тестов и снимков.
    #[must_use]
    pub fn say_line(&self) -> Option<&str> {
        self.say_window
            .as_ref()
            .filter(|window| window.open)
            .map(|window| window.record.line.as_str())
    }

    /// **L8:** что стоит в текстбоксе ПРЯМО СЕЙЧАС — набранная часть строки плюс курсор `_`.
    /// Наблюдаемый выход [`crate::logic::say::SayWindow::advance_typing`], где и стоит разбор
    /// стратегии `console`.
    #[must_use]
    pub fn say_visible_line(&self) -> Option<String> {
        self.say_window
            .as_ref()
            .filter(|window| window.open)
            .map(crate::logic::say::SayWindow::visible_line)
    }

    /// **L8:** набралась ли реплика целиком.
    #[must_use]
    pub fn say_fully_typed(&self) -> bool {
        self.say_window
            .as_ref()
            .is_some_and(crate::logic::say::SayWindow::fully_typed)
    }

    /// **E1:** путь к портрету открытого окна — `<sys_name>_talk.tga`.
    #[must_use]
    pub fn say_portrait(&self) -> Option<String> {
        self.say_window
            .as_ref()
            .filter(|window| window.open)
            .map(|window| window.record.portrait_path())
    }

    /// **E1** ≙ `sub_550FB0` (`0x550FB0`) — единственная «покажи реплику» во всём образе, до
    /// блокирующего вызова включительно.
    ///
    /// Порядок шагов — оригинала, и он наблюдаем: камера уезжает к говорящему ДО того, как экран
    /// закроет собой кадр, поэтому игрок видит собеседника за окном.
    ///
    /// | # | оригинал | здесь |
    /// |---|---|---|
    /// | 1 | `sub_5C6A50(sys_name)` | [`Self::body_by_sys_name`] |
    /// | 2 | `sub_5CFA30(&tmp, key)` | [`Self::phrases`] — промах ключа ПОКАЗЫВАЕТСЯ игроком |
    /// | 3 | `sub_52B5B0` + литерал `": "` | [`crate::logic::say::SayRecord::compose`] |
    /// | 4 | `sub_40CE40(vol * 0.5)` | [`Self::set_master_volume`] |
    /// | 5 | `sub_52B850()->vt[2](e, 0.2f)` | [`Self::center_camera_on_over`] |
    /// | 6 | `sub_48CAC0(wav, "COMMON", 2.0f)` | [`crate::logic::sound::SoundBridge::speak`] |
    /// | 7 | `sub_45D720(экран, &запись)` | [`Self::open_screen`] с кодом 4 |
    ///
    /// `false` = показывать нечего (нет сущности, нет экрана), и акт кончается в этом же кадре —
    /// молчаливая ветка оригинала.
    ///
    /// ⚠️ **Ждать конца WAV НЕЛЬЗЯ:** `sub_45EBF0` результат `sub_48CAC0` не сохраняет, и
    /// длительность не опрашивается нигде (`recon-script-10-say-and-modality.md` §2.2). Звук здесь
    /// — обычный fire-and-forget, окно живёт своей жизнью.
    pub(in crate::level::scene) fn show_say_window(
        &mut self,
        who: &str,
        phrase_key: &str,
        owner: crate::logic::say::SayOwner,
    ) -> bool {
        use crate::logic::say::{SayRecord, SPEECH_GROUP, VOLUME_SCALE};
        use crate::logic::screens::GameScreenState;

        let Some(body) = self.body_by_sys_name(who) else {
            eprintln!(
                "kdr level {}: say({who},{phrase_key}) -- нет сущности с таким sys_name; \
                 реплика молча не показывается",
                self.level_name
            );
            return false;
        };
        // Реплика поверх реплики: у оригинала это вложенный `ModalLoop` (жетоны цепляются через
        // `+4`, `sub_4AF750` рекурсивна), но очередь актов при этом стоит на замке `+8`, и второй
        // `SayAct` физически не может начаться. Значит и здесь второго окна быть не может.
        if self.say_window.is_some() {
            eprintln!(
                "kdr level {}: say({who},{phrase_key}) -- окно реплики уже открыто; это дефект \
                 планировщика, а не данных",
                self.level_name
            );
            return false;
        }
        let phrase = self.phrases.say(phrase_key);
        let display = self
            .try_body(body)
            .map(|placement| placement.display_name.clone())
            .unwrap_or_default();
        let record = SayRecord::compose(who, &display, &phrase);

        let before = self.screens.current();
        self.open_screen(GameScreenState::Dialog);
        if self.screens.current() != GameScreenState::Dialog {
            // `DialogScreen.txt` не загрузился — `Self::open_screen` уже сказал об этом. Реплики
            // не будет, и держать очередь ради несуществующего окна нельзя.
            return false;
        }
        self.say_screen_before = before;
        // Портрет `<sys_name>_talk.tga` не назван ни одним виджетом `DialogScreen.txt` (там
        // `portrait` — пустой `widget`, картинку ставит код), поэтому предзагрузка по
        // `ui::screen_assets` его не видит: догружаем так же лениво, как иконки инвентаря.
        self.ensure_picture(&record.portrait_path());
        crate::logic::say::set_master_volume(VOLUME_SCALE);
        if let Some(position) = self.entity_world_position(body) {
            self.center_camera_on_body_over(position, crate::logic::say::CAMERA_SECONDS);
        }
        // **L2б:** дескриптор голоса ХРАНИТСЯ — `sub_45EBF0` кладёт ответ `sub_48CAC0` в поле
        // окна `+0x64`, чтобы хвост `sub_45D720` мог его оборвать. До L2б порт стрелял звуком
        // «в никуда», и реплика Бартоломью доигрывала уже на следующей карте.
        if record.has_sound() {
            self.sound.speak(SPEECH_GROUP, &record.sound);
        }
        eprintln!(
            "kdr level {}: say({who},{phrase_key}) -- {}",
            self.level_name, record.line
        );
        self.say_window = Some(crate::logic::say::SayWindow::new(record, owner));
        true
    }

    /// **E4** ≙ `sub_5D0D00` (`0x5D0D00`) — болтовня, которой NPC отвечает, когда скрипт про
    /// него промолчал.
    ///
    /// ```text
    /// row  = random_phrases[sys_name]                  // sub_5CD4C0, ленивая загрузка
    /// key  = row[эпизод][rand() % size]                // sub_5CF490
    /// показ = sub_550FB0(entity, sub_5CFA30(key))      // ТОТ ЖЕ DialogScreen, что и у say()
    /// ```
    ///
    /// С точки зрения игрока болтовня неотличима от сюжетной реплики — окно, портрет, озвучка те
    /// же. Отличие ровно одно и внутреннее: показ идёт **синхронно из события разговора**, минуя
    /// очередь актов, поэтому убирать за окном будет [`Self::settle_unowned_line`], а не акт
    /// ([`crate::logic::say::SayOwner`]).
    ///
    /// Три условия, при которых оригинал сюда доходит (`recon-script-05-dialogs.md` §2.7), стоят у
    /// вызывающего: два в [`crate::logic::pol::runtime::PolRuntime::talk`], третье — у порта
    /// вырождено (предлагать вступить в отряд он не умеет вовсе).
    pub(in crate::level::scene) fn play_random_phrase(&mut self, sys_name: &str) {
        let episode = crate::logic::campaign::peek(crate::logic::campaign::Campaign::episode)
            .unwrap_or(0)
            .max(0);
        let episode = usize::try_from(episode).unwrap_or(0);
        // Кубик ОБЩИЙ — `rand()` библиотеки, а не свой поток порта.
        // [ДИЗ] `sub_5CF490` (`0x5CF490`), хвост выбора фразы: `v9 = (конец - начало) / 12;
        // v10 = rand() % v9`. Никакого `Lehmer` тут нет, и это тот же `rand()`, из которого тянут
        // числа звук и экран загрузки.
        // ⛔ И жребий тратится ДАЖЕ при одном варианте: `rand()` зовётся ДО деления. Прежний порт
        // на одном варианте бросок пропускал и тем сдвигал всё, что читало числа следом.
        let size = self.random_phrases.bucket(sys_name, episode).len();
        if size == 0 {
            eprintln!(
                "kdr level {}: {sys_name} -- нечего сказать: в random_phrases.txt нет строки или \
                 её корзина для эпизода {episode} пуста",
                self.level_name
            );
            return;
        }
        let roll = crate::logic::rng::crt_rand_below(u32::try_from(size).unwrap_or(u32::MAX));
        let Some(key) = self
            .random_phrases
            .pick(sys_name, episode, roll)
            .map(str::to_owned)
        else {
            return;
        };
        eprintln!(
            "kdr level {}: болтовня {sys_name} -> {key} (эпизод {episode}, sub_5D0D00)",
            self.level_name
        );
        self.show_say_window(sys_name, &key, crate::logic::say::SayOwner::Chatter);
    }

    /// **E4:** прибрать за окном, у которого нет акта-хозяина.
    ///
    /// Болтовню оригинал показывает синхронно, и громкость возвращает хвост той же `sub_550FB0`.
    /// У порта окно живёт до нажатия, а нажатие приходит кадрами позже — значит уборку делает
    /// кадр. Окно, открытое `PoL::SayAct`, сюда не попадает: за ним приходит сам акт, и делать это
    /// дважды нельзя (второй раз вернул бы громкость поверх уже вернувшейся и снял бы чужой экран).
    pub(in crate::level::scene) fn settle_unowned_line(&mut self) {
        let unowned = self.say_window.as_ref().is_some_and(|window| {
            !window.open && window.owner == crate::logic::say::SayOwner::Chatter
        });
        if unowned {
            self.finish_say_window();
        }
    }

    /// **E1** ≙ взведение жетона `DialogScreen+92` — то, что делают клик по `back`
    /// (`sub_45E870`) и четыре клавиши (`sub_45F6F0`), и НИЧТО другое: ни таймер, ни конец звука.
    ///
    /// Уборку (громкость, экран) делает не это, а [`Self::finish_say_window`] в следующем кадре
    /// скриптовой очереди — потому что у оригинала она стоит ПОСЛЕ возврата из вложенного цикла,
    /// то есть внутри того же `SayAct::update`.
    ///
    /// `true`, когда закрывать было что.
    pub(in crate::level::scene) fn close_say_window(&mut self) -> bool {
        let Some(window) = self.say_window.as_mut() else {
            return false;
        };
        if !window.open {
            return false;
        }
        window.open = false;
        eprintln!(
            "kdr level {}: окно реплики закрыто игроком",
            self.level_name
        );
        true
    }

    /// **E1:** скан-код этой клавиши, если она из тех, которыми оригинал закрывает реплику.
    ///
    /// Перевод `winit` → DIK стоит здесь, а не в [`crate::logic::say`]: тот модуль знает четыре
    /// НОМЕРА оригинала (`sub_45F6F0`), и знать про оконную библиотеку ему незачем.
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

    /// **E1** ≙ хвост `sub_45D720` + хвост `sub_550FB0`: вернуть громкость, вернуть экран,
    /// отметить «этот говорил» (`sub_5CECF0`).
    pub(in crate::level::scene) fn finish_say_window(&mut self) {
        // **L2/L2б** ≙ `0x45DB29..0x45DB42`: `Player::vt[2]` гасит голос и дескриптор
        // освобождается — РОВНО при выходе из вложенного цикла, то есть при закрытии окна.
        // Замер владельца по оригиналу 2026-08-19 («звук прекращается как будто с очень коротким
        // фейдом») оказался прав против отчёта `recon-script-10` §2.2 R10; настоящего затухания в
        // коде нет, короткий спад — снятие голоса микшером без щелчка.
        self.sound.stop_speech();
        crate::logic::say::set_master_volume(1.0);
        // ⛔ Отметки «этот произнёс реплику» (`sub_5CECF0` → множество `QuestServer+152`) здесь
        // НЕТ, и это не пропуск. Множество гасит болтовню `random_phrases.txt` для того, кто уже
        // сказал сюжетную фразу ВНУТРИ одного события разговора; но у оригинала реплики попадают в
        // ОЧЕРЕДЬ актов и играются кадрами позже, а проверка стоит внутри `sub_5D04B0`, то есть до
        // того, как хоть одна из них показалась. Работает там третье условие — «очередь актов не
        // пуста» (`sub_5C2060`), и оно у порта реализовано ([`crate::logic::pol::runtime`]).
        // Заводить зеркало множества, в которое никто не успевает заглянуть, — ровно тот мёртвый
        // код, который ловит `docs/REGLAMENT.md` §6, дефект 1.
        self.say_window = None;
        // Экран возвращается туда, где был. У оригинала это битовая маска состояний братьев; у
        // порта братьев нет, есть один текущий экран.
        let before = self.say_screen_before;
        self.say_screen_before = crate::logic::screens::GameScreenState::None;
        if self.screens.current() == crate::logic::screens::GameScreenState::Dialog {
            self.open_screen(before);
        }
    }
}
