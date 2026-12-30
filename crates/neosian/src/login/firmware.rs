//! A PC by what its firmware says of it, on Linux and on Windows. Its serial
//! numbers are not read.

use super::computer::{Computer, has, text};
use super::host;

/// Makers of virtual servers whose product names say something to a person.
const RENTED: [&str; 8] = [
    "amazon",
    "digitalocean",
    "google",
    "hetzner",
    "linode",
    "scaleway",
    "vultr",
    "ovh",
];
const VIRTUAL: [&str; 10] = [
    "openstack",
    "qemu",
    "kvm",
    "virtual",
    "vmware",
    "xen",
    "bochs",
    "parallels",
    "droplet",
    "vserver",
];
/// The kinds of enclosure a PC's firmware tells apart (SMBIOS, 7.4.1).
fn enclosure(number: u32) -> Option<&'static str> {
    match number {
        8..=10 | 14 | 30..=32 => Some("laptop"),
        3..=7 | 15 | 16 | 24 => Some("tower"),
        13 => Some("all_in_one"),
        33..=36 => Some("mini"),
        17..=23 | 25 | 28 | 29 => Some("server"),
        _ => None,
    }
}

/// What a PC's firmware says of it.
#[derive(Default)]
pub(super) struct Firmware {
    pub maker: String,
    pub product: String,
    pub version: String,
    pub enclosure: Option<u32>,
    /// The processor says that it is a virtual one.
    pub guest: bool,
}

impl Firmware {
    pub fn read(self, system: &str) -> Computer {
        let whole = format!("{} {}", self.maker, self.product);
        let rented = has(&whole, &RENTED);
        let guest = self.guest || rented || has(&whole, &VIRTUAL);
        // Lenovo puts an order number where others put the name.
        let lenovo = has(&self.maker, &["lenovo"]);
        let product = if lenovo { &self.version } else { &self.product };
        let maker = text(&self.maker);
        let model = text(product).map(|product| match maker {
            Some(maker) if !has(&product, &[&maker.to_lowercase()]) => {
                format!("{maker} {product}")
            }
            _ => product,
        });
        Computer {
            kind: match guest {
                true => Some("cloud".into()),
                false => self.enclosure.and_then(enclosure).map(str::to_owned),
            },
            system: system.into(),
            model: model.filter(|model| (!guest || rented) && host::display(model, 128)),
        }
    }
}

/// Values of a registry key as `reg query` prints them.
#[cfg(any(windows, test))]
pub(super) fn registry(printed: &str) -> Firmware {
    let value = |name: &str| {
        printed.lines().find_map(|line| {
            let rest = line.trim_start().strip_prefix(name)?;
            let (_, value) = rest.trim_start().split_once(char::is_whitespace)?;
            rest.starts_with(char::is_whitespace)
                .then(|| value.trim().to_owned())
        })
    };
    let number = value("EnclosureType");
    let number = number.and_then(|one| u32::from_str_radix(one.trim_start_matches("0x"), 16).ok());
    Firmware {
        maker: value("SystemManufacturer").unwrap_or_default(),
        product: value("SystemProductName").unwrap_or_default(),
        version: value("SystemVersion").unwrap_or_default(),
        enclosure: number,
        guest: false,
    }
}

#[cfg(test)]
#[path = "firmware_tests.rs"]
mod tests;
