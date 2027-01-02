//! What a session hears of chat messages at its own turns, in the clients
//! where nothing outside starts one: at a prompt, and about once a minute
//! while it works. It is told who wrote and in which chat, once for each
//! message, and never what. Nothing here starts a turn.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::act_choices::Chosen;
use super::checking::{self, Checks};
use super::host::Result;
use super::machine;
use super::reading::Window;
use super::service::{Chat, Chats, Message, within};
use super::session::{Me, project};
use super::show;
use super::words::say;
use crate::record::payload::{PROMPT_EVENT, Payload, TOOL_EVENT};
use crate::store::time::Stamp;

pub const CLIENTS: [&str; 4] = ["agy", "cursor", "muse-code", "vibe"];

/// Seconds between two looks while a session works.
const OFTEN: u64 = 60;
/// Seconds without a look, at a prompt too, after a host did not answer.
const LATER: u64 = 300;
/// A look does not hold up a prompt longer than this for a slow host.
pub(super) const QUICK: u64 = 2;
/// Another session has this long to take a message before this one hears, and
/// longer while one is listening: it is told when its turn is over.
const OTHERS: u64 = 60;
const LISTENED: u64 = 1800;
const SHOWN: usize = 3;

/// What the agent is told, and the line for the person beside it.
pub struct Told {
    pub text: String,
    pub screen: String,
}

/// A chat as this session knows it.
#[derive(Clone, Default, Deserialize, Serialize)]
struct Seen {
    /// Up to where its unread messages were told; see [`Row::mark`].
    told: u64,
    /// The session read it or wrote in it.
    mine: bool,
}

/// What is kept for one session, by the name its context banner gives it.
#[derive(Default, Deserialize, Serialize)]
pub(super) struct Kept {
    /// Before this time only a prompt looks, or nothing after a failure.
    next: u64,
    failed: bool,
    chats: BTreeMap<String, Seen>,
    #[serde(default)]
    pub(super) checks: Checks,
}

#[derive(Deserialize)]
pub(super) struct Row {
    id: String,
    contact_id: Option<String>,
    last_at: String,
    pub(super) unread: u64,
    first_unread: Option<u64>,
    /// One of them calls this agent by its card.
    #[serde(default)]
    called: bool,
    /// `session` for the page of this session, where its person answered.
    #[serde(default)]
    kind: String,
}

impl Row {
    /// Grows with every new message, and not when some are read: where the
    /// unread part starts moves up by as many as it loses.
    fn mark(&self) -> u64 {
        self.first_unread.unwrap_or(0) + self.unread
    }

    fn page(&self) -> bool {
        self.kind == "session"
    }
}

pub(super) fn now() -> u64 {
    let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    since.map_or(0, |since| since.as_secs())
}

fn file(home: &Path, session: &str) -> PathBuf {
    let name = crate::clients::receipt::sha256(session.as_bytes());
    home.join("login/chat-turns").join(format!("{name}.json"))
}

impl Kept {
    pub(super) fn of(home: &Path, session: &str) -> Self {
        let text = std::fs::read_to_string(file(home, session)).unwrap_or_default();
        serde_json::from_str(&text).unwrap_or_default()
    }

    pub(super) fn save(&self, home: &Path, session: &str) -> bool {
        let text = serde_json::to_string(self).expect("plain data");
        super::closed::keep(&file(home, session), &text)
    }

    fn tell(&mut self, row: &Row) {
        self.chats.entry(row.id.clone()).or_default().told = row.mark();
    }
}

/// Whether this hook call can tell the model something, and whether it is a
/// prompt. Each client takes context at some of its events only.
pub(crate) fn moment(payload: &Payload, agent: &str) -> Option<bool> {
    let text = |key: &str| payload.get(key).and_then(Value::as_str).unwrap_or("");
    // A subagent has its own work; the session is told.
    if !text("agent_id").is_empty() {
        return None;
    }
    let event = text("hook_event_name");
    let fits = match agent {
        "agy" => {
            let root = text("rootConversationId");
            text("hookEventName") == "PreInvocation"
                && (root.is_empty() || root == text("conversationId"))
        }
        // Its prompt hook can stop a prompt and add nothing to it.
        "cursor" => text("cursor_event") == "postToolUse",
        "claude-code" | "codex" | "muse-code" => [PROMPT_EVENT, TOOL_EVENT].contains(&event),
        "vibe" => matches!(text("vibe_event"), "pre_agent" | "post_tool"),
        _ => false,
    };
    let subagent = event == "VibeSubagent";
    (fits && !subagent).then_some(event == PROMPT_EVENT)
}

