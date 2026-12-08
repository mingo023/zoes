//! The Bots page (bots.v2), a messenger: the bot list in the sidebar column, the selected bot's home chat, and the
//! Settings panel beside it, whose pages are the bot's face and name, Instructions & skills, Memory, Wakes and Activity.

pub(crate) mod activity;
pub(crate) mod inspector;
mod list;
pub(crate) mod memory;
pub(crate) mod origin;
mod page;
mod settings;
pub(crate) mod soul;
pub(crate) mod status;
pub(crate) mod wakes;

use crate::desktop::Desktop;
use crate::desktop::chrome::{Overlay, Screen};
use activity::{ActivityEvent, ActivityView};
use agents::bots::{BotError, BotInfo, BotPatch};
use gpui_kit::*;
use inspector::{Inspector, View};
use list::BotList;
use memory::{MemoryEvent, MemoryView};
use soul::{SoulEvent, SoulView};
use std::collections::{HashMap, HashSet};

actions!(desktop, [NewBot]);

pub(crate) struct BotScreens {
    pub(crate) list: Entity<BotList>,
    pub(crate) soul: Entity<SoulView>,
    pub(crate) memory: Entity<MemoryView>,
    pub(crate) activity: Entity<ActivityView>,
    pub(crate) new_bot: Entity<crate::modals::new_bot::NewBotForm>,
    pub(crate) selected: Option<String>,
    /// The chat pane shows Create bot instead of the selected bot's chat.
    pub(crate) create: bool,
    pub(crate) inspector: Inspector,
    /// The row menu a right-click on the bot list opened.
    pub(crate) menu: Option<list::RowMenu>,
    pub(crate) wake_editor: Entity<crate::modals::wake_editor::WakeEditor>,
    pub(crate) wake_menu: Option<wakes::Wake>,
    opened: HashSet<String>,
    /// The home chat that last took the keys, so a bot newly shown hands them to its own chat once.
    pub(crate) focused: Option<String>,
    /// A create pocketd acked: the bot's name and the patch to send once it is listed.
    awaited: Option<(String, Option<BotPatch>)>,
    /// Create bot's creates not yet answered, by request id.
    pub(crate) creating: HashMap<String, crate::modals::new_bot::draft::Submitted>,
    /// The bot whose memory was last asked for while the Memory view showed it.
    memory_for: Option<String>,
    /// The bot whose activity was last asked for while the Activity view showed it, and the request that asked.
    activity_for: Option<String>,
    activity_request: Option<String>,
}

impl BotScreens {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Desktop>) -> (Self, Vec<Subscription>) {
        let list = cx.new(|cx| BotList::new(window, cx));
        let soul = cx.new(|cx| SoulView::new(window, cx));
        let memory = cx.new(|cx| MemoryView::new(window, cx));
        let activity = cx.new(|_| ActivityView::new());
        let new_bot = cx.new(|cx| crate::modals::new_bot::NewBotForm::new(window, cx));
        let wake_editor = cx.new(|cx| crate::modals::wake_editor::WakeEditor::new(window, cx));
        let subs = vec![
            cx.subscribe_in(&list, window, Desktop::on_bot_list_event),
            cx.subscribe_in(&soul, window, Desktop::on_soul_event),
            cx.subscribe_in(&memory, window, Desktop::on_memory_event),
            cx.observe(&memory, |_, _, cx| cx.notify()),
            cx.subscribe_in(&activity, window, Desktop::on_bot_activity_event),
            cx.observe(&activity, |_, _, cx| cx.notify()),
            cx.subscribe_in(&new_bot, window, Desktop::on_new_bot_event),
            cx.subscribe_in(&wake_editor, window, Desktop::on_wake_editor_event),
            cx.observe(&soul, |_, _, cx| cx.notify()),
        ];
        let screens = Self {
            list,
            soul,
            memory,
            activity,
            new_bot,
            selected: None,
            create: false,
            inspector: Inspector::default(),
            menu: None,
            wake_editor,
            wake_menu: None,
            opened: HashSet::new(),
            focused: None,
            awaited: None,
            creating: HashMap::new(),
            memory_for: None,
            activity_for: None,
            activity_request: None,
        };
        (screens, subs)
    }
}

