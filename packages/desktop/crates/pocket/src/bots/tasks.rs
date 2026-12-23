//! The Tasks page (bot.tasks.v2): every bot's tasks in a list beside one task's page. pocketd keeps, orders and filters
//! them; `agents.work` holds what it sent, and this keeps what the owner does here. The list, the task's page and its
//! footer are each a view of their own, so motion in one redraws only that one.

mod acts;
mod arrivals;
mod ask;
mod blocks;
mod changes;
pub(crate) mod drafts;
mod evidence;
mod footer;
mod history;
mod host;
pub(crate) mod ids;
mod list;
pub(crate) mod logic;
mod new_task;
mod notices;
mod page;
mod sheets;
mod uploads;

use super::tab::Tab;
use crate::desktop::Desktop;
use crate::desktop::chrome::Screen;
use crate::region::Region;
use agents::bots::work::{Part, PatchKey, Scope, TaskKey, WorkCache, WorkFilter, WorkRow};
use blocks::{Block, View};
use changes::Shown;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;
use logic::{Came, Line, LineId, On, Way};
pub(crate) use page::{note, off, small, state_tag};
pub(crate) use sheets::{cancel, task_sheet};
use std::cell::Cell;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;
use std::time::{Duration, Instant};
use ui::nested_scroll::Wheeled;

#[derive(Clone, PartialEq)]
pub(crate) enum Menu {
    Bots,
    Projects,
    States,
    Rounds,
    More,
    /// A run's worktree, by run id.
    Tree(String),
    /// The New task sheet's bot and its project.
    NewBot,
    NewProject,
}

/// How a task's page comes in.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Enter {
    /// Pressed in the list, or its first load done: it fades.
    Fade,
    /// After an answer or an approval, or from chat: it fades and slides in.
    Slide,
}

impl Enter {
    fn time(self) -> Duration {
        Duration::from_millis(if self == Enter::Fade { 140 } else { 160 })
    }
}

pub(crate) struct Tasks {
    pub(crate) menu: Option<Menu>,
    filter: WorkFilter,
    search: Entity<InputState>,
    /// The rows on screen: the last ones pocketd sent, kept while a new filter's are on their way.
    rows: Vec<WorkRow>,
    /// Every project a task of was seen; `rows` holds only the ones the filter leaves.
    projects: Vec<(String, String)>,
    lines: Vec<Line>,
    list: ListState,
    moves: Moves,
    /// The task its owner last acted on, whose row is kept in view when it changes groups.
    followed: Option<TaskKey>,
    /// The task whose row was last drawn as the chosen one.
    drawn: Option<TaskKey>,
    /// The task on the page.
    picked: Option<TaskKey>,
    /// The task just decided, and when the page went on from it.
    decided: Option<(TaskKey, Instant)>,
    /// The page opened without naming a task: the first one waiting is picked once the rows are here.
    seek: bool,
    /// The task takes the list's place while the page is narrow.
    reading: bool,
    /// The last decision left nothing to read, which a narrow page says in the task's place.
    ended: bool,
    reader: Reader,
    /// pocketd was asked for the list on this pocketd.
    watching: bool,
    wanted: Option<evidence::WantedFile>,
    /// The page moves to a task the new filter leaves, once its rows are here.
    refiltered: bool,
    /// The task to bring into view once the list has its row.
    revealing: Option<TaskKey>,
    /// The bot and the page of it these tasks were opened from.
    from: Option<(String, Tab)>,
    /// That page led straight to the open task, past the list.
    direct: bool,
    footer: footer::Foot,
    sheet: Option<sheets::Sheet>,
    form: new_task::NewForm,
    /// Counts each time the page goes to another task or another list, so an answer that comes late moves nothing.
    visit: usize,
    /// Why the last decision was called off, and the focus of whatever says so.
    moved: Option<acts::Moved>,
    notice: FocusHandle,
    retries: host::Retries,
    sent: Vec<acts::Sent>,
    answered: Vec<acts::Answered>,
    receipt: Option<acts::Receipt>,
    receipts: usize,
    notices: notices::Notices,
    /// The page's width as last laid out.
    pub(super) width: Rc<Cell<f32>>,
    pub(super) side: Entity<Region>,
    paper: Entity<Region>,
    foot: Entity<Region>,
    said: Entity<Region>,
}

