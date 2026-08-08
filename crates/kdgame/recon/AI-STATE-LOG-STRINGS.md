# Словарь состояний ИИ — снят из `kdgame.exe`, дословно

_Сгенерировано `tools/gen_ai_state_strings.py` из образа (`.data`/`.rdata`), кодировка cp1251._

Каждая строка — **отдельная ветка кода**, которую автор движка подписал сам. Это не наша
реконструкция: узел печатает эту строку ровно в той ветке, где меняет состояние.
Поэтому список работает как спецификация поведения — сверяться с ним дешевле, чем
перечитывать псевдокод.

| префикс | класс узла | vtable |
|---|---|---|
| `|F|` | `FixedEnemyNode` | `0x695BA0` |
| `|P|` | `PatrolEnemyNode` | `0x6960B8` |
| `|A|` | `AssaultEnemyNode` | `0x69688C` |
| `|FT|` | `FixedTechEnemyNode` | `0x696E78` |
| `|PT|` | `PatrolTechEnemyNode` | `0x69709C` |
| `|AT|` | `AssaultTechEnemyNode` | `0x6974AC` |
| `|ABOT|` | `AdvertisingBotNode` | `0x695434` |
| `|TBOT|` | `TradingBotNode` | `0x69545C` |
| `|RBOT|` | `RepairBotNode` | `0x695484` |


## `|ABOT|` — `AdvertisingBotNode`

| адрес | строка |
|---|---|
| `0x695510` | |ABOT|thinkSearching: вижу цель - в атаку |
| `0x69553C` | |ABOT|thinkSearching: дошел до точки - выбираю новую |
| `0x695574` | |ABOT|thinkSearching: кончились мувпоинты |
| `0x6955A0` | |ABOT|thinkSearching: иду в заданную точку |
| `0x6955CC` | |ABOT|thinkSearching: заданная точка не достижима |
| `0x695600` | |ABOT|thinkAttack: прошло три тура - на отдых |
| `0x695630` | |ABOT|thinkAttack: цель ушла или погибла - на отдых |
| `0x695664` | |ABOT|thinkAttack: закончились мувпониты |
| `0x695690` | |ABOT|thinkAttack: идем к цели |
| `0x6956B0` | |ABOT|thinkAttack: к цели нельзя подойти - на отдых |
| `0x6956E4` | |ABOT|thinkRest: на поиск новой цели! |
| `0x69570C` | |ABOT|thinkRest: отдыхаем |

## `|TBOT|` — `TradingBotNode`

| адрес | строка |
|---|---|
| `0x695738` | |TBOT|thinkSearching: вижу цель - в атаку |
| `0x695764` | |TBOT|thinkSearching: дошел до точки - выбираю новую |
| `0x69579C` | |TBOT|thinkSearching: мне некуда ходить!!! |
| `0x6957C8` | |TBOT|thinkSearching: кончились мувпоинты |
| `0x6957F4` | |TBOT|thinkSearching: иду в заданную точку |
| `0x695820` | |TBOT|thinkSearching: заданная точка не достижима |
| `0x695854` | |TBOT|thinkAttack: прошло три тура - на отдых |
| `0x695884` | |TBOT|thinkAttack: цель ушла или погибла - на отдых |
| `0x6958B8` | |TBOT|thinkAttack: закончились мувпониты |
| `0x6958E4` | |TBOT|thinkAttack: идем к цели |
| `0x695904` | |TBOT|thinkAttack: к цели нельзя подойти - на отдых |
| `0x695938` | |TBOT|thinkRest: на поиск новой цели! |
| `0x695960` | |TBOT|thinkRest: отдыхаем |

## `|RBOT|` — `RepairBotNode`

| адрес | строка |
|---|---|
| `0x69598C` | |RBOT|thinkGoing: дошел до точки - выбираю новую |
| `0x6959C0` | |RBOT|thinkGoing: мне некуда ходить!!! |
| `0x6959E8` | |RBOT|thinkGoing: кончились мувпоинты |
| `0x695A10` | |RBOT|thinkGoing: иду в заданную точку |
| `0x695A38` | |RBOT|thinkGoing: заданная точка не достижима |
| `0x695A68` | |RBOT|thinkAttack: прошло три тура - переход |
| `0x695A98` | |RBOT|thinkAttack: закончились мувпониты |
| `0x695AC4` | |RBOT|thinkAttack:  будем стрелять |
| `0x695AE8` | |RBOT|thinkAttack:  выстрел пошел!!! |
| `0x695B10` | |RBOT|thinkAttack: стрелять нельзя:  |

