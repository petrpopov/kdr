//! Real-data gate for the `.act` parser (`kdgame::logic::pol`): every shipped script file parses,
//! it parses into the declarations recorded here, and the two places where a plausible-looking
//! parser is silently wrong are pinned to shapes rather than to counts.
//!
//! Why shapes and not only counts: a parser with `&` and `|` the wrong way round still parses all
//! 53 shipped files and still produces the same NUMBER of declarations, of triggers, of acts and
//! even of `Parallel`/`Sequential` nodes — only the nesting moves. A gate built on counts alone
//! would have been green through that mistake, which is the project's twice-paid lesson about
//! testing the formula and not the path to it.
//!
//! The corpus lives outside the repository. With no game directory mounted every test here degrades
//! to a no-op, exactly like the other real-data gates of this crate.

use crate::common::shipped_corpus;
use kdgame::logic::pol::ast::{
    ActExpr, ActVerbKind, CondExpr, CondVerbKind, Decl, DeclKind, QuestField, QuestHook,
};
use kdgame::logic::pol::lex::{lex, KEYWORDS};
use kdgame::logic::pol::{parse, Script};
use shipped_corpus::{game_dir, shipped_files};
use std::path::PathBuf;

/// `Scripts/acts/` holds 53 `.act` files. The engine finds them by ENUMERATING the directory
/// (`sub_5D23B0(&list, "scripts/acts/", "act")`) — there is no index file — and sorts the list with
/// `std::sort`, so `0_trigger.act` comes first and `__sys.act` second.
const SHIPPED_ACT_FILES: usize = 53;

/// 18 of those 53 hold code. The other 35 are one big `/* … */` from the first byte to the last —
/// legacy the authors commented out and left in the build, `0_trigger.act` among them.
///
/// ⚠️ The round's brief said "19 live, 34 commented out, plus `0_trigger.act`". Measured here and
/// independently over the raw bytes: 18 and 35 including `0_trigger.act`, which agrees with the
/// recon report (§2.9) and not with the brief.
const LIVE_ACT_FILES: usize = 18;

/// Per live file: `counter`, `trigger`, `strigger`, `quest`, named act.
///
/// Taken by running this parser over the shipped corpus. The four column totals are checked
/// separately against the recon report's own independent count, which was made by a different
/// method (regular expressions over comment-stripped text) — see
/// [`the_corpus_totals_match_the_recon_reports_independent_count`].
const LIVE_FILES: [(&str, usize, usize, usize, usize, usize); LIVE_ACT_FILES] = [
    ("__sys.act", 26, 25, 65, 27, 28),
    ("_airbus.act", 2, 16, 0, 0, 0),
    ("_amiem.act", 2, 0, 3, 2, 0),
    ("_bartolomiu.act", 0, 0, 2, 5, 0),
    ("_beyker.act", 2, 4, 2, 8, 2),
    ("_bus_turn.act", 1, 14, 0, 0, 0),
    ("_doors.act", 16, 34, 13, 0, 0),
    ("_elizabeth.act", 1, 0, 3, 3, 0),
    ("_helen.act", 0, 0, 1, 3, 1),
    ("_mary.act", 4, 5, 3, 3, 0),
    ("_mila.act", 6, 7, 5, 4, 2),
    ("_monorail.act", 2, 20, 0, 0, 0),
    ("_rejoining.act", 22, 23, 11, 0, 0),
    ("_samlee.act", 8, 8, 6, 13, 0),
    ("_sstation.act", 2, 3, 1, 2, 0),
    ("_syndicate.act", 1, 0, 6, 18, 0),
    ("_tom.act", 6, 7, 3, 5, 1),
    ("_trade_co.act", 10, 11, 11, 12, 0),
];

fn acts_dir() -> PathBuf {
    game_dir().join("Data_unpacked/kdr_scripts/Scripts/acts")
}

/// Every shipped `.act` file, in the order the engine's own `std::sort` would produce, parsed.
fn corpus() -> Vec<(String, Script)> {
    let directory = acts_dir();
    if !directory.is_dir() {
        eprintln!("skip: KDR act corpus unavailable ({})", directory.display());
        return Vec::new();
    }
    shipped_files(&directory, "act")
        .into_iter()
        .map(|path| {
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or_default()
                .to_owned();
            let bytes = std::fs::read(&path).expect("read act");
            (name, parse(&bytes))
        })
        .collect()
}

/// One parsed file by name, or `None` when the corpus is not mounted.
fn file(name: &str) -> Option<Script> {
    corpus()
        .into_iter()
        .find(|(found, _)| found == name)
        .map(|(_, script)| script)
}