/// The rows that just changed place in the list.
#[derive(Default)]
struct Moves {
    came: HashMap<TaskKey, Instant>,
    left: Option<Left>,
    /// How the list was scrolled when they came.
    top: (usize, f32),
}

/// A row that left its group, as it stood.
struct Left {
    row: WorkRow,
    picked: bool,
    /// Below the top of the list.
    y: f32,
    /// The lines now where it was.
    under: Range<usize>,
    /// How the list was scrolled; once it isn't, nothing stands there anymore.
    top: (usize, f32),
    at: Instant,
}

/// The task's page: its blocks, what is open on it and the diff it shows.
struct Reader {
    blocks: Vec<Block>,
    list: ListState,
    views: HashMap<TaskKey, View>,
    /// Where each task's page was left.
    tops: HashMap<TaskKey, ListOffset>,
    diffs: HashMap<(TaskKey, PatchKey), Shown>,
    diff: UniformListScrollHandle,
    diff_wheel: Wheeled,
    wheel: Wheeled,
    /// How the task just opened comes in once there is something to show; none for one stepped to with the keys.
    wanted: Option<Enter>,
    /// When the open task was turned to.
    turned: Instant,
    /// How the page came in last and when, and how many did before it.
    entered: Option<(Enter, Instant)>,
    entries: usize,
    /// The round each task was last shown at, so a new one opens on what changed since the last.
    rounds: HashMap<TaskKey, u32>,
    arrivals: arrivals::Arrivals,
    /// When the open task was last sent back.
    returned: Option<Instant>,
    /// The task shown was its offline computer's last word.
    was_copy: bool,
    /// The diff's lines by key: the gutter, the one it is on, and the header of the file.
    gutter: FocusHandle,
    line: Option<usize>,
    file: FocusHandle,
}