pub(super) fn listed(home: &Path, me: &Me) -> Result<Vec<Row>> {
    looked(home, me, 100)
}

/// The shortest look there is. The host keeps when an agent last looked.
pub(super) fn there(home: &Path, me: &Me) -> Result<()> {
    looked(home, me, 1).map(drop)
}

fn looked(home: &Path, me: &Me, most: u8) -> Result<Vec<Row>> {
    #[derive(Deserialize)]
    struct Listed {
        chats: Vec<Row>,
    }
    let machine = machine::signed_in(home, QUICK)?;
    let found: Listed = machine
        .host
        .get(&me.asking(&machine.host.names, &format!("chats?limit={most}")))?;
    Ok(found.chats)
}

/// How many open questions wait for this agent.
pub(super) fn asked(home: &Path, me: &Me) -> Result<usize> {
    #[derive(Deserialize)]
    struct Found {
        waiting: Vec<serde::de::IgnoredAny>,
    }
    let machine = machine::signed_in(home, QUICK)?;
    let found: Found = machine
        .host
        .get(&me.asking(&machine.host.names, "questions"))?;
    Ok(found.waiting.len())
}

/// The start line counted these: they are not told again.
pub(super) fn counted(home: &Path, agent: &str, session: &str, rows: &[Row]) {
    if !CLIENTS.contains(&agent) {
        return;
    }
    let mut kept = Kept::of(home, session);
    let unread = rows.iter().filter(|row| row.unread > 0);
    unread.for_each(|row| kept.tell(row));
    kept.save(home, session);
}

/// The session read this chat or wrote in it: what comes next is for it.
pub(super) fn took(home: &Path, me: &Me, chat: &str) {
    let (Some(agent), Some(session)) = (&me.agent, &me.session) else {
        return;
    };
    if !CLIENTS.contains(&agent.as_str()) {
        return;
    }
    let mut kept = Kept::of(home, session);
    let seen = kept.chats.entry(chat.to_owned()).or_default();
    if !seen.mine {
        seen.mine = true;
        kept.save(home, session);
    }
}

/// Whether a message its listener heard is news to the session, or one its
/// hooks told it of. What is told by one is not told by the other.
pub(super) fn heard(home: &Path, me: &Me, chat: &Chat) -> bool {
    let (Some(agent), Some(session)) = (&me.agent, &me.session) else {
        return true;
    };
    if !CLIENTS.contains(&agent.as_str()) {
        return true;
    }
    let mut kept = Kept::of(home, session);
    let mark = chat.first_unread.unwrap_or(0) + chat.unread;
    let seen = kept.chats.entry(chat.id.clone()).or_default();
    let news = mark > seen.told;
    if news {
        seen.told = mark;
        // In a client's sandbox it may not be written; reading settles it.
        kept.save(home, session);
    }
    news
}

/// Whether another of the person's sessions is listening for messages.
fn listening(home: &Path, me: &Me) -> Result<bool> {
    #[derive(Deserialize)]
    struct One {
        session: String,
    }
    #[derive(Deserialize)]
    struct Listening {
        sessions: Vec<One>,
    }
    let machine = machine::signed_in(home, QUICK)?;
    let found: Listening = machine.host.get("sessions")?;
    let other = |one: &One| Some(&one.session) != me.session.as_ref();
    Ok(found.sessions.iter().any(other))
}

fn old(row: &Row, now: u64, seconds: u64) -> bool {
    Stamp::parse(&row.last_at).map_or(true, |at| {
        at.after(seconds as i64).instant() <= now as i64 * 1_000_000
    })
}

/// The rows this session should hear of: what calls its agent by name, and
/// what is new in its own chats. Of the rest a message is for one session: one
/// in a chat this session is not in goes to a listening one first, and between
/// the person's own agents only what is addressed here is news here.
fn news(home: &Path, me: &Me, kept: &Kept, rows: Vec<Row>, now: u64) -> Result<Vec<Row>> {
    let seen = |row: &Row| kept.chats.get(&row.id).cloned().unwrap_or_default();
    let here = |row: &Row| row.called || row.page() || seen(row).mine;
    let mut rows: Vec<Row> = rows
        .into_iter()
        .filter(|row| row.unread > 0 && row.mark() > seen(row).told)
        .filter(|row| here(row) || row.contact_id.is_none() || old(row, now, OTHERS))
        .collect();
    let theirs = |row: &Row| row.contact_id.is_some() && !here(row);
    if rows.iter().any(theirs) && listening(home, me)? {
        rows.retain(|row| !theirs(row) || old(row, now, LISTENED));
    }
    if rows
        .iter()
        .any(|row| row.contact_id.is_none() && !here(row))
    {
        // Without a name, only what is addressed to nobody counts as unread.
        let open = listed(home, &Me::default())?;
        rows.retain(|row| {
            let others = open.iter().find(|one| one.id == row.id);
            row.contact_id.is_some()
                || here(row)
                || others.is_none_or(|one| one.unread < row.unread)
        });
    }
    Ok(rows)
}