## `|F|` — `FixedEnemyNode`

| адрес | строка |
|---|---|
| `0x695BE8` | |F|thinkBase: надо искать пушку! |
| `0x695C0C` | |F|thinkBase: я увидел врага! |
| `0x695C2C` | |F|thinkBase: моя команда засекла врага! |
| `0x695C58` | |F|thinkBase: еще не время обернуться |
| `0x695C80` | |F|thinkBase: пора оборачиваться |
| `0x695CA4` | |F|thinkLookRound: я увидел врага! |
| `0x695CC8` | |F|thinkLookRound: моя команда засекла врага! |
| `0x695CF8` | |F|thinkLookRound: закончен первый прием разворота |
| `0x695D2C` | |F|thinkLookRound: закончен второй прием разворота |
| `0x695D60` | |F|thinkLookRound: полностью закончил разворот |
| `0x695D90` | |F|thinkLookRound: не хватило мувпоинтов - продолжим на следющий ход |
| `0x695DD8` | |F|thinkAttack: надо искать пушку! |
| `0x695DFC` | |F|thinkAttack: врагов нет - на базу |
| `0x695E24` | |F|thinkAttack: выбираем лучшую точку и идем в нее |
| `0x695E58` | |F|thinkAttack: закончились мувпоинты |
| `0x695E80` | |F|thinkAttack: сработала реакция или увидел нового врага |
| `0x695EC0` | |F|thinkAttack: нет линии огня - добавляем врага в список игнорирования |
| `0x695F08` | |F|thinkAttack: а мы его шилдом! |
| `0x695F2C` | |F|thinkAttack: будем стрелять, если это возможно! |
| `0x695F60` | |F|thinkAttack: стрелять нельзя:  |
| `0x695F84` | |F|thinkReturn2Base: пришли в базовую точку |
| `0x695FB0` | |F|thinkReturn2Base: закончились мувпоинты |
| `0x695FDC` | |F|thinkReturn2Base: пришли в базовое поле |
| `0x696008` | |F|thinkReturn2Base: не могу дойти даже до базового поля! |
| `0x696044` | |F|thinkWeaponSearch: не хватило мувпоинтов |
| `0x696070` | |F|thinkWeaponTake: не хватило мувпоинтов |

## `|P|` — `PatrolEnemyNode`

| адрес | строка |
|---|---|
| `0x696100` | |P|thinkPatrol: надо искать пушку! |
| `0x696124` | |P|thinkPatrol: я увидел врага! |
| `0x696144` | |P|thinkPatrol: в меня стреляли - будем преследовать |
| `0x69617C` | |P|thinkPatrol: мне сообщили о враге |
| `0x6961A4` | |P|thinkPatrol: нужно лечить |
| `0x6961C4` | |P|thinkPatrol: увидел на уровне оружие, патроны или аптечку |
| `0x696204` | |P|thinkPatrol: дошел до заданной точки - выбирает новую |
| `0x696240` | |P|thinkPatrol: мне некуда ходить!!! |
| `0x696268` | |P|thinkPatrol: не хватило мувпоинтов |
| `0x696290` | |P|thinkPatrol: идем в заданную точку |
| `0x6962B8` | |P|thinkAttack: надо искать пушку! |
| `0x6962DC` | |P|thinkAttack: врагов нет - будем преследовать последнего |
| `0x696318` | |P|thinkAttack: выбираем лучшую точку и идем в нее |
| `0x69634C` | |P|thinkAttack: закончились мувпоинты |
| `0x696374` | |P|thinkAttack: сработала реакция или увидел нового врага |
| `0x6963B0` | |P|thinkAttack: нет линии огня - добавляем врага в список игнорирования |
| `0x6963F8` | |P|thinkAttack: подойдем поближе |
| `0x69641C` | |P|thinkAttack: будем стрелять, если это возможно! |
| `0x696450` | |P|thinkAttack: нельзя кинуть гранату:  |
| `0x696478` | |P|thinkAttack: стрелять нельзя:  |
| `0x6964A0` | |P|thinkWeaponSearch: недалеко есть оружие - переход к его захвату! |
| `0x6964E4` | |P|thinkWeaponSearch: дошел до заданной точки - выбирает новую |
| `0x696524` | |P|thinkWeaponSearch: мне некуда ходить!!! |
| `0x696550` | |P|thinkWeaponSearch: не хватило мувпоинтов |
| `0x69657C` | |P|thinkWeaponSearch: идем в заданную точку |
| `0x6965A8` | |P|thinkThingTake: я увидел врага! |
| `0x6965D0` | |P|thinkThingTake: мы подошли к валяющимся вещам - возьмем что сможем |
| `0x696618` | |P|thinkThingTake: в меня стреляли - будем преследовать |
| `0x696650` | |P|thinkThingTake: мне сообщили о враге |
| `0x696678` | |P|thinkThingTake: нужно лечить |
| `0x696698` | |P|thinkThingTake: не хватило мувпоинтов |
| `0x6966C4` | |P|thinkWeaponTake: не хватило мувпоинтов |
| `0x6966F0` | |P|thinkCure: я увидел врага! |
| `0x696710` | |P|thinkCure: в меня стреляли - будем преследовать |
| `0x696744` | |P|thinkCure: мне сообщили о враге |
| `0x696768` | |P|thinkCure: некого или нечем лечить |
| `0x696790` | |P|thinkCure: лечим |
| `0x6967A4` | |P|thinkCure: не хватило мувпоинтов |
| `0x6967C8` | |P|thinkPursuit: я увидел врага! |
| `0x6967EC` | |P|thinkPursuit: не хватило мувпоинтов |
| `0x696814` | |P|thinkPursuit: никого не догнал - будем патрулировать |
| `0x69684C` | |P|thinkPursuit: идем в заданную точку |

