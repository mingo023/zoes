use super::Desktop;
use super::chrome::Screen;
use crate::actions::OpenSettings;
use agents::Agents;
use gpui_kit::*;

/// A page the sidebar, the rail and the palette all go to.
pub(crate) struct Page {
    pub screen: Screen,
    pub name: &'static str,
    /// The id of its rail button, kept when the page is renamed.
    pub nav: &'static str,
    /// The palette entry and the shortcut table's label.
    pub title: &'static str,
    /// The action a shortcut binds to go there.
    pub action: &'static str,
    pub icon: &'static str,
    offered: fn(&Agents) -> bool,
}

/// Declares each page's action, its entry in `PAGES` and the listener the action goes through, so a page is one line.
macro_rules! page_list {
    ($($action:ident => $screen:ident, $key:literal, $name:literal, $title:literal, $icon:literal, $offered:expr;)*) => {
        actions!(desktop, [$($action),*]);

        /// In the order the sidebar, the rail and the palette list them.
        const PAGES: [Page; [$(stringify!($action)),*].len()] = [$(Page { screen: Screen::$screen, name: $name, nav: concat!("nav-", $key), title: $title, action: stringify!($action), icon: $icon, offered: $offered }),*];

        /// The action that goes to `screen`, for the palette to show its shortcut.
        pub(crate) fn action_to(screen: Screen) -> Option<Box<dyn Action>> {
            $(if screen == Screen::$screen { return Some(Box::new($action)); })*
            None
        }

        /// `root` taking each page's action, as a shortcut sends it.
        pub(crate) fn on_actions<E: InteractiveElement>(root: E, cx: &mut Context<Desktop>) -> E {
            root$(.on_action(cx.listener(|this, _: &$action, window, cx| this.go_to_screen(Screen::$screen, window, cx))))*
        }
    };
}

page_list! {
    OpenActivity => Activity, "activity", "Activity", "Go to Activity", "radar", |_| true;
    OpenBoard => Board, "board", "Board", "Go to Board", "blocks", Agents::board_offered;
    OpenAutomations => Automations, "automations", "Automations", "Go to Automations", "bolt", Agents::automations_offered;
    OpenBots => Bots, "bots", "Bots", "Go to Bots", "bot", Agents::bots_v2_offered;
    OpenDesign => Design, "design", "Designs", "Go to Designs", "pen-tool", Agents::design_offered;
}

/// The page an action named `action` goes to.
pub(crate) fn by_action(action: &str) -> Option<&'static Page> {
    PAGES.iter().find(|p| p.action == action)
}

/// The id of the rail button that goes to `screen`.
pub(crate) fn nav_id(screen: Screen) -> &'static str {
    PAGES.iter().find(|p| p.screen == screen).map_or("nav-page", |p| p.nav)
}

/// The pages pocketd runs what they need for.
pub(crate) fn offered(agents: &Agents) -> impl Iterator<Item = &'static Page> + '_ {
    PAGES.iter().filter(|p| (p.offered)(agents))
}

impl Desktop {
    /// Goes to `screen`, as its nav row, rail button or palette entry does.
    pub(crate) fn go_to_screen(&mut self, screen: Screen, window: &mut Window, cx: &mut Context<Self>) {
        match screen {
            Screen::Activity => self.open_activity(window, cx),
            Screen::Board => self.open_board(window, cx),
            Screen::Automations => self.open_automations(window, cx),
            Screen::Bots => self.open_bots(window, cx),
            Screen::Design => self.resume_design(window, cx),
            Screen::Settings => self.open_settings(&OpenSettings, window, cx),
            Screen::Sessions => {
                self.screen = Screen::Sessions;
                cx.notify();
            }
        }
    }

    /// A rail button: goes to its page, or back to the sessions from it.
    pub(crate) fn toggle_screen(&mut self, screen: Screen, window: &mut Window, cx: &mut Context<Self>) {
        if self.screen != screen {
            return self.go_to_screen(screen, window, cx);
        }
        match screen {
            Screen::Board => self.leave_board(window, cx),
            Screen::Activity => self.leave_activity(cx),
            Screen::Design => self.toggle_design(window, cx),
            Screen::Sessions | Screen::Automations | Screen::Bots | Screen::Settings => self.go_to_screen(Screen::Sessions, window, cx),
        }
    }

    /// The page on screen's body; `None` for the sessions and Settings, which draw their own.
    pub(crate) fn screen_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        match self.screen {
            Screen::Activity => Some(self.activity_page(cx)),
            Screen::Automations => Some(self.automations_page(cx)),
            Screen::Board => Some(self.board_page(window, cx)),
            Screen::Bots => Some(self.bots_page(window, cx)),
            Screen::Design => Some(self.design_page(window, cx)),
            Screen::Sessions | Screen::Settings => None,
        }
    }

    /// Esc on the page on screen; false when the page has no use for it.
    pub(crate) fn escape_screen(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match self.screen {
            Screen::Settings => self.escape_settings(window, cx),
            Screen::Activity => self.escape_activity(window, cx),
            Screen::Automations => self.escape_automations(cx),
            Screen::Board => self.escape_board(window, cx),
            Screen::Bots => self.escape_bots(cx),
            Screen::Design => self.escape_design(window, cx),
            Screen::Sessions => return false,
        }
        true
    }

    /// The keys the page on screen takes; false when it leaves `key` alone.
    pub(crate) fn screen_key(&mut self, key: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match self.screen {
            Screen::Board => self.board_key(key, window, cx),
            Screen::Activity => self.activity_key(key, window, cx),
            Screen::Design => self.design_key(key, window, cx),
            Screen::Sessions | Screen::Automations | Screen::Bots | Screen::Settings => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{PAGES, by_action, nav_id, offered};
    use crate::desktop::chrome::Screen;
    use agents::{Agents, Event};

    fn screens(agents: &Agents) -> Vec<Screen> {
        offered(agents).map(|p| p.screen).collect()
    }

    #[test]
    fn board_automations_and_bots_show_only_once_pocketd_runs_them() {
        assert_eq!(screens(&Agents::default()), [Screen::Activity]);
        let mut a = Agents::default();
        a.apply(Event::Connected { scopes: vec![], caps: vec!["board.v1".into(), "automations.v1".into()], version: String::new() });
        assert_eq!(screens(&a), [Screen::Activity, Screen::Board, Screen::Automations]);
        a.apply(Event::Connected { scopes: vec![], caps: vec!["board.v1".into(), "automations.v1".into(), "bots.v2".into()], version: String::new() });
        assert_eq!(screens(&a), [Screen::Activity, Screen::Board, Screen::Automations]);
        a.bots_enabled = true;
        assert_eq!(screens(&a), [Screen::Activity, Screen::Board, Screen::Automations, Screen::Bots]);
    }

    #[test]
    fn a_pages_action_names_it_in_the_shortcut_table() {
        assert_eq!(by_action("OpenBoard").map(|p| p.title), Some("Go to Board"));
        assert_eq!(by_action("OpenDesign").map(|p| p.title), Some("Go to Designs"));
        assert!(by_action("OpenSettings").is_none());
    }

    #[test]
    fn a_page_can_be_renamed_and_keep_its_rail_buttons_id() {
        let rail: Vec<_> = PAGES.iter().map(|p| (p.name, nav_id(p.screen))).collect();
        let kept = [("Activity", "nav-activity"), ("Board", "nav-board"), ("Automations", "nav-automations"), ("Bots", "nav-bots"), ("Designs", "nav-design")];
        assert_eq!(rail, kept);
    }
}
