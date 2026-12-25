use super::Desktop;
use super::links::Links;
use super::look::{self, draws_diagram, has_code, look, sized, wide};
use super::typed::typed;
use crate::automations::logic::stamp;
use crate::bots::fold::Fold;
use crate::bots::logic::Tab;
use crate::chat::markdown::Open;
use crate::chat::tool_row::{self, Arg};
use crate::util::now_ms;
use agents::bot_chat::{From, Message, Says};
use agents::bots::{Bot, Verb};
use chat::Block;
use gpui_kit::base::text::TextView;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::sync::Arc;
use theme::*;

const RADIUS: f32 = 19.;
/// The corner next to a bubble of the same side.
const NEAR_RADIUS: f32 = 7.;
pub(super) const LINE: f32 = 21.;
/// How much of the chat's width a bubble takes at most.
pub(super) const SHARE: f32 = 0.8;

/// When what follows was said.
pub(super) fn time(at: i64) -> Div {
    div().w_full().text_center().text_size(px(12.)).font_weight(FontWeight::MEDIUM).text_color(TEXT_4).child(stamp(at, now_ms(), &chrono::Local))
}

/// A line between the bubbles: something that happened, not said.
pub(super) fn act(glyph: &str, ink: Token) -> Div {
    div().w_full().flex().items_center().justify_center().gap(px(6.)).text_size(px(12.5)).text_color(TEXT_3).child(icon(glyph, 14., ink))
}

/// Whether the bubbles right over and under one are of its side, so that it closes up with them.
#[derive(Clone, Copy)]
pub(super) struct Near {
    pub(super) over: bool,
    pub(super) under: bool,
}

/// The bot's side of the chat: a bubble or a card.
pub(super) fn theirs(near: Near) -> Div {
    let close = px(NEAR_RADIUS);
    div().min_w_0().rounded(px(RADIUS)).when(near.over, |d| d.rounded_tl(close)).when(near.under, |d| d.rounded_bl(close)).bg(THEIRS)
}

pub(super) fn words(d: Div) -> Div {
    d.px(px(15.)).py(px(9.)).text_size(px(14.)).line_height(px(LINE))
}

/// `text` in a bubble on the side of whoever writes to the bot.
fn ours(near: Near, text: impl IntoElement) -> Div {
    let close = px(NEAR_RADIUS);
    let bubble = div().max_w(px(look::WORDS)).min_w_0().rounded(px(RADIUS));
    words(bubble.when(near.over, |d| d.rounded_tr(close)).when(near.under, |d| d.rounded_br(close))).child(text)
}

impl Desktop {
    /// The message `m` of `chat`; `first` is the chat's first held one.
    #[expect(clippy::too_many_arguments, reason = "a row's own facts, which nothing else holds together")]
    pub(super) fn talk_message(&mut self, chat: &str, bot: &Bot, thread: &str, m: &Message, near: Near, first: bool, cx: &mut Context<Self>) -> AnyElement {
        match (m.kind, m.from) {
            _ if m.relayed(thread.is_empty()) => self.relay(chat, bot, m, first, false, cx),
            (Says::Threads, _) => self.threads_card(chat, m, near, cx),
            (Says::Ask, _) => self.ask_card(chat, thread, m, near, cx),
            (Says::Ended, _) => self.ended(thread, m, near, cx),
            (_, From::User) => self.said_by_user(chat, bot, m, near, cx).into_any_element(),
            (_, From::Automation) => act("bolt", TEXT_3).child(div().min_w_0().truncate().child(m.title.clone())).into_any_element(),
            _ => self.said_by_bot(chat, bot, thread, m, near, cx).into_any_element(),
        }
    }

