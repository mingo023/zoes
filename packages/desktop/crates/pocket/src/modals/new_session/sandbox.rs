//! Running the new session in a sandbox: the switch beside the machine, its menu, and what still stands in the way.

use super::picker::Picker;
use super::side::Side;
use super::{NewForm, NewFormEvent, Source};
use crate::composer::well::quiet;
use crate::desktop::Desktop;
use crate::modals::new_session::machine::{button, note};
use crate::sandbox::{Blocker, blocker, login_name, price, size_label};
use agents::sandbox::{Account, Login};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;

pub(crate) struct SandboxSide {
    pub(crate) on: bool,
    pub(crate) account: Option<Account>,
    /// Why the session can't start in one, while it is on.
    pub(crate) blocker: Option<Blocker>,
}

/// The line under the composer: what the sandbox will be, or what it still needs, with whether Settings fixes that.
fn line(side: &SandboxSide, agent: &str) -> (String, Option<&'static str>) {
    let names = |logins: &[Login]| logins.iter().map(|l| login_name(*l)).collect::<Vec<_>>().join(" and ");
    match &side.blocker {
        None => {
            let size = side.account.as_ref().and_then(Account::size).map(|s| size_label(s.vcpus, s.mem_mib)).unwrap_or_default();
            (i18n::tf("{}. Pauses after 10 idle minutes, deleted after 12 idle hours.", &[&size]), None)
        }
        Some(Blocker::Checking) => (i18n::t("Checking your Instabox account\u{2026}").into(), None),
        Some(Blocker::Connect) => (i18n::t("Sandboxes aren\u{2019}t set up yet.").into(), Some("Set up in Settings")),
        Some(Blocker::SignIn(logins)) => (i18n::tf("Instabox still needs you to sign in to {}.", &[&names(logins)]), Some("Finish in Settings")),
        Some(Blocker::Agent) => (i18n::tf("{} can\u{2019}t run in a sandbox yet. Pick Claude Code or Codex.", &[agent]), None),
        Some(Blocker::Project) => (i18n::tf("Pick a project on {} to run in a sandbox.", &[i18n::t(channel::this_machine!())]), None),
        Some(Blocker::Attachments) => (i18n::t("Files can\u{2019}t be attached to a sandbox session yet.").into(), None),
    }
}

impl Desktop {
    pub(super) fn new_sandbox_side(&self, cx: &App) -> Option<SandboxSide> {
        let f = self.new_form.read(cx);
        if !self.agents.sandboxes_offered() || f.here.is_some() || !f.tickets.is_empty() {
            return None;
        }
        let account = self.fleet.sandboxes.state.account.clone();
        let on = f.draft.sandbox;
        let here = !f.draft.scratch && f.draft.repo.as_deref().is_some_and(|r| hosts::split(r).0.is_none());
        let attached = f.composer.read(cx).draft.has_attachments();
        let blocker = on.then(|| blocker(account.as_ref(), &self.new_form_pick(cx).provider, here, attached)).flatten();
        Some(SandboxSide { on, account, blocker })
    }
}

impl NewForm {
    /// Turns the session to a sandbox, always on a branch of a project on This Mac.
    fn in_sandbox(&mut self, on: bool, cx: &mut Context<Self>) {
        (self.draft.sandbox, self.draft.picker) = (on, None);
        if on {
            if matches!(self.draft.source, Source::Pr(_)) {
                self.draft.unlink_pr();
            }
            if !self.machine.is_empty() {
                cx.emit(NewFormEvent::Machine(String::new()));
            }
        }
        self.composer.update(cx, |c, cx| c.shut_menu(cx));
        cx.notify();
    }

    /// A Board ticket's session never goes to a sandbox.
    pub(crate) fn run_here(&mut self) {
        self.draft.sandbox = false;
    }

    /// In a sandbox on `branch`, as one that went before was.
    pub(crate) fn in_sandbox_on(&mut self, branch: Option<String>, cx: &mut Context<Self>) {
        self.in_sandbox(true, cx);
        if let Some(branch) = branch {
            self.draft.open_branch(branch);
        }
    }

