//! The formats, against examples another implementation wrote: the host's
//! tests make `vectors.json` with an audited library, and its web app is held
//! to the same file. Never regenerate it from here.

use serde_json::Value;

use super::card::Card;
use super::crypto::{Refused, b64, derive, joined, key, labelled, random, unb64};
use super::envelope::{About, Envelope, Kind, TEXT_BYTES, Tag, Tags};
use super::keys::{Bundle, Holder, Keyring, follow};
use super::people::{Listed, Person, one_line};
use super::pictures::Picture;
use super::videos::seal;

fn vectors() -> Value {
    serde_json::from_str(include_str!("vectors.json")).unwrap()
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap()
}

fn keyring(person: &Value) -> Keyring {
    let seeds: Vec<String> = serde_json::from_value(person["seeds"].clone()).unwrap();
    Keyring::of(text(&person["account"]), 1, &seeds).unwrap()
}

fn bundles(person: &Value) -> Vec<Bundle> {
    serde_json::from_value(person["bundles"].clone()).unwrap()
}

#[test]
fn a_holder_opens_the_keyring_sealed_to_it() {
    let all = vectors();
    let holder = Holder::of(&key(text(&all["holder"]["secret"])).unwrap());
    assert_eq!(holder.public, text(&all["holder"]["public"]));
    assert_eq!(holder.proof, text(&all["holder"]["proof"]));
    let account = text(&all["ada"]["account"]);
    let sealed = text(&all["sealed_keyring"]);
    let opened = Keyring::open(account, &holder, sealed).unwrap();
    assert_eq!(opened.generation(), 2);
    for expected in bundles(&all["ada"]) {
        assert_eq!(opened.bundle(expected.generation).unwrap(), expected);
    }
    let other = Holder::of(&random());
    assert_eq!(Keyring::open(account, &other, sealed).unwrap_err(), Refused);
    let someone = text(&all["bo"]["account"]);
    assert!(Keyring::open(someone, &holder, sealed).is_err());
}

#[test]
fn a_keyring_without_the_machines_proof_is_refused() {
    let holder = Holder::of(&random());
    let info = labelled("keyring", &[b"a", holder.public.as_bytes()]);
    let seal = |proof: &str| {
        let seeds = [b64(&random::<32>())];
        let plain =
            serde_json::json!({"v": 1, "account": "a", "first": 1, "seeds": seeds, "proof": proof});
        super::crypto::hpke_seal(&holder.public, &info, plain.to_string().as_bytes()).unwrap()
    };
    assert!(Keyring::open("a", &holder, &seal(&holder.proof)).is_ok());
    // A host knows the public key, so it can seal. It never sees the proof.
    assert!(Keyring::open("a", &holder, &seal(&holder.public)).is_err());
}

#[test]
fn a_person_opens_what_their_browser_encrypted_for_them() {
    let all = vectors();
    let ada = keyring(&all["ada"]);
    for blob in all["self_encrypted"].as_array().unwrap() {
        let ids: Vec<&str> = blob["ids"].as_array().unwrap().iter().map(text).collect();
        let (label, sealed) = (text(&blob["label"]), text(&blob["blob"]));
        assert_eq!(ada.open_own(label, &ids, sealed), Ok(blob["plain"].clone()));
        assert!(ada.open_own("other", &ids, sealed).is_err());
        assert!(keyring(&all["bo"]).open_own(label, &ids, sealed).is_err());
    }
    let card = serde_json::json!({"name": "Vizir"});
    let sealed = ada.seal_own("agent card", &["1"], &card);
    assert_eq!(ada.open_own("agent card", &["1"], &sealed), Ok(card));
    assert!(ada.open_own("agent card", &["2"], &sealed).is_err());
    assert_eq!(ada.own_seed("a", &["b"]), ada.own_seed("a", &["b"]));
    assert_ne!(ada.own_seed("a", &["b", ""]), ada.own_seed("a", &["", "b"]));
    let invitation = &all["invitation"];
    let secret = key(text(&invitation["secret"])).unwrap();
    assert_eq!(
        b64(&derive(&secret, "invite token")),
        text(&invitation["token"])
    );
}

#[test]
fn members_open_messages_and_every_change_is_refused() {
    let all = vectors();
    let (ada, bo) = (keyring(&all["ada"]), keyring(&all["bo"]));
    let sign = ada.current().sign;
    let messages = all["messages"].as_array().unwrap();
    for message in messages {
        let envelope: Envelope = serde_json::from_value(message["envelope"].clone()).unwrap();
        let readers = message["envelope"]["keys"].as_array().unwrap().len();
        for reader in [&ada, &bo].into_iter().take(readers) {
            let content = envelope.read(reader, &sign).unwrap();
            assert_eq!(content.text, text(&message["text"]));
            assert_eq!(content.about.agent.as_deref(), message["agent"].as_str());
        }
        assert!(envelope.read(&ada, &bo.current().sign).is_err());
    }
    let refused = all["refused"].as_array().unwrap();
    assert!(refused.len() >= 9);
    for case in refused {
        let envelope: Envelope = serde_json::from_value(case["envelope"].clone()).unwrap();
        for reader in [&ada, &bo] {
            assert!(envelope.read(reader, &sign).is_err(), "{}", case["why"]);
        }
    }
}

#[test]
fn a_piece_of_a_video_is_what_the_browser_opens() {
    let video = &vectors()["video"];
    let key = super::crypto::key(text(&video["key"])).unwrap();
    let pieces = video["pieces"].as_array().unwrap();
    assert_eq!(pieces.len(), 2);
    for (number, piece) in pieces.iter().enumerate() {
        let data = unb64(text(&piece["data"])).unwrap();
        let sealed = seal(
            &key,
            text(&video["chat"]),
            text(&piece["id"]),
            number,
            &data,
        );
        assert_eq!(b64(&sealed), text(&piece["sealed"]));
    }
}

