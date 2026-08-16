# Recon R1: грамматика языка `.act` и путь загрузки скриптов

_Раунд «скриптовый движок `PoL::`», 2026-08-16. Агент R1 (синтаксис и загрузка)._
_Источники помечены: `[ДИЗ]` дизассемблер, `[ПСК]` псевдокод Hex-Rays, `[ДАН]` шипнутые данные,
`[ВЫВ]` вывод._

---

## 1. Ответ одной страницей

Грамматика восстановлена **полностью и с доказательствами**, потому что ANTLR 2.7 оставил в
образе две таблицы, читаемые как данные:

* **`off_7097F8` — таблица имён 264 токенов** (`ActScriptParser::getTokenNames`, дубль для
  древесного парсера — `off_709148`; `getNumTokens()` возвращает **264**, `sub_5E2B80`). Индекс
  в таблице **равен номеру токена**, поэтому она сразу даёт и словарь ключевых слов, и полный
  список типов узлов AST. `[ДИЗ]`
* **`ActScriptLexer::initLiterals` = `sub_5F9910`** (7998 байт) — 103 пары
  «строка → номер токена». Все 103 строки **буква-в-букву совпадают** с именем токена в первой
  таблице; синонимов и скрытых алиасов нет. `[ДИЗ]`

Дальше грамматика снята с самих правил ANTLR (каждое правило — своя функция; `match(t)` — это
вызов слота `+0x3C` парсера, `LA(1)` — слот `+0x04`, switch-таблицы разобраны по jump-таблицам).

Ключевые факты, каждый доказан дизассемблером:

1. **`&` — это SEQUENTIAL (токен 154), `|` — это PARALLEL (токен 153).** `sub_5FD850` матчит
   символ `0x26` (`&`) и делает токен `0x9A` = 154 = `SEQUENTIAL`; `sub_5FD3D0` матчит `0x7C`
   (`|`) и делает `0x99` = 153 = `PARALLEL`. `[ДИЗ]` (`0x5FD8CF: push 0x9a`, `0x5FD44F: push 0x99`)
2. **`&` связывает КРЕПЧЕ, чем `|`; оба правоассоциативны.** Внешний уровень выражения действий
   `sub_60F270` матчит `0x99` (`|`) и рекурсивно зовёт сам себя; внутренний `sub_617CD0` матчит
   `0x9A` (`&`). Внешний = низкий приоритет. Для условий — ровно то же (`sub_60EEF0` → `|`,
   `sub_6008C0` → `&`). `[ДИЗ]`
3. **`.` и `;` — полностью взаимозаменяемые терминаторы.** Обе ветви (`push 0x80`/`push 0x81`)
   сливаются в один и тот же вызов `match` — семантической разницы нет вообще.
   `[ДИЗ]` (`0x5FE828 … 0x5FE838`)
4. **Загрузка — один раз при старте приложения, в конструкторе `Shell`.** `sub_5C8420`
   (конструктор синглтона «сервер квестов») перечисляет каталог `scripts/acts/` по расширению
   `act`, **сортирует список `std::sort`ом**, парсит каждый файл в **общий namespace**, и после
   цикла добивает отложенные ссылки по имени. Синглтон (`dword_7112C0`) создаётся из
   `sub_4AE070` = конструктор `Shell`; заново на уровнях и на «новой игре» **не перечитывается**.
   `[ПСК]+[ДИЗ]`
5. **Синтаксические ошибки проглатываются молча.** Слот `reportError(RecognitionException&)`
   парсера (`+0x50`) — это `nullsub_2`, **пустая функция**; в образе нет ни одной строки
   диагностики ANTLR («expecting», «mismatched», «unexpected token»). Каждое правило имеет
   стандартный catch → `reportError(ex); consume(); consumeUntil(followSet);` — то есть битое
   объявление **тихо выбрасывается**, а разбор продолжается со следующего. `[ДИЗ]`
6. **Восстановленная грамматика разбирает 18/18 живых файлов** и 48/53 файлов, если считать
   кодом и закомментированное легаси (одноразовый чекер писался в `/tmp`, в репозиторий не клался).

---

## 2. Разбор по вопросам

### 2.1. Вопрос 1 — полный список токенов и ключевых слов

Таблица имён — `off_7097F8`, 264 записи, индекс = номер токена. `[ДИЗ]`

**Токены 4…125 — «воображаемые» (imaginary) типы узлов AST.** Лексер их не порождает; их
ставит парсер корнями поддеревьев, и по ним диспетчеризуется древесный проход:

```
4 ACT_DEFINE          5 ACT_BODY          6 PARALLEL_ACT      7 SEQUENTIAL_ACT
8 WALK_ACT            9 WALKZ_ACT        10 RUN_ACT          11 RUNZ_ACT
12 CRAWL_ACT         13 CRAWLZ_ACT       14 LEVEL_ACT        15 WINGAME_ACT
16 LOOSEGAME_ACT     17 WAIT_ACT         18 QSEND_ACT        19 SSCENE_ACT
20 INC_ACT           21 DEC_ACT          22 CAMFOCUS_ACT     23 ENABLECOUNTER_ACT
24 DISABLECOUNTER_ACT 25 REF_ACT         26 EXP_ACT          27 MONEY_ACT
28 REPORT_ACT        29 PULSE_ACT        30 GIVE_ACT         31 ADD_ACT
32 RESET_ACT         33 ADDRANK_ACT      34 ADDHERO_ACT      35 REMOVEHERO_ACT
36 PHASE_ACT         37 FORCEADDHERO_ACT 38 ENABLELEVEL_ACT  39 DISABLELEVEL_ACT
40 DISAPPEAR_ACT     41 CAMSET_ACT       42 CAMSPLINE_ACT    43 MOVIE_ACT
44 SPAWN_ACT         45 DESTRUCT_ACT     46 SHOOT_ACT        47 DIE_ACT
48 KILL_ACT          49 ADDRECORD_ACT    50 ERASERECORD_ACT  51 SAY_ACT
52 OPEN_ACT          53 CLOSE_ACT        54 ADDNEWS_ACT      55 CAMFOLLOW_ACT
56 ALIGNMENT_ACT     57 TASK_DEFINE      58 TASK_BODY        59 BRING_TASK
60 BRING2_TASK       61 KILL_TASK        62 DEAD_TASK        63 STUB_TASK
64 REF_TASK          65 ALIVE_TASK       66 TALK_TASK        67 TALK2_TASK
68 ELIMINATE_TASK    69 COND_DEFINE      70 COND_BODY        71 OR_COND
72 AND_COND          73 COMPLETED_QUEST_COND   74 FAILED_QUEST_COND
75 STARTED_QUEST_COND 76 PASSED_QUEST_COND     77 NOTSTARTED_QUEST_COND
78 GREATER_COND      79 LESS_COND        80 EQUAL_COND       81 LESSEQUAL_COND
82 GREATEREQUAL_COND 83 NOTEQUAL_COND    84 REF_COND         85 HAVEHERO_COND
86 NOHERO_COND       87 EPISODE_COND     88 CONTEXT_COND     89 COMPLETED_TASK_COND
90 FAILED_TASK_COND  91 NOTCOMPLETED_TASK_COND 92 ALIVE_COND 93 DEAD_COND
94 TRIGGER_DEFINE    95 STRIGGER_DEFINE  96 QUEST_DEFINE     97 QUEST_TASK_DEFINE
98 QUEST_START_TASK_DEFINE   99 QUEST_END_TASK_DEFINE  100 QUEST_REMIND_TASK_DEFINE
101 QUEST_DISABLED  102 QUEST_HOLDER_DEFINE     103 QUEST_ON_START_ACT
104 QUEST_ON_SUCCEED_ACT     105 QUEST_ON_FAIL_ACT      106 QUEST_ON_REMIND_ACT
107 QUEST_ON_COMPLETED_ON_START_ACT  108 QUEST_ON_FAILED_ON_START_ACT
109 QUEST_ON_PRE_SUCCEED     110 QUEST_DEPENDENCY       111 COUNTER_DEFINE
112 INC_COUNTER     113 DEC_COUNTER      114 COUNTER_DISABLED 115 SIGNAL_DEFINE
116 SIGNAL_BODY     117 OR_SIGNAL        118 ONKILL_SIGNAL   119 ONDEAD_SIGNAL
120 ONUSE_SIGNAL    121 ONTALK_SIGNAL    122 ONSTURN_SIGNAL  123 ONETURN_SIGNAL
124 ONLEAVELEVEL_SIGNAL      125 FLOATNODE
```