impl Desktop {
    pub(crate) fn open_bots(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.agents.bots_v2_offered() {
            return;
        }
        self.close_menus(cx);
        if self.overlay.is_some() {
            self.close_overlay(window, cx);
        }
        if self.screen != Screen::Bots {
            self.bot_screens.focused = None;
            if self.bot_screens.inspector.shows_soul() {
                self.bot_screens.soul.update(cx, |s, cx| s.reread(cx));
            }
        }
        self.screen = Screen::Bots;
        window.focus(&self.root, cx);
        self.settle_shown_bot(window, cx);
        cx.notify();
    }

    pub(crate) fn bots_listed(&self) -> bool {
        self.screen == Screen::Bots && self.agents.bots_v2_offered()
    }

    pub(crate) fn shown_bot(&self) -> Option<BotInfo> {
        if !self.bots_listed() {
            return None;
        }
        let id = status::keep_selected(self.bot_screens.selected.clone(), &self.agents.bots.bots)?;
        self.agents.bots.bot(&id).cloned()
    }

    pub(crate) fn bots_waiting(&self) -> usize {
        if self.agents.bots_v2_offered() { status::waiting(&self.agents.bots.bots, &self.agents.list, &self.agents.pending) } else { 0 }
    }

    pub(crate) fn open_bot(&mut self, bot: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.close_menus(cx);
        if self.bot_screens.selected.as_deref() != Some(bot) {
            self.bot_screens.soul.update(cx, |s, cx| s.leave(cx));
        }
        self.bot_screens.selected = Some(bot.to_string());
        self.bot_screens.create = false;
        self.settle_shown_bot(window, cx);
        cx.notify();
    }

    /// Run when the bot shown may have changed: a running one with no home chat is asked to start it, once, and a home
    /// chat newly shown takes the keys, once.
    pub(crate) fn settle_shown_bot(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ask_memory();
        self.ask_activity();
        self.see_shown_bot();
        let Some(bot) = self.shown_bot() else { return };
        if status::wants_open(&bot, &self.bot_screens.opened) {
            self.bot_screens.opened.insert(bot.id.clone());
            self.outbox.local.bot_open(&bot.id);
        }
        if self.bot_screens.create || bot.terminal_id.is_empty() || self.bot_screens.focused.as_deref() == Some(bot.terminal_id.as_str()) {
            return;
        }
        self.bot_screens.focused = Some(bot.terminal_id.clone());
        cx.defer_in(window, move |this, window, cx| this.focus_chat_or_terminal(bot.terminal_id, window, cx));
    }

    pub(crate) fn set_bot_paused(&mut self, bot: &str, paused: bool, cx: &mut Context<Self>) {
        self.bot_screens.menu = None;
        self.outbox.local.bot_update(bot, &BotPatch { paused: Some(paused), ..Default::default() });
        cx.notify();
    }

    pub(crate) fn ask_delete_bot(&mut self, bot: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.open(Overlay::DeleteBot(bot.to_string()), window, cx);
    }

    pub(crate) fn delete_bot(&mut self, bot: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.outbox.local.bot_delete(bot);
        self.close_overlay(window, cx);
    }

    /// Changes what the inspector shows; the soul's edits are saved as it goes.
    pub(crate) fn change_inspector(&mut self, change: impl FnOnce(&mut Inspector), cx: &mut Context<Self>) {
        let showed = self.bot_screens.inspector.shows_soul();
        change(&mut self.bot_screens.inspector);
        let reread = !showed && self.bot_screens.inspector.shows_soul();
        self.bot_screens.soul.update(cx, |s, cx| if reread { s.reread(cx) } else { s.save(cx) });
        self.ask_memory();
        self.ask_activity();
        cx.notify();
    }

    /// A new pocketd connection has no memory subscriptions, so the open Memory view asks again.
    pub(crate) fn bots_reconnected(&mut self) {
        self.bot_screens.memory_for = None;
        self.bot_screens.activity_for = None;
        self.ask_memory();
        self.ask_activity();
    }

    /// Asks for the shown bot's memory once the Memory view shows it; pocketd then sends each change itself.
    fn ask_memory(&mut self) {
        let shown =
            self.shown_bot().filter(|_| self.bot_screens.inspector.shows(View::Memory) || self.bot_screens.inspector.shows(View::Settings)).map(|b| b.id);
        if shown != self.bot_screens.memory_for
            && let Some(bot) = &shown
        {
            self.outbox.local.bot_memory(bot);
        }
        self.bot_screens.memory_for = shown;
    }

