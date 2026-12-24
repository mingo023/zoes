use super::logic::{Phase, Section, Tab};
use super::menu::{Menu, more_button};
use super::panel::empty;
use crate::desktop::Desktop;
use crate::util::{ago, now_ms};
use agents::Summary;
use agents::bots::{Bot, Verb};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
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

struct Thread {
    id: String,
    title: String,
    phase: Phase,
    unread: bool,
    when: String,
}

impl Desktop {
    pub(super) fn ask_thread(&mut self, verb: Verb, cx: &mut Context<Self>) {
        let Some(bot) = self.bot_shown().map(|b| b.id.clone()) else { return };
        self.ask_bot(&bot, verb, cx);
    }

    fn phase_text(&self, phase: Phase, bot: &Bot) -> String {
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
        let now = now_ms();
        let threads: Vec<Thread> = self
            .bot_threads(bot)
            .into_iter()
            .map(|(phase, a)| Thread {
                id: a.id.clone(),
                title: self.thread_title(a),
                phase,
                unread: phase == Phase::Idle && a.status == "done",
                when: ago(a.updated_at, now),
            })
            .collect();
        if threads.is_empty() {
            return empty("conversation", "No threads yet", "Ask for something in the chat. Work that takes a while gets its own thread.").into_any_element();
        }
        let on = match super::tabs_of(&self.bots, &self.agents, &bot.id).at() {
            Tab::Thread(id) => Some(id.clone()),
            _ => None,
        };
        let sections: Vec<Div> = Section::ALL
            .into_iter()
            .filter_map(|section| {
                let held: Vec<&Thread> = threads.iter().filter(|t| t.phase.section() == section).collect();
                (!held.is_empty()).then(|| self.thread_section(section, &held, on.as_deref(), cx))
            })
            .collect();
        div().flex().flex_col().gap(px(10.)).children(sections).into_any_element()
    }

