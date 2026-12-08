use super::Step;
use crate::automations::Menu;
use crate::board::logic::{FiledBy, FilterCat};
use crate::bots::activity::logic::Filter;
use crate::bots::inspector::View;
use crate::bots::soul::Menu as SoulMenu;
use crate::bots::wakes::Wake;
use crate::bots::wakes::form::Kind;
use crate::modals::new_bot::draft::TEMPLATES;
use gpui_kit::{point, px};

pub(super) const STEPS: &[(&str, Step)] = &[
    ("botlist", |d, window, cx| d.open_bots(window, cx)),
    ("botlist-captain", |d, window, cx| d.open_bot("bot_captain", window, cx)),
    ("botlist-planner", |d, window, cx| d.open_bot("bot_planner", window, cx)),
    ("botlist-paused", |d, window, cx| d.open_bot("bot_seo", window, cx)),
    ("botlist-starting", |d, window, cx| d.open_bot("bot_dev", window, cx)),
    ("botlist-menu", |d, _, cx| d.show_bot_menu("bot_captain", point(px(150.), px(170.)), cx)),
    ("botlist-menu-paused", |d, _, cx| d.show_bot_menu("bot_seo", point(px(150.), px(300.)), cx)),
    ("botlist-unread", |d, window, cx| d.bot_screens.list.update(cx, |l, cx| l.capture_view(true, "", &[], window, cx))),
    ("botlist-search", |d, window, cx| d.bot_screens.list.update(cx, |l, cx| l.capture_view(false, "plan", &[], window, cx))),
    ("botlist-folded", |d, window, cx| d.bot_screens.list.update(cx, |l, cx| l.capture_view(false, "", &["app-android"], window, cx))),
    ("botlist-activity", |d, _, cx| d.change_inspector(|i| i.show(View::Activity), cx)),
    ("botlist-activity-filter", |d, _, cx| d.bot_screens.activity.update(cx, |a, cx| a.capture_menu(cx))),
    ("botlist-activity-attention", |d, _, cx| d.bot_screens.activity.update(cx, |a, cx| a.capture_filter(Filter::Attention, cx))),
    ("botlist-activity-run", |d, _, cx| d.bot_screens.activity.update(cx, |a, cx| a.capture_preview("run:wake_au7_1", cx))),
    ("botlist-activity-failed-run", |d, _, cx| d.bot_screens.activity.update(cx, |a, cx| a.capture_preview("run:wake_au7_2", cx))),
    ("botlist-settings", |d, _, cx| d.change_inspector(|i| i.show(View::Settings), cx)),
    ("botlist-settings-face", |d, _, cx| d.bot_screens.soul.update(cx, |s, cx| s.capture_menu(SoulMenu::Face, cx))),
    ("botlist-settings-model", |d, _, cx| d.bot_screens.soul.update(cx, |s, cx| s.capture_menu(SoulMenu::Model, cx))),
    ("botlist-settings-codework", |d, _, cx| d.bot_screens.soul.update(cx, |s, cx| s.capture_menu(SoulMenu::CodeWork, cx))),
    ("botlist-settings-skills", |d, _, cx| d.change_inspector(|i| i.show(View::Skills), cx)),
    ("botlist-chat-typed", |d, window, cx| d.set_chat_text("Can you take the pricing page next?", window, cx)),
    ("botlist-create-error", |d, _, cx| {
        d.bot_screens.new_bot.update(cx, |f, cx| {
            f.error = Some("A bot needs a name.".into());
            cx.notify()
        })
    }),
    ("botlist-create-project-menu", |d, _, cx| {
        d.bot_screens.new_bot.update(cx, |f, cx| {
            f.project_menu = true;
            cx.notify()
        })
    }),
    ("botlist-soul", |d, _, cx| d.change_inspector(|i| i.show(View::Soul), cx)),
    ("botlist-memory", |d, _, cx| d.change_inspector(|i| i.show(View::Memory), cx)),
    ("botlist-memory-history", |d, _, cx| {
        d.bot_screens.memory.update(cx, |m, cx| {
            m.history = true;
            cx.notify();
        })
    }),
    ("botlist-wakes", |d, _, cx| d.change_inspector(|i| i.show(View::Wakes), cx)),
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
    ("botlist-new", |d, window, cx| d.open_create_bot(None, window, cx)),
    ("botlist-new-template", |d, window, cx| d.open_create_bot(Some(&TEMPLATES[3]), window, cx)),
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
    ("botlist-delete", |d, window, cx| {
        if let Some(bot) = d.shown_bot() {
            d.ask_delete_bot(&bot.id, window, cx);
        }
    }),
];
