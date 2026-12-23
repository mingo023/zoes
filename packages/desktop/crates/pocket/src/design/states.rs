use super::{Design, DesignEvent};
use crate::board::parts::bar_button;
use agents::design::Load;
use gpui_kit::*;
use theme::*;

/// The page with nothing on it yet: what it is, why, and what to do about it.
pub(super) fn empty_state(mark: impl IntoElement, title: &str, line: Option<&str>, action: Option<Stateful<Div>>) -> Div {
    let words = || div().max_w(px(360.)).text_center();
    div()
        .flex_1()
        .pt(px(56.))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(8.))
        .child(div().size(px(40.)).rounded(px(20.)).bg(FILL_2).flex().flex_none().items_center().justify_center().child(mark))
        .child(words().text_size(px(15.)).line_height(px(21.)).font_weight(FontWeight::SEMIBOLD).child(title.to_string()))
        .children(line.map(|line| words().text_size(px(13.)).line_height(px(18.)).text_color(TEXT_3).child(line.to_string())))
        .children(action.map(|b| div().mt(px(6.)).child(b)))
}

impl Design {
    /// What stands in for the library before there is one to show: not offered, loading, or a first read that failed.
    pub(super) fn state_in_place_of_library(&self, cx: &mut Context<Self>) -> Option<Div> {
        if !self.offered {
            let line = "This Mac's Zoes daemon doesn't keep a library yet. Update it to use Designs.";
            return Some(empty_state(icon("pen-tool", 16., TEXT_2), "Designs aren't available", Some(line), None));
        }
        match &self.load {
            Load::Ready => None,
            Load::Idle | Load::Loading if !self.online => {
                Some(empty_state(icon("cloud", 16., TEXT_2), "Offline", Some("Designs load once Zoes reconnects to its daemon."), None))
            }
            Load::Idle | Load::Loading => {
                let mark = ui::own_view("design-loading", || spinner("design-loading-turn", 16., TEXT_3).into_any_element());
                Some(empty_state(mark, "Loading designs…", None, None))
            }
            Load::Failed(why) => {
                let again = bar_button("design-retry", ui::Variant::Secondary, None, "Try again")
                    .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(DesignEvent::Refresh)));
                let why = (!why.is_empty()).then_some(why.as_str());
                Some(empty_state(icon("circle-x", 16., TEXT_2), "Couldn't load your designs", why, Some(again)))
            }
        }
    }

    /// A line over the library while what it shows may be behind pocketd: the link is down, or a refresh failed.
    pub(super) fn stale_banner(&self, cx: &mut Context<Self>) -> Option<Div> {
        if !self.stale || !matches!(self.load, Load::Ready) {
            return None;
        }
        let line = if self.online { "Couldn't refresh. Showing the last designs we have." } else { "Offline. Showing the last designs we have." };
        Some(
            div()
                .flex_none()
                .mx(px(self.inset()))
                .mt(px(8.))
                .h(px(30.))
                .px(px(12.))
                .flex()
                .items_center()
                .gap(px(8.))
                .rounded(px(8.))
                .bg(FILL_2)
                .text_size(px(12.5))
                .text_color(TEXT_2)
                .child(icon("cloud", 13., TEXT_3))
                .child(div().flex_1().child(line))
                .children(self.online.then(|| {
                    bar_button("design-stale-retry", ui::Variant::Ghost, None, "Retry")
                        .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(DesignEvent::Refresh)))
                })),
        )
    }
}