fn quest<'a>(script: &'a Script, name: &str) -> &'a kdgame::logic::pol::ast::QuestDef {
    script
        .decls
        .iter()
        .find_map(|decl| match decl {
            Decl::Quest(def) if def.name == name => Some(def),
            _ => None,
        })
        .unwrap_or_else(|| panic!("quest {name} must be declared"))
}

// the corpus parses, and parses into what it parsed into

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn every_shipped_act_file_parses_and_the_parser_drops_nothing() {
    let corpus = corpus();
    if corpus.is_empty() {
        return;
    }
    assert_eq!(corpus.len(), SHIPPED_ACT_FILES);
    for (name, script) in &corpus {
        assert!(
            script.skipped.is_empty(),
            "{name}: the parser dropped {} declaration(s): {:?}",
            script.skipped.len(),
            script.skipped
        );
    }
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn no_shipped_file_contains_a_character_the_lexer_cannot_place() {
    let directory = acts_dir();
    if !directory.is_dir() {
        return;
    }
    for path in shipped_files(&directory, "act") {
        let bytes = std::fs::read(&path).expect("read act");
        let lexed = lex(&bytes);
        assert!(
            lexed.errors.is_empty(),
            "{}: {:?}",
            path.display(),
            lexed.errors
        );
    }
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn eighteen_of_the_fifty_three_shipped_files_hold_live_code() {
    let corpus = corpus();
    if corpus.is_empty() {
        return;
    }
    let (live, dead): (Vec<&String>, Vec<&String>) = corpus
        .iter()
        .map(|(name, script)| (name, script.is_empty()))
        .fold((Vec::new(), Vec::new()), |(mut live, mut dead), (n, e)| {
            if e {
                dead.push(n);
            } else {
                live.push(n);
            }
            (live, dead)
        });
    assert_eq!(live.len(), LIVE_ACT_FILES, "live files: {live:?}");
    assert_eq!(dead.len(), SHIPPED_ACT_FILES - LIVE_ACT_FILES);
    assert_eq!(
        live,
        LIVE_FILES.iter().map(|row| row.0).collect::<Vec<&str>>()
    );
    // the file the round's brief singled out: commented out from the first byte, like 34 others
    assert!(dead.iter().any(|name| *name == "0_trigger.act"));
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn each_live_file_declares_exactly_what_this_gate_recorded() {
    let corpus = corpus();
    if corpus.is_empty() {
        return;
    }
    for (name, counter, trigger, strigger, quest, act) in LIVE_FILES {
        let script = corpus
            .iter()
            .find(|(found, _)| found == name)
            .map(|(_, script)| script)
            .unwrap_or_else(|| panic!("{name} must ship"));
        assert_eq!(
            (
                script.count(DeclKind::Counter),
                script.count(DeclKind::Trigger),
                script.count(DeclKind::Strigger),
                script.count(DeclKind::Quest),
                script.count(DeclKind::Act),
            ),
            (counter, trigger, strigger, quest, act),
            "{name}: counter/trigger/strigger/quest/act"
        );
        // `task` and `condition` exist in the grammar and in no shipped file at top level
        assert_eq!(script.count(DeclKind::Task), 0, "{name}");
        assert_eq!(script.count(DeclKind::Condition), 0, "{name}");
    }
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_corpus_totals_match_the_recon_reports_independent_count() {
    let corpus = corpus();
    if corpus.is_empty() {
        return;
    }
    let total = |kind: DeclKind| -> usize {
        corpus
            .iter()
            .map(|(_, script)| script.count(kind))
            .sum::<usize>()
    };
    // `docs/audit/recon-script-01-grammar.md` §3.3, counted there with regular expressions over
    // comment-stripped text -- a different method than this parser, which is the point
    assert_eq!(total(DeclKind::Trigger), 177);
    assert_eq!(total(DeclKind::Strigger), 135);
    assert_eq!(total(DeclKind::Counter), 111);
    assert_eq!(total(DeclKind::Quest), 105);
    // the report says "~34 named acts"; the exact number is 34
    assert_eq!(total(DeclKind::Act), 34);
    assert_eq!(total(DeclKind::Task), 0);
    assert_eq!(total(DeclKind::Condition), 0);
}

// precedence: the one thing counts cannot see

#[test]
fn a_flipped_precedence_would_produce_a_different_tree_for_a_and_b_or_c_and_d() {
    // `&` binds tighter and both operators are right-associative, so this is
    // `Parallel(Sequential(a,b), Sequential(c,d))` -- three nodes, one shape.
    //
    // Swap the two rules and the same text becomes `Sequential(a, Sequential(Parallel(b,c), d))`:
    // the same four leaves, the same one `|` node and the same two `&` nodes, in a different tree.
    // No count can tell those apart. This assertion can.
    let script = parse("x = a & b | c & d;".as_bytes());
    assert!(script.skipped.is_empty());
    let Decl::Act(def) = &script.decls[0] else {
        panic!("expected a named act")
    };
    let ActExpr::Parallel(left, right) = &def.action else {
        panic!("the root must be Parallel -- `|` is the LOWER precedence: {def:?}")
    };
    let ActExpr::Sequential(a, b) = &**left else {
        panic!("the left child of `|` must be the `a & b` group: {left:?}")
    };
    let ActExpr::Sequential(c, d) = &**right else {
        panic!("the right child of `|` must be the `c & d` group: {right:?}")
    };
    for (node, name) in [(a, "a"), (b, "b"), (c, "c"), (d, "d")] {
        let ActExpr::Ref(reference) = &**node else {
            panic!("{name} must be a bare act reference")
        };
        assert_eq!(reference.name, name);
    }

    // and the same for a condition, where the two operators mean boolean logic instead
    let script = parse("trigger t = a & b | c & d : x;".as_bytes());
    let Decl::Trigger(def) = &script.decls[0] else {
        panic!("expected a trigger")
    };
    let CondExpr::Or(left, right) = &def.condition else {
        panic!("the root must be Or: {def:?}")
    };
    assert!(matches!(**left, CondExpr::And(..)));
    assert!(matches!(**right, CondExpr::And(..)));
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_shipped_scene_that_actually_mixes_the_two_operators_nests_the_documented_way() {
    // `_bartolomiu.act`, quest `bartolomiu_1`, `on start`. Inside `sscene(...)` the authors wrote a
    // long `&` chain and then `| camfollow(player)` with NO parentheses -- the one place in the
    // whole shipped corpus where the precedence of `&` against `|` is observable in real data.
    //
    // Correct: the camera follows the player for the WHOLE scene, in parallel with the chain.
    // Flipped: it would only run alongside the last `runz`, and the scene would play differently.
    let Some(script) = file("_bartolomiu.act") else {
        return;
    };
    let quest = quest(&script, "bartolomiu_1");
    let start = quest
        .fields
        .iter()
        .find_map(|field| match field {
            QuestField::On(QuestHook::Start, action) => Some(action),
            _ => None,
        })
        .expect("`on start` must be declared");

    // `on start : sscene(...) & addrec(...) & level(china_town);`
    let ActExpr::Sequential(scene, _) = start else {
        panic!("`on start` opens with `sscene(...) & ...`: {start:?}")
    };
    let ActExpr::Verb(scene) = &**scene else {
        panic!("expected the sscene verb: {scene:?}")
    };
    assert_eq!(scene.kind, ActVerbKind::SScene);
    let kdgame::logic::pol::ast::Arg::Act(body) = &scene.args[0] else {
        panic!("sscene takes a whole action expression")
    };

    let ActExpr::Parallel(chain, follow) = &**body else {
        panic!("the sscene body must root at `|`, not at `&`: {body:?}")
    };
    assert!(
        matches!(**chain, ActExpr::Sequential(..)),
        "the `&` chain must sit UNDER the `|`, not over it"
    );
    let ActExpr::Verb(follow) = &**follow else {
        panic!("the right side of `|` is the bare camfollow: {follow:?}")
    };
    assert_eq!(follow.kind, ActVerbKind::CamFollow);
    assert_eq!(follow.ident(0), Some("player"));
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_campaigns_entry_point_parses_into_the_shape_the_recon_describes() {
    // `__sys.act`: the strigger that starts the game on `h_house`, and the act it calls. This is
    // the acceptance target of the whole milestone, so it is worth pinning by shape.
    let Some(script) = file("__sys.act") else {
        return;
    };
    let start = script
        .decls
        .iter()
        .find_map(|decl| match decl {
            Decl::Trigger(def) if def.name == "start_game" => Some(def),
            _ => None,
        })
        .expect("`strigger start_game` must be declared");
    assert!(start.saved, "start_game is a strigger, not a trigger");

    // condition: `context(h_house,0) & hero(player)`
    let CondExpr::And(context, hero) = &start.condition else {
        panic!("expected `context(...) & hero(...)`: {:?}", start.condition)
    };
    let CondExpr::Verb(context) = &**context else {
        panic!("expected the context predicate")
    };
    assert_eq!(context.kind, CondVerbKind::Context);
    assert_eq!(context.ident(0), Some("h_house"));
    assert_eq!(context.int(1), Some(0), "the second argument is the PHASE");
    let CondExpr::Verb(hero) = &**hero else {
        panic!("expected the hero predicate")
    };
    assert_eq!(hero.kind, CondVerbKind::Hero);

    // action: three journal records and then the named act, right-nested by `&`
    let mut node = &start.action;
    let mut records = 0;
    while let ActExpr::Sequential(left, right) = node {
        let ActExpr::Verb(verb) = &**left else {
            panic!("expected addrec: {left:?}")
        };
        assert_eq!(verb.kind, ActVerbKind::AddRec);
        assert_eq!(verb.args.len(), 3);
        records += 1;
        node = right;
    }
    assert_eq!(records, 3, "the opening scene files three journal entries");
    let ActExpr::Ref(tail) = node else {
        panic!("the chain ends in a reference to the named act: {node:?}")
    };
    assert_eq!(tail.name, "first_scene_act");
    assert!(
        script
            .decls
            .iter()
            .any(|decl| matches!(decl, Decl::Act(def) if def.name == "first_scene_act")),
        "and that act is declared in the same file"
    );
}

// the smaller traps, on real data

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn both_terminators_really_occur_in_shipped_data() {
    // 1047 `;` against 343 `.` in the live files: the authors ended "main" declarations with `.`
    // and inner ones with `;`. If the port treated one of the two as an error, this many
    // declarations would vanish -- so it is worth proving both spellings are actually exercised.
    let directory = acts_dir();
    if !directory.is_dir() {
        return;
    }
    let mut dots = 0;
    let mut semis = 0;
    for path in shipped_files(&directory, "act") {
        let bytes = std::fs::read(&path).expect("read act");
        for token in lex(&bytes).tokens {
            match token.kind {
                kdgame::logic::pol::lex::TokenKind::Dot => dots += 1,
                kdgame::logic::pol::lex::TokenKind::Semicolon => semis += 1,
                _ => {}
            }
        }
    }
    assert!(dots > 100, "shipped data uses `.` as a terminator: {dots}");
    assert!(semis > 100, "and `;` at least as often: {semis}");
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_task_kill_of_the_syndicate_script_takes_one_argument() {
    // `_syndicate.act:20` -- `task : kill(mercenaries);`. The ACTION `kill` takes two arguments;
    // the same token 185 in task position takes one. A parser with a single arity for `kill`
    // drops this quest silently.
    let Some(script) = file("_syndicate.act") else {
        return;
    };
    let found = script.decls.iter().any(|decl| match decl {
        Decl::Quest(def) => def.fields.iter().any(|field| match field {
            QuestField::Task(task) | QuestField::StartTask(task) | QuestField::EndTask(task) => {
                task.parts.iter().any(|part| {
                    matches!(part, kdgame::logic::pol::ast::TaskPrim::Verb(verb)
                        if verb.kind == kdgame::logic::pol::ast::TaskVerbKind::Kill
                            && verb.args.len() == 1)
                })
            }
            _ => false,
        }),
        _ => false,
    });
    assert!(
        found,
        "`kill(mercenaries)` must survive as a one-argument task"
    );
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_multi_part_task_of_mad_mad_tom_five_is_a_list_of_four() {
    // `_tom.act:65` -- `task : dead(andre) dead(max) dead(rocky) dead(aaron);`. No separator, no
    // parentheses, four members that must all hold.
    let Some(script) = file("_tom.act") else {
        return;
    };
    let quest = quest(&script, "mad_mad_tom_5");
    let QuestField::Task(task) = quest
        .fields
        .iter()
        .find(|field| matches!(field, QuestField::Task(_)))
        .expect("a task field")
    else {
        unreachable!()
    };
    assert_eq!(task.parts.len(), 4);
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_keyword_table_covers_every_word_the_shipped_corpus_uses() {
    // Every keyword the corpus actually exercises must resolve to a keyword token and not fall
    // through to IDENTIFIER. Measured the other way round: no token of the corpus may carry the
    // text of a keyword while being an identifier.
    let directory = acts_dir();
    if !directory.is_dir() {
        return;
    }
    assert_eq!(KEYWORDS.len(), 103);
    for path in shipped_files(&directory, "act") {
        let bytes = std::fs::read(&path).expect("read act");
        for token in lex(&bytes).tokens {
            if token.kind == kdgame::logic::pol::lex::TokenKind::Identifier {
                assert!(
                    !KEYWORDS.iter().any(|(word, _)| *word == token.text),
                    "{}:{}:{}: `{}` lexed as an identifier but is a keyword",
                    path.display(),
                    token.line,
                    token.column,
                    token.text
                );
            }
        }
    }
}
