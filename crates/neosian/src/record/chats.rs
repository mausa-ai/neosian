//! The hook of a client that has chats and nothing else (`--tools chat`): it
//! names the session, says what waits to be read, and records nothing.

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::cli::Record;
use super::output::{Envelope, end_turn, respond};
use super::payload::{SESSION_START_EVENT, parse_payload};
use crate::chat::checking::Check;
use crate::chat::{machine, session, turn, unread, words};
use crate::conversation::failed;
use crate::messaging::standing::Standing;
use crate::store::grammar::Actor;

pub fn run(args: &Record, out: &mut impl Write, err: &mut impl Write) -> io::Result<u8> {
    let mut text = String::new();
    io::stdin().read_to_string(&mut text)?;
    let payload = match parse_payload(&text, &args.agent) {
        Ok(payload) => payload,
        Err(message) => return failed(&message, None, args.json, out, err),
    };
    let native = payload["session_id"].as_str().unwrap_or_default();
    let actor = match Actor::parse(&format!("{}:{native}", args.agent)) {
        Ok(actor) => actor,
        Err(message) => return failed(&message, None, args.json, out, err),
    };
    let word = |key: &str| payload.get(key).and_then(Value::as_str);
    let directory = word("cwd").map_or_else(std::env::current_dir, |at| Ok(PathBuf::from(at)))?;
    let home = crate::home::home()?;
    let id = session::placed(&args.agent, native, &directory);
    let event = word("hook_event_name").unwrap_or_default().to_owned();
    let mut envelope = Envelope {
        event,
        session_id: id.clone(),
        actor,
        disposition: "chats",
        conversation_id: None,
        turn: None,
        document: None,
        client: None,
        context: None,
        messages: None,
        screen: None,
    };
    if envelope.event == SESSION_START_EVENT {
        let model = payload.get("model").and_then(Value::as_str);
        let client = (args.agent.as_str(), native, model);
        start(&home, &mut envelope, client, &directory);
        unread::join(
            &mut envelope.context,
            unread::line(&payload, &args.agent, &id),
        );
    } else {
        let came = match crate::chat::checking::check(&payload, &args.agent, &id) {
            Some(Check::Nothing { hidden }) => {
                return end_turn(hidden, out).map(|()| 0);
            }
            Some(Check::Told(told)) => Some(told),
            None => None,
        };
        // What the chat tool may do in this turn rests on it.
        Standing::note(&home, &id, &args.agent, &payload);
        envelope.tell(came);
        envelope.tell(turn::told(&payload, &args.agent, &id));
    }
    respond(&envelope, &args.agent, args.json, out).map(|()| 0)
}

fn start(
    home: &Path,
    envelope: &mut Envelope,
    client: (&str, &str, Option<&str>),
    directory: &Path,
) {
    if machine::opened(home) && !crate::harness::is_child() {
        session::started(home, &envelope.session_id, client, directory);
        let named = words::passage("session", &[("session", &envelope.session_id)]);
        envelope.context = Some(named);
    }
}
