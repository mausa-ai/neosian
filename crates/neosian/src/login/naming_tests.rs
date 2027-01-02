//! Projects that the host knows by numbers only, on a computer that may read their names.

use serde_json::{Value, json};

use super::{Called, folder, free, name, plain};
use crate::login::host::Machine;
use crate::store::fileio::private_mkdir;
use crate::testing::Scratch;

const ID: [&str; 3] = [
    "00000000-0000-4000-8000-000000000001",
    "00000000-0000-4000-8000-000000000002",
    "00000000-0000-4000-8000-000000000003",
];

fn mount(path: &str, scope: &str) -> Value {
    json!({"path": path, "source": "cloud", "scope": scope, "access": "ro"})
}

/// The person's own, `project` and `project-2`, which see each other.
fn assigned(is_sealed: bool) -> Machine {
    let aliases = ["personal", "project", "project-2"];
    let profile = |at: usize| {
        let mut mounts = vec![mount("me", "user:ada")];
        mounts.push(mount("project", &format!("workspace:{}", ID[at])));
        let others = (1..3).filter(|other| at > 0 && *other != at);
        let others = others.map(|one| (format!("ws-{}", aliases[one]), ID[one]));
        mounts.extend(others.map(|(path, id)| mount(&path, &format!("workspace:{id}"))));
        json!({"profile_format": 1, "workspace_id": ID[at], "name": "Project",
            "sources": ["cloud"], "mounts": mounts})
    };
    let profiles: Value = (0..3)
        .map(|at| (aliases[at].to_owned(), profile(at)))
        .collect::<serde_json::Map<_, _>>()
        .into();
    let logs = is_sealed.then_some("https://example.test/logs");
    serde_json::from_value(json!({
        "machine_format": 1, "account": {"id": "ada", "email": "ada@example.test"},
        "state_url": "https://example.test/state", "logs_endpoint": logs,
        "default_profile": "personal", "profiles": profiles,
        "repositories": [{"key": "sha256:one", "profile": "project"},
            {"key": "sha256:two", "profile": "project-2"}],
    }))
    .unwrap()
}

/// What the index says, as it was read here before.
fn reads(home: &Scratch, names: &[(usize, &str)]) {
    let project = |(at, name): &(usize, &str)| {
        let project = json!({"name": name, "memory": "m", "history": "h"});
        (format!("workspace:{}", ID[*at]), project)
    };
    let projects: serde_json::Map<_, _> = names.iter().map(project).collect();
    let book = json!({"read": null, "projects": projects, "keys": {}});
    let folder = folder(home.path(), "ada");
    private_mkdir(&folder).unwrap();
    std::fs::write(folder.join("index.json"), book.to_string()).unwrap();
}

fn called(all: &[(&str, &str)]) -> Called {
    let all = all.iter().map(|(a, b)| ((*a).into(), (*b).into()));
    all.collect()
}

fn paths(doc: &Machine, profile: &str) -> Vec<String> {
    let mounts = doc.profiles[profile].mounts.iter();
    mounts.map(|one| one.path.clone()).collect()
}

#[test]
fn a_host_that_knows_the_names_is_believed() {
    let home = Scratch::new("naming-standard");
    let mut doc = assigned(false);
    let found = name(home.path(), None, &mut doc);
    assert_eq!(found["project-2"], "project-2");
    assert_eq!(paths(&doc, "project"), ["me", "project", "ws-project-2"]);
    assert_eq!(doc.profiles["project"].name, "Project");
}

#[test]
fn the_index_says_what_projects_are_called() {
    let home = Scratch::new("naming-sealed");
    reads(&home, &[(1, "My Shop"), (2, "me")]);
    let mut doc = assigned(true);
    let found = name(home.path(), None, &mut doc);
    let expected = [
        ("personal", "personal"),
        ("project", "my-shop"),
        ("project-2", "me"),
    ];
    assert_eq!(found, called(&expected));
    assert!(doc.profiles.keys().eq(["me", "my-shop", "personal"]));
    assert_eq!(doc.profiles["my-shop"].name, "my-shop");
    assert_eq!(paths(&doc, "my-shop"), ["me", "project", "ws-me"]);
    assert_eq!(paths(&doc, "me"), ["me", "project", "my-shop"]);
    let bound: Vec<_> = doc.repositories.iter().map(|one| &*one.profile).collect();
    assert_eq!(bound, ["my-shop", "me"]);
}

#[test]
fn what_nobody_can_name_yet_waits() {
    let home = Scratch::new("naming-waits");
    let mut doc = assigned(true);
    assert_eq!(
        name(home.path(), None, &mut doc),
        called(&[("personal", "personal")])
    );
    assert!(doc.profiles.keys().eq(["personal"]) && doc.repositories.is_empty());

    reads(&home, &[(1, "shop")]);
    let mut doc = assigned(true);
    name(home.path(), None, &mut doc);
    assert!(doc.profiles.keys().eq(["personal", "shop"]));
    assert_eq!(paths(&doc, "shop"), ["me", "project"]);
}

#[test]
fn a_project_of_the_persons_own_keeps_its_name() {
    let home = Scratch::new("naming-own");
    reads(&home, &[(1, "shop"), (2, "farm")]);
    let own = home.path().join("profiles");
    private_mkdir(&own).unwrap();
    std::fs::write(own.join("shop.toml"), "").unwrap();
    let mut doc = assigned(true);
    name(home.path(), None, &mut doc);
    assert!(doc.profiles.keys().eq(["farm", "personal", "shop-2"]));
}

#[test]
fn a_name_is_one_that_commands_and_folders_take() {
    for (name, expected) in [
        ("neosian", "neosian"),
        ("My Shop", "my-shop"),
        ("cloud.neosian.com", "cloud-neosian-com"),
        ("2048", "workspace-2048"),
        ("--", "workspace"),
        ("\u{e9}t\u{e9}", "t"),
    ] {
        assert_eq!(plain(name), expected);
        crate::profile::validate::name(&plain(name)).unwrap();
    }
    let mut taken = ["new".to_owned()].into();
    let long = "a".repeat(80);
    let found: Vec<_> = ["new", "shop", "shop", &long, &long]
        .map(|one| free(one, &mut taken))
        .into();
    assert_eq!(found[..3], ["new-2", "shop", "shop-2"]);
    assert_eq!(found[3], long[..64]);
    assert_eq!(found[4], format!("{}-2", &long[..62]));
}
