# KDR-95: тактические слои (сетка хексов) видны всегда; L развязана

Дата: 2026-09-06. Разведка: `docs/audit/kdr95-grid-vs-visibility-zones.md` +
`docs/audit/recon-tactical-markers.md` §6–7.

## Постановка (владелец, через координатора)

KDR-89 склеила две разные подсистемы оригинала: слой тактических меток (сетка хексов)
стала «слоем L» со стартом «выключен» — сетка исчезла из игры. СЕТКА и ЗОНЫ ВИДИМОСТИ —
разные вещи: сетка видна постоянно (клавиши у неё нет), L — белые линии конусов.

## Откуда зовётся

- Слой в кадр: `GameScene::render` → push в `GpuLevel::set_grid_overlay`
  (`scene.rs`, блок `if self.grid_overlay_dirty`).
- Ввод: `GameScene::on_event` → ветка `UiEvent::Key`, `KeyCode::KeyL` (`scene.rs:32068`);
  кнопка панели: `hud::button_action(9)` → `HudAction::ToggleVisibility`
  (`scene.rs`, `match action`).
- Шов приёмки: `GameScene::debug_grid_overlay_visible` ← `kdr-harness` `expect grid`.

## Устройство оригинала ([ДИЗ], кратко; полностью — аудит-отчёт)

1. Слои меток: `sub_547BB0`/`sub_522910` — 4 контекстных слоя; `joint` включается при
   входе в уровень (`0x50E61B`, `0x50F5E4`) и не гасится ничем; глобального гейта и
   клавиши нет.
2. Конусы (белые линии, `purewhite`): флаг `sub_547CC0(0, …)`, каждый кадр =
   `(GameForm+40 & 2) || L_удержана` (пролог `sub_56A420`); кнопка 9 = `sub_56B670`
   (`xor 2` — липкий бит), L = hold (`0x70DC88+0x26`).

## Решения порта

- Общий гейт `grid_overlay_visible` СНИМАЕТСЯ (это выдумка F8/KeyG, к оригиналу не
  привязана ничем). Поле удаляется; слои пушатся всегда.
- `debug_grid_overlay_visible` остаётся швом сценария, отвечает «всегда да» — по
  устройству оригинала (отключаемости нет).
- Ветка `KeyCode::KeyL` в `on_event` удаляется: конусов в порту нет, L ничего не рисует
  (расхождение в `KNOWN_DIVERGENCES`, задача конусов отдельная).
- `HudAction::ToggleVisibility`: моделируется липкий бит конусов
  (`visibility_zones_sticky`), виден как нажатое состояние кнопки 9
  (`HudState::visibility_shown`, ≙ `sub_466610(…, 9, бит)`); ничего не рисует.

## Приёмка

Сценарий `crates/harness/scenarios/kdr89_hexgrid.kdr` (переписывается под новую правду):
на входе в уровень `expect grid on`; `press L` / `press L down` / `press L up` / пауза —
`expect grid on` после каждого шага (L сетку не меняет).
