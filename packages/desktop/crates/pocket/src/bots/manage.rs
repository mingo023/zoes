//! Manage: one bot's settings on its page, in groups of which one is open at a time.

mod access;
mod activity;
mod library;
pub(crate) mod logic;
pub(crate) mod pages;
mod task_settings;
mod threads;

use super::keys::{Roving, named};
use super::rows::Rows;
use super::soul::Part;
use super::tab::Tab;
use super::writes::Write;
use crate::bots::tasks::ids::segment;
use crate::bots::tasks::small;
use crate::desktop::Desktop;
use crate::desktop::chrome::Overlay;
use crate::modals::focus::{filled_stop, stop};
use crate::region::Region;
use agents::bots::{BotError, BotInfo, BotPatch};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
pub(crate) use logic::Group;
use std::collections::HashMap;
use std::time::{Duration, Instant};
use theme::*;
use ui::nested_scroll::Wheeled;
use ui::{Look, Mood, Variant};

pub(super) const FADE: Duration = Duration::from_millis(140);
const WIDTH: f32 = 720.;
/// Below this width a value goes under its label.
pub(super) const STACKED: f32 = 520.;

/// The picker whose choices show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Menu {
    Agent,
    Computer,
    Model,
    Effort,
    Project,
}

/// What Manage lists: the bot's own settings, and all of Activity while it is open.
#[derive(Clone, Debug, PartialEq)]
enum Item {
    Profile,
    Controls,
    Group(Group),
    Activity(activity::Row),
    Delete,
}

fn settings() -> Vec<Item> {
    let groups = Group::ROWS.map(|(g, ..)| Item::Group(g));
    [Item::Profile, Item::Controls].into_iter().chain(groups).chain([Item::Delete]).collect()
}

const ENTRY: f32 = 48.;

/// The name of the record `key` in `group`, for a capture to find it by.
pub(super) fn record(group: Group, kind: &str, key: &str) -> SharedString {
    format!("manage-{group:?}-{kind}{}", segment(key)).into()
}

/// A row of such a list: its mark, a title and a line under it.
fn entry(id: impl Into<ElementId>, lead: impl IntoElement, title: String, sub: String) -> Stateful<Div> {
    let text = div()
        .flex_1()
        .min_w_0()
        .child(div().truncate().text_size(px(13.)).line_height(px(19.)).text_color(TEXT).child(title))
        .when(!sub.is_empty(), |d| d.child(div().truncate().text_size(px(12.)).line_height(px(17.)).text_color(TEXT_2).child(sub)));
    div()
        .id(id)
        .w_full()
        .h(px(ENTRY))
        .px(px(10.))
        .flex()
        .items_center()
        .gap(px(8.))
        .rounded(px(8.))
        .child(div().w(px(16.)).flex_none().flex().justify_center().child(lead))
        .child(text)
}

/// What was typed for one bot and not saved yet; none is as pocketd has it.
#[derive(Clone, Default)]
struct Drafts {
    limit: Option<String>,
    command: Option<String>,
    folder: Option<String>,
}

/// What a change to `field` of the bot is called, shown in `group`; none names the page's top.
pub(super) fn save_key(bot: &str, group: Option<Group>, field: &str) -> String {
    format!("{}/{field}", group_key(bot, group))
}

fn group_key(bot: &str, group: Option<Group>) -> String {
    let group = group.map_or("top".into(), |g| format!("{g:?}"));
    format!("manage-{bot}-{group}")
}

/// A change of `patch` alone, which what it is `of` shows.
fn save_of(bot: &str, group: Option<Group>, patch: BotPatch) -> Write {
    let fields = serde_json::to_value(&patch).ok().and_then(|v| v.as_object().map(|o| o.keys().cloned().collect::<Vec<_>>().join("+")));
    let (key, bot) = (save_key(bot, group, &fields.unwrap_or_default()), bot.to_string());
    Write::new(key, format!("save {}", group.map_or("this setting", Group::what)), move |out| out.bot_update(&bot, &patch))
}