    /// Asks for the shown bot's activity once the Activity view shows it; pocketd then sends each change itself.
    fn ask_activity(&mut self) {
        let shown = self.shown_bot().filter(|_| self.bot_screens.inspector.shows(View::Activity)).map(|b| b.id);
        if shown != self.bot_screens.activity_for
            && let Some(bot) = &shown
        {
            self.bot_screens.activity_request = Some(self.outbox.local.bot_activity(bot));
        }
        self.bot_screens.activity_for = shown;
    }

    fn on_bot_activity_event(&mut self, _: &Entity<ActivityView>, ev: &ActivityEvent, window: &mut Window, cx: &mut Context<Self>) {
        match ev {
            ActivityEvent::OpenTicket(id) => self.show_ticket_on_board(id, window, cx),
            // A wake ran in the bot's Home chat, which lives outside every project: the Bots page shows it.
            ActivityEvent::OpenChat(agent)
                if self.shown_bot().is_some_and(|b| !b.terminal_id.is_empty() && self.agents.get(agent).is_some_and(|a| a.terminal_id == b.terminal_id)) =>
            {
                self.bot_screens.focused = None;
                self.settle_shown_bot(window, cx);
            }
            ActivityEvent::OpenChat(agent) => self.focus_agent(agent, window, cx),
            ActivityEvent::Undo { bot, entry } => _ = self.outbox.local.bot_memory_undo(bot, entry),
            ActivityEvent::RunAgain(automation) | ActivityEvent::RunNow(automation) => self.outbox.local.automation_run(automation),
            ActivityEvent::Retry => {
                self.bot_screens.activity_for = None;
                self.ask_activity();
            }
        }
        cx.notify();
    }

    fn on_memory_event(&mut self, _: &Entity<MemoryView>, ev: &MemoryEvent, _: &mut Window, cx: &mut Context<Self>) {
        match ev {
            MemoryEvent::Set { bot, fact, change } => _ = self.outbox.local.bot_memory_set(bot, fact, change),
            MemoryEvent::Undo { bot, entry } => _ = self.outbox.local.bot_memory_undo(bot, entry),
        }
        cx.notify();
    }

    pub(crate) fn bots_menu_open(&self, cx: &App) -> bool {
        self.bot_screens.menu.is_some()
            || self.bot_screens.wake_menu.is_some()
            || self.bot_screens.soul.read(cx).menu_open()
            || self.bot_screens.memory.read(cx).menu_open()
            || self.bot_screens.activity.read(cx).menu_open()
    }

    pub(crate) fn shut_bots_menus(&mut self, cx: &mut App) {
        self.bot_screens.menu = None;
        self.bot_screens.wake_menu = None;
        self.bot_screens.soul.update(cx, |s, cx| s.shut_menu(cx));
        self.bot_screens.memory.update(cx, |m, cx| m.shut_menu(cx));
        self.bot_screens.activity.update(cx, |a, cx| a.shut_menu(cx));
    }

    fn on_soul_event(&mut self, soul: &Entity<SoulView>, ev: &SoulEvent, window: &mut Window, cx: &mut Context<Self>) {
        match ev {
            SoulEvent::Go(view) => return self.change_inspector(|i| i.show(*view), cx),
            SoulEvent::Delete(bot) => return self.ask_delete_bot(bot, window, cx),
            _ => {}
        }
        let out = &self.outbox.local;
        match ev {
            SoulEvent::Read { bot, path } => {
                let request = out.bot_file_read(bot, path);
                soul.update(cx, |s, _| s.reading(&request));
            }
            SoulEvent::Write { bot, path, content, base } => {
                let request = out.bot_file_write(bot, path, content, base);
                soul.update(cx, |s, cx| s.writing(&request, content, cx));
            }
            SoulEvent::Patch { bot, patch } => _ = out.bot_update(bot, patch),
            SoulEvent::Approve { bot, name, sha } => _ = out.bot_skill_approve(bot, name, sha),
            SoulEvent::Reject { bot, name } => _ = out.bot_skill_reject(bot, name),
            SoulEvent::Accept(draft) => _ = out.draft_accept(draft, serde_json::Value::Null),
            SoulEvent::Dismiss(draft) => _ = out.draft_dismiss(draft),
            SoulEvent::Go(_) | SoulEvent::Delete(_) => {}
        }
        cx.notify();
    }

