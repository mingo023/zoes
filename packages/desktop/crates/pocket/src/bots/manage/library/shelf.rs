//! A bot's Library over plain data: what it asks pocketd for and the pages that came.

use agents::bots::{LibraryEntry, LibraryPage};

/// The Library's segmented control: everything, or only its images, links or files.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Filter {
    #[default]
    All,
    Images,
    Links,
    Files,
}

impl Filter {
    pub(crate) const ALL: [(Filter, &'static str); 4] = [(Filter::All, "All"), (Filter::Images, "Images"), (Filter::Links, "Links"), (Filter::Files, "Files")];

    pub(crate) fn wire(self) -> &'static str {
        match self {
            Filter::All => "all",
            Filter::Images => "images",
            Filter::Links => "links",
            Filter::Files => "files",
        }
    }
}

/// What the Library asks for: one bot's entries of one filter and search, in one order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Query {
    pub(crate) bot: String,
    pub(crate) filter: Filter,
    pub(crate) search: String,
    pub(crate) oldest_first: bool,
}

impl Query {
    pub(crate) fn order(&self) -> &'static str {
        if self.oldest_first { "oldest" } else { "newest" }
    }
}

/// The Library as pocketd paged it in: the entries of `query` so far, and the request whose page it waits on.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Shelf {
    pub(crate) query: Query,
    pub(crate) entries: Vec<LibraryEntry>,
    pub(crate) more: bool,
    asked: Option<String>,
    /// Whether `entries` answer `query` yet; until then the Library shows the last answer's, or nothing.
    pub(crate) loaded: bool,
    /// pocketd refused the last request.
    pub(crate) failed: bool,
}

impl Shelf {
    /// Whether the Library must ask afresh to show `query`: it shows another bot, filter, search or order.
    pub(crate) fn stale(&self, query: &Query) -> bool {
        self.query != *query || (!self.loaded && self.asked.is_none())
    }

    /// Starts over on `query`, waiting on request `asked` for its first page.
    pub(crate) fn restart(&mut self, query: Query, asked: String) {
        if query.bot != self.query.bot {
            self.entries.clear();
        }
        *self = Self { query, entries: std::mem::take(&mut self.entries), more: false, asked: Some(asked), loaded: false, failed: false };
    }

    /// The entry the next page starts after, while more follow and no page is asked for.
    pub(crate) fn next_after(&self) -> Option<i64> {
        (self.loaded && self.more && self.asked.is_none()).then(|| self.entries.last().map(|e| e.id)).flatten()
    }

    pub(crate) fn asking(&mut self, request: String) {
        self.asked = Some(request);
    }

    /// Takes a page if it answers the request the shelf waits on; an older one, for a query since changed, is dropped.
    pub(crate) fn apply(&mut self, page: &LibraryPage) -> bool {
        if self.asked.as_deref() != Some(page.id.as_str()) {
            return false;
        }
        if self.loaded {
            self.entries.extend(page.entries.iter().cloned());
        } else {
            self.entries = page.entries.clone();
        }
        (self.more, self.asked, self.loaded) = (page.has_more, None, true);
        true
    }

    /// Asks afresh next time the Library shows, as pocketd keeps what the chat adds without saying so.
    pub(crate) fn forget(&mut self) {
        (self.asked, self.loaded, self.failed) = (None, false, false);
    }

    /// The entries it lists: all but pinned messages.
    pub(crate) fn shown(&self) -> Vec<&LibraryEntry> {
        self.entries.iter().filter(|e| e.kind != "pin").collect()
    }

    /// A refused request lets the next scroll or change ask again.
    pub(crate) fn refused(&mut self, request: &str) -> bool {
        let mine = self.asked.as_deref() == Some(request);
        if mine {
            self.asked = None;
            self.more = false;
            self.loaded = true;
            self.failed = true;
        }
        mine
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(id: &str, ids: &[i64], has_more: bool) -> LibraryPage {
        let entries = ids.iter().map(|&i| LibraryEntry { id: i, kind: "link".into(), ..Default::default() }).collect();
        LibraryPage { id: id.into(), bot_id: "b".into(), entries, has_more }
    }

    fn query(bot: &str, filter: Filter, search: &str) -> Query {
        Query { bot: bot.into(), filter, search: search.into(), oldest_first: false }
    }

    #[test]
    fn the_library_pages_in_after_its_last_entry_until_none_follow() {
        let mut shelf = Shelf::default();
        let all = query("b", Filter::All, "");
        assert!(shelf.stale(&all));
        shelf.restart(all.clone(), "r1".into());
        assert_eq!(shelf.next_after(), None);
        assert!(shelf.apply(&page("r1", &[9, 8, 7], true)));
        assert!(!shelf.stale(&all));
        assert_eq!(shelf.next_after(), Some(7));
        shelf.asking("r2".into());
        assert_eq!(shelf.next_after(), None);
        assert!(shelf.apply(&page("r2", &[6], false)));
        assert_eq!(shelf.entries.iter().map(|e| e.id).collect::<Vec<_>>(), [9, 8, 7, 6]);
        assert_eq!(shelf.next_after(), None);
    }

    #[test]
    fn a_page_for_a_search_since_changed_is_dropped_and_a_new_search_starts_over() {
        let mut shelf = Shelf::default();
        shelf.restart(query("b", Filter::All, "rank"), "r1".into());
        let links = query("b", Filter::Links, "rank");
        assert!(shelf.stale(&links));
        shelf.restart(links, "r2".into());
        assert!(!shelf.apply(&page("r1", &[1], false)));
        assert!(shelf.apply(&page("r2", &[2], false)));
        assert_eq!(shelf.entries.iter().map(|e| e.id).collect::<Vec<_>>(), [2]);
    }

    #[test]
    fn another_bots_library_never_shows_the_last_ones_entries() {
        let mut shelf = Shelf::default();
        shelf.restart(query("a", Filter::All, ""), "r1".into());
        shelf.apply(&page("r1", &[1], false));
        shelf.restart(query("b", Filter::All, ""), "r2".into());
        assert!(shelf.entries.is_empty());
    }

    #[test]
    fn a_refused_page_stops_paging_without_a_new_query_asking_again() {
        let mut shelf = Shelf::default();
        let all = query("b", Filter::All, "");
        shelf.restart(all.clone(), "r1".into());
        assert!(!shelf.refused("other"));
        assert!(shelf.refused("r1"));
        assert!(!shelf.stale(&all));
        assert_eq!(shelf.next_after(), None);
        assert!(shelf.failed);
        shelf.forget();
        assert!(shelf.stale(&all) && !shelf.failed);
    }
}