impl Tasks {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Desktop>) -> (Self, Vec<Subscription>) {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search tasks"));
        let mut subs = vec![cx.subscribe(&search, |this, search, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Change) {
                let query = search.read(cx).value().trim().to_string();
                this.filter_tasks(|f| f.query = query, cx);
            }
        })];
        let (footer, footer_sub) = footer::Foot::new(window, cx);
        let (form, form_subs) = new_task::NewForm::new(window, cx);
        subs.push(footer_sub);
        subs.extend(form_subs);
        let wheel = Wheeled::default();
        let page = ListState::new(0, ListAlignment::Top, px(300.));
        let seen = wheel.clone();
        page.set_scroll_handler(move |_, _, _| seen.set(Some(Instant::now())));
        let tasks = Self {
            menu: None,
            filter: WorkFilter::default(),
            search,
            rows: Vec::new(),
            projects: Vec::new(),
            lines: Vec::new(),
            list: ListState::new(0, ListAlignment::Top, px(200.)),
            moves: Moves::default(),
            followed: None,
            drawn: None,
            picked: None,
            decided: None,
            seek: true,
            reading: false,
            ended: false,
            reader: Reader {
                blocks: Vec::new(),
                list: page,
                views: HashMap::new(),
                tops: HashMap::new(),
                diffs: HashMap::new(),
                diff: UniformListScrollHandle::new(),
                diff_wheel: Wheeled::default(),
                wheel,
                wanted: None,
                turned: Instant::now(),
                entered: None,
                entries: 0,
                rounds: HashMap::new(),
                arrivals: Default::default(),
                returned: None,
                was_copy: false,
                gutter: cx.focus_handle().tab_stop(true),
                line: None,
                file: cx.focus_handle().tab_stop(true),
            },
            watching: false,
            wanted: None,
            refiltered: false,
            revealing: None,
            from: None,
            direct: false,
            footer,
            sheet: None,
            form,
            visit: 0,
            moved: None,
            notice: cx.focus_handle(),
            retries: Default::default(),
            sent: Vec::new(),
            answered: Vec::new(),
            receipt: None,
            receipts: 0,
            notices: Default::default(),
            width: Rc::new(Cell::new(1000.)),
            side: Region::new(cx, |d, window, cx| d.tasks_side(window, cx)),
            paper: Region::new(cx, |d, window, cx| d.task_paper(window, cx)),
            foot: Region::new(cx, |d, window, cx| d.task_foot(window, cx)),
            said: Region::new(cx, |d, _, _| d.task_receipt()),
        };
        (tasks, subs)
    }

    /// Takes the rows pocketd sent, laying out again only the lines that changed.
    fn set_rows(&mut self, rows: &[WorkRow]) {
        if self.rows == rows {
            return;
        }
        let before: Vec<LineId> = logic::line_ids(&self.lines, &self.rows);
        self.moves = Moves::default();
        if !self.refiltered && !self.rows.is_empty() {
            let (came, left) = logic::moved(&self.rows, rows);
            let now = Instant::now();
            self.moves.came = came.into_iter().map(|k| (k, now)).collect();
            self.moves.left = left.and_then(|i| {
                let (row, line) = (self.rows[i].clone(), self.lines.iter().position(|l| *l == Line::Row(i))?);
                let y = logic::place(&before, self.top(), line);
                let seen = y < f32::from(self.list.viewport_bounds().size.height) && y + before[line].height() > 0.;
                let picked = self.drawn.as_ref() == Some(&row.key());
                seen.then_some(Left { row, picked, y, under: 0..0, top: (0, 0.), at: now })
            });
        }
        let was = std::mem::replace(&mut self.rows, rows.to_vec());
        self.lines = logic::lines(&self.rows);
        let ids = logic::line_ids(&self.lines, &self.rows);
        // A row whose task changed state is on its way elsewhere, so the view doesn't follow it.
        let moved = |line: &LineId| matches!(line, LineId::Row(key, _) if logic::changed_state(&was, &self.rows, key));
        lay_again(&self.list, &before, &ids, |was, is| was.same(is) && !moved(was));
        if let Some(key) = self.followed.take_if(|k| self.moves.came.contains_key(k) && self.picked.as_ref() == Some(k)) {
            self.reveal(&key);
        }
        let top = self.top();
        self.moves.top = top;
        // A task still where it was only shows its new state: moving it there would draw it over itself.
        let stays = |l: &Left| logic::still_there(&ids, top, &l.row.key(), l.y, logic::row_height(logic::tall(&l.row)));
        if let Some(left) = self.moves.left.take_if(|l| stays(l)) {
            self.moves.came.remove(&left.row.key());
        }
        if let Some(left) = &mut self.moves.left {
            left.under = logic::within(&ids, top, left.y, logic::row_height(logic::tall(&left.row)));
            left.top = top;
        }
    }

    fn top(&self) -> (usize, f32) {
        let top = self.list.logical_scroll_top();
        (top.item_ix, top.offset_in_item.into())
    }

    /// Whether the list still stands where it did when the last rows came to their places.
    fn unscrolled(&self) -> bool {
        self.moves.top == self.top()
    }

    /// The row that is on its way out, until the list scrolls or it is gone.
    fn leaving(&self) -> Option<&Left> {
        self.moves.left.as_ref().filter(|l| l.at.elapsed() < list::LEAVES && l.top == self.top())
    }

    /// Brings `key`'s row into view; false while the list lacks it.
    fn reveal(&self, key: &TaskKey) -> bool {
        let Some(i) = self.lines.iter().position(|l| matches!(l, Line::Row(i) if self.rows[*i].key() == *key)) else { return false };
        let ids = logic::line_ids(&self.lines, &self.rows);
        if let Some((item_ix, offset)) = logic::shown_from(&ids, self.top(), self.list.viewport_bounds().size.height.into(), i) {
            self.list.scroll_to(ListOffset { item_ix, offset_in_item: px(offset) });
        }
        true
    }

    /// Whether the task, or that none is left, is what a narrow page shows.
    pub(super) fn reading(&self) -> bool {
        self.reading && (self.picked.is_some() || self.ended)
    }

    /// The way back to the bot these tasks came from goes once the roster is asked for.
    pub(super) fn forget_origin(&mut self) {
        self.from = None;
    }

    pub(super) fn stop_reading(&mut self) {
        self.reading = false;
    }

    /// The page is left or come back to.
    pub(super) fn turn(&mut self) {
        self.visit += 1;
    }

    pub(super) fn link_lost(&mut self) {
        self.form.files.lost();
    }
}

