//! The inspector beside a bot's chat: which view it shows, whether it is open, whether it sits beside the chat or over
//! it, and what an empty view says.

/// Below this window width the inspector covers the chat instead of narrowing it.
const SIDE_BY_SIDE: f32 = 1200.;
pub(crate) const WIDTH: f32 = 320.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum View {
    Activity,
    Memory,
    Wakes,
    #[default]
    Soul,
}

impl View {
    pub(crate) const ALL: [(View, &'static str); 4] =
        [(View::Activity, "activity"), (View::Memory, "memory-stick"), (View::Wakes, "clock"), (View::Soul, "sparkle")];

    pub(crate) fn name(self) -> &'static str {
        match self {
            View::Activity => "Activity",
            View::Memory => "Memory",
            View::Wakes => "Wakes",
            View::Soul => "Soul & skills",
        }
    }

    /// What the view says while it has nothing to list; Soul & skills always has the soul.
    pub(crate) fn empty(self, bot: &str) -> Option<(&'static str, String)> {
        match self {
            View::Activity => Some(("Nothing yet", format!("{bot}'s runs, the tickets it files, handoffs and memory changes show up here."))),
            View::Memory => {
                Some(("No memories yet", format!("{bot} saves facts as it works: what you tell it in chat, and what it learns on runs and from its tickets.")))
            }
            View::Wakes => Some(("No wakes", format!("{bot} only runs when you write to it. Add a schedule, a webhook, a bot, or its own tickets as a wake."))),
            View::Soul => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Inspector {
    pub(crate) view: View,
    pub(crate) open: bool,
}

impl Inspector {
    /// A title-bar view button: shows its view, or closes the inspector when it already shows.
    pub(crate) fn press(&mut self, view: View) {
        self.open = !(self.open && self.view == view);
        self.view = view;
    }

    pub(crate) fn shows_soul(&self) -> bool {
        self.open && self.view == View::Soul
    }

    pub(crate) fn toggle(&mut self) {
        self.open = !self.open;
    }

    pub(crate) fn show(&mut self, view: View) {
        (self.open, self.view) = (true, view);
    }

    pub(crate) fn shows(&self, view: View) -> bool {
        self.open && self.view == view
    }
}

pub(crate) fn overlays(width: f32) -> bool {
    width < SIDE_BY_SIDE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_open_inspector_on_soul_and_skills_shows_the_soul() {
        let mut i = Inspector { view: View::Soul, open: false };
        assert!(!i.shows_soul());
        i.press(View::Soul);
        assert!(i.shows_soul());
        i.press(View::Wakes);
        assert!(!i.shows_soul());
    }

    #[test]
    fn a_view_button_opens_its_view_and_pressing_it_again_closes_the_inspector() {
        let mut i = Inspector::default();
        i.press(View::Memory);
        assert!(i.shows(View::Memory));
        i.press(View::Wakes);
        assert!(i.shows(View::Wakes));
        i.press(View::Wakes);
        assert!(!i.open);
        i.toggle();
        assert!(i.shows(View::Wakes));
        i.show(View::Soul);
        i.show(View::Soul);
        assert!(i.shows(View::Soul));
    }

    #[test]
    fn the_inspector_sits_beside_the_chat_from_1200_points_and_covers_it_below() {
        assert!(overlays(900.));
        assert!(!overlays(1200.));
    }

    #[test]
    fn every_view_but_soul_and_skills_names_the_bot_while_empty() {
        assert_eq!(View::Wakes.empty("CI Watch").map(|(t, _)| t), Some("No wakes"));
        assert!(View::Activity.empty("CI Watch").is_some_and(|(_, b)| b.starts_with("CI Watch's runs")));
        assert_eq!(View::Soul.empty("CI Watch"), None);
    }
}
