//! Agents that take no prompt from outside while they are open: Vibe and Antigravity. neosian
//! starts the person's own program, unchanged and with their own sign-in, in a terminal that
//! it holds, and hears through the program's hooks what it does. A prompt of the page is
//! typed as the person would type it, and only when the program's own empty field is on the
//! screen (docs/product/design/remote-typed.md in the web app's repository).

pub mod line;
pub mod looks;
mod news;
mod paper;
pub mod screen;
pub mod side;
pub mod terminal;
mod words;