impl Reader {
    fn view(&self, key: &TaskKey) -> View {
        self.views.get(key).cloned().unwrap_or_default()
    }

    /// Lays the page out again where its blocks changed; a page just opened starts where it was left.
    fn lay_out(&mut self, key: &TaskKey, cache: &WorkCache, view: &View, fresh: bool) {
        let blocks = blocks::blocks(cache, view);
        if fresh {
            self.list.reset(blocks.len());
            self.list.scroll_to(self.tops.get(key).copied().unwrap_or_default());
        } else {
            lay_again(&self.list, &self.blocks, &blocks, PartialEq::eq);
        }
        self.blocks = blocks;
    }

    fn enter(&mut self, how: Enter) {
        self.arrivals.forget();
        self.entered = Some((how, Instant::now()));
        self.entries += 1;
    }
}

/// A small New button at the end of the column's header.
pub(super) fn new_button(id: &'static str, label: &'static str) -> Stateful<Div> {
    ui::button(id, ui::Variant::Secondary, Some("plus"), label).h(px(28.)).px(px(12.)).rounded(px(14.))
}

/// Measures again only what changed, keeping what is at the top of the view where it is. A list at its very top stays
/// there, so what comes above its first item is seen.
pub(super) fn lay_again<T: PartialEq>(list: &ListState, old: &[T], new: &[T], same: impl Fn(&T, &T) -> bool) {
    let Some((gone, came)) = logic::splice(old, new) else { return };
    let top = list.logical_scroll_top();
    let inside = gone.contains(&top.item_ix);
    list.splice(gone, came);
    if top.item_ix == 0 && top.offset_in_item == px(0.) {
        return list.scroll_to(top);
    }
    if let Some((item_ix, stayed)) = inside.then(|| logic::kept(old, new, top.item_ix, same)).flatten() {
        list.scroll_to(ListOffset { item_ix, offset_in_item: if stayed { top.offset_in_item } else { px(0.) } });
    }
}

impl Desktop {
    pub(crate) fn tasks_available(&self) -> bool {
        self.agents.bot_work_offered()
    }

    pub(super) fn on_tasks(&self) -> bool {
        self.screen == Screen::Bots && self.bot_screens.tab == Tab::Tasks
    }

    /// Lists the tasks in the column as they were left.
    pub(super) fn show_tasks(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.tasks_available() && !self.on_tasks() {
            self.close_menus(cx);
            window.focus(&self.root, cx);
            self.bot_screens.tasks.from = None;
            self.change_tab(Tab::Tasks, cx);
            self.tasks_changed(cx);
        }
    }

    /// The bot and its page on screen, to go back to from its tasks.
    fn bot_on_screen(&self) -> Option<(String, Tab)> {
        let tab = self.bot_screens.tab;
        (self.screen == Screen::Bots && matches!(tab, Tab::Chat | Tab::Manage)).then(|| self.bot_screens.selected.clone()).flatten().map(|b| (b, tab))
    }

