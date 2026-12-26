//! Running the new session on Instabox: its row in the machine menu, what it does to which machine, and what still stands
//! in the way.

use super::side::Side;
use super::{NewForm, NewFormEvent, Source};
use crate::desktop::Desktop;
use crate::modals::new_session::machine::{button, note};
use crate::sandbox::{Blocker, agents_working, blocker, login_name, next_does, price, seats, size_label};
use agents::sandbox::{Account, Action, Login, Machines};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use i18n::{t, tf};
use theme::*;

pub(crate) struct SandboxSide {
    pub(crate) on: bool,
    pub(crate) account: Option<Account>,
    /// The machines there are, and the one the session would go to.
    pub(crate) machines: Machines,
    /// Why the session can't start there.
    pub(crate) blocker: Option<Blocker>,
}

impl SandboxSide {
    /// Whether Instabox is one of the machines to pick.
    fn listed(&self) -> bool {
        !matches!(self.blocker, Some(Blocker::Checking | Blocker::Connect | Blocker::SignIn(_)))
    }

    /// What the menu offers while a part of the setup is left.
    fn setup(&self) -> Option<&'static str> {
        let a = self.account.as_ref()?;
        match () {
            _ if !a.connected => Some("Set up Instabox\u{2026}"),
            _ => (!a.claude || a.github.is_none()).then_some("Finish setting up Instabox\u{2026}"),
        }
    }

    /// The price of a machine made for the session; none on a free account.
    fn price(&self) -> Option<String> {
        let a = self.account.as_ref().filter(|a| !a.free)?;
        a.size().map(|s| price(s.hourly))
    }

    /// The menu row's second line.
    fn row_line(&self) -> String {
        let does = next_does(&self.machines.next);
        match self.machines.next.action {
            Action::Make => [Some(does), self.price()].into_iter().flatten().collect::<Vec<_>>().join(", "),
            Action::Full => tf("{} on the Free plan", &[&does]),
            _ => does,
        }
    }

    /// The seats on the machine the session joins, with its own; none for one that isn't made yet.
    fn seats(&self) -> Option<Div> {
        let next = &self.machines.next;
        seats::seats(self.machines.named(&next.name)?, next.action != Action::Full)
    }

    /// The line under the composer: what the start does, or what it still needs, with whether Settings fixes that.
    fn line(&self, agent: &str) -> (String, Option<&'static str>) {
        let names = |logins: &[Login]| match logins {
            [a, b] => tf("{} and {}", &[login_name(*a), login_name(*b)]),
            _ => logins.iter().map(|l| login_name(*l)).collect(),
        };
        let next = &self.machines.next;
        match &self.blocker {
            None | Some(Blocker::Full) => {
                let size = || self.account.as_ref().and_then(Account::size).map(|s| size_label(s.vcpus, s.mem_mib));
                let more = match self.machines.named(&next.name) {
                    Some(m) => vec![agents_working(m)],
                    None => size().into_iter().chain(self.price()).collect(),
                };
                let line = format!("{}.", std::iter::once(next_does(next)).chain(more).collect::<Vec<_>>().join(", "));
                (if self.blocker.is_some() { format!("{line} {}", t("The Free plan has one machine.")) } else { line }, None)
            }
            Some(Blocker::Checking) => (t("Checking your Instabox account\u{2026}").into(), None),
            Some(Blocker::Connect) => (t("Instabox isn\u{2019}t set up yet.").into(), Some("Set up in Settings")),
            Some(Blocker::SignIn(logins)) => (tf("Instabox still needs you to sign in to {}.", &[&names(logins)]), Some("Finish in Settings")),
            Some(Blocker::Agent) => (tf("{} can\u{2019}t run on Instabox yet. Pick Claude Code or Codex.", &[agent]), None),
            Some(Blocker::Project) => (tf("Pick a project on {} to run on Instabox.", &[t(channel::this_machine!())]), None),
            Some(Blocker::Attachments) => (t("Files can\u{2019}t be attached to a session on Instabox yet.").into(), None),
        }
    }
}

impl Desktop {
    pub(super) fn new_sandbox_side(&self, cx: &App) -> Option<SandboxSide> {
        let f = self.new_form.read(cx);
        if !self.agents.sandboxes_offered() || f.here.is_some() || !f.tickets.is_empty() {
            return None;
        }
        let state = &self.fleet.sandboxes.state;
        let (account, machines) = (state.account.clone(), state.machines.clone());
        let on = f.draft.sandbox;
        let here = !f.draft.scratch && f.draft.repo.as_deref().is_some_and(|r| hosts::split(r).0.is_none());
        let attached = f.composer.read(cx).draft.has_attachments();
        let blocker = blocker(account.as_ref(), &machines.next, &self.new_form_pick(cx).provider, here, attached);
        Some(SandboxSide { on, account, machines, blocker })
    }
}