## `|A|` — `AssaultEnemyNode`

| адрес | строка |
|---|---|
| `0x6968F0` | |A|thinkWeaponSearch: недалеко есть оружие - переход к его захвату! |
| `0x696934` | |A|thinkLookRound: в меня стреляли - будем преследовать |
| `0x69696C` | |A|thinkLookRound: мне сообщили о враге |
| `0x696994` | |A|thinkFixed: надо искать пушку! |
| `0x6969B8` | |A|thinkFixed: я увидел врага! |
| `0x6969D8` | |A|thinkFixed: еще не время обернуться |
| `0x696A00` | |A|thinkFixed: пора оборачиваться |
| `0x696A24` | |A|thinkLookRound: я увидел врага! |
| `0x696A48` | |A|thinkLookRound: закончен первый прием разворота |
| `0x696A7C` | |A|thinkLookRound: закончен второй прием разворота |
| `0x696AB0` | |A|thinkLookRound: полностью закончил разворот |
| `0x696AE0` | |A|thinkLookRound: не хватило мувпоинтов |
| `0x696B0C` | |A|thinkAttack: надо искать пушку! |
| `0x696B30` | |A|thinkAttack: врагов нет - будем преследовать последнего |
| `0x696B6C` | |A|thinkAttack: закончились мувпоинты |
| `0x696B94` | |A|thinkAttack: сработала реакция или увидел нового врага |
| `0x696BD0` | |A|thinkAttack: нет линии огня - добавляем врага в список игнорирования |
| `0x696C18` | |A|thinkAttack: подойдем поближе |
| `0x696C3C` | |A|thinkAttack: будем стрелять, если это возможно! |
| `0x696C70` | |A|thinkAttack: нельзя кинуть гранату:  |
| `0x696C98` | |A|thinkAttack: стрелять нельзя:  |
| `0x696CBC` | |A|thinkWeaponSearch: дошел до заданной точки - выбирает новую |
| `0x696CFC` | |A|thinkWeaponSearch: мне некуда ходить!!! |
| `0x696D28` | |A|thinkWeaponSearch: не хватило мувпоинтов |
| `0x696D54` | |A|thinkWeaponSearch: идем в заданную точку |
| `0x696D80` | |A|thinkWeaponTake: не хватило мувпоинтов |
| `0x696DAC` | |A|thinkPursuit: я увидел врага! |
| `0x696DD0` | |A|thinkPursuit: не хватило мувпоинтов |
| `0x696DF8` | |A|thinkPursuit: никого не догнал - переход стационарное состояние |
| `0x696E3C` | |A|thinkPursuit: идем в заданную точку |

## `|FT|` — `FixedTechEnemyNode`

