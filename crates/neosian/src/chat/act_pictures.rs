//! Pictures in the requests of the tool and the command line: one that an
//! agent sends, shows to its own person, or looks at.

use std::path::Path;

use serde::Deserialize;
use serde_json::{Value, json};

use super::act::{Answer, Request, may_write};
use super::envelope::{About, Kind};
use super::host::{Fail, Result};
use super::looked::Looked;
use super::pictures::{self, Picture, Ready};
use super::service::{Chat, Chats, Message, StoredChat, within};
use super::session::{Me, is_name};
use super::show;
use super::videos::{Ready as Film, Video};
use super::words::{fill, say};
use super::writing::Sent;
use crate::messaging::standing::{Began, Standing};

/// How long the host has for one: a slow line needs its time for 3.5 MiB.
pub(super) const SECONDS: u64 = 60;
/// What the page of a session is called. Nobody sees it.
const PAGE: &str = "Shown in the session";

/// What was asked for with pictures.
#[derive(Default)]
pub struct Pictured {
    /// Each as `path | what is on it`.
    pub files: Vec<String>,
    /// For `look`: the number of the message, and of its picture.
    pub message: Option<u64>,
    pub picture: Option<u64>,
}

/// One picture, for whoever can see it.
pub struct Seen {
    pub kind: String,
    pub data: Vec<u8>,
}

impl Request {
    /// The pictures to send, made ready. To a contact one goes only in a turn
    /// that the person typed: it shows more than its sender looked at, and what
    /// a contact has cannot be taken back.
    pub(super) fn ready(&self) -> Result<(Vec<Ready>, Option<Film>)> {
        let takes = ["send", "show"].contains(&self.command.as_str());
        if !takes && !self.pictured.files.is_empty() {
            return Err(Fail::said("pictures_where"));
        }
        let ready = pictures::ready(&self.pictured.files)?;
        // neosian cannot make a video anew, so what its file says goes along: only to
        // the person whose agent it is.
        match ready.1.is_some() && self.command != "show" {
            true => Err(Fail::said("video_where")),
            false => Ok(ready),
        }
    }

    pub(super) fn may_picture(&self, home: &Path, chat: &Chat) -> Result<()> {
        if chat.contact.is_none() {
            return Ok(());
        }
        let session = self.session.as_deref().filter(|name| !name.is_empty());
        let began = session.map_or(Began::Else, |name| Standing::began(home, name));
        let why = match began {
            Began::Person => return Ok(()),
            Began::Else => "picture_not_typed",
            Began::Unsure => "picture_unsure",
        };
        let name = show::named(chat.name.as_deref());
        Err(Fail::Said(fill(why, &[("name", &name)])))
    }

    pub(super) fn act_on_pictures(&self, home: &Path, me: &Me) -> Result<Answer> {
        match self.command.as_str() {
            "show" => self.show(home, me),
            _ => self.look(home, me),
        }
    }

    fn show(&self, home: &Path, me: &Me) -> Result<Answer> {
        let session = self.need("session", self.session.as_ref())?;
        if !is_name(session) {
            return Err(Fail::Said(fill("bad_name", &[("field", "session")])));
        }
        // The page is the session's own: nothing of another one comes between
        // what its person asked and what it answered.
        self.may_write(home)?;
        if let Some(why) = Standing::unshown(home, session) {
            return Err(Fail::said(why));
        }
        let (ready, film) = self.ready()?;
        if ready.is_empty() && film.is_none() {
            return Err(Fail::said("picture_about"));
        }
        let text = self.text.as_deref().map(str::trim).unwrap_or_default();
        within(home, me, SECONDS, |chats| {
            let page = chats.page_of(session)?;
            let sent = chats.upload(&page.id, &ready)?;
            let film = film.as_ref();
            let video = film.map(|film| chats.upload_video(&page.id, film));
            let video = video.transpose()?;
            chats.shows(&page, text, &sent, video.as_ref(), None)?;
            let (told, shown) = match &video {
                Some(video) => (video.sent(), json!([video])),
                None => (pictures::sent(&sent), json!(sent)),
            };
            let text = fill("shown", &[("pictures", &told)]);
            Ok(Answer::new(text, json!({"shown": shown})))
        })
    }

    fn look(&self, home: &Path, me: &Me) -> Result<Answer> {
        let chat = self.need("chat", self.chat.as_ref())?;
        let Some(seq) = self.pictured.message else {
            let words = [("command", "look"), ("field", "message")];
            return Err(Fail::Said(fill("needs_field", &words)));
        };
        let number = self.pictured.picture.unwrap_or(1);
        within(home, me, SECONDS, |chats| {
            let chat = chats.chat(chat)?;
            let message = chats.message(&chat, seq)?;
            // A picture is a contact's words too.
            self.heard(home, chat.contact.is_some());
            let (one, data) = chats.picture(&chat, message.as_ref(), number)?;
            let whose = match chat.contact {
                Some(_) => fill(
                    "information",
                    &[("who", &show::named(chat.name.as_deref()))],
                ),
                None => say("own_information"),
            };
            let words = [("about", &*show::quoted(&one.about)), ("whose", &whose)];
            let mut answer = Answer::new(super::words::passage("looked", &words), json!(one));
            answer.seen = Some(Seen {
                kind: one.kind,
                data,
            });
            Ok(answer)
        })
    }
}

