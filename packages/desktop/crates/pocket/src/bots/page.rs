use super::logic::{Phase, Tab, Tabs};
use super::menu::Menu;
use super::threads::mark;
use crate::desktop::chrome::drag_area;
use crate::desktop::{Desktop, caption};
use crate::mascot::{STILL, face, mascot};
use crate::panels::strip::close_over;
use agents::bots::Bot;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;

const TAB_MAX: f32 = 240.;
/// A thread's tab narrows down to this before the row scrolls.
const TAB_MIN: f32 = 128.;

impl Desktop {
    /// The Bots page: one bot's tabs and chat, with its panel beside them.
    pub(crate) fn bots_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        self.name_bot_field(window, cx);
        let bot = self.bot_shown().cloned();
        let (strip, body, panel) = match bot {
            None => (self.bots_bar(None, cx), self.no_bots(cx), None),
            Some(_) if self.bots.all => (self.bots_bar(Some("All bots"), cx), self.bots_grid(cx).into_any_element(), None),
            Some(bot) => {
                let tabs = super::tabs_of(&self.bots, &self.agents, &bot.id);
                // Before the strip, which holds the caption buttons only when the panel doesn't.
                let panel = self.bot_panel(&bot, window, cx);
                (self.bot_strip(&bot, &tabs, cx), self.bot_body(&bot, tabs.at(), window, cx), panel)
            }
        };
        let card = div().size_full().min_w_0().flex().flex_col().child(strip).child(body);
        crate::panels::shell(None, [card.into_any_element()], panel)
    }

    fn bots_bar(&self, title: Option<&'static str>, cx: &mut Context<Self>) -> Div {
        let (pad, toggle) = self.bar_start(6., cx);
        let bar = drag_area(div())
            .h(px(40.))
            .flex_none()
            .pl(px(pad))
            .pr(px(6.))
            .flex()
            .items_center()
            .gap(px(2.))
            .border_b_1()
            .border_color(SEPARATOR)
            .children(toggle)
            .children(title.map(|t| div().px(px(10.)).text_size(px(13.)).font_weight(FontWeight::MEDIUM).child(i18n::t(t))))
            .child(caption::drag_space(div().flex_1().self_stretch()));
        with_caption(bar)
    }

    fn no_bots(&self, cx: &mut Context<Self>) -> AnyElement {
        let new = ui::button("bots-first", ui::Variant::Primary, Some("plus"), i18n::t("New bot"))
            .mt(px(10.))
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.new_bot(window, cx)));
        div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .text_center()
            .child(mascot(STILL, 84.))
            .child(div().mt(px(6.)).text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).child(i18n::t("Make your first bot")))
            .child(
                div()
                    .max_w(px(360.))
                    .text_size(px(13.))
                    .line_height(px(19.))
                    .text_color(TEXT_3)
                    .child(i18n::t("Give it a job. You talk to it in one chat, and it starts a thread for each piece of work.")),
            )
            .child(new)
            .into_any_element()
    }

    fn bot_strip(&self, bot: &Bot, tabs: &Tabs, cx: &mut Context<Self>) -> Div {
        let (pad, toggle) = self.bar_start(12., cx);
        let items: Vec<AnyElement> = tabs.iter().enumerate().map(|(i, t)| self.bot_tab(i, t, t == tabs.at(), bot, cx).into_any_element()).collect();
        let open = self.bots.menu == Some(Menu::NewTab);
        let plus = ui::icon_button_sized("bot-new-tab", "plus", 24., TEXT_2)
            .when(open, |d| d.bg(FILL_3))
            .when(!open, |d| d.tooltip(|window, cx| Tooltip::new(i18n::t("Open a tab")).build(window, cx)));
        let plus = self.hang_bot_menu(Menu::NewTab, plus, 30., false, cx).flex_none();
        let side = self.bot_panel_open();
        let toggle_side = ui::icon_button_sized("bot-panel-toggle", "sidebar-right", 24., if side { TEXT } else { TEXT_2 })
            .when(side, |d| d.bg(FILL_2))
            .tooltip(move |window, cx| Tooltip::new(i18n::t(if side { "Hide panel" } else { "Show panel" })).build(window, cx))
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.toggle_bot_panel(window, cx)));
        let bar = drag_area(div())
            .h(px(40.))
            .flex_none()
            .pl(px(pad))
            .pr(px(6.))
            .flex()
            .items_center()
            .gap(px(2.))
            .border_b_1()
            .border_color(SEPARATOR)
            .children(toggle)
            .child(div().id("bot-tabs").min_w_0().flex().items_center().gap(px(2.)).overflow_x_scroll().track_scroll(&self.bots.strip).children(items))
            .child(plus.ml(px(2.)))
            .child(caption::drag_space(div().flex_1().self_stretch()))
            .child(toggle_side);
        with_caption(bar)
    }

    fn bot_tab(&self, i: usize, tab: &Tab, on: bool, bot: &Bot, cx: &mut Context<Self>) -> Stateful<Div> {
        let ink = if on { TEXT } else { TEXT_2 };
        let glyph = |name: &str| icon(name, 14., ink).into_any_element();
        let (lead, label, state) = match tab {
            Tab::Chat => (face(16.).into_any_element(), bot.name.clone(), None),
            Tab::Prs => (glyph("pull-request"), i18n::t("Pull requests").to_string(), None),
            Tab::Changes => (glyph("branch"), i18n::t("Changes").to_string(), None),
            Tab::Thread(id) => {
                let now = self.thread_now(id);
                let phase = now.map(|t| t.phase).filter(|p| !matches!(p, Phase::Idle | Phase::Done));
                (glyph("conversation"), now.map(|t| t.title()).unwrap_or_default(), phase.map(|p| mark(("bot-tab-mark", i), p, 14.)))
            }
        };
        let (open, close, middle) = (tab.clone(), tab.clone(), tab.clone());
        let shuts = *tab != Tab::Chat;
        let shut = shuts.then(|| {
            let button = ui::control(div().id(("bot-tab-close", i)))
                .size(px(18.))
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .rounded(px(5.))
                .hover(|s| s.bg(FILL_3))
                .child(icon("x", 11., TEXT_3))
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    cx.stop_propagation();
                    this.close_bot_tab(&close, window, cx);
                }));
            close_over(button, if on { FILL_3 } else { FILL_1 }).invisible().group_hover("bot-tab", |s| s.visible())
        });
        ui::control(div().id(("bot-tab", i)))
            .group("bot-tab")
            .relative()
            .h(px(28.))
            .map(|d| if matches!(tab, Tab::Thread(_)) { d.min_w(px(TAB_MIN)) } else { d.flex_none() })
            .max_w(px(TAB_MAX))
            .px(px(8.))
            .flex()
            .items_center()
            .gap(px(6.))
            .rounded(px(7.))
            .cursor_pointer()
            .text_size(px(13.))
            .font_weight(FontWeight::MEDIUM)
            .when(on, |d| d.bg(FILL_3).text_color(TEXT))
            .when(!on, |d| d.text_color(TEXT_2).hover(|s| s.bg(FILL_1).text_color(TEXT_BODY)))
            .child(lead)
            .child(div().flex_1().min_w_0().truncate().child(label))
            .children(state)
            .children(shut)
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.open_bot_tab(open.clone(), window, cx)))
            .on_mouse_down(MouseButton::Middle, cx.listener(move |this, _: &MouseDownEvent, window, cx| this.close_bot_tab(&middle, window, cx)))
    }

    fn bot_body(&mut self, bot: &Bot, tab: &Tab, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        match tab {
            Tab::Chat => self.bot_main_chat(bot, window, cx),
            Tab::Thread(id) => self.thread_view(id, bot, window, cx).into_any_element(),
            Tab::Prs => self.bot_prs(bot, cx),
            Tab::Changes => self.bot_changes(bot, cx),
        }
    }

    fn bot_main_chat(&mut self, bot: &Bot, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let note = if !self.bot_online(bot) {
            let text = i18n::tf("{} is offline. You can write to {} when it is back.", &[&self.bot_host_name(&bot.id), &bot.name]);
            Some(banner("laptop", text))
        } else if bot.paused {
            let id = bot.id.clone();
            let resume = small("bot-resume", ui::Variant::Secondary, i18n::t("Resume"))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.pause_bot(&id, cx)));
            Some(banner("status-paused", i18n::tf("{} is paused. Its automations wait.", &[&bot.name])).child(resume))
        } else {
            None
        };
        div().flex_1().min_h_0().flex().flex_col().children(note).child(self.bot_talk(bot, "", window, cx)).into_any_element()
    }
}

/// `bar` ending in the caption buttons where it holds them.
fn with_caption(bar: Div) -> Div {
    match caption::in_bar() {
        Some(buttons) => bar.pr_0().child(buttons.self_stretch()),
        None => bar,
    }
}

fn banner(glyph: &str, text: String) -> Div {
    div()
        .flex_none()
        .min_h(px(40.))
        .pl(px(16.))
        .pr(px(10.))
        .py(px(6.))
        .flex()
        .items_center()
        .gap(px(9.))
        .border_b(px(0.5))
        .border_color(SEPARATOR)
        .text_size(px(12.5))
        .text_color(TEXT_2)
        .child(icon(glyph, 15., TEXT_2))
        .child(div().flex_1().child(text))
}

/// A button the size a panel's rows take.
pub(super) fn small(id: impl Into<ElementId>, v: ui::Variant, label: impl IntoElement) -> Stateful<Div> {
    ui::button(id, v, None, label).h(px(28.)).rounded(px(14.)).text_size(px(12.5))
}
