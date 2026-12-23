//! What a task asks its owner: each session's open question or permission, in the forms its chat draws.

use super::acts::Answered;
use super::logic;
use super::page::{heading, note, well};
use crate::desktop::Desktop;
use agents::bots::work::WorkAsk;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::time::Duration;

const ARRIVES: Duration = Duration::from_millis(220);

impl Desktop {
    pub(super) fn note_answers(&mut self) {
        let Some((key, t)) = self.picked_task() else { return };
        let key = key.clone();
        let sent = t.page.iter().flat_map(|p| &p.asks).rfind(|a| !a.expired && self.bot_screens.chat.answered.contains(&a.request_id));
        let Some(request) = sent.map(|a| a.request_id.clone()) else { return };
        let tasks = &mut self.bot_screens.tasks;
        if !tasks.answered.iter().any(|a| a.request == request) {
            let (after, visit) = (logic::queue_after(&tasks.rows, &key), tasks.visit);
            tasks.answered.retain(|a| a.key != key);
            tasks.answered.push(Answered { key, request, visit, after });
        }
    }

    pub(super) fn ask_box(&mut self, bot: &str, ask: &WorkAsk, cx: &mut Context<Self>) -> Div {
        if ask.expired {
            let gone = if ask.kind == "permission" { "This permission request expired." } else { "This question expired." };
            return well().child(note(ask.actor.clone())).child(heading(ask.text.clone())).child(note(gone).id("answer-stale"));
        }
        let pending = self.agents.pending.iter().find(|p| p.request_id == ask.request_id && p.agent_id == ask.agent_id).cloned();
        let body = match (pending, self.agents.bots.bot(bot).cloned()) {
            (Some(p), Some(bot)) if ask.kind == "permission" => {
                let (verb, what) = p.parts();
                let why = p.detail.description.clone();
                let head = heading(format!("{} {}", ask.actor, verb.to_lowercase()));
                let form = self.permission_form(&bot, &ask.request_id, &what, cx);
                well().child(head).when(!why.is_empty() && why != what, |d| d.child(note(why))).child(form)
            }
            (Some(p), _) => well().child(note(format!("{} asked", ask.actor))).child(self.question_form(&ask.request_id, &p.questions(), cx)),
            _ if self.bot_screens.chat.answered.contains(&ask.request_id) => well().child(note("Answer sent").id("answer-sending")),
            _ => well().child(note("This question expired.").id("answer-stale")),
        };
        let fresh = self.bot_screens.tasks.reader.arrivals.ask(&ask.request_id, ARRIVES);
        if !fresh {
            return div().child(body);
        }
        let id = SharedString::from(format!("task-ask-in-{}", ask.request_id));
        div().child(body.relative().with_animation(id, Animation::new(ARRIVES).with_easing(ease_out_quint()), |d, t| d.opacity(t).top(px(-6. * (1. - t)))))
    }
}