    fn tasks_origin(&self) -> Option<&(String, Tab)> {
        self.bot_screens.tasks.from.as_ref().filter(|(b, _)| self.agents.bots.bot(b).is_some())
    }

    /// Where Back goes from what is on screen.
    fn way_back(&self) -> Option<Way> {
        let t = &self.bot_screens.tasks;
        logic::way_back(Came { from_bot: self.tasks_origin().is_some(), direct: t.direct, narrow: self.bots_narrow(), reading: t.reading() })
    }

    /// Goes back to the bot these tasks were opened from.
    fn leave_for_bot(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some((bot, tab)) = self.tasks_origin().cloned() else { return false };
        (self.bot_screens.tasks.from, self.bot_screens.tasks.reading) = (None, false);
        self.return_to_bot(&bot, tab, window, cx);
        true
    }

    /// Opens Tasks over every bot, or over `bot` alone, on the first task that waits.
    pub(crate) fn open_tasks(&mut self, bot: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        if !self.tasks_available() {
            return;
        }
        let from = self.bot_on_screen().filter(|(b, _)| bot == Some(b));
        let bots: Vec<String> = bot.map(str::to_owned).into_iter().collect();
        let t = &mut self.bot_screens.tasks;
        t.from = from;
        (t.seek, t.reading, t.direct) = (true, false, false);
        t.search.update(cx, |s, cx| s.set_value("", window, cx));
        if self.screen != Screen::Bots {
            self.open_bots(window, cx);
        }
        window.focus(&self.root, cx);
        self.change_tab(Tab::Tasks, cx);
        self.filter_tasks(|f| *f = WorkFilter { bots, ..Default::default() }, cx);
        self.tasks_changed(cx);
    }

    /// Opens task `key` wherever the app is, dropping a filter that would hide it.
    pub(crate) fn open_task_at(&mut self, key: TaskKey, window: &mut Window, cx: &mut Context<Self>) {
        if !self.tasks_available() {
            return;
        }
        if self.overlay.is_some() {
            self.close_overlay(window, cx);
        }
        if self.screen != Screen::Bots {
            self.open_bots(window, cx);
        }
        window.focus(&self.root, cx);
        self.bot_screens.tasks.seek = false;
        (self.bot_screens.tasks.from, self.bot_screens.tasks.direct) = (None, false);
        if self.bot_screens.tab != Tab::Tasks {
            self.change_tab(Tab::Tasks, cx);
        }
        if !self.bot_screens.tasks.rows.iter().any(|r| r.key() == key) {
            self.clear_task_filters(window, cx);
        }
        self.show_task(key.clone(), Some(Enter::Slide), cx);
        (self.bot_screens.tasks.reading, self.bot_screens.tasks.refiltered) = (true, false);
        let t = &mut self.bot_screens.tasks;
        t.revealing = (!t.reveal(&key)).then_some(key);
    }

    /// Opens task `key` from its bot's chat, over that bot's tasks, with the way back to the chat.
    pub(crate) fn open_task_from_chat(&mut self, key: TaskKey, window: &mut Window, cx: &mut Context<Self>) {
        let from = self.bot_on_screen();
        self.open_task_at(key.clone(), window, cx);
        if self.on_tasks() {
            self.bot_screens.tasks.search.update(cx, |s, cx| s.set_value("", window, cx));
            self.filter_tasks(|f| *f = WorkFilter { bots: vec![key.bot], ..Default::default() }, cx);
            let t = &mut self.bot_screens.tasks;
            (t.direct, t.from, t.refiltered) = (from.is_some(), from, false);
        }
    }

    /// Opens the task that bot `bot`'s worker `worker` works on.
    pub(crate) fn open_task_of(&mut self, bot: &str, worker: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(task) = self.task_of_worker(bot, worker) else { return };
        self.open_task_from_chat(TaskKey::new(bot, task), window, cx);
    }

