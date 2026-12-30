use super::*;

#[test]
fn macs_are_told_apart_by_either_name() {
    for (name, kind) in [
        ("MacBook Air (15-inch, M4, 2025)", Some("laptop")),
        ("MacBookPro16,1", Some("laptop")),
        ("iMac (24-inch, M3)", Some("all_in_one")),
        ("iMacPro1,1", Some("all_in_one")),
        ("Mac mini (2024)", Some("mini")),
        ("Macmini8,1", Some("mini")),
        ("Mac Studio (2025)", Some("studio")),
        ("MacPro7,1", Some("tower")),
        ("VirtualMac2,1", Some("cloud")),
        ("Mac16,13", None),
    ] {
        assert_eq!(mac(name), kind, "{name}");
    }
}

#[test]
fn only_the_product_name_is_kept_of_what_a_mac_prints() {
    let printed = r#"+-o product  <class IOPlatformDevice>
      "raw-panel-serial-number" = <"SECRET">
      "product-name" = <"Mac mini (2024)">
      "coverglass-serial-number" = <"SECRET">"#;
    assert_eq!(product_name(printed).as_deref(), Some("Mac mini (2024)"));
    assert_eq!(product_name("\"serial\" = <\"SECRET\">"), None);
}

#[test]
fn this_computer_is_one_of_the_known_systems() {
    let found = this();
    let system = match std::env::consts::OS {
        "macos" | "windows" => std::env::consts::OS,
        _ => "linux",
    };
    assert_eq!(found.system, system);
    assert!(found.model.is_none_or(|model| host::display(&model, 128)));
}
