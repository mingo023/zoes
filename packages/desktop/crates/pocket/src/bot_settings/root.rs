//! The settings root (Orca §4, what Phase 1 backs): the name, Agent, Soul and memory, Access and the bot's own skills.

use super::logic::{ACCESSES, Change, EFFORTS, Identity, MODELS, NO_SKILLS, SkillState, identities, shown_identity, skill_rows, skills_title, waiting};
use super::{BotSettings, BotSettingsEvent, Menu};
use crate::bots::roster::face;
use crate::modals::github_identity::own_login_warning;
use crate::models::effort_label;
use crate::settings::{action, card, group, row, titled_with};
use gpui_kit::component::input::Input;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;

const MODEL_HINT: &str = "A new model applies to new conversations; the Home chat keeps its current one.";
const ACCESS_HINT: &str = "The starting permission for new sessions. Anything beyond it asks in the session.";
const ACTIVE_HINT: &str = "A paused bot starts nothing until you turn it back on.";

fn label_of<'a>(choices: &'a [(String, String)], value: &'a str) -> &'a str {
    choices.iter().find(|(v, _)| v == value).map_or(value, |(_, l)| l.as_str())
}

fn identity_hint(i: Identity) -> &'static str {
    match i {
        Identity::App => "Pushes, comments and pull requests come from the GitHub App.",
        Identity::Owner => "Pushes, comments and pull requests go out under your own GitHub login.",
        Identity::Inherit => "Follows the GitHub identity of the group a job comes through.",
    }
}

impl BotSettings {
    fn pick(&mut self, menu: Menu, value: String, cx: &mut Context<Self>) {
        self.menu = None;
        let change = match menu {
            Menu::Model => Change::Model(value),
            Menu::Effort => Change::Effort(value),
            Menu::Access => Change::Access(value),
            Menu::Identity => {
                self.ask_own_login(false, cx);
                Change::Identity(Identity::of(&value))
            }
        };
        self.change(change, cx);
    }

