//! Settings › Machines' Boat row: connecting a Boat account with its API key, and making cloud machines on it.

use super::catalog::Setting;
use super::dropdown::{dropdown, picks};
use super::machines::{self, small};
use super::{HostsAct, Settings, SettingsEvent, action, row};
use crate::boat::Ask;
use gpui_kit::*;
use theme::*;

/// Where a Boat API key is made.
const KEYS_URL: &str = "https://boat.dev/settings/api-keys";

/// What the size menu calls each of Boat's sizes; the bigger two need a bigger plan.
fn size_label(size: &str) -> &'static str {
    match size {
        "small" => "Small",
        "large" => "Large",
        "xlarge" => "X-Large",
        _ => "Standard",
    }
}

/// "plan_20 · $14.80 left", or what of it Boat said.
pub(super) fn account_line(plan: Option<&str>, balance: Option<f64>) -> String {
    match (plan, balance) {
        (Some(plan), Some(b)) => format!("Connected \u{b7} {plan} \u{b7} ${b:.2} left"),
        (Some(plan), None) => format!("Connected \u{b7} {plan}"),
        (None, Some(b)) => format!("Connected \u{b7} ${b:.2} left"),
        (None, None) => "Connected".into(),
    }
}

impl Settings {
    /// The Boat row on its own card, as the Machines page shows it under the table.
    pub(super) fn boat_panel(&mut self, cx: &mut Context<Self>) -> Div {
        let setting = super::ssh_hosts::ROWS.iter().find(|s| s.id == "boat").expect("the Boat row is in the Machines rows");
        div().rounded(px(16.)).bg(SURFACE).shadow(vec![ui::ring(HAIRLINE, 1.).inset()]).child(self.boat_row(setting, cx))
    }

    pub(super) fn boat_row(&mut self, setting: &'static Setting, cx: &mut Context<Self>) -> Div {
        let Some(side) = &self.side.boat else {
            return row(setting.label, Some("Update Zoes\u{2019}s background service to make Boat machines"), div());
        };
        let (key, name, size, busy, error) = (side.key.clone(), side.name.clone(), side.size, side.busy, side.error.clone());
        let error = error.map(|e| machines::form_error("boat-error", e));
        let account = side.account.clone();
        let Some(account) = account else {
            return row(setting.label, setting.hint, error.unwrap_or_else(|| div().text_size(px(12.)).text_color(TEXT_3).child("Checking\u{2026}")));
        };
        let fields = |field: Div, buttons: Vec<Stateful<Div>>| {
            div().flex().flex_col().items_end().gap(px(6.)).child(div().flex().items_center().gap(px(8.)).child(field).children(buttons)).children(error)
        };
        if !account.connected {
            let focused = self.has_focus(&key, cx);
            let connect = match busy {
                Some(Ask::Connect) => small("boat-connect", ui::Variant::Primary, "Connecting\u{2026}").text_color(TEXT_4).cursor_default(),
                _ => small("boat-connect", ui::Variant::Primary, "Connect")
                    .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(SettingsEvent::Hosts(HostsAct::BoatConnect)))),
            };
            let get = small("boat-get-key", ui::Variant::Ghost, "Get a key")
                .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(SettingsEvent::OpenUrl(KEYS_URL.into()))));
            let field = div().w(px(220.)).child(machines::input(&key, true, focused));
            return row(setting.label, setting.hint, fields(field, vec![get, connect]));
        }
        let focused = self.has_focus(&name, cx);
        let create = match busy {
            Some(Ask::Create) => small("boat-create", ui::Variant::Primary, "Making\u{2026}").text_color(TEXT_4).cursor_default(),
            _ => small("boat-create", ui::Variant::Primary, "New machine")
                .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(SettingsEvent::Hosts(HostsAct::BoatCreate)))),
        };
        let disconnect = small("boat-disconnect", ui::Variant::Ghost, "Disconnect")
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(SettingsEvent::Hosts(HostsAct::BoatDisconnect))));
        let field = div().w(px(160.)).child(machines::input(&name, false, focused));
        let trigger = action("boat-size", "").child(size_label(size)).gap(px(6.)).child(icon("chevron-down", 12., TEXT_3));
        let sizes = || picks(agents::boat::SIZES.iter().map(|s| (s.to_string(), size_label(s).to_string())).collect());
        let pick = dropdown("boat-size", trigger, size, sizes, size, self, |_, v, cx| cx.emit(SettingsEvent::Hosts(HostsAct::BoatSize(v))), cx);
        let line = account_line(account.plan.as_deref(), account.balance);
        let field = div().flex().items_center().gap(px(8.)).child(field).child(pick);
        row(setting.label, Some(line.as_str()), fields(field, vec![disconnect, create]))
    }
}

#[cfg(test)]
mod tests {
    use super::account_line;

    #[test]
    fn the_account_line_says_what_boat_told() {
        assert_eq!(account_line(Some("plan_20"), Some(14.8)), "Connected \u{b7} plan_20 \u{b7} $14.80 left");
        assert_eq!(account_line(Some("plan_20"), None), "Connected \u{b7} plan_20");
        assert_eq!(account_line(None, None), "Connected");
    }
}
