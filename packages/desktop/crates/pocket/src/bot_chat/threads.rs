use super::logic::CONTENT_WIDTH;
use super::pixels::worker_mark;
use crate::bots::colors::*;
use crate::desktop::Desktop;
use crate::desktop::chrome::Overlay;
use agents::bots::{BotInfo, thread};
use agents::delegations::{Delegation, Phase, threads};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::collections::HashMap;
use theme::icon;

mod create;
mod draft;

#[derive(Clone, Default, PartialEq, Eq)]
pub(crate) enum View {
    #[default]
    Home,
    Thread {
        task: String,
    },
}

#[derive(Default)]
pub(crate) struct Threads {
    pub(crate) view: View,
    form: Option<create::Form>,
    drafts: HashMap<String, draft::Draft>,
    pub(crate) review: Option<super::review::Review>,
}

impl Threads {
    pub(crate) fn reset(&mut self) {
        self.view = View::Home;
        self.review = None;
    }

    pub(crate) fn picking(&self) -> bool {
        self.form.as_ref().is_some_and(create::Form::picking)
    }

    pub(crate) fn shut_picker(&mut self) {
        if let Some(f) = &mut self.form {
            f.shut();
        }
    }
}

fn action(id: impl Into<ElementId>, glyph: &'static str, label: &str) -> Stateful<Div> {
    crate::modals::focus::stop(div().id(id))
        .h(px(32.))
        .px(px(8.))
        .rounded(px(9.))
        .cursor_pointer()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.))
        .text_size(px(13.))
        .text_color(TEXT_BODY)
        .hover(|s| s.bg(FILL_2))
        .child(icon(glyph, 15., TEXT_2))
        .when(!label.is_empty(), |s| s.child(label.to_owned()))
}

/// Two goals handed to one Home chat share its child, so a thread is its child and its goal, as `agents::threads` keeps them.
fn same_thread(a: &Delegation, b: &Delegation) -> bool {
    a.child_id == b.child_id && a.goal.as_ref().map(|g| &g.id) == b.goal.as_ref().map(|g| &g.id)
}

impl Desktop {
    pub(crate) fn thread_list(&self, bot: &BotInfo) -> Vec<&Delegation> {
        Self::threads_for(&self.agents, bot, self.live_chat(bot))
    }

    fn threads_for<'a>(agents: &'a agents::Agents, bot: &BotInfo, live: Option<String>) -> Vec<&'a Delegation> {
        live.into_iter().flat_map(|id| agents.bot_delegations(&bot.id, &id)).flat_map(threads).collect()
    }

    fn thread_origin<'a>(&'a self, d: &'a Delegation) -> &'a Delegation {
        if d.child_id.is_empty() {
            return d;
        }
        self.agents.delegations.of(&d.parent_id).iter().find(|t| same_thread(t, d)).unwrap_or(d)
    }

    pub(crate) fn selected_thread(&self) -> Option<&Delegation> {
        let View::Thread { task, .. } = &self.bot_screens.threads.view else { return None };
        let bot = self.shown_bot()?;
        let home = self.live_chat(&bot)?;
        let d = self.agents.bot_delegations(&bot.id, &home).into_iter().flatten().find(|d| &d.task_id == task)?;
        if d.child_id.is_empty() {
            return Some(d);
        }
        self.agents.delegations.of(&d.parent_id).iter().rev().find(|t| same_thread(t, d))
    }

    pub(crate) fn show_threads(&mut self, view: View, cx: &mut Context<Self>) {
        self.bot_screens.threads.review = None;
        self.bot_screens.threads.view = view;
        if let Some(d) = self.selected_thread() {
            let child = d.child_id.clone();
            if !child.is_empty() && self.agents.holds_queue(&child) && self.agents.queues.ask(&child) {
                self.outbox.queue_list(&child);
            }
        }
        cx.notify();
    }

    pub(crate) fn open_thread_action(&self, bot: &BotInfo, d: &Delegation, cx: &mut Context<Self>) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let (owner, task) = (bot.id.clone(), d.task_id.clone());
        cx.listener(move |this, _: &ClickEvent, window, cx| {
            cx.stop_propagation();
            if matches!(this.overlay, Some(Overlay::WorkerLog(_))) {
                this.close_overlay(window, cx);
            }
            this.open_bot_thread(&owner, &task, window, cx);
        })
    }

    pub(crate) fn open_bot_thread(&mut self, bot: &str, task: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.open_bot(bot, window, cx);
        self.show_threads(View::Thread { task: task.into() }, cx);
    }

    /// Esc shuts the changes opened from the chat.
    pub(crate) fn thread_key(&mut self, key: &Keystroke, _: &mut Window, cx: &mut Context<Self>) -> bool {
        let shut = self.overlay.is_none() && key.key == "escape" && self.bot_screens.threads.review.take().is_some();
        if shut {
            cx.notify();
        }
        shut
    }
}
// pocketd routes a worker's permission to the home chat. Match the request, never the parent alone.
pub(crate) fn worker_permission(d: &Delegation, p: &agents::Permission) -> bool {
    !d.child_id.is_empty()
        && !d.phase().settled()
        && p.tool_name != "AskUserQuestion"
        && p.machine.is_none()
        && (p.agent_id == d.child_id || d.ask.as_ref().is_some_and(|a| a.agent_id == d.child_id && a.request_id == p.request_id))
}

