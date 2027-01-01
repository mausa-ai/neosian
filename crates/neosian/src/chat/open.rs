//! In a client where nothing of neosian listens, an agent that waits for its
//! person does nothing that the host could see, and its person's page took it
//! for closed. The server that the client started for its tools runs for as
//! long as the client does, so it says from time to time that it is there.

use std::path::Path;
use std::thread;
use std::time::Duration;

use super::session::Me;
use super::{machine, turn};

/// The page counts an agent as open for ten minutes after it was there.
const EVERY: Duration = Duration::from_secs(120);

/// Say it until this process ends. A host that does not answer is asked again
/// the next time, and nobody hears of it: nothing waits for this.
pub fn says(home: &Path, client: Option<&str>) {
    let Some(client) = client.filter(|name| turn::CLIENTS.contains(name)) else {
        return;
    };
    // An agent that another one started is no agent of its person's.
    if crate::harness::is_child() {
        return;
    }
    let (home, client) = (home.to_owned(), client.to_owned());
    let _ = thread::Builder::new()
        .name("open".into())
        .spawn(move || on(&home, &client));
}

fn on(home: &Path, client: &str) -> ! {
    loop {
        // Each time anew: the person may sign in, and name its agent, meanwhile.
        if machine::opened(home) {
            let _ = turn::there(home, &Me::here(Some(client), None).noted(home));
        }
        thread::sleep(EVERY);
    }
}
