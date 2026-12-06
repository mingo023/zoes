//! Bot Home's Connectors tab: the MCP servers the bot runs with, by name (never their secrets).

use super::BotHomeEvent;
use super::rows::{column, row, section};
use gpui_kit::*;
use theme::*;
use ui::Variant;

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ConnectorsFrame {
    pub bot: String,
    pub names: Vec<String>,
}

impl EventEmitter<BotHomeEvent> for Connectors {}

#[derive(Default)]
pub(crate) struct Connectors {
    frame: ConnectorsFrame,
}

impl Connectors {
    pub(crate) fn set(&mut self, frame: ConnectorsFrame, cx: &mut Context<Self>) {
        if self.frame != frame {
            self.frame = frame;
            crate::region::notify_after_draw(cx);
        }
    }
}

impl Render for Connectors {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let f = &self.frame;
        let rows = f
            .names
            .iter()
            .enumerate()
            .map(|(i, n)| {
                let name = n.clone();
                row(("connector", i), icon("link", 14., TEXT_3).into_any_element(), n, "")
                    .child(
                        ui::link(("connector-remove", i), "Remove")
                            .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| cx.emit(BotHomeEvent::RemoveConnector(name.clone())))),
                    )
                    .into_any_element()
            })
            .collect();
        let empty = format!("No connectors yet. Ask {} in chat to connect what it needs.", f.bot);
        let add = ui::button("connector-add", Variant::Secondary, Some("plus"), "Add connector")
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(BotHomeEvent::AddConnector)));
        column("bot-connectors").child(section("Connectors", f.names.len(), rows, Some(empty))).child(div().px(px(12.)).pt(px(8.)).flex().child(add))
    }
}
