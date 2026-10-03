use super::super::lex::KEYWORDS;
use super::super::parse::ACT_VERBS;
use super::*;

fn verb(kind: ActVerbKind) -> Box<dyn Act> {
    build(
        &ActExpr::Verb(ActVerb {
            kind,
            args: Vec::new(),
        }),
        &NoActs,
    )
}

/// Every verb the parser can produce spells itself the way the LEXER spells it. Two independent
/// tables — [`verb_keyword`] here and `lex::KEYWORDS` — have to agree, or a stub would log a
/// name no `.act` file contains.
#[test]
fn every_verb_spells_itself_the_way_the_lexer_does() {
    for row in ACT_VERBS {
        let expected = KEYWORDS
            .iter()
            .find(|(_, token)| *token == row.token)
            .map(|(text, _)| *text)
            .unwrap_or_else(|| panic!("{:?} has no keyword in the lexer table", row.token));
        assert_eq!(
            verb_keyword(row.kind),
            expected,
            "{:?} is spelled differently by the two tables",
            row.kind
        );
    }
}

/// Nothing in the verb table is missing a stub: [`build`] answers for every row.
#[test]
fn every_verb_in_the_table_builds_into_an_act() {
    for row in ACT_VERBS {
        let act = verb(row.kind);
        assert!(
            !act.is_started(),
            "{:?} claims to be started before start()",
            row.kind
        );
        assert!(!act.is_done(), "{:?} is done before it ran", row.kind);
    }
}

/// `camfollow` is the only verb that never terminates. Getting this wrong is invisible until a
/// scene runs too long or ends too early.
#[test]
fn camfollow_is_the_only_non_terminating_verb() {
    for row in ACT_VERBS {
        assert_eq!(
            verb(row.kind).is_terminating(),
            row.kind != ActVerbKind::CamFollow,
            "{:?} has the wrong isTerminating",
            row.kind
        );
    }
}

/// `wingame`/`loosegame` are the only two acts that end the game.
#[test]
fn only_wingame_and_loosegame_end_the_game() {
    for row in ACT_VERBS {
        let expected = matches!(row.kind, ActVerbKind::WinGame | ActVerbKind::LooseGame);
        assert_eq!(
            verb(row.kind).is_game_ending(),
            expected,
            "{:?} has the wrong isGameEnding",
            row.kind
        );
    }
}