**Токены 126…244 — настоящие лексические.** 103 из них — ключевые слова (в таблице имён они
записаны в кавычках, и `initLiterals` кладёт ровно эту же строку), 16 — пунктуация/классы:

| # | токен | лексема | | # | токен | лексема |
|---|---|---|---|---|---|---|
| 126 | `counter` | | | 186 | `bring` | |
| 127 | `EQUALS` | `=` | | 187 | `bring2` | |
| 128 | `DOT` | `.` | | 188 | `stub` | |
| 129 | `SEMICOLON` | `;` | | 189 | `talk` | |
| 130 | `disabled` | | | 190 | `talk2` | |
| 131 | `inc` | | | 191 | `alignment` | |
| 132 | `COLON` | `:` | | 192 | `camfollow` | |
| 133 | `dec` | | | 193 | `add_news` | |
| 134 | `condition` | | | 194 | `open` | |
| 135 | `quest` | | | 195 | `close` | |
| 136 | `on` | | | 196 | `say` | |
| 137 | `pre_success` | | | 197 | `addrec` | |
| 138 | `depends_on` | | | 198 | `eraserec` | |
| 139 | `holder` | | | 199 | `shoot` | |
| 140 | `completed_on_start` | | | 200 | `die` | |
| 141 | `complons` | | | 201 | `destruct` | |
| 142 | `failed_on_start` | | | 202 | `spawn` | |
| 143 | `failons` | | | 203 | `spawnz` | |
| 144 | `start` | | | 204 | `movie` | |
| 145 | `success` | | | 205 | `camset` | |
| 146 | `failure` | | | 206 | `camspline` | |
| 147 | `remind` | | | 207 | `cam` | |
| 148 | `task` | | | 208 | `disappear` | |
| 149 | `start_task` | | | 209 | `phase` | |
| 150 | `end_task` | | | 210 | `enable_level` | |
| 151 | `trigger` | | | 211 | `disable_level` | |
| 152 | `strigger` | | | 212 | `add_hero` | |
| 153 | `PARALLEL` | **`\|`** | | 213 | `force_add_hero` | |
| 154 | `SEQUENTIAL` | **`&`** | | 214 | `remove_hero` | |
| 155 | `LBRACE` | `(` | | 215 | `report` | |
| 156 | `RBRACE` | `)` | | 216 | `exp` | |
| 157 | `dead` | | | 217 | `money` | |
| 158 | `alive` | | | 218 | `camfocus` | |
| 159 | `context` | | | 219 | `walk` | |
| 160 | `COMMA` | `,` | | 220 | `run` | |
| 161 | `on_leave_level` | | | 221 | `crawl` | |
| 162 | `episode` | | | 222 | `walkz` | |
| 163 | `hero` | | | 223 | `runz` | |
| 164 | `nohero` | | | 224 | `crawlz` | |
| 165 | `IDENTIFIER` | | | 225 | `level` | |
| 166 | `INTEGER` | | | 226 | `wingame` | |
| 167 | `GREATER` | `>` | | 227 | `loosegame` | |
| 168 | `LESS` | `<` | | 228 | `print` | |
| 169 | `GREATEREQUAL` | `>=` | | 229 | `wait` | |
| 170 | `LESSEQUAL` | `<=` | | 230 | `qsend` | |
| 171 | `NOTEQUAL` | `!=` | | 231 | `sscene` | |
| 172 | `on_kill` | | | 232 | `pulse` | |
| 173 | `on_dead` | | | 233 | `give` | |
| 174 | `on_talk` | | | 234 | `reset` | |
| 175 | `on_use` | | | 235 | `add` | |
| 176 | `on_start_turn` | | | 236 | `enable_counter` | |
| 177 | `on_end_turn` | | | 237 | `disable_counter` | |
| 178 | `completed` | | | 238 | `add_rank` | |
| 179 | `failed` | | | 239 | `quest_task_completed` | |
| 180 | `notcompleted` | | | 240 | `quest_task_failed` | |
| 181 | `passed` | | | 241 | `quest_start_task_completed` | |
| 182 | `started` | | | 242 | `quest_start_task_failed` | |
| 183 | `not_started` | | | 243 | `quest_end_task_completed` | |
| 184 | `eliminate` | | | 244 | `quest_end_task_failed` | |
| 185 | `kill` | | | | | |

**Токены 245…263 — внутренние правила лексера** (protected-правила, наружу не выходят, кроме
`STRING`, который реально попадает в парсер через `print`):

```
245 FLOATTYPE   246 STRING   247 WHITESPACE   248 ML_COMMENT_DATA   249 COMMENT
250 LCURLY '{'  251 RCURLY '}'  252 L_OR_LE  253 G_OR_GE  254 DIGIT  255 LETTER
256 UNDERSCORE  257 PLUS '+'   258 MINUS '-'  259 QUOTE '"'  260 STRING_DATA
261 INT_OR_FLOAT  262 REF_COUNTER  263 PRINT_ACT
```

#### Чего нет ни в одном шипнутом файле (ни в живых, ни в закомментированных)

Проверено регулярками по всем 53 файлам, включая содержимое комментариев. `[ДАН]`

