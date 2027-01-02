//! What a session is called when it listens: the same ID the session's
//! context banner gives the agent, and its directory's name.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::cards::Place;
use super::closed::{self, Known};
use crate::sealed_log::names::Told;

/// How long a listener waits for its session's start hook to name it. Both
/// start with the session, in no order.
const NAMING: Duration = Duration::from_secs(3);

/// Who reads and writes: the host needs it to tell whose messages these are.
/// One addressed to another of the person's agents stays unread for that one.
#[derive(Clone, Default)]
pub struct Me {
    /// The agent's name, as the other side sees it.
    pub agent: Option<String>,
    pub project: Option<String>,
    /// The session answers should come back to.
    pub session: Option<String>,
    /// The ID of its card, and the model its client reported.
    pub card: Option<String>,
    pub model: Option<String>,
}

/// A session, agent or project name as the host stores one. What does not
/// look like that is neither sent to it nor shown from it.
pub fn is_name(text: &str) -> bool {
    let plain = |ch: char| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.' | ':');
    (1..=128).contains(&text.len()) && text.chars().all(plain)
}

fn is_slug(text: &str) -> bool {
    let plain = |ch: char| ch.is_ascii_lowercase() || ch.is_ascii_digit();
    text.len() <= 64
        && text.starts_with(plain)
        && text.chars().all(|ch| plain(ch) || matches!(ch, '-' | '_'))
}

impl Me {
    /// An agent working in the current directory.
    pub fn here(agent: Option<&str>, session: Option<&str>) -> Self {
        let directory = std::env::current_dir().ok();
        Self {
            agent: agent.map(str::to_owned),
            project: directory.as_deref().and_then(project),
            session: session.filter(|name| !name.is_empty()).map(str::to_owned),
            ..Self::default()
        }
    }

    /// Where this agent works; none for a person, who names no agent.
    pub fn place(&self) -> Option<Place> {
        let named = |wanted: &str| self.known().find(|(key, _)| *key == wanted);
        Some(Place {
            program: named("agent")?.1.into(),
            project: named("project").map(|(_, name)| name.into()),
        })
    }

    /// The same reader with its card as this machine last saw it.
    pub fn noted(mut self, home: &Path) -> Self {
        self.card = super::cards::noted(home, self.place().as_ref());
        self
    }

    /// The names the host can use, by the names it gives them.
    pub fn known(&self) -> impl Iterator<Item = (&'static str, &str)> {
        let slug = |name: &&str| is_slug(name);
        [
            ("agent", self.agent.as_deref().filter(slug)),
            ("project", self.project.as_deref().filter(slug)),
            (
                "session",
                self.session.as_deref().filter(|name| is_name(name)),
            ),
            ("card", self.card.as_deref()),
        ]
        .into_iter()
        .filter_map(|(key, name)| Some((key, name?)))
    }

    /// The same as the host may hear them.
    pub fn told(&self, names: &Told) -> impl Iterator<Item = (&'static str, String)> {
        self.known().filter_map(|(key, name)| match key {
            "project" => Some((key, names.say(name)?)),
            _ => Some((key, name.into())),
        })
    }

    /// `path` asked for this reader. The names need no escaping.
    pub fn asking(&self, names: &Told, path: &str) -> String {
        let mut path = path.to_owned();
        for (key, name) in self.told(names) {
            let mark = if path.contains('?') { '&' } else { '?' };
            path.push_str(&format!("{mark}{key}={name}"));
        }
        path
    }
}

/// A session started, and its context banner calls it `id`. Kept where this
/// machine may read chats, so that its listener goes by the same name.
pub fn started(
    home: &Path,
    id: &str,
    (agent, native, model): (&str, &str, Option<&str>),
    directory: &Path,
) {
    if native.is_empty() || crate::harness::is_child() || !super::machine::opened(home) {
        return;
    }
    let known = Known {
        agent: agent.into(),
        native: native.into(),
        directory: directory.into(),
        model: model.and_then(super::card::model),
    };
    closed::remember(home, id, &known);
}

