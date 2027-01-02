//! Memory and history for somebody who chose full encryption (DESIGN §40.60): a log of
//! sealed entries on the host, which every computer of the person applies to its own files.

pub mod chain;
mod dates;
pub mod entry;
pub mod fetch;
pub mod follow;
pub mod history;
pub mod index;
pub mod keeper;
pub mod memory;
pub mod names;
pub mod said;
mod state;
pub mod store;
pub mod wire;
mod words;

#[cfg(test)]
mod erasing_tests;
#[cfg(test)]
mod history_tests;
#[cfg(test)]
mod index_tests;
#[cfg(test)]
mod memory_tests;
#[cfg(test)]
mod shelf;
#[cfg(test)]
mod store_tests;
#[cfg(test)]
mod tests;
