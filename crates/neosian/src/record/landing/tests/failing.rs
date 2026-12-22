//! A turn its store keeps failing on (`failing.rs`), against `http.rs` on
//! an injected clock: its failures are counted in its state, which a state
//! without the keys reads and writes as before; it is held only after five
//! failures, an hour and proof that the store takes turns, which is another
//! conversation's turn landed in the run or the next turn landed in its
//! place; an outage of days holds nothing and lands in order afterwards; a
//! turn whose seal was in flight is held as maybe stored; a retry counts
//! anew; and a conversation whose first pending turn has failed goes last.

use std::cell::Cell;
use std::fs;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use serde_json::Value;

use super::super::cap::Cap;
use super::super::destination::stamp;
use super::super::failing::{AN_HOUR, TIMES, count, last};
use super::super::gate::{Gated, land};
use super::super::queue::Queue;
use super::super::requeue::{MAY_BE_STORED, Outcome, retry};
use super::super::rules::{Failed, Stop};
use super::super::state::{Reason, State};
use super::super::turn::{Here, Run};
use super::attempt::queued;
use super::http::{Reply, Server, written};
use super::requeue::{ask, back, chosen, closed, plant, stays};
use super::{ID, spool, state};
use crate::record::land::here;
use crate::record::settings::Settings;
use crate::testing::Scratch;

thread_local! {
    static NOW: Cell<SystemTime> = const { Cell::new(SystemTime::UNIX_EPOCH) };
}

fn clock() -> SystemTime {
    NOW.with(Cell::get)
}

/// `seconds` after, or before, the first failure of these tests.
fn at(seconds: i64) -> SystemTime {
    let base = SystemTime::UNIX_EPOCH + Duration::from_secs(1_795_000_000);
    match seconds < 0 {
        true => base - Duration::from_secs(seconds.unsigned_abs()),
        false => base + Duration::from_secs(seconds.unsigned_abs()),
    }
}

/// One lander's landing of the conversation at `now`; `landed` is when its
/// run began a conversation that landed a turn at the destination.
fn landing(settings: &Settings, now: i64, landed: Option<i64>) -> Run {
    NOW.with(|clock| clock.set(at(now)));
    let cap = Cap::on(clock);
    let here = Here {
        landed: landed.map(|landed| stamp(at(landed))),
        ..here(settings, &cap)
    };
    let home = settings.spool.parent().unwrap();
    match land(&Queue::new(&settings.spool), ID, &here, home).unwrap() {
        Gated::Ran(run) => *run,
        _ => panic!("the destination was open and the conversation free"),
    }
}

/// A server that answers 500 to every request of the first draft it meets
/// and takes every other as a store does.
fn server() -> Server {
    let (first, turns) = (Mutex::new(None::<Value>), Mutex::new(0));
    Server::new(move |path, body| {
        if !path.ends_with("write_records") {
            return None;
        }
        let mut first = first.lock().unwrap();
        if *first.get_or_insert_with(|| body["draft"].clone()) == body["draft"] {
            return Some(failure());
        }
        let mut turns = turns.lock().unwrap();
        *turns += u64::from(body["seal"] == true);
        Some(written(body, *turns))
    })
}

/// The drafts of the parts that sealed a turn, in the order they arrived.
/// (The sessions document of a landed turn cannot be written to `http.rs`,
/// so a run reports such a turn as undocumented.)
fn sealed(server: &Server) -> Vec<Value> {
    let parts = server.parts();
    let seals = parts.iter().filter(|part| part["seal"] == true);
    seals.map(|part| part["draft"].clone()).collect()
}

fn failure() -> Reply {
    (500, vec![], Value::String("statement timeout".into()))
}

fn pending(settings: &Settings, n: u64) -> State {
    let directory = Queue::new(&settings.spool).pending_dir(ID);
    State::read(&Queue::part(&directory, n, "state")).unwrap()
}

