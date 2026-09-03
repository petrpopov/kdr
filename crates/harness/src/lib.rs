//! kdr-harness — headless-сценарный прогонщик игры, «Playwright для порта».
//!
//! Тот же самый игра (те же сцены, тот же ввод, та же логика), но без окна: вместо
//! `skin_ui::window::run_scenes` крутится свой цикл над [`skin_ui::scene::SceneDriver`],
//! события ввода инжектируются тем же транслятором [`skin_ui::window::InputRouter`],
//! а offscreen-рендер делается ТОЛЬКО по команде `screenshot`.
//!
//! # Что где живёт
//!
//! * [`scenario`] — парсер DSL внешних текстовых сценариев (`.kdr`);
//! * [`host`] — headless-хост: загрузка игры без окна (boot как `shell::app::run`, но
//!   со своим циклом), инжект ввода, снимок мира, скриншоты;
//! * [`dsl`] — вычисление условий `expect`/`wait until` над снапшотом и трассой;
//! * [`runner`] — исполнение сценария шаг за шагом, отчёт `report.json` + `report.html` +
//!   `trace.jsonl`;
//! * [`html`] — человекочитаемые отчёты: `report.html` прогона и сводный `index.html`;
//! * [`json`] — минимальный писатель JSON (в workspace нет serde, и тащить его ради
//!   двух файлов отчёта незачем).
//!
//! ```no_run
//! // Прогон из командной строки:
//! //   KDR_GAME_DIR=/Volumes/T7/Games/ParadiseCrackedRemaster \
//! //   cargo run -p kdr-harness -- run harness/scenarios/kdr7_group_vision.kdr
//! ```
pub mod dsl;
pub mod host;
pub mod html;
pub mod json;
pub mod runner;
pub mod scenario;
