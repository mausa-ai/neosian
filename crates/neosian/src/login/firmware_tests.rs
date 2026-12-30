use super::*;

fn pc(maker: &str, product: &str, version: &str, enclosure: u32) -> Computer {
    let firmware = Firmware {
        maker: format!("{maker}\n"),
        product: format!("{product}\n"),
        version: format!("{version}\n"),
        enclosure: Some(enclosure),
        guest: false,
    };
    firmware.read("linux")
}

fn is(found: Computer, kind: Option<&str>, model: Option<&str>) {
    assert_eq!(
        (found.kind.as_deref(), found.model.as_deref()),
        (kind, model)
    );
}

#[test]
fn a_pc_is_what_its_firmware_says() {
    let dell = pc("Dell Inc.", "XPS 15 9530", "", 10);
    is(dell, Some("laptop"), Some("Dell Inc. XPS 15 9530"));
    let lenovo = pc("LENOVO", "21HMCTO1WW", "ThinkPad X1 Carbon Gen 11", 10);
    is(
        lenovo,
        Some("laptop"),
        Some("LENOVO ThinkPad X1 Carbon Gen 11"),
    );
    let twice = pc("HP", "HP ProDesk 600", "", 3);
    is(twice, Some("tower"), Some("HP ProDesk 600"));
    let rack = pc("Supermicro", "SYS-1029", "0123456789", 23);
    is(rack, Some("server"), Some("Supermicro SYS-1029"));
    let blank = pc("To Be Filled By O.E.M.", "System Product Name", "", 3);
    is(blank, Some("tower"), None);
    is(pc("ACME", "One", "", 1), None, Some("ACME One"));
}

#[test]
fn a_virtual_server_is_one_whatever_its_enclosure() {
    let stack = pc("OpenStack Foundation", "OpenStack Nova", "19.3.2", 1);
    is(stack, Some("cloud"), None);
    let rented = pc("Hetzner", "vServer", "20171111", 1);
    is(rented, Some("cloud"), Some("Hetzner vServer"));
    is(pc("QEMU", "Standard PC", "", 1), Some("cloud"), None);
}

#[test]
fn windows_answers_are_read() {
    let printed = "\r\nHKEY_LOCAL_MACHINE\\HARDWARE\\DESCRIPTION\\System\\BIOS\r\n    \
        EnclosureType    REG_DWORD    0xa\r\n    SystemManufacturer    REG_SZ    Dell Inc.\r\n    \
        SystemProductName    REG_SZ    XPS 15 9530\r\n    SystemVersion    REG_SZ    \r\n";
    let found = registry(printed).read("windows");
    assert_eq!(found.system, "windows");
    is(found, Some("laptop"), Some("Dell Inc. XPS 15 9530"));
}