fn reason(settings: &Settings, n: u64) -> Value {
    let directory = Queue::new(&settings.spool).held_dir(ID);
    serde_json::from_slice(&fs::read(Queue::part(&directory, n, "reason")).unwrap()).unwrap()
}

fn failing(run: &Run) -> bool {
    let sent = Some(Failed(Some(500)));
    matches!(&run.stopped, Some(Stop::Wait { failing: true, sent: s, .. }) if *s == sent)
}

#[test]
fn a_state_without_the_keys_reads_and_writes_as_before() {
    let scratch = Scratch::new("failing-state");
    let file = scratch.path().join("1.state");
    let mut written = state("{}", 9);
    let before = written.text();
    assert!(!before.contains("fail"), "{before}");
    fs::write(&file, &before).unwrap();
    assert_eq!(State::read(&file).unwrap(), written);
    assert_eq!(
        count(&mut written, Failed(None), "lost", None, stamp(at(0))),
        None
    );
    written.write(&file).unwrap();
    assert_eq!(State::read(&file).unwrap(), written);
    let since = "\"failed\":1,\"failing_since\":\"2026-11-18T11:06:40.000000Z\"}\n";
    assert_eq!(written.text(), before.replace("}\n", &format!(",{since}")));
}

#[test]
fn a_turn_is_due_after_five_failures_and_an_hour_and_proved_by_a_later_landing() {
    let mut counted = state("{}", 9);
    let now = |seconds: i64| stamp(at(seconds));
    let fail = |counted: &mut State, seconds: i64, landed: Option<i64>| {
        let failed = Failed(Some(502));
        count(
            counted,
            failed,
            "[bad] gateway",
            landed.map(now),
            now(seconds),
        )
    };
    let mut fail = |seconds, landed| fail(&mut counted, seconds, landed);
    // Four failures over two hours are not enough.
    for seconds in [0, 60, 2 * AN_HOUR] {
        assert_eq!(fail(seconds, Some(seconds)), None);
    }
    assert_eq!(TIMES, 5);
    assert_eq!(fail(2 * AN_HOUR + 60, Some(AN_HOUR)), None);
    // A landing before the first failure proves nothing; one since does.
    let (held, proved) = fail(3 * AN_HOUR, Some(-1)).unwrap();
    assert!(!proved);
    assert_eq!(
        serde_json::from_str::<Value>(&held.text()).unwrap(),
        serde_json::json!({"reason": "failing", "status": 502, "code": null, "message":
            "the store failed on this turn 5 times since 2026-11-18T11:06:40.000000Z while \
             it took other turns; the last time: status 502, [bad] gateway"})
    );
    assert!(fail(3 * AN_HOUR + 1, Some(0)).unwrap().1);
    // A clock set back, and a since that cannot be read, start it again.
    assert_eq!(fail(-10, Some(0)), None);
    assert_eq!(counted.failed, 7);
    counted.failing_since = Some("then".into());
    let failed = Failed(None);
    assert_eq!(count(&mut counted, failed, "lost", None, now(0)), None);
    assert_eq!(counted.failed, 1);
}

