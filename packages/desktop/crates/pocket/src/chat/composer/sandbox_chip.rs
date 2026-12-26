//! The chip of a session on a shared machine, in the machine's place, and its menu: what the machine is, and who else is
//! on it.

use super::{ChatBoxEvent, ComposerState};
use crate::composer::Menu;
use crate::desktop::Desktop;
use crate::sandbox::{Act, price, seats, size_label};
use crate::status;
use agents::Summary;
use agents::hosts::Link;
use agents::sandbox::Machine;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use i18n::{t, tf};
use theme::*;

pub(crate) struct SandboxChip {
    agent: String,
    name: String,
    /// What the menu says of the machine, each fact by its name.
    facts: Vec<(&'static str, String)>,
    /// None while pocketd hasn't said how full it is.
    machine: Option<Machine>,
    paused: bool,
    /// The other sessions on the machine, by agent and title.
    beside: Vec<(String, String)>,
    /// None on an agent that only works beside the session.
    close: Option<Act>,
}

impl Desktop {
    pub(super) fn chat_sandbox_chip(&self, agent: &Summary) -> Option<SandboxChip> {
        let s = self.sandbox_of(&agent.id)?;
        let host = s.host.as_deref()?;
        let state = &self.fleet.sandboxes.state;
        let name = s.machine.clone().unwrap_or_else(|| self.host_name(host));
        let free = state.account.as_ref().is_some_and(|a| a.free);
        let beside = state.beside(s).filter_map(|o| self.agents.get(o.agent.as_deref()?)).map(|a| (a.id.clone(), status::title(a))).collect();
        Some(SandboxChip {
            agent: agent.id.clone(),
            facts: std::iter::once(("Size", size_label(s.vcpus, s.mem_mib))).chain((!free).then(|| ("Price while it runs", price(s.hourly)))).collect(),
            machine: state.machines.named(&name).cloned(),
            name,
            paused: self.fleet.hosts.links.get(host) == Some(&Link::Asleep),
            beside,
            close: (s.agent.as_deref() == Some(agent.id.as_str())).then(|| Act::Close(s.request.clone())),
        })
    }
}

fn fact(name: &'static str, value: impl IntoElement) -> Div {
    div()
        .h(px(26.))
        .px(px(10.))
        .flex()
        .flex_none()
        .items_center()
        .justify_between()
        .text_size(px(12.5))
        .child(div().text_color(TEXT_3).child(t(name)))
        .child(div().text_color(TEXT).child(value))
}

impl ComposerState {
    pub(super) fn sandbox_chip(&self, chip: &SandboxChip, cx: &mut Context<Self>) -> Div {
        let open = self.menu_open(&chip.agent, Menu::Host);
        let agent = chip.agent.clone();
        let glyph = icon(if chip.paused { "moon" } else { "cloud" }, 14., TEXT_3);
        let trigger = ui::popover_trigger(
            ui::menu_chip("chat-sandbox", open).pr(px(10.)).when(!open, |d| d.bg(transparent_black())).child(glyph).child(chip.name.clone()),
            open,
            cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                this.take_input(&agent, window, cx);
                this.draft.toggle(Menu::Host);
                cx.notify();
            }),
        );
        let menu = open.then(|| self.sandbox_menu(chip, cx));
        div().relative().flex_none().child(trigger).children(menu)
    }

    fn sandbox_menu(&self, chip: &SandboxChip, cx: &mut Context<Self>) -> Div {
        let mut rows = vec![ui::menu_label(&tf("{} on Instabox", &[&chip.name])).into_any_element()];
        rows.extend(chip.facts.iter().map(|(name, value)| fact(name, value.clone()).into_any_element()));
        if let Some(m) = &chip.machine {
            let count =
                div().flex().items_center().gap(px(8.)).children(seats::seats(m, false)).child(tf("{} of {}", &[&m.working.to_string(), &m.seats.to_string()]));
            rows.push(fact("Agents working", count).into_any_element());
        }
        if !chip.beside.is_empty() {
            rows.extend([ui::menu_divider().into_any_element(), ui::menu_label(&tf("Also on {}", &[&chip.name])).into_any_element()]);
        }
        rows.extend(chip.beside.iter().enumerate().map(|(i, (agent, title))| {
            let agent = agent.clone();
            ui::menu_pick(("sandbox-beside", i), icon("conversation", 14., TEXT_3), title, false)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.close_menu(cx);
                    cx.emit(ChatBoxEvent::Sandbox(Act::Show(agent.clone())));
                }))
                .into_any_element()
        }));
        if let Some(close) = chip.close.clone() {
            let row = ui::danger_row("sandbox-close", "trash", t("Close session\u{2026}")).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.close_menu(cx);
                cx.emit(ChatBoxEvent::Sandbox(close.clone()));
            }));
            rows.extend([ui::menu_divider().into_any_element(), row.into_any_element()]);
        }
        self.move_popover(rows, cx)
    }
}