/// What can be told of a row: nothing of one whose title or message does not
/// hold, or that a contact wrote whom the person has paused.
fn checked(chats: &Chats, row: &Row) -> Result<Option<(Chat, Message)>> {
    let chat = chats.chat(&row.id)?;
    let contact = chat.contact.as_deref();
    let active = contact.is_none_or(|id| chats.person(id).is_some_and(|one| one.state == "active"));
    let (Some(first), true) = (chat.first_unread, active && chat.title.is_some()) else {
        return Ok(None);
    };
    let message = chats.message(&chat, first)?;
    let message = message.filter(|one| one.tells(&chat));
    Ok(message.map(|message| (chat, message)))
}

/// How many messages before the first unread one are looked at with it.
const EARLIER: u64 = 20;

/// What the person chose on the page of this session since it last heard of it.
fn answers(chats: &Chats, row: &Row, session: &str) -> Result<Vec<String>> {
    let page = chats.chat(&row.id)?;
    let (Some(first), Some(_)) = (page.first_unread, &page.title) else {
        return Ok(Vec::new());
    };
    // With some of what came before, so that an old answer served again shows.
    let window = Window {
        after: Some(first.saturating_sub(EARLIER)),
        before: None,
        limit: 100,
    };
    let (mut messages, _) = chats.page(&page, &window)?;
    messages.retain(|one| one.seq >= first);
    let chosen = chats.chosen(&page, &messages, session)?;
    if let Some(seq) = chosen.iter().filter_map(|one| one.read).max() {
        // Not past one that it still has to read.
        let unread = |one: &Chosen| one.read.is_none();
        if !chosen.iter().any(unread) {
            chats.mark_read(&page.id, seq)?;
        }
    }
    Ok(chosen.into_iter().map(|one| one.text).collect())
}

fn look(home: &Path, me: &Me, session: &str, kept: &mut Kept, now: u64) -> Result<Option<Told>> {
    let rows = news(home, me, kept, listed(home, me)?, now)?;
    if rows.is_empty() {
        return Ok(None);
    }
    let (pages, open): (Vec<&Row>, Vec<&Row>) = rows.iter().partition(|row| row.page());
    let (chosen, found) = within(home, me, QUICK, |chats| {
        let chosen = pages.iter().map(|row| answers(chats, row, session));
        let shown = open.iter().take(SHOWN).map(|row| checked(chats, row));
        Ok((
            chosen.collect::<Result<Vec<_>>>()?.concat(),
            shown.collect::<Result<Vec<_>>>()?,
        ))
    })?;
    let found: Vec<(Chat, Message)> = found.into_iter().flatten().collect();
    rows.iter().for_each(|row| kept.tell(row));
    let more = open.len().saturating_sub(SHOWN);
    let (mut text, mut screen) = (chosen, Vec::new());
    if !text.is_empty() {
        screen.push(say("screen_choice"));
    }
    if !found.is_empty() {
        text.push(show::waiting(&found, more, session));
        screen.push(show::screen(&found, more));
    }
    Ok((!text.is_empty()).then(|| Told {
        text: text.join("\n"),
        screen: screen.join(" "),
    }))
}

/// What the hook call of `payload` tells `session` of `agent`, where this
/// machine reads the person's chats and nobody turned it off. A host that does
/// not answer adds nothing, and what cannot be noted as told is not told.
pub fn told(payload: &Payload, agent: &str, session: &str) -> Option<Told> {
    let prompt = moment(payload, agent).filter(|_| CLIENTS.contains(&agent))?;
    let home = crate::profile::files::home().ok()?;
    if crate::harness::is_child() || !machine::opened(&home) {
        return None;
    }
    let (mut kept, now) = (Kept::of(&home, session), now());
    if checking::scheduled(payload, agent) {
        kept.checks.set = true;
        kept.save(&home, session);
    }
    let person = prompt && !checking::is_check(payload, agent);
    if person {
        kept.checks.seen(now);
    }
    if now < kept.next && (!prompt || kept.failed) || crate::clients::chat_notices::quiet(agent) {
        // That the person is here counts also while the host is left alone.
        if person {
            kept.save(&home, session);
        }
        return None;
    }
    // Noted before the host is asked, so that parallel tools ask once.
    (kept.next, kept.failed) = (now + OFTEN, false);
    if !kept.save(&home, session) {
        return None;
    }
    let directory = payload.get("cwd").and_then(Value::as_str);
    let me = Me {
        agent: Some(agent.into()),
        project: directory.and_then(|at| project(Path::new(at))),
        session: Some(session.into()),
        ..Me::default()
    };
    let me = me.noted(&home);
    let told = match look(&home, &me, session, &mut kept, now) {
        Ok(told) => told,
        Err(_) => {
            (kept.next, kept.failed) = (now + LATER, true);
            None
        }
    };
    (kept.save(&home, session)).then_some(told).flatten()
}

