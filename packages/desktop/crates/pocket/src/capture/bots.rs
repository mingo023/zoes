//! Capture steps for the bots.v2 screens, run against `.ui-review/fixture/fixture.ts` with `FIXTURE_BOTS_V2`
//! (`botlist*` names in capture.sh). Each slice of the generic bots work appends its own steps here.

use super::Step;
use crate::bot_home::BotHomeEvent;
use crate::bot_home::connector_form::ConnectorFormEvent;
use crate::bot_home::logic::BotSide;
use crate::desktop::Desktop;
use crate::desktop::chrome::Overlay;
use crate::modals::new_bot::Menu;
use crate::modals::new_bot::draft::Identity;
use crate::modals::new_group::Menu as GroupMenu;
use agents::bots::BotError;
use gpui_kit::*;
use theme::PIXEL_PACK;

pub(super) const STEPS: &[(&str, Step)] = &[
    ("botlist", |d, window, cx| d.open_bots(window, cx)),
    ("botlist-new-menu", |d, _, cx| d.bot_screens.bot_list.update(cx, |l, cx| l.set_menu(Some(crate::bots::list::Menu::New), cx))),
    // Release captain's fold: its Home chat with the Dev and QA it delegated to under it.
    ("botlist-unfold", |d, _, cx| d.bot_screens.bot_list.update(cx, |l, cx| l.toggle_fold("bot_captain", cx))),
    ("botlist-select-seo", |d, _, cx| d.open_bot("bot_seo", cx)),
    // Release captain (bot_captain): Home chat `fix` waiting on the owner, Dev's and QA's sessions under it, an automation.
    // Its panel open on Activity, as the Home tab shows it; `botlist-home-collapse` then shuts it to the rail.
    ("botlist-home", |d, _, cx| {
        d.open_bot("bot_captain", cx);
        d.bot_screens.bot_home.side = BotSide::Activity;
        d.sidebar.update(cx, |s, cx| s.set_panel_open(true, cx));
    }),
    ("botlist-home-connectors", |d, _, cx| {
        d.bot_screens.bot_home.side = BotSide::Connectors;
        d.sidebar.update(cx, |s, cx| s.set_panel_open(true, cx));
    }),
    ("botlist-home-files", |d, _, cx| {
        d.bot_screens.bot_home.side = BotSide::Files;
        d.sidebar.update(cx, |s, cx| s.set_panel_open(true, cx));
    }),
    // A second press on the shown tab collapses the panel.
    ("botlist-home-collapse", |d, _, cx| {
        let side = d.bot_screens.bot_home.side;
        d.pick_bot_side(side, cx);
    }),
    // Dev: listed with no Home chat, not paused: one bot.open goes out and the tab says it is starting.
    ("botlist-home-starting", |d, _, cx| d.open_bot("bot_dev", cx)),
    // SEO watcher: paused with no Home chat: no bot.open, the Paused line and Resume.
    ("botlist-home-paused", |d, _, cx| d.open_bot("bot_seo", cx)),
    // Task 64: the Connectors tab's Add connector sheet and Remove confirm, run after botlist-home-paused (SEO watcher
    // lists github and search-console). A connector named "…_gone" is refused by the fixture.
    ("botlist-connector-add", |d, window, cx| {
        d.bot_screens.bot_home.side = BotSide::Connectors;
        d.on_bot_home_event(&BotHomeEvent::AddConnector, window, cx);
    }),
    ("botlist-connector-filled", |d, window, cx| {
        d.bot_screens.bot_home.connector_form.update(cx, |f, cx| {
            f.fill_for_capture("rank-tracker", "npx -y rank-tracker-mcp", &[("RANK_KEY", "k-123", true), ("REGION", "eu", false)], window, cx)
        });
    }),
    ("botlist-connector-url", |d, window, cx| {
        d.bot_screens
            .bot_home
            .connector_form
            .update(cx, |f, cx| f.fill_for_capture("linear", "https://mcp.linear.app/mcp", &[("Authorization", "Bearer lin_123", true)], window, cx));
    }),
    ("botlist-connector-problem", |d, window, cx| {
        d.bot_screens.bot_home.connector_form.update(cx, |f, cx| f.fill_for_capture("anywhere", "npx", &[], window, cx));
    }),
    ("botlist-connector-refused", |d, window, cx| {
        d.bot_screens.bot_home.connector_form.update(cx, |f, cx| f.fill_for_capture("search-console_gone", "npx", &[], window, cx));
        d.on_connector_form(&ConnectorFormEvent::Submit, window, cx);
    }),
    ("botlist-connector-remove", |d, window, cx| d.on_bot_home_event(&BotHomeEvent::RemoveConnector("github".into()), window, cx)),
    // Release captain's card: "Permission needed", "1 thing needs you", its ask, Review, Open Release captain's Home.
    ("botlist-hover-captain", |d, _, cx| d.bot_screens.bot_list.update(cx, |l, cx| l.show_card("bot_captain", cx))),
    ("botlist-context-captain", |d, _, cx| {
        let menu = crate::bots::list::Menu::Bot { id: "bot_captain".into(), at: bot_row_at(d, "bot_captain") };
        d.bot_screens.bot_list.update(cx, |l, cx| l.set_menu(Some(menu), cx));
    }),
    // SEO watcher is paused: its menu offers Resume bot.
    ("botlist-context-seo", |d, _, cx| {
        let menu = crate::bots::list::Menu::Bot { id: "bot_seo".into(), at: bot_row_at(d, "bot_seo") };
        d.bot_screens.bot_list.update(cx, |l, cx| l.set_menu(Some(menu), cx));
    }),
    ("botlist-context-group", |d, _, cx| {
        let menu = crate::bots::list::Menu::Group { id: "team-android".into(), at: group_row_at(d, "team-android") };
        d.bot_screens.bot_list.update(cx, |l, cx| l.set_menu(Some(menu), cx));
    }),
    ("botlist-rename-planner", |d, window, cx| d.start_bot_rename(crate::bots::list::Named::Bot("bot_planner".into()), window, cx)),
    ("botlist-pause-planner", |d, window, cx| d.bot_action("bot_planner", crate::bots::roster::BotAction::Pause, window, cx)),
    ("botlist-delete-seo", |d, _, cx| d.ask(crate::desktop::chrome::Confirm::DeleteBot("bot_seo".into()), cx)),
    ("botlist-delete-group", |d, _, cx| d.ask(crate::desktop::chrome::Confirm::DeleteGroup("team-android".into()), cx)),
    ("botlist-save-template", |d, window, cx| d.ask_save_template("team-android", window, cx)),
    // The sheet's Save, as pressing it does.
    ("botlist-save-template-send", |d, window, cx| d.save_template(window, cx)),
    // U4: Release captain's soul in Bot Home's panel, read (the Files tab's open).
    ("bot-soul", |d, window, cx| {
        bot_panel(d, "bot_captain", window, cx);
        d.open_bot_file("bot_captain", "SOUL.md", window, cx);
    }),
    // The soul in Edit.
    ("bot-soul-edit", |d, _, cx| d.bot_screens.bot_settings.update(cx, |s, cx| s.edit_for_capture(true, cx))),
    // Typed into and saved (the blur's save): with FIXTURE_BOT_FILE_STALE the bar asks Keep mine / Use theirs.
    ("bot-soul-type", |d, window, cx| {
        d.bot_screens.bot_settings.update(cx, |s, cx| s.type_for_capture("# Release captain\n\nI ship on Tuesdays.", window, cx))
    }),
    // An empty memory index.
    ("bot-memory", |d, window, cx| {
        bot_panel(d, "bot_captain", window, cx);
        d.open_bot_file("bot_captain", "MEMORY.md", window, cx);
    }),
    // A skill file not approved yet: read only, Approve / Reject.
    ("bot-skill-file", |d, window, cx| {
        bot_panel(d, "bot_captain", window, cx);
        d.open_bot_file("bot_captain", "skills/hotfix/SKILL.md", window, cx);
    }),
    ("botlist-new", |d, window, cx| d.open(Overlay::NewBot, window, cx)),
    ("botlist-new-errors", |d, window, cx| {
        d.open(Overlay::NewBot, window, cx);
        d.bot_screens.bot_forms.new_bot.update(cx, |f, cx| f.submit(cx));
    }),
    ("botlist-new-filled", |d, window, cx| {
        d.open(Overlay::NewBot, window, cx);
        d.bot_screens.bot_forms.new_bot.update(cx, |f, cx| {
            f.fill("SEO watcher", "Watches our search rankings every morning and tells me what moved and why.", window, cx);
            f.draft.avatar = Some(PIXEL_PACK[3].0.to_string());
        });
    }),
    ("botlist-new-project-menu", |d, window, cx| {
        d.open(Overlay::NewBot, window, cx);
        d.bot_screens.bot_forms.new_bot.update(cx, |f, cx| f.set_menu(Some(Menu::Project), cx));
    }),
    ("botlist-new-own-login", |d, window, cx| {
        d.open(Overlay::NewBot, window, cx);
        d.bot_screens.bot_forms.new_bot.update(cx, |f, cx| {
            f.fill("Scout", "", window, cx);
            f.draft.identity = Identity::Owner;
            f.submit(cx);
        });
    }),
    // The fixture answers a bot.create named "Taken" with bot_exists.
    ("botlist-new-taken", |d, window, cx| {
        d.open(Overlay::NewBot, window, cx);
        d.bot_screens.bot_forms.new_bot.update(cx, |f, cx| {
            f.fill("Taken", "", window, cx);
            f.submit(cx);
        });
    }),
    // U4: Release captain's settings (in the Software house group, App identity, opus, high, full).
    ("bot-settings", |d, window, cx| {
        bot_panel(d, "bot_captain", window, cx);
        d.open_bot_settings("bot_captain", window, cx);
    }),
    // The fixture refuses a group id ending "_gone" with unknown_group: the toast comes through the wire.
    ("bots-error-gone-group", |d, _, _| _ = d.outbox.local.group_open("grp_gone")),
    // A refusal with no code and no words: Orca's fallback line.
    ("bots-error-fallback", |d, window, cx| {
        let e = BotError { request: "botreq-capture".into(), code: "spawn_failed".into(), ..Default::default() };
        d.on_bot_reply("botreq-capture", Some(&e), window, cx);
    }),
    // Scout's Home session is writing its first message.
    ("botlist-first-chat", |d, window, cx| {
        d.open_bots(window, cx);
        d.open_bot("bot_scout", cx);
    }),
    // Nova's Home session exited before its first message.
    ("botlist-first-chat-failed", |d, window, cx| {
        d.open_bots(window, cx);
        d.open_bot("bot_nova", cx);
    }),
    ("botlist-first-chat-details", |d, window, cx| {
        d.open_bots(window, cx);
        d.open_bot("bot_nova", cx);
        d.bot_screens.first_chats.details.insert("bot_nova".into());
    }),
    ("bot-settings-model-menu", |d, _, cx| d.bot_screens.bot_settings.update(cx, |s, cx| s.open_menu(crate::bot_settings::Menu::Model, cx))),
    // The warning box sits under GitHub identity, near the page's end.
    ("bot-settings-own-login", |d, _, cx| {
        d.bot_screens.bot_settings.update(cx, |s, cx| {
            s.ask_own_login(true, cx);
            s.scroll_to_end(cx);
        })
    }),
    // The end of the settings page: the bot's own skills.
    ("bot-settings-scroll-end", |d, _, cx| d.bot_screens.bot_settings.update(cx, |s, cx| s.scroll_to_end(cx))),
    // Planner is in no group: no "Group default", and no skills.
    ("bot-settings-standalone", |d, window, cx| {
        bot_panel(d, "bot_planner", window, cx);
        d.open_bot_settings("bot_planner", window, cx);
    }),
    // The skill Release captain proposed, opened from its row.
    ("bot-skill-draft", |d, window, cx| d.open_bot_draft("bot_captain", "drf_skill", window, cx)),
    ("bots-group-new", |d, window, cx| d.open_new_group(None, window, cx)),
    // Pressing Create with nothing picked.
    ("bots-group-errors", |d, window, cx| {
        d.open_new_group(None, window, cx);
        d.bot_screens.bot_groups.form.update(cx, |f, cx| f.submit(cx));
    }),
    // Two bots picked: the Name placeholder suggests "Release captain & SEO watcher"; Release captain leads.
    ("bots-group-picked", |d, window, cx| {
        new_group(d, window, cx);
        d.bot_screens.bot_groups.form.update(cx, |f, cx| {
            f.toggle_pick("bot_captain", window, cx);
            f.toggle_pick("bot_seo", window, cx);
            f.draft.lead = Some("bot_captain".into());
        });
    }),
    ("bots-group-lead-menu", |d, window, cx| {
        new_group(d, window, cx);
        d.bot_screens.bot_groups.form.update(cx, |f, cx| {
            f.toggle_pick("bot_captain", window, cx);
            f.toggle_pick("bot_seo", window, cx);
            f.set_menu(Some(GroupMenu::Lead), cx);
        });
    }),
    // Own login without the tick: the warning, its tick in red, the line in the footer.
    ("bots-group-own-login", |d, window, cx| {
        new_group(d, window, cx);
        d.bot_screens.bot_groups.form.update(cx, |f, cx| {
            f.toggle_pick("bot_planner", window, cx);
            f.toggle_pick("bot_seo", window, cx);
            f.draft.identity = Identity::Owner;
            f.submit(cx);
        });
    }),
    // pocketd answers a create with unknown_bot: the form says a pick was deleted.
    ("bots-group-gone", |d, window, cx| {
        new_group(d, window, cx);
        d.bot_screens.bot_groups.form.update(cx, |f, cx| {
            f.toggle_pick("bot_planner", window, cx);
            f.toggle_pick("bot_seo", window, cx);
            f.sent("botreq-capture".into(), cx);
        });
        let e = BotError { request: "botreq-capture".into(), code: agents::bots::UNKNOWN_BOT.into(), ..Default::default() };
        d.on_bot_reply("botreq-capture", Some(&e), window, cx);
    }),
    // The Software house template with its members ticked (U3's fixture template); run after `botlist-templates`, whose
    // template.list reply holds it.
    ("bots-group-template", |d, window, cx| d.open_new_group(Some("software-house".into()), window, cx)),
    ("bots-group-manage", |d, window, cx| d.manage_group("team-android", window, cx)),
    // The row menu's Manage members… opens task 61's dialog on the group.
    ("bots-group-menu-manage", |d, window, cx| d.group_action("team-android", crate::bots::roster::GroupAction::Members, window, cx)),
    // The fixture acks template.save: the toast names the new template.
    ("bots-template-saved", |d, _, cx| d.save_group_as_template("team-android", "Android crew", cx)),
    ("botlist-templates", |d, window, cx| d.open(Overlay::BotTemplates, window, cx)),
    ("botlist-templates-blank", |d, window, cx| {
        d.open(Overlay::BotTemplates, window, cx);
        d.bot_screens.bot_forms.templates.update(cx, |g, cx| g.select(0, cx));
    }),
    // The fixture's one-member user template, with a connector, so "Needs setup" shows.
    ("botlist-templates-seo", |d, window, cx| {
        d.open(Overlay::BotTemplates, window, cx);
        d.bot_screens.bot_forms.templates.update(cx, |g, cx| g.query("seo", window, cx));
        d.bot_screens.bot_forms.templates.update(cx, |g, cx| g.select(0, cx));
    }),
    ("botlist-templates-none", |d, window, cx| {
        d.open(Overlay::BotTemplates, window, cx);
        d.bot_screens.bot_forms.templates.update(cx, |g, cx| g.query("zzz", window, cx));
    }),
    // Run after `botlist-templates`, once the fixture's template.list reply has landed: Use on the SEO watcher template.
    ("botlist-new-from-template", |d, window, cx| {
        let gallery = d.bot_screens.bot_forms.templates.clone();
        d.on_gallery_event(&gallery, &crate::modals::bot_templates::GalleryEvent::Use("tpl_seo".into()), window, cx);
    }),
    // The Planner's Home chat (ios-pm) with its two proposals: one open, one created.
    ("botlist-proposal", |d, _, cx| d.open_bot("bot_planner", cx)),
];