#[test]
fn an_outage_of_days_holds_nothing_and_the_queue_lands_in_order_afterwards() {
    let scratch = Scratch::new("failing-outage");
    let up = Arc::new(AtomicBool::new(false));
    let flag = up.clone();
    let server = Server::new(move |path, body| {
        let answer = || match flag.load(Ordering::SeqCst) {
            true => written(body, 1),
            false => failure(),
        };
        path.ends_with("write_records").then(answer)
    });
    let settings = queued(scratch.path(), &server.url, &["first", "second"]);
    let queue = Queue::new(&settings.spool);
    for run in 0..12 {
        // Every run of three days fails; a turn landed elsewhere long ago
        // is no proof for a turn that began to fail after it.
        let run = landing(&settings, run * 6 * AN_HOUR, Some(-1));
        assert!(failing(&run) && run.refused.is_empty() && run.undocumented.is_none());
        assert_eq!(queue.pending(ID).unwrap(), [1, 2]);
    }
    assert!(!settings.spool.join("held").exists());
    assert_eq!(pending(&settings, 1).failed, 12);
    up.store(true, Ordering::SeqCst);
    let run = landing(&settings, 80 * AN_HOUR, None);
    assert_eq!((run.stopped, run.refused.len()), (None, 0));
    // The turn that failed for days is the first the store seals.
    let first = server.log.lock().unwrap()[1].1["draft"].clone();
    let sealed = sealed(&server);
    assert_eq!((sealed.len(), &sealed[0]), (2, &first));
    assert!(queue.pending(ID).unwrap().is_empty());
    assert!(!settings.spool.join("held").exists());
}

#[test]
fn a_failing_turn_is_held_once_the_next_turn_lands_in_its_place() {
    let scratch = Scratch::new("failing-next");
    let server = server();
    let settings = queued(scratch.path(), &server.url, &["poison", "fine", "last"]);
    let queue = Queue::new(&settings.spool);
    // Four failures, and a fifth before the hour: the order stays, and
    // nothing of a later turn is sent.
    for seconds in [0, 900, 1_800, 2_700, AN_HOUR - 1] {
        let run = landing(&settings, seconds, None);
        assert!(failing(&run) && run.refused.is_empty(), "{seconds}");
        assert_eq!(queue.pending(ID).unwrap(), [1, 2, 3]);
    }
    let drafts = |server: &Server| {
        let log = server.log.lock().unwrap();
        let mut drafts: Vec<String> = log.iter().map(|(_, b)| b["draft"].to_string()).collect();
        drafts.retain(|draft| draft != "null");
        drafts.dedup();
        drafts.len()
    };
    assert_eq!((drafts(&server), pending(&settings, 1).failed), (1, 5));
    // The hour passed: the next turn is tried in its place and lands, so
    // the store takes turns, and the first is held; the rest goes on.
    let run = landing(&settings, AN_HOUR + 60, None);
    assert_eq!((sealed(&server).len(), &run.stopped), (2, &None));
    let [(1, message)] = run.refused.as_slice() else {
        panic!("{:?}", run.refused)
    };
    assert!(message.starts_with("the store failed on this turn 6 times since "));
    assert!(message.contains("; the last time: status 500, the destination answered 500: "));
    let held = reason(&settings, 1);
    assert_eq!(
        (&held["reason"], &held["status"], held.get("may_be_stored")),
        (&"failing".into(), &500.into(), None)
    );
    assert!(queue.pending(ID).unwrap().is_empty());
    let kept = State::read(&Queue::part(&queue.held_dir(ID), 1, "state")).unwrap();
    assert_eq!(kept.failed, 6);
}

#[test]
fn a_failing_turn_is_held_once_another_conversation_landed_in_the_run() {
    let scratch = Scratch::new("failing-others");
    let server = server();
    let settings = queued(scratch.path(), &server.url, &["poison"]);
    let queue = Queue::new(&settings.spool);
    for seconds in [0, 900, 1_800, 2_700] {
        assert!(failing(&landing(&settings, seconds, Some(seconds))));
    }
    // Due, and alone in its conversation: without a landing since its
    // first failure it stays, with one it is held.
    assert!(failing(&landing(&settings, AN_HOUR, None)));
    assert!(failing(&landing(&settings, 2 * AN_HOUR, Some(-1))));
    assert_eq!(queue.pending(ID).unwrap(), [1]);
    let run = landing(&settings, 3 * AN_HOUR, Some(3 * AN_HOUR - 1));
    assert_eq!((run.refused.len(), run.stopped), (1, None));
    assert_eq!(reason(&settings, 1)["reason"], "failing");
    assert!(queue.pending(ID).unwrap().is_empty());
}