| конструкция | статус в данных |
|---|---|
| `condition NAME = …` (объявление именованного условия) | **0 в живых**, 3 в комментариях |
| `counter disabled …` и `quest NAME disabled =` | **0 вообще** |
| `counter X = N; inc : cond; dec : cond;` (инкремент-клаузы счётчика) | **0 вообще** |
| `on completed_on_start` / `on failed_on_start` (длинная форма) | **0 вообще** — везде короткие `complons` (51) / `failons` (15) |
| `episode(N)` | **0 вообще** |
| `on_end_turn` | **0 вообще** (`on_start_turn` — 12 в живых) |
| `report(act)`, `pulse(i,n)`, `camset(i)`, `camspline(i[,n])` | **0 вообще** |
| `enable_counter` / `disable_counter` | **0 вообще** |
| `crawl` / `crawlz` | **0 вообще** |
| `failed(…)` (условие «квест провален») | **0 вообще** |
| `money(N)`, `print(…)`, `bring2`, `talk2`, `add_rank`, `cam(i,n)` | 0 в живых, есть в комментариях |
| строковые литералы `"…"` | **0 вообще** (единственное место, где они допустимы — `print`) |
| `{` `}` (LCURLY/RCURLY) | лексер их распознаёт, **ни одно правило парсера их не матчит** — мёртвые токены |
| `<`, `<=`, `!=` | **0 вообще**; в живых данных есть только `=` и `>` (плюс `>=` — 10 раз) |
| float-литералы (`0.5`) | 0 в живых, 12 в комментариях (`wait(0.5)`) |

### 2.2. Вопрос 2 — грамматика продукций (EBNF)

Полный разбор структуры сделан по правилам ANTLR: стартовое правило — `sub_6105E0`
(`script`), диспетчер по `LA(1)`: 126 `counter` → `sub_604F30`, 134 `condition` → `sub_6042C0`,
135 `quest` → `sub_611300`, 148 `task` → `sub_619AF0`, 151/152 `trigger`/`strigger` →
`sub_61B200`, 165 `IDENTIFIER` → `sub_5FE5C0`. `[ПСК]+[ДИЗ]`

```ebnf
(* ============================ ВЕРХНИЙ УРОВЕНЬ ============================ *)
script        = { declaration } , EOF ;
declaration   = counterDef | conditionDef | questDef | taskDef | triggerDef | actDef ;

term          = "." | ";" ;          (* ПОЛНОСТЬЮ взаимозаменяемы, см. §2.3 *)

counterDef    = "counter" , [ "disabled" ] , IDENT , [ "=" , INTEGER ] ,
                { ( "inc" | "dec" ) , ":" , condExpr , term } ,
                term ;
conditionDef  = "condition" , IDENT , "=" , condExpr , term ;
taskDef       = "task" , [ IDENT ] , "=" , taskExpr , term ;
triggerDef    = ( "trigger" | "strigger" ) , IDENT , "=" , condExpr , ":" , actExpr , term ;
actDef        = IDENT , "=" , actExpr , term ;
questDef      = "quest" , IDENT , [ "disabled" ] , "=" , { questField } , term ;

questField    = ( "task" | "start_task" | "end_task" ) , ":" , taskExpr , term
              | "holder"     , ":" , IDENT    , term
              | "remind"     , ":" , condExpr , term
              | "depends_on" , ":" , condExpr , term
              | "on" , onWhat , ":" , actExpr , term ;
onWhat        = "start" | "success" | "failure" | "remind" | "pre_success"
              | "completed_on_start" | "complons"
              | "failed_on_start"    | "failons" ;

(* ======================= ВЫРАЖЕНИЕ ДЕЙСТВИЙ =============================
   "&" (SEQUENTIAL) связывает КРЕПЧЕ, чем "|" (PARALLEL); оба правоассоциативны:
       a & b | c & d   ==   (a & b) | (c & d)
       a & b & c       ==   a & (b & c)                                     *)
actExpr       = actAnd  , [ "|" , actExpr ] ;      (* -> PARALLEL_ACT   *)
actAnd        = actPrim , [ "&" , actAnd  ] ;      (* -> SEQUENTIAL_ACT *)
actPrim       = "(" , actExpr , ")" | actVerb | actRef ;
actRef        = IDENT , [ "(" , [ actArg , { "," , actArg } ] , ")" ] ;   (* -> REF_ACT *)
actArg        = IDENT | INTEGER ;

(* ======================= ВЫРАЖЕНИЕ УСЛОВИЙ/СИГНАЛОВ ======================
   Тот же приоритет: "&" крепче "|".                                       *)
condExpr      = condAnd  , [ "|" , condExpr ] ;    (* -> OR_COND  *)
condAnd       = condPrim , [ "&" , condAnd  ] ;    (* -> AND_COND *)
condPrim      = "(" , condExpr , ")" | condVerb | counterTest ;
counterTest   = ( IDENT | INTEGER ) , [ relop , ( IDENT | INTEGER ) ] ;    (* -> REF_COND / *_COND *)
relop         = ">" | "<" | "=" | ">=" | "<=" | "!=" ;

(* ======================= ВЫРАЖЕНИЕ ЗАДАЧ =================================
   ⚠ БЕЗ операторов и БЕЗ скобок: просто список примитивов подряд.
       task : dead(andre) dead(max) dead(rocky) dead(aaron);               *)
taskExpr      = taskPrim , { taskPrim } ;
taskPrim      = taskVerb | IDENT ;                 (* IDENT -> REF_TASK *)

(* ======================= ПРИМИТИВЫ ====================================== *)
number        = INTEGER | FLOAT ;
sep           = "," | "." ;        (* только в say / inc / dec, см. §2.5 *)

actVerb =
    ( "walk" | "run" | "crawl" ) , "(" , IDENT , "," , INTEGER , "," , INTEGER , ")"
  | ( "walkz" | "runz" | "crawlz" ) , "(" , IDENT , "," , IDENT , ")"
  | "level"            , "(" , IDENT , ")"
  | "wingame" | "loosegame"                       (* без скобок и аргументов *)
  | "print"            , "(" , ( STRING | IDENT ) , ")"
  | "wait"             , "(" , number , ")"
  | "qsend"            , "(" , IDENT , "," , questMsg , ")"
  | "sscene"           , "(" , actExpr , ")"
  | "report"           , "(" , actExpr , ")"
  | ( "inc" | "dec" )  , "(" , IDENT , [ sep , ( IDENT | number ) ] , ")"
  | ( "enable_counter" | "disable_counter" ) , "(" , IDENT , ")"
  | "camfocus"         , "(" , IDENT , ")"
  | "exp"              , "(" , INTEGER , ")"
  | "money"            , "(" , INTEGER , ")"
  | "pulse"            , "(" , IDENT , "," , INTEGER , ")"
  | "give"             , "(" , IDENT , [ "," , IDENT ] , ")"
  | "add"              , "(" , IDENT , "," , INTEGER , ")"
  | "reset"            , "(" , IDENT , ")"
  | "add_rank"         , "(" , IDENT , ")"
  | "add_hero"         , "(" , IDENT , ")"
  | "force_add_hero"   , "(" , IDENT , ")"
  | "remove_hero"      , "(" , IDENT , ")"
  | "phase"            , "(" , INTEGER , ")"
  | ( "enable_level" | "disable_level" ) , "(" , IDENT , ")"
  | "disappear"        , "(" , IDENT , ")"
  | "camset"           , "(" , IDENT , ")"
  | ( "camspline" | "cam" ) , "(" , IDENT , [ "," , number ] , ")"
  | "movie"            , "(" , IDENT , [ "," , IDENT ] , ")"
  | ( "spawn" | "spawnz" ) , "(" , IDENT , ")"
  | "destruct"         , "(" , IDENT , ")"
  | "shoot"            , "(" , IDENT , "," , IDENT , ")"
  | "kill"             , "(" , IDENT , "," , IDENT , ")"        (* ≠ task kill! *)
  | "die"              , "(" , IDENT , ")"
  | "addrec"           , "(" , IDENT , "," , IDENT , "," , IDENT , ")"
  | "eraserec"         , "(" , IDENT , ")"
  | "say"              , "(" , IDENT , [ sep , IDENT ] , ")"
  | ( "open" | "close" ) , "(" , IDENT , ")"
  | "add_news"         , "(" , IDENT , ")"
  | "camfollow"        , "(" , IDENT , ")"
  | "alignment"        , "(" , IDENT , "," , IDENT , "," , IDENT , ")" ;

questMsg = "quest_task_completed"       | "quest_task_failed"
         | "quest_start_task_completed" | "quest_start_task_failed"
         | "quest_end_task_completed"   | "quest_end_task_failed" ;

condVerb =
    "dead"            , "(" , IDENT , ")"
  | "alive"           , "(" , IDENT , ")"
  | "context"         , "(" , IDENT , [ "," , INTEGER ] , ")"
  | "episode"         , "(" , INTEGER , ")"
  | "hero"            , "(" , IDENT , ")"
  | "nohero"          , "(" , IDENT , ")"
  | "on_leave_level"  , "(" , IDENT , [ "," , IDENT ] , ")"
  | "on_kill"         , "(" , IDENT , ")"
  | "on_dead"         , "(" , IDENT , ")"
  | "on_talk"         , "(" , IDENT , ")"
  | "on_use"          , "(" , IDENT , [ "," , IDENT ] , ")"
  | "on_start_turn" | "on_end_turn"                (* без скобок *)
  | ( "completed" | "failed" ) , "(" , ( IDENT | taskExprNoRef ) , ")"
  | "notcompleted"    , "(" , taskExpr , ")"
  | "passed"          , "(" , IDENT , ")"
  | "started"         , "(" , IDENT , ")"
  | "not_started"     , "(" , IDENT , ")" ;

taskVerb =
    "dead"      , "(" , IDENT , ")"
  | "alive"     , "(" , IDENT , ")"
  | "talk"      , "(" , IDENT , ")"
  | "talk2"     , "(" , IDENT , ")"
  | "kill"      , "(" , IDENT , ")"                (* ОДИН аргумент *)
  | "bring"     , "(" , IDENT , "," , IDENT , ")"
  | "bring2"    , "(" , IDENT , "," , IDENT , ")"
  | "eliminate" , "(" , IDENT , "," , IDENT , ")"
  | "stub" ;                                        (* без скобок *)

taskExprNoRef = как taskExpr, но без альтернативы IDENT (см. ниже) ;

(* ======================= ЛЕКСИКА ======================================== *)
IDENT   = ( LETTER | "_" ) , { LETTER | "_" | DIGIT } ;
LETTER  = "A".."Z" | "a".."z" ;
DIGIT   = "0".."9" ;
INTEGER = [ "+" | "-" ] , DIGIT , { DIGIT } ;
FLOAT   = [ "+" | "-" ] , DIGIT , { DIGIT } , "." , DIGIT , { DIGIT } ,
                        [ ( "e" | "E" ) , [ "+" | "-" ] , DIGIT , { DIGIT } ] ;
STRING  = '"' , { любой символ кроме '"' } , '"' ;
WS      = " " | "\t" | "\r\n" | "\n" | "\r" ;
COMMENT = "//" , { не-EOL } | "/*" , { любой } , "*/" ;   (* НЕ вложенные *)
```

