//! One hook payload in, the verb's envelope out (split from `cli.rs`): the
//! mailbox events, SessionStart's context, and a span event spooled, landed
//! or read by the client's reader, under the session lock.

use std::io::{self, Write};

use super::context::{History, render_session_start};
use super::land::land;
use super::mailbox::{deliver, note_continue};
use super::output::Envelope;
use super::payload::{PROMPT_EVENT, Payload, SESSION_START_EVENT, TOOL_EVENT, reduce_payload};
use super::settings::Settings;
use super::spool::Spool;
use crate::conversation::Error;
use crate::conversation::ids::parse_conversation_id;
use crate::messaging::delivery::context as mailbox_context;
use crate::messaging::mailbox::Mailbox;
use crate::pyfmt::py_str;
use crate::state::records::HistoryReader;
use crate::store::grammar::Actor;
use crate::store::time::Stamp;

/// One payload in, the envelope out.
pub(super) fn record_payload(
    settings: &Settings,
    (payload, watched): (&Payload, bool),
    reserve: usize,
    err: &mut impl Write,
) -> Result<Envelope, Error> {
    let session_id = payload["session_id"].as_str().unwrap_or_default();
    parse_conversation_id(session_id)?;
    let actor =
        Actor::parse(&format!("{}:{session_id}", settings.agent)).map_err(io::Error::other)?;
    let event = payload
        .get("hook_event_name")
        .map_or_else(|| "None".to_string(), py_str);
    let (disposition, record) = reduce_payload(payload);
    let mut envelope = Envelope {
        event,
        session_id: session_id.to_string(),
        actor,
        disposition,
        conversation_id: None,
        turn: None,
        document: None,
        context: None,
        messages: None,
        screen: None,
        client: None,
    };
    let event = envelope.event.as_str();
    if matches!(event, "MailboxPoll" | "MailboxDelivery") {
        // Nothing to give without a profile: there the person has no switch.
        if event == "MailboxDelivery" {
            let store = settings.store.open()?;
            let mailbox = Mailbox::of_mounts(store.as_ref(), &settings.mounts, Some(session_id));
            deliver(&mailbox.with_actor(envelope.actor.clone()), payload)?;
        }
        envelope.messages = Some(Vec::new());
        return Ok(envelope);
    }
    let mount = &settings.mounts[settings.sessions_mount];
    if event == "MailboxContext" {
        let store = settings.store.open()?;
        let mailbox = Mailbox::of_mounts(store.as_ref(), &settings.mounts, Some(session_id));
        let identity = crate::assets::block(crate::assets::MESSAGES, "identity")
            .expect("messages.yaml carries the identity line");
        let identity = crate::text::rstrip(&crate::assets::render(
            &identity,
            &[("session", session_id)],
        ))
        .to_string();
        let inbox = mailbox_context(&mailbox)?;
        let parts: Vec<&str> = [identity.as_str(), inbox.as_str()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect();
        envelope.context = Some(parts.join("\n\n"));
        return Ok(envelope);
    }
    if event == SESSION_START_EVENT {
        let history = HistoryReader::open(&settings.store)?;
        let (store, records) = (history.state(), history.records()?);
        envelope.client = store.client().map(str::to_string);
        let source = payload
            .get("source")
            .filter(|s| !crate::conversation::message::falsy(s));
        let source = source.map_or_else(String::new, py_str);
        envelope.disposition = "context";
        envelope.context = Some(render_session_start(
            History::new(store.as_ref(), records.as_deref()),
            &settings.mounts,
            mount,
            &settings.agent,
            (session_id, &source),
            Stamp::now(),
            reserve,
        )?);
        super::landing::start::direct(settings, session_id, event, false);
        return Ok(envelope);
    }
    let Some(record) = record else {
        return Ok(envelope);
    };
    if super::settings::watched(session_id) {
        // The harness child's watcher records this session (X4a); the
        // inbox still rides along.
        envelope.disposition = "watched";
    } else {
        let spool = Spool::new(&settings.spool);
        let landed = {
            let _held = spool.lock(session_id)?;
            if super::readers::reads(&settings.agent, watched) {
                let call = (session_id, &envelope.actor, event, payload);
                super::readers::land(settings, &spool, call, None, err)?
            } else {
                land(
                    settings,
                    &spool,
                    session_id,
                    &envelope.actor,
                    event,
                    &record,
                )?
            }
        };
        super::landing::start::direct(settings, session_id, event, landed.lander);
        envelope.disposition = landed.disposition;
        envelope.conversation_id = landed.conversation_id;
        envelope.turn = landed.turn;
        envelope.document = landed.document;
        envelope.client = landed.client;
    }
    if matches!(event, PROMPT_EVENT | TOOL_EVENT) {
        // The lineage note a continue call leaves, then the inbox (§34).
        let inbox = settings
            .store
            .open()
            .map_err(Error::from)
            .and_then(|store| {
                let mailbox =
                    Mailbox::of_mounts(store.as_ref(), &settings.mounts, Some(session_id))
                        .with_actor(envelope.actor.clone());
                if event == TOOL_EVENT {
                    note_continue(&mailbox, &mount.scope, payload)?;
                }
                mailbox_context(&mailbox)
            });
        match inbox {
            Ok(inbox) if settings.agent == "claude-code" => {
                envelope.context = Some(inbox).filter(|inbox| !inbox.is_empty());
            }
            Ok(_) => {}
            Err(_) => writeln!(err, "mailbox unavailable; recording remains spooled")?,
        }
    }
    Ok(envelope)
}