fn reply_target<'a>(d: &'a Delegation, task: &str) -> Option<&'a str> {
    (d.task_id == task && !d.child_id.is_empty() && d.status != "queued").then_some(&d.child_id)
}

impl Desktop {
    fn thread_owner_bubble((fill, ink): (theme::Token, theme::Token)) -> Div {
        div().max_w(relative(0.78)).rounded(px(18.)).px(px(14.)).py(px(9.)).text_size(px(15.)).line_height(px(24.)).bg(fill).text_color(ink)
    }

    pub(crate) fn start_request(&self, d: &Delegation) -> Option<(&agents::Permission, String)> {
        let ask =
            self.agents.pending.iter().find(|p| p.agent_id == d.parent_id && p.detail.input.get("taskId").and_then(|v| v.as_str()) == Some(&d.task_id))?;
        let q = ask.questions().into_iter().next()?;
        Some((ask, q.options.first()?.description.clone()))
    }

    fn start_card(&self, bot: &BotInfo, d: &Delegation, cx: &mut Context<Self>) -> Option<Div> {
        let (ask, brief) = self.start_request(d)?;
        let q = ask.questions().into_iter().next()?;
        let open = self.answerable(&ask.request_id) && !self.bot_screens.chat.answered.contains(&ask.request_id);
        let choices = q
            .options
            .into_iter()
            .enumerate()
            .map(|(i, option)| {
                let request = ask.request_id.clone();
                let question = q.question.clone();
                let button = ui::button(("thread-answer", i), if i == 0 { ui::Variant::Primary } else { ui::Variant::Secondary }, None, option.label.clone())
                    .h(px(28.))
                    .px(px(12.))
                    .text_size(px(13.))
                    .rounded_full();
                if !open {
                    return crate::bots::tasks::off(button);
                }
                crate::modals::focus::stop(button).on_click(
                    cx.listener(move |this, _: &ClickEvent, _, cx| this.bot_answer(&request, &HashMap::from([(question.clone(), option.label.clone())]), cx)),
                )
            })
            .collect::<Vec<_>>();
        let failed = self.answer_failure(&ask.request_id, cx);
        let card = self
            .task_card(d, cx)
            .child(div().text_size(px(15.)).line_height(px(21.)).font_weight(FontWeight::SEMIBOLD).child("Start this worker?"))
            .child(div().mt(px(-6.)).text_size(px(13.)).text_color(TEXT_2).line_height(px(18.)).child(brief.clone()))
            .children(failed)
            .child(div().flex().gap(px(7.)).children(choices));
        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(div().flex().justify_end().child(Self::thread_owner_bubble(owner_colors(&bot.avatar)).child(brief)))
                .child(card),
        )
    }
    pub(crate) fn worker_thread(&mut self, bot: &BotInfo, d: &Delegation, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let colors = owner_colors(&bot.avatar);
        let key = &d.child_id;
        let task = d.task_id.clone();
        let log = action("thread-log", "activity", "Log")
            .bg(FILL_2)
            .rounded_full()
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.open_worker_log(&task, window, cx)));
        let source = self.source_page();
        let back = action("thread-back", "arrow-left", source.map_or("Chat", |p| p.name())).on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
            if this.source_page().is_some() { this.back_to_page(window, cx) } else { this.show_threads(View::Home, cx) }
        }));
        let back = (source.is_none() || !self.bots_narrow()).then_some(back);
        let title = div()
            .h(px(44.))
            .px(px(12.))
            .flex()
            .flex_none()
            .gap(px(7.))
            .items_center()
            .border_b_1()
            .border_color(SEPARATOR)
            .children(back)
            .child(worker_mark(d, "thread", cx))
            .child(div().min_w_0().flex_1().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).text_color(TEXT).truncate().child(d.title.clone()))
            .child(log);
        let draft = self.thread_origin(d).task_id.clone();
        let waiting = d.status == "queued" || key.is_empty();
        let state = self.thread_draft(&draft, window, cx);
        if state.waiting != waiting {
            state.waiting = waiting;
            state.input.update(cx, |s, cx| s.set_placeholder(if waiting { "Draft a reply" } else { "Reply in thread" }, window, cx));
        }
        let scroll = state.scroll.clone();
        let context = self.bot_text_ctx(bot, &draft, cx);
        let child = (!key.is_empty()).then_some(key);
        let entries = thread::fold(child.and_then(|id| self.agents.timelines.get(id)).map_or(&[], Vec::as_slice), &[]);
        let busy = child.and_then(|id| self.agents.get(id)).is_some_and(|a| a.status == "working");
        let mut messages = Vec::new();
        for e in entries {
            let id = format!("thread-{key}-{}", e.id);
            let (mine, text, reply, files) = match e.kind {
                thread::Kind::Ask { request_id, command, answer, .. } => {
                    if answer.is_empty()
                        && (self.agents.pending.iter().any(|p| p.request_id == request_id) || d.ask.as_ref().is_some_and(|a| a.request_id == request_id))
                    {
                        continue;
                    }
                    messages.push(self.bot_receipt(&id, &bot.name, &command, if answer.is_empty() { "gone" } else { &answer }, cx));
                    continue;
                }
                thread::Kind::Question { questions, output, open } => {
                    if !open || self.pending_question(key).is_none() {
                        messages.push(self.bot_question_answered(&id, &questions, &output, cx))
                    }
                    continue;
                }
                thread::Kind::Failed { text } if text == "interrupted" && d.phase() == Phase::Stopped => continue,
                thread::Kind::Failed { text } => {
                    messages.push(div().text_size(px(13.)).text_color(FAILED_TEXT).child(text));
                    continue;
                }
                thread::Kind::Owner { text, reply, files } => (true, text, reply, files),
                thread::Kind::Bot { text, live, .. } if !live || !busy => (false, text, None, vec![]),
                _ => continue,
            };
            let group = SharedString::from(format!("thread-{}-{}", key, e.id));
            let task = draft.clone();
            let excerpt = text.clone();
            let reply_action = ui::icon_button_sized(group.clone(), "reply-back", 28., TEXT_2)
                .invisible()
                .group_hover(group.clone(), |s| s.visible())
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.quote_thread(&task, &e.id, &excerpt, window, cx)));
            let files = (!files.is_empty()).then(|| self.bot_files(&bot.id, &group, &files, mine, cx));
            let empty = text.is_empty() && reply.is_none();
            let bubble = if mine {
                Self::thread_owner_bubble(colors)
                    .children(reply.map(|r| div().pl(px(8.)).border_l_2().border_color(colors.1).truncate().text_size(px(13.)).child(r.snippet)))
                    .child(super::text::selectable(&group, text))
            } else {
                div()
                    .max_w(relative(0.65))
                    .rounded(px(16.))
                    .px(px(13.))
                    .py(px(10.))
                    .text_size(px(15.))
                    .line_height(px(24.))
                    .bg(BOT_BUBBLE)
                    .shadow(vec![ui::ring(SEPARATOR_STRONG, 0.5)])
                    .child(self.bot_text(&group, &text, &context, cx))
            };
            let mut row = div().group(group).flex().items_center().gap(px(6.)).w_full().when(mine, |d| d.justify_end());
            row = if mine { row.child(reply_action).children((!empty).then_some(bubble)) } else { row.child(bubble).child(reply_action) };
            messages.push(div().w_full().flex_none().child(row).children(files));
        }
        let down =
            crate::delegated::unreachable_host(d, &self.fleet.hosts.list, &self.fleet.hosts.links).map(|host| crate::delegated::unreachable_label(&host));
        if let Some(why) = down.or_else(|| (!bot.host_error.is_empty()).then(|| bot.host_error.clone())) {
            messages.push(div().text_color(FAILED_TEXT).child(why));
        } else if !key.is_empty() && !d.phase().settled() {
            let mut asking = false;
            let permissions: Vec<_> = self.agents.pending.iter().filter(|p| worker_permission(d, p)).cloned().collect();
            for p in permissions {
                let cmd = if p.detail.command.is_empty() { p.parts().1 } else { p.detail.command.clone() };
                let body = self.bot_ask_body(bot, &format!("thread-{}", p.request_id), &p.request_id, &cmd, cx);
                messages.push(
                    self.task_card(d, cx)
                        .child(div().font_weight(FontWeight::SEMIBOLD).text_size(px(15.)).child(format!("{} wants to run a command", bot.name)))
                        .child(body),
                );
                asking = true;
            }
            if let Some(question) = self.worker_question(d, cx) {
                messages.push(div().child(question));
                asking = true;
            }
            if !asking {
                let activity = self.agents.get(key).map_or("", |a| a.activity.as_str());
                let status = super::workers::line(d, activity, crate::util::now_ms());
                let mut card = self.task_card(d, cx).child(div().line_height(px(20.)).child(status));
                if d.steps.len() > 1 {
                    card = card.child(super::workers::step_list(d));
                }
                messages.push(card.child(div().flex().child(self.stop_worker_button(bot, d, cx))));
            }
        } else if d.phase() == Phase::Done
            && let Some(pr) = &d.pr
        {
            messages.push(self.bot_proof_card(bot, &format!("thread-pr-{}", d.task_id), &d.task_id, pr, cx));
        } else if matches!(d.phase(), Phase::Stopped | Phase::Failed) {
            messages.push(div().text_size(px(13.)).text_color(TEXT_2).child(super::workers::tag(d).0));
        }
        let waiting = match (d.status.as_str(), d.queued_for.as_str()) {
            ("queued", "start") => Some("Starts when you press Start"),
            ("queued", "slot") => Some("Work starts when a worker is free."),
            ("queued" | "starting", _) => Some("The worker hasn't started yet."),
            _ => None,
        };
        let start = (d.queued_for == "start").then(|| self.start_card(bot, d, cx)).flatten();
        let body = div()
            .id(SharedString::from(format!("thread-body-{}", d.task_id)))
            .track_scroll(&scroll)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .child(
                div()
                    .w_full()
                    .max_w(px(CONTENT_WIDTH + 32.))
                    .mx_auto()
                    .flex_none()
                    .p(px(16.))
                    .pt(px(22.))
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(
                        div()
                            .text_center()
                            .text_size(px(12.))
                            .line_height(px(17.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(TEXT_2)
                            .mb(px(9.))
                            .child(format!("{} started this thread", bot.name)),
                    )
                    .map(|v| {
                        if let Some(card) = start {
                            v.child(card)
                        } else if let Some(hint) = waiting {
                            v.child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .gap(px(8.))
                                    .pb(px(8.))
                                    .child(super::worker_tag_pill(d))
                                    .child(div().text_center().text_size(px(13.)).text_color(TEXT_2).child(hint)),
                            )
                        } else {
                            v
                        }
                    })
                    .children(messages),
            );
        let mut pane = div().relative().flex_1().min_w_0().min_h_0().flex().flex_col();
        let target = draft.clone();
        let body = self.bot_selection(&draft, body.into_any_element(), cx);
        pane = pane.child(title).child(body).child(crate::chat::composer::drop_zone(cx.listener(move |this, paths: &ExternalPaths, _, cx| {
            this.attach_thread(&target, paths.paths().iter().cloned().map(crate::board::DraftFile::Path), cx)
        })));
        if waiting.is_some() || child.is_some_and(|id| self.agents.get(id).is_some()) {
            let mut foot = div().flex_none().w_full().max_w(px(CONTENT_WIDTH + 32.)).mx_auto().px(px(16.)).pb(px(18.));
            if child.is_some()
                && let Some(q) = self.agents.queues.of(key).iter().rev().find(|e| e.origin == "user")
            {
                let (agent, id) = (key.clone(), q.id.clone());
                foot = foot.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .text_color(TEXT_2)
                        .text_size(px(12.))
                        .child(div().flex_1().min_w_0().truncate().child(format!("Queued · {}", q.text)))
                        .child(action("undo-thread", "x", "Undo").on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.outbox.queue_cancel(&agent, &id);
                            cx.notify()
                        }))),
                );
            }
            pane = pane.child(foot.child(self.thread_composer(&draft, window, cx)));
        }
        pane
    }
}