Адреса правил (для будущих агентов):

| правило | функция | правило | функция |
|---|---|---|---|
| `script` | `sub_6105E0` | `actExpr` (обёртка) | `sub_5FE970` |
| `actDef` | `sub_5FE5C0` | `actOr` `\|` | `sub_60F270` |
| `conditionDef` | `sub_6042C0` | `actAnd` `&` | `sub_617CD0` |
| `counterDef` | `sub_604F30` | `actPrim` `( )` | `sub_60FC40` |
| `questDef` | `sub_611300` | `actVerb` (диспетчер 46 правил) | `sub_6030B0` |
| `questField` (диспетчер 13) | `sub_614470` | `condExpr` (обёртка) | `sub_604680` |
| `taskDef` | `sub_619AF0` | `condOr` `\|` | `sub_60EEF0` |
| `triggerDef` | `sub_61B200` | `condAnd` `&` | `sub_6008C0` |
| `IDENT` | `sub_60A8F0` | `condPrim` `( )` | `sub_60FF70` |
| `INTEGER` | `sub_60B5F0` | `condVerb` (диспетчер 20) | `sub_603840` |
| `number` (INT\|FLOAT) | `sub_609B20` | `taskExpr` | `sub_61A400` → `sub_61AFF0` |
| `questMsg` | `sub_6124A0` | `taskVerb` (диспетчер 10) | `sub_603F90` |
| `sep value` (inc/dec) | `sub_6090F0` | `taskVerb` без IDENT | `sub_603C80` |

### 2.3. Вопрос 3 — терминаторы

**Правило точное: `.` и `;` абсолютно взаимозаменяемы во ВСЕХ позициях терминатора.** `[ДИЗ]`

Доказательство — код в `sub_5FE5C0` (и байт-в-байт такой же во всех остальных правилах):

```
0x5FE7D9  sub eax, 0x80        ; LA(1) - DOT
0x5FE7DE  je  0x5FE82F         ; -> ветка DOT
0x5FE7E0  dec eax              ; == SEMICOLON (0x81)
0x5FE7E3  je  0x5FE828         ; -> ветка SEMICOLON
          <иначе NoViableAlt>
0x5FE828  push 0x81            ; SEMICOLON
0x5FE82D  jmp 0x5FE836
0x5FE831  push 0x80            ; DOT
0x5FE838  call [eax + 0x3c]    ; ОДИН И ТОТ ЖЕ match — ветки слились
```

Обе ветки заканчиваются одним вызовом `match`, дальше кода-различителя нет. Следовательно
в AST разницы тоже нет.

Терминатор требуется после: объявления счётчика, объявления условия, объявления задачи,
объявления триггера/стриггера, именованного акта, **каждого поля квеста** и **всего квеста**
(поэтому в данных квест кончается строкой из одной точки — это `term` самого `questDef`).

