//! Chat messages in the clients nothing outside can start a turn in
//! (`chat/turn.rs`): the hook that records a session tells it at its turns, so
//! there is nothing to add. A client with chats alone has no such hook; it gets
//! the same one, which then records nothing.

use super::{
    chat_parts::{choice, off},
    context::Context,
    files::{self, Failure},
    hooks, settings,
    targets::{self, Target},
};
use serde_json::{Value, json};

fn target(client: &str, context: &Context) -> Target {
    targets::hooks(client, context, "user")
}

fn installed(client: &str, context: &Context) -> Option<Vec<String>> {
    let places = targets::active(client, context, "user");
    places.iter().find_map(hooks::installed)
}

/// Whether the client has chats and nothing else, or is about to.
fn alone(client: &str, context: &Context) -> bool {
    match targets::registered(&targets::mcp(client, context, "user")) {
        Some(argv) => settings::chats(&argv),
        None => {
            installed(client, context).is_none()
                && crate::profile::files::home()
                    .is_ok_and(|home| crate::chat::machine::messages_only(&home))
        }
    }
}

pub fn install(client: &str, context: &Context, write: bool) -> Value {
    let target = target(client, context);
    let disabled = off(client, context);
    if disabled || !alone(client, context) {
        return json!({"success":true,"client":client,"config_path":target.path,"written":false,
            "applied":write,"disabled":disabled,"note":null,"trust_hint":null});
    }
    let mut report = hooks::install(&target, context, &settings::Settings::chats(), write);
    report["applied"] = json!(report["written"] == true);
    report["disabled"] = json!(false);
    report
}

/// The hook stays, and says nothing.
pub fn disable(client: &str, context: &Context, write: bool) -> Value {
    let target = target(client, context);
    let off = || {
        files::evidence(&target)?;
        if write {
            files::write(&choice(client, context), &json!({"notices": "off"}), false)?;
        }
        Ok(
            json!({"success":true,"client":client,"config_path":target.path,"disabled":true,
            "written":write,"applied":write,"note":null}),
        )
    };
    off().unwrap_or_else(|error: Failure| error.payload(&target))
}

pub fn status(client: &str, context: &Context) -> Value {
    let found = installed(client, context);
    let off = off(client, context);
    json!({"directory":target(client, context).path,"installed":found.is_some(),
        "current":found.is_some(),"enabled":found.is_some() && !off,"disabled":off,
        "executable":found.and_then(|argv| argv.first().cloned())})
}
