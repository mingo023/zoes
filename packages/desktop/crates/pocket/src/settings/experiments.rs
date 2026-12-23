use super::catalog::Setting;
use super::{Section, Settings};
use crate::desktop::chrome::{HAS_LIGHTS, lights};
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
        super::notifications::show_badge(d, cx);
    })];

/// What of the nav and the page beside it the window shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Split {
    Both,
    Page,
    Nav,
}

fn split(section: Section, searching: bool, left: bool, room: f32) -> Split {
    match (section == Section::Experiments && !searching && room < ROOM, left) {
        (false, _) => Split::Both,
        (true, true) => Split::Nav,
        (true, false) => Split::Page,
    }
}

impl Settings {
    /// What the window shows where the nav leaves the page `room`.
    pub(crate) fn split(&mut self, room: f32, cx: &App) -> Split {
        let split = split(self.section, !self.query(cx).is_empty(), self.left_page, room);
        self.alone = split == Split::Page;
        split
    }

    /// How far in the bar of a page shown without the nav starts.
    pub(super) fn alone_inset(&self) -> f32 {
        lights(HAS_LIGHTS, self.store.appearance.zoom_factor()).max(14.)
    }

    /// Whether the line under the page's title fits whole beside Back to Settings.
    pub(super) fn line_fits(&self, window: &Window) -> bool {
        let Some(line) = self.subtitle(self.section) else { return true };
        let width = |text: SharedString, size: f32, weight: FontWeight| {
            let mut style = window.text_style();
            style.font_weight = weight;
            let run = style.to_run(text.len());
            window.text_system().shape_line(text, px(size), &[run], None).width.as_f32()
        };
        let back = width(t("Back to Settings").into(), 13., FontWeight::MEDIUM) + 14. + 7. + 20.;
        self.alone_inset() + back + 12. + width(line, 12., FontWeight::NORMAL) + 14. <= window.viewport_size().width.as_f32()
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
    use super::{Section, Split, split};

    #[test]
    fn experiments_takes_the_window_where_the_nav_leaves_it_too_little_room() {
        let split = |section, room| split(section, false, false, room);
        assert_eq!([split(Section::Experiments, 88.), split(Section::Experiments, 519.)], [Split::Page; 2]);
        assert_eq!([split(Section::Experiments, 520.), split(Section::Privacy, 88.)], [Split::Both; 2]);
    }

    #[test]
    fn the_nav_takes_the_window_once_the_owner_leaves_the_page_and_shares_it_with_a_search() {
        assert_eq!(split(Section::Experiments, false, true, 88.), Split::Nav);
        assert_eq!(split(Section::Experiments, false, true, 520.), Split::Both);
        assert_eq!([true, false].map(|left| split(Section::Experiments, true, left, 88.)), [Split::Both; 2]);
    }
}