#[cfg(test)]
mod tests {
    use super::Delegation;

    #[test]
    fn routed_approvals_follow_the_worker_request_not_the_home_chat() {
        let p = agents::Permission { request_id: "r".into(), agent_id: "home".into(), tool_name: "Bash".into(), ..Default::default() };
        let mut d = Delegation {
            child_id: "worker".into(),
            parent_id: "home".into(),
            status: "working".into(),
            ask: Some(agents::delegations::WorkerAsk { agent_id: "worker".into(), request_id: "r".into(), command: "pwd".into() }),
            ..Default::default()
        };
        assert!(super::worker_permission(&d, &p));
        d.child_id = "other".into();
        assert!(!super::worker_permission(&d, &p));
        d.child_id = "worker".into();
        d.ask.as_mut().unwrap().request_id = "new".into();
        assert!(!super::worker_permission(&d, &p));
        d.status = "completed".into();
        assert!(!super::worker_permission(&d, &p));
    }

    #[test]
    fn queued_draft_can_only_reach_its_own_worker_after_start() {
        let mut d = Delegation { task_id: "t".into(), status: "queued".into(), ..Default::default() };
        assert_eq!(super::reply_target(&d, "t"), None);
        d.status = "starting".into();
        assert_eq!(super::reply_target(&d, "t"), None);
        d.child_id = "worker".into();
        d.status = "working".into();
        assert_eq!(super::reply_target(&d, "t"), Some("worker"));
        assert_eq!(super::reply_target(&d, "other"), None);
    }
}
