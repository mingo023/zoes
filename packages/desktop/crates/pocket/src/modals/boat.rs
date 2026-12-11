use super::form::footer;
use crate::boat::{Ask, account_line, size_label};
use crate::desktop::Desktop;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;
use ui::{Segment, Variant};

const KEYS_URL: &str = "https://boat.dev/settings/api-keys";

fn field(label: &str, input: &Entity<InputState>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(ui::field_label(label.to_string()))
        .child(ui::field_box().child(div().flex_1().font_family(MONO).child(Input::new(input).appearance(false).p_0().text_size(px(13.)))))
}

fn note(text: impl Into<SharedString>) -> AnyElement {
    div().text_size(px(13.)).line_height(px(19.)).text_color(TEXT_2).child(text.into()).into_any_element()
}

impl Desktop {
    /// The composer's way to a Boat machine: connect the account, then name, size and make one.
    pub(super) fn boat_view(&mut self, cx: &mut Context<Self>) -> Div {
        let b = &self.fleet.boat;
        let (busy, error, size) = (b.state.busy(), b.state.error.clone(), b.size);
        let account = b.state.account.clone();
        let close = ui::icon_button("boat-close", "x").on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.close_overlay(window, cx)));
        let cancel = ui::large(ui::button("boat-cancel", Variant::Secondary, None, "Cancel"))
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.close_overlay(window, cx)));
        let error = error.map(|e| div().text_size(px(12.5)).text_color(FAILED_TEXT).child(e).into_any_element());
        let mut body = vec![note("Agents run on a cloud machine that sleeps when idle and wakes when you use it. You pay Boat directly.")];
        match account {
            None => body.push(note("Checking your Boat account\u{2026}")),
            Some(a) if !a.connected => {
                let connecting = busy == Some(Ask::Connect);
                let connect = ui::large(ui::button("boat-connect", Variant::Primary, None, if connecting { "Connecting\u{2026}" } else { "Connect" }))
                    .when(connecting, |d| d.opacity(0.5).cursor_default())
                    .when(!connecting, |d| d.on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.boat_connect(cx))));
                let get = div()
                    .id("boat-get-key")
                    .cursor_pointer()
                    .text_color(TEXT_2)
                    .hover(|d| d.text_color(TEXT))
                    .child("Get a key")
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.open_link(KEYS_URL, cx)));
                body.push(field("Boat API key", &self.fleet.boat.key).children(error).into_any_element());
                body.push(footer(get, cancel, connect).into_any_element());
            }
            Some(a) => {
                let making = busy == Some(Ask::Create);
                let create = ui::large(ui::button("boat-create", Variant::Primary, None, if making { "Making\u{2026}" } else { "Make machine" }))
                    .when(making, |d| d.opacity(0.5).cursor_default())
                    .when(!making, |d| d.on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.boat_create(cx))));
                let sizes = agents::boat::SIZES.iter().map(|s| Segment { icon: None, value: *s, label: size_label(s).into(), badge: None }).collect();
                let pick = ui::segmented(sizes, size, false, true, |this: &mut Self, s, cx| this.set_boat_size(s, cx), cx);
                body.push(field("Name", &self.fleet.boat.name).into_any_element());
                body.push(div().flex().flex_col().gap(px(6.)).child(ui::field_label("Size")).child(pick).children(error).into_any_element());
                body.push(footer(account_line(a.plan.as_deref(), a.balance), cancel, create).into_any_element());
            }
        }
        ui::modal("Cloud machine", 460., 96., close, body)
    }
}
