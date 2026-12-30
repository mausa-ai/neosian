//! What kind of computer this is, for its card where the person sees their
//! machines. Never a serial number or anything else that names one computer
//! among others of its kind, and nothing is decided by it.

use super::{host, local};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::Path;

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Computer {
    /// Null where it cannot be told.
    pub kind: Option<String>,
    pub system: String,
    /// As its maker calls it.
    pub model: Option<String>,
}

/// What the host was last told, by which version and with which credential.
#[derive(Deserialize, PartialEq, Serialize)]
struct Told {
    version: String,
    credential: String,
    computer: String,
    /// False where the host had no place for it.
    taken: bool,
}
const TOLD: &str = "computer.toml";

/// What boards say whose maker filled in nothing.
const EMPTY: [&str; 7] = [
    "to be filled",
    "system product",
    "system manufacturer",
    "system version",
    "default string",
    "not specified",
    "not applicable",
];

pub(super) fn has(text: &str, any: &[&str]) -> bool {
    let text = text.to_lowercase();
    any.iter().any(|one| text.contains(one))
}

pub(super) fn text(raw: &str) -> Option<String> {
    let text = raw.trim_matches(|c: char| c.is_whitespace() || c == '\0');
    let kept = host::display(text, 128) && !has(text, &EMPTY) && text.parse::<f64>().is_err();
    kept.then(|| text.to_owned())
}

/// A Mac by its product name, such as "MacBook Air (15-inch, M4, 2025)", or by
/// its identifier, such as "Macmini8,1".
#[cfg(any(target_os = "macos", test))]
fn mac(name: &str) -> Option<&'static str> {
    let name = name.to_lowercase().replace(' ', "");
    let kinds = [
        ("virtual", "cloud"),
        ("macbook", "laptop"),
        ("imac", "all_in_one"),
        ("macmini", "mini"),
        ("macstudio", "studio"),
        ("macpro", "tower"),
    ];
    let found = kinds.into_iter().find(|(part, _)| name.contains(part));
    found.map(|(_, kind)| kind)
}

/// The value of `name` in what `ioreg` prints. Its other lines are not kept.
#[cfg(any(target_os = "macos", test))]
fn product_name(printed: &str) -> Option<String> {
    let line = printed
        .lines()
        .find(|line| line.trim_start().starts_with("\"product-name\""))?;
    text(line.split_once("<\"")?.1.split_once("\">")?.0)
}

#[cfg(any(target_os = "macos", windows))]
fn printed(program: &str, args: &[&str]) -> String {
    let output = std::process::Command::new(program)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output();
    let output = output.ok().filter(|output| output.status.success());
    output.map_or_else(String::new, |output| {
        String::from_utf8_lossy(&output.stdout).into_owned()
    })
}

#[cfg(target_os = "macos")]
pub fn this() -> Computer {
    let identifier = text(&printed("/usr/sbin/sysctl", &["-n", "hw.model"]));
    // Where the chip is Apple's: the identifier alone says nothing there.
    let name = product_name(&printed("/usr/sbin/ioreg", &["-rn", "product", "-d1"]));
    let model = name.or(identifier);
    Computer {
        kind: model.as_deref().and_then(mac).map(str::to_owned),
        system: "macos".into(),
        model,
    }
}

#[cfg(windows)]
pub fn this() -> Computer {
    let key = r"HKLM\HARDWARE\DESCRIPTION\System\BIOS";
    super::firmware::registry(&printed("reg", &["query", key])).read("windows")
}

#[cfg(not(any(target_os = "macos", windows)))]
pub fn this() -> Computer {
    let read = |path: &str| std::fs::read_to_string(path).unwrap_or_default();
    // Windows runs this Linux: what it stands on is not to be seen from here.
    let inside_windows = has(&read("/proc/version"), &["microsoft"]);
    // A small board has no such firmware, and says its name elsewhere.
    if let Some(model) = text(&read("/proc/device-tree/model")) {
        return Computer {
            kind: Some("mini".into()),
            system: "linux".into(),
            model: Some(model),
        };
    }
    let firmware = |name: &str| read(&format!("/sys/class/dmi/id/{name}"));
    let mut found = super::firmware::Firmware {
        maker: firmware("sys_vendor"),
        product: firmware("product_name"),
        version: firmware("product_version"),
        enclosure: firmware("chassis_type").trim().parse().ok(),
        guest: has(&read("/proc/cpuinfo"), &["hypervisor"]),
    }
    .read("linux");
    if inside_windows {
        found.kind = None;
    }
    found
}

/// Where to say it, by the host's document.
pub struct Offer<'a> {
    pub endpoint: Option<&'a str>,
    /// The document was kept at an earlier login, and may be from before this.
    pub kept: bool,
    /// It was said when this sign-in began.
    pub said: bool,
}

/// Tell the host, once for each version, credential and answer. What goes wrong
/// is tried at the next refresh, and is nobody's concern.
pub fn tell(agent: &ureq::Agent, home: &Path, url: &str, offer: &Offer<'_>, token: &str) {
    let computer = this();
    let mut now = Told {
        version: crate::version::VERSION.into(),
        credential: local::digest(token.as_bytes()),
        computer: json!(computer).to_string(),
        taken: true,
    };
    let before = local::path(home, TOLD).ok().and_then(|path| {
        let text = std::fs::read_to_string(path).ok()?;
        toml::from_str::<Told>(&text).ok()
    });
    if before.as_ref() == Some(&now) {
        return;
    }
    now.taken = false;
    if offer.endpoint.is_none() && before.as_ref() == Some(&now) {
        return;
    }
    let endpoint = match offer.endpoint {
        None if offer.kept => match host::Discovery::get(agent, url) {
            Ok(document) => document.computer_endpoint,
            Err(_) => return,
        },
        offered => offered.map(str::to_owned),
    };
    now.taken = endpoint.is_some();
    if let Some(endpoint) = endpoint.filter(|_| !offer.said) {
        let sent = agent
            .put(&endpoint)
            .header("Authorization", format!("Bearer {token}"))
            .send_json(&computer);
        // Refused is an answer too; only no answer is worth another try.
        if !sent.is_ok_and(|response| !response.status().is_server_error()) {
            return;
        }
    }
    let _ = local::write(home, TOLD, &now);
}

#[cfg(test)]
#[path = "computer_tests.rs"]
mod tests;
