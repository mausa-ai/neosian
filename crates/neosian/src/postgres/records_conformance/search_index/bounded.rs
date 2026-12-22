//! The bounds of one search and what its answer says it left out; and that
//! no search reads another conversation's entries.
use super::*;
use crate::conversation::turn_records::{Coverage, RecordAnswer};
use crate::postgres::record_index::blocks::{held, windows};
use crate::postgres::record_search::Reach;

fn ask(db: &Database, query: &str, order: Order, reach: Reach) -> RecordAnswer {
    let mut asked = search(query, order, Some(&["a"]));
    asked.partial = true;
    db.store
        .search_records_bounded(&asked, 4_096, reach)
        .unwrap()
}

fn turns(answer: &RecordAnswer) -> Vec<u64> {
    answer.hits.iter().map(|hit| hit.turn).collect()
}

/// Forty turns of about 1 KiB: every one says "common" and "ab", the tenth
/// also "rare".
fn forty(db: &Database) {
    for turn in 1..=40 {
        let rare = if turn == 10 { "rare" } else { "" };
        let text = format!("common ab {rare} {}", "filler ".repeat(130));
        assert_eq!(store(db, "a", &format!("d{turn}"), &[said(&text)]), turn);
    }
}

#[test]
#[ignore = "requires NEOSIAN_TEST_POSTGRES_DSN"]
fn a_partial_answer_says_what_it_left_out_and_a_complete_one_is_refused() {
    let mut db = Database::new();
    forty(&db);
    db.install_search();
    let (small, large) = (
        Reach {
            walk: 10_000,
            selective: 20,
            blocks: 20,
            ..Reach::default()
        },
        Reach::default(),
    );

    // Turns that wait and are not read are counted.
    let unread = Reach {
        pending: 5_000,
        pending_complete: 5_000,
        ..large
    };
    let answer = ask(&db, "common", Order::Newest, unread);
    let coverage = answer.coverage.clone().unwrap();
    assert!(coverage.unindexed > 30 && !coverage.complete());
    assert_eq!(turns(&answer)[0], 40);
    let complete = search("common", Order::Newest, Some(&["a"]));
    let refused = db
        .store
        .search_records_bounded(&complete, 4_096, unread)
        .unwrap_err();
    assert_eq!(refused.text(), limits::unindexed(coverage.unindexed));

    index_all(&db);
    let whole = Some(Coverage::default());
    for order in [Order::Newest, Order::Relevance] {
        let answer = ask(&db, "common ab", order, large);
        assert_eq!((answer.hits.len(), &answer.coverage), (40, &whole));
        // A rare word beside a common one decides alone in a large scope,
        // and newest order still requires both.
        let answer = ask(&db, "common rare", order, small);
        assert_eq!(turns(&answer), [10], "{order:?}");
        let skipped = answer.coverage.unwrap().skipped;
        match order {
            Order::Newest => assert!(skipped.is_empty()),
            Order::Relevance => assert_eq!(skipped, ["common"]),
        }
        // A common or a short word alone is searched for from the newest back.
        for query in ["common", "ab", "common ab"] {
            let answer = ask(&db, query, order, small);
            let found = turns(&answer);
            assert!(found.len() >= 5 && found.len() < 20, "{query}: {found:?}");
            assert!(found.contains(&40) && !found.contains(&1));
            let coverage = answer.coverage.unwrap();
            let oldest = answer.hits.iter().map(|hit| hit.created_at.instant()).min();
            assert_eq!(coverage.since.map(|at| at.instant()), oldest);
            assert!(coverage.skipped.is_empty());

            let complete = search(query, order, Some(&["a"]));
            let refused = db
                .store
                .search_records_bounded(&complete, 4_096, small)
                .unwrap_err();
            assert!(
                refused.text().starts_with(limits::BROAD),
                "{}",
                refused.text()
            );
        }
        // Past the most turns one search looks at, the oldest are left out.
        let short = Reach {
            scan: 10_000,
            ..large
        };
        let answer = ask(&db, "rare", order, short);
        assert!(answer.hits.is_empty() && answer.coverage.unwrap().since.is_some());
        let answer = ask(&db, "common", order, short);
        let oldest = answer.hits.iter().map(|hit| hit.created_at.instant()).min();
        assert!((5..15).contains(&answer.hits.len()));
        assert_eq!(
            answer.coverage.unwrap().since.map(|at| at.instant()),
            oldest
        );
        let complete = search("rare", order, Some(&["a"]));
        let refused = db.store.search_records_bounded(&complete, 4_096, short);
        assert!(refused.unwrap_err().text().starts_with(limits::BROAD));
        // Newest order needs no more than a full answer.
        let mut asked = search("common", order, Some(&["a"]));
        (asked.partial, asked.limit) = (true, 2);
        let answer = db
            .store
            .search_records_bounded(&asked, 4_096, small)
            .unwrap();
        assert_eq!(answer.hits.len(), 2);
        assert_eq!(answer.coverage == whole, order == Order::Newest);
        let answer = db
            .store
            .search_records_bounded(&asked, 4_096, short)
            .unwrap();
        assert_eq!(answer.coverage == whole, order == Order::Newest);
    }
}

