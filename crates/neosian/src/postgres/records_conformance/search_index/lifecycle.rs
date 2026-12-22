//! A turn is found once it is stored and gone once it is erased, whatever
//! the indexer did in between.
use super::*;

const TABLES: [&str; 3] = [
    "record_search_turns",
    "record_search",
    "record_search_blocks",
];

#[test]
#[ignore = "requires NEOSIAN_TEST_POSTGRES_DSN"]
fn storing_a_turn_writes_no_search_text_and_the_turn_is_found_at_once() {
    let mut db = Database::new();
    db.install_search();
    // The turn that could not be stored on 2026-12-22: file bytes as base64.
    let mut sequence = Sequence(7);
    let image: String = (0..700_000)
        .map(|_| {
            char::from(
                b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"
                    [sequence.next(64)],
            )
        })
        .collect();
    let result = format!("{{\"file\":{{\"base64\":\"{image}\",\"note\":\"zebra crossing\"}}}}");
    let data = json!({"role":"tool","tool_call_id":"c","content":result});
    store(&db, "a", "d", &[said("look at this"), data]);
    assert_eq!(count(&db, "record_search"), 0);
    let zebra = search("zebra", Order::Relevance, Some(&["a"]));
    let direct = db.store.search_records(&zebra).unwrap();
    assert_eq!(direct.len(), 1);
    index_all(&db);
    assert_eq!(db.store.search_records(&zebra).unwrap(), direct);
    // Its bytes are kept in the turn and are not in the index.
    let rows = db.query("SELECT sum(octet_length(folded)) FROM {{schema}}.record_search");
    assert!(rows[0].get::<_, i64>(0) < 5_000);
    let bytes = search(&image[300_000..300_040], Order::Newest, None);
    assert!(db.store.search_records(&bytes).unwrap().is_empty());
}

#[test]
#[ignore = "requires NEOSIAN_TEST_POSTGRES_DSN"]
fn the_turn_search_finds_by_the_databases_folding_before_and_after() {
    let mut db = Database::new();
    store(&db, "a", "d1", &[said("İstanbul'a \u{212A}elvin geldi")]);
    store(&db, "a", "d2", &[said("nothing of the kind")]);
    let found = |db: &Database| {
        ["istanbul", "İSTANBUL", "stanbul'a", "kelvin", "KELVIN"].map(|query| {
            let request = Request {
                terms: vec![query.to_string()],
                ids: None,
                limit: 9,
                order: Order::Newest,
                since: None,
                before: None,
            };
            let mut found = Vec::new();
            let each = &mut |turn: Turn, _: Option<u64>| {
                found.push(turn.turn);
                Ok(true)
            };
            db.store
                .rank_each(&request, &Resume::Fresh, Mode::Each, each)
                .unwrap();
            found
        })
    };
    let before = found(&db);
    assert_eq!(before[2], [1]);
    db.install_search();
    assert_eq!(found(&db), before, "waiting");
    index_all(&db);
    assert_eq!(found(&db), before, "indexed");
}

