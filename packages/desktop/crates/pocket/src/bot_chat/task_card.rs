//! A task the bot was given, as one live card in its chat: where it stands, what it asks, and the way to it.

use crate::bots::tasks::ids::state_id;
use crate::bots::tasks::logic as tasks;
use crate::bots::tasks::{small, state_tag};
use crate::desktop::Desktop;
use crate::modals::focus::{mark, stop};
use crate::sidebar::rail::tipped;
use agents::Question;
use agents::bots::BotInfo;
use agents::bots::work::{TaskKey, WorkRow};
use agents::delegations::Delegation;
use gpui_kit::*;
use std::collections::HashMap;
use std::time::{Duration, Instant};
use theme::*;

const ASK_IN: Duration = Duration::from_millis(220);
const STEP_IN: Duration = Duration::from_millis(240);
const HAND_IN: Duration = Duration::from_millis(250);

/// What came to the shown chat's cards while it was on screen, and when, so each comes in once. A step is what a card
/// says of live work, or of what was handed in.
#[derive(Default)]
pub(super) struct Arrivals {
    bot: String,
    asks: HashMap<String, Option<Instant>>,
    steps: HashMap<TaskKey, (String, Option<Instant>)>,
}

impl Arrivals {
    /// Takes the asks and the latest steps `bot`'s cards show now; what a chat just opened holds has already arrived.
    pub(super) fn note(&mut self, bot: &str, asks: impl Iterator<Item = String>, steps: impl Iterator<Item = (TaskKey, String)>, now: Instant) {
        let here = self.bot == bot;
        if !here {
            *self = Self { bot: bot.into(), ..Default::default() };
        }
        let came = here.then_some(now);
        self.asks = asks.map(|id| (id.clone(), self.asks.get(&id).copied().unwrap_or(came))).collect();
        self.steps = steps
            .map(|(key, step)| {
                let at = match self.steps.get(&key) {
                    Some((old, at)) if *old == step => *at,
                    Some((_, at)) => at.filter(|t| now.duration_since(*t) < STEP_IN).or(came),
                    None => None,
                };
                (key, (step, at))
            })
            .collect();
    }

    fn ask(&self, id: &str) -> bool {
        self.asks.get(id).copied().flatten().is_some_and(|t| t.elapsed() < ASK_IN)
    }

    fn step(&self, key: &TaskKey) -> bool {
        self.steps.get(key).and_then(|s| s.1).is_some_and(|t| t.elapsed() < HAND_IN)
    }
}

/// What a task waits on its owner to answer.
#[derive(Clone)]
enum Ask {
    Question { request: String, questions: Vec<Question> },
    Permission { request: String, command: String },
}

impl Ask {
    fn request(&self) -> &str {
        match self {
            Ask::Question { request, .. } | Ask::Permission { request, .. } => request,
        }
    }
}

/// What the card says under its title. The queue leaves out what was handed in, for its page to say; here it is the news.
fn said(row: &WorkRow, bot: &str) -> String {
    if row.state == "review" { row.preview.trim().to_string() } else { tasks::preview(row, bot) }
}

impl Desktop {
    fn workers_on<'a>(&'a self, bot: &BotInfo, task: &'a str) -> impl Iterator<Item = &'a Delegation> {
        let home = self.live_chat(bot);
        let groups = home.map(|h| self.agents.bot_delegations(&bot.id, &h)).unwrap_or_default();
        groups.into_iter().flatten().filter(move |d| d.bot_task == task)
    }

    fn task_asks(&self, bot: &BotInfo, task: &str) -> Vec<Ask> {
        let mut out = Vec::new();
        for d in self.workers_on(bot, task) {
            for p in self.agents.pending.iter().filter(|p| super::threads::worker_permission(d, p)) {
                let command = if p.detail.command.is_empty() { p.parts().1 } else { p.detail.command.clone() };
                out.push(Ask::Permission { request: p.request_id.clone(), command });
            }
            let asked = self.agents.pending.iter().filter(|p| p.agent_id == d.child_id && p.tool_name == "AskUserQuestion");
            out.extend(asked.map(|p| Ask::Question { request: p.request_id.clone(), questions: p.questions() }));
        }
        out
    }