    pub(crate) fn task_of_worker(&self, bot: &str, worker: &str) -> Option<String> {
        let home = self.live_chat(self.agents.bots.bot(bot)?)?;
        self.agents.delegations.of(&home).iter().find(|d| d.task_id == worker).map(|d| d.bot_task.clone()).filter(|t| !t.is_empty())
    }

    /// Asks pocketd for the list once it can keep tasks; its pushes and `refresh` keep it current after that, on every
    /// page, for the notifications.
    pub(crate) fn watch_tasks(&mut self) {
        if !self.tasks_available() {
            return self.leave_tasks();
        }
        if !std::mem::replace(&mut self.bot_screens.tasks.watching, true) {
            self.agents.work.show(&self.outbox.local, self.bot_screens.tasks.filter.clone());
        }
    }

    pub(crate) fn leave_tasks(&mut self) {
        if std::mem::take(&mut self.bot_screens.tasks.watching) {
            self.agents.work.leave(&self.outbox.local);
        }
    }

    /// After pocketd sent tasks, refused a change or came back: reads what is due, and settles the page on it.
    pub(crate) fn tasks_changed(&mut self, cx: &mut Context<Self>) {
        self.watch_tasks();
        if !self.tasks_available() {
            return;
        }
        if self.overlay != Some(crate::desktop::chrome::Overlay::BotTask) {
            self.agents.work.writing_for = None;
        }
        self.agents.work.refresh(&self.outbox.local);
        self.bot_screens.tasks.projects = logic::projects(self.agents.work.tasks.values().filter_map(|t| t.row.as_ref()));
        if self.agents.work.list.listed {
            let t = &mut self.bot_screens.tasks;
            t.set_rows(&self.agents.work.list.rows);
            t.revealing = t.revealing.take().filter(|key| t.picked.as_ref() == Some(key) && !t.reveal(key));
        }
        if self.on_tasks() && self.bot_screens.tasks.seek && self.agents.work.list.listed {
            self.bot_screens.tasks.seek = false;
            match logic::first_waiting(&self.bot_screens.tasks.rows) {
                Some(key) => self.show_task(key, Some(Enter::Fade), cx),
                None => self.put_task_away(),
            }
        }
        if self.on_tasks() && self.agents.work.list.listed && std::mem::take(&mut self.bot_screens.tasks.refiltered) {
            let t = &self.bot_screens.tasks;
            if !t.rows.iter().any(|r| Some(r.key()) == t.picked) {
                match logic::first_waiting(&t.rows).or_else(|| t.rows.first().map(WorkRow::key)) {
                    Some(key) => self.show_task(key, Some(Enter::Fade), cx),
                    None => self.put_task_away(),
                }
            }
        }
        self.bot_screens.tasks.retries.settle(&self.agents.work.heard);
        self.settle_acts(cx);
        self.drop_moved_sheet(cx);
        self.heed_offline_sheet(cx);
        self.tell_of_tasks(cx);
        self.show_created(cx);
        self.settle_task_page(false, cx);
        self.save_read_proof(cx);
        cx.notify();
    }

    /// Changes what the list is narrowed to.
    fn filter_tasks(&mut self, change: impl FnOnce(&mut WorkFilter), cx: &mut Context<Self>) {
        let t = &mut self.bot_screens.tasks;
        t.menu = None;
        let before = t.filter.clone();
        change(&mut t.filter);
        if t.filter != before {
            t.list.scroll_to(ListOffset::default());
            t.visit += 1;
            (t.watching, t.refiltered) = (true, true);
            self.agents.work.show(&self.outbox.local, t.filter.clone());
        }
        cx.notify();
    }

