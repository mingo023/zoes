use super::Desktop;
use super::bubble::{Near, SHARE, act, theirs, words};
use super::look::WORDS;
use crate::bots::logic::{Phase, ThreadNow};
use crate::bots::threads::mark;
use crate::util::{ago_long, now_ms};
use agents::bot_chat::Message;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::*;
use theme::*;

impl Desktop {
    /// The threads started in one turn, each as it is now. It stays where they were started.
    pub(super) fn threads_card(&mut self, chat: &str, m: &Message, near: Near, cx: &mut Context<Self>) -> AnyElement {
        let rows: Vec<AnyElement> = m.thread_ids.iter().filter_map(|id| self.card_row(chat, id, cx)).collect();
        if rows.is_empty() {
            return act("conversation", TEXT_3).child(i18n::t("Its threads were deleted")).into_any_element();
        }
        theirs(near).w_full().max_w(px(440.)).p(px(5.)).flex().flex_col().gap(px(1.)).children(rows).into_any_element()
    }

    /// The thread `id` over what it was asked, which its chevron opens.
    fn card_row(&mut self, chat: &str, id: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.named_thread(id)?;
        let brief = self.agents.bots.chat(chat).and_then(|c| c.brief(id)).cloned();
        let key = format!("brief-{id}");
        let open = self.unfolded(&key);
        let asked = brief.as_ref().filter(|_| open).map(|b| self.relayed_text(chat, b, cx).into_any_element());
        let end = match brief {
            Some(_) => ui::icon_button_sized(SharedString::from(key.clone()), if open { "chevron-up" } else { "chevron-down" }, 24., TEXT_3)
                .tooltip(move |window, cx| Tooltip::new(i18n::t(if open { "Hide what it was asked" } else { "Show what it was asked" })).build(window, cx))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    cx.stop_propagation();
                    this.toggle_fold(&key, cx);
                }))
                .into_any_element(),
            None => icon("chevron-right", 13., TEXT_4).into_any_element(),
        };
        let row = self.thread_line(SharedString::from(format!("card-{id}")), self.named_thread(id)?, end, cx);
        let asked = asked.map(|a| div().pl(px(37.)).pr(px(14.)).pt(px(2.)).pb(px(10.)).child(a));
        Some(div().w_full().flex().flex_col().child(row).children(asked).into_any_element())
    }

    fn thread_line(&self, id: SharedString, t: ThreadNow, end: AnyElement, cx: &mut Context<Self>) -> Stateful<Div> {
        let host = self.agents.bots.get(&t.thread.bot_id).map(|b| self.phase_text(t.phase, b)).unwrap_or_default();
        let state = match t.phase {
            Phase::Done => host,
            _ => format!("{host} · {}", ago_long(t.moved_at(), now_ms())),
        };
        let stat = t.session.and_then(|a| {
            let pr = self.prs.get(&a.tree).map(|p| (p.additions as usize, p.deletions as usize));
            pr.or_else(|| self.repos.get(&a.tree).map(|r| r.files.iter().fold((0, 0), |(x, y), f| (x + f.added, y + f.removed)))).filter(|(x, y)| x + y > 0)
        });
        let open = t.thread.id.clone();
        div()
            .id(id.clone())
            .w_full()
            .px(px(10.))
            .py(px(8.))
            .flex()
            .items_center()
            .gap(px(11.))
            .rounded(px(14.))
            .cursor_pointer()
            .hover(|s| s.bg(FILL_2))
            .child(div().w(px(16.)).flex_none().flex().justify_center().child(mark(SharedString::from(format!("{id}-mark")), t.phase, 15.)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(1.))
                    .child(div().truncate().text_size(px(13.5)).line_height(px(18.)).font_weight(FontWeight::MEDIUM).text_color(TEXT).child(t.title()))
                    .child(
                        div()
                            .truncate()
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .text_color(if t.phase == Phase::Failed { FAILED_TEXT } else { TEXT_3 })
                            .child(state),
                    ),
            )
            .children(stat.map(|(added, removed)| ui::diffstat(added, removed)))
            .child(end)
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.open_thread(&open, window, cx)))
    }

    /// A thread's work that ended without an answer, and why.
    pub(super) fn ended(&self, thread: &str, m: &Message, near: Near, cx: &mut Context<Self>) -> AnyElement {
        let said = if m.error.is_empty() { i18n::t("Stopped").to_string() } else { i18n::tf("Stopped by an error: {}", &[&m.error]) };
        if !thread.is_empty() {
            return act("circle-x", FAILED_TEXT).child(div().min_w_0().child(said)).into_any_element();
        }
        let source = self.thread_link(&m.thread_id, m, cx);
        let ink = if m.error.is_empty() { TEXT_2 } else { FAILED_TEXT };
        let bubble = words(theirs(near).max_w(px(WORDS))).text_color(ink).children(source).child(said);
        div().w_full().pr(relative(1. - SHARE)).flex().child(bubble).into_any_element()
    }
}
