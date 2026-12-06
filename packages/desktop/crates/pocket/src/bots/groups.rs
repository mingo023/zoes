//! Groups on the Bots screen: the New group / Manage members dialog's entity
//! when it has no lead.

use crate::desktop::Desktop;
use crate::modals::new_group::NewGroupForm;
use gpui_kit::*;

pub(crate) struct BotGroups {
    pub(crate) form: Entity<NewGroupForm>,
}

impl BotGroups {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Desktop>) -> (Self, Vec<Subscription>) {
        let form = cx.new(|cx| NewGroupForm::new(window, cx));
        let subs = vec![cx.subscribe_in(&form, window, Desktop::on_new_group_event)];
        (Self { form }, subs)
    }
}
