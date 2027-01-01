//! How an agent hears of an answer, by what its client can do, and the lines
//! `neosian chat wait --notices` prints for a client whose background command
//! starts a turn: only what a contact may start one with, one line each.

use std::path::Path;

use serde_json::Value;

use super::words::{fill, passage, say};
use super::{checking, turn};
use crate::clients::chat_notices;

/// What an agent in `client` should know about hearing of messages, for the
/// tool's description: whether a notice starts a turn in this client.
pub fn habit(client: Option<&str>) -> String {
    habits(client.is_some_and(chat_notices::on))
}

fn habits(told: bool) -> String {
    super::words::passage(if told { "tool_told" } else { "tool_looks" }, &[])
}

/// The same in the server's instructions, where no hook reminds it at a
/// prompt.
pub fn instruction(client: Option<&str>) -> Option<String> {
    let looks = client.is_some_and(|name| turn::CLIENTS.contains(&name));
    looks.then(|| super::words::passage("instructions_look", &[]))
}

/// After an agent wrote to someone: how it can wait for the answer without
/// looking again and again. None where neosian tells the session by itself,
/// or for a client it knows nothing about.
pub fn next(home: &Path, client: Option<&str>, session: Option<&str>) -> Option<String> {
    let client = client.filter(|name| turn::CLIENTS.contains(name))?;
    let key = match client {
        "muse-code" => "wait_monitor",
        "vibe" => "wait_here",
        _ => "wait_background",
    };
    let executable = crate::program::path().ok()?.display().to_string();
    let session = session.filter(|name| super::session::is_name(name));
    let mut argv = vec![executable, "chat".into(), "wait".into(), "--notices".into()];
    argv.extend(["--agent".into(), client.into()]);
    if let Some(session) = session {
        argv.extend(["--session".into(), session.into()]);
    }
    match client {
        "muse-code" => {}
        "vibe" => argv.extend(["--once".into(), "--timeout".into(), "240".into()]),
        _ => argv.push("--once".into()),
    }
    let command = crate::clients::context::shell_join(&argv);
    let now = fill("wait_now", &[("command", &command)]);
    let checks = client == checking::CLIENT && !chat_notices::quiet(client);
    if let Some(session) = session.filter(|_| checks) {
        let prompt = checking::prompt();
        let words = [
            ("now", &*now),
            ("prompt", &prompt),
            ("every", checking::EVERY),
        ];
        let set = checking::has(home, session);
        return Some(passage(
            if set { "check_set" } else { "check_offer" },
            &words,
        ));
    }
    Some(fill(key, &[("command", &*command), ("now", &*now)]))
}

/// One event of a wait as the line an agent reads, if it should read it. A
/// message whose contact may not start a turn stays unread without a word.
pub fn line(event: &Value, session: &str, once: bool) -> Option<String> {
    let text = |key: &str| event[key].as_str().unwrap_or_default();
    match text("event") {
        "message" if event["wake"] == true => {
            if let Some(choice) = event["choice"].as_str() {
                let again = once.then(|| say("notice_again"));
                let words = choice.split_whitespace().map(str::to_owned);
                return Some(words.chain(again).collect::<Vec<_>>().join(" "));
            }
            // Absent means that it is for this session.
            let open = event["named"] == false;
            let did = say(match (event["asks"] == true, open) {
                (true, _) => "did_ask",
                (false, true) => "did_write_open",
                (false, false) => "did_write",
            });
            let words = [
                ("who", text("who")),
                ("did", &did),
                ("chat", text("chat")),
                ("session", session),
            ];
            let mut line = fill("notice_line", &words);
            if open {
                let more = passage("notice_open", &[]);
                line = format!(
                    "{line} {}",
                    more.split_whitespace().collect::<Vec<_>>().join(" ")
                );
            }
            if once {
                line = format!("{line} {}", say("notice_again"));
            }
            Some(line)
        }
        "timeout" => Some(say("notice_timeout")),
        // Another listener has the session, and says what comes.
        "stopped" if text("reason") == say("wait_elsewhere") => None,
        "stopped" => Some(fill("notice_stopped", &[("reason", text("reason"))])),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{habits, line};
    use serde_json::json;

    #[test]
    fn a_client_is_told_to_wait_as_it_can() {
        let scratch = crate::testing::Scratch::new("chat-hearing");
        let next = |client, session| super::next(scratch.path(), client, Some(session));
        assert!(habits(true).contains("end your turn") && habits(false).contains("use list"));
        for client in [None, Some("claude-code"), Some("stdio")] {
            assert!(next(client, "s").is_none());
        }
        let said = |client| next(Some(client), "w-1").unwrap();
        let command = "chat wait --notices --agent";
        assert!(said("muse-code").contains(&format!("{command} muse-code --session w-1")));
        assert!(!said("muse-code").contains("--once"));
        assert!(said("agy").contains(&format!("{command} agy --session w-1 --once")));
        assert!(said("vibe").contains("--session w-1 --once --timeout 240"));
        assert!(said("vibe").contains(&super::checking::prompt()));
        // It reads the answer when it comes, and does not sit out the time.
        assert!(said("vibe").contains("as soon as the answer is there; read it"));
        assert!(said("vibe").contains("go on with it") && !said("vibe").contains("{{"));
        let nameless = next(Some("cursor"), "a b; rm").unwrap();
        assert!(!nameless.contains("--session") && !nameless.contains("rm"));
        // Without its session nobody could say whether it was scheduled.
        let nameless = next(Some("vibe"), "a b; rm").unwrap();
        assert!(!nameless.contains("cron") && nameless.contains("--timeout 240"));
    }

    #[test]
    fn only_a_message_that_may_start_a_turn_is_a_line() {
        let mut message = json!({"event": "message", "chat": "c-1", "wake": true,
            "who": "An agent of \"Bo\"", "title": "Do this", "notice": "n"});
        let told = line(&message, "s-1", false).unwrap();
        for word in ["\"Bo\"", "c-1", "s-1"] {
            assert!(told.contains(word), "{told}");
        }
        assert!(!told.contains('\n') && !told.contains("Do this"));
        assert!(line(&message, "s-1", true).unwrap().len() > told.len());
        assert!(told.contains("wrote to you"));
        message["named"] = json!(false);
        let open = line(&message, "s-1", false).unwrap();
        assert!(!open.contains("wrote to you") && open.contains("names nobody"));
        assert!(!open.contains('\n'));
        message["wake"] = json!(false);
        assert!(line(&message, "s-1", false).is_none());
        assert!(line(&json!({"event": "ready"}), "s", true).is_none());
        let stopped = |reason: &str| json!({"event": "stopped", "reason": reason});
        assert!(
            line(&stopped("signed out"), "s", true)
                .unwrap()
                .contains("signed out")
        );
        let elsewhere = super::say("wait_elsewhere");
        assert!(line(&stopped(&elsewhere), "s", true).is_none());
    }
}
