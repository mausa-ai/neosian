//! Which projects there are and how their logs open, as several computers say and read it.

use super::chain::Stop;
use super::entry::{Kind, index_key};
use super::follow::{Error, Keys};
use super::index::{Book, Index};
use super::keeper::Keeper;
use super::shelf::Shelf;
use crate::testing::Scratch;

const SHOP: &str = "workspace:shop";
const BY: &str = "client:laptop";

/// The keys of the index for so many generations of the person's keys.
fn keys(generations: u8) -> Keys {
    let all = (1..=generations).map(|one| (u32::from(one), index_key(&[one; 32])));
    all.collect()
}

fn index<'a>(home: &'a Scratch, host: &'a Shelf, generations: u8) -> Index<'a> {
    Index::open(home.path(), "ada", keys(generations), host).unwrap()
}

/// What another computer finds that has nothing yet.
fn fresh(host: &Shelf, generations: u8) -> Book {
    let phone = Scratch::new(&format!("index-{}", uuid::Uuid::new_v4()));
    index(&phone, host, generations).refresh(BY).unwrap()
}

fn ids(host: &Shelf) -> Vec<String> {
    let logs = host.logs().unwrap().into_iter();
    logs.filter(|one| one.kind != "index")
        .map(|one| one.id)
        .collect()
}

#[test]
fn a_project_has_the_same_logs_on_every_computer() {
    let host = Shelf::default();
    let (laptop, desk) = (Scratch::new("index-1"), Scratch::new("index-2"));
    let (one, two) = (index(&laptop, &host, 1), index(&desk, &host, 1));
    let shop = one.project(SHOP, "shop", true, BY).unwrap();
    assert_eq!(two.project(SHOP, "another name", true, BY).unwrap(), shop);
    let own = two.project("user:ada", "", false, BY).unwrap();
    assert_eq!(own.history, None);
    let logs = [&shop.memory, shop.history.as_ref().unwrap(), &own.memory];
    let (here, there) = (one.refresh(BY).unwrap(), two.refresh(BY).unwrap());
    assert!(here == there && here == fresh(&host, 1));
    for log in logs {
        let (number, key) = here.keys(log).newest().unwrap();
        assert!(number == 1 && there.keys(log).get(1) == Some(key));
    }
    assert_eq!(ids(&host).len(), 3);
    assert!(here.keys("no such log").newest().is_none());
}

#[test]
fn a_project_without_a_name_gets_the_first_one() {
    let host = Shelf::default();
    let (laptop, desk) = (Scratch::new("index-name-1"), Scratch::new("index-name-2"));
    let (one, two) = (index(&laptop, &host, 1), index(&desk, &host, 1));
    let before = one.project(SHOP, "", true, BY).unwrap();
    let named = two.project(SHOP, "shop", true, BY).unwrap();
    assert_eq!((&*named.name, &named.memory), ("shop", &before.memory));
    assert_eq!(one.project(SHOP, "other", true, BY).unwrap(), named);
    assert_eq!(fresh(&host, 1).projects[SHOP], named);
}

#[test]
fn computers_that_begin_at_once_agree_on_one() {
    let host = Shelf::default();
    let homes: Vec<_> = (0..4)
        .map(|one| Scratch::new(&format!("index-race-{one}")))
        .collect();
    let found: Vec<_> = std::thread::scope(|scope| {
        let all = homes.iter().map(|home| {
            let host = &host;
            scope.spawn(move || {
                index(home, host, 1)
                    .project(SHOP, "shop", true, BY)
                    .unwrap()
            })
        });
        let all: Vec<_> = all.collect();
        all.into_iter().map(|one| one.join().unwrap()).collect()
    });
    assert!(found.iter().all(|one| *one == found[0]));
    // Nothing is left of the logs that came too late.
    assert_eq!(ids(&host).len(), 2);
    assert_eq!(fresh(&host, 1).projects[SHOP], found[0]);
}

#[test]
fn after_a_computer_is_removed_every_log_gets_a_new_key() {
    let host = Shelf::default();
    let (laptop, desk) = (Scratch::new("index-new-1"), Scratch::new("index-new-2"));
    let shop = index(&laptop, &host, 1)
        .project(SHOP, "shop", true, BY)
        .unwrap();
    let before = index(&desk, &host, 1).refresh(BY).unwrap();
    let after = index(&laptop, &host, 2).refresh(BY).unwrap();
    for log in [&shop.memory, shop.history.as_ref().unwrap()] {
        let (old, new) = (before.keys(log), after.keys(log));
        assert_eq!(new.newest().unwrap().0, 2);
        assert!(new.get(1) == old.get(1) && new.get(2) != old.get(1));
    }
    // Once is enough, whoever comes next.
    assert!(index(&desk, &host, 2).refresh(BY).unwrap() == after);
    assert!(fresh(&host, 2) == after);
    // The one that was removed has the key from before and learns no other.
    let removed = Scratch::new("index-new-3");
    let stopped = index(&removed, &host, 1).refresh(BY);
    assert!(matches!(stopped, Err(Error::Stopped(Stop::Key(2)))));
    let known = Book::open(removed.path()).unwrap().keys(&shop.memory);
    assert!(known.get(1) == after.keys(&shop.memory).get(1) && known.get(2).is_none());
}

#[test]
fn a_log_that_begins_anew_is_empty_and_the_old_one_is_gone() {
    let host = Shelf::default();
    let laptop = Scratch::new("index-anew");
    let index = index(&laptop, &host, 1);
    let made = index.introduce(SHOP, "shop", Some("sha256:one"), true, BY);
    let before = made.unwrap();
    index.begin_anew(SHOP, Kind::History, BY).unwrap();
    let after = index.project(SHOP, "shop", true, BY).unwrap();
    assert_eq!(after.memory, before.memory);
    assert_eq!(after.repository.as_deref(), Some("sha256:one"));
    assert_ne!(after.history, before.history);
    let old = before.history.unwrap();
    assert!(!ids(&host).contains(&old) && ids(&host).len() == 2);
    assert!(index.book().unwrap().keys(&old).newest().is_none());
    index.end(SHOP, BY).unwrap();
    assert!(ids(&host).is_empty() && fresh(&host, 1).projects.is_empty());
    // It can be there again, with nothing in it.
    let again = index.project(SHOP, "shop", true, BY).unwrap();
    assert_ne!(again.memory, after.memory);
}