| адрес | строка |
|---|---|
| `0x696EB8` | |FT|thinkBase: я увидел врага! |
| `0x696ED8` | |FT|thinkBase: моя команда засекла врага! |
| `0x696F04` | |FT|thinkBase: никого нет |
| `0x696F20` | |FT|thinkAttack: врагов нет - на базу |
| `0x696F48` | |FT|thinkAttack: закончились мувпоинты |
| `0x696F70` | |FT|thinkAttack: нет линии огня - добавляем врага в список игнорирования |
| `0x696FBC` | |FT|thinkAttack: будем стрелять, если это возможно! |
| `0x696FF0` | |FT|thinkAttack: стрелять нельзя:  |
| `0x697014` | |FT|thinkRotate2Base: развернута |
| `0x697038` | |FT|thinkRotate2Base: закончились мувпоинты |
| `0x697064` | |FT|thinkRotate2Base: разворачиваемся... |

## `|PT|` — `PatrolTechEnemyNode`

| адрес | строка |
|---|---|
| `0x6970E8` | |PT|thinkPatrol: я увидела врага! |
| `0x69710C` | |PT|thinkPatrol: в меня стреляли - будем преследовать |
| `0x697144` | |PT|thinkPatrol: мне сообщили о враге |
| `0x69716C` | |PT|thinkPatrol: дошла до заданной точки - выбирает новую |
| `0x6971A8` | |PT|thinkPatrol: мне некуда ходить!!! |
| `0x6971D0` | |PT|thinkPatrol: не хватило мувпоинтов |
| `0x6971F8` | |PT|thinkPatrol: идем в заданную точку |
| `0x697220` | |PT|thinkAttack: нет оружия - будем преследовать |
| `0x697254` | |PT|thinkAttack: врагов нет - будем преследовать последнего |
| `0x697290` | |PT|thinkAttack: выбираем лучшую точку и идем в нее |
| `0x6972C4` | |PT|thinkAttack: закончились мувпоинты |
| `0x6972EC` | |PT|thinkAttack: сработала реакция или увидел нового врага |
| `0x697328` | |PT|thinkAttack: нет линии огня - добавляем врага в список игнорирования |
| `0x697374` | |PT|thinkAttack: подойдем поближе |
| `0x697398` | |PT|thinkAttack: будем стрелять, если это возможно! |
| `0x6973CC` | |PT|thinkAttack: стрелять нельзя:  |
| `0x6973F0` | |PT|thinkPursuit: я увиделa врага! |
| `0x697414` | |PT|thinkPursuit: не хватило мувпоинтов |
| `0x69743C` | |PT|thinkPursuit: никого не догналa - будем патрулировать |
| `0x697478` | |PT|thinkPursuit: идем в заданную точку |

## `|AT|` — `AssaultTechEnemyNode`

| адрес | строка |
|---|---|
| `0x6974FC` | |AT|thinkFixed: я увидела врага! |
| `0x697520` | |AT|thinkFixed: в меня стреляли - будем преследовать |
| `0x697558` | |AT|thinkFixed: мне сообщили о враге |
| `0x697580` | |AT|thinkFixed: не хватило мувпоинтов |
| `0x6975A8` | |AT|thinkFixed: идем в заданную точку |
| `0x6975D0` | |AT|thinkAttack: нет оружия - будем преследовать |
| `0x697604` | |AT|thinkAttack: врагов нет - будем преследовать последнего |
| `0x697640` | |AT|thinkAttack: выбираем лучшую точку и идем в нее |
| `0x697674` | |AT|thinkAttack: закончились мувпоинты |
| `0x69769C` | |AT|thinkAttack: сработала реакция или увидел нового врага |
| `0x6976D8` | |AT|thinkAttack: нет линии огня |
| `0x6976F8` | |AT|thinkAttack: подойдем поближе |
| `0x69771C` | |AT|thinkAttack: будем стрелять, если это возможно! |
| `0x697750` | |AT|thinkAttack: стрелять нельзя:  |
| `0x697774` | |AT|thinkPursuit: я увиделa врага! |
| `0x697798` | |AT|thinkPursuit: не хватило мувпоинтов |
| `0x6977C0` | |AT|thinkPursuit: никого не догналa - будем патрулировать |
| `0x6977FC` | |AT|thinkPursuit: идем в заданную точку |
