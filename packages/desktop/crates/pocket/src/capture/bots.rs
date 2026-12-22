use super::Step;
use crate::automations::Menu;
use crate::board::logic::{FiledBy, FilterCat};
use crate::bots::manage::Group;
use crate::bots::wakes::Wake;
use crate::bots::wakes::form::Kind;
use crate::desktop::Desktop;
use crate::desktop::chrome::Overlay;
use agents::bots::work::TaskKey;
use gpui_kit::{Context, Window, point, px};

pub(super) const STEPS: &[(&str, Step)] = &[
    ("botlist", |d, window, cx| d.open_bots(window, cx)),
    ("botlist-captain", |d, window, cx| d.open_bot("bot_captain", window, cx)),
    ("botlist-paused", |d, window, cx| d.open_bot("bot_seo", window, cx)),
    ("botlist-starting", |d, window, cx| d.open_bot("bot_dev", window, cx)),
    ("botlist-planner", |d, window, cx| d.open_bot("bot_planner", window, cx)),
    ("botlist-qa", |d, window, cx| d.open_bot("bot_qa", window, cx)),
    ("botproto-zoe", |d, window, cx| d.open_bot("bot_zoe", window, cx)),
    ("botproto-scout", |d, window, cx| d.open_bot("bot_scout", window, cx)),
    ("botproto-specs", |d, window, cx| d.open_bot("bot_specs", window, cx)),
    ("botproto-patch", |d, window, cx| d.open_bot("bot_patch", window, cx)),
    ("botproto-sprout", |d, window, cx| d.open_bot("bot_sprout", window, cx)),
    ("botproto-quill", |d, window, cx| d.open_bot("bot_quill", window, cx)),
    ("tasks", |d, window, cx| d.open_tasks(None, window, cx)),
    ("tasks-question", |d, window, cx| show_task(d, "bot_pip", "bt_guest", window, cx)),
    ("tasks-permission", |d, window, cx| show_task(d, "bot_atlas", "bt_perm", window, cx)),
    ("tasks-failed", |d, window, cx| show_task(d, "bot_mira", "bt_failed", window, cx)),
    ("tasks-gone-branch", |d, window, cx| show_task(d, "bot_atlas", "bt_gonebranch", window, cx)),
    ("tasks-no-handin", |d, window, cx| show_task(d, "bot_atlas", "bt_nohandin", window, cx)),
    ("tasks-review", |d, window, cx| show_task(d, "bot_mira", "bt_cart", window, cx)),
    ("tasks-diff-gone", |d, window, cx| show_task(d, "bot_mira", "bt_old", window, cx)),
    ("tasks-offline", |d, window, cx| show_task(d, "bot_nova", "bt_nova1", window, cx)),
    ("tasks-working", |d, window, cx| show_task(d, "bot_atlas", "bt_ci", window, cx)),
    ("tasks-planned", |d, window, cx| show_task(d, "bot_atlas", "bt_tax", window, cx)),
    ("tasks-proposal", |d, window, cx| show_task(d, "bot_mira", "bt_proposal", window, cx)),
    ("tasks-paused", |d, window, cx| show_task(d, "bot_sage", "bt_sage1", window, cx)),
    ("tasks-approved", |d, window, cx| show_task(d, "bot_mira", "bt_docs", window, cx)),
    ("tasks-closed", |d, window, cx| show_task(d, "bot_atlas", "bt_quiet", window, cx)),
    ("tasks-one-bot", |d, window, cx| d.open_tasks(Some("bot_atlas"), window, cx)),
    ("tasks-roster", |d, window, cx| d.open_bot("bot_mira", window, cx)),
    ("botproto-timeout", |d, _, cx| {
        d.bot_screens.capture_list_timeout();
        cx.notify();
    }),
    ("botproto-dismiss", |d, window, cx| d.close_overlay(window, cx)),
    ("botproto-seps", |d, _, cx| d.bot_screens.chat.capture_row("earlier", cx)),
    ("botproto-bubbles", |d, _, cx| d.bot_screens.chat.capture_row("r1", cx)),
    ("botproto-quote", |d, _, cx| d.bot_screens.chat.capture_row("q1", cx)),
    ("botproto-handoff", |d, _, cx| d.bot_screens.chat.capture_row("q5", cx)),
    ("botproto-questions", |d, _, cx| d.bot_screens.chat.capture_row("a5", cx)),
    ("botproto-workers", |d, _, cx| d.bot_screens.chat.capture_row("w1", cx)),
    ("botproto-proof", |d, _, cx| d.bot_screens.chat.capture_row("w4-0", cx)),
    ("botproto-merge", |d, window, cx| d.open(Overlay::MergeBotPr("p6done".into()), window, cx)),
    ("botproto-beside", |d, _, cx| d.show_threads(crate::bot_chat::threads::View::Thread { task: "p6w2".into() }, cx)),
    ("botproto-workerlog", |d, window, cx| d.open_worker_log("p6w3", window, cx)),
    ("botproto-branch", |d, window, cx| d.open_worker_log("p6branch", window, cx)),
    ("botproto-pr", |d, window, cx| d.open_worker_log("p6done", window, cx)),
    ("botproto-edit", |d, _, cx| d.open_manage(None, cx)),
    ("botproto-dialogs", |d, _, cx| d.tell("Saved to Zoe’s settings", cx)),
    ("botproto-answered", |d, _, cx| d.bot_screens.chat.capture_row("a1", cx)),
    // The owner is replying to Specs' list of what it flagged.
    ("botproto-interact", |d, window, cx| {
        d.bot_set_reply(crate::bot_chat::Reply { id: "p3".into(), who: "Specs".into(), text: "What I flagged on #709".into() }, window, cx);
    }),
    ("botproto-msg-menu", |d, _, cx| {
        d.bot_screens.chat.menu = Some(crate::bot_chat::Menu::Message { id: "p3".into(), at: point(px(900.), px(400.)) });
        cx.notify();
    }),
    ("botproto-mention", |d, window, cx| {
        d.bot_screens.chat.input.update(cx, |s, cx| s.set_value("Ask @", window, cx));
        cx.notify();
    }),
    ("botproto-plus", |d, _, cx| {
        d.bot_screens.chat.menu = Some(crate::bot_chat::Menu::Plus);
        cx.notify();
    }),
    ("botlist-menu", |d, _, cx| {
        d.open_manage(Some(Group::Access), cx);
        d.bot_screens.menu = Some(crate::bots::manage::Menu::Agent);
        cx.notify();
    }),
    ("botlist-automations-tab", |d, _, cx| d.open_manage(Some(Group::Automations), cx)),
    ("botlist-connectors", |d, _, cx| d.open_manage(Some(Group::Skills), cx)),
    ("botlist-memory", |d, _, cx| d.open_manage(Some(Group::Memory), cx)),
    ("botlist-abilities", |d, _, cx| d.open_manage(Some(Group::Skills), cx)),
    ("botlist-settings", |d, _, cx| d.open_manage(Some(Group::Access), cx)),
    ("botlist-memory-history", |d, _, cx| {
        d.bot_screens.memory.update(cx, |m, cx| {
            m.history = true;
            cx.notify();
        })
    }),
    ("botlist-wake-new", |d, window, cx| d.open_wake_editor("bot_captain", None, window, cx)),
    ("botlist-wake-edit", |d, window, cx| d.open_wake_editor("bot_captain", Some(Wake::Automation("au7".into())), window, cx)),
    ("botlist-wake-webhook", |d, window, cx| d.open_wake_editor("bot_captain", Some(Wake::Automation("au5".into())), window, cx)),
    ("botlist-wake-zone-open", |d, _, cx| d.bot_screens.wake_editor.update(cx, |e, cx| e.capture_open(true, cx))),
    ("botlist-wake-webhook-tab", |d, _, cx| d.bot_screens.wake_editor.update(cx, |e, cx| e.capture_tab(Kind::Webhook, cx))),
    ("botlist-wake-bot-tab", |d, _, cx| d.bot_screens.wake_editor.update(cx, |e, cx| e.capture_tab(Kind::Bot, cx))),
    ("botlist-wake-bot-sender-open", |d, _, cx| d.bot_screens.wake_editor.update(cx, |e, cx| e.capture_open(false, cx))),
    ("botlist-wake-bot-filled", |d, window, cx| d.bot_screens.wake_editor.update(cx, |e, cx| e.capture_rule(window, cx))),
    ("botlist-wake-bot-edit", |d, window, cx| d.open_wake_editor("bot_captain", Some(Wake::Bot("bot_dev".into())), window, cx)),
    ("botlist-wake-ticket", |d, window, cx| d.open_wake_editor("bot_captain", Some(Wake::Ticket), window, cx)),
    ("botlist-automations", |d, window, cx| d.open_automations(window, cx)),
    ("botlist-automation-menu", |d, window, cx| d.automations.update(cx, |a, cx| a.set_menu(Some(Menu::More(0)), window, cx))),
    ("botlist-turn-into-bot", |d, window, cx| d.open_turn_into_bot("au5", window, cx)),
    ("botlist-new", |d, window, cx| d.open(Overlay::NewBot, window, cx)),
    ("botlist-new-in-folder", |d, window, cx| d.open_new_bot_in(Some("team-android".into()), window, cx)),
    ("botlist-edit-look", |d, window, cx| d.open_edit_look("bot_captain", window, cx)),
    ("board-filed-by-menu", |d, _, cx| {
        d.board.update(cx, |b, _| b.toggle_menu(crate::board::Menu::FilterIn(FilterCat::Filer), None));
        cx.notify();
    }),
    ("board-filed-by", |d, _, cx| {
        d.board.update(cx, |b, _| b.filters.filer.toggle(FiledBy::AnyBot));
        d.board_changed(cx);
        cx.notify();
    }),
    ("board-ticket-bot", |d, window, cx| d.edit_ticket("t3", window, cx)),
    ("board-card-menu-todo", |d, _, cx| {
        d.board.update(cx, |b, _| b.toggle_menu(crate::board::Menu::Card { id: "t1".into(), at: point(px(700.), px(300.)), sub: None }, None));
        cx.notify();
    }),
    ("board-ask-bot", |d, _, cx| {
        d.board.update(cx, |b, _| b.toggle_menu(crate::board::Menu::AskBot { id: "t1".into(), at: point(px(700.), px(300.)) }, None));
        cx.notify();
    }),
    ("botlist-host-send", |d, _, cx| {
        if let Some(home) = d.shown_bot().map(|b| b.home_agent_id) {
            d.chat_command(&home, chat::Command::Send("Hold this for devbox".into()), cx);
        }
    }),
    ("botlist-computers", |d, _, cx| {
        d.open_manage(Some(Group::Access), cx);
        d.bot_screens.menu = Some(crate::bots::manage::Menu::Computer);
    }),
    ("botlist-delete", |d, window, cx| {
        if let Some(bot) = d.shown_bot() {
            d.ask_delete_bot(&bot.id, window, cx);
        }
    }),
];

fn show_task(d: &mut Desktop, bot: &str, task: &str, window: &mut Window, cx: &mut Context<Desktop>) {
    d.open_task_at(TaskKey::new(bot, task), window, cx);
}