pub(crate) struct Manage {
    pub(super) paper: Entity<Region>,
    /// The bot and page last drawn, when they came in, and how many did before them.
    shown: Option<(String, Tab, Option<pages::Page>)>,
    entered: Option<Instant>,
    entries: usize,
    /// The next page to come in was reached with the keyboard, so it shows at once.
    pub(super) still: bool,
    /// The bot the page was last drawn for, the group open on it, when it opened and how many did before it.
    bot: String,
    open: Option<Group>,
    opened: Option<Instant>,
    openings: usize,
    /// The group a link opened, scrolled to once drawn.
    reveal: Option<Group>,
    /// The group just pressed open, whose first value must end up in view.
    peek: Option<Group>,
    rows: Rows<Item>,
    /// What of each setting holds the focus, so that it stays drawn out of view.
    parts: Vec<FocusHandle>,
    pub(super) wheel: Wheeled,
    drafts: HashMap<String, Drafts>,
    limit: Entity<InputState>,
    command: Entity<InputState>,
    folder: Entity<InputState>,
    models: UniformListScrollHandle,
    model: Roving,
    projects: UniformListScrollHandle,
    project: Roving,
    purpose: FocusHandle,
    /// The automation whose runs show.
    pub(super) runs_of: Option<String>,
    pub(crate) pages: pages::Pages,
    threads: Rows<threads::RowId>,
    reads: threads::Reads,
    library: library::Library,
    agents: logic::Asked,
}

impl Manage {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Desktop>) -> (Self, Vec<Subscription>) {
        let paper = Region::new(cx, |d, window, cx| d.home_paper(window, cx));
        let mut field = |placeholder: &'static str| cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let (limit, command, folder) = (field("1"), field("pnpm test*"), field("apps/web/**"));
        let mut subs: Vec<_> = [&limit, &command, &folder].map(|input| cx.subscribe(input, Desktop::on_manage_input)).into();
        let (library, searches) = library::Library::new(window, cx);
        subs.push(searches);
        let settings = settings();
        let parts: Vec<_> = settings.iter().map(|_| cx.focus_handle()).collect();
        let manage = Self {
            paper,
            shown: None,
            entered: None,
            entries: 0,
            still: false,
            bot: String::new(),
            open: None,
            opened: None,
            openings: 0,
            reveal: None,
            peek: None,
            rows: Rows::holding(settings, &parts, cx),
            parts,
            wheel: Wheeled::default(),
            drafts: HashMap::new(),
            limit,
            command,
            folder,
            models: UniformListScrollHandle::new(),
            model: Roving::new(cx),
            projects: UniformListScrollHandle::new(),
            project: Roving::new(cx),
            purpose: cx.focus_handle().tab_stop(true),
            runs_of: None,
            pages: pages::Pages::new(cx),
            threads: Rows::new(cx),
            reads: Default::default(),
            library,
            agents: Default::default(),
        };
        (manage, subs)
    }

    /// The threads of home chat `chat` came.
    pub(crate) fn threads_came(&mut self, chat: &str) {
        self.reads.came(chat);
    }

    /// Which entrance is under way for the page about to be drawn, if one is.
    pub(super) fn entering(&mut self, bot: &str, tab: Tab, reduced: bool) -> Option<usize> {
        let now = (bot.to_string(), tab, self.pages.route.page().filter(|_| tab == Tab::Manage));
        let still = std::mem::take(&mut self.still) || reduced;
        if tab != Tab::Manage {
            self.agents = Default::default();
        }
        if self.shown.as_ref() != Some(&now) {
            self.entered = (self.shown.is_some() && !still).then(Instant::now);
            self.entries += 1;
            self.shown = Some(now);
        }
        self.entered.filter(|at| at.elapsed() < FADE).map(|_| self.entries)
    }

    fn show(&mut self, group: Option<Group>) {
        self.open = group;
        self.opened = Some(Instant::now());
        self.openings += 1;
    }

    fn draft(&mut self) -> &mut Drafts {
        self.drafts.entry(self.bot.clone()).or_default()
    }
}

