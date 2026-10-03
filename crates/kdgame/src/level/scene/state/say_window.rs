use crate::level::scene::*;

/// Окно реплики и фразовые таблицы: само окно, экран до него, локаль и случайные фразы.
pub(in crate::level::scene) struct SayState {
    /// `Scripts/pol/locale.txt` — текст и озвучка каждой реплики кампании ≙ ленивый синглтон `sub_5C6100`.
    /// На сцене, а не в [`crate::logic::pol::runtime::PolRuntime`] (там своя копия для `addrec`): `say` доходит до уровня через
    /// [`crate::logic::pol::world::ScriptWorld::say_show`] ИЗНУТРИ `runtime::with(...)`, второй заход в тот же `RefCell` невозможен.
    /// Читается один раз на загрузку уровня; промах ключа показывает игроку `No such phrase: <key>` ([`crate::logic::locale::Locale::say`]).
    pub(in crate::level::scene) phrases: crate::logic::locale::Locale,
    /// `Scripts/pol/random_phrases.txt` — кому какие типовые фразы позволены ≙ ленивый синглтон `dword_71135C` (`sub_5CD4C0`). Пусто — болтовня молчит, как у оригинала без файла.
    pub(in crate::level::scene) random_phrases: crate::logic::random_phrases::RandomPhrases,
    /// Открытое окно реплики ≙ `DialogScreen` в состоянии «жетон `+92` ещё не взведён».
    /// `Some`, пока очередь скриптовых актов заморожена ожиданием игрока ([`crate::logic::pol::act_say`]); закрывают кнопка `back` и четыре клавиши
    /// [`crate::logic::say::CLOSING_KEYS`], таймера и автозакрытия по звуку у оригинала нет.
    pub(in crate::level::scene) window: Option<crate::logic::say::SayWindow>,
    /// Экран, открытый ДО реплики. `[ПСК]` `sub_45D720` запоминает состояние каждого брата-виджета битовой маской и восстанавливает на выходе; у порта «брат» один — текущий экран ([`crate::logic::screens::Screens`]).
    pub(in crate::level::scene) screen_before: crate::logic::screens::GameScreenState,
}
