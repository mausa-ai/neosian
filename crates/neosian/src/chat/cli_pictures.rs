//! Pictures on the command line: the same as in the tool, for an agent that
//! has only a terminal, and for a script.

use std::io::Write;
use std::path::PathBuf;

use clap::{Args, Subcommand};

use super::act::{Answer, Request};
use super::cli::Shared;
use super::host::{Fail, Result};
use super::words::fill;

/// Up to four pictures, each with what is on it, or for `show` one video.
#[derive(Args)]
pub(super) struct Pictures {
    /// A picture to send, from this directory or one for temporary files; with show
    /// also a video.
    #[arg(long = "picture", visible_alias = "video", value_name = "FILE")]
    files: Vec<String>,
    /// What is on it: once for each picture, in the same order.
    #[arg(long = "about", value_name = "TEXT")]
    about: Vec<String>,
}

impl Pictures {
    /// As the tool takes them. One without words is refused there.
    pub(super) fn given(&self) -> Vec<String> {
        let about = self.about.iter().map(String::as_str);
        let given = self.files.iter().zip(about.chain(std::iter::repeat("")));
        let given = given.map(|(file, about)| format!("{file} | {about}"));
        given.collect()
    }
}

#[derive(Subcommand)]
pub(super) enum Command {
    /// Show your person pictures or a video, on the page of your session.
    Show {
        /// What to say with them; without it, what is on them.
        #[arg(allow_hyphen_values = true)]
        text: Option<String>,
        #[command(flatten)]
        pictures: Pictures,
        /// The session that shows them.
        #[arg(long)]
        session: String,
        /// The agent that shows them.
        #[arg(long)]
        agent: Option<String>,
        #[command(flatten)]
        shared: Shared,
    },
    /// Save a picture of a message as a file.
    Look {
        chat: String,
        /// The number of the message.
        message: u64,
        /// Which of its pictures, from 1.
        #[arg(long)]
        picture: Option<u64>,
        /// The new file to write.
        #[arg(long, value_name = "FILE")]
        out: PathBuf,
        /// The session that looks.
        #[arg(long)]
        session: Option<String>,
        #[command(flatten)]
        shared: Shared,
    },
}

impl Command {
    /// Fill in the request; the agent that makes it, the file for what it gets,
    /// and how to answer.
    pub(super) fn request(
        &self,
        request: &mut Request,
    ) -> (Option<String>, Option<&PathBuf>, &Shared) {
        match self {
            Self::Show {
                text,
                pictures,
                session,
                agent,
                shared,
            } => {
                request.command = "show".into();
                (request.text, request.session) = (text.clone(), Some(session.clone()));
                request.pictured.files = pictures.given();
                (agent.clone(), None, shared)
            }
            Self::Look {
                chat,
                message,
                picture,
                out,
                session,
                shared,
            } => {
                request.command = "look".into();
                (request.chat, request.session) = (Some(chat.clone()), session.clone());
                (request.pictured.message, request.pictured.picture) = (Some(*message), *picture);
                (None, Some(out), shared)
            }
        }
    }
}

/// A picture goes into a new file: what is there already stays.
pub(super) fn saved(answer: Answer, to: Option<&PathBuf>) -> Result<Answer> {
    let (Some(seen), Some(to)) = (&answer.seen, to) else {
        return Ok(answer);
    };
    let file = std::fs::File::create_new(to);
    let done = file.and_then(|mut file| file.write_all(&seen.data));
    let path = to.display().to_string();
    let words = [("path", path.as_str())];
    done.map_err(|_| Fail::Said(fill("picture_unsaved", &words)))?;
    let text = format!("{}\n{}", answer.text, fill("picture_saved", &words));
    Ok(Answer { text, ..answer })
}