#[test]
fn a_picture_opens_and_nothing_that_was_changed_does() {
    let all = &vectors()["pictures"];
    let opened = |case: &Value| {
        let listed = Picture::list(&serde_json::json!([case["picture"]]));
        let sealed = unb64(text(&case["sealed"])).unwrap();
        listed[0].open(text(&case["chat"]), &sealed)
    };
    assert_eq!(b64(&opened(all).unwrap()), text(&all["data"]));
    let refused = all["refused"].as_array().unwrap();
    assert_eq!(refused.len(), 7);
    for case in refused {
        assert!(opened(case).is_err(), "{}", case["why"]);
    }
}

#[test]
fn what_this_binary_writes_opens_for_its_members_alone() {
    let all = vectors();
    let (ada, bo) = (keyring(&all["ada"]), keyring(&all["bo"]));
    let chat = "018f0000-0000-7000-8000-0000000000c1";
    let members = [ada.current(), bo.current()];
    let card = Card::made("018f0000-0000-4000-8000-0000000000d1", &[3; 32], &[]);
    let about = About {
        agent: Some("codex".into()),
        card: Some(card),
        project: Some("plans".into()),
        reply_to: Some("018f0000-0000-4000-8000-0000000000e1".into()),
        tags: Tags::Named(vec![Tag {
            id: None,
            name: "Vizir".into(),
        }]),
        ..About::default()
    };
    let sent = Envelope::write(&ada, &members, (chat, Kind::Title), "Plan 🗺", &about);
    let mut sent = sent.unwrap();
    let time = &sent.sent_at;
    assert_eq!((time.len(), &time[19..20], &time[23..]), (24, ".", "Z"));
    assert_eq!(serde_json::to_value(&sent).unwrap()["kind"], "title");
    for reader in [&ada, &bo] {
        let content = sent.read(reader, &ada.current().sign).unwrap();
        assert_eq!((content.text.as_str(), content.human), ("Plan 🗺", false));
        assert_eq!(content.about, about);
    }
    let stranger = Keyring::of("else", 1, &[b64(&random::<32>())]).unwrap();
    assert!(sent.read(&stranger, &ada.current().sign).is_err());
    sent.chat = "018f0000-0000-7000-8000-0000000000c2".into();
    assert!(sent.read(&bo, &ada.current().sign).is_err());
    let long = "x".repeat(TEXT_BYTES + 1);
    let about = About::default();
    assert!(Envelope::write(&ada, &members, (chat, Kind::Message), &long, &about).is_err());
}

#[test]
fn a_persons_new_keys_have_to_follow_from_the_known_ones() {
    let all = vectors();
    let chain = bundles(&all["ada"]);
    let (first, second) = (&chain[0], &chain[1]);
    assert_eq!(follow(first, &chain).unwrap(), second);
    assert_eq!(follow(second, &chain).unwrap(), second);
    assert_eq!(follow(first, &[]).unwrap(), first);
    let swapped = |change: fn(&mut Bundle)| {
        let mut bundle = second.clone();
        change(&mut bundle);
        follow(first, &[bundle]).is_err()
    };
    assert!(swapped(|bundle| bundle.encrypt = b64(&random::<32>())));
    assert!(swapped(|bundle| bundle.sign = b64(&random::<32>())));
    assert!(swapped(|bundle| bundle.previous = None));
    assert!(swapped(|bundle| bundle.generation = 3));
    assert!(swapped(
        |bundle| bundle.account = "018f0000-0000-7000-8000-00000000000b".into()
    ));
}

#[test]
fn a_contacts_keys_come_from_the_card_and_not_from_the_host() {
    let all = vectors();
    let ada = keyring(&all["ada"]);
    let card = &all["self_encrypted"]
        .as_array()
        .unwrap()
        .iter()
        .find(|blob| blob["label"] == "card")
        .unwrap();
    let bo = text(&card["ids"][0]);
    let listed = |id: &str, bundles: Value| -> Listed {
        let row = serde_json::json!({"id": id, "card": card["blob"], "state": "active",
            "receiving": true, "bundles": bundles, "since": "", "rules": {}});
        serde_json::from_value(row).unwrap()
    };
    let person = Person::read(&ada, listed(bo, all["bo"]["bundles"].clone()));
    assert!(person.name.is_some());
    assert_eq!(person.current().unwrap(), keyring(&all["bo"]).current());
    assert_eq!(
        person.signing(1).unwrap(),
        keyring(&all["bo"]).current().sign
    );
    assert!(person.signing(2).is_err());
    // The host answers for another account, or with keys it made up.
    let moved = Person::read(
        &ada,
        listed("018f0000-0000-7000-8000-00000000000c", Value::Array(vec![])),
    );
    assert!(moved.name.is_none() && moved.current().is_err() && moved.signing(1).is_err());
    let forged = Keyring::of(bo, 1, &[b64(&random::<32>()), b64(&random::<32>())]).unwrap();
    let forged = serde_json::to_value([forged.current()]).unwrap();
    let person = Person::read(&ada, listed(bo, forged));
    assert!(person.current().is_err() && person.signing(2).is_err());
    assert_eq!(
        person.signing(1).unwrap(),
        keyring(&all["bo"]).current().sign
    );
}

#[test]
fn names_are_one_plain_line() {
    assert_eq!(one_line(" Ada\n\u{202e}Lovelace\t ", 80), "Ada Lovelace");
    assert_eq!(one_line("abcdef", 3), "abc");
    assert_eq!(joined(&[b"ab", b""]), [0, 0, 0, 2, b'a', b'b', 0, 0, 0, 0]);
}
