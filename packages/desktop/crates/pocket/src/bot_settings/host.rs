//! Desktop's side of bot settings: opening a file, handing the panel the view, sending what the owner did, and
//! routing pocketd's replies to the open file.

use super::logic::{self, Send};
use super::{BotSettings, BotSettingsEvent};
use crate::desktop::Desktop;
use agents::Event;
use gpui_kit::*;

impl Desktop {
    pub(crate) fn watch_bot_settings(settings: &Entity<BotSettings>, window: &mut Window, cx: &mut Context<Self>) -> Vec<Subscription> {
        vec![cx.subscribe_in(settings, window, Self::on_bot_settings_event), cx.observe(settings, |_, _, cx| cx.notify())]
    }

    /// Opens `path` of `bot_id` in Bot Home's panel (U2's Files tab, the settings root).
    pub(crate) fn open_bot_file(&mut self, bot_id: &str, path: &str, window: &mut Window, cx: &mut Context<Self>) {
        let request = self.outbox.local.bot_file_read(bot_id, path);
        self.bot_screens.bot_settings.update(cx, |s, cx| s.open_file(bot_id, path, &request, window, cx));
        cx.notify();
    }

    /// Shows `bot_id`'s settings in Bot Home's panel (U2's gear; U1's row menu).
    pub(crate) fn open_bot_settings(&mut self, bot_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let roster = self.agents.bots.clone();
        self.bot_screens.bot_settings.update(cx, |s, cx| {
            s.set_roster(roster, cx);
            s.show(bot_id, window, cx);
        });
        cx.notify();
    }

    /// Opens the skill `bot_id` proposed in `draft_id`.
    pub(crate) fn open_bot_draft(&mut self, bot_id: &str, draft_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.bot_screens.bot_settings.update(cx, |s, cx| s.open_draft(bot_id, draft_id, window, cx));
        cx.notify();
    }

    pub(crate) fn close_bot_settings(&mut self, cx: &mut Context<Self>) {
        self.bot_screens.bot_settings.update(cx, |s, cx| s.close(cx));
        cx.notify();
    }

    /// Hands bot settings the roster and returns it while it shows (U2's panel body on Bot Home).
    pub(crate) fn bot_settings_sync(&mut self, cx: &mut Context<Self>) -> Option<Entity<BotSettings>> {
        let roster = self.agents.bots.clone();
        let shown = self.bot_screens.bot_settings.update(cx, |s, cx| s.set_roster(roster, cx));
        shown.then(|| self.bot_screens.bot_settings.clone())
    }

    fn on_bot_settings_event(&mut self, settings: &Entity<BotSettings>, ev: &BotSettingsEvent, window: &mut Window, cx: &mut Context<Self>) {
        match ev {
            BotSettingsEvent::Write { bot, path, content, base } => {
                let request = self.outbox.local.bot_file_write(bot, path, content, base);
                settings.update(cx, |s, cx| s.writing(&request, content, cx));
            }
            BotSettingsEvent::Reread { bot, path } => {
                let request = self.outbox.local.bot_file_read(bot, path);
                settings.update(cx, |s, _| s.reading(&request));
            }
            BotSettingsEvent::ApproveSkill { bot, name, sha } => {
                self.outbox.local.bot_skill_approve(bot, name, sha);
            }
            BotSettingsEvent::RejectSkill { bot, name } => {
                self.outbox.local.bot_skill_reject(bot, name);
            }
            BotSettingsEvent::AcceptDraft(id) => {
                self.outbox.local.draft_accept(id, serde_json::Value::Null);
            }
            BotSettingsEvent::DismissDraft(id) => {
                self.outbox.local.draft_dismiss(id);
            }
            BotSettingsEvent::Change { bot, change } => {
                let roster = self.agents.bots.clone();
                let Some(info) = roster.bot(bot) else { return };
                match logic::change(info, change.clone(), &roster.bots, &roster.groups) {
                    Ok(Send::Patch(patch)) => {
                        self.outbox.local.bot_update(bot, &patch);
                    }
                    Ok(Send::OwnLogin(patch)) => {
                        self.outbox.local.bot_update_own_login(bot, &patch);
                    }
                    Ok(Send::AskOwnLogin) => settings.update(cx, |s, cx| s.ask_own_login(true, cx)),
                    Ok(Send::Nothing) => {}
                    Err(why) => settings.update(cx, |s, cx| s.name_refused(why, cx)),
                }
            }
            BotSettingsEvent::OwnLogin { bot } => {
                if let Send::OwnLogin(patch) = logic::own_login() {
                    self.outbox.local.bot_update_own_login(bot, &patch);
                }
            }
            BotSettingsEvent::OpenFile { bot, path } => self.open_bot_file(bot, path, window, cx),
            BotSettingsEvent::OpenDraft { bot, draft } => self.open_bot_draft(bot, draft, window, cx),
            BotSettingsEvent::Close => {}
        }
        cx.notify();
    }

    /// Whether `ev` answers a request of the open bot file.
    pub(crate) fn bot_settings_owns(&self, ev: &Event, cx: &App) -> bool {
        let s = self.bot_screens.bot_settings.read(cx);
        match ev {
            Event::BotFile { request, .. } => s.owns(request),
            Event::BotError(e) => s.owns(&e.request),
            _ => false,
        }
    }

    pub(crate) fn on_bot_settings_reply(&mut self, ev: Event, window: &mut Window, cx: &mut Context<Self>) {
        match ev {
            Event::BotFile { request, file } => self.bot_screens.bot_settings.update(cx, |s, cx| s.on_file(&request, &file, window, cx)),
            Event::BotError(e) => self.bot_screens.bot_settings.update(cx, |s, cx| s.on_error(&e, cx)),
            _ => {}
        }
        cx.notify();
    }
}
