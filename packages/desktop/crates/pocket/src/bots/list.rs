use super::dialog::{Dialog, Draft};
use super::logic::{Line, Phase, line};
use super::menu::{Menu, more_button};
use crate::desktop::Desktop;
use crate::desktop::chrome::{Column, HAS_LIGHTS, HEADER, SEAM, TOGGLE, aside_head_pad, aside_title, drag_area, seam_grip};
use crate::mascot::face;
use crate::sidebar::rail::{bottom_bar, slot};
use crate::status::Status;
use crate::util::{ago, now_ms};
use agents::bots::Bot;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use store::bots::Folder;
use theme::*;
use workspace::tree::Axis;

/// A bot dragged by its row, drawn at the pointer.
#[derive(Clone)]
struct DragBot {
    id: String,
    name: String,
}

impl Render for DragBot {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        ui::pop(div()).h(px(40.)).px(px(10.)).flex().items_center().gap(px(9.)).text_size(px(13.5)).text_color(TEXT).child(face(24.)).child(self.name.clone())
    }
}

/// What a bot's row or card says of it.
pub(super) struct Row {
    id: String,
    name: String,
    when: String,
    line: Line,
    unread: bool,
    wants_you: bool,
}

impl Row {
    fn new(d: &Desktop, bot: &Bot, now: i64) -> Self {
        let chat = d.agents.get(&bot.agent_id);
        let threads = d.bot_threads(bot);
        let phases: Vec<Phase> = threads.iter().map(|t| t.phase).collect();
        let waiting = threads.iter().find(|t| t.phase == Phase::Needs).map(|t| t.thread.agent_id.as_str());
        let status = chat.and_then(Status::of);
        let asking = chat.filter(|_| status == Some(Status::NeedsYou)).map(|a| a.id.as_str()).or(waiting);
        let ask = asking.and_then(|id| d.agents.pending.iter().find(|p| p.agent_id == id)).map(|p| match p.questions().first() {
            Some(q) => q.question.clone(),
            None => p.ask(),
        });
        let last = d.agents.bots.chat(&bot.id).and_then(|c| c.last_said());
        let line = line(d.bot_online(bot), bot.paused, status, last, &phases, ask);
        let latest = threads.iter().map(|t| t.moved_at()).chain(chat.map(|a| a.updated_at)).max().unwrap_or_default();
        Self {
            id: bot.id.clone(),
            name: bot.name.clone(),
            when: ago(latest, now),
            unread: status == Some(Status::Done),
            wants_you: matches!(line, Line::Asks(_) | Line::Need(_)),
            line,
        }
    }
}

fn says(row: &Row, host: impl Fn() -> String) -> Div {
    let text = |s: String| div().truncate().child(s);
    let marked = |dot: Token, s: String| div().flex().items_center().gap(px(7.)).child(ui::dot(6., dot)).child(text(s));
    match &row.line {
        Line::Offline => text(i18n::tf("{} is offline", &[&host()])),
        Line::Paused => text(i18n::t("Paused").into()),
        Line::Asks(ask) => text(i18n::tf("Needs your input: {}", &[ask])),
        Line::Need(1) => marked(WAITING_DOT, i18n::t("1 thread needs you").into()).text_color(WAITING_TEXT),
        Line::Need(n) => marked(WAITING_DOT, i18n::tf("{} threads need you", &[&n.to_string()])).text_color(WAITING_TEXT),
        Line::Replying => marked(WORKING, i18n::t("Replying…").into()),
        Line::Running(1) => marked(WORKING, i18n::t("1 thread working").into()),
        Line::Running(n) => marked(WORKING, i18n::tf("{} threads working", &[&n.to_string()])),
        Line::You(asked) => text(i18n::tf("You: {}", &[asked])),
        Line::Said(said) if said.is_empty() => text(i18n::t("No messages yet").into()),
        Line::Said(said) => text(said.clone()),
    }
}

/// The name and time over the line of what the bot is at.
fn two_lines(row: &Row, hides_time: Option<SharedString>, host: impl Fn() -> String) -> Div {
    let time = div().flex_none().text_size(px(11.5)).text_color(TEXT_4).child(row.when.clone());
    let name = div().flex_1().min_w_0().truncate().text_size(px(13.5)).font_weight(FontWeight::MEDIUM).text_color(TEXT).child(row.name.clone());
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(div().flex().items_center().gap(px(8.)).child(name).child(time.when_some(hides_time, |d, group| d.group_hover(group, |s| s.invisible()))))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .text_size(px(12.5))
                .text_color(TEXT_3)
                .child(div().flex_1().min_w_0().child(says(row, host)))
                .when(row.unread, |d| d.child(ui::dot(7., ACCENT_FILL))),
        )
}

