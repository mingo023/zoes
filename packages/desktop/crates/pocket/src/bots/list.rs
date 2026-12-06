//! The Bots screen's sidebar (bots.v2): the bot and group list that takes the Projects sidebar's place while Bots is
//! open, with its + menu, each bot's row and fold, the group rows and the empty card.

mod empty;
mod new_menu;
mod row;

use super::roster::{self, Entry, GroupRow, NewItem};
use crate::desktop::Desktop;
use crate::desktop::chrome::{HEADER, Screen, drag_area};
use agents::bots::BotInfo;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::collections::HashSet;
use theme::*;

actions!(bots, [NewBot, BrowseTemplates, NewGroup, BotSettings, ShowBotActivity]);

/// The plain data `Desktop` hands the list each frame.
#[derive(Clone, Default, PartialEq)]
pub(crate) struct Frame {
    pub entries: Vec<Entry>,
    pub groups: Vec<GroupRow>,
    /// Now, to the minute, for the rows' ages.
    pub now: i64,
    /// The space's theme washes the window; the list sits straight on it, as the rail does.
    pub washed: bool,
}

/// The list's own state, apart from the frame: which bot is selected, which bots and lead-less groups are unfolded,
/// and the name of a bot a create just sent, to select once it is listed.
#[derive(Default)]
pub(crate) struct ListState {
    pub selected: Option<String>,
    unfolded: HashSet<String>,
    awaited: Option<String>,
}

impl ListState {
    /// After the bots or groups changed: the selection stays on a bot that exists, else falls to the first; a gone
    /// bot's or group's fold is forgotten.
    pub(crate) fn keep(&mut self, bots: &[BotInfo], groups: &[String]) {
        self.selected = roster::keep_selected(self.selected.take(), bots);
        self.unfolded.retain(|id| bots.iter().any(|b| b.id == *id) || groups.contains(id));
    }

    pub(crate) fn toggle_fold(&mut self, id: &str) {
        if !self.unfolded.remove(id) {
            self.unfolded.insert(id.to_string());
        }
    }

    pub(crate) fn folded_open(&self, id: &str) -> bool {
        self.unfolded.contains(id)
    }

    /// A create named `name` was acked; its bot is selected once `bot.list` holds it.
    pub(crate) fn await_created(&mut self, name: &str) {
        self.awaited = Some(name.trim().to_string());
    }