    fn clear_task_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.bot_screens.tasks.search.update(cx, |s, cx| s.set_value("", window, cx));
        self.filter_tasks(|f| *f = WorkFilter::default(), cx);
    }

    fn put_task_away(&mut self) {
        let t = &mut self.bot_screens.tasks;
        if let Some(key) = t.picked.take() {
            t.reader.tops.insert(key, t.reader.list.logical_scroll_top());
        }
        (t.reading, t.ended, t.moved) = (false, false, None);
        t.visit += 1;
        t.footer.editing = None;
        self.agents.work.close();
    }

    /// Shows task `key` on the page.
    fn show_task(&mut self, key: TaskKey, how: Option<Enter>, cx: &mut Context<Self>) {
        (self.bot_screens.tasks.menu, self.bot_screens.tasks.decided) = (None, None);
        if self.bot_screens.tasks.picked.as_ref() == Some(&key) {
            return cx.notify();
        }
        self.put_task_away();
        let work = &mut self.agents.work;
        let round = work.row(&key).map_or(1, |r| r.round);
        let seen = self.bot_screens.tasks.reader.rounds.get(&key).copied();
        let cache = work.tasks.entry(key.clone()).or_default();
        if cache.changes.is_none() && logic::opens_on_round(seen, round, cache.changes_of) {
            cache.changes_of = (0, Scope::Round);
        }
        work.select(&self.outbox.local, &key);
        self.read_agents_of(&key);
        let t = &mut self.bot_screens.tasks;
        t.picked = Some(key);
        (t.reader.wanted, t.reader.entered, t.reader.returned) = (how, None, None);
        t.reader.turned = Instant::now();
        (t.reader.was_copy, t.reader.line) = (false, None);
        self.settle_task_page(true, cx);
        if self.picked_task().is_some_and(|(_, t)| t.page.is_none()) {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(logic::SLOW).await;
                this.update(cx, |_, cx| cx.notify()).ok();
            })
            .detach();
        }
        cx.notify();
    }

    /// Lays the open task's page out from what was read of it, and asks for what it shows but lacks.
    fn settle_task_page(&mut self, fresh: bool, cx: &mut Context<Self>) {
        let Some(key) = self.bot_screens.tasks.picked.clone() else { return };
        self.heed_reconnected(&key, cx);
        let Some(cache) = self.agents.work.tasks.get(&key) else { return };
        let reader = &mut self.bot_screens.tasks.reader;
        let first = reader.blocks.is_empty() && cache.page.is_some();
        if cache.page.is_some()
            && let Some(how) = reader.wanted.take()
        {
            reader.enter(how);
        }
        if let Some(round) = cache.page.as_ref().map(|p| p.row.round) {
            let seen = reader.rounds.insert(key.clone(), round);
            if logic::opens_on_round(seen, round, cache.changes_of) {
                self.agents.work.changes(&self.outbox.local, &key, 0, Scope::Round);
            }
        }
        let Some(cache) = self.agents.work.tasks.get(&key) else { return };
        let draft = self.task_draft(&key);
        let view = View {
            unsent: self.bot_screens.tasks.footer.editing.is_none() && drafts::unsent(&draft),
            unsent_notes: draft.notes.len(),
            reading: self.agents.work.reading(&key, &Part::Page),
            ..self.bot_screens.tasks.reader.view(&key)
        };
        self.bot_screens.tasks.reader.lay_out(&key, cache, &view, fresh || first);
        // What was sent back last may be older than the comments read so far.
        if self.bot_screens.tasks.reader.blocks.contains(&Block::FeedbackWait) {
            self.agents.work.older(&self.outbox.local, &key, Part::Comments);
        }
        self.read_shown_diff(&key, cx);
        self.read_shown_proof(&key, cx);
    }

    /// Changes what is open on the task's page.
    fn turn_page(&mut self, change: impl FnOnce(&mut View), cx: &mut Context<Self>) {
        let Some(key) = self.bot_screens.tasks.picked.clone() else { return };
        change(self.bot_screens.tasks.reader.views.entry(key).or_default());
        self.settle_task_page(false, cx);
        cx.notify();
    }

    fn picked_task(&self) -> Option<(&TaskKey, &WorkCache)> {
        let key = self.bot_screens.tasks.picked.as_ref()?;
        Some((key, self.agents.work.tasks.get(key)?))
    }

    fn retry_part(&mut self, part: Part, cx: &mut Context<Self>) {
        if let Some(key) = self.bot_screens.tasks.picked.clone() {
            if let Some(t) = self.agents.work.tasks.get_mut(&key).filter(|_| part == Part::Changes) {
                t.failed.remove(&part);
            }
            self.agents.work.read(&self.outbox.local, &key, part);
            cx.notify();
        }
    }

    /// Reads the picked task; when that is out of the list, Back returns to the list.
    fn read_from_queue(&mut self) {
        let through = self.bots_narrow() && !self.bot_screens.tasks.reading();
        let t = &mut self.bot_screens.tasks;
        (t.direct, t.reading) = (t.direct && !through, true);
    }

    fn step_task(&mut self, forward: bool, cx: &mut Context<Self>) -> bool {
        let t = &self.bot_screens.tasks;
        let Some(key) = logic::beside(&t.rows, t.picked.as_ref(), forward) else { return false };
        t.reveal(&key);
        let reading = self.bot_screens.tasks.reading;
        self.show_task(key, None, cx);
        self.bot_screens.tasks.reading = reading;
        true
    }

    /// The page's own keys, while no field, menu or sheet has them.
    pub(crate) fn tasks_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let key = &ev.keystroke;
        if self.first_launch() && self.overlay.is_none() && key.key == "enter" && !key.modifiers.modified() {
            self.open_new_bot_in(None, window, cx);
            return true;
        }
        let busy = self.overlay.is_some() || self.bot_screens.tasks.menu.is_some() || self.bot_screens.chat.images.lightbox.is_some();
        let on = if self.root.is_focused(window) || self.bot_screens.tasks.notice.is_focused(window) {
            On::Page
        } else if self.bot_screens.tasks.reader.gutter.is_focused(window) {
            On::Gutter
        } else {
            On::Other
        };
        if !self.on_tasks() || busy || !logic::hears(&key.key, key.modifiers.modified(), on) {
            return false;
        }
        if ev.is_held && logic::acts_once(&key.key) {
            return true;
        }
        let shown = !self.bots_narrow() || self.bot_screens.tasks.reading();
        match key.key.as_str() {
            "a" | "s" | "c" if shown => {
                let action = match key.key.as_str() {
                    "a" => "approve",
                    "s" => "sendback",
                    _ => "comment",
                };
                self.task_action(action, window, cx);
                true
            }
            "/" if !self.bots_narrow() || !self.bot_screens.tasks.reading() => {
                self.bot_screens.tasks.search.update(cx, |s, cx| s.focus(window, cx));
                true
            }
            "enter" if self.bot_screens.tasks.picked.is_some() => {
                self.read_from_queue();
                self.bot_screens.tasks.reader.list.scroll_to(ListOffset::default());
                cx.notify();
                true
            }
            "up" | "k" => self.step_task(false, cx),
            "down" | "j" => self.step_task(true, cx),
            _ => false,
        }
    }

    /// Esc shuts the editor or leaves the search, then goes back to the list on a narrow page, then to the bot the tasks were opened from.
    pub(crate) fn escape_tasks(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.on_tasks() {
            return false;
        }
        if self.bot_screens.tasks.reader.gutter.is_focused(window) {
            window.focus(&self.bot_screens.tasks.reader.file, cx);
            cx.notify();
            return true;
        }
        if self.shut_editor(window, cx) {
            return true;
        }
        let searching = self.bot_screens.tasks.search.focus_handle(cx).is_focused(window);
        window.focus(&self.root, cx);
        if searching {
            return true;
        }
        match self.way_back() {
            Some(Way::Queue) => {
                self.show_bots_column(cx);
                true
            }
            Some(Way::Bot) => self.leave_for_bot(window, cx),
            None => false,
        }
    }
}