#[test]
#[ignore = "requires NEOSIAN_TEST_POSTGRES_DSN"]
fn a_newer_turn_with_a_lower_number_is_not_left_out() {
    let mut db = Database::new();
    forty(&db);
    // A restore keeps the times its archive names, in any order.
    for table in ["turns", "record_turns"] {
        db.execute(&format!(
            "UPDATE {{{{schema}}}}.{table} SET created_at = '2099-01-01T00:00:00Z' WHERE turn = 10"
        ));
    }
    db.install_search();
    index_all(&db);
    let short = Reach {
        scan: 10_000,
        ..Reach::default()
    };
    for order in [Order::Newest, Order::Relevance] {
        let answer = ask(&db, "rare", order, short);
        assert_eq!(turns(&answer), [10], "{order:?}");
        assert!(answer.coverage.unwrap().since.is_some());
    }
}

/// The blocks whose fingerprints named them for one word, and the pages read.
fn probed(db: &Database, id: &str, term: &str) -> (f64, i64) {
    let matches = crate::postgres::sql!("search/matches")
        .replace("{{held}}", &held(&windows(term)).unwrap())
        .replace("$1::text[]", &format!("ARRAY['{id}']"))
        .replace("$2::integer[]", "ARRAY[0]")
        .replace("$3::text[]", &format!("ARRAY['{term}']"))
        .replace("$4::text[]", "ARRAY['prompt']")
        .replace("$5::text", "NULL::text")
        .replace("$6::text", "NULL::text")
        .replace("$7::bigint", "NULL::bigint");
    db.execute("SET enable_seqscan = off");
    let rows = db.query(&format!(
        "EXPLAIN (ANALYZE, BUFFERS, FORMAT JSON) {matches}"
    ));
    let plan: Value = rows[0].get(0);
    fn find<'a>(node: &'a Value, index: &str) -> Option<&'a Value> {
        if node["Index Name"] == index {
            return Some(node);
        }
        node["Plans"]
            .as_array()?
            .iter()
            .find_map(|child| find(child, index))
    }
    let root = &plan[0]["Plan"];
    let scan = find(root, "record_search_blocks_pkey").unwrap_or_else(|| panic!("no scan: {plan}"));
    let pages = |key: &str| root[key].as_i64().unwrap();
    (
        scan["Actual Rows"].as_f64().unwrap() * scan["Actual Loops"].as_f64().unwrap(),
        pages("Shared Hit Blocks") + pages("Shared Read Blocks"),
    )
}

#[test]
#[ignore = "requires NEOSIAN_TEST_POSTGRES_DSN"]
fn other_conversations_do_not_change_what_a_search_reads() {
    let mut db = Database::new();
    db.install_search();
    for turn in 0..5 {
        store(
            &db,
            "mine",
            &format!("d{turn}"),
            &[said("a needle in here")],
        );
    }
    index_all(&db);
    db.execute("VACUUM ANALYZE {{schema}}.record_search");
    db.execute("VACUUM ANALYZE {{schema}}.record_search_blocks");
    let (rows, alone) = probed(&db, "mine", "needle");
    assert_eq!(rows, 5.0);
    for other in 0..60 {
        let data: Vec<_> = (0..50)
            .map(|n| said(&format!("needle {n} needles {other}")))
            .collect();
        store(&db, &format!("other{other}"), "d", &data);
    }
    index_all(&db);
    db.execute("VACUUM ANALYZE {{schema}}.record_search");
    db.execute("VACUUM ANALYZE {{schema}}.record_search_blocks");
    let (rows, crowded) = probed(&db, "mine", "needle");
    assert_eq!(rows, 5.0);
    // Each key may be a level deeper in its tree; nothing else changes.
    assert!(
        crowded <= alone * 2 + 8,
        "{alone} pages alone, {crowded} beside 3,000 others"
    );
}
