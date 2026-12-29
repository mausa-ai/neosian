//! What Codex asks its person, as the page shows it, and the answer it takes.
//! A yes is always for this once: nothing here changes what Codex may do later.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{Value, json};

use crate::control::session::Ask;

pub const COMMAND: &str = "item/commandExecution/requestApproval";
pub const CHANGE: &str = "item/fileChange/requestApproval";
pub const PERMISSIONS: &str = "item/permissions/requestApproval";
pub const QUESTION: &str = "item/tool/requestUserInput";
pub const SERVER: &str = "mcpServer/elicitation/request";

/// A file of the project by its name there; any other by its whole path.
pub fn named(path: &str, folder: &Path) -> String {
    let inside = Path::new(path).strip_prefix(folder).ok();
    let inside = inside.filter(|one| !one.as_os_str().is_empty() && !path.contains("/../"));
    inside.map_or_else(|| path.to_owned(), |one| one.to_string_lossy().into_owned())
}

/// The command itself: Codex reports it as one quoted word behind `/bin/zsh -lc`.
/// What is written in another way is shown as it is.
pub fn bare(command: &str) -> String {
    let words = shlex::split(command).unwrap_or_default();
    match words.as_slice() {
        [shell, flag, inner] if shell.ends_with("sh") && flag == "-lc" => inner.clone(),
        _ => command.to_owned(),
    }
}

/// Both sides of a unified diff, as the page compares them.
fn sides(diff: &str) -> (String, String) {
    let (mut before, mut after) = (vec![], vec![]);
    let mut inside = false; // Before the first `@@` stand only the names of the files.
    for line in diff.lines() {
        if line.starts_with("@@") {
            inside = true;
        } else if inside && !line.starts_with('\\') {
            let (mark, text) = line.split_at_checked(1).unwrap_or((" ", ""));
            if mark != "+" {
                before.push(text);
            }
            if mark != "-" {
                after.push(text);
            }
        }
    }
    (before.join("\n"), after.join("\n"))
}

/// The paths of a change, one on each line.
pub fn paths(changes: &Value, folder: &Path) -> String {
    let all = changes.as_array().into_iter().flatten();
    let all = all.map(|one| named(one["path"].as_str().unwrap_or(""), folder));
    all.collect::<Vec<_>>().join("\n")
}

/// What becomes of one file besides its text.
fn fate(change: &Value, folder: &Path) -> Option<String> {
    let kind = &change["kind"];
    match (kind["type"].as_str(), kind["move_path"].as_str()) {
        (Some("delete"), _) => Some("the file is deleted".into()),
        (_, Some(to)) => Some(format!("moves to {}", named(to, folder))),
        _ => None,
    }
}

fn changed(changes: &Value, folder: &Path) -> Ask {
    let detail = paths(changes, folder);
    let tool = "Edit".to_owned();
    let all = changes.as_array().map_or(&[][..], Vec::as_slice);
    let diff = |one: &Value| one["diff"].as_str().unwrap_or("").to_owned();
    let mut ask = Ask {
        tool,
        detail,
        ..Ask::default()
    };
    match all {
        [] => {}
        [one] => {
            let text = diff(one);
            ask.more = fate(one, folder).unwrap_or_default();
            if text.lines().any(|line| line.starts_with("@@")) {
                let (before, after) = sides(&text);
                (ask.before, ask.change) = (Some(before), Some(after));
            } else if one["kind"]["type"] == "delete" {
                (ask.before, ask.change) = (Some(text), Some(String::new()));
            } else {
                ask.change = Some(text);
            }
        }
        many => {
            let each = many.iter().map(|one| {
                let name = named(one["path"].as_str().unwrap_or(""), folder);
                let fate = fate(one, folder).map_or_else(String::new, |fate| format!(" ({fate})"));
                format!("{name}{fate}\n{}", diff(one))
            });
            ask.change = Some(each.collect::<Vec<_>>().join("\n\n"));
        }
    }
    ask
}

fn joined(parts: impl IntoIterator<Item = Option<String>>) -> String {
    let parts = parts.into_iter().flatten().filter(|part| !part.is_empty());
    parts.collect::<Vec<_>>().join(", ")
}

fn given(value: &Value) -> Option<&Value> {
    (!value.is_null()).then_some(value)
}