Наблюдение в данных согласуется: в живых файлах 1047 `;` и 343 `.` — авторы просто ставили
`.` в конце «главных» объявлений и `;` внутри. `[ДАН]`

### 2.4. Вопрос 4 — лексические мелочи

| вопрос | ответ | доказательство |
|---|---|---|
| `/* */` | поддержан, **без вложенности** | `sub_5FBDA0` → `sub_5FD000`: стоп по `LA(1)=='*' && LA(2)=='/'`; вложенный `/*` — просто данные `[ДИЗ]` |
| `//` | поддержан, до `\r`, `\n` или EOF | `sub_5FBDA0`, ветка `LA(1)=='/'` `[ДИЗ]` |
| регистр | **чувствителен**: `ActScriptLexer` строится как `CharScanner(buf, /*case_sensitive=*/true)` | `sub_5F9330` `[ПСК]` |
| … но имена сущностей | при **поиске** ключ приводится к нижнему регистру (`tolower` в цикле) → перекрёстные ссылки де-факто регистронезависимы | `sub_5C97D0` `[ПСК]` |
| пробелы | `' '`, `'\t'`, `'\n'`, `'\r'`, `"\r\n"` — правило WHITESPACE (`sub_5FDE00`); `\r` без `\n` тоже допустим | `[ДИЗ]` |
| табы | обычный whitespace, `tab()` не вызывается (колонки не считаются по табстопу) | `[ДИЗ]` |
| кодировка | вне комментариев **весь корпус чистый ASCII** (проверены все 53 файла); байты >127 встречаются только внутри `/* */` (русские комментарии, CP1251) | `[ДАН]` |
| идентификатор | `(LETTER \| '_') (LETTER \| '_' \| DIGIT)*`, `LETTER = [A-Za-z]`. **С цифры начинаться НЕ может.** Индекс-таблица первого символа (`0x5FC598`): `'A'-'Z'`,`'a'-'z'` → LETTER; `'_'` → отдельная ветка; `'['..'^'`,`` '`' `` → ошибка | `[ДИЗ]` |
| `0_trigger.act` | это **имя файла**, а не идентификатор; файл к тому же целиком закомментирован | `[ДАН]` |
| числа | правило `INT_OR_FLOAT` (`sub_5FC630`): опциональный знак `+`/`-`, цифры, опционально `'.'` цифры, опционально `e`/`E` со знаком и цифрами. Т.е. **числа не только целые**: `exp(-500)` и `wait(0.5)` оба валидны. Токен на выходе — `INTEGER` (166) или `FLOATTYPE` (245) | `[ДИЗ]` |
| где FLOAT реально принимается | только `wait(number)`, `camspline/cam(ident, number)` и `inc/dec(ident, number)`. `exp`, `money`, `phase`, `add`, `pulse`, `episode`, `walk/run/crawl` требуют **INTEGER** | `[ДИЗ]` |
| `!` | сам по себе не токен: правило матчит строку `"!="` целиком → `NOTEQUAL` | `sub_5FD2A0` `[ДИЗ]` |
| `==` | **нет такого оператора**; равенство — одиночный `=` (`sub_5FC030`, токен `EQUALS`), тот же символ, что и в объявлениях | `[ДИЗ]` |
| `{` `}` | лексер выдаёт `LCURLY`/`RCURLY`, но **ни одно правило парсера их не матчит** — мёртвые токены | `[ДИЗ]+[ДАН]` |

### 2.5. Вопрос 5 — аргументы глаголов

* **Аргументы позиционные**, разделитель — запятая. `[ДИЗ]`
* **Типы аргументов ровно три:** `IDENTIFIER`, число (`INTEGER`, местами `FLOATTYPE`) и
  `STRING` — последний принимает **только `print`** (`sub_610250`: `LA(1)==IDENTIFIER` →
  одна ветка, `LA(1)==STRING` → другая). В шипнутых данных строк нет ни одной. `[ДИЗ]+[ДАН]`
* **Глаголов с переменным числом аргументов нет.** Есть глаголы с **одним опциональным
  «хвостом»**, максимум одним:

  | глагол | форма | в данных |
  |---|---|---|
  | `give(a)` / `give(a,b)` | `IDENT [ , IDENT ]` | 123 однарных в живых, 1 бинарный в комментариях |
  | `context(a)` / `context(a,N)` | `IDENT [ , INTEGER ]` | 168 / 67 в живых |
  | `say(a)` / `say(a,b)` | `IDENT [ sep IDENT ]` | 532 бинарных в живых, 1 унарный в комментариях |
  | `movie(a)` / `movie(a,b)` | `IDENT [ , IDENT ]` | 3 / 1 в живых |
  | `on_leave_level(a[,b])`, `on_use(a[,b])` | `IDENT [ , IDENT ]` | одноаргументные в живых, двухаргументные в комментариях |
  | `camspline(a[,n])`, `cam(a[,n])` | `IDENT [ , number ]` | не встречается в живых |
  | `inc(a[,v])`, `dec(a[,v])` | `IDENT [ sep (IDENT\|number) ]` | только однарные |
  | `completed(x)` / `failed(x)` | либо `IDENT` (имя квеста), либо целое **задачное** выражение | `completed(quest_x)` 1, `completed(eliminate(f,lvl))` 13 |

  Разбор `sub_60A210` (`give`) `[ДИЗ]`:
  `0x60A3FF: LA(1)==RBRACE → выход` / `0x60A40A: LA(1)==COMMA → 0x60A44F: push 0xA0; match` —
  т.е. второй аргумент строго опционален, иначе `NoViableAltException`.

* **⚠️ У трёх глаголов разделителем может быть и точка.** `say`, `inc`, `dec` принимают
  `,` **или** `.` между аргументами: обе ветки сливаются в один `match`, как у терминатора
  (`sub_6090F0`: `0x6091E5 push 0xA0; jmp 0x6091F3` ↔ `0x6091EE push 0x80` → общий
  `0x6091F5 call [eax+0x3c]`; в `say` — `0x617A78 push 0xA0; jmp 0x617B1E` ↔
  `0x617B19 push 0x80` → `0x617B20 call`). У остальных глаголов проверка `LA(1)` пропускает
  только `COMMA` и `RBRACE`. `[ДИЗ]`
* **Значений по умолчанию в грамматике нет** — опущенный опциональный аргумент просто не
  попадает в AST; чем его заменяет семантика, решает древесный проход (вопрос других агентов).
* Отдельно: `IDENT` в позиции действия — это **ссылка на именованный акт**, и она тоже может
  иметь скобочный список аргументов (`sub_616A60` → `sub_608970`: `IDENT '(' arg { ',' arg } ')'`,
  `arg ∈ {IDENT, INTEGER}`). В шипнутых данных все ссылки бесскобочные. `[ДИЗ]+[ДАН]`

### 2.6. Вопрос 6 — путь загрузки