#[test]
#[ignore = "requires NEOSIAN_TEST_POSTGRES_DSN"]
fn folded_text_decides_a_match_and_no_character_is_a_wildcard() {
    let mut db = Database::new();
    db.install_search();
    store(&db, "a", "d", &[said(r"100%_\proof İST Kelvin ΟΣ")]);
    for stage in ["waiting", "indexed"] {
        for (term, found) in [
            (r"%_\proof", true),
            ("%", true),
            (r"0%\", false),
            ("kelvin", true),
            ("οσ", true),
            ("i\u{307}st", true),
            ("ist", false),
        ] {
            for order in [Order::Newest, Order::Relevance] {
                let hits = db.store.search_records(&search(term, order, None)).unwrap();
                assert_eq!(!hits.is_empty(), found, "{term:?} {stage}");
            }
        }
        index_all(&db);
    }
}

#[test]
#[ignore = "requires NEOSIAN_TEST_POSTGRES_DSN"]
fn every_way_to_remove_a_turn_removes_its_search_text() {
    let mut db = Database::new();
    db.execute(crate::postgres::sql!("records-postgres-v2"));
    db.install_search();
    let fill = |db: &Database| {
        for id in ["a", "b"] {
            for turn in 0..3 {
                store(
                    db,
                    id,
                    &format!("{id}{turn}{}", uuid::Uuid::new_v4().simple()),
                    &[said("needle")],
                );
            }
        }
        index_all(db);
    };
    let held = |db: &Database, id: &str| {
        TABLES.map(|table| count(db, &format!("{table} WHERE conversation_id = '{id}'")))
    };
    let needle = search("needle", Order::Newest, None);

    fill(&db);
    assert_eq!((held(&db, "a"), held(&db, "b")), ([3, 3, 3], [3, 3, 3]));
    db.store.redact_turns("a", None, Some(&[2]), None).unwrap();
    assert_eq!((held(&db, "a"), held(&db, "b")), ([2, 2, 2], [3, 3, 3]));
    assert_eq!(db.store.search_records(&needle).unwrap().len(), 5);
    db.store.redact_turns("a", None, None, None).unwrap();
    assert_eq!((held(&db, "a"), held(&db, "b")), ([0, 0, 0], [3, 3, 3]));

    // Folding stores the turns whole again: they are searched as such.
    let limits = limits::Records::load().unwrap();
    db.store.fold_records("b", false, &limits).unwrap();
    assert_eq!(held(&db, "b"), [0, 0, 0]);
    assert_eq!(db.store.search_records(&needle).unwrap().len(), 3);
    db.store.migrate_records("b", &limits).unwrap();
    assert_eq!(held(&db, "b"), [3, 0, 0]);
    index_all(&db);
    assert_eq!(held(&db, "b"), [3, 3, 3]);
    assert_eq!(db.store.search_records(&needle).unwrap().len(), 3);

    // An operator closing an account deletes rows with SQL of their own.
    db.execute("DELETE FROM {{schema}}.record_turns WHERE conversation_id = 'b'");
    assert_eq!(held(&db, "b"), [0, 0, 0]);
}

#[test]
#[ignore = "requires NEOSIAN_TEST_POSTGRES_DSN"]
fn an_erasure_during_indexing_leaves_nothing_behind() {
    let mut db = Database::new();
    db.install_search();
    let mut sequence = Sequence(9);
    for round in 0..6 {
        for turn in 0..8 {
            let text = sequence.text(8_000);
            store(&db, "a", &format!("r{round}t{turn}"), &[said(&text)]);
        }
        let (indexer, eraser) = (db.another_store(), db.another_store());
        std::thread::scope(|scope| {
            let indexing = scope.spawn(|| while indexer.index_records(65_536).unwrap().more {});
            std::thread::sleep(std::time::Duration::from_millis(15 * round));
            eraser.redact_turns("a", None, None, None).unwrap();
            indexing.join().unwrap();
        });
        assert_eq!(
            TABLES.map(|table| count(&db, table)),
            [0, 0, 0],
            "round {round}"
        );
    }
}

#[test]
#[ignore = "requires NEOSIAN_TEST_POSTGRES_DSN"]
fn two_indexers_share_the_queue_and_installing_again_changes_nothing() {
    let mut db = Database::new();
    for turn in 0..40 {
        store(
            &db,
            "a",
            &format!("d{turn}"),
            &[said(&format!("needle {turn}"))],
        );
    }
    db.install_search();
    let other = db.another_store();
    let run = |store: &crate::postgres::PostgresStore| {
        let mut turns = 0;
        loop {
            let step = store.index_records(1_024).unwrap();
            turns += step.turns;
            if !step.more {
                return turns;
            }
        }
    };
    let done = std::thread::scope(|scope| {
        let theirs = scope.spawn(|| run(&other));
        run(&db.store) + theirs.join().unwrap()
    });
    index_all(&db);
    assert!(done <= 40);
    assert_eq!(TABLES.map(|table| count(&db, table)), [40, 40, 40]);
    db.install_search();
    assert_eq!(TABLES.map(|table| count(&db, table)), [40, 40, 40]);
    assert_eq!(count(&db, "record_search_turns WHERE NOT done"), 0);
}
