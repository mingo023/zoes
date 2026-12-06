//! Capture steps for the bots.v2 screens, run against `.ui-review/fixture/fixture.ts` with `FIXTURE_BOTS_V2`
//! (`botlist*` names in capture.sh). Each slice of the generic bots work appends its own steps here.

use super::Step;
use crate::bot_home::logic::BotSide;

pub(super) const STEPS: &[(&str, Step)] = &[
    ("botlist", |d, window, cx| d.open_bots(window, cx)),
    ("botlist-new-menu", |d, _, cx| d.bot_list.update(cx, |l, cx| l.set_menu(Some(crate::bots::list::Menu::New), cx))),
    // Release captain's fold: its Home chat with the Dev and QA it delegated to under it.
    ("botlist-unfold", |d, _, cx| d.bot_list.update(cx, |l, cx| l.toggle_fold("bot_captain", cx))),
    ("botlist-select-seo", |d, _, cx| d.open_bot("bot_seo", cx)),
    // Release captain (bot_captain): Home chat `fix` waiting on the owner, Dev's and QA's sessions under it, an automation.
    ("botlist-home", |d, _, cx| d.open_bot("bot_captain", cx)),
    ("botlist-home-connectors", |d, _, cx| {
        d.bot_home.side = BotSide::Connectors;
        d.sidebar.update(cx, |s, cx| s.set_panel_open(true, cx));
    }),
    ("botlist-home-files", |d, _, cx| {
        d.bot_home.side = BotSide::Files;
        d.sidebar.update(cx, |s, cx| s.set_panel_open(true, cx));
    }),
    // A second press on the shown tab collapses the panel.
    ("botlist-home-collapse", |d, _, cx| {
        let side = d.bot_home.side;
        d.pick_bot_side(side, cx);
    }),
    // Dev: listed with no Home chat, not paused: one bot.open goes out and the tab says it is starting.
    ("botlist-home-starting", |d, _, cx| d.open_bot("bot_dev", cx)),
    // SEO watcher: paused with no Home chat: no bot.open, the Paused line and Resume.
    ("botlist-home-paused", |d, _, cx| d.open_bot("bot_seo", cx)),
];