    /// Notes what the chat's cards show, before they are drawn.
    pub(super) fn note_cards(&mut self, bot: &BotInfo) {
        let keys: Vec<TaskKey> = self.bot_screens.chat.tasks.values().map(|t| TaskKey::new(&bot.id, t)).collect();
        let asks: Vec<String> = keys.iter().flat_map(|k| self.task_asks(bot, &k.task)).map(|a| a.request().to_string()).collect();
        let steps: Vec<(TaskKey, String)> = keys
            .into_iter()
            .filter_map(|k| self.agents.work.row(&k).filter(|r| matches!(r.state.as_str(), "working" | "review")).map(|r| said(r, &bot.name)).map(|s| (k, s)))
            .collect();
        self.bot_screens.chat.arrivals.note(&bot.id, asks.into_iter(), steps.into_iter(), Instant::now());
    }

    pub(super) fn bot_task_card(&mut self, bot: &BotInfo, task: &str, cx: &mut Context<Self>) -> AnyElement {
        let key = TaskKey::new(&bot.id, task);
        let shell = || div().w_full().max_w(px(520.)).rounded(px(12.)).bg(crate::bots::colors::BOT_BUBBLE).shadow(vec![ui::ring(HAIRLINE, 1.)]);
        let plain = |state: &str, said: &'static str| {
            shell()
                .id(SharedString::from(format!("task-card-{task}")))
                .child(mark(SharedString::from(format!("task-card-state-{state}"))))
                .p(px(12.))
                .text_size(px(13.))
                .line_height(px(19.))
                .text_color(TEXT_2)
                .child(said)
        };
        let cache = self.agents.work.tasks.get(&key);
        if cache.is_some_and(|t| t.gone) {
            return plain("removed", "This task was removed.").into_any_element();
        }
        let Some(row) = cache.and_then(|t| t.row.clone()) else {
            if cache.is_none_or(|t| t.card_failed.is_none()) {
                return plain("loading", "Loading task…").into_any_element();
            }
            let again = small("task-card-retry", ui::Variant::Secondary, None, "Retry");
            let again = self.bot_screens.writes.press(
                "",
                again,
                cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.agents.work.retry_card(&this.outbox.local, &key);
                    cx.notify();
                }),
            );
            return plain("failed", "Couldn’t load this task.").flex().items_center().justify_between().gap(px(8.)).child(again).into_any_element();
        };
        let asks = if row.state == "needs" { self.task_asks(bot, task) } else { vec![] };
        let said = asks.is_empty().then(|| said(&row, &bot.name)).filter(|s| !s.is_empty());
        let saved = row.copy.then(|| {
            let line = self.row_updated(&row).map_or("Offline".into(), |at| format!("Offline · {at}"));
            div().text_size(px(12.)).line_height(px(17.)).text_color(TEXT_2).child(line)
        });
        let still = cx.reduce_motion();
        let said = said.map(|s| {
            let line = div().text_size(px(14.)).line_height(px(21.)).text_color(TEXT_BODY).line_clamp(3).text_ellipsis().child(s);
            if still || !self.bot_screens.chat.arrivals.step(&key) {
                return line.into_any_element();
            }
            let id = SharedString::from(format!("task-step-{task}"));
            if row.state == "review" {
                let rise = Animation::new(HAND_IN).with_easing(ease_out_quint());
                return line.relative().with_animation(id, rise, |d, t| d.opacity(t).top(px(8. * (1. - t)))).into_any_element();
            }
            line.with_animation(id, Animation::new(STEP_IN), |d, t| d.opacity(t)).into_any_element()
        });
        let top = tipped(stop(div().id(SharedString::from(format!("task-card-{task}")))), "View task")
            .group("task-card")
            .p(px(12.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .rounded(px(12.))
            .cursor_pointer()
            .hover(|s| s.bg(FILL_1))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(state_tag(&row.state))
                    .child(div().flex_1().min_w_0().truncate().text_size(px(12.)).text_color(TEXT_2).child(row.project_name.clone()))
                    .child(icon("chevron-right", 16., TEXT_2)),
            )
            .child(div().text_size(px(15.)).line_height(px(21.)).font_weight(FontWeight::SEMIBOLD).text_color(TEXT).child(row.title.clone()))
            .children(said)
            .children(saved)
            .child(mark(SharedString::from(format!("task-card-state-{}", state_id(&row.state)))))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.open_task_from_chat(key.clone(), window, cx)));
        let asks: Vec<AnyElement> = asks.into_iter().map(|ask| self.task_ask(bot, ask, cx)).collect();
        shell().child(top).children(asks).into_any_element()
    }

    /// One thing the task asks, under a rule on its card.
    fn task_ask(&mut self, bot: &BotInfo, ask: Ask, cx: &mut Context<Self>) -> AnyElement {
        let request = ask.request().to_string();
        let body = match ask {
            Ask::Question { questions, .. } => self.question_form(&request, &questions, cx).into_any_element(),
            Ask::Permission { command, .. } => {
                let who = div().mb(px(8.)).text_size(px(13.)).line_height(px(19.)).text_color(TEXT_BODY).child(format!("{} wants to run", bot.name));
                div().child(who).child(self.permission_form(bot, &request, &command, cx)).into_any_element()
            }
        };
        let body = div()
            .id(SharedString::from(format!("task-ask-{request}")))
            .relative()
            .mx(px(12.))
            .pt(px(12.))
            .pb(px(12.))
            .border_t_1()
            .border_color(SEPARATOR)
            .child(body);
        if cx.reduce_motion() || !self.bot_screens.chat.arrivals.ask(&request) {
            return body.into_any_element();
        }
        let fade = Animation::new(ASK_IN).with_easing(ease_out_quint());
        body.with_animation(SharedString::from(format!("task-ask-in-{request}")), fade, |d, t| d.opacity(t).top(px(-6. * (1. - t)))).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{Arrivals, Duration, Instant, STEP_IN, TaskKey, WorkRow, said};

    #[test]
    fn a_card_says_what_was_handed_in_though_the_queue_does_not() {
        let row = |state: &str| WorkRow { state: state.into(), preview: "Fixed the badge.".into(), ..Default::default() };
        assert_eq!(said(&row("review"), "Mira"), "Fixed the badge.");
        assert_eq!(said(&row("approved"), "Mira"), "");
        assert_eq!(said(&row("working"), "Mira"), "Fixed the badge.");
    }

    fn key() -> TaskKey {
        TaskKey::new("mira", "t1")
    }

    fn note(a: &mut Arrivals, bot: &str, ask: Option<&str>, step: &str, now: Instant) {
        a.note(bot, ask.map(String::from).into_iter(), [(key(), step.to_string())].into_iter(), now);
    }

    #[test]
    fn what_a_chat_held_when_opened_does_not_come_in_again() {
        let mut a = Arrivals::default();
        note(&mut a, "mira", Some("r1"), "Reading", Instant::now());
        assert!(!a.ask("r1") && !a.step(&key()));
        note(&mut a, "pip", Some("r2"), "Testing", Instant::now());
        assert!(!a.ask("r2") && !a.step(&key()), "another bot's chat opens settled too");
    }

    #[test]
    fn a_question_and_a_step_come_in_once_as_they_arrive() {
        let mut a = Arrivals::default();
        let start = Instant::now();
        note(&mut a, "mira", None, "Reading", start);
        note(&mut a, "mira", Some("r1"), "Testing", start);
        assert!(a.ask("r1") && a.step(&key()));
        let (ask, step) = (a.asks["r1"], a.steps[&key()].1);
        note(&mut a, "mira", Some("r1"), "Testing", start + Duration::from_secs(5));
        assert_eq!((a.asks["r1"], a.steps[&key()].1), (ask, step), "seen again, it stays where it was");
    }

    #[test]
    fn steps_close_together_share_one_fade() {
        let mut a = Arrivals::default();
        let start = Instant::now();
        note(&mut a, "mira", None, "One", start);
        note(&mut a, "mira", None, "Two", start);
        note(&mut a, "mira", None, "Three", start + STEP_IN / 2);
        assert_eq!(a.steps[&key()], ("Three".into(), Some(start)));
        note(&mut a, "mira", None, "Four", start + STEP_IN * 2);
        assert_eq!(a.steps[&key()].1, Some(start + STEP_IN * 2));
    }
}
