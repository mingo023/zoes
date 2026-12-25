use super::logic::{Phase, Section, Tab, ThreadNow, ThreadRow, run_time, thread_rows};
use super::menu::{Menu, more_button};
use super::panel::empty;
use crate::desktop::Desktop;
use crate::util::{ago, now_ms};
use agents::bot_chat::Says;
use agents::bots::{Bot, Verb};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::ops::Range;
use theme::*;

/// `phase` as a mark `size` px wide.
pub(super) fn mark(id: impl Into<ElementId>, phase: Phase, size: f32) -> AnyElement {
    let (name, ink) = match phase {
        Phase::Working => {
            let id = id.into();
            return ui::own_view(id.clone(), move || gradient_spinner(id.clone(), size).into_any_element()).into_any_element();
        }
        Phase::Needs => ("status-needs", WAITING),
        Phase::Failed => ("circle-x", FAILED_TEXT),
        Phase::Away => ("clock", TEXT_3),
        Phase::Idle => ("status-paused", TEXT_3),
        Phase::Done => ("circle-check", SUCCESS_TEXT),
    };
    icon(name, size, ink).into_any_element()
}

/// The height of the list's rows, its sections' heads among them.
const ROW: f32 = 34.;

impl Desktop {
    pub(super) fn ask_thread(&mut self, verb: Verb, cx: &mut Context<Self>) {
        let Some(bot) = self.bot_shown().map(|b| b.id.clone()) else { return };
        self.ask_bot(&bot, verb, cx);
    }

    pub(super) fn phase_text(&self, phase: Phase, bot: &Bot) -> String {
        match phase {
            Phase::Needs => i18n::t("Needs you").into(),
            Phase::Failed => i18n::t("Stopped by an error").into(),
            Phase::Working => i18n::t("Working").into(),
            Phase::Away => i18n::tf("{} is offline", &[&self.bot_host_name(&bot.id)]),
            Phase::Idle => i18n::t("Idle").into(),
            Phase::Done => i18n::t("Done").into(),
        }
    }

    /// The panel's list of threads.
    pub(super) fn bot_threads_page(&mut self, bot: &Bot, cx: &mut Context<Self>) -> AnyElement {
        let phases: Vec<Phase> = self.bot_threads(bot).iter().map(|t| t.phase).collect();
        if phases.is_empty() {
            return empty("conversation", "No threads yet", "Ask for something in the chat. Work that takes a while gets its own thread.").into_any_element();
        }
        let rows = thread_rows(&phases, &self.bots.folded);
        let scroll = self.bots.threads.clone();
        let draw = cx.processor(|this, range: Range<usize>, _, cx| this.thread_list_rows(range, cx));
        let list = uniform_list("bot-threads", rows.len(), draw).track_scroll(&scroll).size_full().px(px(12.)).pb(px(12.));
        div().relative().size_full().child(list).vertical_scrollbar(&scroll).into_any_element()
    }

    fn thread_list_rows(&self, range: Range<usize>, cx: &mut Context<Self>) -> Vec<Div> {
        let Some(bot) = self.bot_shown() else { return Vec::new() };
        let on = match super::tabs_of(&self.bots, &self.agents, &bot.id).at() {
            Tab::Thread(id) => Some(id.clone()),
            _ => None,
        };
        let threads = self.bot_threads(bot);
        let rows = thread_rows(&threads.iter().map(|t| t.phase).collect::<Vec<_>>(), &self.bots.folded);
        let shown = rows.get(range).unwrap_or_default().iter();
        shown
            .map(|row| match row {
                ThreadRow::Head(section, held) => self.thread_section(*section, *held, cx),
                ThreadRow::Thread(i) => self.thread_row(&threads[*i], on.as_deref() == Some(&threads[*i].thread.id), cx),
            })
            .map(|row| row.w_full())
            .collect()
    }

