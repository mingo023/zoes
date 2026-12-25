use super::dialog::Dialog;
use super::logic::When;
use super::panel::{boxed, empty};
use crate::automations::glyph::glyph;
use crate::automations::logic::{fallback_name, stamp, when_label};
use crate::desktop::Desktop;
use crate::util::now_ms;
use agents::automations::{Automation, AutomationDraft, Run, RunStatus, Schedule};
use agents::bots::Bot;
use chrono::Local;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;

/// How many of an automation's runs its dialog lists.
const RUNS: usize = 5;

impl Desktop {
    pub(super) fn bot_automations_page(&self, bot: &Bot, cx: &mut Context<Self>) -> AnyElement {
        let list: Vec<Automation> = self.agents.bots.automations(&bot.id).cloned().collect();
        let new = ui::button("bot-auto-new", ui::Variant::Secondary, Some("plus"), i18n::t("New automation"))
            .h(px(28.))
            .rounded(px(14.))
            .text_size(px(12.5))
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.open_automation_dialog(None, window, cx)));
        let new = div().flex().flex_none().child(new);
        if list.is_empty() {
            let hint = i18n::tf("Tell {} what to do and when, or set it up here.", &[&bot.name]);
            return div().h_full().flex().flex_col().child(new).child(empty("bolt", "Nothing on a schedule", hint).flex_1()).into_any_element();
        }
        let rows: Vec<AnyElement> = list.iter().enumerate().map(|(i, a)| self.automation_row(i, a, bot, cx)).collect();
        let hint = div().px(px(4.)).text_size(px(12.)).text_color(TEXT_3).child(i18n::t("Each run reports in the main chat."));
        div().flex().flex_col().gap(px(10.)).child(new).child(boxed(rows)).child(hint).into_any_element()
    }

    fn automation_row(&self, i: usize, a: &Automation, bot: &Bot, cx: &mut Context<Self>) -> AnyElement {
        let last = self.agents.bots.runs(&a.id).next().map(|r| r.status);
        let late = match last {
            Some(RunStatus::Failed) => Some(("last run failed", FAILED_TEXT)),
            Some(RunStatus::Running | RunStatus::Pending) => Some(("working now", WORKING)),
            _ => None,
        };
        let (open, id, key, on) = (a.id.clone(), a.id.clone(), bot.id.clone(), a.enabled);
        let when = div()
            .flex()
            .gap(px(4.))
            .text_size(px(11.5))
            .text_color(TEXT_3)
            .child(when_label(&a.schedule))
            .children(late.map(|(text, ink)| div().text_color(ink).child(format!("· {}", i18n::t(text)))));
        let body = div()
            .id(("bot-auto", i))
            .flex_1()
            .min_w_0()
            .pl(px(12.))
            .py(px(9.))
            .flex()
            .items_center()
            .gap(px(11.))
            .cursor_pointer()
            .child(icon("clock", 15., TEXT_2))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(div().truncate().text_size(px(13.)).font_weight(FontWeight::MEDIUM).text_color(if on { TEXT } else { TEXT_3 }).child(a.name.clone()))
                    .child(when),
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.open_automation_dialog(Some(&open), window, cx)));
        let switch = div().id(("bot-auto-switch", i)).px(px(12.)).py(px(9.)).cursor_pointer().child(ui::toggle(("bot-auto-toggle", i), on)).on_click(
            cx.listener(move |this, _: &ClickEvent, _, cx| {
                if let Some(outbox) = this.outbox.of_agent(&key) {
                    outbox.automation_enable(&id, !on);
                }
                cx.notify();
            }),
        );
        div().flex().items_center().child(body).child(switch).into_any_element()
    }

    /// Opens automation `id` of the bot on screen, or a blank one.
    fn open_automation_dialog(&mut self, id: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(bot) = self.bot_shown().cloned() else { return };
        let was = id.and_then(|id| self.agents.bots.automations(&bot.id).find(|a| a.id == id)).cloned();
        let start = Schedule::Days { days: vec![1, 2, 3, 4, 5], time: crate::automations::logic::DEFAULT_TIME.into() };
        let (when, time) = When::of(was.as_ref().map_or(&start, |a| &a.schedule));
        self.open_bot_dialog(Dialog::Automation { bot: bot.id, was: was.map(Box::new), when, error: None }, window, cx);
        self.bots.fields.time.update(cx, |s, cx| s.set_value(time, window, cx));
    }

    /// Saves the automation in the dialog; what stands in its way otherwise.
    pub(super) fn save_bot_automation(&self, bot: &str, was: Option<&Automation>, when: &When, cx: &App) -> Result<(), String> {
        let fields = &self.bots.fields;
        let (name, prompt) = (fields.name.read(cx).value().trim().to_string(), fields.text.read(cx).value().trim().to_string());
        let provider = self.agents.bots.get(bot).map(|b| b.provider.clone()).unwrap_or_default();
        let schedule = when.schedule(&fields.time.read(cx).value());
        let zoned = matches!(schedule, Schedule::Days { .. });
        let draft = AutomationDraft {
            id: was.map(|a| a.id.clone()),
            name: if name.is_empty() { fallback_name(&prompt) } else { name },
            prompt,
            provider,
            folder: String::new(),
            schedule,
            enabled: was.is_none_or(|a| a.enabled),
            access: String::new(),
            new_worktree: false,
            base: String::new(),
            model: String::new(),
            effort: String::new(),
            time_zone: was.filter(|_| zoned).map(|a| a.time_zone.clone()).unwrap_or_default(),
            bot_id: hosts::session::untag(bot).1.to_string(),
        };
        if let Some(problem) = draft.problem() {
            return Err(i18n::t(problem).to_string());
        }
        let outbox = self.outbox.of_agent(bot).ok_or_else(|| i18n::tf("{} is offline", &[&self.bot_host_name(bot)]))?;
        outbox.automation_save(draft);
        Ok(())
    }

    /// An automation's last runs, each opening the chat it reports in.
    pub(super) fn automation_runs(&self, id: &str, cx: &mut Context<Self>) -> Option<Div> {
        let runs: Vec<Run> = self.agents.bots.runs(id).take(RUNS).cloned().collect();
        let now = now_ms();
        let rows: Vec<AnyElement> = runs
            .into_iter()
            .enumerate()
            .map(|(i, r)| {
                let thread = self.agents.get(&r.agent_id).map(|a| (a.id.clone(), crate::status::title(a)));
                let row = div()
                    .id(("bot-run", i))
                    .h(px(36.))
                    .px(px(12.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(div().w(px(16.)).flex().justify_center().child(glyph(r.status, 14., ("bot-run-mark", i))))
                    .child(div().flex_none().text_size(px(13.)).child(stamp(r.started_at, now, &Local)))
                    .child(div().flex_1());
                match thread {
                    Some((id, title)) => row
                        .cursor_pointer()
                        .hover(|s| s.bg(FILL_1))
                        .child(div().min_w_0().truncate().text_size(px(12.5)).text_color(TEXT_3).child(title))
                        .child(icon("chevron-right", 13., TEXT_4))
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.close_overlay(window, cx);
                            _ = this.open_bot_session(&id, window, cx);
                        })),
                    None => row.when(!r.why.is_empty(), |d| d.child(div().min_w_0().truncate().text_size(px(12.)).text_color(TEXT_3).child(r.why.clone()))),
                }
                .into_any_element()
            })
            .collect();
        (!rows.is_empty()).then(|| boxed(rows))
    }
}
