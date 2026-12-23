//! The column of tasks: search, the three filters and every task under its state's heading.

use super::logic::{self, Line, LineId};
use super::page::{note, small};
use super::{Menu, ids};
use crate::desktop::Desktop;
use crate::modals::focus::{filled_stop, mark, stop};
use crate::util::now_ms;
use agents::bots::BotInfo;
use agents::bots::work::{WorkFilter, WorkRow};
use gpui_kit::component::input::Input;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::collections::BTreeMap;
use std::ops::Range;
use std::time::{Duration, Instant};
use theme::*;
use ui::{Mood, Variant};

pub(super) const LEAVES: Duration = Duration::from_millis(200);
const ARRIVES: Duration = Duration::from_millis(250);
/// Where a row's lines start, centred in it.
const TOP: f32 = 8.;

impl Desktop {
    pub(super) fn tasks_side(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = &self.bot_screens.tasks;
        let searching = !t.search.read(cx).value().is_empty();
        let focused = t.search.read(cx).focus_handle(cx).is_focused(window);
        let search = div()
            .id("tasks-search")
            .tooltip(|window, cx| Tooltip::new("Search tasks · /").build(window, cx))
            .h(px(34.))
            .mx(px(12.))
            .px(px(8.))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.))
            .rounded(px(8.))
            .bg(SURFACE_SOLID)
            .shadow(vec![if focused { ui::ring(ACCENT_RING, 2.) } else { ui::ring(SEPARATOR, 1.) }])
            .child(icon("search", 14., TEXT_2))
            .child(div().flex_1().min_w_0().text_size(px(13.)).child(Input::new(&t.search).appearance(false).p_0()))
            .when(searching, |d| {
                d.child(stop(ui::icon_button_sized("tasks-search-clear", "x", 20., TEXT_2)).on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.bot_screens.tasks.search.update(cx, |s, cx| s.set_value("", window, cx));
                    this.filter_tasks(|f| f.query.clear(), cx);
                })))
            });
        let body = self.tasks_body(cx);
        let clear = (self.bot_screens.tasks.filter != WorkFilter::default() && !self.bot_screens.tasks.rows.is_empty()).then(|| {
            let clear = small("tasks-clear-all", Variant::Ghost, None, "Clear filters");
            let clear = clear.on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.clear_task_filters(window, cx)));
            div().h(px(42.)).px(px(12.)).flex().flex_none().items_center().child(clear)
        });
        let narrowing = (!self.tasks_bare()).then(|| [search.into_any_element(), self.task_filters(cx).into_any_element()]);
        div()
            .size_full()
            .flex()
            .flex_col()
            .children(narrowing.into_iter().flatten())
            .children(self.tasks_banner(cx))
            .child(body)
            .children(clear)
            .child(mark("tasks-list"))
            .into_any_element()
    }

    pub(in crate::bots) fn new_task_button(&self, id: &'static str, cx: &mut Context<Self>) -> Stateful<Div> {
        super::new_button(id, "New task").on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.open_new_task(window, cx)))
    }

    fn task_filters(&self, cx: &mut Context<Self>) -> Div {
        let f = &self.bot_screens.tasks.filter;
        let bots: Vec<(String, String)> = {
            let all = &self.agents.bots.bots;
            let twice = |b: &BotInfo| all.iter().filter(|o| o.name == b.name).count() > 1;
            all.iter().map(|b| (b.id.clone(), if twice(b) { format!("{} · {}", b.name, self.task_machine(&b.host)) } else { b.name.clone() })).collect()
        };
        // Every project a task of was seen; the list alone holds only the ones the filter leaves.
        let seen: BTreeMap<String, String> = self
            .agents
            .work
            .tasks
            .values()
            .filter_map(|t| t.row.as_ref())
            .filter(|r| !r.project.is_empty())
            .map(|r| (r.project.clone(), r.project_name.clone()))
            .collect();
        let mut projects: Vec<(String, String)> = seen.into_iter().collect();
        projects.sort_by(|a, b| a.1.cmp(&b.1));
        let states = logic::STATES.map(|s| (s.to_string(), logic::word(s).to_string())).to_vec();
        div()
            .px(px(12.))
            .py(px(6.))
            .flex()
            .flex_none()
            .flex_wrap()
            .gap(px(2.))
            .children(self.origin_button(cx).filter(|_| self.bots_narrow()))
            .child(self.task_filter(Menu::Bots, "All bots", bots, &f.bots, |f, v| f.bots = v, cx))
            .child(self.task_filter(Menu::Projects, "All projects", projects, &f.projects, |f, v| f.projects = v, cx))
            .child(self.task_filter(Menu::States, "All states", states, &f.states, |f, v| f.states = v, cx))
    }

    fn task_filter(
        &self,
        which: Menu,
        all: &'static str,
        choices: Vec<(String, String)>,
        chosen: &[String],
        set: fn(&mut WorkFilter, Vec<String>),
        cx: &mut Context<Self>,
    ) -> Div {
        let id = match which {
            Menu::Bots => "tasks-bots",
            Menu::Projects => "tasks-projects",
            _ => "tasks-states",
        };
        let kind = match which {
            Menu::Bots => "tasks-filter-bots",
            Menu::Projects => "tasks-filter-projects",
            _ => "tasks-filter-states",
        };
        let picked = chosen.first().cloned();
        let label = picked.as_ref().and_then(|p| choices.iter().find(|c| c.0 == *p)).map_or(all, |c| c.1.as_str()).to_string();
        let open = self.bot_screens.tasks.menu == Some(which.clone());
        let button = ui::control(div().id(id))
            .h(px(28.))
            .px(px(6.))
            .max_w(px(150.))
            .flex()
            .items_center()
            .gap(px(4.))
            .rounded(px(6.))
            .cursor_pointer()
            .hover(|s| s.bg(FILL_3))
            .when(open, |d| d.bg(FILL_3))
            .text_size(px(12.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(if picked.is_some() { TEXT } else { TEXT_BODY })
            .child(div().min_w_0().truncate().child(label))
            .child(icon("chevron-down", 12., TEXT_2));
        let menu = open.then(|| {
            let rows = std::iter::once((None, all.to_string())).chain(choices.into_iter().map(|(v, l)| (Some(v), l)));
            let rows: Vec<AnyElement> = rows
                .enumerate()
                .map(|(i, (value, label))| {
                    let lead = match (&which, &value) {
                        (Menu::States, Some(s)) => icon(logic::look(s).icon, 14., logic::look(s).color).into_any_element(),
                        (Menu::Bots, Some(b)) => ui::mascot(self.bot_named(b).1, 18., Mood::Idle).into_any_element(),
                        (Menu::Projects, Some(_)) => icon("folder", 14., TEXT_2).into_any_element(),
                        _ => div().into_any_element(),
                    };
                    let on = value == picked;
                    let key = value.as_deref().map_or("all".to_string(), ids::segment);
                    stop(ui::menu_pick(SharedString::from(format!("{id}-{i}")), lead, &label, on))
                        .child(mark(SharedString::from(format!("option-{key}"))))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            let value = value.clone();
                            this.filter_tasks(|f| set(f, value.into_iter().collect()), cx);
                        }))
                        .into_any_element()
                })
                .collect();
            ui::dropdown(32., self.task_menu(kind, 220., rows, cx))
        });
        let button = self.menu_opener(button, which, cx);
        div().relative().child(button).children(menu)
    }

    /// What holds the list back: an offline or outdated computer, or a read that failed over rows already here.
    fn tasks_banner(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let list = &self.agents.work.list;
        let t = &self.bot_screens.tasks;
        let offline = list.hosts.iter().any(|h| h.state == "offline");
        let strip = || {
            div()
                .id(if offline { "tasks-offline" } else { "tasks-banner" })
                .mx(px(12.))
                .mb(px(4.))
                .px(px(10.))
                .py(px(6.))
                .flex()
                .flex_col()
                .gap(px(4.))
                .rounded(px(8.))
                .bg(FILL_2)
        };
        let mut said: Vec<String> = list
            .hosts
            .iter()
            .filter_map(|h| {
                let name = self.task_machine(&h.host);
                match h.state.as_str() {
                    "outdated" => Some(format!("Update Zoes on {name} to review tasks.")),
                    "offline" if t.rows.iter().any(|r| r.host == h.host) => Some(format!("{name} is offline. Showing saved tasks.")),
                    "offline" => Some(format!("{name} is offline. Tasks will appear when it reconnects.")),
                    "connecting" => Some(format!("Reconnecting to {name}…")),
                    _ => None,
                }
            })
            .collect();
        let failed = list.failed.is_some() && !t.rows.is_empty();
        if failed {
            said.insert(0, "Couldn’t load tasks.".into());
        }
        if said.is_empty() {
            return None;
        }
        let retry = failed.then(|| div().flex().child(self.tasks_retry(cx)));
        Some(strip().children(said.into_iter().map(|s| note(s).text_size(px(12.)).line_height(px(17.)))).children(retry))
    }

    fn tasks_retry(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        small("tasks-retry", Variant::Secondary, None, "Retry").on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
            this.agents.work.show(&this.outbox.local, this.bot_screens.tasks.filter.clone());
            cx.notify();
        }))
    }

    fn tasks_body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let list = &self.agents.work.list;
        let t = &self.bot_screens.tasks;
        if !t.rows.is_empty() {
            return self.task_list(cx).into_any_element();
        }
        let status = |text: String| note(text).text_size(px(14.)).line_height(px(21.));
        let said = if let Some(why) = &list.failed {
            let (said, why) = logic::failure("Couldn’t load tasks.", &why.message);
            let said = status(said).id("tasks-failed").text_color(TEXT_BODY).into_any_element();
            [Some(said), why.map(|w| note(w).into_any_element()), Some(self.tasks_retry(cx).into_any_element())].into_iter().flatten().collect()
        } else if !list.listed {
            vec![status("Loading tasks…".into()).id("tasks-loading").into_any_element()]
        } else if t.filter != WorkFilter::default() {
            let clear = small("tasks-clear", Variant::Secondary, None, "Clear filters")
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.clear_task_filters(window, cx)));
            vec![status("No matching tasks".into()).id("tasks-no-match").into_any_element(), clear.into_any_element()]
        } else {
            let new = filled_stop(ui::button("tasks-empty-new", Variant::Primary, Some("plus"), "New task").h(px(32.)));
            vec![
                status("No tasks yet".into()).id("tasks-empty").font_weight(FontWeight::SEMIBOLD).text_color(TEXT).into_any_element(),
                status("Give a bot its first task.".into()).into_any_element(),
                new.on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.open_new_task(window, cx))).into_any_element(),
            ]
        };
        let said = div().w_full().max_w(px(360.)).flex().flex_col().items_center().gap(px(12.)).text_center().children(said);
        div().flex_1().min_h_0().flex().flex_col().items_center().justify_center().p(px(24.)).child(said).into_any_element()
    }

    /// Whether there is no task to list or read, and no filter to blame: the page then says so in one place.
    pub(in crate::bots) fn tasks_bare(&self) -> bool {
        let t = &self.bot_screens.tasks;
        t.rows.is_empty() && t.picked.is_none() && t.filter == WorkFilter::default() && !t.reading()
    }

    /// Whether no bot has a task, rather than none that match.
    pub(in crate::bots) fn tasks_none(&self) -> bool {
        let list = &self.agents.work.list;
        list.listed && list.failed.is_none() && list.rows.is_empty() && self.bot_screens.tasks.filter == WorkFilter::default()
    }

    fn task_list(&mut self, cx: &mut Context<Self>) -> Div {
        let t = &mut self.bot_screens.tasks;
        t.drawn = logic::marked(t.decided.as_ref(), t.picked.as_ref(), &t.rows, Instant::now()).cloned();
        let state = self.bot_screens.tasks.list.clone();
        // Read here: the list is held while it draws its rows, and asking it anything then panics.
        let unscrolled = self.bot_screens.tasks.unscrolled();
        let under = self.bot_screens.tasks.leaving().map(|l| (l.under.clone(), format!("{}-{}", l.row.bot_id, l.row.task_id)));
        let rows = list(
            state.clone(),
            cx.processor(move |this: &mut Desktop, ix: usize, _, cx| {
                let t = &this.bot_screens.tasks;
                if ix + 1 == t.lines.len() {
                    this.agents.work.more(&this.outbox.local);
                }
                let t = &this.bot_screens.tasks;
                let line = match t.lines.get(ix) {
                    Some(Line::Heading(state)) => heading(state, logic::count(&this.agents.work.list.counts, state)).into_any_element(),
                    Some(Line::Row(i)) => this.task_row(&t.rows[*i], cx).into_any_element(),
                    None => Empty.into_any_element(),
                };
                this.moving_row(ix, line, unscrolled, under.as_ref(), cx)
            }),
        )
        .size_full()
        .pb(px(12.));
        div().relative().flex_1().min_h_0().overflow_hidden().child(rows).children(self.leaving_row(cx)).vertical_scrollbar(&state)
    }

    /// The row that just left, over where it stood, as it looked there.
    fn leaving_row(&self, cx: &App) -> Option<AnyElement> {
        let left = self.bot_screens.tasks.leaving().filter(|_| !cx.reduce_motion())?;
        let id = SharedString::from(format!("task-left-{}-{}", left.row.bot_id, left.row.task_id));
        let (row, y) = (self.row_look(&left.row, left.picked, false), left.y);
        let row = div().absolute().left_0().w_full().px(px(8.)).child(row);
        Some(row.with_animation(id, Animation::new(LEAVES).with_easing(ease_out_quint()), move |d, t| d.opacity(1. - t).top(px(y - 8. * t))).into_any_element())
    }

    /// `line` coming to its place, or showing where a row left once that one is nearly gone, so two titles never overlap.
    fn moving_row(&self, ix: usize, line: AnyElement, unscrolled: bool, under: Option<&(Range<usize>, String)>, cx: &mut Context<Self>) -> AnyElement {
        let moves = &self.bot_screens.tasks.moves;
        if cx.reduce_motion() {
            return line;
        }
        let key = match self.bot_screens.tasks.lines.get(ix) {
            Some(Line::Row(i)) => Some(self.bot_screens.tasks.rows[*i].key()),
            _ => None,
        };
        if let Some(key) = key.filter(|k| unscrolled && moves.came.get(k).is_some_and(|at| at.elapsed() < ARRIVES)) {
            let id = SharedString::from(format!("task-came-{}-{}", key.bot, key.task));
            return div()
                .relative()
                .child(line)
                .with_animation(id, Animation::new(ARRIVES).with_easing(ease_out_quint()), |d, t| d.opacity(t).top(px(8. * (1. - t))))
                .into_any_element();
        }
        let Some((_, left)) = under.filter(|(lines, _)| lines.contains(&ix)) else { return line };
        let id = SharedString::from(format!("task-next-{left}-{ix}"));
        div().child(line).with_animation(id, Animation::new(LEAVES), |d, t| d.opacity(ease_out_quint()(((t - 0.5) / 0.5).max(0.)))).into_any_element()
    }

    fn task_row(&self, row: &WorkRow, cx: &mut Context<Self>) -> Stateful<Div> {
        let key = row.key();
        let picked = self.bot_screens.tasks.drawn.as_ref() == Some(&key);
        let body = self
            .row_look(row, picked, true)
            .id(SharedString::from(format!("task-row-{}-{}", row.bot_id, row.task_id)))
            .cursor_pointer()
            .when(!picked, |d| d.hover(|s| s.bg(FILL_2)))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                window.focus(&this.root, cx);
                this.show_task(key.clone(), Some(super::Enter::Fade), cx);
                (this.bot_screens.tasks.reading, this.bot_screens.tasks.direct) = (true, false);
            }));
        let body = body
            .child(mark(SharedString::from(format!("row-state-{}", ids::state_id(&row.state)))))
            .when(picked, |d| d.child(mark("row-selected")))
            .when(row.copy, |d| d.child(mark("row-offline")));
        div().id(SharedString::from(format!("tasks-host-{}", ids::host_id(&row.host)))).w_full().px(px(8.)).child(body)
    }

    /// How a row looks; one that isn't `live` has nothing in it to hover.
    fn row_look(&self, row: &WorkRow, picked: bool, live: bool) -> Div {
        let (bot, look) = self.bot_named(&row.bot_id);
        let quiet = if picked { TEXT_BODY } else { TEXT_2 };
        let line = |text: String| div().truncate().text_size(px(12.)).line_height(px(17.)).text_color(quiet).child(text);
        let age = if row.copy { "Offline".to_string() } else { crate::bots::panel::logic::age(row.state_at, now_ms()) };
        let age = div().flex_none().text_size(px(12.)).text_color(quiet).child(age);
        let since = SharedString::from(super::page::clock(row.state_at));
        let age = match live {
            true => age.id("task-age").tooltip(move |window, cx| Tooltip::new(since.clone()).build(window, cx)).into_any_element(),
            false => age.into_any_element(),
        };
        let title = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(14.))
                    .line_height(px(20.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(TEXT)
                    .child(row.title.clone()),
            )
            .child(age);
        let text = div()
            .mt(px(TOP))
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(1.))
            .child(title)
            .child(line(self.task_place(row)))
            .when(logic::tall(row), |d| d.child(line(self.row_updated(row).unwrap_or_else(|| logic::preview(row, &bot)))));
        div()
            .h(px(logic::row_height(logic::tall(row))))
            .w_full()
            .px(px(10.))
            .flex()
            .items_start()
            .gap(px(8.))
            .rounded(px(6.))
            .when(picked, |d| d.bg(ACCENT_TINT).shadow(vec![ui::ring(HAIRLINE, 1.)]))
            .child(div().flex_none().mt(px(TOP + 2.)).child(ui::mascot(look, 26., Mood::Idle)))
            .child(text)
    }
}

fn heading(state: &str, count: u32) -> Stateful<Div> {
    let look = logic::look(state);
    div()
        .id(SharedString::from(format!("tasks-group-{}", ids::state_id(state))))
        .w_full()
        .h(px(LineId::Heading(String::new()).height()))
        .px(px(18.))
        .flex()
        .items_center()
        .gap(px(6.))
        .text_size(px(13.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(TEXT_BODY)
        .child(icon(look.icon, 16., look.color))
        .child(logic::word(state).to_string())
        .when(count > 0, |d| d.child(div().text_size(px(12.)).font_weight(FontWeight::NORMAL).text_color(TEXT_2).child(count.to_string())))
}