    fn thread_section(&self, section: Section, held: usize, cx: &mut Context<Self>) -> Div {
        let open = !self.bots.folded.contains(&section);
        let head = div()
            .id(section.name())
            .h(px(24.))
            .pl(px(4.))
            .pr(px(6.))
            .flex()
            .items_center()
            .gap(px(5.))
            .rounded(px(6.))
            .cursor_pointer()
            .text_size(px(12.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(TEXT_3)
            .hover(|s| s.text_color(TEXT))
            .child(ui::disclosure(open, 12., TEXT_3))
            .child(i18n::t(section.name()))
            .child(div().font_weight(FontWeight::MEDIUM).text_color(TEXT_4).child(held.to_string()))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                if !this.bots.folded.remove(&section) {
                    this.bots.folded.insert(section);
                }
                cx.notify();
            }));
        div().h(px(ROW)).pb(px(2.)).flex().items_end().child(head)
    }

    fn thread_row(&self, t: &ThreadNow, on: bool, cx: &mut Context<Self>) -> Div {
        let group = SharedString::from(format!("thread-row-{}", t.thread.id));
        let menu = Menu::Thread(t.thread.id.clone());
        let more = more_button(SharedString::from(format!("thread-more-{}", t.thread.id)), group.clone(), self.bots.menu.as_ref() == Some(&menu));
        let (open, context) = (t.thread.id.clone(), t.thread.id.clone());
        let body = div()
            .id(SharedString::from(format!("thread-{}", t.thread.id)))
            .h(px(ROW))
            .px(px(8.))
            .flex()
            .items_center()
            .gap(px(9.))
            .rounded(px(8.))
            .cursor_pointer()
            .when(on, |d| d.bg(FILL_3))
            .when(!on, |d| d.hover(|s| s.bg(FILL_1)))
            .child(div().w(px(16.)).flex_none().flex().justify_center().child(mark(SharedString::from(format!("thread-mark-{}", t.thread.id)), t.phase, 15.)))
            .child(div().flex_1().min_w_0().truncate().text_size(px(13.)).text_color(if t.phase == Phase::Done { TEXT_3 } else { TEXT }).child(t.title()))
            .when(t.unread(), |d| d.child(ui::dot(7., ACCENT_FILL)))
            .child(div().flex_none().text_size(px(11.5)).text_color(TEXT_4).group_hover(group.clone(), |s| s.invisible()).child(ago(t.moved_at(), now_ms())))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.open_thread(&open, window, cx)))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| this.bot_menu_at(Menu::Thread(context.clone()), e.position, cx)),
            );
        div().group(group).relative().child(body).child(div().absolute().top(px(5.)).right(px(4.)).child(self.hang_bot_menu(menu, more, 28., true, cx)))
    }

    /// One thread: its title and state over its chat.
    pub(super) fn thread_view(&mut self, id: &str, bot: &Bot, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let Some(now) = self.thread_now(id) else { return div() };
        let ThreadNow { phase, session, .. } = now;
        let (title, why) = (now.title(), now.error().to_string());
        let menu = Menu::Thread(id.to_string());
        let more = ui::icon_button_sized("thread-menu", "more", 24., TEXT_2).when(self.bots.menu.as_ref() == Some(&menu), |d| d.bg(FILL_3));
        let more = self.hang_bot_menu(menu, more, 28., true, cx);
        let since = self.agents.bots.chat(id).and_then(|c| c.asked_at()).filter(|_| phase == Phase::Working);
        let ran = since.and_then(|at| run_time(at, now_ms())).map(|t| format!(" · {t}")).unwrap_or_default();
        let state = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .text_size(px(12.5))
            .text_color(if phase == Phase::Failed { FAILED_TEXT } else { TEXT_2 })
            .child(mark(SharedString::from(format!("thread-state-{id}")), phase, 14.))
            .child(self.phase_text(phase, bot) + &ran);
        // The chat says why itself when that is what ended the thread.
        let said = self.agents.bots.chat(id).and_then(|c| c.messages.last()).is_some_and(|m| m.kind == Says::Ended);
        let error = (phase == Phase::Failed && !said && !why.is_empty()).then(|| div().text_size(px(12.5)).text_color(TEXT_3).line_clamp(3).child(why));
        let work = session.and_then(|a| self.thread_work_line(id, a, cx));
        let head = div()
            .flex_none()
            .w_full()
            .px(px(super::chat::SIDE))
            .pt(px(10.))
            .pb(px(12.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .line_clamp(2)
                            .text_ellipsis()
                            .text_size(px(16.))
                            .line_height(px(21.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .child(more.flex_none()),
            )
            .child(state)
            .children(error)
            .children(work);
        div().size_full().min_h_0().flex().flex_col().child(head).child(self.bot_talk(bot, id, window, cx))
    }
}