    /// The awaited bot's id once `bots` lists it (the newest of that name); it is then no longer awaited.
    pub(crate) fn take_created(&mut self, bots: &[BotInfo]) -> Option<String> {
        let id = crate::modals::new_bot::draft::created(bots, self.awaited.as_deref()?)?.id.clone();
        self.awaited = None;
        Some(id)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Menu {
    New,
}

#[derive(Clone, Debug)]
pub(crate) enum BotListEvent {
    CloseMenus,
    ToggleMenu(Menu),
    /// A bot's row or its Home row: select it.
    Open(String),
    OpenGroup(String),
    /// A worker or another chat in a fold, by agent id.
    OpenChat(String),
    New(NewItem),
}

#[derive(Default)]
pub(crate) struct BotList {
    frame: Frame,
    state: ListState,
    menu: Option<Menu>,
}

impl EventEmitter<BotListEvent> for BotList {}

impl BotList {
    /// Takes the latest rows; runs during `Desktop`'s draw, so it redraws after it.
    pub(crate) fn set(&mut self, frame: Frame, bots: &[BotInfo], cx: &mut Context<Self>) {
        let was = self.state.selected.clone();
        let groups: Vec<String> = frame.groups.iter().map(|g| g.id.clone()).collect();
        self.state.keep(bots, &groups);
        if self.frame != frame || self.state.selected != was {
            self.frame = frame;
            crate::region::notify_after_draw(cx);
        }
    }

    pub(crate) fn selected(&self) -> Option<&str> {
        self.state.selected.as_deref()
    }

    pub(crate) fn select(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.selected() != Some(id) {
            self.state.selected = Some(id.to_string());
            cx.notify();
        }
    }

    pub(crate) fn toggle_fold(&mut self, id: &str, cx: &mut Context<Self>) {
        self.state.toggle_fold(id);
        cx.notify();
    }

    #[expect(dead_code, reason = "the New bot dialog calls it when pocketd acks its bot.create (task 50)")]
    pub(crate) fn await_created(&mut self, name: &str) {
        self.state.await_created(name);
    }

    pub(crate) fn menu(&self) -> Option<&Menu> {
        self.menu.as_ref()
    }

    pub(crate) fn menu_open(&self) -> bool {
        self.menu.is_some()
    }

    pub(crate) fn set_menu(&mut self, menu: Option<Menu>, cx: &mut Context<Self>) {
        self.menu = menu;
        cx.notify();
    }

    pub(crate) fn shut_menu(&mut self, cx: &mut Context<Self>) {
        if self.menu.take().is_some() {
            cx.notify();
        }
    }

    fn rows(&self, cx: &mut Context<Self>) -> Div {
        let f = &self.frame;
        let bots = f.entries.iter().flat_map(|e| {
            let open = self.state.folded_open(&e.id);
            let selected = self.selected() == Some(e.id.as_str());
            let head = row::bot_row(e, selected, open, f.now, cx).into_any_element();
            let chats: Vec<AnyElement> = if open {
                e.chats.iter().map(|c| row::chat_row(&e.id, c, e.home.as_deref() == Some(c.agent.as_str()), cx).into_any_element()).collect()
            } else {
                Vec::new()
            };
            std::iter::once(head).chain(chats).collect::<Vec<_>>()
        });
        let bots: Vec<AnyElement> = bots.collect();
        let groups = (!f.groups.is_empty()).then(|| {
            // A group with no lead opens by unfolding its members here (the bot fold's pattern); the main area keeps
            // the bot it shows.
            let rows: Vec<AnyElement> = f
                .groups
                .iter()
                .flat_map(|g| {
                    let open = g.lead.is_none() && self.state.folded_open(&g.id);
                    let head = row::group_row(g, open, cx).into_any_element();
                    let members: Vec<AnyElement> =
                        if open { g.bots.iter().map(|(id, name)| row::member_row(&g.id, id, name, cx).into_any_element()).collect() } else { Vec::new() };
                    std::iter::once(head).chain(members).collect::<Vec<_>>()
                })
                .collect();
            div().flex().flex_col().child(ui::group_head().child("Groups")).child(ui::group_box().children(rows))
        });
        div().flex().flex_col().child(ui::group_box().children(bots)).children(groups)
    }
}

impl Render for BotList {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let new_open = self.menu == Some(Menu::New);
        let head = ui::group_head().child(div().flex_1().child("Bots")).child(new_menu::button(new_open, self.frame.entries.len(), cx));
        let body = if self.frame.entries.is_empty() { empty::card(cx) } else { self.rows(cx) };
        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .when(!self.frame.washed, |d| d.bg(nav_fill()))
            .child(drag_area(div()).flex_none().h(px(HEADER)))
            .child(div().flex_none().h(px(0.5)).bg(SEPARATOR))
            .child(div().flex_none().px(px(6.)).pt(px(6.)).child(head))
            .child(div().id("bot-list-scroll").flex_1().min_h_0().overflow_y_scroll().px(px(6.)).pb(px(12.)).child(body))
            .child(div().absolute().top_0().bottom_0().right_0().w(px(0.5)).bg(SEPARATOR))
    }
}

impl Desktop {
    /// The sidebar shows the bot list: Bots is open on a pocketd with bots.v2.
    pub(crate) fn bots_listed(&self) -> bool {
        self.screen == Screen::Bots && self.agents.bots_v2_offered()
    }

    fn bot_list_frame(&self) -> Frame {
        let roster = &self.agents.bots;
        Frame {
            entries: roster::entries(&roster.bots, &self.agents.list, &self.agents.pending),
            groups: roster::group_rows(&roster.groups, &roster.bots),
            now: crate::util::now_ms() / 60_000 * 60_000,
            washed: self.wash().is_some(),
        }
    }

    pub(crate) fn sync_bot_list(&self, cx: &mut Context<Self>) {
        let frame = self.bot_list_frame();
        let roster = self.agents.bots.clone();
        self.bot_list.update(cx, |l, cx| l.set(frame, &roster.bots, cx));
    }

    pub(crate) fn watch_bot_list(list: &Entity<BotList>, window: &mut Window, cx: &mut Context<Self>) -> Vec<Subscription> {
        vec![cx.subscribe_in(list, window, Self::on_bot_list_event), cx.observe(list, |_, _, cx| cx.notify())]
    }

    /// Selects the bot a create just made once `bot.list` holds it; runs after each `bot.list` from this Mac.
    pub(crate) fn select_created_bot(&mut self, cx: &mut Context<Self>) {
        let created = self.bot_list.update(cx, |l, _| l.state.take_created(&self.agents.bots.bots));
        if let Some(bot) = created {
            self.open_bot(&bot, cx);
        }
    }