/// A setting: what it is, a note under it when it needs one, and its control at the end.
fn setting(label: impl Into<SharedString>, note: Option<SharedString>, control: impl IntoElement) -> Div {
    div()
        .min_h(px(48.))
        .px(px(10.))
        .py(px(8.))
        .flex()
        .flex_wrap()
        .items_center()
        .gap_x(px(12.))
        .gap_y(px(6.))
        .child(
            div()
                .flex_1()
                .min_w(px(120.))
                .child(div().text_size(px(13.)).line_height(px(19.)).text_color(TEXT).child(label.into()))
                .children(note.map(|n| div().text_size(px(12.)).line_height(px(17.)).text_color(TEXT_2).child(n))),
        )
        .child(control)
}

/// A named part of an open group.
pub(super) fn part(label: &'static str) -> Div {
    div().px(px(10.)).pt(px(12.)).pb(px(4.)).text_size(px(12.)).line_height(px(17.)).font_weight(FontWeight::MEDIUM).text_color(TEXT_2).child(label)
}

/// A line of plain text in an open group.
pub(super) fn line(text: impl Into<SharedString>) -> Div {
    div().px(px(10.)).py(px(6.)).text_size(px(13.)).line_height(px(19.)).text_color(TEXT_2).child(text.into())
}

/// Something here that couldn't be loaded, and what tries again.
fn failed_line(text: &'static str, retry: Stateful<Div>) -> Div {
    line(text).flex().items_center().justify_between().text_color(FAILED_TEXT).child(retry)
}

impl Desktop {
    /// Opens the shown bot's Manage page, on `group` when one is named.
    pub(crate) fn open_manage(&mut self, group: Option<Group>, cx: &mut Context<Self>) {
        if let Some(bot) = self.shown_bot() {
            self.bot_screens.manage.bot = bot.id;
            self.bot_screens.manage.pages.route = Default::default();
            self.bot_screens.manage.show(group);
            self.bot_screens.manage.reveal = group;
        }
        self.show_threads(crate::bot_chat::threads::View::Home, cx);
        self.change_tab(Tab::Manage, cx);
    }

    /// ⌘,: Manage of the shown bot on the Bots page, the app's settings anywhere else.
    pub(crate) fn settings_key(&mut self, a: &crate::actions::OpenSettings, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.bot_screens.home_shown || !self.bots_narrow();
        if open && !self.on_tasks() && self.shown_bot().is_some() {
            self.open_manage(None, cx);
        } else {
            self.open_settings(a, window, cx);
        }
    }

    fn toggle_group(&mut self, group: Group, cx: &mut Context<Self>) {
        self.close_menus(cx);
        let open = (self.bot_screens.manage.open != Some(group)).then_some(group);
        self.bot_screens.manage.show(open);
        self.bot_screens.manage.peek = open;
        cx.notify();
    }

    /// Shuts the instructions, giving Edit the focus if they had it.
    pub(super) fn shut_purpose(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.bot_screens.manage.open != Some(Group::Purpose) {
            return;
        }
        if self.bot_screens.soul.read(cx).has_focus(window, cx) {
            window.focus(&self.bot_screens.manage.purpose, cx);
        }
        self.bot_screens.manage.show(None);
        cx.notify();
    }

    fn on_manage_input(&mut self, input: Entity<InputState>, ev: &InputEvent, cx: &mut Context<Self>) {
        let m = &mut self.bot_screens.manage;
        let (limit, command) = (input == m.limit, input == m.command);
        if let InputEvent::Change = ev {
            let text = Some(input.read(cx).value().to_string());
            let draft = m.draft();
            match (limit, command) {
                (true, _) => draft.limit = text,
                (_, true) => draft.command = text,
                _ => draft.folder = text,
            }
            cx.notify();
        }
    }

