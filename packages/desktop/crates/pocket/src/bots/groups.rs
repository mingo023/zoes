//! Groups on the Bots screen: the New group / Manage members dialog's entity
//! when it has no lead, and the Save as template requests awaiting pocketd's answer.

use crate::desktop::Desktop;
use crate::explorer::toast::Notice;
use crate::modals::new_group::NewGroupForm;
use agents::bots::BotError;
use gpui_kit::*;
use std::collections::HashMap;

pub(crate) struct BotGroups {
    pub(crate) form: Entity<NewGroupForm>,
    pub(crate) saves: TemplateSaves,
}

impl BotGroups {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Desktop>) -> (Self, Vec<Subscription>) {
        let form = cx.new(|cx| NewGroupForm::new(window, cx));
        let subs = vec![cx.subscribe_in(&form, window, Desktop::on_new_group_event)];
        (Self { form, saves: TemplateSaves::default() }, subs)
    }
}

/// `template.save` requests in flight, by request id, with the name each saves under.
#[derive(Default)]
pub(crate) struct TemplateSaves {
    pending: HashMap<String, String>,
}

impl TemplateSaves {
    pub(crate) fn sent(&mut self, request: String, name: &str) {
        self.pending.insert(request, name.to_string());
    }

    /// Takes pocketd's answer to `request`: the template's name when it landed, `None` when it was refused or the
    /// request is not a save (a refusal is task 59's error toast).
    pub(crate) fn answered(&mut self, request: &str, refused: bool) -> Option<String> {
        let name = self.pending.remove(request)?;
        (!refused).then_some(name)
    }
}

impl Desktop {
    /// Saves group `group_id` as the template `name` (the group menu's Save as template… sheet).
    pub(crate) fn save_group_as_template(&mut self, group_id: &str, name: &str, cx: &mut Context<Self>) {
        let request = self.outbox.local.template_save(group_id, name);
        self.bot_screens.bot_groups.saves.sent(request, name);
        cx.notify();
    }

    /// Takes pocketd's reply to a Save as template: true when it landed and the toast shows.
    pub(crate) fn template_save_reply(&mut self, request: &str, error: Option<&BotError>, cx: &mut Context<Self>) -> bool {
        let Some(name) = self.bot_screens.bot_groups.saves.answered(request, error.is_some()) else { return false };
        self.show_notice(Notice::TemplateSaved(name), cx);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::TemplateSaves;

    #[test]
    fn a_saved_template_is_named_once_and_a_refused_one_not_at_all() {
        let mut s = TemplateSaves::default();
        s.sent("botreq-1".into(), "Android crew");
        s.sent("botreq-2".into(), "SEO desk");
        assert_eq!(s.answered("botreq-9", false), None);
        assert_eq!(s.answered("botreq-1", false).as_deref(), Some("Android crew"));
        assert_eq!(s.answered("botreq-1", false), None);
        assert_eq!(s.answered("botreq-2", true), None);
        assert_eq!(s.answered("botreq-2", false), None);
    }
}