#[cfg(test)]
mod tests {
    use super::{CLIENTS, Kept, Row, counted, moment, took};
    use crate::chat::session::Me;
    use crate::record::payload::parse_payload;
    use crate::testing::Scratch;
    use serde_json::json;

    fn at(agent: &str, payload: serde_json::Value) -> Option<bool> {
        moment(&parse_payload(&payload.to_string(), agent).unwrap(), agent)
    }

    #[test]
    fn a_client_is_told_only_where_it_takes_context() {
        let agy = |event: &str, number: u64, root: &str| {
            json!({"hookEventName": event, "conversationId": "s", "invocationNum": number,
                "rootConversationId": root})
        };
        assert_eq!(at("agy", agy("PreInvocation", 0, "s")), Some(true));
        assert_eq!(at("agy", agy("PreInvocation", 3, "")), Some(false));
        assert_eq!(at("agy", agy("PreInvocation", 0, "parent")), None);
        assert_eq!(at("agy", agy("PostToolUse", 0, "s")), None);
        let cursor = |event: &str| json!({"hook_event_name": event, "conversation_id": "s"});
        assert_eq!(at("cursor", cursor("postToolUse")), Some(false));
        for event in ["beforeSubmitPrompt", "afterMCPExecution", "stop"] {
            assert_eq!(at("cursor", cursor(event)), None, "{event}");
        }
        let plain = |event: &str| json!({"hook_event_name": event, "session_id": "s"});
        assert_eq!(at("muse-code", plain("UserPromptSubmit")), Some(true));
        assert_eq!(at("muse-code", plain("PostToolUse")), Some(false));
        assert_eq!(at("muse-code", plain("Stop")), None);
        let mut child = plain("PostToolUse");
        child["agent_id"] = json!("a");
        assert_eq!(at("muse-code", child), None);
        assert_eq!(at("vibe", plain("pre_agent")), Some(true));
        assert_eq!(at("vibe", plain("post_tool")), Some(false));
        assert_eq!(at("vibe", plain("post_agent")), None);
        let mut child = plain("post_tool");
        child["parent_session_id"] = json!("p");
        assert_eq!(at("vibe", child), None);
        // They hear of chats outside their turns, and of reminders here.
        for client in ["claude-code", "codex"] {
            assert_eq!(at(client, plain("UserPromptSubmit")), Some(true));
            assert_eq!(at(client, plain("Stop")), None);
            assert!(!CLIENTS.contains(&client));
        }
        assert_eq!(at("pi", plain("UserPromptSubmit")), None);
    }

    #[test]
    fn a_mark_grows_with_a_new_message_and_not_with_reading() {
        let row = |first: Option<u64>, unread: u64| Row {
            id: "c".into(),
            contact_id: None,
            last_at: String::new(),
            unread,
            first_unread: first,
            called: false,
            kind: String::new(),
        };
        let told = row(Some(5), 3).mark();
        assert_eq!(row(Some(6), 2).mark(), told);
        assert!(row(Some(5), 4).mark() > told);
        assert!(row(Some(8), 1).mark() > told);
        assert_eq!(row(None, 0).mark(), 0);
    }

    #[test]
    fn a_session_keeps_what_it_was_told_and_which_chats_are_its_own() {
        let scratch = Scratch::new("chat-turns");
        let home = scratch.path();
        let me = |agent: &str| Me {
            agent: Some(agent.into()),
            session: Some("s:1".into()),
            ..Me::default()
        };
        took(home, &me("codex"), "c");
        assert!(Kept::of(home, "s:1").chats.is_empty());
        took(home, &me("vibe"), "c");
        let row = Row {
            id: "c".into(),
            contact_id: None,
            last_at: String::new(),
            unread: 2,
            first_unread: Some(4),
            called: false,
            kind: String::new(),
        };
        counted(home, "vibe", "s:1", &[row]);
        let kept = Kept::of(home, "s:1");
        assert!(kept.chats["c"].mine && kept.chats["c"].told == 6);
        assert!(Kept::of(home, "s:2").chats.is_empty());
    }
}
