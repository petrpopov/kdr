//! Слой `corpus`: золотые числа по всей поставке, перебор всех карт/гридов/шейдеров. Нужен `--features corpus` и установка игры.
//! См. `tests/README.md`.

#[path = "../common/mod.rs"]
mod common;

mod crossing_widen_corpus;
mod interface_corpus;
mod level_corpus;
mod logic_population;
mod logic_population_snapshot;
mod shader_corpus;
