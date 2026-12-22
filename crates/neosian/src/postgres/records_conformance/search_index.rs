//! Record search extension 1 against the search it replaces, at every stage
//! of indexing; what one search reads; and what an erasure leaves behind.
mod bounded;
mod lifecycle;

use std::collections::BTreeMap;

use super::Database;
use crate::conversation::page::{Mode, Resume};
use crate::conversation::rank::{Order, Request};
use crate::conversation::turn_records::{
    INDEX_BYTES, Kind, RecordHit, RecordSearch, Write, records_of,
};
use crate::conversation::{Turn, message};
use crate::limits;
use serde_json::{Value, json};

/// Words with short, accented and non-Latin ones, some rare and some in
/// nearly every record, joined by punctuation and by white space.
const WORDS: [&str; 16] = [
    "error",
    "timeout",
    "db",
    "ci",
    "été",
    "日本語",
    "statement_timeout",
    "Thesis",
    "hypothesis",
    "a.b",
    "x-y-z",
    "ΟΔΟΣ",
    "error",
    "error",
    "null",
    "0042",
];

/// A fixed sequence, the same on every run.
struct Sequence(u64);

impl Sequence {
    fn next(&mut self, below: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) as usize) % below
    }

    fn text(&mut self, words: usize) -> String {
        let mut text = String::new();
        for _ in 0..words {
            text.push_str(WORDS[self.next(WORDS.len())]);
            text.push_str([" ", "\n", "/", "\u{3000}", ", "][self.next(5)]);
        }
        text
    }
}

pub(super) fn store(db: &Database, id: &str, draft: &str, data: &[Value]) -> u64 {
    let messages: Vec<_> = data
        .iter()
        .map(|m| message::from_json(m).unwrap())
        .collect();
    let part = Write {
        draft: draft.into(),
        records: records_of(&messages).unwrap(),
        seal: true,
        ..Write::default()
    };
    let limits = limits::Records::load().unwrap();
    db.store
        .write_records(id, part, &limits)
        .unwrap()
        .turn
        .unwrap()
        .turn
}

pub(super) fn said(text: &str) -> Value {
    json!({"role":"user","content":text})
}

pub(super) fn search(query: &str, order: Order, ids: Option<&[&str]>) -> RecordSearch {
    let mut search = RecordSearch::new(query, None, order, None, None, 100).unwrap();
    search.conversations = ids.map(|ids| ids.iter().map(|id| id.to_string()).collect());
    search
}

pub(super) fn index_all(db: &Database) {
    while db.store.index_records(INDEX_BYTES).unwrap().more {}
}

pub(super) fn count(db: &Database, table: &str) -> i64 {
    let rows = db.query(&format!("SELECT count(*) FROM {{{{schema}}}}.{table}"));
    rows[0].get(0)
}

/// The turns the older turn search answers, with their scores.
fn turns(db: &Database) -> Vec<String> {
    let mut found = Vec::new();
    for query in [
        "error",
        "thesis été",
        "db",
        "statement_timeout THESIS",
        "absent error",
        "x-y-z",
    ] {
        for order in [Order::Newest, Order::Relevance] {
            for ids in [None, Some(vec!["one".to_string(), "two".into()])] {
                let request = Request {
                    terms: query.split(' ').map(str::to_string).collect(),
                    ids,
                    limit: 12,
                    order,
                    since: None,
                    before: None,
                };
                let resume = Resume::Fresh;
                let each = &mut |turn: Turn, score: Option<u64>| {
                    found.push(format!(
                        "{query} {}#{} {score:?}",
                        turn.conversation_id, turn.turn
                    ));
                    Ok(true)
                };
                db.store
                    .rank_each(&request, &resume, Mode::Each, each)
                    .unwrap();
            }
        }
    }
    found
}

/// Every question asked of the store, with its answer.
fn answers(db: &Database) -> BTreeMap<String, Vec<RecordHit>> {
    let queries = [
        "error",
        "thesis",
        "THESIS timeout",
        "statement_timeout",
        "db",
        "ci error",
        "été",
        "日本",
        "x-y-z",
        "a.b",
        "οδοσ",
        "absent",
        "error timeout db null 0042",
        "err",
        "eout",
        "_",
    ];
    let mut found = BTreeMap::new();
    for query in queries {
        for order in [Order::Newest, Order::Relevance] {
            for (ids, limit) in [
                (None, 25),
                (Some(&["one", "two"][..]), 3),
                (Some(&["three", "nobody"][..]), 100),
            ] {
                let mut asked = search(query, order, ids);
                asked.limit = limit;
                let hits = db.store.search_records(&asked).unwrap();
                found.insert(format!("{query} {order:?} {ids:?}"), hits);
            }
            let mut calls = search(query, order, None);
            calls.kinds = vec![Kind::ToolCall];
            let hits = db.store.search_records(&calls).unwrap();
            found.insert(format!("{query} {order:?} calls"), hits);
        }
    }
    found
}

#[test]
#[ignore = "requires NEOSIAN_TEST_POSTGRES_DSN"]
fn the_index_answers_what_the_search_without_it_answers_at_every_stage() {
    let mut db = Database::new();
    let mut sequence = Sequence(42);
    for turn in 0..18 {
        let id = ["one", "two", "three"][turn % 3];
        let words = [4, 40, 1_500][sequence.next(3)];
        let (asked, answered) = (sequence.text(words), sequence.text(12));
        let call = json!({"role":"assistant","content":answered,"tool_calls":[
            {"id":"c","name":WORDS[sequence.next(8)],"arguments":{"q":sequence.text(6)}}]});
        let result = json!({"role":"tool","tool_call_id":"c","content":sequence.text(words)});
        store(&db, id, &format!("d{turn}"), &[said(&asked), call, result]);
    }
    let before = answers(&db);
    assert!(before.values().filter(|hits| !hits.is_empty()).count() > 90);
    let before_turns = turns(&db);
    assert!(before_turns.len() > 60, "{}", before_turns.len());

    db.install_search();
    assert_eq!(count(&db, "record_search_turns WHERE NOT done"), 18);
    assert_eq!(answers(&db), before, "every turn still waits");
    assert_eq!(turns(&db), before_turns, "every turn still waits");
    let step = db.store.index_records(50_000).unwrap();
    assert!(step.more && step.turns > 0 && step.records > 0, "{step:?}");
    let left = count(&db, "record_search_turns WHERE NOT done");
    assert!(left > 0 && left < 18);
    assert_eq!(answers(&db), before, "{left} turns wait");
    assert_eq!(turns(&db), before_turns, "{left} turns wait");
    index_all(&db);
    assert_eq!(count(&db, "record_search_turns WHERE NOT done"), 0);
    assert_eq!(answers(&db), before, "every turn is indexed");
    assert_eq!(turns(&db), before_turns, "every turn is indexed");
    assert_eq!(
        db.store.index_records(INDEX_BYTES).unwrap(),
        Default::default()
    );
}
