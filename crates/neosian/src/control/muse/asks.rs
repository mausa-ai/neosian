//! What Muse Code asks its person, as the page shows it, and the answer it takes.
//! A yes is always for this once: Muse offers longer ones, which stay its terminal's.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{Map, Value, json};

use crate::control::session::{Ask, joined, named};

/// The arguments of a call. Muse passes on what the model wrote, which may be no JSON.
pub fn arguments(raw: &Value) -> Map<String, Value> {
    let raw = raw.as_str().unwrap_or("");
    serde_json::from_str(raw).unwrap_or_default()
}

fn word<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or("")
}

fn plain(value: &Value) -> String {
    value
        .as_str()
        .map_or_else(|| value.to_string(), str::to_owned)
}

/// The first of these arguments that is there. It is not told a second time.
fn take(left: &mut Map<String, Value>, keys: &[&str]) -> Option<String> {
    let key = keys
        .iter()
        .find(|key| left.get(**key).is_some_and(Value::is_string))?;
    left.remove(*key).map(|value| plain(&value))
}

/// What a call is about, in a few words.
pub fn about(raw: &Value, folder: &Path) -> String {
    let left = arguments(raw);
    let found = ["command", "path", "file_path", "url", "pattern", "query"];
    let found = found.iter().find_map(|key| left.get(*key)?.as_str());
    found.map_or_else(String::new, |text| named(text, folder))
}

/// Whether it may do something, with everything that decides.
pub fn permission(params: &Value, folder: &Path) -> Ask {
    let subject = &params["subject"];
    let mut left = arguments(&params["rawArgs"]);
    let mut more = vec![];
    if left.is_empty() {
        let raw = word(params, "rawArgs");
        more.push((!matches!(raw, "" | "{}")).then(|| raw.to_owned()));
    }
    let detail = match word(subject, "kind") {
        "shell" => {
            let command = word(subject, "command");
            if left.get("command").and_then(Value::as_str) == Some(command) {
                left.remove("command");
            }
            let root = word(subject, "workspaceRoot");
            let elsewhere = !root.is_empty() && Path::new(root) != folder;
            more.push(elsewhere.then(|| format!("cwd: {root}")));
            command.to_owned()
        }
        "network" => {
            let port = subject["port"].as_u64();
            let port = port.map_or_else(String::new, |port| format!(":{port}"));
            let protocol = subject["protocol"].as_str().unwrap_or("network");
            format!("{protocol}://{}{port}", word(subject, "host"))
        }
        "fileAccess" | "unixSocket" => {
            let path = word(subject, "path");
            // Muse names a file from its workspace, or as the model wrote it.
            for key in ["path", "file_path"] {
                let given = left.get(key).and_then(Value::as_str);
                if given.is_some_and(|given| named(given, folder) == named(path, folder)) {
                    left.remove(key);
                }
            }
            named(path, folder)
        }
        "process" => word(subject, "target").to_owned(),
        "tool" => {
            let main = ["path", "file_path", "url", "query"];
            take(&mut left, &main).map_or_else(String::new, |text| named(&text, folder))
        }
        // One that is newer than this is shown as Muse sent it.
        _ => subject.to_string(),
    };
    let access = subject["access"].as_str().map(str::to_owned);
    more.push(access);
    let before = take(&mut left, &["old_string", "old_text", "old_str"]);
    let change = take(
        &mut left,
        &["new_string", "new_text", "new_str", "content", "patch"],
    );
    let why = take(&mut left, &["description", "justification", "reason"]);
    let protected = params["protectedWrite"] == true;
    more.push(protected.then(|| "a protected file".to_owned()));
    let origin = &subject["origin"];
    let origin = origin["command"]
        .as_str()
        .or_else(|| origin["url"].as_str());
    more.push(origin.map(|origin| format!("for: {origin}")));
    more.extend(
        left.iter()
            .map(|(key, value)| Some(format!("{key}: {}", plain(value)))),
    );
    Ask {
        tool: word(params, "toolName").to_owned(),
        detail,
        before,
        change,
        more: joined(more),
        why: why.unwrap_or_default(),
        ..Ask::default()
    }
}