    /// Whether `ev` answers a request of the file Soul & skills has open.
    pub(crate) fn soul_owns(&self, ev: &agents::Event, cx: &App) -> bool {
        let s = self.bot_screens.soul.read(cx);
        match ev {
            agents::Event::BotFile { request, .. } => s.owns(request),
            agents::Event::BotError(e) => s.owns(&e.request),
            _ => false,
        }
    }

    pub(crate) fn on_soul_reply(&mut self, ev: agents::Event, window: &mut Window, cx: &mut Context<Self>) {
        match ev {
            agents::Event::BotFile { request, file } => self.bot_screens.soul.update(cx, |s, cx| s.on_file(&request, &file, window, cx)),
            agents::Event::BotError(e) => self.bot_screens.soul.update(cx, |s, cx| s.on_error(&e, cx)),
            _ => {}
        }
        cx.notify();
    }

    /// pocketd answered a bots.v2 request: Create bot takes its own while it shows; any other refusal is an error toast.
    pub(crate) fn on_bot_reply(&mut self, request: &str, error: Option<&BotError>, window: &mut Window, cx: &mut Context<Self>) {
        if self.new_bot_reply(request, error, window, cx) {
            return;
        }
        if error.is_some()
            && self.bot_screens.activity_request.as_deref() == Some(request)
            && let Some(bot) = self.bot_screens.activity_for.clone()
        {
            self.bot_screens.activity.update(cx, |a, cx| a.fail(&bot, cx));
            return;
        }
        if let Some(e) = error {
            self.fail(reply_message(e), cx);
        }
        cx.notify();
    }

    /// A create was acked: the bot is selected, and sent what `bot.create` can't carry, once `bot.list` holds it.
    pub(crate) fn await_created_bot(&mut self, name: String, follow_up: Option<BotPatch>, window: &mut Window, cx: &mut Context<Self>) {
        self.bot_screens.awaited = Some((name, follow_up));
        self.on_bot_list(window, cx);
    }

    /// After each `bot.list` from this Mac: a bot just created is selected, and the bot shown settles.
    pub(crate) fn on_bot_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settle_shown_bot(window, cx);
        let Some((name, follow_up)) = self.bot_screens.awaited.clone() else { return };
        let Some(id) = crate::modals::new_bot::draft::created(&self.agents.bots.bots, &name).map(|b| b.id.clone()) else { return };
        self.bot_screens.awaited = None;
        if let Some(patch) = follow_up {
            self.outbox.local.bot_update(&id, &patch);
        }
        self.open_bot(&id, window, cx);
        if self.screen != Screen::Bots {
            self.open_bots(window, cx);
        }
    }

    /// Called when pocketd's caps change: an older one keeps no bots.
    pub(crate) fn leave_unoffered_bots(&mut self) {
        if self.screen == Screen::Bots && !self.agents.bots_v2_offered() {
            self.screen = Screen::Sessions;
        }
    }

    pub(crate) fn escape_bots(&mut self, cx: &mut Context<Self>) {
        if self.close_menus(cx) || self.escape_create_bot(cx) {
            return;
        }
        if self.bot_screens.inspector.open {
            self.change_inspector(|i| i.open = false, cx);
        } else {
            self.screen = Screen::Sessions;
            cx.notify();
        }
    }
}

pub(crate) fn reply_message(e: &BotError) -> String {
    match e.code.as_str() {
        agents::bots::BOT_EXISTS => "A bot with that name already exists. Pick another name.".to_string(),
        agents::bots::UNKNOWN_BOT => "That bot is gone. It was deleted, maybe on another device.".to_string(),
        agents::bots::DRAFT_GONE => "That proposal is gone: it was accepted, dismissed or it expired.".to_string(),
        _ if e.message.trim().is_empty() => "Something went wrong. Try again.".to_string(),
        _ => e.message.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::reply_message;
    use agents::bots::{BOT_EXISTS, BotError};

    #[test]
    fn a_refusal_reads_as_a_plain_line_and_pocketds_own_words_otherwise() {
        let refused = |code: &str, message: &str| BotError { code: code.into(), message: message.into(), ..Default::default() };
        assert_eq!(reply_message(&refused(BOT_EXISTS, "raw")), "A bot with that name already exists. Pick another name.");
        assert_eq!(reply_message(&refused("spawn_failed", "claude exited")), "claude exited");
        assert_eq!(reply_message(&refused("", " ")), "Something went wrong. Try again.");
    }
}
