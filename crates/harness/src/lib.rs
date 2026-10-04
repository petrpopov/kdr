//! kdr-harness — headless-сценарный прогонщик игры, «Playwright для порта»: те же сцены, ввод и
//! логика, но без окна — свой цикл над [`skin_ui::scene::SceneDriver`] вместо
//! `skin_ui::window::run_scenes`; ввод инжектируется [`skin_ui::window::InputRouter`],
//! offscreen-рендер только по `screenshot`.
//!
//! Модули: [`scenario`] — парсер DSL `.kdr`; [`host`] — загрузка без окна, ввод, снимок мира,
//! скриншоты; [`dsl`] — условия `expect`/`wait until` над снапшотом и трассой; [`runner`] —
//! исполнение шаг за шагом (`report.json` + `report.html` + `trace.jsonl`); [`html`] —
//! `report.html` и `index.html`; [`json`] — минимальный писатель JSON (serde в workspace нет).
//!
//! ```no_run
//! // Прогон из командной строки:
//! //   KDR_GAME_DIR=/Volumes/T7/Games/ParadiseCrackedRemaster \
//! //   cargo run -p kdr-harness -- run harness/scenarios/kdr7_group_vision.kdr
//! ```
pub mod dsl;
pub mod error;
pub mod host;
pub mod html;
pub mod json;
mod parse_cmd;
mod parse_cond;
pub mod runner;
mod sandbox;
pub mod scenario;
mod step;
pub mod syntax;
