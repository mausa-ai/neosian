//! Whether an agent runs this command and not a person: the variables that agents
//! set for the commands they start. An agent can hold a terminal too, so a terminal
//! alone does not say who is there.

/// `CURSOR_TRACE_ID` is not one: Cursor sets it in the terminals people type in.
pub const VARIABLES: [&str; 9] = [
    "AI_AGENT",
    "ANTIGRAVITY_AGENT",
    "CLAUDECODE",
    "CODEX_CI",
    "CODEX_THREAD_ID",
    "CURSOR_AGENT",
    "GEMINI_CLI",
    "OPENCODE",
    "OPENCODE_CLIENT",
];

pub fn asks() -> bool {
    VARIABLES
        .iter()
        .any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()))
}