`[ПСК]+[ДИЗ]`

```
sub_4AE070  = конструктор Shell (пишет Shell::vftable и ModalLoop::vftable)
   └─ sub_5C28F0  = ленивый синглтон:  if (dword_7112C0 == 0) dword_7112C0 = new(0x190) → sub_5C1BE0
        └─ sub_5C1BE0 = конструктор «сервера квестов»
             ├─ sub_5C5520, sub_5CB4F0, sub_5CDE30
             ├─ sub_5C8420   ←←← ЗАГРУЗКА ВСЕХ .act
             └─ sub_5C3240, new(12) → sub_5C44E0
```

Что делает `sub_5C8420`:

1. `dword_711328 = this` — глобальный указатель на приёмник объявлений; `dword_711324 = &v53` —
   голова списка **отложенных ссылок**.
2. `sub_5D23B0(&list, "scripts/acts/", "act")` — **перечисление каталога** по расширению.
   Никакого файла-списка нет; `levels.txt`/`.pak`-индексов тут не используется. Строки каталога
   и расширения приводятся к нижнему регистру. Строка `"scripts/acts/"` — `0x698424`,
   расширение `"act"` — `0x698420`. `[ДИЗ]`
3. `sub_5C8290(list.begin, list.end)` — это **`std::sort`** (интросорт `sub_5C7980` + финальная
   вставка `sub_5C7540`) над `std::string`, то есть **лексикографический порядок по имени файла**.
   Для КДР это даёт: `0_trigger.act`, `__sys.act`, `_airbus.act`, `_amiem.act`, … , `a_system.act`,
   `ann.act`, … (`'0'`=0x30 < `'_'`=0x5F < буквы). **`__sys.act` идёт вторым, до всех `_*`,
   но после `0_trigger.act`.** `[ДИЗ]+[ВЫВ]`
4. Для каждого файла — `basic_istringstream` над содержимым, затем:
   `sub_5F9330` (ctor `ActScriptLexer`, case_sensitive=true) → `sub_5FE4D0` (ctor
   `ActScriptParser`; рядом кладётся константа 4 — похоже на `k` LL(4), `[ВЫВ]`, см. §4.5) →
   `antlr::ASTFactory` → `Parser::setFilename(имя)` →
   **`sub_6105E0` (правило `script`)** → ctor `ActTreeParser` (`sub_5D2960`) →
   **`sub_5EA860` (древесный проход по построенному AST)**.
5. После цикла — проход по списку `v53`: `sub_5C97D0(имя)` ищет объект в **глобальном** реестре
   `dword_71132C` (ключ приводится к нижнему регистру), `sub_5CA0D0` подставляет найденное.
   Это **разрешение отложенных/перекрёстных ссылок**.

Отсюда ответы:

* **Namespace один общий на все файлы.** Реестр — глобальный (`dword_71132C`), пишется из
  древесного прохода, читается фазой 5. Ссылка из `_tom.act` на объект из `__sys.act` работает.
* **Порядок файлов алфавитный** (по `std::sort`), но он почти не важен: forward-ссылки
  разрешаются отдельной фазой **после** разбора всех файлов.
* **Момент загрузки — конструктор `Shell`, т.е. один раз при старте приложения**, ещё до
  главного меню и до любого уровня. Не по уровням и не по «новой игре»: синглтон
  `dword_7112C0` создаётся один раз и не сбрасывается.
* Побочная находка: `sub_4AE930` (зовётся из `sub_4ADEF0`) — режим самопроверки. Если
  `sub_43D2D0()` истинно, он трогает синглтон (то есть заставляет разобрать все скрипты) и
  сразу бросает `CasusImprovisus` с текстом **`"Acts checked."`** (`0x68A068`). Это ключ
  командной строки «проверить скрипты и выйти». `[ПСК]`

### 2.7. Вопрос 7 — ошибки разбора

**Синтаксическая ошибка проглатывается молча, объявление пропускается, разбор продолжается.**
`[ДИЗ]`

* Каждое правило ANTLR имеет стандартный catch-хвост; в дизассемблере он виден одинаково
  во всех правилах (`sub_5FE5C0`, `sub_6105E0`, `sub_61B200`, `sub_611300`, …):

  ```
  call [eax + 0x50]   ; слот 20 = Parser::reportError(const RecognitionException&)
  call [eax + 0x2c]   ; слот 11 = consume()
  call [eax + 0x30]   ; слот 12 = consumeUntil(BitSet&)   ← follow-set правила
  ```
* В vtable `ActScriptParser` слот 20 — **`nullsub_2` (`0x520370`), то есть `ret`**. Ничего не
  печатается и ничего не бросается.
* Слоты 19 и 21 (`reportError(string&)` / `reportWarning(string&)`) — `sub_6173E0`: он строит
  `getFilename()`, сравнивает с пустой строкой `byte_6820FC` и **результат выбрасывает**;
  ни одного вызова вывода в теле нет (144 байта, полностью разобраны). `[ДИЗ]`
* **В образе нет ни одной диагностической строки ANTLR**: поиск по `strings.tsv` даёт ноль
  совпадений на `expecting`, `unexpected token`, `mismatched`, `no viable`. `[ДИЗ]`

⇒ Битое объявление в `.act` не даст ни лога, ни краша: оно просто исчезнет из игры. Это и
объясняет, почему в шипнутых файлах живёт много закомментированного мусора.

### 2.8. Вопрос 8 — что делает `ActTreeParser`

Классическая двухпроходная схема ANTLR 2.7. `[ПСК]+[ДИЗ]`

* **Проход 1 (`ActScriptParser`)** строит AST. Никаких объектов `PoL::*` он не создаёт —
  единственный побочный эффект правил это `astFactory`. Корнями поддеревьев ставятся
  «воображаемые» токены 4…125 (`ACT_DEFINE`, `TRIGGER_DEFINE`, `SEQUENTIAL_ACT`, `SAY_ACT`, …).
* **Проход 2 (`ActTreeParser`, стартовое правило `sub_5EA860` → `sub_5F4540`)** ходит по AST и
  диспетчеризуется по типу корневого узла:

  | тип узла | значение | обработчик |
  |---|---|---|
  | 4 `ACT_DEFINE` | именованный акт | `sub_5D3640` |
  | 57 `TASK_DEFINE` | `task NAME = …` | `sub_5F5D00` |
  | 69 `COND_DEFINE` | `condition NAME = …` | `sub_5DB7E0` |
  | 94/95 `TRIGGER_DEFINE`/`STRIGGER_DEFINE` | триггер | `sub_5F6730` |
  | 96 `QUEST_DEFINE` | квест | `sub_5EB8D0` |
  | 111 `COUNTER_DEFINE` | счётчик | `sub_5DCE70` |

  Обработчики зовут аллокаторы и регистрацию (напр. `sub_5DCE70` → `sub_5CA090`, `sub_5CB3B0`,
  `sub_620570`, `sub_623750`). **Объекты `PoL::*Act` / `PoL::Quest` / `PoL::Trigger` создаются
  именно здесь, на втором проходе.**
