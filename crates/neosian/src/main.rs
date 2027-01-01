//! neosian — the product doors as one static binary (DESIGN §39).
//!
//! The record verb, the MCP server, the state process and the operator
//! verbs arrive phase by phase (R1 to R4), each held against the Python
//! shell by the differential harness: `version` and `docs` from the forge,
//! the file store, `memory`, `search`, `continue`, `record` and `mcp` from
//! R1, `serve` from R2, and `setup`, `status`, `configure` from R3.

mod assets;
mod changes;
mod chat;
mod cli;
mod clients;
mod config;
mod control;
mod conversation;
mod docs;
mod exchange;
// The tool is served on Unix alone (§40.50); its pure parts compile and
// are tested everywhere.
#[cfg_attr(not(unix), allow(dead_code, unused_imports))]
mod harness;
mod help;
mod home;
mod knowledge;
mod limits;
mod login;
mod look;
mod mcp;
mod memory;
mod messaging;
mod native_memory;
mod operator;
mod postgres;
mod profile;
mod program;
mod pyfmt;
mod record;
mod remote;
mod repr;
mod schema;
mod screen;
mod sealed_log;
mod serve;
mod shape;
mod skill;
mod state;
mod store;
#[cfg(test)]
mod testing;
mod text;
mod update;
mod upkeep;
mod version;
mod wire;

use std::process::ExitCode;

fn main() -> ExitCode {
    cli::run(std::env::args_os())
}
