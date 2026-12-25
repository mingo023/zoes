//! The chip of a session in a sandbox, in the machine's place, and its menu: what the machine is, and pausing or deleting it.

use super::{ChatBoxEvent, ComposerState};
use crate::chat::working::format_elapsed;
use crate::composer::Menu;
use crate::desktop::Desktop;
use crate::sandbox::{Act, price, size_label};
use agents::Summary;
use agents::hosts::Link;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;

pub(crate) struct SandboxChip {
    agent: String,
    /// What the menu says of the machine, each fact by its name.
    facts: Vec<(&'static str, String)>,
    paused: bool,
    turn: Act,
    delete: Act,
}

impl Desktop {
    pub(super) fn chat_sandbox_chip(&self, agent: &Summary) -> Option<SandboxChip> {
        let s = self.sandbox_of(&agent.id)?;
        let host = s.host.clone()?;
        let paused = self.fleet.hosts.links.get(&host) == Some(&Link::Asleep);
        let ran = match s.since {
            _ if paused => i18n::t("Paused").to_string(),
            Some(at) => format_elapsed((crate::util::now_ms() - at) / 1000),
            None => i18n::t("Just started").to_string(),
        };
        let free = self.fleet.sandboxes.state.account.as_ref().is_some_and(|a| a.free);
        Some(SandboxChip {
            agent: agent.id.clone(),
            facts: [("Size", size_label(s.vcpus, s.mem_mib)), ("On for", ran)].into_iter().chain((!free).then(|| ("Price", price(s.hourly)))).collect(),
            paused,
            turn: if paused { Act::Wake(host) } else { Act::Sleep(host) },
            delete: Act::Delete(s.request.clone()),
        })
    }
}

impl ComposerState {
    pub(super) fn sandbox_chip(&self, chip: &SandboxChip, cx: &mut Context<Self>) -> Div {
        let open = self.menu_open(&chip.agent, Menu::Host);
        let agent = chip.agent.clone();
        let glyph = icon(if chip.paused { "moon" } else { "package" }, 14., TEXT_3);
        let trigger = ui::popover_trigger(
            ui::menu_chip("chat-sandbox", open).pr(px(10.)).when(!open, |d| d.bg(transparent_black())).child(glyph).child(i18n::t("Instabox sandbox")),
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
        let facts = chip.facts.iter().map(|(name, value)| {
            div()
                .h(px(28.))
                .px(px(10.))
                .flex()
                .items_center()
                .justify_between()
                .text_size(px(12.5))
                .child(div().text_color(TEXT_3).child(i18n::t(name)))
                .child(div().text_color(TEXT_2).child(value.clone()))
        });
        let press = |act: &Act| {
            let act = act.clone();
            cx.listener(move |this: &mut Self, _: &ClickEvent, _, cx| {
                this.close_menu(cx);
                cx.emit(ChatBoxEvent::Sandbox(act.clone()));
            })
        };
        let (glyph, label) = if chip.paused { ("bolt", "Wake now") } else { ("moon", "Pause now") };
        let rows: Vec<AnyElement> = std::iter::once(ui::menu_label("Instabox sandbox").into_any_element())
            .chain(facts.map(IntoElement::into_any_element))
            .chain([
                ui::menu_divider().into_any_element(),
                ui::menu_row("sandbox-turn", glyph, label, None).on_click(press(&chip.turn)).into_any_element(),
                ui::menu_divider().into_any_element(),
                ui::danger_row("sandbox-delete", "trash", "Delete sandbox\u{2026}").on_click(press(&chip.delete)).into_any_element(),
            ])
            .collect();
        self.move_popover(rows, cx)
    }
}