    /// A settings button showing the chosen value, opening `menu`'s choices under it.
    fn menu_button(&self, menu: Menu, choices: Vec<(String, String)>, chosen: &str, cx: &mut Context<Self>) -> Div {
        let open = self.menu == Some(menu);
        let label = div().flex().items_center().gap(px(4.)).child(div().max_w(px(160.)).truncate().child(label_of(&choices, chosen).to_string())).child(icon(
            "chevron-down",
            11.,
            TEXT_3,
        ));
        let trigger = ui::popover_trigger(action(menu.id(), label), open, cx.listener(move |this, _: &MouseDownEvent, _, cx| this.open_menu(menu, cx)));
        let wrap = div().relative().child(trigger);
        if !open {
            return wrap;
        }
        let rows = choices.into_iter().enumerate().map(|(i, (value, label))| {
            let chosen = value == chosen;
            ui::menu_pick((menu.id(), i), div(), &label, chosen).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.pick(menu, value.clone(), cx)))
        });
        let list = ui::pop(div().occlude().w(px(220.)).p(px(4.)).rounded(px(10.)).flex().flex_col()).children(rows).on_mouse_down_out(cx.listener(
            |this, _: &MouseDownEvent, _, cx| {
                this.menu = None;
                cx.notify();
            },
        ));
        wrap.child(ui::dropdown_right(30., ui::menu_in(SharedString::from(format!("{}-in", menu.id())), list)))
    }

    fn open_button(&self, id: impl Into<ElementId>, label: &'static str, ev: BotSettingsEvent, cx: &mut Context<Self>) -> Stateful<Div> {
        action(id, label).on_click(cx.listener(move |_, _: &ClickEvent, _, cx| cx.emit(ev.clone())))
    }

    pub(super) fn root_view(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let roster = self.roster.clone();
        let Some(bot) = self.bot.as_deref().and_then(|id| roster.bot(id)) else { return div().into_any_element() };
        let id = bot.id.clone();
        let strings = |xs: &[(&str, &str)]| xs.iter().map(|(v, l)| (v.to_string(), l.to_string())).collect::<Vec<_>>();
        // The same face the bot list shows: initials, or its emoji.
        let f = face(bot);
        let face = if bot.avatar.is_empty() { ui::avatar(&f, 32.).text_size(px(13.)).into_any_element() } else { ui::emoji(&f, 24.) };
        let header = div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(div().flex().items_center().gap(px(10.)).child(face).child(div().flex_1().min_w_0().text_size(px(15.)).child(Input::new(&self.name))))
            .when_some(self.name_error.clone(), |d, why| d.child(div().text_size(px(12.)).text_color(FAILED).child(why)));

        let accesses: Vec<(String, String)> = ACCESSES.iter().map(|(v, l, _)| (v.to_string(), l.to_string())).collect();
        let efforts: Vec<(String, String)> = EFFORTS.iter().map(|e| (e.to_string(), effort_label(e))).collect();
        let active = div().id("bot-settings-active").cursor_pointer().child(ui::toggle("bot-settings-active-toggle", !bot.paused)).on_click(cx.listener({
            let on = bot.paused;
            move |this, _: &ClickEvent, _, cx| this.change(Change::Active(on), cx)
        }));
        let agent = group(
            "Agent",
            vec![
                row("Model", Some(MODEL_HINT), self.menu_button(Menu::Model, strings(&MODELS), &bot.model, cx)),
                row("Effort", None, self.menu_button(Menu::Effort, efforts, &bot.effort, cx)),
                row("Permissions", Some(ACCESS_HINT), self.menu_button(Menu::Access, accesses, &bot.access, cx)),
                row("Active", Some(ACTIVE_HINT), active),
            ],
        );

        let file = |path: &str| BotSettingsEvent::OpenFile { bot: id.clone(), path: path.into() };
        let soul = group(
            "Soul and memory",
            vec![
                row("Soul", Some("Who it is and how it works."), self.open_button("bot-settings-soul", "Open", file("SOUL.md"), cx)),
                row("Memory", Some("What it keeps between chats."), self.open_button("bot-settings-memory", "Open", file("MEMORY.md"), cx)),
            ],
        );

        // While asking about own login, My login shows chosen with its tick; the tick is the owner's yes.
        let chosen = if self.asking_own_login { Identity::Owner } else { shown_identity(bot, &roster.groups) };
        let choices = identities(bot, &roster.groups).into_iter().map(|(i, l)| (i.wire().to_string(), l)).collect();
        let owner = id.clone();
        let warning = (chosen == Identity::Owner).then(|| {
            own_login_warning(
                self.asking_own_login.then_some(("bot-own-login-ack", false)),
                false,
                move |this: &mut Self, cx| {
                    this.ask_own_login(false, cx);
                    cx.emit(BotSettingsEvent::OwnLogin { bot: owner.clone() });
                },
                cx,
            )
        });
        let identity = div()
            .flex()
            .flex_col()
            .child(row("GitHub identity", Some(identity_hint(chosen)), self.menu_button(Menu::Identity, choices, chosen.wire(), cx)))
            .children(warning.map(|w| div().px(px(14.)).pb(px(12.)).child(w)));
        let access = group("Access", vec![identity]);

        let skills = roster.skills.get(&id).map(Vec::as_slice).unwrap_or_default();
        let rows = skill_rows(&id, skills, &roster.drafts);
        let count = waiting(&rows);
        let skill_rows: Vec<Div> = if rows.is_empty() {
            vec![row(NO_SKILLS, None, div())]
        } else {
            rows.into_iter()
                .enumerate()
                .map(|(i, r)| {
                    let hint = r.hint();
                    let (label, ev) = match (&r.state, r.path()) {
                        (SkillState::Proposed { draft, .. }, _) => ("Review", BotSettingsEvent::OpenDraft { bot: id.clone(), draft: draft.clone() }),
                        (SkillState::Unapproved { .. }, Some(path)) => ("Review", file(&path)),
                        (_, path) => ("Open", file(&path.unwrap_or_default())),
                    };
                    row(r.name.clone(), Some(hint.as_str()), self.open_button(("bot-settings-skill", i), label, ev, cx))
                })
                .collect()
        };
        let skills = titled_with(
            &skills_title(&bot.name),
            (count > 0).then(|| div().child(ui::count_badge(count).relative().top(px(0.)).right(px(0.)))),
            card(skill_rows),
        );

        // The column sits in its own box, as Settings' body does: a flex column that scrolls shrinks its clipped cards to
        // fit, so the page never scrolls to the last skill.
        let column = div()
            .w_full()
            .px(px(14.))
            .py(px(10.))
            .flex()
            .flex_col()
            .gap(px(20.))
            .child(ui::link("bot-settings-back", "Back to Home").on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.back(cx))))
            .child(header)
            .child(agent)
            .child(soul)
            .child(access)
            .child(skills);
        let page = div().id("bot-settings-root").track_scroll(&self.scroll).size_full().overflow_y_scroll().child(column);

        // The panel's header shares its column, so the wrapper must shrink as a scroll area does (`overflow_hidden`
        // makes its minimum height zero); at a full 100% its last row sat under the panel's bottom edge.
        div().relative().size_full().overflow_hidden().child(page).into_any_element()
    }
}