    /// Sends a change to `bot`, saying in its group while it is on its way and when pocketd refused it.
    pub(super) fn manage_save(&mut self, bot: &str, group: Option<Group>, patch: BotPatch, cx: &mut Context<Self>) {
        // pocketd opens the home chat of a bot it moves; asking too would race it.
        if patch.host.is_some() && !self.bot_screens.writes.down() {
            self.bot_screens.opened.insert(bot.to_string());
        }
        self.write_bot(save_of(bot, group, patch), cx);
    }

    /// Takes pocketd's refusal of a page shown here; false when it answers something else.
    pub(super) fn manage_reply(&mut self, request: &str, error: Option<&BotError>, cx: &mut Context<Self>) -> bool {
        let screens = &mut self.bot_screens;
        let refused = error.is_some()
            && (screens.manage.library.shelf.refused(request)
                || screens.activity_of.refused(request)
                || screens.memory_of.refused(request)
                || (screens.history.refused(request) && screens.chat.locate.is_some()));
        screens.chat.unpaged = refused && screens.chat.locate.is_some();
        if refused {
            cx.notify();
        }
        refused
    }

    /// "Saving…", or why the group's last change wasn't saved, with Retry.
    fn group_note(&self, bot: &BotInfo, group: Group) -> Option<Div> {
        let (writes, of) = (&self.bot_screens.writes, group_key(&bot.id, Some(group)));
        writes.note(&of).or_else(|| writes.pending(&of).then(|| line("Saving…")))
    }

    /// Escape on Manage: leaves the page or the form that is open, giving what opened it the focus; false when none is.
    /// In a chat opened from a page it goes back there.
    pub(super) fn escape_manage(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.source_page().is_some() {
            self.back_to_page(window, cx);
            return true;
        }
        if self.bot_screens.tab != Tab::Manage {
            return false;
        }
        if self.bot_screens.manage.pages.route.page().is_some() {
            if !self.clear_library_search(window, cx) {
                self.leave_page(window, cx);
            }
            return true;
        }
        match self.bot_screens.manage.open {
            Some(Group::Purpose) => {
                self.shut_purpose(window, cx);
                true
            }
            Some(Group::Skills) => self.bot_screens.connectors.update(cx, |c, cx| c.escape(window, cx)),
            Some(Group::Memory) => self.bot_screens.memory.update(cx, |m, cx| m.escape(window, cx)),
            _ => false,
        }
    }

    fn load_drafts(&mut self, bot: &BotInfo, window: &mut Window, cx: &mut Context<Self>) {
        let m = &mut self.bot_screens.manage;
        if m.bot != bot.id {
            m.bot = bot.id.clone();
            m.show(None);
            m.runs_of = None;
            m.library.reset(window, cx);
            m.pages.route = Default::default();
            m.rows.top();
            m.threads.top();
        }
        let draft = m.drafts.get(&bot.id).cloned().unwrap_or_default();
        let limit = draft.limit.unwrap_or_else(|| bot.tasks_at_once.max(1).to_string());
        for (input, text) in [(&m.limit, limit), (&m.command, draft.command.unwrap_or_default()), (&m.folder, draft.folder.unwrap_or_default())] {
            if input.read(cx).value() != text {
                input.update(cx, |s, cx| s.set_value(text, window, cx));
            }
        }
    }

    pub(super) fn manage_view(&mut self, bot: &BotInfo, window: &mut Window, cx: &mut Context<Self>) -> Div {
        self.load_drafts(bot, window, cx);
        self.read_bot_agents(bot, cx);
        self.read_goal_tasks(bot);
        match self.bot_screens.manage.pages.route.page() {
            Some(pages::Page::Threads) => self.threads_page(bot, window, cx),
            Some(pages::Page::Library) => self.library_page(bot, window, cx),
            None => self.manage_index(bot, window, cx),
        }
    }