/// The ID neosian gives the native session `native` of `agent`: the one its
/// start hook gave it, which `native` may be already. The hook knows a profile
/// however it was chosen. Without one, the ID under the directory's profile, or
/// the native ID itself. `starting` waits a moment for the hook, on a machine
/// that has profiles.
pub fn id(home: &Path, agent: &str, native: &str, directory: &Path, starting: bool) -> String {
    let since = starting.then(Instant::now);
    loop {
        if let Some(name) = by_now(home, agent, native, directory, since) {
            return name;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// The same without waiting: nothing while the hook of a session that started at `since`
/// may still name it.
pub fn by_now(
    home: &Path,
    agent: &str,
    native: &str,
    directory: &Path,
    since: Option<Instant>,
) -> Option<String> {
    if closed::find(home, native).is_some_and(|known| known.native != native) {
        return Some(native.into());
    }
    let named = closed::named(home, agent, native);
    let profiles = || crate::profile::files::registry(home).is_ok_and(|r| !r.profiles.is_empty());
    let early = || since.is_some_and(|at| at.elapsed() < NAMING) && profiles();
    if named.is_none() && early() {
        return None;
    }
    Some(named.unwrap_or_else(|| placed(agent, native, directory)))
}

/// The ID under the directory's profile, or the native one without a profile.
pub fn placed(agent: &str, native: &str, directory: &Path) -> String {
    match crate::profile::resolve::selected(None, directory) {
        Ok(Some(found)) => crate::record::profile::conversation_id(
            &found.profile.conversation_prefix(),
            &found.installation_id,
            agent,
            native,
        ),
        _ => native.into(),
    }
}

/// Whoever started this process; another one once that has ended.
pub(super) fn parent() -> u32 {
    #[cfg(unix)]
    return std::os::unix::process::parent_id();
    #[cfg(not(unix))]
    0
}

/// The checkout that `directory` is in. A second working tree of a repository
/// (`git worktree add`) goes by the main one, so its agent keeps its name: there
/// `.git` is a file that points into the main checkout.
fn checkout(directory: &Path) -> Option<PathBuf> {
    let found = directory.ancestors().find(|at| at.join(".git").exists())?;
    let main = || {
        let text = std::fs::read_to_string(found.join(".git")).ok()?;
        let own = found.join(text.strip_prefix("gitdir:")?.trim());
        let own = own.canonicalize().unwrap_or(own);
        let trees = own.parent().filter(|at| at.ends_with(".git/worktrees"))?;
        Some(trees.parent()?.parent()?.to_path_buf())
    };
    Some(main().unwrap_or_else(|| found.to_path_buf()))
}

/// The checkout's directory name as the host takes a project: lowercase
/// letters, digits, `-` and `_`.
pub fn project(directory: &Path) -> Option<String> {
    let checkout = checkout(directory);
    let named = checkout.as_deref().unwrap_or(directory);
    let name = named.file_name()?.to_string_lossy();
    let mut slug = String::new();
    for ch in name.to_lowercase().chars() {
        match ch {
            'a'..='z' | '0'..='9' | '_' => slug.push(ch),
            _ if !slug.is_empty() && !slug.ends_with('-') => slug.push('-'),
            _ => {}
        }
    }
    let slug: String = slug.trim_start_matches('_').chars().take(64).collect();
    let slug = slug.trim_end_matches('-').to_owned();
    (!slug.is_empty()).then_some(slug)
}

#[cfg(test)]
mod tests {
    use super::{Me, Told, project};
    use std::path::Path;

    #[test]
    fn only_names_the_host_can_store_are_sent_to_it() {
        let me = |agent: &str, session: &str| Me {
            agent: Some(agent.into()),
            session: Some(session.into()),
            ..Me::default()
        };
        assert_eq!(
            me("codex", "w-1_a.b:c").asking(&Told::AsItIs, "chats?limit=2"),
            "chats?limit=2&agent=codex&session=w-1_a.b:c"
        );
        assert_eq!(
            me("My Agent", "a b").asking(&Told::AsItIs, "chats"),
            "chats"
        );
        assert_eq!(me("", "x&limit=9").asking(&Told::AsItIs, "chats"), "chats");
    }

    #[test]
    fn a_project_is_its_directorys_name_as_the_host_takes_it() {
        let named = |path: &str| project(Path::new(path));
        assert_eq!(named("/x/My App (2)").as_deref(), Some("my-app-2"));
        assert_eq!(
            named("/x/cloud.neosian.com").as_deref(),
            Some("cloud-neosian-com")
        );
        assert_eq!(named("/x/__y").as_deref(), Some("y"));
        assert_eq!(named("/x/日本"), None);
        assert_eq!(named("/"), None);
    }

    #[test]
    fn a_second_working_tree_goes_by_the_main_checkout() {
        let name = format!("neosian-trees-{}", std::process::id());
        let home = std::env::temp_dir().join(name);
        let own = home.join("main/.git/worktrees/fix");
        let inside = home.join("main/.trees/fix");
        for made in [&own, &inside, &home.join("fix/src"), &home.join("part")] {
            std::fs::create_dir_all(made).unwrap();
        }
        let point = |at: &str, to: &str| {
            std::fs::write(home.join(at).join(".git"), format!("gitdir: {to}\n")).unwrap();
        };
        point("fix", &own.to_string_lossy());
        point("main/.trees/fix", "../../.git/worktrees/fix");
        // A submodule is a repository of its own.
        point("part", "../main/.git/modules/part");
        let named = |at: &str| project(&home.join(at));
        assert_eq!(named("fix/src").as_deref(), Some("main"));
        assert_eq!(named("main/.trees/fix").as_deref(), Some("main"));
        assert_eq!(named("main").as_deref(), Some("main"));
        assert_eq!(named("part").as_deref(), Some("part"));
        std::fs::remove_dir_all(&home).unwrap();
    }
}
