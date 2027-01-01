//! Memory and history for somebody who chose full encryption (DESIGN §40.60): a log of
//! sealed entries on the host, which every computer of the person applies to its own files.

pub mod chain;
pub mod entry;
pub mod follow;
pub mod history;
pub mod keeper;
pub mod memory;
pub mod said;

#[cfg(test)]
mod history_tests;
#[cfg(test)]
mod memory_tests;
#[cfg(test)]
mod shelf;
#[cfg(test)]
mod tests;
