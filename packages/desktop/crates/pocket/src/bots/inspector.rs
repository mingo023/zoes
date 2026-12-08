//! The inspector beside a bot's chat: which view it shows, whether it is open, whether it sits beside the chat or over
//! it.

/// Below this window width the inspector covers the chat instead of narrowing it.
const SIDE_BY_SIDE: f32 = 1200.;
pub(crate) const WIDTH: f32 = 360.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum View {
    /// The panel's root: the bot's face and name and a row per page below.
    #[default]
    Settings,
    Activity,
    Memory,
    Wakes,
    /// SOUL.md, the bot's instructions.
    Soul,
    Skills,
}

impl View {
    pub(crate) fn name(self) -> &'static str {
        match self {
            View::Settings => "Settings",
            View::Activity => "Activity",
            View::Memory => "Memory",
            View::Wakes => "Wakes",
            View::Soul => "Instructions",
            View::Skills => "Skills",
        }
    }

    /// The pages that read and write the bot's files through the soul view.
    fn owns_files(self) -> bool {
        matches!(self, View::Soul | View::Skills)
    }

    /// Whether the panel's header shows a back arrow: every page but the root.
    pub(crate) fn has_back(self) -> bool {
        self != View::Settings
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Inspector {
    pub(crate) view: View,
    pub(crate) open: bool,
}

impl Inspector {
    pub(crate) fn shows_soul(&self) -> bool {
        self.open && self.view.owns_files()
    }

    pub(crate) fn toggle(&mut self) {
        self.open = !self.open;
    }

    pub(crate) fn show(&mut self, view: View) {
        (self.open, self.view) = (true, view);
    }

    /// A page's back arrow: the root again.
    pub(crate) fn back(&mut self) {
        self.view = View::Settings;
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
        i.show(View::Soul);
        assert!(i.shows_soul());
        i.show(View::Wakes);
        assert!(!i.shows_soul());
    }

    #[test]
    fn the_toggle_closes_the_panel_and_reopens_it_on_the_page_it_showed() {
        let mut i = Inspector::default();
        i.show(View::Wakes);
        i.toggle();
        assert!(!i.open);
        i.toggle();
        assert!(i.shows(View::Wakes));
        i.show(View::Soul);
        i.show(View::Soul);
        assert!(i.shows(View::Soul));
    }

    #[test]
    fn the_panel_opens_on_settings_and_back_returns_there() {
        let mut i = Inspector::default();
        i.toggle();
        assert!(i.shows(View::Settings));
        i.show(View::Memory);
        i.back();
        assert!(i.shows(View::Settings));
    }

    #[test]
    fn both_file_pages_count_as_showing_the_soul_so_moving_between_them_keeps_the_editor() {
        let mut i = Inspector::default();
        i.show(View::Soul);
        assert!(i.shows_soul());
        i.show(View::Skills);
        assert!(i.shows_soul());
        i.back();
        assert!(!i.shows_soul());
    }

    #[test]
    fn only_the_root_has_no_back_arrow_and_each_page_names_itself() {
        assert!(!View::Settings.has_back());
        for v in [View::Activity, View::Memory, View::Wakes, View::Soul, View::Skills] {
            assert!(v.has_back());
        }
        assert_eq!(View::Soul.name(), "Instructions");
        assert_eq!(View::Skills.name(), "Skills");
    }

    #[test]
    fn the_inspector_sits_beside_the_chat_from_1200_points_and_covers_it_below() {
        assert!(overlays(900.));
        assert!(!overlays(1200.));
    }
}
