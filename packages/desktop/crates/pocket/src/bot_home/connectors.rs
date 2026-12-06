//! Bot Home's Connectors tab: the MCP servers the bot runs with, by name (never their secrets).

use super::BotHomeEvent;
use super::rows::{column, row, section};
use gpui_kit::*;
use theme::*;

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
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let f = &self.frame;
        let rows = f
            .names
            .iter()
            .enumerate()
            .map(|(i, n)| row(("connector", i), icon("link", 14., TEXT_3).into_any_element(), n, "").into_any_element())
            .collect();
        let empty = format!("No connectors yet. Ask {} in chat to connect what it needs.", f.bot);
        column("bot-connectors").child(section("Connectors", f.names.len(), rows, Some(empty)))
    }
}
