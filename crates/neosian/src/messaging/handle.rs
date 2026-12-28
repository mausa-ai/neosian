//! The short name of a message: the first part of its ID, and which time of a
//! repeating or postponed one is meant, such as `4c1f09ae.3`. A person types it; the
//! exact ID stays behind `--json`.

use super::mailbox::Mailbox;
use crate::conversation::Error;

/// How much of an ID a list shows, and the least that a change accepts: what is
/// changed has to be the one that was looked at.
pub const SHOWN: usize = 8;

#[derive(Debug, PartialEq)]
pub struct Handle {
    pub id: String,
    pub occurrence: Option<i64>,
}

impl Handle {
    pub fn parse(text: &str) -> Result<Self, String> {
        let (id, occurrence) = match text.split_once('.') {
            Some((id, number)) => match number.parse() {
                Ok(number) if number > 0 => (id, Some(number)),
                _ => return Err(format!("'{number}' is no number after the point")),
            },
            None => (text, None),
        };
        let id = id.to_ascii_lowercase();
        let known = |byte: u8| byte.is_ascii_hexdigit() || byte == b'-';
        if id.is_empty() || id.len() > 36 || !id.bytes().all(known) {
            return Err(format!(
                "'{text}' is no name of a message; neosian messages list shows them"
            ));
        }
        Ok(Self { id, occurrence })
    }
}

/// The scope and the whole ID that `short` means in `scope`, or in everything that
/// can be read here. `change` asks for more: enough of the ID, and every project read,
/// because one that could not be read may hold another of that name.
pub fn find(
    mailbox: &Mailbox,
    scope: Option<&str>,
    short: &str,
    change: bool,
) -> Result<(String, String), Error> {
    let refused = |text: String| Err(Error::Value(text));
    if change && short.len() < SHOWN {
        return refused(format!(
            "give at least {SHOWN} characters of the name to change a message"
        ));
    }
    let (named, missed) = mailbox.named(scope)?;
    if change && !missed.is_empty() {
        return refused(format!(
            "nothing was changed, because another message may have that name: {}",
            missed.join("; ")
        ));
    }
    let mut found: Vec<_> = named
        .into_iter()
        .filter(|(_, id)| id.starts_with(short))
        .collect();
    match found.len() {
        1 => Ok(found.remove(0)),
        0 if missed.is_empty() => refused(format!("no message is named {short}")),
        0 => refused(format!(
            "no message is named {short} in what could be read; {}",
            missed.join("; ")
        )),
        _ => {
            let names: Vec<_> = found.iter().map(|(_, id)| id.as_str()).collect();
            refused(format!("{short} means several: {}", names.join(", ")))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_handle_is_the_start_of_an_id_and_a_number() {
        let handle = |id: &str, occurrence| Handle {
            id: id.into(),
            occurrence,
        };
        assert_eq!(
            Handle::parse("4C1F09AE.3").unwrap(),
            handle("4c1f09ae", Some(3))
        );
        assert_eq!(Handle::parse("4c1f").unwrap(), handle("4c1f", None));
        for wrong in ["", "xyz", "4c1f.", "4c1f.0", "4c1f.a", "4c1f 09"] {
            assert!(Handle::parse(wrong).is_err(), "{wrong}");
        }
    }
}
