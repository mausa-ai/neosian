use super::*;

const BODY: &str = "[[mcp_servers]]\nname = \"neosian\"\ntransport = \"stdio\"\ncommand = \"neosian\"\nargs = [\"mcp\"]\n";

const FILE: &str = "# my settings\nactive_model = \"devstral\"\n\n[[mcp_servers]]\nname = \"probe\" # keep\ntransport = \"stdio\"\ncommand = \"python3\"\nargs = [\n  \"-m\",\n  \"probe\",\n]\n\n[mcp_servers.env]\nA = \"1\"\n\n# tools follow\n[tools.bash]\npermission = \"ask\"\n";

#[test]
fn an_element_is_placed_after_the_last_and_removed_to_the_same_bytes() {
    let placed = put(FILE, "mcp_servers", "neosian", BODY).unwrap();
    assert!(placed.contains("A = \"1\"\n\n[[mcp_servers]]\nname = \"neosian\""));
    assert!(
        placed
            .ends_with("args = [\"mcp\"]\n\n# tools follow\n[tools.bash]\npermission = \"ask\"\n")
    );
    assert_eq!(
        put(&placed, "mcp_servers", "neosian", BODY).unwrap(),
        placed
    );
    assert_eq!(
        remove(&placed, "mcp_servers", "neosian").unwrap().unwrap(),
        FILE
    );
    assert_eq!(remove(FILE, "mcp_servers", "neosian").unwrap(), None);
    for text in ["", "x = 1\n", "x = 1\n\n"] {
        let placed = put(text, "mcp_servers", "neosian", BODY).unwrap();
        assert_eq!(
            remove(&placed, "mcp_servers", "neosian").unwrap().unwrap(),
            text
        );
    }
}

#[test]
fn the_element_is_found_by_name_wherever_it_stands() {
    let first = put("", "mcp_servers", "neosian", BODY).unwrap();
    let both = put(
        &first,
        "mcp_servers",
        "probe",
        "[[mcp_servers]]\nname = \"probe\"\ncommand = \"p\"\n",
    )
    .unwrap();
    let replaced = BODY.replace("args = [\"mcp\"]", "args = [\"mcp\", \"--root\", \"/r\"]");
    let edited = put(&both, "mcp_servers", "neosian", &replaced).unwrap();
    assert!(edited.starts_with(&replaced) && edited.ends_with("command = \"p\"\n"));
    let added = add(&both, "mcp_servers", "neosian", "disabled = false\n").unwrap();
    assert!(added.starts_with("[[mcp_servers]]\ndisabled = false\nname = \"neosian\""));
    let kept = remove(&both, "mcp_servers", "neosian").unwrap().unwrap();
    assert_eq!(kept, "[[mcp_servers]]\nname = \"probe\"\ncommand = \"p\"\n");
}

#[test]
fn other_forms_and_a_name_given_twice_are_refused() {
    let twice = format!("{BODY}\n{BODY}");
    assert!(
        put(&twice, "mcp_servers", "neosian", BODY)
            .unwrap_err()
            .contains("two")
    );
    assert!(remove(&twice, "mcp_servers", "neosian").is_err());
    let inline = "mcp_servers = [{ name = \"probe\", command = \"p\" }]\n";
    assert!(put(inline, "mcp_servers", "neosian", BODY).is_err());
    let table = "[mcp_servers.neosian]\ncommand = \"neosian\"\n";
    assert!(put(table, "mcp_servers", "neosian", BODY).is_err());
    assert!(put("[[mcp_servers]\n", "mcp_servers", "neosian", BODY).is_err());
    let hidden = "note = \"\"\"\n[[mcp_servers]]\n\"\"\"\n";
    assert!(put(hidden, "mcp_servers", "neosian", BODY).is_err());
}
