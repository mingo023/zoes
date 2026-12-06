//! Bot Home's Activity tab: what needs the owner, what is at work, and the automations that run as the bot.

use super::BotHomeEvent;
use super::logic::{Busy, Need, fold};
use super::rows::{column, row, section};
use gpui_kit::*;
use theme::*;
use ui::Variant;

/// An automation that runs as the bot, as its row says it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct AutoRow {
    pub id: String,
    pub name: String,
    /// "Today at 9:00", "Paused", ... from `next_run_text`.
    pub next: String,
    pub enabled: bool,
}

/// What the Activity tab shows, handed down by Desktop each frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ActivityFrame {
    /// The bot's name.
    pub bot: String,
    pub needs: Vec<Need>,
    pub busy: Vec<Busy>,
    pub automations: Vec<AutoRow>,
}

impl ActivityFrame {
    /// The asks that show, and the "Show N more" link when some fold.
    pub(crate) fn needs_shown(&self, open: bool) -> (&[Need], Option<String>) {
        let (shown, hidden) = fold(self.needs.len(), open);
        (&self.needs[..shown], (hidden > 0).then(|| format!("Show {hidden} more")))
    }

    pub(crate) fn automations_hint(&self) -> String {
        format!("Ask {} in chat to run something on a schedule or when something happens.", self.bot)
    }
}

impl EventEmitter<BotHomeEvent> for Activity {}

#[derive(Default)]
pub(crate) struct Activity {
    frame: ActivityFrame,
    /// "Show N more" was pressed for this bot.
    needs_open: bool,
}

impl Activity {
    pub(crate) fn set(&mut self, frame: ActivityFrame, cx: &mut Context<Self>) {
        if self.frame != frame {
            if self.frame.bot != frame.bot {
                self.needs_open = false;
            }
            self.frame = frame;
            crate::region::notify_after_draw(cx);
        }
    }
}

/// A click that shows the session `agent` (in `terminal`).
fn open_session(agent: &str, terminal: &str) -> impl Fn(&mut Activity, &ClickEvent, &mut Window, &mut Context<Activity>) + 'static {
    let (agent, terminal) = (agent.to_string(), terminal.to_string());
    move |_, _, _, cx| cx.emit(BotHomeEvent::OpenSession { agent: agent.clone(), terminal: terminal.clone() })
}

impl Render for Activity {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let f = &self.frame;
        let (shown, more) = f.needs_shown(self.needs_open);
        let mut needs: Vec<AnyElement> = shown
            .iter()
            .enumerate()
            .map(|(i, n)| {
                let avatar = ui::agent_avatar(("need-avatar", i), &n.provider, String::new()).into_any_element();
                let open = ui::button(("need-open", i), Variant::Secondary, None, "Open").on_click(cx.listener(open_session(&n.agent, &n.terminal)));
                row(("need", i), avatar, &n.title, &n.detail).child(open).into_any_element()
            })
            .collect();
        if let Some(more) = more {
            needs.push(
                div()
                    .px(px(10.))
                    .py(px(6.))
                    .child(ui::link("needs-more", more).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.needs_open = true;
                        cx.notify();
                    })))
                    .into_any_element(),
            );
        }
        let busy = f
            .busy
            .iter()
            .enumerate()
            .map(|(i, b)| {
                let avatar = ui::agent_avatar(("busy-avatar", i), &b.provider, String::new()).into_any_element();
                let detail = if b.worker { "Worker" } else { "Home" };
                row(("busy", i), avatar, &b.title, detail).cursor_pointer().on_click(cx.listener(open_session(&b.agent, &b.terminal))).into_any_element()
            })
            .collect();
        let automations = f
            .automations
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let id = a.id.clone();
                row(("auto", i), icon("clock", 14., TEXT_3).into_any_element(), &a.name, &a.next)
                    .cursor_pointer()
                    .children((!a.enabled).then(|| ui::tag("Paused")))
                    .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| cx.emit(BotHomeEvent::OpenAutomation(id.clone()))))
                    .into_any_element()
            })
            .collect();
        column("bot-activity")
            .child(section("Needs you", f.needs.len(), needs, Some("Nothing needs you".into())))
            .child(section("In progress", f.busy.len(), busy, Some("Nothing is running.".into())))
            .child(section("Automations", f.automations.len(), automations, Some(f.automations_hint())))
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: with it, `#[test]` here hit the recursion limit on CI.
    use super::ActivityFrame;
    use crate::bot_home::logic::Need;

    fn need(i: usize, approval: bool) -> Need {
        Need {
            agent: format!("a{i}"),
            terminal: format!("t{i}"),
            title: format!("Ask {i}"),
            detail: String::new(),
            approval,
            provider: "claude".into(),
            at: i as i64,
        }
    }

    #[test]
    fn needs_you_shows_five_asks_and_says_how_many_more_fold_under_it() {
        let frame = ActivityFrame { bot: "SEO watcher".into(), needs: (0..7).map(|i| need(i, i < 2)).collect(), ..Default::default() };
        let (shown, more) = frame.needs_shown(false);
        assert_eq!(shown.iter().map(|n| n.agent.as_str()).collect::<Vec<_>>(), ["a0", "a1", "a2", "a3", "a4"]);
        assert_eq!(more, Some("Show 2 more".to_string()));
        let (shown, more) = frame.needs_shown(true);
        assert_eq!((shown.len(), more), (7, None));
    }

    #[test]
    fn the_automations_hint_names_the_bot() {
        let frame = ActivityFrame { bot: "SEO watcher".into(), ..Default::default() };
        assert_eq!(frame.automations_hint(), "Ask SEO watcher in chat to run something on a schedule or when something happens.");
    }
}