    /// This Mac or a sandbox; the half that is on opens its menu.
    pub(super) fn run_switch(&self, side: &Side, sandbox: &SandboxSide, cx: &mut Context<Self>) -> Div {
        let open = |p: Picker| self.draft.picker == Some(p);
        let half = |id: &'static str, lead: Svg, label: String, on: bool, open: bool| {
            quiet(ui::menu_chip(id, false), false)
                .h(px(24.))
                .px(px(10.))
                .rounded(px(6.))
                .text_size(px(12.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if on { TEXT } else { TEXT_2 })
                .when(on, |d| d.bg(if open { FILL_4 } else { FILL_3 }))
                .child(lead)
                .child(label)
                .when(on, |d| d.child(icon("chevron-down", 10., TEXT_4)))
        };
        let m = &side.machine;
        let here = half("form-machine", m.lead(13.), m.name.clone(), !sandbox.on, open(Picker::Machine));
        let cloud =
            half("form-sandbox", icon("package", 13., if sandbox.on { TEXT } else { TEXT_2 }), i18n::t("Sandbox").into(), sandbox.on, open(Picker::Sandbox));
        let (here, cloud) = if sandbox.on {
            let menu = cx.listener(|this, _: &MouseDownEvent, _, cx| this.toggle_picker(Picker::Sandbox, cx));
            (here.on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.in_sandbox(false, cx))), ui::popover_trigger(cloud, open(Picker::Sandbox), menu))
        } else {
            let menu = cx.listener(|this, _: &MouseDownEvent, _, cx| this.toggle_picker(Picker::Machine, cx));
            (ui::popover_trigger(here, open(Picker::Machine), menu), cloud.on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.in_sandbox(true, cx))))
        };
        let menu = match self.draft.picker {
            Some(Picker::Machine) => Some(self.machine_drop(side, cx)),
            Some(Picker::Sandbox) => Some(self.sandbox_drop(sandbox, cx)),
            _ => None,
        };
        div().relative().child(div().p(px(2.)).flex().flex_none().rounded(px(8.)).bg(FILL_1).child(here).child(cloud)).children(menu)
    }

    pub(super) fn sandbox_menu_rows(&self, sandbox: &SandboxSide, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let connected = sandbox.account.as_ref().filter(|a| a.connected);
        let sizes = connected.filter(|a| !a.free).map(|a| a.sizes.clone()).unwrap_or_default();
        let sizes = sizes.into_iter().enumerate().map(|(i, s)| {
            ui::pick_row(("sandbox-size", i), s.chosen, Some(icon("package", 13., TEXT_3)), div().child(size_label(s.vcpus, s.mem_mib)), Some(price(s.hourly)))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.draft.picker = None;
                    cx.emit(NewFormEvent::SandboxSize { vcpus: s.vcpus, mem_mib: s.mem_mib });
                    cx.notify();
                }))
                .into_any_element()
        });
        let settings = ui::menu_pick("sandbox-settings", icon("sliders", 14., TEXT_3), i18n::t("Sandbox settings\u{2026}"), false).on_click(cx.listener(
            |this, _: &ClickEvent, _, cx| {
                this.draft.picker = None;
                cx.emit(NewFormEvent::SandboxSettings);
            },
        ));
        let mut rows = vec![ui::menu_label("Instabox").into_any_element()];
        rows.extend(sizes);
        if rows.len() > 1 {
            rows.push(ui::menu_divider().into_any_element());
        }
        rows.push(settings.into_any_element());
        rows
    }

    pub(super) fn sandbox_line(&self, side: &Side, sandbox: &SandboxSide, cx: &mut Context<Self>) -> Div {
        let (text, fix) = line(sandbox, provider_name(&side.agent));
        let lead = match sandbox.blocker {
            Some(Blocker::Checking) => spinner("form-sandbox-check", 13., TEXT_3).into_any_element(),
            _ => icon("package", 15., TEXT_3).into_any_element(),
        };
        note(lead, text, false).children(fix.map(|label| {
            button("form-sandbox-settings", None, i18n::t(label).into(), true)
                .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(NewFormEvent::SandboxSettings)))
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::{SandboxSide, line};
    use crate::sandbox::Blocker;
    use agents::sandbox::{Account, Login, Size};

    #[test]
    fn the_line_says_what_the_sandbox_is_or_what_settings_still_needs() {
        let size = Size { vcpus: 4, mem_mib: 8192, hourly: 0.034, chosen: true };
        let mut side = SandboxSide { on: true, account: Some(Account { sizes: vec![size], ..Account::default() }), blocker: None };
        assert_eq!(line(&side, "Claude Code"), ("4 vCPU, 8 GB. Pauses after 10 idle minutes, deleted after 12 idle hours.".into(), None));
        side.blocker = Some(Blocker::SignIn(vec![Login::Claude, Login::Github]));
        assert_eq!(line(&side, "Claude Code"), ("Instabox still needs you to sign in to Claude Code and GitHub.".into(), Some("Finish in Settings")));
        side.blocker = Some(Blocker::Agent);
        assert_eq!(line(&side, "Cursor").1, None);
    }
}
