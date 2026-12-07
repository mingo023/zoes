use super::Step;
use crate::automations::Menu;
use crate::bots::activity::logic::Filter;
use crate::bots::inspector::View;
use crate::bots::wakes::Wake;
use crate::desktop::chrome::Overlay;
use crate::modals::new_bot::draft::TEMPLATES;

pub(super) const STEPS: &[(&str, Step)] = &[
    ("botlist", |d, window, cx| d.open_bots(window, cx)),
    ("botlist-captain", |d, window, cx| d.open_bot("bot_captain", window, cx)),
    ("botlist-paused", |d, window, cx| d.open_bot("bot_seo", window, cx)),
    ("botlist-starting", |d, window, cx| d.open_bot("bot_dev", window, cx)),
    ("botlist-menu", |d, _, cx| {
        d.bot_screens.menu = true;
        cx.notify();
    }),
    ("botlist-activity", |d, _, cx| d.change_inspector(|i| i.show(View::Activity), cx)),
    ("botlist-activity-filter", |d, _, cx| d.bot_screens.activity.update(cx, |a, cx| a.capture_menu(cx))),
    ("botlist-activity-attention", |d, _, cx| d.bot_screens.activity.update(cx, |a, cx| a.capture_filter(Filter::Attention, cx))),
    ("botlist-activity-run", |d, _, cx| d.bot_screens.activity.update(cx, |a, cx| a.capture_preview("run:wake_au7_1", cx))),
    ("botlist-activity-failed-run", |d, _, cx| d.bot_screens.activity.update(cx, |a, cx| a.capture_preview("run:wake_au7_2", cx))),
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
    ("botlist-wake-ticket", |d, window, cx| d.open_wake_editor("bot_captain", Some(Wake::Ticket), window, cx)),
    ("botlist-automations", |d, window, cx| d.open_automations(window, cx)),
    ("botlist-automation-menu", |d, window, cx| d.automations.update(cx, |a, cx| a.set_menu(Some(Menu::More(0)), window, cx))),
    ("botlist-turn-into-bot", |d, window, cx| d.open_turn_into_bot("au5", window, cx)),
    ("botlist-new", |d, window, cx| d.open(Overlay::NewBot, window, cx)),
    ("botlist-new-template", |d, window, cx| d.open_new_bot_from(&TEMPLATES[3], window, cx)),
    ("botlist-delete", |d, window, cx| {
        if let Some(bot) = d.shown_bot() {
            d.ask_delete_bot(&bot.id, window, cx);
        }
    }),
];