    fn manage_index(&mut self, bot: &BotInfo, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let mut items = settings();
        if self.bot_screens.manage.open == Some(Group::Activity) {
            let last = items.len() - 1;
            items.splice(last..last, self.activity_rows(bot).into_iter().map(Item::Activity));
        }
        let m = &mut self.bot_screens.manage;
        m.rows.lay(items);
        let at = |m: &Manage, group| m.rows.find(&Item::Group(group));
        if let Some(item_ix) = m.reveal.take().and_then(|g| at(m, g)) {
            m.rows.list.scroll_to(ListOffset { item_ix, offset_in_item: px(0.) });
        }
        if let Some(page) = m.pages.back_at.take()
            && let Some(at) = m.rows.find(&Item::Activity(activity::Row::Open(page)))
        {
            m.rows.list.scroll_to_reveal_item(at);
        }
        if let Some(group) = m.peek.take() {
            let at = at(m, group).unwrap_or(1);
            cx.on_next_frame(window, move |this, _, cx| this.show_first_value(at, group == Group::Activity, cx));
        }
        let items = m.rows.items();
        let stops = items.iter().enumerate().filter(|(_, i)| matches!(i, Item::Activity(activity::Row::Event { opens: true, .. }))).map(|(i, _)| i).collect();
        let bot = bot.clone();
        let draw = cx.processor(move |this: &mut Self, i: usize, _, cx| match items.get(i) {
            Some(item) => {
                let part = this.manage_item(&bot, i, item, cx);
                this.in_column(part).into_any_element()
            }
            None => Empty.into_any_element(),
        });
        let (rows, wheel) = (self.bot_screens.manage.rows.list.clone(), self.bot_screens.manage.wheel.clone());
        let before = std::cell::Cell::new(rows.scroll_px_offset_for_scrollbar().y);
        let page = div().id("manage").size_full().child(self.bot_screens.manage.rows.view(stops, draw)).on_scroll(move |_, _, _| {
            let now = rows.scroll_px_offset_for_scrollbar().y;
            if before.replace(now) != now {
                wheel.set(Some(Instant::now()));
            }
        });
        div().relative().flex_1().min_h_0().child(page)
    }

    fn manage_item(&mut self, bot: &BotInfo, i: usize, item: &Item, cx: &mut Context<Self>) -> Div {
        let stacked = self.home_width() < STACKED;
        let part = match item {
            Item::Profile => div().pt(px(24.)).child(self.manage_profile(bot, stacked, cx)),
            Item::Controls => div().children(self.manage_offline()).child(self.manage_controls(bot, cx)).pb(px(16.)),
            Item::Group(group) => self.group(bot, *group, stacked, cx),
            Item::Activity(row) => {
                let row = self.activity_part(bot, i, row, cx);
                return div().when(!stacked, |d| d.pl(px(28.))).child(self.fade_in(row, cx));
            }
            Item::Delete => return self.manage_delete(bot, cx),
        };
        part.track_focus(&self.bot_screens.manage.parts[i])
    }

