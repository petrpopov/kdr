/// Окно реплики и фразовые таблицы: само окно, экран до него, локаль и случайные фразы.
pub(in crate::level::scene) struct SayState {
    /// `Scripts/pol/locale.txt` — текст и озвучка каждой реплики кампании ≙ ленивый синглтон `sub_5C6100`.
    /// На сцене, а не в [`crate::logic::pol::runtime::PolRuntime`] (там своя копия для `addrec`): `say` доходит до уровня через
    /// [`crate::logic::pol::world::ScriptWorld::say_show`] ИЗНУТРИ `runtime::with(...)`, второй заход в тот же `RefCell` невозможен.
    /// Читается один раз на загрузку уровня; промах ключа показывает игроку `No such phrase: <key>` ([`crate::data::locale::Locale::say`]).
    pub(in crate::level::scene) phrases: crate::data::locale::Locale,
    /// `Scripts/pol/random_phrases.txt` — кому какие типовые фразы позволены ≙ ленивый синглтон `dword_71135C` (`sub_5CD4C0`). Пусто — болтовня молчит, как у оригинала без файла.
    pub(in crate::level::scene) random_phrases: crate::logic::random_phrases::RandomPhrases,
    /// Открытое окно реплики ≙ `DialogScreen` в состоянии «жетон `+92` ещё не взведён».
    /// `Some`, пока очередь скриптовых актов заморожена ожиданием игрока ([`crate::logic::pol::act_say`]); закрывают кнопка `back` и четыре клавиши
    /// [`crate::logic::say::CLOSING_KEYS`], таймера и автозакрытия по звуку у оригинала нет.
    pub(in crate::level::scene) window: Option<crate::logic::say::SayWindow>,
    /// Экран, открытый ДО реплики. `{ПСК}` `sub_45D720` запоминает состояние каждого брата-виджета битовой маской и восстанавливает на выходе; у порта «брат» один — текущий экран ([`crate::logic::screens::Screens`]).
    pub(in crate::level::scene) screen_before: crate::logic::screens::GameScreenState,
}

impl SayState {
    /// Строка открытого окна — `«Имя: текст»` целиком; `None`, когда окна нет.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub(in crate::level::scene) fn line(&self) -> Option<&str> {
        self.window
            .as_ref()
            .filter(|window| window.open)
            .map(|window| window.record.line.as_str())
    }

    /// Набранная часть строки плюс курсор `_` ([`crate::logic::say::SayWindow::visible_line`]).
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub(in crate::level::scene) fn visible_line(&self) -> Option<String> {
        self.window
            .as_ref()
            .filter(|window| window.open)
            .map(crate::logic::say::SayWindow::visible_line)
    }

    /// Набралась ли реплика целиком.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub(in crate::level::scene) fn fully_typed(&self) -> bool {
        self.window
            .as_ref()
            .is_some_and(crate::logic::say::SayWindow::fully_typed)
    }

    /// Путь к портрету открытого окна — `<sys_name>_talk.tga`.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub(in crate::level::scene) fn portrait(&self) -> Option<String> {
        self.window
            .as_ref()
            .filter(|window| window.open)
            .map(|window| window.record.portrait_path())
    }

    /// Закрыто ли окно болтовни, за которым нет акта-хозяина (его убирает кадр, см. `GameScene::settle_unowned_line`).
    pub(in crate::level::scene) fn has_unowned_line(&self) -> bool {
        self.window.as_ref().is_some_and(|window| {
            !window.open && window.owner == crate::logic::say::SayOwner::Chatter
        })
    }

    /// Взведение жетона `DialogScreen+92` (`GameScene::close_say_window`): окно перестаёт быть открытым. `true`, когда закрывать было что.
    pub(in crate::level::scene) fn close(&mut self, level_name: &str) -> bool {
        let Some(window) = self.window.as_mut() else {
            return false;
        };
        if !window.open {
            return false;
        }
        window.open = false;
        eprintln!("kdr level {level_name}: окно реплики закрыто игроком");
        true
    }

    /// Снять окно и забрать экран, бывший ДО реплики (поле сбрасывается в `None`) — состояние, которое меняет хвост закрытия окна.
    pub(in crate::level::scene) fn take_finished(
        &mut self,
    ) -> crate::logic::screens::GameScreenState {
        self.window = None;
        let before = self.screen_before;
        self.screen_before = crate::logic::screens::GameScreenState::None;
        before
    }

    /// Выбор фразы болтовни (`GameScene::play_random_phrase`): `rand()` общий, жребий тратится ДАЖЕ при одном варианте. `None` — нечего сказать (причина уже в stderr).
    ///
    /// У таблицы 1.8 (переводчик, колонка `episode`) корзина — по эпизоду и фазе, а пустая по имени
    /// заменяется строкой роли тела `role` (`hero`/`enemy`/`civilian`/`antihero`) {ПСК sub_4FDDD0};
    /// у таблицы ремастера — прежний выбор по эпизоду, без запасной строки.
    pub(in crate::level::scene) fn pick_chatter(
        &self,
        sys_name: &str,
        (episode, phase): (usize, usize),
        role: Option<&str>,
        level_name: &str,
    ) -> Option<String> {
        let mut name = sys_name;
        let mut size = self.random_phrases.bucket_at(name, episode, phase).len();
        if size == 0 && self.random_phrases.is_staged() {
            if let Some(role) = role {
                name = role;
                size = self.random_phrases.bucket_at(name, episode, phase).len();
            }
        }
        if size == 0 {
            eprintln!(
                "kdr level {level_name}: {sys_name} -- нечего сказать: в random_phrases.txt нет строки или \
                 её корзина для эпизода {episode} пуста"
            );
            return None;
        }
        let roll = crate::logic::rng::crt_rand_below(u32::try_from(size).unwrap_or(u32::MAX));
        let bucket = self.random_phrases.bucket_at(name, episode, phase);
        let key = bucket.get(roll as usize % bucket.len()).cloned()?;
        eprintln!(
            "kdr level {level_name}: болтовня {sys_name} -> {key} (эпизод {episode}, фаза {phase}, строка {name}, sub_5D0D00)"
        );
        Some(key)
    }
}