impl Chats {
    /// Store the pictures of a message that is sent next. What no message
    /// names, the host deletes.
    pub(super) fn upload(&self, chat: &str, ready: &[Ready]) -> Result<Vec<Picture>> {
        let mut sent = Vec::new();
        for one in ready {
            let (one, sealed) = Picture::seal(chat, one);
            let path = format!("chats/{chat}/pictures/{}", one.id);
            // The same picture under the same ID is stored once.
            let done = match self.host.put_bytes(&path, &sealed) {
                Err(Fail::Unreachable) => self.host.put_bytes(&path, &sealed),
                done => done,
            };
            done.map_err(offered)?;
            sent.push(one);
        }
        Ok(sent)
    }

    fn picture(
        &self,
        chat: &Chat,
        message: Option<&Message>,
        number: u64,
    ) -> Result<(Picture, Vec<u8>)> {
        let found = message.and_then(|one| {
            let at = usize::try_from(number).ok()?.checked_sub(1)?;
            one.pictures.get(at)
        });
        let one = found.ok_or_else(|| Fail::said("no_picture"))?;
        let path = format!("chats/{}/pictures/{}", chat.id, one.id);
        let sealed = self.host.get_bytes(&path, pictures::SEALED_BYTES)?;
        let data = one.open(&chat.id, &sealed);
        Ok((one.clone(), data.map_err(|_| Fail::said("bad_picture"))?))
    }

    /// The page where `session` shows its person something: made with the first
    /// picture, and read by nobody but them.
    pub(super) fn page_of(&self, session: &str) -> Result<Chat> {
        if let Some(page) = self.find_page(session)? {
            return Ok(page);
        }
        let id = uuid::Uuid::new_v4().to_string();
        let title = (&*id, Kind::Title);
        let about = self.about(None, None);
        let body = json!({
            "id": id,
            "kind": "session",
            "session": session,
            "title": self.envelope(&self.members(None)?, title, PAGE, &about)?,
        });
        match self.host.post::<StoredChat>("chats", &body) {
            Ok(stored) => self.checked(stored),
            // Made meanwhile, or by the request whose answer was lost.
            Err(Fail::Unreachable) => self.found_page(session),
            Err(fail) if fail.code() == "chat_shown_exists" => self.found_page(session),
            Err(fail) => Err(fail),
        }
    }

    fn found_page(&self, session: &str) -> Result<Chat> {
        self.find_page(session)?.ok_or(Fail::Unreachable)
    }

    fn find_page(&self, session: &str) -> Result<Option<Chat>> {
        #[derive(Deserialize)]
        struct There {
            chat: Option<StoredChat>,
        }
        let there = self.host.get::<There>(&format!("shown?of={session}"));
        let there = there.map_err(offered)?;
        there.chat.map(|found| self.checked(found)).transpose()
    }

    /// Its title says who can read it, and that has to be the person alone.
    fn checked(&self, stored: StoredChat) -> Result<Chat> {
        let page = self.shown(stored);
        match page.contact.is_none() && page.title.is_some() {
            true => Ok(page),
            false => Err(Fail::said("bad_title")),
        }
    }

    /// `looked`: the agent looked at them, and the message has this ID.
    pub(super) fn shows(
        &self,
        page: &Chat,
        text: &str,
        sent: &[Picture],
        video: Option<&Video>,
        looked: Option<(String, Looked)>,
    ) -> Result<Sent> {
        let (id, looked) = looked.unzip();
        let id = id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        // Every reader has words, also one that shows no pictures.
        let about = sent.iter().map(|one| one.about.as_str());
        let about: Vec<&str> = about.chain(video.map(|one| one.about.as_str())).collect();
        let text = match text {
            "" => about.join("\n"),
            text => text.to_owned(),
        };
        let about = About {
            pictures: sent.to_vec(),
            video: video.cloned(),
            looked: looked.clone(),
            ..self.about(None, self.signs()?)
        };
        let ids = sent.iter().map(|one| &one.id);
        let ids: Vec<&String> = ids
            .chain(video.iter().flat_map(|one| &one.pieces))
            .collect();
        let place = (&*page.id, Kind::Message);
        let envelope = self.envelope_as(id, &self.members(None)?, place, &text, &about)?;
        let mut body = json!({"envelope": envelope, "pictures": ids, "session": self.me.session,
            "card": about.card.map(|card| card.id)});
        // Whoever erases the turn erases its pictures, also without the keys.
        if let Some(looked) = looked {
            body["turn"] = json!(looked.turn);
        }
        self.post(&page.id, &body)
    }
}

/// A host that knows no pictures has nothing at their addresses.
pub(super) fn offered(fail: Fail) -> Fail {
    match fail {
        Fail::Refused { status, ref code }
            if [404, 405].contains(&status) && !code.starts_with("chat_") =>
        {
            Fail::said("pictures_not_offered")
        }
        fail => fail,
    }
}

impl Answer {
    pub(super) fn new(text: String, json: Value) -> Self {
        Self {
            text,
            json,
            seen: None,
        }
    }
}

/// Whether the session may show or send now: not in a turn that nobody sees.
pub(super) fn may_send(home: &Path, request: &Request, chat: &Chat) -> Result<()> {
    may_write(home, request.session.as_deref())?;
    match request.pictured.files.is_empty() {
        true => Ok(()),
        false => request.may_picture(home, chat),
    }
}
