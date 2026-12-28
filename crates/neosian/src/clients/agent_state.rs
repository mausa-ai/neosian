//! What a person sees of one agent in `status`, `doctor` and `setup`: what is
//! connected, what is wrong with it, and the command that repairs it.

use serde_json::Value;

/// Something that does not work: a short sentence without the agent's name, and the
/// command that repairs it or says more.
pub struct Problem {
    pub text: String,
    pub fix: String,
    /// What to do in full, where one command does not repair it.
    pub advice: Vec<String>,
}

pub struct State<'a> {
    pub label: &'a str,
    /// `memory`, `recording` and `message notices`, as far as they are connected.
    pub connected: Vec<&'static str>,
    pub problems: Vec<Problem>,
}

const DETAILS: &str = "neosian status --verbose";

impl<'a> State<'a> {
    /// Read from `status`'s row of the agent.
    pub fn of(row: &'a Value) -> Self {
        let client = row["client"].as_str().unwrap_or("-");
        let storage = &row["registrations"]["mcp"]["storage"];
        // An account with messages only records nothing, so it has no hooks.
        let chats_only = storage["kind"] == "chats";
        let (server, hooks) = (row["mcp_registered"] == true, row["hooks_present"] == true);
        let recorded = &row["registrations"]["hooks"]["storage"];
        let many = |key: &str, most: usize| row[key].as_array().is_some_and(|a| a.len() > most);

        let mut connected = Vec::new();
        if server {
            connected.push(if chats_only { "messages" } else { "memory" });
        }
        if hooks && recorded["capture"] != "off" {
            connected.push("recording");
        }
        if server && row["chat"]["enabled"] == true {
            connected.push("message notices");
        }

        let mut problems = Vec::new();
        let mut found = |text: String, fix: String| {
            problems.push(Problem {
                text,
                fix,
                advice: vec![],
            });
        };
        let connect = || format!("neosian setup --client {client} --write");
        match (server, hooks) {
            (false, false) => found("not connected".into(), connect()),
            (false, true) => found("memory is not connected".into(), connect()),
            (true, false) if !chats_only => found("recording is not connected".into(), connect()),
            _ => {}
        }
        if row["interpreter_resolves"] == false {
            let program = row["interpreter"].as_str().unwrap_or("-");
            found(
                format!("it starts {program}, which is not there"),
                connect(),
            );
        }
        if many("two_servers", 0) {
            found(
                "neosian is connected twice, under two names".into(),
                DETAILS.into(),
            );
        }
        if many("hook_files", 1) {
            found(
                "its hooks are installed twice".into(),
                "neosian setup --write".into(),
            );
        }
        if let Some(file) = row["mcp_shadowed_by"].as_str() {
            found(
                format!("{file} replaces your own connection here"),
                DETAILS.into(),
            );
        }
        if server && storage["ready"] == false || hooks && recorded["ready"] == false {
            found("its workspace is not ready".into(), DETAILS.into());
        }
        for problem in &mut problems {
            if problem.text.starts_with("neosian is connected twice") {
                let lines = row["two_servers_text"].as_array().into_iter().flatten();
                problem.advice = lines.filter_map(Value::as_str).map(str::to_owned).collect();
            }
        }
        Self {
            label: row["label"].as_str().unwrap_or("-"),
            connected,
            problems,
        }
    }

    /// `memory; recording is not connected`.
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if !self.connected.is_empty() {
            parts.push(self.connected.join(", "));
        }
        parts.extend(self.problems.iter().map(|problem| problem.text.clone()));
        parts.join("; ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn row(server: bool, hooks: bool) -> Value {
        let on = json!({"capture": "shared", "ready": true, "kind": "http"});
        json!({"client": "vibe", "label": "Mistral Vibe", "mcp_registered": server,
            "hooks_present": hooks, "interpreter_resolves": true, "two_servers": [],
            "hook_files": [], "mcp_shadowed_by": null,
            "registrations": {"mcp": {"storage": on}, "hooks": {"storage": on}}})
    }

    #[test]
    fn a_connected_agent_names_its_parts() {
        let mut both = row(true, true);
        assert_eq!(State::of(&both).summary(), "memory, recording");
        both["chat"] = json!({"enabled": true});
        assert_eq!(
            State::of(&both).summary(),
            "memory, recording, message notices"
        );
        both["registrations"]["hooks"]["storage"]["capture"] = json!("off");
        let state = State::of(&both);
        assert_eq!(state.summary(), "memory, message notices");
        assert!(
            state.problems.is_empty(),
            "a switch that is off is no fault"
        );
    }

    #[test]
    fn an_account_with_messages_only_needs_no_hooks() {
        let mut chats = row(true, false);
        chats["registrations"]["mcp"]["storage"] = json!({"kind": "chats", "ready": true});
        let state = State::of(&chats);
        assert!(state.problems.is_empty());
        assert_eq!(state.summary(), "messages");
    }

    #[test]
    fn each_problem_is_said_with_what_still_works() {
        let half = row(true, false);
        let state = State::of(&half);
        assert_eq!(state.summary(), "memory; recording is not connected");
        assert_eq!(state.problems[0].fix, "neosian setup --client vibe --write");
        assert_eq!(State::of(&row(false, false)).summary(), "not connected");

        let mut twice = row(true, true);
        twice["two_servers"] = json!([["neosian", "neosian-memory"]]);
        twice["hook_files"] = json!(["a", "b"]);
        twice["interpreter_resolves"] = json!(false);
        twice["interpreter"] = json!("/gone/neosian");
        twice["registrations"]["mcp"]["storage"]["ready"] = json!(false);
        let texts: Vec<_> = State::of(&twice)
            .problems
            .into_iter()
            .map(|problem| problem.text)
            .collect();
        assert_eq!(
            texts,
            [
                "it starts /gone/neosian, which is not there",
                "neosian is connected twice, under two names",
                "its hooks are installed twice",
                "its workspace is not ready"
            ]
        );
    }
}
