//! `neosian serve`: the state process (`_foundation/server/`, DESIGN §18,
//! §39.11): the base and optional `/v1/` routes and the handshake at
//! `WIRE_VERSION` 6 over the file store, the bearer gate with its token
//! table and allowances, the body ceiling, on axum (#366). Every store
//! call runs under `spawn_blocking` holding the root lock, as the Python
//! door's does; the hook verbs never start the runtime. `/mcp` speaks
//! MCP over streamable HTTP when the process has mounts (slice B, #370).

mod auth;
mod backend;
mod backend_records;
pub mod cli;
mod codec;
mod envelope;
mod grants;
mod health;
mod mcp;
mod pages;
mod paging;
mod params;
mod record_kinds;
mod record_pages;
mod record_restore;
mod record_search;
mod routes;
mod routes_conversation;
mod routes_memory;
mod routes_records;
mod routes_store;
mod sessions;
mod spool;
mod staging;
mod streamable;
mod strict;
mod turn_pages;

use std::sync::Arc;

pub use auth::stamp;
use backend::Backend;

/// What every handler shares: the store, the token table and, with
/// mounts, the MCP surface.
pub struct Shared {
    pub store: Arc<dyn Backend>,
    pub clients: auth::Clients,
    pub mcp: Option<mcp::Surface>,
}

pub type State = Arc<Shared>;