impl NewForm {
    /// Whether the session runs on Instabox, where it starts from a project on This Mac.
    pub(crate) fn in_sandbox(&mut self, on: bool, cx: &mut Context<Self>) {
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

    /// A Board ticket's session never goes to Instabox.
    pub(crate) fn run_here(&mut self) {
        self.draft.sandbox = false;
    }

    /// On Instabox with `branch`, as one that went before was.
    pub(crate) fn in_sandbox_on(&mut self, branch: Option<String>, cx: &mut Context<Self>) {
        self.in_sandbox(true, cx);
        if let Some(branch) = branch {
            self.draft.open_branch(branch);
        }
    }

    /// Instabox's rows in the machine menu, and the one that sets it up.
    pub(super) fn sandbox_rows(&self, side: &SandboxSide, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let full = side.blocker == Some(Blocker::Full);
        let row = side.listed().then(|| {
            let text = div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .line_height(px(17.))
                .child("Instabox")
                .child(div().truncate().text_size(px(12.)).text_color(TEXT_3).child(side.row_line()));
            div()
                .id("machine-instabox")
                .h(px(46.))
                .px(px(10.))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(10.))
                .rounded(px(8.))
                .text_size(px(13.5))
                .child(icon("cloud", 14., TEXT_2))
                .child(text)
                .children(side.seats())
                .when(side.on, |d| d.child(icon("check", 13., TEXT_2)))
                .map(|d| {
                    if full {
                        d.opacity(0.42)
                    } else {
                        d.cursor_pointer().hover(|s| s.bg(FILL_2)).on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.in_sandbox(true, cx)))
                    }
                })
                .into_any_element()
        });
        let setup = side.setup().map(|label| {
            ui::menu_pick("machine-instabox-setup", icon("cloud", 14., TEXT_3), t(label), false)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.draft.picker = None;
                    cx.emit(NewFormEvent::SandboxSettings);
                }))
                .into_any_element()
        });
        let rule = || ui::menu_divider().into_any_element();
        let row = row.into_iter().flat_map(|r| [rule(), r]);
        row.chain([rule()]).chain(setup).collect()
    }

    pub(super) fn sandbox_line(&self, side: &Side, sandbox: &SandboxSide, cx: &mut Context<Self>) -> Div {
        let (text, fix) = sandbox.line(provider_name(&side.agent));
        let lead = match sandbox.blocker {
            Some(Blocker::Checking) => spinner("form-sandbox-check", 13., TEXT_3).into_any_element(),
            _ => icon("cloud", 15., TEXT_3).into_any_element(),
        };
        let seats = matches!(sandbox.blocker, None | Some(Blocker::Full)).then(|| sandbox.seats()).flatten();
        note(lead, text, false).children(seats).children(fix.map(|label| {
            button("form-sandbox-settings", None, i18n::t(label).into(), true)
                .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(NewFormEvent::SandboxSettings)))
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::SandboxSide;
    use crate::sandbox::Blocker;
    use agents::sandbox::{Account, Action, Github, Login, Machine, Machines, Next, Size};

    fn side(action: Action, name: &str, free: bool) -> SandboxSide {
        let size = Size { vcpus: 4, mem_mib: 8192, hourly: 0.034, chosen: true };
        let account = Account { connected: true, claude: true, github: Some(Github::default()), free, sizes: vec![size] };
        let machines = vec![Machine { name: "zoes-1".into(), seats: 8, working: 3, ..Machine::default() }];
        SandboxSide { on: true, account: Some(account), machines: Machines { machines, next: Next { action, name: name.into() } }, blocker: None }
    }

    #[test]
    fn the_row_says_which_machine_a_start_goes_to_and_what_a_new_one_costs() {
        assert_eq!(side(Action::Join, "zoes-1", false).row_line(), "Joins zoes-1");
        assert_eq!(side(Action::Make, "zoes-2", false).row_line(), "Creates zoes-2, $0.034/h");
        assert_eq!(side(Action::Make, "zoes-2", true).row_line(), "Creates zoes-2");
        assert_eq!(side(Action::Full, "zoes-1", true).row_line(), "zoes-1 is full on the Free plan");
    }

    #[test]
    fn the_line_says_what_a_start_does_or_what_settings_still_needs() {
        assert_eq!(side(Action::Join, "zoes-1", false).line("Claude Code"), ("Joins zoes-1, 3 of 8 agents working.".into(), None));
        assert_eq!(side(Action::Make, "zoes-2", false).line("Claude Code").0, "Creates zoes-2, 4 vCPU, 8 GB, $0.034/h.");
        let blocked = |blocker| SandboxSide { blocker: Some(blocker), ..side(Action::Full, "zoes-1", true) }.line("Cursor");
        assert_eq!(blocked(Blocker::Full).0, "zoes-1 is full, 3 of 8 agents working. The Free plan has one machine.");
        let wants = blocked(Blocker::SignIn(vec![Login::Claude, Login::Github]));
        assert_eq!(wants, ("Instabox still needs you to sign in to Claude Code and GitHub.".into(), Some("Finish in Settings")));
        assert_eq!(blocked(Blocker::Agent).1, None);
    }

    #[test]
    fn instabox_is_listed_once_it_can_run_the_agent_and_its_setup_until_every_part_is_done() {
        let mut s = side(Action::Join, "zoes-1", false);
        assert_eq!((s.listed(), s.setup()), (true, None));
        s.account = Some(Account { claude: false, ..s.account.unwrap() });
        assert_eq!((s.listed(), s.setup()), (true, Some("Finish setting up Instabox\u{2026}")), "Codex needs no Claude sign-in");
        s.blocker = Some(Blocker::SignIn(vec![Login::Claude]));
        assert!(!s.listed());
        (s.blocker, s.account) = (Some(Blocker::Connect), Some(Account::default()));
        assert_eq!((s.listed(), s.setup()), (false, Some("Set up Instabox\u{2026}")));
        (s.blocker, s.account) = (Some(Blocker::Checking), None);
        assert_eq!((s.listed(), s.setup()), (false, None));
    }
}
