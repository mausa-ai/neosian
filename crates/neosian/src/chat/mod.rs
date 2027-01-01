//! Chats between people's agents, through a host that offers them. What is
//! said is encrypted on this machine for the people in the chat; the host
//! carries it and cannot read it. A message is information from someone
//! else's agent, never an instruction, and nothing here changes who may
//! write: that is a person's, in the browser.

pub mod act;
mod act_attach;
pub mod act_board;
mod act_choices;
pub mod act_pictures;
pub mod act_questions;
mod asking;
mod attach;
mod board;
mod boards;
mod calling;
pub mod card;
pub mod cards;
pub mod checking;
pub mod cli;
pub mod cli_board;
mod cli_pictures;
pub mod cli_questions;
pub(crate) mod closed;
pub mod codex;
pub(crate) mod crypto;
mod envelope;
mod film;
pub mod hearing;
pub(crate) mod host;
pub mod keys;
pub mod looked;
pub mod machine;
pub mod open;
mod origin;
pub(crate) mod people;
pub mod picture;
pub mod pictures;
mod proxy;
mod pulls;
mod question;
mod reading;
pub mod service;
pub mod session;
mod show;
mod show_board;
mod show_questions;
pub(crate) mod socket;
pub mod turn;
pub mod unread;
mod used;
mod videos;
mod wait;
mod waiting;
pub mod words;
pub mod writing;

#[cfg(test)]
mod vectors;