impl Desktop {
    /// The bots in the sidebar's place.
    pub(crate) fn bots_column(&self, wide: f32, cx: &mut Context<Self>) -> Div {
        let sidebar = self.sidebar.read(cx);
        let title = aside_title(HAS_LIGHTS, self.has_rail(), self.layout, sidebar.lead.at(), sidebar.drawer.open);
        let rail = (!self.has_rail()).then(|| sidebar.rail.clone());
        let toggle = title.toggle.map(|toggle| {
            slot("aside-collapse", false, TOGGLE)
                .child(icon(toggle.icon(), 17., TEXT_2))
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.toggle_sidebar(&crate::actions::ToggleSidebar, window, cx)))
        });
        let top = drag_area(div())
            .h(px(HEADER))
            .flex_none()
            .ml(px(-8.))
            .pl(px(aside_head_pad(HAS_LIGHTS, self.has_rail(), self.store.appearance.zoom_factor())))
            .flex()
            .items_center()
            .gap(px(2.))
            .children(toggle)
            .child(div().flex_1().min_w_0().pl(px(6.)).truncate().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).child(i18n::t("Bots")))
            .children(self.bots_list_buttons(cx));
        let now = now_ms();
        let shown = self.bot_shown().filter(|_| !self.bots.all).map(|b| b.id.clone());
        let rows: Vec<(Option<u32>, Row)> = self.bots_listed().into_iter().map(|b| (self.store.bots.folder_of(&b.id), Row::new(self, b, now))).collect();
        let folders = self.store.bots.folders.clone();
        let listed: Vec<AnyElement> = folders
            .iter()
            .map(|f| {
                let held: Vec<&Row> = rows.iter().filter(|(at, _)| *at == Some(f.id)).map(|(_, r)| r).collect();
                self.folder_section(f, &held, shown.as_deref(), cx).into_any_element()
            })
            .collect();
        let loose: Vec<AnyElement> =
            rows.iter().filter(|(at, _)| at.is_none()).map(|(_, r)| self.bot_row(r, shown.as_deref() == Some(&r.id), cx).into_any_element()).collect();
        let list = div()
            .id("bots-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .pt(px(6.))
            .pb(px(14.))
            .flex()
            .flex_col()
            .gap(px(6.))
            .children(listed)
            .child(div().flex().flex_col().flex_grow(1.).px(px(2.)).children(loose))
            .when(rows.is_empty(), |d| d.child(div().absolute().top(px(8.)).left(px(10.)).text_size(px(12.5)).text_color(TEXT_3).child(i18n::t("No bots yet"))))
            .relative()
            .on_drop(cx.listener(|this, d: &DragBot, _, cx| {
                this.store.bots.put(&d.id, None);
                this.save_soon(cx);
                cx.notify();
            }));
        let col = Column::Projects;
        let seam = seam_grip(("resize-column", col as usize), Axis::Row, move |this: &mut Self, cx| this.reset_width(col, cx), cx)
            .right(px(-SEAM / 2.))
            .on_drag(col, |_, _, _, cx| {
                cx.stop_propagation();
                cx.new(|_| EmptyView)
            });
        ui::side(div())
            .bg(nav_fill())
            .relative()
            .w(px(wide))
            .flex_none()
            .h_full()
            .pl(px(8.))
            .pb(px(10.))
            .flex()
            .flex_col()
            .child(top)
            .child(list)
            .children(rail.as_ref().map(bottom_bar))
            .children(self.bot_context_menu(cx))
            // Deferred so the handle straddles the edge, as the sidebar's.
            .when(self.overlay.is_none(), |d| d.child(deferred(seam)))
            .on_drag_move(cx.listener(move |this, e: &DragMoveEvent<Column>, _, cx| {
                if *e.drag(cx) == col {
                    this.drag_edge(col, f32::from(e.event.position.x - e.bounds.left()), cx);
                }
            }))
    }

    fn bots_list_buttons(&self, cx: &mut Context<Self>) -> Vec<Stateful<Div>> {
        let tipped = |b: Stateful<Div>, tip: &'static str| b.tooltip(move |window, cx| Tooltip::new(i18n::t(tip)).build(window, cx));
        let some = self.agents.bots.iter().next().is_some();
        let mut buttons = Vec::new();
        if some {
            let grid =
                ui::icon_button("bots-all", "layout-grid").when(self.bots.all, |d| d.bg(FILL_3)).on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.bots.all = !this.bots.all;
                    this.focus_bot_body(window, cx);
                }));
            buttons.push(tipped(grid, "All bots"));
            let folder = ui::icon_button("bots-folder", "folder-plus")
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.open_folder_dialog(None, None, window, cx)));
            buttons.push(tipped(folder, "New folder"));
        }
        buttons.push(tipped(ui::icon_button("bots-new", "plus").on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.new_bot(window, cx))), "New bot"));
        buttons
    }

    pub(super) fn new_bot(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_bot_dialog(Dialog::New(Draft::default()), window, cx);
    }

    fn folder_section(&self, f: &Folder, held: &[&Row], shown: Option<&str>, cx: &mut Context<Self>) -> Div {
        let id = f.id;
        let group = SharedString::from(format!("bots-folder-{id}"));
        let open = !f.folded;
        let menu = Menu::Folder(id);
        let more = more_button(("folder-more", id as usize), group.clone(), self.bots.menu.as_ref() == Some(&menu));
        let count = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .group_hover(group.clone(), |s| s.invisible())
            .when(held.iter().any(|r| r.wants_you), |d| d.child(ui::dot(7., WAITING_DOT)))
            .child(div().text_size(px(12.)).text_color(TEXT_3).child(held.len().to_string()));
        let head = div()
            .id(("folder", id as usize))
            .h(px(34.))
            .px(px(11.))
            .flex()
            .items_center()
            .gap(px(9.))
            .rounded(px(10.))
            .cursor_pointer()
            .child(icon(if open { "folder-open" } else { "folder-fill" }, 16., rgba(f.color)))
            .child(div().min_w_0().truncate().text_size(px(13.5)).font_weight(FontWeight::MEDIUM).text_color(TEXT).child(f.name.clone()))
            .child(icon(if open { "chevron-down" } else { "chevron-right" }, 13., TEXT_3))
            .child(div().flex_1())
            .when(!open, |d| d.child(count))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.store.bots.toggle_folder(id);
                this.save_soon(cx);
                cx.notify();
            }))
            .on_mouse_down(MouseButton::Right, cx.listener(move |this, e: &MouseDownEvent, _, cx| this.bot_menu_at(Menu::Folder(id), e.position, cx)));
        let head =
            div().group(group).relative().child(head).child(div().absolute().top(px(5.)).right(px(5.)).child(self.hang_bot_menu(menu, more, 28., true, cx)));
        let rows: Vec<AnyElement> = if open { held.iter().map(|r| self.bot_row(r, shown == Some(&r.id), cx).into_any_element()).collect() } else { Vec::new() };
        let hint = div().px(px(12.)).pt(px(4.)).pb(px(12.)).text_size(px(12.)).text_color(TEXT_4).child(i18n::t("Drag bots here"));
        div()
            .flex_none()
            .p(px(2.))
            .flex()
            .flex_col()
            .rounded(px(12.))
            .bg(FILL_1)
            .child(head)
            .when(open && held.is_empty(), |d| d.child(hint))
            .children(rows)
            .drag_over::<DragBot>(|s, _, _, _| s.bg(ACCENT_TINT))
            .on_drop(cx.listener(move |this, d: &DragBot, _, cx| {
                this.store.bots.put(&d.id, Some(id));
                this.save_soon(cx);
                cx.notify();
            }))
    }

    fn bot_row(&self, row: &Row, on: bool, cx: &mut Context<Self>) -> Div {
        let group = SharedString::from(format!("bot-row-{}", row.id));
        let menu = Menu::Bot(row.id.clone());
        let more = more_button(SharedString::from(format!("bot-more-{}", row.id)), group.clone(), self.bots.menu.as_ref() == Some(&menu));
        let (open, context, before) = (row.id.clone(), row.id.clone(), row.id.clone());
        let body = div()
            .id(SharedString::from(format!("bot-{}", row.id)))
            .h(px(50.))
            .pl(px(8.))
            .pr(px(10.))
            .flex()
            .items_center()
            .gap(px(11.))
            .rounded(px(10.))
            .cursor_pointer()
            .when(on, |d| d.bg(FILL_3))
            .when(!on, |d| d.hover(|s| s.bg(FILL_2)))
            .child(face(32.))
            .child(two_lines(row, Some(group.clone()), || self.bot_host_name(&row.id)))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.open_bot(&open, window, cx)))
            .on_mouse_down(MouseButton::Right, cx.listener(move |this, e: &MouseDownEvent, _, cx| this.bot_menu_at(Menu::Bot(context.clone()), e.position, cx)))
            .on_drag(DragBot { id: row.id.clone(), name: row.name.clone() }, |d, _, _, cx| cx.new(|_| d.clone()))
            .drag_over::<DragBot>(|s, _, _, _| s.bg(ACCENT_TINT))
            .on_drop(cx.listener(move |this, d: &DragBot, _, cx| {
                let listed: Vec<String> = this.bots_listed().into_iter().map(|b| b.id.clone()).collect();
                this.store.bots.put_before(&d.id, &before, &listed);
                this.save_soon(cx);
                cx.notify();
            }));
        div()
            .group(group)
            .relative()
            .flex_none()
            .child(body)
            .child(div().absolute().top(px(4.)).right(px(4.)).child(self.hang_bot_menu(menu, more, 28., true, cx)))
    }

    /// The name of the computer `bot` runs on.
    pub(super) fn bot_host_name(&self, bot: &str) -> String {
        self.space_name(&crate::spaces::Space::on(hosts::session::untag(bot).0))
    }

    /// Every bot as a grid, a section for each folder.
    pub(super) fn bots_grid(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let now = now_ms();
        let rows: Vec<(Option<u32>, Row)> = self.bots_listed().into_iter().map(|b| (self.store.bots.folder_of(&b.id), Row::new(self, b, now))).collect();
        let folders = &self.store.bots.folders;
        let mut sections: Vec<(String, Vec<&Row>)> =
            folders.iter().map(|f| (f.name.clone(), rows.iter().filter(|(at, _)| *at == Some(f.id)).map(|(_, r)| r).collect())).collect();
        let loose = if folders.is_empty() { String::new() } else { i18n::t("Not in a folder").to_string() };
        sections.push((loose, rows.iter().filter(|(at, _)| at.is_none()).map(|(_, r)| r).collect()));
        let cards = |held: Vec<&Row>, cx: &mut Context<Self>| {
            let cards = held.into_iter().map(|r| self.bot_card(r, cx).into_any_element()).collect::<Vec<_>>();
            div().flex().flex_wrap().gap(px(8.)).children(cards)
        };
        let sections: Vec<Div> = sections
            .into_iter()
            .filter(|(_, held)| !held.is_empty())
            .map(|(name, held)| {
                let head = (!name.is_empty()).then(|| crate::automations::parts::heading(&name, held.len()));
                div().flex().flex_col().gap(px(8.)).children(head).child(cards(held, cx))
            })
            .collect();
        div()
            .id("bots-grid")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(div().w_full().max_w(px(980.)).mx_auto().pt(px(18.)).px(px(24.)).pb(px(32.)).flex().flex_col().gap(px(20.)).children(sections))
    }

    fn bot_card(&self, row: &Row, cx: &mut Context<Self>) -> Stateful<Div> {
        let (open, context) = (row.id.clone(), row.id.clone());
        div()
            .id(SharedString::from(format!("bot-card-{}", row.id)))
            .flex_grow(1.)
            .flex_basis(px(270.))
            .max_w(px(460.))
            .min_w_0()
            .px(px(14.))
            .py(px(13.))
            .flex()
            .items_center()
            .gap(px(13.))
            .rounded(px(12.))
            .bg(BOT_CARD)
            .border(px(0.5))
            .border_color(SEPARATOR_STRONG)
            .cursor_pointer()
            .hover(|s| s.bg(FILL_2))
            .child(face(44.))
            .child(two_lines(row, None, || self.bot_host_name(&row.id)))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.open_bot(&open, window, cx)))
            .on_mouse_down(MouseButton::Right, cx.listener(move |this, e: &MouseDownEvent, _, cx| this.bot_menu_at(Menu::Bot(context.clone()), e.position, cx)))
    }
}
