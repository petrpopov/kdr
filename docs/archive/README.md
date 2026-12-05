# Архив разработки KDRPort

Исторические документы описывают состояние проекта на момент написания. Для запуска и настроек используйте [справку](../wiki/README.md), для изменений движка — [обзор возможностей](../ENGINE-FEATURES.md).

## Руководства и планы

- [Прежнее руководство разработчика](DEVELOPMENT.md): сборка, тесты, пути к данным и упаковка.
- [Прежний порядок работы с модулями](00-canonical-module-flow.md).
- [Снимок списка задач](notebook-todo.md): открытые пункты в нём не означают, что работа запланирована.
- [План групповых приказов YOLO](superpowers/plans/2026-10-17-yolo-squad-group-order.md). Результат описан в [спецификации](superpowers/specs/2026-10-17-yolo-squad-group-order-design.md#как-сделано).
- [План: огонь, снаряды и скрытые перемещения](superpowers/plans/2026-12-02-combat-and-hidden-movement.md) и [спецификация](superpowers/specs/2026-12-02-combat-and-hidden-movement-design.md).
- [План поддержки трёх игр (КДР ремастер, КДР 1.8, «Власть Закона»)](multi-game.md).
- Заметки прошлых сессий: [M1](history/SESSION-HANDOFF-M1-EXECUTION.md) и [M2.1](history/NEXT-SESSION-KICKOFF.md).

## Разборы и спецификации подсистем

- [Формат данных доремастера 1.8](preremaster-1.8.md) и [спецификация конвертера 1.8](preremaster-convert-spec.md).
- [Звания и престиж «Власти Закона»](power-of-law-ranks.md).
- [Видео Bink](bink-video.md), [шейдеры (`tcMod` и UV-наборы)](render-tcmod-and-uv-sets.md).
- [Оригинальный формат сохранений `MSAV`](saves-original-format.md).
- [Ход ИИ в тумане войны](spec-ai-turn-fog.md), [окно «Помощника» 1.8](spec-b3a-helper.md).
- Спецификации паритета: [состояние карт](superpowers/specs/2026-09-24-map-state-parity.md), [покрытие скриптов](superpowers/specs/2026-09-24-script-coverage-spec.md).

## Аудиты и проверки

- [Проверка настроек на 11 октября 2026](audit/options-audit-2026-10-11.md).
- [Аудит ключей `system.cfg`](audit/options-keys-audit.md). Текущий каталог — [справочник ключей](../options-keys.md).
- [История отсрочек подключения](history/UNWIRED_WAIVERS.md). Автоматическая проверка читает [действующий реестр](../../crates/kdgame/oracle/UNWIRED_WAIVERS.md).
