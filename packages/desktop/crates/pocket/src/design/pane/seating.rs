//! Where a design is shown, and which chats may use it. pocketd rules on the second (`inProject` in its design/agent.go)
//! and refuses every other bind, so the desktop asks for none of them.

/// What a design belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Home<'a> {
    /// Its project's id; none once that project left Zoes.
    pub(crate) project: Option<&'a str>,
    /// Made by another machine's pocketd.
    pub(crate) elsewhere: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Chat<'a> {
    pub(crate) id: &'a str,
    pub(crate) project: Option<&'a str>,
    /// Served by the pocketd that holds the design library.
    pub(crate) here: bool,
    pub(crate) updated_at: i64,
}

/// Why a design has no chat that can use it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unbound {
    NoChat,
    Removed,
    Elsewhere,
}

impl Unbound {
    pub(crate) fn line(self, project: Option<&str>) -> String {
        match self {
            Self::NoChat => format!("No chat in {} yet", project.unwrap_or("this project")),
            Self::Removed => format!("{} was removed from Zoes. You can still edit and export.", project.unwrap_or("Its project")),
            Self::Elsewhere => "This design was made on another machine, so chats here can't use it. You can still edit and export.".into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Seat {
    Current,
    /// This chat, which is shown first.
    Chat(String),
    /// The design's own project, with no chat.
    Project,
    /// Whatever is on screen, with no chat.
    Alone(Unbound),
}

/// Whether the design's `origin` is another host than this one; one neither names is taken for this one, as a project's
/// id is its own pocketd's.
pub(crate) fn elsewhere(origin: &str, this: Option<&str>) -> bool {
    this.is_some_and(|this| !this.is_empty() && !origin.is_empty() && origin != "local" && origin != this)
}

/// Whether pocketd lets `chat` use the design.
pub(crate) fn can_bind(home: Home, chat: &Chat) -> bool {
    !home.elsewhere && chat.here && home.project.is_some() && home.project == chat.project
}

pub(crate) fn seat<'a>(home: Home, current: Option<Chat>, chats: impl Iterator<Item = Chat<'a>>) -> Seat {
    if let Some(why) = barred(home) {
        return Seat::Alone(why);
    }
    if current.is_some_and(|c| can_bind(home, &c)) {
        return Seat::Current;
    }
    chats.filter(|c| can_bind(home, c)).max_by_key(|c| c.updated_at).map_or(Seat::Project, |c| Seat::Chat(c.id.into()))
}

fn barred(home: Home) -> Option<Unbound> {
    match home {
        Home { elsewhere: true, .. } => Some(Unbound::Elsewhere),
        Home { project: None, .. } => Some(Unbound::Removed),
        _ => None,
    }
}

/// What the pane says of a design no chat beside it may use, `others` being the chats elsewhere that may.
pub(crate) fn unbound(home: Home, others: impl FnOnce() -> bool) -> Option<Unbound> {
    barred(home).or_else(|| (!others()).then_some(Unbound::NoChat))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: Home = Home { project: Some("p-zoes"), elsewhere: false };

    fn chat<'a>(id: &'a str, project: &'a str, updated_at: i64) -> Chat<'a> {
        Chat { id, project: Some(project), here: true, updated_at }
    }

    #[test]
    fn a_chat_may_use_a_design_of_its_own_project_on_its_own_host_and_no_other() {
        let mine = chat("a", "p-zoes", 1);
        assert!(can_bind(HOME, &mine));
        assert!(!can_bind(HOME, &chat("a", "p-home", 1)), "another project");
        assert!(!can_bind(HOME, &Chat { here: false, ..mine }), "another host's chat, though its project has the same id");
        assert!(!can_bind(Home { elsewhere: true, ..HOME }, &mine), "a design of another host");
        assert!(!can_bind(Home { project: None, ..HOME }, &mine), "its project was removed");
        assert!(!can_bind(Home { project: None, ..HOME }, &Chat { project: None, ..mine }), "two unknown projects are not the same one");
    }

    #[test]
    fn a_design_is_from_another_machine_only_when_both_hosts_are_known_and_differ() {
        assert!(elsewhere("h2", Some("h1")));
        for (origin, this) in [("h1", Some("h1")), ("h1", None), ("h1", Some("")), ("", Some("h1")), ("local", Some("h1"))] {
            assert!(!elsewhere(origin, this), "{origin} {this:?}");
        }
    }

    #[test]
    fn a_design_sits_beside_the_chat_on_screen_when_that_chat_may_use_it() {
        let current = chat("a", "p-zoes", 1);
        assert_eq!(seat(HOME, Some(current), [current, chat("b", "p-zoes", 9)].into_iter()), Seat::Current);
    }

    #[test]
    fn else_beside_the_most_recently_updated_chat_that_may_use_it() {
        let chats = [chat("old", "p-zoes", 3), chat("new", "p-zoes", 5), chat("other", "p-home", 9)];
        assert_eq!(seat(HOME, Some(chats[2]), chats.into_iter()), Seat::Chat("new".into()));
        assert_eq!(seat(HOME, None, chats.into_iter()), Seat::Chat("new".into()));
    }

    #[test]
    fn else_alone_in_its_own_project() {
        let other = chat("other", "p-home", 9);
        assert_eq!(seat(HOME, Some(other), [other].into_iter()), Seat::Project);
    }

    #[test]
    fn a_design_no_chat_can_ever_use_stays_where_the_user_is_and_says_why() {
        let current = chat("a", "p-zoes", 1);
        for (home, why) in [(Home { project: None, ..HOME }, Unbound::Removed), (Home { elsewhere: true, ..HOME }, Unbound::Elsewhere)] {
            assert_eq!(seat(home, Some(current), [current].into_iter()), Seat::Alone(why));
            assert_eq!(unbound(home, || true), Some(why));
        }
    }

    #[test]
    fn the_pane_says_there_is_no_chat_only_when_no_other_chat_may_use_the_design() {
        assert_eq!((unbound(HOME, || false), unbound(HOME, || true)), (Some(Unbound::NoChat), None));
    }

    #[test]
    fn each_reason_is_said_with_the_projects_name_when_it_is_known() {
        assert_eq!(Unbound::NoChat.line(Some("zoes")), "No chat in zoes yet");
        assert_eq!(Unbound::Removed.line(Some("zoes")), "zoes was removed from Zoes. You can still edit and export.");
        assert_eq!(Unbound::Removed.line(None), "Its project was removed from Zoes. You can still edit and export.");
        assert_eq!(
            Unbound::Elsewhere.line(Some("zoes")),
            "This design was made on another machine, so chats here can't use it. You can still edit and export."
        );
    }
}
