use super::catalog::Setting;
use super::{Section, Settings};
use gpui_kit::*;
use i18n::t;
use ui::Variant;

/// The least room Experiments takes beside the nav; with less it takes the whole window.
const ROOM: f32 = 520.;

pub(super) const ROWS: &[Setting] = &[Setting::switch("enable-bots", "Agents", "Bots", |s| s.bots.enabled, |s, on| s.bots.enabled = on)
    .hint("Chat with bots, give them tasks and review their work. Hiding Bots here doesn't stop queues or schedules. Pause a bot to stop new work.")
    .effect(|d, cx| {
        d.agents.bots_enabled = d.store.bots.enabled;
        d.automations_changed(cx);
    })];

fn takes_window(section: Section, searching: bool, left: bool, room: f32) -> bool {
    section == Section::Experiments && !searching && !left && room < ROOM
}

impl Settings {
    /// Whether the page is shown without the nav, which would leave it `room`.
    pub(crate) fn alone(&mut self, room: f32, cx: &App) -> bool {
        self.alone = takes_window(self.section, !self.query(cx).is_empty(), self.left_page, room);
        self.alone
    }

    pub(super) fn page_back(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let back = ui::button("settings-page-back", Variant::Ghost, Some("arrow-left"), t("Back to Settings"));
        super::focus_ring(back.flex_none().h(px(28.)).px(px(10.)).rounded(px(14.)).tab_index(0))
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| _ = this.leave_page(window, cx)))
    }

    /// Goes from a page shown without the nav back to its place there; false when the nav is shown.
    pub(crate) fn leave_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.alone {
            return false;
        }
        self.left_page = true;
        let at = Section::ALL.iter().position(|s| *s == self.section).unwrap_or(0);
        window.focus(&self.nav_focus[at], cx);
        cx.notify();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{Section, takes_window};

    #[test]
    fn experiments_takes_the_window_where_the_nav_leaves_it_too_little_room() {
        let alone = |section, room| takes_window(section, false, false, room);
        assert!(alone(Section::Experiments, 88.) && alone(Section::Experiments, 519.));
        assert!(!alone(Section::Experiments, 520.) && !alone(Section::Privacy, 88.));
    }

    #[test]
    fn the_nav_comes_back_for_a_search_and_once_the_owner_leaves_the_page() {
        assert!(!takes_window(Section::Experiments, true, false, 88.));
        assert!(!takes_window(Section::Experiments, false, true, 88.));
    }
}