    fn said_by_user(&self, chat: &str, bot: &Bot, m: &Message, near: Near, cx: &mut Context<Self>) -> Div {
        let fold = Fold { id: format!("said-{}", m.id), text: &m.text, cols: 72, line: LINE, ink: ON_MINE };
        let said = self.folded(fold, typed(&format!("typed-{}", m.id), &m.text), cx);
        let group = SharedString::from(format!("mine-{}", m.id));
        let copy = div().flex_none().pb(px(6.)).invisible().group_hover(group.clone(), |s| s.visible()).child(copy(m));
        let bubble = ours(near, said).bg(MINE).text_color(ON_MINE);
        let line = div().group(group).w_full().pl(relative(1. - SHARE)).flex().items_end().justify_end().gap(px(6.)).child(copy).child(bubble);
        let text = div().w_full().child(line);
        if !m.unsent {
            return text;
        }
        let (bot, thread, chat, id, said) = (bot.id.clone(), m.thread_id.clone(), chat.to_string(), m.id.clone(), m.text.clone());
        let again = ui::link(SharedString::from(format!("again-{}", m.id)), i18n::t("Try again")).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
            this.tell_bot(&bot, &chat, &thread, id.clone(), said.clone(), cx);
        }));
        let why = div().min_w_0().truncate().child(i18n::tf("Not sent: {}", &[&m.error]));
        text.child(div().mt(px(4.)).flex().items_center().justify_end().gap(px(8.)).text_size(px(12.)).text_color(FAILED_TEXT).child(why).child(again))
    }

    fn said_by_bot(&mut self, chat: &str, bot: &Bot, thread: &str, m: &Message, near: Near, cx: &mut Context<Self>) -> Div {
        let text = self.message_text(chat, m, cx);
        let bubble = words(sized(theirs(near), &m.text)).text_color(TEXT).child(text);
        let group = SharedString::from(format!("said-{}", m.id));
        let open = self.bots.talks.get(chat).is_some_and(|t| t.steps.contains(&m.id));
        let actions = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(2.))
            .pb(px(6.))
            .when(!open, |d| d.invisible().group_hover(group.clone(), |s| s.visible()))
            .child(copy(m))
            .children((m.steps > 0).then(|| self.steps_button(chat, bot, m, cx)));
        let fills = wide(&m.text);
        let held = div().flex().min_w_0().max_w(relative(SHARE)).when(fills, |d| d.flex_1()).child(bubble);
        // No wider than the bubble's widest, so that what is beside it stays there.
        let line = div().w_full().when(fills, |d| d.max_w(px(look::WIDE / SHARE))).flex().items_end().gap(px(6.)).child(held).child(actions);
        let told = (m.told && !thread.is_empty()).then(|| {
            div().mt(px(8.)).child(
                act("arrow-up", TEXT_3).child(
                    div()
                        .id(SharedString::from(format!("told-{}", m.id)))
                        .cursor_pointer()
                        .hover(|s| s.text_color(TEXT))
                        .child(i18n::t("Sent to the main chat"))
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.open_bot_tab(Tab::Chat, window, cx))),
                ),
            )
        });
        div().group(group).w_full().child(line).children(open.then(|| self.steps(bot, m))).children(told)
    }

    /// `m`'s markdown, kept parsed while it is scrolled off.
    pub(super) fn message_text(&mut self, chat: &str, m: &Message, cx: &mut Context<Self>) -> TextView {
        let (agent, cwd) = self.message_session(chat, m).map(|a| (a.id.clone(), a.cwd.clone())).unwrap_or_default();
        let this = cx.weak_entity();
        let open: Open = Arc::new(move |link, _, window, cx| {
            this.update(cx, |this, cx| this.chat_open(&agent, link, &cwd, window, cx)).ok();
        });
        let links = Links::new(&m.text, &self.prs, open.clone());
        let Some(talk) = self.bots.talks.get_mut(chat) else {
            return look(TextView::markdown(SharedString::from(m.id.clone()), m.text.clone()), links, open, None, None);
        };
        let diagrams = draws_diagram(&m.text).then(|| talk.diagrams_of(chat, &m.id, cx));
        let colours = has_code(&m.text).then(|| talk.colours_of(chat, m, cx)).flatten();
        talk.docs.get(&m.id, &m.text, false, cx, |doc| look(TextView::new(doc), links, open, colours, diagrams)).1
    }

    /// The thread `id`'s name over what came from it in the main chat, which it opens.
    pub(super) fn thread_link(&self, id: &str, m: &Message, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let title = self.named_thread(id)?.title();
        let id = id.to_string();
        Some(
            div()
                .id(SharedString::from(format!("from-{}", m.id)))
                .mb(px(2.))
                .flex()
                .items_center()
                .gap(px(5.))
                .cursor_pointer()
                .text_size(px(12.))
                .line_height(px(17.))
                .text_color(TEXT_3)
                .hover(|s| s.text_color(TEXT))
                .child(icon("conversation", 12., TEXT_3))
                .child(div().min_w_0().truncate().child(title))
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.open_thread(&id, window, cx))),
        )
    }

    fn steps_button(&self, chat: &str, bot: &Bot, m: &Message, cx: &mut Context<Self>) -> Stateful<Div> {
        let (chat, bot, id) = (chat.to_string(), bot.id.clone(), m.id.clone());
        let label = if m.steps == 1 { i18n::t("1 step").to_string() } else { i18n::tf("{} steps", &[&m.steps.to_string()]) };
        ui::chip(SharedString::from(format!("steps-{}", m.id)), false).h(px(24.)).text_color(TEXT_3).child(label).on_click(cx.listener(
            move |this, _: &ClickEvent, _, cx| {
                let Some(talk) = this.bots.talks.get_mut(&chat) else { return };
                if !talk.steps.remove(&id) {
                    talk.steps.insert(id.clone());
                    if this.agents.bots.steps(&id).is_none() {
                        this.ask_bot(&bot, Verb::Steps { message_id: id.clone() }, cx);
                    }
                }
                cx.notify();
            },
        ))
    }

    /// What the agent did before it said `m`, a line each.
    fn steps(&self, bot: &Bot, m: &Message) -> Div {
        let list = div().mt(px(6.)).mb(px(2.)).ml(px(14.)).flex().flex_col().gap(px(5.)).text_size(px(12.5)).text_color(TEXT_3);
        let Some(items) = self.agents.bots.steps(&m.id) else { return list.child(i18n::t("Reading…")) };
        let done = chat::for_provider(&bot.provider).transcript(items);
        let lines = done.turns.iter().flat_map(|t| &t.blocks).filter_map(|b| match b {
            Block::Tool(call) => {
                let (verb, arg) = tool_row::line(call);
                let glyph = if call.status == chat::ToolStatus::Failed { icon("x", 12., FAILED_TEXT) } else { icon("check", 12., TEXT_4) };
                let arg = match arg {
                    Arg::File(path) => path.rsplit('/').next().unwrap_or(&path).to_string(),
                    Arg::Text(arg) | Arg::Raw(arg) => arg,
                };
                let text = format!("{verb} {arg}");
                Some(div().flex().items_center().gap(px(8.)).child(glyph).child(div().min_w_0().truncate().child(text.trim().to_string())))
            }
            _ => None,
        });
        list.children(lines)
    }
}

fn copy(m: &Message) -> Stateful<Div> {
    let text = m.text.clone();
    ui::icon_button_sized(SharedString::from(format!("copy-{}", m.id)), "copy", 24., TEXT_3)
        .tooltip(|window, cx| Tooltip::new(i18n::t("Copy")).build(window, cx))
        .on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(text.clone())))
}