    fn thread_section(&self, section: Section, held: &[&Thread], on: Option<&str>, cx: &mut Context<Self>) -> Div {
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
            .child(div().font_weight(FontWeight::MEDIUM).text_color(TEXT_4).child(held.len().to_string()))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                if !this.bots.folded.remove(&section) {
                    this.bots.folded.insert(section);
                }
                cx.notify();
            }));
        let rows: Vec<Div> = if open { held.iter().map(|t| self.thread_row(t, on == Some(&t.id), cx)).collect() } else { Vec::new() };
        div().flex().flex_col().child(div().h(px(28.)).flex().items_center().child(head)).children(rows)
    }

    fn thread_row(&self, t: &Thread, on: bool, cx: &mut Context<Self>) -> Div {
        let group = SharedString::from(format!("thread-row-{}", t.id));
        let menu = Menu::Thread(t.id.clone());
        let more = more_button(SharedString::from(format!("thread-more-{}", t.id)), group.clone(), self.bots.menu.as_ref() == Some(&menu));
        let (open, context) = (t.id.clone(), t.id.clone());
        let body = div()
            .id(SharedString::from(format!("thread-{}", t.id)))
            .h(px(34.))
            .px(px(8.))
            .flex()
            .items_center()
            .gap(px(9.))
            .rounded(px(8.))
            .cursor_pointer()
            .when(on, |d| d.bg(FILL_3))
            .when(!on, |d| d.hover(|s| s.bg(FILL_1)))
            .child(div().w(px(16.)).flex_none().flex().justify_center().child(mark(SharedString::from(format!("thread-mark-{}", t.id)), t.phase, 15.)))
            .child(div().flex_1().min_w_0().truncate().text_size(px(13.)).text_color(if t.phase == Phase::Done { TEXT_3 } else { TEXT }).child(t.title.clone()))
            .when(t.unread, |d| d.child(ui::dot(7., ACCENT_FILL)))
            .child(div().flex_none().text_size(px(11.5)).text_color(TEXT_4).group_hover(group.clone(), |s| s.invisible()).child(t.when.clone()))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.open_thread(&open, window, cx)))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| this.bot_menu_at(Menu::Thread(context.clone()), e.position, cx)),
            );
        div().group(group).relative().child(body).child(div().absolute().top(px(5.)).right(px(4.)).child(self.hang_bot_menu(menu, more, 28., true, cx)))
    }

    /// One thread: its title and state over its chat. `tab` is one shown as a tab, which has no way back to the list.
    pub(super) fn thread_view(&mut self, a: &Summary, bot: &Bot, tab: bool, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let (id, terminal) = (a.id.clone(), a.terminal_id.clone());
        let title = self.thread_title(a);
        let phase = super::logic::Phase::of(a, self.agents.bots.done(&a.id), self.bot_online(bot));
        let menu = Menu::Thread(id.clone());
        let more = ui::icon_button_sized("thread-menu", "more", 24., TEXT_2).when(self.bots.menu.as_ref() == Some(&menu), |d| d.bg(FILL_3));
        let more = self.hang_bot_menu(menu, more, 28., true, cx);
        let state = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .text_size(px(12.5))
            .text_color(if phase == Phase::Failed { FAILED_TEXT } else { TEXT_2 })
            .child(mark(SharedString::from(format!("thread-state-{id}")), phase, 14.))
            .child(self.phase_text(phase, bot));
        let error = (phase == Phase::Failed && !a.error.is_empty()).then(|| div().text_size(px(12.5)).text_color(TEXT_3).line_clamp(3).child(a.error.clone()));
        let work = self.thread_work_line(a, cx);
        let head = div()
            .flex_none()
            .px(px(16.))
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
                    .child(div().flex_1().min_w_0().line_clamp(2).text_size(px(16.)).line_height(px(21.)).font_weight(FontWeight::SEMIBOLD).child(title))
                    .when(tab, |d| d.child(more.flex_none())),
            )
            .child(state)
            .children(error)
            .children(work);
        div().size_full().min_h_0().flex().flex_col().child(head).child(self.bot_chat(terminal, window, cx))
    }

    /// The chat in `terminal`, which takes the keys when pressed.
    pub(super) fn bot_chat(&mut self, terminal: String, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let press = terminal.clone();
        let chat = self.chat_view(&terminal, window, cx);
        div().relative().flex_1().min_h_0().flex().flex_col().child(chat).capture_any_mouse_down(cx.listener(move |this, _: &MouseDownEvent, window, cx| {
            if this.terminal.focused.as_deref() != Some(press.as_str()) {
                this.focus_chat_or_terminal(press.clone(), window, cx);
            }
        }))
    }

    /// The panel's bar over a thread: back to the list, its menu, and the panel's close.
    pub(super) fn thread_bar(&self, id: &str, cx: &mut Context<Self>) -> [AnyElement; 2] {
        let back = ui::button("thread-back", ui::Variant::Ghost, Some("arrow-left"), i18n::t("Threads"))
            .h(px(28.))
            .px(px(9.))
            .rounded(px(8.))
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.close_thread(window, cx)));
        let tab = id.to_string();
        let widen = ui::icon_button_sized("thread-to-tab", "fullscreen", 24., TEXT_2)
            .tooltip(|window, cx| Tooltip::new(i18n::t("Open in a tab")).build(window, cx))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.open_bot_tab(Tab::Thread(tab.clone()), window, cx)));
        let menu = Menu::Thread(id.to_string());
        let more = ui::icon_button_sized("thread-more", "more", 24., TEXT_2).when(self.bots.menu.as_ref() == Some(&menu), |d| d.bg(FILL_3));
        let more = self.hang_bot_menu(menu, more, 28., true, cx);
        [back.into_any_element(), div().flex().flex_none().items_center().gap(px(2.)).child(widen).child(more).into_any_element()]
    }
}