/// What Codex wants an answer to. Nothing for what only its terminal can answer.
pub fn asked(method: &str, params: &Value, changes: &Value, folder: &Path) -> Option<Ask> {
    let text = |key: &str| params[key].as_str().unwrap_or("").to_owned();
    let elsewhere = || {
        let cwd = params["cwd"].as_str()?;
        (Path::new(cwd) != folder).then(|| format!("cwd: {cwd}"))
    };
    match method {
        COMMAND => {
            let net = given(&params["networkApprovalContext"]).map(|net| {
                let part = |key: &str| net[key].as_str().unwrap_or("");
                format!("{}://{}", part("protocol"), part("host"))
            });
            let command = params["command"].as_str().map(bare);
            let also = net.as_ref().filter(|_| command.is_some());
            let kind = params["kind"].as_str().filter(|kind| *kind != "command");
            let wide = given(&params["additionalPermissions"]);
            let more = joined([
                elsewhere(),
                also.map(|net| format!("network: {net}")),
                kind.map(|kind| format!("kind: {kind}")),
                wide.map(|wide| format!("permissions: {wide}")),
            ]);
            Some(Ask {
                tool: "Shell".into(),
                detail: command.or(net)?,
                more,
                why: text("reason"),
                ..Ask::default()
            })
        }
        CHANGE => {
            let mut ask = changed(changes, folder);
            let root = params["grantRoot"].as_str();
            let root = root.map(|root| format!("may write in {root} from now on"));
            ask.more = joined([Some(std::mem::take(&mut ask.more)), root]);
            ask.why = text("reason");
            Some(ask)
        }
        PERMISSIONS => Some(Ask {
            tool: "Permissions".into(),
            detail: format!("{:#}", params["permissions"]),
            more: joined([elsewhere()]),
            why: text("reason"),
            ..Ask::default()
        }),
        QUESTION => {
            let questions = params["questions"].as_array()?;
            // A secret is typed at the terminal and nowhere else.
            if questions.iter().any(|one| one["isSecret"] == true) {
                return None;
            }
            let each = questions.iter().map(|one| {
                json!({"question": one["question"], "multiSelect": false,
                    "options": given(&one["options"]).cloned().unwrap_or_else(|| json!([]))})
            });
            Some(Ask {
                tool: "Question".into(),
                questions: Some(each.collect()),
                ..Ask::default()
            })
        }
        SERVER => {
            // One with fields is a form of the server's, which the terminal shows.
            let schema = given(&params["requestedSchema"])?;
            let fields = schema["properties"].as_object();
            if fields.is_some_and(|fields| !fields.is_empty()) {
                return None;
            }
            let with = given(&params["_meta"]["tool_params"]);
            Some(Ask {
                tool: text("serverName"),
                detail: text("message"),
                more: with.map(Value::to_string).unwrap_or_default(),
                ..Ask::default()
            })
        }
        _ => None,
    }
}

