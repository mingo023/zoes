//! Capture steps for the bots.v2 screens, run against `.ui-review/fixture/fixture.ts` with `FIXTURE_BOTS_V2`
//! (`botlist*` names in capture.sh). Each slice of the generic bots work appends its own steps here.

use super::Step;

pub(super) const STEPS: &[(&str, Step)] = &[
    ("botlist", |d, window, cx| d.open_bots(window, cx)),
    ("botlist-new-menu", |d, _, cx| d.bot_list.update(cx, |l, cx| l.set_menu(Some(crate::bots::list::Menu::New), cx))),
    // Release captain's fold: its Home chat with the Dev and QA it delegated to under it.
    ("botlist-unfold", |d, _, cx| d.bot_list.update(cx, |l, cx| l.toggle_fold("bot_captain", cx))),
    ("botlist-select-seo", |d, _, cx| d.open_bot("bot_seo", cx)),
];
