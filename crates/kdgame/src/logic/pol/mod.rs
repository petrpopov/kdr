//! `PoL::` — скриптовый движок кампании внутри `kdgame.exe`: квесты, триггеры, акты. Оригинал
//! читает `Scripts/acts/*.act` (53 файла, 18 с живым кодом) и ведёт по ним кампанию: выдачу
//! квестов, реакции на разговоры, ролики, награды, замки уровней. `PoL` — `Power of Law`,
//! крупнейшая логическая группа образа (~110 классов).
//!
//! # Submodules
//!
//! | module | what it is | original |
//! |---|---|---|
//! | [`lex`] | tokenizer: 103 keywords, CP1251, `/* */` and `//` | `ActScriptLexer`, `sub_5F9330` |
//! | [`ast`] | the syntax tree, numbered like the original's imaginary tokens 4..=125 | `off_7097F8` |
//! | [`parse()`] | recursive descent over the EBNF | `ActScriptParser`, `sub_6105E0` |
//! | [`act`] | the ten-slot act interface, `&`/`\|`, `sscene`, and a stub per verb | `PoL::*Act`, ~40 classes |
//! | [`act_world`] | what `exp`/`give`/`money`/`alignment` do TO the level | `PoL::GiveExpAct` &co. |
//! | [`act_entity`] | what `spawnz`/`disappear`/`destruct`/`open`/`close`/`*_hero` do to the level | `PoL::{Spawn,Disappear,Destruct,Door,Hero}Act` |
//! | [`act_move`] | the six walking verbs | `PoL::MovePersonAct`, `0x633810`/`0x633AB0` |
//! | [`act_say`] | `say` — waits for the player and freezes the whole queue | `PoL::SayAct`, `0x62FCD0` |
//! | [`act_campaign`] | `enable_level`/`disable_level`, `phase`, `level`, `movie`, `wingame`/`loosegame` | wrappers over the spawner's slots 3/7/8/10 |
//! | [`sched`] | the queue of top-level acts; only its head runs | `sub_5C27D0`, singleton `dword_7112C0` |
//! | [`registry`] | one namespace for the campaign, name resolution as a phase | `dword_711328` |
//! | [`cond`], [`counter`], [`signal`] | the subscription graph and its leaves | `PoL::Condition` &co. |
//! | [`act_cam`] | what `camfocus`/`camfollow` do to the CAMERA | `PoL::{CameraFocus,CamFollow}Act` |
//! | [`death_place`] | where each named body died (`camfocus`'s second resolution step) | `PoL::TaskDatabase + 0x3C` |
//! | [`journal`] | the quest log `addrec`/`eraserec` write | `DiaryManagerImp`, `sub_5CB7C0` |
//! | [`quest`] | the ten-state machine, its five handler edges and `qsend` | `PoL::Quest`, `sub_625E10` |
//! | [`task`] | the completion criteria a quest is built out of | `PoL::Task` + 5 subclasses |
//! | [`runtime`] | **the seam into the running game** — load, tick, signals | `sub_5C8420` |
//! | [`story_exit`] | YOLO «финал миссии по разговору»: проверенные финалы ВЗ | — |
//! | [`world`] | **the seam into the LEVEL** — what an act may touch | `sub_5C6A50`, `dword_70FD74`, `sub_576080`, `sub_5CA090`, `dword_70D3F4` |
//!
//! # Два факта о языке, которые легко понять наоборот
//!
//! * **`&` — ПОСЛЕДОВАТЕЛЬНО, `|` — ПАРАЛЛЕЛЬНО** (токены 154 и 153); `&` ещё и связывает ТУГО, оба
//!   правоассоциативны.
//! * По обе стороны `:` они значат разное: логика в условии, композиция во времени в акте;
//!   [`ast::CondExpr`] и [`ast::ActExpr`] — разные типы.
//!
//! # Загрузка
//!
//! Оригинал разбирает весь каталог ОДИН раз в конструкторе `Shell` (`sub_5C8420`, из `sub_4AE070`),
//! сортирует файлы `std::sort`, парсит всё в ОДНО пространство имён, ссылки между файлами разрешает
//! отдельным проходом; на уровень или «новую игру» ничего не перечитывается — это [`runtime`].
//! Порядок загрузки не менять: условие, уже истинное в момент построения графа, не срабатывает,
//! поэтому скрипты должны быть разобраны ДО объявления уровня, а автоматическая проверка этого не
//! увидит.

pub mod act;
pub mod act_cam;
pub mod act_campaign;
pub mod act_entity;
pub mod act_move;
pub mod act_port;
pub mod act_say;
pub mod act_shoot;
pub mod act_world;
pub mod ast;
pub mod cond;
pub mod counter;
pub mod death_place;
pub mod hero_tally;
pub mod journal;
pub mod lex;
pub mod parse;
pub mod quest;
pub mod quiet_talk;
pub mod registry;
pub mod report;
pub mod runtime;
pub mod saves;
pub mod sched;
pub mod signal;
pub mod story_exit;
pub mod task;
pub mod world;

#[cfg_attr(
    not(feature = "internals"),
    expect(unused_imports, reason = "публичный путь для тестов и harness")
)]
pub use ast::{Decl, DeclKind, Script};
#[cfg_attr(
    not(feature = "internals"),
    expect(unused_imports, reason = "публичный путь для тестов и harness")
)]
pub use parse::{parse, parse_str};