    /// Selects `bot`; a running one whose Home chat isn't open yet is asked to start it, once.
    pub(crate) fn open_bot(&mut self, bot: &str, cx: &mut Context<Self>) {
        self.close_menus(cx);
        self.bot_list.update(cx, |l, cx| l.select(bot, cx));
        if self.agents.bots.bot(bot).is_some_and(|b| crate::bot_home::logic::wants_open(b, &self.bot_home.opened)) {
            self.bot_home.opened.insert(bot.to_string());
            self.outbox.local.bot_open(bot);
        }
    }

    fn on_bot_list_event(&mut self, _: &Entity<BotList>, ev: &BotListEvent, window: &mut Window, cx: &mut Context<Self>) {
        match ev {
            BotListEvent::CloseMenus => _ = self.close_menus(cx),
            BotListEvent::ToggleMenu(menu) => {
                let was = self.bot_list.read(cx).menu().cloned();
                self.close_menus(cx);
                let menu = (was.as_ref() != Some(menu)).then(|| menu.clone());
                self.bot_list.update(cx, |l, cx| l.set_menu(menu, cx));
            }
            BotListEvent::Open(bot) => self.open_bot(bot, cx),
            BotListEvent::OpenGroup(group) => {
                self.close_menus(cx);
                let lead = self.agents.bots.group(group).map(|g| g.lead_bot_id.clone()).filter(|l| self.agents.bots.bot(l).is_some());
                match lead {
                    // group.open starts the lead's Home chat through its group; marked, so Bot Home sends no bot.open beside it.
                    Some(lead) => {
                        self.outbox.local.group_open(group);
                        self.bot_home.opened.insert(lead.clone());
                        self.bot_list.update(cx, |l, cx| l.select(&lead, cx));
                    }
                    // No lead (ruling): unfold its members in the sidebar; the main area keeps the bot it shows.
                    None => self.bot_list.update(cx, |l, cx| l.toggle_fold(group, cx)),
                }
            }
            BotListEvent::OpenChat(agent) => self.focus_agent(agent, window, cx),
            BotListEvent::New(item) => {
                self.close_menus(cx);
                let action: Box<dyn Action> = match item {
                    NewItem::Bot => Box::new(NewBot),
                    NewItem::Templates => Box::new(BrowseTemplates),
                    NewItem::Group => Box::new(NewGroup),
                };
                window.dispatch_action(action, cx);
            }
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use agents::bots::BotInfo;

    fn bots(ids: &[&str]) -> Vec<BotInfo> {
        ids.iter().map(|id| BotInfo { id: id.to_string(), ..Default::default() }).collect()
    }

    #[test]
    fn the_list_keeps_its_selection_and_folds_while_their_bots_exist() {
        let mut s = ListState::default();
        s.keep(&bots(&["bot-1", "bot-2"]), &[]);
        assert_eq!(s.selected.as_deref(), Some("bot-1"));
        s.selected = Some("bot-2".into());
        s.toggle_fold("bot-2");
        s.toggle_fold("bot-9");
        s.keep(&bots(&["bot-1", "bot-2"]), &[]);
        assert_eq!((s.selected.as_deref(), s.folded_open("bot-2"), s.folded_open("bot-9")), (Some("bot-2"), true, false));
        s.toggle_fold("bot-2");
        assert!(!s.folded_open("bot-2"));
        s.keep(&bots(&["bot-1"]), &[]);
        assert_eq!(s.selected.as_deref(), Some("bot-1"));
        s.keep(&[], &[]);
        assert_eq!(s.selected, None);
    }

    #[test]
    fn a_group_with_no_lead_unfolds_its_members_while_the_group_exists() {
        let mut s = ListState::default();
        s.toggle_fold("grp-1");
        s.keep(&bots(&["bot-1"]), &["grp-1".to_string()]);
        assert!(s.folded_open("grp-1"));
        s.keep(&bots(&["bot-1"]), &[]);
        assert!(!s.folded_open("grp-1"));
    }

    #[test]
    fn a_created_bot_is_picked_once_bot_list_holds_it() {
        let mut s = ListState::default();
        assert_eq!(s.take_created(&bots(&["bot-1"])), None);
        s.await_created("Scout");
        assert_eq!(s.take_created(&bots(&["bot-1"])), None);
        let listed = vec![BotInfo { id: "bot-7".into(), name: "Scout".into(), created_at: 5, ..Default::default() }];
        assert_eq!(s.take_created(&listed).as_deref(), Some("bot-7"));
        assert_eq!(s.take_created(&listed), None);
    }
}
