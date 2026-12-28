//! Whether the pull requests of tasks are merged, asked of `gh` on this
//! machine, where it is signed in. The host of the board never sees a link.

use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// How many are looked up at once, and how long that may take.
const MOST: usize = 5;
const PATIENCE: Duration = Duration::from_secs(3);

/// Exactly `https://github.com/OWNER/REPO/pull/NUMBER`: a link comes from
/// whoever wrote on the board.
fn is_pull(link: &str) -> bool {
    let Some(rest) = link.strip_prefix("https://github.com/") else {
        return false;
    };
    let parts: Vec<&str> = rest.split('/').collect();
    let name = |text: &str| {
        let plain = |ch: char| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.');
        !text.is_empty() && !text.starts_with(['-', '.']) && text.chars().all(plain)
    };
    let number = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    matches!(parts.as_slice(), [owner, repo, "pull", at] if name(owner) && name(repo) && number(at))
}

fn is_merged(link: &str, until: Instant) -> Option<bool> {
    let mut child = Command::new("gh")
        .args(["pr", "view", link, "--json", "state", "--jq", ".state"])
        .env("GH_PROMPT_DISABLED", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let mut said = String::new();
    child
        .stdout
        .take()?
        .take(64)
        .read_to_string(&mut said)
        .ok()?;
    Some(said.trim() == "MERGED")
}

/// Which of `links` are merged pull requests; one that nobody can tell is not.
/// Of many, each look begins at another one.
pub fn merged<'a>(links: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
    let mut links: Vec<&str> = links.filter(|link| is_pull(link)).collect();
    if links.len() > MOST {
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let seconds = now.map_or(0, |since| since.as_secs() as usize);
        let first = seconds % links.len();
        links.rotate_left(first);
        links.truncate(MOST);
    }
    let until = Instant::now() + PATIENCE;
    std::thread::scope(|scope| {
        let asked: Vec<_> = links
            .into_iter()
            .map(|link| (link, scope.spawn(move || is_merged(link, until))))
            .collect();
        let merged = asked.into_iter().filter_map(|(link, asked)| {
            let merged = asked.join().ok().flatten() == Some(true);
            merged.then_some(link)
        });
        merged.collect()
    })
}

#[cfg(test)]
mod tests {
    use super::is_pull;

    #[test]
    fn only_the_address_of_a_pull_request_is_looked_up() {
        assert!(is_pull("https://github.com/mausa-ai/neosian/pull/209"));
        for wrong in [
            "https://github.com/mausa-ai/neosian/pull/209/files",
            "https://github.com/mausa-ai/neosian/pull/",
            "https://github.com/mausa-ai/neosian/issues/2",
            "https://github.com/-x/neosian/pull/2",
            "https://github.com/a/../pull/2",
            "https://github.com/a b/c/pull/2",
            "https://github.example/a/b/pull/2",
            "http://github.com/a/b/pull/2",
            "--web",
        ] {
            assert!(!is_pull(wrong), "{wrong}");
        }
    }
}