* **Разрешение имён — третьим шагом**, уже вне древесного прохода: `sub_5C8420` после цикла по
  файлам идёт по списку отложенных ссылок и подставляет объекты по имени (`sub_5C97D0`,
  регистр ключа приводится к нижнему). Это позволяет ссылаться на ещё не объявленный акт/квест,
  в том числе из другого файла.

`ActTreeParser` держит собственную копию таблицы имён токенов (`off_709148`, те же 264
записи) и собственный `getNumTokens()` = 264 — обычная генерация ANTLR «по файлу на грамматику».

### 2.9. Вопрос 9 — покрывает ли грамматика данные

Одноразовый чекер (лексер + рекурсивный спуск по EBNF выше) написан в `/tmp` и прогнан по
данным. `[ДАН]`

* **18 из 18 живых файлов разбираются полностью.** (`0_trigger.act` закомментирован целиком,
  так что живых файлов 18, а не 19; координаторская «19» включает пустой файл.)
* Все 53 файла, если снять `/* */` и считать легаси кодом: **48/53**. Три различных отказа:
  * `mortimer.act:60`, `sintu.act:5` — `on_use(central_terminal, mortimer)`, два аргумента.
    Это **не дыра в грамматике**, а моя первоначальная недооценка: `sub_60E810` действительно
    допускает `on_use(IDENT [, IDENT])` (`0x60E9FF: LA==RBRACE`, `0x60EA0A: LA==COMMA`). `[ДИЗ]`
  * `deep_level.act:438` и ещё два — несбалансированные скобки внутри закомментированного
    блока; артефакт того, что комментарии снимаются наивно. Живого кода не касается.

Две вещи первый прогон **не** покрыл, и они оказались реальными свойствами языка (обе
подтверждены дизассемблером и внесены в EBNF выше):

1. `_syndicate.act:20` — `task : kill(mercenaries);`. **Задачный `kill` берёт ОДИН аргумент**
   (`sub_60BC00`), в отличие от действия `kill(a,b)` (`sub_60B8A0`). Один и тот же токен 185
   в двух грамматических контекстах имеет разную арность.
2. `_tom.act:65` — `task : dead(andre) dead(max) dead(rocky) dead(aaron);`.
   **Задачное выражение — это список примитивов подряд, без операторов и без скобок**
   (`sub_61AFF0` — цикл `( taskPrim )+`; таблица `sub_603F90` имеет базу 157 и предел 33, т.е.
   принимает только токены 157…190 — `LBRACE` (155) в диапазон не попадает). `[ДИЗ]`

---

## 3. Инвентарь глаголов и условий с числом вхождений

Счёт мой: комментарии сняты, считаются только **18 живых файлов**, вхождением считается
идентификатор, за которым идёт `(`, либо голое ключевое слово для бесскобочных.
Колонка «форма» — реально встреченные формы аргументов (`I` = идентификатор, `N` = целое).

### 3.1. Действия

| глагол | живые | форма(ы) | грамматика (полная) |
|---|---|---|---|
| `say` | 532 | `(I,I)` 532 | `(I [sep I])` |
| `context` | 235 | `(I)` 168, `(I,N)` 67 | условие, см. ниже |
| `wait` | 227 | `(N)` 227 | `(number)` |
| `camfocus` | 205 | `(I)` | `(I)` |
| `eraserec` | 203 | `(I)` | `(I)` |
| `inc` | 180 | `(I)` | `(I [sep I\|number])` |
| `exp` | 130 | `(N)` | `(N)` |
| `give` | 123 | `(I)` 123 | `(I [, I])` |
| `spawnz` | 108 | `(I)` | `(I)` |
| `addrec` | 101 | `(I,I,I)` | `(I,I,I)` |
| `reset` | 93 | `(I)` | `(I)` |
| `alignment` | 90 | `(I,I,I)` | `(I,I,I)` |
| `open` | 79 | `(I)` | `(I)` |
| `walk` | 76 | `(I,N,N)` | `(I,N,N)` |
| `disappear` | 45 | `(I)` | `(I)` |
| `sscene` | 44 | `(actExpr)` | `(actExpr)` |
| `run` | 42 | `(I,N,N)` | `(I,N,N)` |
| `qsend` | 31 | `(I,I)` | `(I, questMsg)` |
| `camfollow` | 30 | `(I)` | `(I)` |
| `remove_hero` | 25 | `(I)` | `(I)` |
| `runz` | 16 | `(I,I)` | `(I,I)` |
| `phase` | 16 | `(N)` | `(N)` |
| `kill` | 12 | `(I,I)` 12 | действие: `(I,I)` |
| `add_hero` | 12 | `(I)` | `(I)` |
| `force_add_hero` | 12 | `(I)` | `(I)` |
| `enable_level` | 11 | `(I)` | `(I)` |
| `add` | 9 | `(I,N)` | `(I,N)` |
| `add_news` | 8 | `(I)` | `(I)` |
| `disable_level` | 7 | `(I)` | `(I)` |
| `close` | 7 | `(I)` | `(I)` |
| `movie` | 4 | `(I,I)` 3, `(I)` 1 | `(I [, I])` |
| `walkz` | 3 | `(I,I)` | `(I,I)` |
| `level` | 1 | `(I)` | `(I)` |
| `destruct` | 1 | `(I)` | `(I)` |
| `die` | 1 | `(I)` | `(I)` |
| `wingame` | 1 | голое | голое |
| `loosegame` | 1 | голое | голое |
| `crawl` `crawlz` `report` `pulse` `camset` `camspline` `cam` `money` `print` `add_rank` `shoot` `spawn` `enable_counter` `disable_counter` `dec` | **0** | — | см. EBNF |

### 3.2. Условия и сигналы

| условие | живые | форма(ы) |
|---|---|---|
| `talk` (в задаче) | 181 | `(I)` |
| `on_talk` | 124 | `(I)` |
| `hero` | 56 | `(I)` |
| `passed` | 52 | `(I)` |
| `on_leave_level` | 51 | `(I)` |
| `dead` | 49 | `(I)` (и как задача, и как условие) |
| `alive` | 36 | `(I)` |
| `on_kill` | 30 | `(I)` |
| `bring` (задача) | 28 | `(I,I)` |
| `nohero` | 24 | `(I)` |
| `on_use` | 21 | `(I)` (в комментариях есть `(I,I)`) |
| `on_dead` | 15 | `(I)` |
| `eliminate` (задача) | 15 | `(I,I)` |
| `completed` | 14 | `(taskExpr)` 13, `(I)` 1 |
| `started` | 13 | `(I)` |
| `on_start_turn` | 12 | голое |
| `not_started` | 7 | `(I)` |
| `kill` (задача) | 1 | `(I)` |
| `stub` (задача) | 6 | голое |
| `notcompleted` | 2 | `(taskExpr)` |
| `episode` `failed` `on_end_turn` `bring2` `talk2` | **0** | — |

