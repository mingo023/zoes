use super::gh_accounts::GhAccounts;
use crate::desktop::Desktop;
use crate::triage::Triage;
use gpui_kit::*;

/// What `gh` reaches past any one worktree: the accounts it can act as, and the Pull requests page of what they see.
pub(crate) struct Github {
    pub(crate) accounts: GhAccounts,
    pub(crate) triage: Entity<Triage>,
}

impl Github {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Desktop>) -> (Self, [Subscription; 2]) {
        let triage = cx.new(|cx| Triage::new(window, cx));
        let subs = [cx.subscribe_in(&triage, window, Desktop::on_triage_event), cx.observe(&triage, |_, _, cx| cx.notify())];
        (Self { accounts: GhAccounts::default(), triage }, subs)
    }
}
