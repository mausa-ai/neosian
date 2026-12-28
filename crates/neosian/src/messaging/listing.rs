//! Which messages a listing answers with, and in what order.

use super::mailbox::{Found, LIST_MAX, ListStatus, Mailbox, Receipt};
use super::types::InboxMessage;
use crate::conversation::Error;
use crate::store::time::Stamp;
use std::collections::{HashMap, HashSet};

/// What a listing is asked for.
pub struct Listing<'t> {
    pub status: ListStatus,
    pub limit: usize,
    /// Only what this session may read: an addressed message through lineage alone.
    pub addressed: bool,
    /// Only wake deliveries that are still pending.
    pub wake_only: bool,
    /// Has to be in the body, in any case of letters.
    pub text: Option<&'t str>,
    /// For a page: what is due first, then what comes later, then the newest notes,
    /// so that a cut never leaves out something that is due.
    pub page: bool,
}

/// A note has no time of its own: it is due when it is written.
fn dated(item: &InboxMessage) -> bool {
    item.audience.is_some()
        || item.repeat.is_some()
        || item.due_at.instant() != item.created_at.instant()
}

fn for_a_page(receipts: &mut Vec<Receipt>, now: Stamp) {
    let part = |item: &InboxMessage| match (item.status == "open", dated(item)) {
        (true, true) if item.due_at.instant() <= now.instant() => 0,
        (true, true) => 1,
        (true, false) => 2,
        (false, _) => 3,
    };
    let mut parts: [Vec<Receipt>; 4] = Default::default();
    for receipt in receipts.drain(..) {
        parts[part(&receipt.message)].push(receipt);
    }
    // Notes and finished ones: the newest first.
    parts[2].reverse();
    parts[3].reverse();
    receipts.extend(parts.into_iter().flatten());
}

impl Mailbox<'_> {
    /// `listed`, for a caller that has no way to say what is missing.
    pub fn list(
        &self,
        scope: Option<&str>,
        status: ListStatus,
        limit: usize,
        addressed: bool,
        wake_only: bool,
    ) -> Result<Vec<Receipt>, Error> {
        let asked = Listing {
            status,
            limit,
            addressed,
            wake_only,
            text: None,
            page: false,
        };
        self.listed(scope, &asked)?.whole()
    }

    /// The messages a listing answers with, the earliest due first but for a page,
    /// at most `limit`. With them, the scopes that refused.
    pub fn listed(&self, scope: Option<&str>, asked: &Listing) -> Result<Found, Error> {
        if !(1..=LIST_MAX).contains(&asked.limit) {
            return Err(Error::Value("limit must be between 1 and 500".to_string()));
        }
        let now = self.now();
        let text = asked.text.map(str::to_lowercase);
        let mut lineage: HashMap<String, HashSet<String>> = HashMap::new();
        let mut found = Vec::new();
        let Found {
            receipts, missed, ..
        } = self.reached(scope)?;
        for receipt in receipts {
            let item = &receipt.message;
            if asked.wake_only
                && (!item.may_wake()
                    || !item.unread(now)
                    || item.claimed(now)
                    || item
                        .wake_until
                        .is_some_and(|until| until.instant() > now.instant()))
            {
                continue;
            }
            if asked.addressed
                && let Some(conversation) = &item.conversation
            {
                if !lineage.contains_key(&item.scope) {
                    let reach = self.lineage(&item.scope)?;
                    lineage.insert(item.scope.clone(), reach);
                }
                if !lineage[&item.scope].contains(conversation) {
                    continue;
                }
            }
            let matches = match asked.status {
                ListStatus::All => true,
                ListStatus::Unread => item.unread(now),
                ListStatus::Open => item.available(now),
                ListStatus::Scheduled => {
                    item.status == "open" && item.due_at.instant() > now.instant()
                }
                ListStatus::Closed => item.status != "open",
                ListStatus::Waiting => item.status == "open",
            };
            let said = |text: &String| item.body.to_lowercase().contains(text);
            if matches && text.as_ref().is_none_or(said) {
                found.push(receipt);
            }
        }
        found.sort_by_key(|receipt| {
            let item = &receipt.message;
            (
                item.due_at.instant(),
                item.created_at.instant(),
                item.id.clone(),
            )
        });
        if asked.page {
            for_a_page(&mut found, now);
        }
        let total = found.len();
        found.truncate(asked.limit);
        Ok(Found {
            receipts: found,
            total,
            missed,
        })
    }
}