/// The person's answer as Codex takes it.
pub fn answer(
    method: &str,
    params: &Value,
    allow: bool,
    said: Option<&BTreeMap<String, String>>,
) -> Value {
    match method {
        QUESTION => {
            let questions = params["questions"].as_array().into_iter().flatten();
            let each = questions.map(|one| {
                let text = one["question"].as_str().unwrap_or("");
                let given = said.and_then(|said| said.get(text)).filter(|_| allow);
                let id = one["id"].as_str().unwrap_or("").to_owned();
                (id, json!({"answers": Vec::from_iter(given)}))
            });
            json!({"answers": serde_json::Map::from_iter(each)})
        }
        SERVER if allow => json!({"action": "accept", "content": {}}),
        SERVER => json!({"action": "decline", "content": null}),
        PERMISSIONS => {
            let none = json!({});
            let granted = if allow { &params["permissions"] } else { &none };
            json!({"permissions": granted, "scope": "turn"})
        }
        _ => {
            let offered = params["availableDecisions"].as_array();
            let has = |word: &str| offered.is_none_or(|all| all.iter().any(|one| one == word));
            let no = if has("decline") { "decline" } else { "cancel" };
            json!({"decision": if allow { "accept" } else { no }})
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder() -> &'static Path {
        Path::new("/work/shop")
    }

    #[test]
    fn a_command_is_shown_with_all_that_decides() {
        assert_eq!(bare(r#"/bin/zsh -lc "echo \"a\" 'b'""#), r#"echo "a" 'b'"#);
        assert_eq!(bare("/bin/bash -lc 'rm x'"), "rm x");
        assert_eq!(bare("rm -rf 'x y'"), "rm -rf 'x y'");
        assert_eq!(bare("sh -lc 'open"), "sh -lc 'open");
        let params = json!({"command": "/bin/zsh -lc 'curl a.example'", "cwd": "/etc",
            "reason": "To look", "networkApprovalContext": {"host": "a.example", "protocol": "https"},
            "additionalPermissions": {"network": {"enabled": true}}});
        let ask = asked(COMMAND, &params, &Value::Null, folder()).unwrap();
        assert_eq!((&*ask.detail, &*ask.why), ("curl a.example", "To look"));
        assert_eq!(
            ask.more,
            r#"cwd: /etc, network: https://a.example, permissions: {"network":{"enabled":true}}"#
        );
        let only = json!({"cwd": "/work/shop",
            "networkApprovalContext": {"host": "a.example", "protocol": "https"}});
        let ask = asked(COMMAND, &only, &Value::Null, folder()).unwrap();
        assert_eq!((&*ask.detail, &*ask.more), ("https://a.example", ""));
        assert!(asked(COMMAND, &json!({}), &Value::Null, folder()).is_none());
    }

    #[test]
    fn a_change_is_shown_whole() {
        let one = |kind: Value, diff: &str| json!([{"path": "/work/shop/a.js", "kind": kind, "diff": diff}]);
        let show = |changes: &Value| {
            let ask = asked(CHANGE, &json!({"reason": null}), changes, folder()).unwrap();
            (ask.detail, ask.before, ask.change, ask.more)
        };
        let update = one(
            json!({"type": "update", "move_path": "/work/shop/b.js"}),
            "--- a.js\n+++ b.js\n@@ -1,3 +1,3 @@\n same\n-old\n+new\n+--- x\n\\ No newline",
        );
        let words = |text: &str| Some(text.to_owned());
        assert_eq!(
            show(&update),
            (
                "a.js".into(),
                words("same\nold"),
                words("same\nnew\n--- x"),
                "moves to b.js".into()
            )
        );
        let gone = one(json!({"type": "delete"}), "old");
        assert_eq!(
            show(&gone),
            (
                "a.js".into(),
                words("old"),
                words(""),
                "the file is deleted".into()
            )
        );
        let new = one(json!({"type": "add"}), "new");
        assert_eq!(
            show(&new),
            ("a.js".into(), None, words("new"), String::new())
        );
        let many = json!([{"path": "/work/shop/a.js", "kind": {"type": "delete"}, "diff": "x"},
            {"path": "/etc/b", "kind": {"type": "add"}, "diff": "y"}]);
        let (detail, before, change, _) = show(&many);
        assert_eq!((&*detail, before), ("a.js\n/etc/b", None));
        assert_eq!(change, words("a.js (the file is deleted)\nx\n\n/etc/b\ny"));
        let wide = json!({"grantRoot": "/etc"});
        let ask = asked(CHANGE, &wide, &new, folder()).unwrap();
        assert_eq!(ask.more, "may write in /etc from now on");
    }

    #[test]
    fn what_only_the_terminal_can_answer_is_left_to_it() {
        let secret = json!({"questions": [{"id": "k", "question": "Key?", "isSecret": true}]});
        assert!(asked(QUESTION, &secret, &Value::Null, folder()).is_none());
        let form = json!({"serverName": "s", "message": "Who?",
            "requestedSchema": {"type": "object", "properties": {"name": {"type": "string"}}}});
        assert!(asked(SERVER, &form, &Value::Null, folder()).is_none());
        let link = json!({"serverName": "s", "message": "Go", "mode": "url", "url": "https://x"});
        assert!(asked(SERVER, &link, &Value::Null, folder()).is_none());
        assert!(asked("item/tool/call", &json!({}), &Value::Null, folder()).is_none());
        let plain = json!({"serverName": "s", "message": "May it?",
            "requestedSchema": {"type": "object", "properties": {}},
            "_meta": {"tool_params": {"id": 7}}});
        let ask = asked(SERVER, &plain, &Value::Null, folder()).unwrap();
        assert_eq!((&*ask.detail, &*ask.more), ("May it?", r#"{"id":7}"#));
    }

    #[test]
    fn a_yes_is_for_this_once() {
        let none = json!({});
        assert_eq!(
            answer(COMMAND, &none, true, None),
            json!({"decision": "accept"})
        );
        assert_eq!(
            answer(CHANGE, &none, false, None),
            json!({"decision": "decline"})
        );
        let few = json!({"availableDecisions": ["accept", "cancel"]});
        assert_eq!(
            answer(COMMAND, &few, false, None),
            json!({"decision": "cancel"})
        );
        let wide = json!({"permissions": {"network": {"enabled": true}}});
        assert_eq!(
            answer(PERMISSIONS, &wide, true, None),
            json!({"permissions": {"network": {"enabled": true}}, "scope": "turn"})
        );
        assert_eq!(
            answer(PERMISSIONS, &wide, false, None),
            json!({"permissions": {}, "scope": "turn"})
        );
        assert_eq!(answer(SERVER, &none, false, None)["action"], "decline");
        let questions = json!({"questions": [{"id": "a", "question": "Tea?"},
            {"id": "b", "question": "Milk?"}]});
        let said = BTreeMap::from([("Tea?".to_owned(), "Yes".to_owned())]);
        assert_eq!(
            answer(QUESTION, &questions, true, Some(&said)),
            json!({"answers": {"a": {"answers": ["Yes"]}, "b": {"answers": []}}})
        );
        assert_eq!(
            answer(QUESTION, &questions, false, Some(&said))["answers"]["a"]["answers"],
            json!([])
        );
    }
}
