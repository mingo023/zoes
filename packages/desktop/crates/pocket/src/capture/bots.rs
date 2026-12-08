use super::Step;
use crate::bots::inspector::View;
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
    ("botlist-soul", |d, _, cx| d.change_inspector(|i| i.show(View::Soul), cx)),
    ("botlist-new", |d, window, cx| d.open(Overlay::NewBot, window, cx)),
    ("botlist-new-template", |d, window, cx| d.open_new_bot_from(&TEMPLATES[3], window, cx)),
    ("botlist-delete", |d, window, cx| {
        if let Some(bot) = d.shown_bot() {
            d.ask_delete_bot(&bot.id, window, cx);
        }
    }),
];