    fn manage_delete(&self, bot: &BotInfo, cx: &mut Context<Self>) -> Div {
        let id = bot.id.clone();
        let delete = small("bot-delete", Variant::Ghost, None, "Delete bot…")
            .text_color(FAILED_TEXT)
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.ask_delete_bot(&id, window, cx)));
        let asking = matches!(self.overlay, Some(Overlay::DeleteBot(_)));
        let said = self.bot_screens.writes.said(&super::page::delete_key(&bot.id)).filter(|_| !asking).map(|d| d.px(px(10.)).pt(px(4.)));
        let after = if self.bot_screens.manage.open == Some(Group::Activity) { 20. } else { 8. };
        div().pt(px(after)).pb(px(28.)).child(div().pt(px(16.)).border_t_1().border_color(SEPARATOR).flex().child(delete)).children(said)
    }

    /// Scrolls so far that the group at `item` shows its first value; Activity's values are rows of their own.
    fn show_first_value(&self, item: usize, has_rows: bool, cx: &mut Context<Self>) {
        let list = &self.bot_screens.manage.rows.list;
        let Some(group) = list.bounds_for_item(item) else { return };
        let height = if has_rows { Pixels::MAX } else { group.size.height };
        let by = logic::peek(group.top(), height, list.viewport_bounds().bottom());
        if by > px(0.) {
            list.scroll_by(by);
            cx.notify();
        }
    }

    fn manage_profile(&self, bot: &BotInfo, stacked: bool, cx: &mut Context<Self>) -> Div {
        let id = bot.id.clone();
        let look = small("bot-edit-look", Variant::Secondary, None, "Edit look")
            .h(px(32.))
            .px(px(12.))
            .rounded(px(16.))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.open_edit_look(&id, window, cx)));
        let (under, beside) = if stacked { (Some(look), None) } else { (None, Some(look)) };
        let purpose = if bot.job.trim().is_empty() { "No purpose set".to_string() } else { bot.job.clone() };
        let who = div()
            .flex_1()
            .min_w_0()
            .child(div().truncate().text_size(px(22.)).line_height(px(30.)).font_weight(FontWeight::SEMIBOLD).text_color(TEXT).child(bot.name.clone()))
            .child(div().text_size(px(14.)).line_height(px(21.)).text_color(TEXT_2).line_clamp(3).text_ellipsis().child(purpose))
            .children(under.map(|b| div().mt(px(8.)).flex().child(b)));
        div()
            .mb(px(16.))
            .flex()
            .map(|d| if stacked { d.items_start() } else { d.items_center() })
            .gap(px(16.))
            .child(div().flex_none().child(ui::mascot(Look::decode(&bot.avatar), 64., Mood::Idle)))
            .child(who)
            .children(beside)
    }

    /// Nothing here can change while this computer's own pocketd is gone. A bot's machine being away stops less, which the
    /// groups that need it say.
    fn manage_offline(&self) -> Option<Div> {
        self.bot_screens.writes.down().then(|| self.offline_line("").px(px(10.)).py(px(6.)).mb(px(8.)).rounded(px(8.)).bg(FILL_2))
    }

    /// Says `bot`'s machine is away, in a group with something that needs it.
    pub(super) fn machine_note(&self, bot: &BotInfo) -> Option<Div> {
        (!self.bot_reachable(bot) && !self.bot_screens.writes.down()).then(|| self.offline_line(&bot.host).px(px(10.)).py(px(6.)))
    }

    /// Whether the bot's work is kept as tasks: not where it runs on a computer whose Zoes is from before them.
    pub(crate) fn has_tasks(&self, bot: &BotInfo) -> bool {
        self.tasks_available() && self.agents.work.heard.get(&bot.host).is_none_or(|h| h.state != "outdated")
    }

    /// Whether the machine the bot runs on answers.
    pub(crate) fn bot_reachable(&self, bot: &BotInfo) -> bool {
        bot.host_error.is_empty() && (bot.host.is_empty() || super::soul::settings::link_word(self.fleet.hosts.links.get(&bot.host)) == "Online")
    }

    /// Whether something that needs the bot's machine can be done now.
    pub(crate) fn bot_here(&self, bot: &BotInfo) -> bool {
        !self.bot_screens.writes.down() && self.bot_reachable(bot)
    }

    /// What changes the bot itself: its purpose, whether it notifies and whether it takes new work.
    fn manage_controls(&mut self, bot: &BotInfo, cx: &mut Context<Self>) -> Div {
        let muted = self.bot_muted(&bot.id);
        let id = bot.id.clone();
        let notify =
            filled_stop(ui::switch("bot-notifications", !muted)).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.set_bot_muted(&id, !muted, cx)));
        let (id, paused) = (bot.id.clone(), bot.paused);
        let (writes, key) = (&self.bot_screens.writes, save_key(&bot.id, None, "paused"));
        let (rest, doing) = if paused { ("Wake", "Waking…") } else { ("Pause", "Pausing…") };
        let pause = small("bot-pause", Variant::Secondary, None, writes.label(&key, rest, doing));
        let pause = writes.press(&key, pause, cx.listener(move |this, _: &ClickEvent, _, cx| this.set_bot_paused(&id, !paused, cx)));
        let open = self.bot_screens.manage.open == Some(Group::Purpose);
        let edit = small("bot-purpose", Variant::Ghost, None, "Edit").track_focus(&self.bot_screens.manage.purpose).when(open, |b| b.bg(FILL_2)).on_click(
            cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.toggle_group(Group::Purpose, cx);
                if !open {
                    this.bot_screens.soul.update(cx, |s, cx| s.focus(window, cx));
                }
            }),
        );
        let purpose = open.then(|| {
            let body = div().px(px(10.)).pb(px(12.)).child(self.soul_part(bot, Part::Soul, cx));
            named("manage-body-Purpose", self.fade_in(body, cx))
        });
        div()
            .flex()
            .flex_col()
            .child(setting("Purpose", None, edit))
            .children(purpose)
            .child(setting("Notifications", None, notify))
            .child(setting(if paused { "New work paused" } else { "Accepting new work" }, None, pause))
            .children(self.bot_screens.writes.note(&group_key(&bot.id, None)))
    }

    /// A body just opened fades in; one already open stays as it is.
    fn fade_in(&self, body: Div, cx: &App) -> AnyElement {
        let m = &self.bot_screens.manage;
        if cx.reduce_motion() || !m.opened.is_some_and(|t| t.elapsed() < FADE) {
            return body.into_any_element();
        }
        body.with_animation(("group-in", m.openings), Animation::new(FADE).with_easing(ease_out_quint()), |d, t| d.opacity(t)).into_any_element()
    }

    fn group(&mut self, bot: &BotInfo, group: Group, stacked: bool, cx: &mut Context<Self>) -> Div {
        let Some((_, glyph, name)) = Group::ROWS.into_iter().find(|(g, ..)| *g == group) else { return div() };
        let open = self.bot_screens.manage.open == Some(group);
        let value = div().min_w_0().text_size(px(12.)).line_height(px(17.)).text_color(TEXT_2).child(self.group_value(bot, group));
        let label = div().text_size(px(14.)).line_height(px(20.)).font_weight(FontWeight::MEDIUM).text_color(TEXT).child(name);
        let text = if stacked {
            div().flex_1().min_w_0().child(label).child(value.truncate())
        } else {
            div().flex_1().min_w_0().flex().items_center().gap(px(12.)).child(div().flex_1().child(label)).child(value.max_w(relative(0.6)).truncate())
        };
        let head = stop(div().id(SharedString::from(format!("manage-{group:?}"))))
            .min_h(px(48.))
            .px(px(10.))
            .py(px(8.))
            .flex()
            .items_center()
            .gap(px(12.))
            .rounded(px(8.))
            .cursor_pointer()
            .hover(|s| s.bg(FILL_2))
            .child(icon(glyph, 16., TEXT))
            .child(text)
            .child(icon(if open { "chevron-down" } else { "chevron-right" }, 14., TEXT))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.toggle_group(group, cx)));
        let body = (open && group != Group::Activity).then(|| {
            let content = self.group_body(bot, group, cx);
            let body =
                div().pt(px(4.)).pb(px(12.)).map(|d| if stacked { d.pl(px(0.)) } else { d.pl(px(28.)) }).child(content).children(self.group_note(bot, group));
            named(format!("manage-body-{group:?}"), self.fade_in(body, cx))
        });
        div().border_t_1().border_color(SEPARATOR).when(open && group == Group::Activity, |d| d.pb(px(4.))).child(head).children(body)
    }

    fn group_value(&self, bot: &BotInfo, group: Group) -> String {
        let bots = &self.agents.bots;
        match group {
            Group::Purpose => String::new(),
            Group::Automations => {
                let wakes: Vec<_> = self.agents.automations.items.iter().filter(|a| a.bot_id == bot.id).collect();
                logic::automations(&wakes, bot.bot_wakes.len())
            }
            Group::Memory => logic::memory(bots.memory.get(&bot.id).map(|m| m.facts.as_slice()), self.lessons(bot).len()),
            Group::Skills => {
                let proposed = bots.drafts.iter().filter(|d| d.bot_id == bot.id && d.kind == "skill" && d.status == "open").count();
                logic::skills(bots.skills.get(&bot.id).map_or(&[], Vec::as_slice), proposed, bot.connectors.len())
            }
            Group::Access => format!("{} · {} · {}", provider_name(bot.harness()), self.effective_access(bot), self.task_machine(&bot.host)),
            Group::Tasks if self.has_tasks(bot) => format!("{} at once", bot.tasks_at_once.max(1)),
            Group::Tasks => String::new(),
            Group::Activity => logic::activity(bots.suggestions.get(&bot.id).map_or(0, |s| s.len()), self.threads_offered(bot)).into(),
        }
    }

    fn group_body(&mut self, bot: &BotInfo, group: Group, cx: &mut Context<Self>) -> AnyElement {
        match group {
            Group::Purpose | Group::Activity => div().into_any_element(),
            Group::Automations => self.wakes_view(bot, cx).into_any_element(),
            Group::Memory => self.manage_memory(bot, cx).into_any_element(),
            Group::Skills => {
                self.bot_screens.connectors.update(cx, |c, cx| c.set(bot, cx));
                div()
                    .child(part("Skills"))
                    .child(self.soul_part(bot, Part::Skills, cx))
                    .child(part("Connectors"))
                    .child(self.bot_screens.connectors.clone())
                    .into_any_element()
            }
            Group::Access => self.manage_access(bot, cx).into_any_element(),
            Group::Tasks => self.manage_tasks(bot, cx).into_any_element(),
        }
    }

    /// What the bot suggests remembering, still open.
    fn lessons(&self, bot: &BotInfo) -> Vec<super::memory::logic::Lesson> {
        use crate::bot_chat::proposal::{Shown, shown};
        let scopes = super::memory::logic::scopes(&bot.projects, &self.store.ids);
        let now = crate::util::now_ms();
        let open = self.agents.bots.drafts.iter().filter(|d| d.kind == "memory" && d.bot_id == bot.id && shown(Some(d), now) == Shown::Open);
        open.map(|d| super::memory::logic::lesson(d, &scopes)).collect()
    }

    fn page_retry(&self, id: &'static str, cx: &mut Context<Self>) -> Stateful<Div> {
        self.bot_screens.writes.press("", small(id, Variant::Secondary, None, "Retry"), cx.listener(|this, _: &ClickEvent, _, cx| this.reask_pages(cx)))
    }

    fn manage_memory(&mut self, bot: &BotInfo, cx: &mut Context<Self>) -> Div {
        if self.bot_screens.memory_of.failed() && !self.agents.bots.memory.contains_key(&bot.id) {
            return failed_line("Couldn’t load memory.", self.page_retry("memory-retry", cx));
        }
        let frame = super::memory::Frame {
            bot: bot.id.clone(),
            name: bot.name.clone(),
            memory: self.agents.bots.memory.get(&bot.id).cloned(),
            scopes: super::memory::logic::scopes(&bot.projects, &self.store.ids),
            lessons: self.lessons(bot),
            stacked: self.home_width() < STACKED,
        };
        let wheel = self.bot_screens.manage.wheel.clone();
        self.bot_screens.memory.update(cx, |m, cx| m.set(frame, wheel, cx));
        div().child(self.bot_screens.memory.clone())
    }

    fn soul_part(&mut self, bot: &BotInfo, part: Part, cx: &mut Context<Self>) -> Div {
        let frame = super::soul::Frame {
            bot: bot.clone(),
            skills: self.agents.bots.skills.get(&bot.id).cloned().unwrap_or_default(),
            drafts: self.agents.bots.drafts.iter().filter(|d| d.bot_id == bot.id && d.kind == "skill").cloned().collect(),
        };
        self.bot_screens.soul.update(cx, |s, cx| s.set(frame, part, cx));
        div().child(self.bot_screens.soul.clone())
    }
}