/// The Bots screen on `bot`'s Home with its panel open: the steps that open a file or the settings in that panel start here.
fn bot_panel(d: &mut Desktop, bot: &str, window: &mut Window, cx: &mut Context<Desktop>) {
    d.open_bots(window, cx);
    d.open_bot(bot, cx);
    d.sidebar.update(cx, |s, cx| s.set_panel_open(true, cx));
}

/// A blank New group form handed the roster as its first frame hands it, so picks made before that frame are named.
fn new_group(d: &mut Desktop, window: &mut Window, cx: &mut Context<Desktop>) {
    d.open_new_group(None, window, cx);
    _ = d.new_group_view(cx);
}

/// The bot list's geometry with every fold shut: under the title bar, its hairline and the "Bots" head, a filled box
/// (4px padding, 2px gaps) of 60px bot cards (10px padding, two lines of 20 and 16, a 4px gap); then, 8px below, the
/// "Groups" head and a box of nav rows.
const LIST_TOP: f32 = crate::desktop::chrome::HEADER + 0.5 + 6. + 32.;
const BOT_ROW_H: f32 = 60.;
const ROW_GAP: f32 = 2.;
/// A right-click lands on the row's name, past the rail.
const LIST_X: f32 = crate::desktop::chrome::RAIL + 90.;