### 3.3. Поправки к счёту координатора

Мой счёт снимает комментарии; координаторский, судя по расхождениям, считал по сырому тексту.
Расхождения маленькие и однонаправленные — координатор считал чуть больше:

| глагол | координатор | мой (живые, без комментариев) |
|---|---|---|
| `say` | 536 | **532** |
| `context` | 237 | **235** |
| `wait` | 229 | **227** |
| `camfocus` | 207 | **205** |
| `inc` | 181 | **180** |
| `on_talk` | 125 | **124** |
| `walk` | 77 | **76** |
| `disappear` | 46 | **45** |
| `kill` | 13 | **12 действия + 1 задача** (разная арность!) |

Остальные 40 позиций совпали точно. **Пропущено в списке координатора: `not_started` — 7
вхождений в живых данных** (это отдельный токен 183, `NOTSTARTED_QUEST_COND`), а также голые
`wingame` (1), `loosegame` (1), `stub` (6), `on_start_turn` (12) — они без скобок, поэтому
не попадают в «глаголы с аргументами».

Сводка объявлений в живых файлах: `trigger` 177, `strigger` 135, `counter` 111, `quest` 105,
именованных актов ~34, `task`/`condition` на верхнем уровне — **ни одного**.

---

## 4. UNRESOLVED

1. **Куда попадает лексическая ошибка (недопустимый символ).** Парсерные `RecognitionException`
   гарантированно ловятся правилом. Но `CharScanner::nextToken` бросает
   `NoViableAltForCharException`, которую ANTLR оборачивает в `TokenStreamRecognitionException` —
   это **не** `RecognitionException`, и catch правила её не поймает. Проверено: класс
   `antlr::TokenStreamRecognitionException` в образе есть (`~/.cache/kdr-recon/kdgame/classes/`),
   но найти catch внутри `sub_5C8420` по дизассемблеру не удалось (нужен разбор C++ EH-таблиц
   по `0x672D3B`). **Лид:** разобрать `__ehfuncinfo` конструктора `sub_5C8420` или поставить
   эксперимент — положить в `scripts/acts/` файл с символом `#` и посмотреть, падает ли игра.
2. **Различает ли AST `.` и `;`.** Доказано, что путь кода один и `match` один; но не проверено,
   подавляется ли терминатор в дереве (суффикс `!` в грамматике). Практического значения для
   порта нет: обработчики второго прохода диспетчеризуются по типу корня, а не по терминатору.
3. **Точная семантика опциональных «хвостов»** (`give(a)` против `give(a,b)`, `context(a)`
   против `context(a,0)`) — это уже второй проход и рантайм; здесь честно сказано только то,
   что грамматика ничего не подставляет. **Не изобретать значение по умолчанию** — это вопрос
   к агентам по семантике актов/условий.
4. **`counterTest` с левым `INTEGER`.** Диспетчер `sub_603840` отправляет и 165 `IDENTIFIER`,
   и 166 `INTEGER` в одно правило `sub_6160B0`. Т.е. `5 > counter` синтаксически допустимо.
   В данных таких нет; какой узел AST при этом строится (`REF_COND` или сразу `*_COND`) — не
   выяснено.
5. **`ActScriptParser` строится с `k = 4`** (`v36 = 4` перед `sub_5FE4D0`), т.е. LL(4). Все
   разобранные решения используют LA(1); где именно нужна глубина 4 — не установлено. Скорее
   всего в различении `completed(IDENT)` / `completed(taskExpr)` и `task [IDENT] =`.

---

## 5. Что это значит для порта

Сейчас в `crates/` нет ни лексера, ни парсера `.act` — это чистая новая подсистема.

**Контракт, который надо реализовать:**

1. `crates/kdgame/src/logic/act_script/lexer.rs` — лексер по §2.4. Всё определяется таблицей
   из 103 литералов; таблицу стоит породить генератором из тех же данных, что и золотой файл
   (см. §6), а не набивать руками.
2. `.../parser.rs` — рекурсивный спуск ровно по EBNF из §2.2. Важные вещи, на которых порт
   сломается **молча**, если их не учесть:
   * `&` = **последовательно**, `|` = **параллельно** (интуиция подсказывает обратное);
   * `&` **крепче** `|`;
   * `.` и `;` — одно и то же;
   * задачное выражение — **список без разделителя**;
   * `kill` в задаче — 1 аргумент, в действии — 2;
   * идентификатор не может начинаться с цифры, но регистр в **ссылках** не важен.
3. `.../ast.rs` — типы узлов лучше пронумеровать теми же числами 4…125: это даст прямой
   диффабельный оракул против древесного прохода оригинала.
4. **Строгость парсера — «мягкая»**: битое объявление должно быть пропущено (skip до follow-set),
   а не приводить к панике, иначе порт откажется грузить файлы, которые оригинал глотает.
   Разумно при этом писать предупреждение в лог порта (оригинал молчит, но нам это полезно).
5. **Точка проводки:** разбор `.act` должен произойти **один раз при старте**, там же, где порт
   строит эквивалент `Shell` (см. `kdr-boot-spine`), и результат положить в единый глобальный
   реестр с ключами в нижнем регистре. Файлы — перечислением каталога `scripts/acts/`,
   отсортированные по имени, с фазой разрешения ссылок **после** разбора всех файлов.
   ⛔ Модуль не готов, пока эта проводка не сделана тем же коммитом.

---

## 6. Кандидаты в золотые таблицы

Всё снимается **данными из образа**, без исполнения байтов — то есть проверяемо и стабильно:

| золотая таблица | как снять | ожидаемый выход |
|---|---|---|
| `tokens.tsv` — 264 строки `id \t имя` | указательная таблица по VA `0x7097F8`, 264×4 байта, каждый указатель → C-строка | ровно таблица §2.1 |
| `literals.tsv` — 103 строки `литерал \t id` | линейный разбор `sub_5F9910` (`push <адрес строки>` … `mov [eax], <id>`) | совпадает с именами токенов буква-в-букву |
| `verbs.tsv` — глагол → правило → сигнатура | jump-таблицы `sub_6030B0` (база 131, предел 107), `sub_603840` (база 157, предел 26), `sub_603F90`/`sub_603C80` (база 157, предел 33) | таблицы §2.2/§3 |
| `parse_corpus.json` — разобранный AST всех 53 файлов | прогон портового парсера; эталон — число и типы объявлений | 18 живых файлов разбираются без ошибок; счётчики §3 |

Регрессионный тест «грамматика не деградировала»: парсер порта обязан разобрать все 18 живых
файлов и выдать `trigger` 177, `strigger` 135, `counter` 111, `quest` 105.

Отдельно стоит сделать **негативный** тест: файл с заведомой синтаксической ошибкой должен
дать «пропущено 1 объявление», а не панику — это прямое следствие §2.7.

---

_Запись в корпус сделана: `recon_note.py add --ea 0x6105E0 … --status understood`._
