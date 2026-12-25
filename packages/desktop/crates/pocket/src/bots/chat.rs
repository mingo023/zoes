//! A bot's main chat or one of its threads: what was said as bubbles, and the box to write in.

mod ask;
mod bubble;
mod card;
mod composer;
mod doing;
mod glide;
mod links;
mod look;
mod relay;
mod typed;

use super::Desktop;
use super::logic::ThreadNow;
use crate::chat::jump;
use crate::chat::markdown::Docs;
use crate::explorer::mermaid::{Diagrams, Resized};
use crate::mascot::face;
use crate::status::Status;
use agents::Summary;
use agents::bot_chat::{Gap, Message, Picks, Row, row_id, rows};
use agents::bots::{Bot, Verb};
use bubble::Near;
use doing::Doing;
use glide::Glide;
use gpui_kit::component::input::{InputEvent, TextareaState};
use gpui_kit::*;
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::{Duration, Instant};
use theme::*;

/// The room on each side of a chat.
pub(super) const SIDE: f32 = 16.;
/// How near its top a chat is scrolled before the page before is asked for, in rows.
const NEAR_TOP: usize = 6;
/// What a new bot offers to be asked.
const STARTERS: [&str; 3] = ["Each morning, tell me what changed overnight", "Look through my open pull requests", "Find the flakiest test and fix it"];
/// The row under the messages, which says what the agent does.
const DOING: &str = "doing";
/// How long a message just sent counts as being worked on before its agent says so.
const TAKEN_UP: Duration = Duration::from_secs(10);

/// The chats drawn so far, by the bot or the thread each is of.
pub(super) type Talks = HashMap<String, Talk>;

/// A chat as this window shows it.
pub(super) struct Talk {
    input: Entity<TextareaState>,
    /// The placeholder `input` holds, which is only set as it changes.
    hint: String,
    rows: Vec<Row>,
    ids: Vec<String>,
    /// The messages' revision when the rows were laid out, and whether the row under them was kept.
    laid: Option<(u64, bool)>,
    list: ListState,
    glide: Option<Glide>,
    /// Whether the user scrolled since the last frame.
    scrolled: Rc<Cell<bool>>,
    /// The message sent last.
    sent: String,
    doing: Doing,
    /// Whether the row of `doing` is kept under the messages: from the first time it is needed, so that nothing drops
    /// back down as an agent rests.
    works: bool,
    /// When a message was sent that the agent has yet to work on.
    waits: Option<Instant>,
    /// Draws again once the line of what the agent does has to change.
    again: Option<Task<()>>,
    docs: Docs,
    /// The diagrams of each message that has one.
    diagrams: HashMap<String, (Entity<Diagrams>, Subscription)>,
    /// The colours of each message's code, for the appearance they are of; `None` until the first are worked out.
    colours: HashMap<String, (bool, Option<look::Highlighter>)>,
    /// The messages whose steps are shown.
    steps: HashSet<String>,
    /// Whether the way back to its end is offered.
    jump: bool,
    /// What is picked in the asks that take more than one pick, by request.
    picks: HashMap<String, Picks>,
    _sub: Subscription,
}

