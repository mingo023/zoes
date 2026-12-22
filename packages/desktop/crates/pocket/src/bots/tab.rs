//! Which page of a bot the paper shows.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Tab {
    #[default]
    Chat,
    /// Every bot's tasks, listed in the bots' place.
    Tasks,
    Manage,
}

impl Tab {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Tab::Chat => "Chat",
            Tab::Tasks => "Tasks",
            Tab::Manage => "Manage",
        }
    }
}