/// The bot list's rows in the order it shows them.
fn shown_bots(d: &Desktop) -> Vec<crate::bots::roster::Entry> {
    crate::bots::roster::entries(&d.agents.bots.bots, &d.agents.list, &d.agents.pending)
}

/// The middle of `bot`'s row in the bot list, where a right-click on it lands.
fn bot_row_at(d: &Desktop, bot: &str) -> Point<Pixels> {
    let i = shown_bots(d).iter().position(|b| b.id == bot).unwrap_or(0) as f32;
    point(px(LIST_X), px(LIST_TOP + 4. + i * (BOT_ROW_H + ROW_GAP) + BOT_ROW_H / 2.))
}

/// The middle of `group`'s row under the bots' box.
fn group_row_at(d: &Desktop, group: &str) -> Point<Pixels> {
    let n = shown_bots(d).len() as f32;
    let bots_box = 8. + n * BOT_ROW_H + (n - 1.).max(0.) * ROW_GAP;
    let j = d.agents.bots.groups.iter().position(|g| g.id == group).unwrap_or(0) as f32;
    let top = LIST_TOP + bots_box + 8. + 32. + 4.;
    point(px(LIST_X), px(top + j * (ui::SIDEBAR_ROW_H + ROW_GAP) + ui::SIDEBAR_ROW_H / 2.))
}