#[test]
fn a_turn_whose_seal_was_in_flight_is_held_as_maybe_stored_and_a_retry_counts_anew() {
    let scratch = Scratch::new("failing-sealing");
    let server = server();
    let settings = queued(scratch.path(), &server.url, &["poison", "fine"]);
    let queue = Queue::new(&settings.spool);
    let file = Queue::part(&queue.pending_dir(ID), 1, "state");
    let mut sealing = State::read(&file).unwrap();
    (sealing.sealing, sealing.failed) = (true, 4);
    sealing.failing_since = Some(super::super::draft::micros_z(stamp(at(0))));
    sealing.write(&file).unwrap();
    let run = landing(&settings, AN_HOUR, None);
    assert_eq!((sealed(&server).len(), run.refused.len()), (1, 1));
    let held = reason(&settings, 1);
    assert_eq!(held["may_be_stored"], true);
    let told = held["message"].as_str().unwrap();
    assert!(told.contains("; its seal was sent, so the store may hold it already; "));
    // Only a retry that allows a duplicate puts it back, counted anew.
    let tree = settings.spool.clone();
    let line = fs::read_to_string(Queue::part(&queue.held_dir(ID), 1, "jsonl")).unwrap();
    let line = line.lines().next().unwrap().to_string();
    let mut chosen = chosen(&tree, ID, 1);
    chosen.line = Some(&line);
    assert_eq!(
        stays(retry(&chosen, &ask(false), |_| back())),
        MAY_BE_STORED
    );
    let outcome = retry(&chosen, &ask(true), |_| back()).unwrap();
    assert!(
        matches!(outcome, Outcome::Retried { n: 2, .. }),
        "{outcome:?}"
    );
    let back = pending(&settings, 2);
    assert_eq!(
        (back.failed, back.failing_since, back.sealing),
        (0, None, false)
    );
}

#[test]
fn a_retry_of_a_failing_turn_counts_its_failures_anew() {
    let scratch = Scratch::new("failing-retry");
    let tree = spool(scratch.path());
    let mut failed = closed();
    (failed.failed, failed.failing_since) = (7, Some("2026-11-26T11:30:00.000000Z".into()));
    let held = Reason::answered("failing", Some(500), None, "failed".into());
    plant(&tree, ID, 1, &failed, &held);
    let outcome = retry(&chosen(&tree, ID, 1), &ask(false), |_| back()).unwrap();
    assert!(
        matches!(outcome, Outcome::Retried { n: 2, .. }),
        "{outcome:?}"
    );
    let pending = Queue::new(&tree).pending_dir(ID);
    assert_eq!(
        State::read(&Queue::part(&pending, 2, "state")).unwrap(),
        closed()
    );
}

#[test]
fn a_conversation_whose_first_pending_turn_has_failed_goes_last() {
    let scratch = Scratch::new("failing-last");
    let queue = Queue::new(&spool(scratch.path()));
    let plant = |id: &str, n: u64, failed: u32| {
        let directory = queue.pending_dir(id);
        fs::create_dir_all(&directory).unwrap();
        fs::write(Queue::part(&directory, n, "jsonl"), "{}\n").unwrap();
        let mut planted = state("{}", 3);
        planted.failed = failed;
        planted.write(&Queue::part(&directory, n, "state")).unwrap();
    };
    // `a` and `c` failed at their first turn; `b` only at a later one, and
    // `d` has a state that cannot be read.
    plant("a", 1, 2);
    plant("b", 1, 0);
    plant("b", 2, 9);
    plant("c", 4, 1);
    plant("c", 5, 0);
    plant("d", 1, 0);
    fs::write(Queue::part(&queue.pending_dir("d"), 1, "state"), "{").unwrap();
    let names = ["a", "b", "c", "d", "e"].map(str::to_string).to_vec();
    assert_eq!(last(&queue, names), ["b", "d", "e", "a", "c"]);
}