/// The choice that says yes or no to this one step, and nothing beyond it.
pub fn choice(approval: &Value, allow: bool) -> Option<&Value> {
    let all = approval["availableChoices"].as_array()?;
    let once = |decision: &str| {
        let fits = |one: &&Value| one["decision"] == decision && one["scope"] == "once";
        all.iter().find(fits).map(|one| &one["choiceId"])
    };
    if allow {
        return once("approved");
    }
    once("denied").or_else(|| once("abort"))
}

pub fn question(params: &Value) -> Ask {
    let each = params["questions"].as_array().into_iter().flatten();
    let each = each.map(|one| {
        json!({"question": one["question"], "options": one["options"],
            "multiSelect": one["selection"]["mode"] == "multiple"})
    });
    Ask {
        tool: "Question".into(),
        questions: Some(each.collect()),
        ..Ask::default()
    }
}

/// Muse takes the label of an option, or own words. The page puts several in one line,
/// in the order of the options and with own words last.
pub fn answers(params: &Value, said: &BTreeMap<String, String>) -> Value {
    let questions = params["questions"].as_array().into_iter().flatten();
    let each = questions.map(|one| {
        let mut rest = said.get(word(one, "question")).map_or("", String::as_str);
        let options = one["options"].as_array().into_iter().flatten();
        let labels = options.map(|option| word(option, "label"));
        if one["selection"]["mode"] != "multiple" {
            let mut labels = labels;
            let key = if labels.any(|label| label == rest) {
                "selectedLabel"
            } else {
                "freeText"
            };
            return json!({"questionId": one["id"], key: rest});
        }
        let labels: Vec<&str> = labels.collect();
        let mut chosen = vec![];
        loop {
            let after = |label: &str| {
                let after = rest.strip_prefix(label)?;
                (after.is_empty() || after.starts_with(", ")).then_some(after)
            };
            let fits = labels.iter().filter(|label| after(label).is_some());
            let Some(label) = fits
                .max_by_key(|label| label.len())
                .filter(|one| !one.is_empty())
            else {
                break;
            };
            chosen.push(*label);
            let after = after(label).unwrap_or("");
            rest = after.strip_prefix(", ").unwrap_or(after);
        }
        let mut answer = json!({"questionId": one["id"]});
        if !chosen.is_empty() {
            answer["selectedLabels"] = json!(chosen);
        }
        if !rest.is_empty() {
            let key = if chosen.is_empty() {
                "freeText"
            } else {
                "note"
            };
            answer[key] = json!(rest);
        }
        answer
    });
    each.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder() -> &'static Path {
        Path::new("/work/shop")
    }

    fn shown(subject: &Value, args: &Value) -> Ask {
        let params = json!({"toolName": "t", "subject": subject, "rawArgs": args.to_string()});
        permission(&params, folder())
    }

    #[test]
    fn a_call_is_shown_with_all_that_decides() {
        let shell = json!({"kind": "shell", "command": "rm a", "workspaceRoot": "/work/shop"});
        let args =
            json!({"command": "rm a", "description": "Tidy", "timeout_ms": 5, "sandbox": false});
        let ask = shown(&shell, &args);
        assert_eq!((&*ask.tool, &*ask.detail, &*ask.why), ("t", "rm a", "Tidy"));
        assert_eq!(ask.more, "sandbox: false, timeout_ms: 5");
        // What Muse runs is what is shown, and another text of the model beside it.
        let other = json!({"kind": "shell", "command": "rm b", "workspaceRoot": "/etc"});
        let ask = shown(&other, &json!({"command": "rm a"}));
        assert_eq!(
            (&*ask.detail, &*ask.more),
            ("rm b", "cwd: /etc, command: rm a")
        );

        let file = json!({"kind": "fileAccess", "access": "write", "path": "/work/shop/a.js",
            "origin": {"kind": "shellCommand", "command": "make"}});
        let args = json!({"path": "a.js", "old_string": "1", "new_string": "2"});
        let ask = shown(&file, &args);
        assert_eq!((&*ask.detail, &*ask.more), ("a.js", "write, for: make"));
        assert_eq!(
            (ask.before.as_deref(), ask.change.as_deref()),
            (Some("1"), Some("2"))
        );
        let ask = shown(&file, &json!({"path": "/etc/hosts", "content": "x"}));
        assert_eq!(ask.more, "write, for: make, path: /etc/hosts");

        let net =
            json!({"kind": "network", "host": "a.example", "protocol": "https", "port": 8443});
        assert_eq!(shown(&net, &json!({})).detail, "https://a.example:8443");
        let tool = json!({"kind": "tool", "toolName": "t"});
        let ask = shown(
            &tool,
            &json!({"url": "https://a.example", "deep": {"a": 1}}),
        );
        assert_eq!(
            (&*ask.detail, &*ask.more),
            ("https://a.example", r#"deep: {"a":1}"#)
        );
        let new = json!({"kind": "rocket", "to": "moon"});
        assert_eq!(shown(&new, &json!({})).detail, new.to_string());
    }

    #[test]
    fn arguments_that_are_no_json_are_shown_as_they_are() {
        let params = json!({"toolName": "t", "subject": {"kind": "tool"}, "rawArgs": "{oops",
            "protectedWrite": true});
        assert_eq!(
            permission(&params, folder()).more,
            "{oops, a protected file"
        );
        assert_eq!(about(&json!("{oops"), folder()), "");
        assert_eq!(about(&json!(r#"{"path":"/work/shop/a"}"#), folder()), "a");
    }

    #[test]
    fn only_this_once_is_ever_chosen() {
        let one = |id: &str, decision: &str, scope: &str| json!({"choiceId": id, "decision": decision, "scope": scope});
        let approval = json!({"availableChoices": [
            one("all", "approvedForSession", "session"), one("rule", "approvedPolicyAmendment", "localPersistent"),
            one("odd", "approved", "session"), one("yes", "approved", "once"), one("no", "abort", "once")]});
        assert_eq!(choice(&approval, true), Some(&json!("yes")));
        assert_eq!(choice(&approval, false), Some(&json!("no")));
        let none = json!({"availableChoices": [one("odd", "approved", "session")]});
        assert_eq!((choice(&none, true), choice(&none, false)), (None, None));
    }

    #[test]
    fn an_answer_names_options_by_their_label() {
        let option = |label: &str| json!({"label": label});
        let options = json!([option("Red"), option("Red, dark"), option("Blue")]);
        let one = |id: &str, mode: &str| json!({"id": id, "question": id, "selection": {"mode": mode}, "options": options});
        let said = |id: &str, text: &str| (id.to_owned(), text.to_owned());
        let give = |mode: &str, text: &str| {
            let params = json!({"questions": [one("q", mode)]});
            let mut answer = answers(&params, &BTreeMap::from([said("q", text)]))[0].take();
            answer.as_object_mut().unwrap().remove("questionId");
            answer
        };
        assert_eq!(give("single", "Blue"), json!({"selectedLabel": "Blue"}));
        assert_eq!(give("single", "Green"), json!({"freeText": "Green"}));
        assert_eq!(
            give("multiple", "Red, Blue"),
            json!({"selectedLabels": ["Red", "Blue"]})
        );
        let both = json!({"selectedLabels": ["Blue"], "note": "and Green"});
        assert_eq!(give("multiple", "Blue, and Green"), both);
        assert_eq!(
            give("multiple", "Red, dark, Blue")["selectedLabels"],
            json!(["Red, dark", "Blue"])
        );
        assert_eq!(give("multiple", "Bluer"), json!({"freeText": "Bluer"}));
        let shown = question(&json!({"questions": [one("q", "multiple")]}));
        assert_eq!(shown.questions.unwrap()[0]["multiSelect"], true);
    }
}