impl Talk {
    fn new(chat: &str, window: &mut Window, cx: &mut Context<Desktop>) -> Self {
        let input = cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, 8).submit_on_enter(true));
        input.update(cx, |s, _| s.set_scrollbar_renderer(Some(Rc::new(|_, _, _| Empty.into_any_element()))));
        let id = chat.to_string();
        let sub = cx.subscribe_in(&input, window, move |this, _, ev: &InputEvent, window, cx| match ev {
            InputEvent::PressEnter { shift: false, .. } => this.send_talk(&id, window, cx),
            _ => cx.notify(),
        });
        let list = ListState::new(0, ListAlignment::Top, px(400.));
        list.set_follow_mode(FollowMode::Tail);
        let scrolled = Rc::new(Cell::new(false));
        let hears = scrolled.clone();
        list.set_scroll_handler(move |_, _, _| hears.set(true));
        Self {
            input,
            hint: String::new(),
            rows: Vec::new(),
            ids: Vec::new(),
            laid: None,
            list,
            glide: None,
            scrolled,
            sent: String::new(),
            doing: Doing::default(),
            works: false,
            waits: None,
            again: None,
            docs: Docs::default(),
            diagrams: HashMap::new(),
            colours: HashMap::new(),
            steps: HashSet::new(),
            jump: false,
            picks: HashMap::new(),
            _sub: sub,
        }
    }

    pub(super) fn focus(&self, window: &mut Window, cx: &mut Context<Desktop>) {
        self.input.update(cx, |s, cx| s.focus(window, cx));
    }

    /// Lays out the rows again once the messages changed. A chat at its end glides on to the new one, for `glides`.
    fn lay_out(&mut self, revision: u64, messages: &[Message], main: bool, glides: bool) {
        let laid = (revision, self.works);
        if self.laid.replace(laid) == Some(laid) {
            return;
        }
        self.rows = rows(messages, main);
        let mut ids: Vec<String> = self.rows.iter().map(|r| row_id(messages, *r)).collect();
        if self.works {
            ids.push(DOING.into());
        }
        let (gone, added) = ::chat::splice(&self.ids, &ids);
        // One just sent to its end has no place yet to glide from.
        let at_end = self.list.is_following_tail() && self.list.logical_scroll_top().item_ix < self.ids.len();
        if let Some(row) = ids.get(gone.start).filter(|_| glides && gone.start > 0 && at_end).cloned() {
            self.list.pause_following_tail();
            self.glide = Some(Glide::new(row));
        }
        self.list.splice(gone, added);
        self.ids = ids;
    }

    /// Goes to its end, where the message `id` was just sent.
    fn note_sent(&mut self, id: String) {
        (self.sent, self.waits) = (id, Some(Instant::now()));
        if !self.list.is_following_tail() {
            self.glide = None;
            self.list.set_follow_mode(FollowMode::Tail);
        }
    }

    /// The first row that glides into place.
    fn first_new(&self) -> Option<usize> {
        let row = &self.glide.as_ref()?.row;
        self.ids.iter().position(|id| id == row)
    }

    /// Glides on by a frame, unless the user scrolled.
    fn move_on(&mut self, window: &mut Window) {
        match self.first_new().filter(|_| !self.scrolled.get()) {
            Some(ix) => glide::follow(&mut self.glide, ix, &self.list, window),
            None => self.glide = None,
        }
        self.scrolled.set(false);
    }

    /// How far under its place the row `ix` still is.
    fn rise(&self, ix: usize) -> f32 {
        let new = self.glide.as_ref().filter(|_| self.first_new().is_some_and(|first| ix >= first));
        new.map_or(0., |g| g.rise(Instant::now()))
    }

    /// Whether the agent works, or is about to on what was just sent.
    fn at_work(&mut self, busy: bool, unanswered: bool) -> bool {
        self.waits = self.waits.filter(|at| !busy && unanswered && at.elapsed() < TAKEN_UP);
        busy || self.waits.is_some()
    }

    /// Stays where it is as a row in it grows.
    pub(super) fn hold_still(&self) {
        self.list.pause_following_tail();
    }

    /// The diagrams of the message `id` of `chat`, which is this one.
    fn diagrams_of(&mut self, chat: &str, id: &str, cx: &mut Context<Desktop>) -> Entity<Diagrams> {
        if let Some((diagrams, _)) = self.diagrams.get(id) {
            return diagrams.clone();
        }
        let doc = self.docs.doc(id, cx);
        let diagrams = cx.new(|_| Diagrams::new(&doc));
        let (chat, row) = (chat.to_string(), id.to_string());
        let sub = cx.subscribe(&diagrams, move |this, _, _: &Resized, cx| {
            if let Some(talk) = this.bots.talks.get(&chat) {
                // One in a card or in an opened line has no row of its own.
                let own = talk.ids.iter().position(|id| *id == row).map(|ix| ix..ix + 1);
                talk.list.remeasure_items(own.unwrap_or(0..talk.ids.len()));
            }
            cx.notify();
        });
        self.diagrams.insert(id.to_string(), (diagrams.clone(), sub));
        diagrams
    }

    /// The colours of the code in `m`, a message of `chat`, which is this one; those it had until new ones are worked out.
    fn colours_of(&mut self, chat: &str, m: &Message, cx: &mut Context<Desktop>) -> Option<look::Highlighter> {
        let dark = is_dark();
        let old = match self.colours.get(&m.id) {
            Some((of, colours)) if *of == dark => return colours.clone(),
            Some((_, colours)) => colours.clone(),
            None => None,
        };
        self.colours.insert(m.id.clone(), (dark, old.clone()));
        let (chat, id, text) = (chat.to_string(), m.id.clone(), m.text.clone());
        cx.spawn(async move |this, cx| {
            let colours = cx.background_spawn(async move { look::highlighter(&text, dark) }).await;
            this.update(cx, |this, cx| {
                let held = this.bots.talks.get_mut(&chat).and_then(|t| t.colours.get_mut(&id));
                if let Some((_, held)) = held.filter(|(of, _)| *of == dark) {
                    *held = Some(colours);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        old
    }

    /// Whether it is scrolled far enough up to offer the way back to its end.
    fn far_up(&mut self) -> bool {
        let above = f32::from(self.list.max_offset_for_scrollbar().y + self.list.scroll_px_offset_for_scrollbar().y);
        self.jump = jump::jump_visibility(self.jump, above, false);
        self.jump
    }

    fn near_top(&self) -> bool {
        self.list.viewport_bounds().size.height > px(0.) && self.list.logical_scroll_top().item_ix < NEAR_TOP
    }
}

impl Desktop {
    /// `chat` as shown, made the first time.
    pub(super) fn talk(&mut self, chat: &str, window: &mut Window, cx: &mut Context<Self>) -> &mut Talk {
        self.bots.talks.entry(chat.to_string()).or_insert_with(|| Talk::new(chat, window, cx))
    }

    /// The bot `chat` is of, and the thread it is; "" for the main chat.
    fn talk_of(&self, chat: &str) -> Option<(Bot, String)> {
        let bots = &self.agents.bots;
        match bots.thread(chat) {
            Some(t) => Some((bots.get(&t.bot_id)?.clone(), t.id.clone())),
            None => Some((bots.get(chat)?.clone(), String::new())),
        }
    }

    fn talk_busy(&self, chat: &str) -> bool {
        self.chat_session(chat).and_then(Status::of) == Some(Status::Working)
    }

    /// Asks for the newest page of each bot's main chat it doesn't hold, which the list says a line of.
    pub(crate) fn ask_main_chats(&mut self) {
        let bots: Vec<String> = self.agents.bots.iter().map(|b| b.id.clone()).collect();
        for bot in bots {
            if self.agents.bots.wants_page(&bot) {
                self.outbox.bot(&bot, Verb::Chat { thread_id: String::new(), before: None });
            }
        }
    }

    fn ask_page(&mut self, chat: &str, bot: &Bot, thread: &str) {
        if self.bot_online(bot) && self.agents.bots.wants_page(chat) {
            self.outbox.bot(&bot.id, Verb::Chat { thread_id: thread.into(), before: None });
        }
        if self.bots.talks.get(chat).is_some_and(Talk::near_top)
            && let Some(before) = self.agents.bots.wants_older(chat)
        {
            self.outbox.bot(&bot.id, Verb::Chat { thread_id: thread.into(), before: Some(before) });
        }
    }

    /// The bot's `thread`, or its main chat for "", over the box to write in.
    pub(super) fn bot_talk(&mut self, bot: &Bot, thread: &str, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let chat = if thread.is_empty() { bot.id.clone() } else { thread.to_string() };
        self.ask_page(&chat, bot, thread);
        let busy = self.talk_busy(&chat);
        self.talk(&chat, window, cx);
        let held = self.agents.bots.chat(&chat);
        let (loaded, empty) = held.map_or((false, true), |c| (c.loaded, c.messages.is_empty()));
        let mut working = busy;
        if let (Some(c), Some(talk)) = (held, self.bots.talks.get_mut(&chat)) {
            working = talk.at_work(busy, c.messages.last().is_some_and(|m| m.id == talk.sent && !m.unsent));
            talk.works |= working;
            talk.lay_out(c.revision, &c.messages, thread.is_empty(), !cx.reduce_motion());
            talk.move_on(window);
            let now = self.agents.bots.doing(&chat).filter(|_| busy).and_then(|item| doing::said(item, &bot.provider));
            let line = working.then(|| now.unwrap_or_else(|| i18n::t("Thinking it through…").into()));
            talk.again = talk.doing.set(line, Instant::now()).map(|wait| {
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(wait).await;
                    this.update(cx, |_, cx| cx.notify()).ok();
                })
            });
        }
        let far = self.bots.talks.get_mut(&chat).is_some_and(|t| t.far_up() && t.glide.is_none());
        let body = match self.bots.talks.get(&chat) {
            Some(_) if empty && loaded && !working && thread.is_empty() => self.hello(bot, cx).into_any_element(),
            Some(talk) => {
                let (state, chat) = (talk.list.clone(), chat.clone());
                let rows =
                    list(state.clone(), cx.processor(move |this, ix, _, cx| this.talk_row(&chat, ix, cx))).size_full().pt(px(glide::TOP)).pb(px(glide::BOTTOM));
                let end = state.clone();
                let pill = far.then(|| {
                    jump::pill(cx.listener(move |_, _: &ClickEvent, _, cx| {
                        end.set_follow_mode(FollowMode::Tail);
                        cx.notify();
                    }))
                });
                div().relative().size_full().child(rows).children(pill).into_any_element()
            }
            None => Empty.into_any_element(),
        };
        // One that never started has no agent to write to.
        let dead = self.thread_now(thread).is_some_and(|t| t.session.is_none() && !t.thread.error.is_empty());
        let composer = (!dead).then(|| self.talk_composer(&chat, bot, thread, window, cx));
        let whole = div().id(SharedString::from(format!("talk-{chat}")));
        whole.relative().flex_1().min_h_0().flex().flex_col().child(div().flex_1().min_h_0().child(body)).children(composer)
    }

    fn talk_row(&mut self, chat: &str, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some((bot, thread)) = self.talk_of(chat) else { return Empty.into_any_element() };
        let Some(talk) = self.bots.talks.get(chat) else { return Empty.into_any_element() };
        let rise = talk.rise(ix);
        let under = matches!(talk.rows.get(ix + 1), Some(Row::Said { gap: Gap::Near, .. }));
        let (gap, body) = match talk.rows.get(ix).copied() {
            None => (8., talk.doing.row(chat, cx.reduce_motion()).into_any_element()),
            Some(Row::Time(at)) => (if ix == 0 { 4. } else { 22. }, bubble::time(at).into_any_element()),
            Some(Row::Answers { first, last, gap }) => {
                let held = self.agents.bots.chat(chat).and_then(|c| c.messages.get(first..=last)).unwrap_or_default();
                let answers: Vec<Message> = held.iter().filter(|m| m.answers(true)).cloned().collect();
                (room(gap), self.answers(chat, &bot, &answers, cx))
            }
            Some(Row::Said { ix: at, gap }) => {
                let Some(m) = self.agents.bots.chat(chat).and_then(|c| c.messages.get(at)).cloned() else { return Empty.into_any_element() };
                let first = at == 0;
                (room(gap), self.talk_message(chat, &bot, &thread, &m, Near { over: gap == Gap::Near, under }, first, cx))
            }
        };
        div().w_full().relative().top(px(rise)).px(px(SIDE)).pt(px(if ix == 0 { 8. } else { gap })).child(body).into_any_element()
    }

    /// A chat nothing was said in yet: who the bot is, and what it could be asked.
    fn hello(&self, bot: &Bot, cx: &mut Context<Self>) -> Div {
        let on = i18n::tf("Runs {} on {}", &[&self.agent_name(&bot.provider), &self.bot_host_name(&bot.id)]);
        let chips = STARTERS.into_iter().enumerate().map(|(i, text)| {
            let chat = bot.id.clone();
            ui::chip(("bot-starter", i), false)
                .h(px(30.))
                .px(px(12.))
                .rounded_full()
                .border_1()
                .border_color(SEPARATOR_STRONG)
                .text_size(px(12.5))
                .child(i18n::t(text))
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.write_in_talk(&chat, i18n::t(text), window, cx)))
        });
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(6.))
            .child(face(84.))
            .child(div().mt(px(8.)).text_size(px(17.)).font_weight(FontWeight::SEMIBOLD).child(bot.name.clone()))
            .child(div().text_size(px(13.)).text_color(TEXT_3).child(on))
            .child(div().mt(px(14.)).max_w(px(560.)).px(px(16.)).flex().flex_wrap().justify_center().gap(px(8.)).children(chips))
    }

    /// The thread `id` as a chat names it; `None` once it is gone.
    fn named_thread(&self, id: &str) -> Option<ThreadNow<'_>> {
        self.thread_now(id).filter(|_| !id.is_empty())
    }

    /// The session whose files a message's links are read from.
    fn message_session(&self, chat: &str, m: &Message) -> Option<&Summary> {
        self.chat_session(if m.thread_id.is_empty() { chat } else { &m.thread_id })
    }
}

fn room(gap: Gap) -> f32 {
    match gap {
        Gap::Wide => 14.,
        Gap::After => 5.,
        Gap::Near => 3.,
    }
}
