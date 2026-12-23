//! One bot's page: its header over its chat or Manage, and the welcome and Delete dialogs.

use super::keys::named;
use super::list::logic::Standing;
use super::manage::STACKED;
use super::tab::Tab;
use crate::bot_chat::threads::View as ThreadView;
use crate::bots::colors::*;
use crate::bots::tasks::ids::host_id;
use crate::bots::tasks::small;
use crate::bots::writes::Write;
use crate::desktop::Desktop;
use crate::desktop::chrome::{Overlay, Screen};
use crate::modals::focus::stop;
use crate::region;
use crate::sidebar::rail::tipped;
use agents::bots::{BotInfo, BotPatch};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::{R_DIALOG, icon};
use ui::{Look, Mood, Variant};

fn centred(text: impl Into<SharedString>) -> Div {
    div()
        .flex_1()
        .flex()
        .items_center()
        .justify_center()
        .p(px(24.))
        .child(div().flex_1().min_w_0().max_w(px(360.)).text_center().text_size(px(13.)).text_color(TEXT_2).child(text.into()))
}

struct Banner {
    lead: Option<AnyElement>,
    text: SharedString,
    buttons: Vec<Stateful<Div>>,
    close: Option<Stateful<Div>>,
}

impl Banner {
    /// What it says, whole, with its buttons beside it or, `stacked`, under it.
    fn view(self, stacked: bool) -> Div {
        let text = div().flex_1().min_w_0().text_size(px(13.)).line_height(px(19.)).text_color(TEXT).child(self.text);
        let lead = self.lead.map(|lead| div().flex_none().h(px(19.)).flex().items_center().child(lead));
        let said = div().flex_1().min_w_0().py(px(4.5)).flex().gap(px(10.)).children(lead).child(text);
        let buttons = div().flex().flex_none().items_center().gap(px(8.)).children(self.buttons);
        let frame = div().w_full().max_w(px(720.)).mx_auto().mt(px(10.)).px(px(12.)).py(px(8.)).flex().flex_none().gap(px(8.)).rounded(px(12.)).bg(FILL_2);
        if stacked {
            let first = div().flex().items_start().gap(px(8.)).child(said).children(self.close);
            frame.flex_col().child(first).child(buttons.flex_wrap().justify_end())
        } else {
            frame.items_center().child(said).child(buttons).children(self.close)
        }
    }
}

pub(super) fn delete_key(bot: &str) -> String {
    format!("delete-{bot}")
}

impl Desktop {
    pub(super) fn bot_home(&self) -> Div {
        let paper = region::cached(&self.bot_screens.manage.paper, StyleRefinement::default().w_full().flex_1().min_h_0());
        div().flex_1().min_w_0().min_h_0().flex().flex_col().child(paper)
    }

    /// The bot's page with a session its chat started in the chat's place.
    pub(super) fn bot_home_with(&mut self, session: Div, cx: &mut Context<Self>) -> Div {
        let head = self.shown_bot().map(|bot| self.home_head(&bot, cx));
        div().flex_1().min_w_0().min_h_0().flex().flex_col().children(head).child(session)
    }

    pub(crate) fn home_width(&self) -> f32 {
        let page = self.bot_screens.tasks.width.get();
        if self.bots_narrow() { page - 16. } else { page - super::tasks::logic::list_width(page) - 8. }
    }

    pub(super) fn home_paper(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(bot) = self.shown_bot().filter(|_| self.agents.bots.listed) else {
            return crate::desktop::chrome::drag_area(div()).h(px(56.)).into_any_element();
        };
        let head = self.home_head(&bot, cx);
        let tab = self.bot_screens.tab;
        let body = if tab == Tab::Manage { self.manage_view(&bot, window, cx) } else { self.home_chat(&bot, window, cx) };
        let crumb = self.live_chat(&bot).filter(|a| tab == Tab::Chat && self.visit_task(a).is_some());
        let crumb = crumb.and_then(|a| self.delegated_crumb(&a, window, cx)).map(crate::delegated::crumb_row);
        let body = div().relative().flex_1().min_h_0().flex().flex_col().children(crumb).child(body);
        let body = match self.bot_screens.manage.entering(&bot.id, tab, cx.reduce_motion()) {
            Some(n) => {
                let fade = Animation::new(super::manage::FADE).with_easing(ease_out_quint());
                body.with_animation(("home-in", n), fade, |d, t| d.opacity(t)).into_any_element()
            }
            None => body.into_any_element(),
        };
        let body = named(if tab == Tab::Manage { "bot-manage" } else { "bot-chat" }, body).flex_1().min_h_0().flex().flex_col();
        let home = SharedString::from(format!("bot-home-{}-{}", host_id(&bot.host), bot.id));
        div().id(home).size_full().flex().flex_col().child(head).child(body).into_any_element()
    }

    fn home_head(&self, bot: &BotInfo, cx: &mut Context<Self>) -> Div {
        let narrow = self.bots_narrow();
        let two = self.home_width() < 520.;
        let (pad, lead) = if narrow { self.bar_start(12., cx) } else { (12., None) };
        let standing = Standing::of(bot, &self.agents.list, &self.agents.pending);
        let back = narrow.then(|| {
            small("bot-back", Variant::Ghost, Some("arrow-left"), self.narrow_back())
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.go_narrow_back(window, cx)))
        });
        let who = tipped(stop(div().id("bot-identity")), format!("Manage {}", bot.name))
            .p(px(4.))
            .max_w(relative(if two { 0.75 } else { 0.5 }))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded(px(8.))
            .cursor_pointer()
            .hover(|s| s.bg(theme::FILL_2))
            .child(ui::mascot(Look::decode(&bot.avatar), 32., standing.mood()))
            .child(
                div()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .text_size(px(14.))
                            .line_height(px(19.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::TEXT)
                            .child(bot.name.clone()),
                    )
                    .child(div().truncate().text_size(px(12.)).line_height(px(17.)).text_color(theme::TEXT_2).child(standing.word())),
            )
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.change_tab(Tab::Manage, cx)));
        let mut tabs = [Tab::Chat, Tab::Tasks, Tab::Manage].map(|t| (t, t.name())).to_vec();
        if !self.tasks_available() {
            tabs.remove(1);
        }
        let (id, desktop) = (bot.id.clone(), cx.weak_entity());
        let pick = move |tab: &Tab, window: &mut Window, cx: &mut App| {
            _ = desktop.update(cx, |this, cx| match tab {
                Tab::Tasks => this.open_tasks(Some(&id), window, cx),
                tab => {
                    this.show_threads(ThreadView::Home, cx);
                    this.change_tab(*tab, cx)
                }
            });
        };
        let switch = super::keys::choices("bot-home", &tabs, self.bot_screens.tab, false, pick);
        let bar = crate::desktop::chrome::drag_area(div())
            .h(px(56.))
            .pl(px(pad))
            .pr(px(16.))
            .flex()
            .items_center()
            .gap(px(8.))
            .children(lead)
            .children(back)
            .children(self.back_to_library(cx))
            .child(who);
        let head = div().flex().flex_col().flex_none().border_b_1().border_color(theme::SEPARATOR);
        if two {
            return head.child(bar).child(div().h(px(40.)).px(px(12.)).child(switch));
        }
        head.child(bar.child(div().flex_1()).child(div().flex_none().child(switch)))
    }

    fn home_chat(&mut self, bot: &BotInfo, window: &mut Window, cx: &mut Context<Self>) -> Div {
        if self.bot_screens.threads.review.is_some() {
            return self.review_panel(bot, cx);
        }
        match self.selected_thread().cloned() {
            Some(d) => self.worker_thread(bot, &d, window, cx),
            None => self.bot_chat(bot, window, cx),
        }
    }

    pub(super) fn return_to_bot(&mut self, bot: &str, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        self.close_menus(cx);
        self.bot_screens.selected = Some(bot.to_string());
        self.bot_screens.home_shown = true;
        self.change_tab(tab, cx);
        self.settle_shown_bot(window, cx);
    }

    fn bot_chat(&mut self, bot: &BotInfo, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let id = bot.id.clone();
        let paused = bot.paused.then(|| {
            let (writes, key) = (&self.bot_screens.writes, super::manage::save_key(&id, None, "paused"));
            let wake = small("bot-resume", Variant::Secondary, None, writes.label(&key, "Wake", "Waking…"));
            let wake = writes.press(&key, wake, cx.listener(move |this, _: &ClickEvent, _, cx| this.set_bot_paused(&id, false, cx)));
            let said = format!("{} is paused. Your messages and its automations wait until you wake it.", bot.name);
            let banner = Banner { lead: None, text: said.into(), buttons: vec![wake], close: None };
            div().child(banner.view(self.home_width() < STACKED)).children(writes.said(&key).map(|d| d.max_w(px(720.)).mx_auto().px(px(14.)).py(px(4.))))
        });
        let unreachable = (!bot.host_error.is_empty()).then(|| self.host_banner(bot, cx)).flatten();
        let signed_out = self.signed_out_banner(bot, cx);
        let setup = (!bot.paused).then(|| super::setup::steps(bot)).flatten();
        let chat = if let Some(steps) = setup.filter(super::setup::failed) {
            self.bot_setup(bot, &steps, cx)
        } else if bot.terminal_id.is_empty() {
            centred(if bot.paused {
                "Its chat opens here once you wake it.".to_string()
            } else if !bot.host_error.is_empty() {
                format!("{} runs on {}. Its chat opens here once it can be reached.", bot.name, self.task_machine(&bot.host))
            } else {
                format!("{} is starting. Its chat opens here once it’s ready.", bot.name)
            })
        } else {
            self.bot_chat_view(bot, window, cx)
        };
        let shown = paused.is_some() || unreachable.is_some() || signed_out.is_some();
        let banners = shown.then(|| div().flex().flex_col().children(paused).children(unreachable).children(signed_out));
        div().flex_1().min_h_0().flex().flex_col().children(banners).child(chat)
    }

    /// A problem not tied to one message, in the failed tint with ✕; shut, it stays shut while it says the same.
    fn problem_banner(&self, bot: &BotInfo, text: String, buttons: Vec<Stateful<Div>>, cx: &mut Context<Self>) -> Option<Div> {
        let key = (bot.id.clone(), text.clone());
        if self.bot_screens.dismissed.contains(&key) {
            return None;
        }
        let close = ui::icon_button_sized("bot-banner-close", "x", 28., FAILED_TEXT).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
            this.bot_screens.dismissed.insert(key.clone());
            cx.notify();
        }));
        let banner = Banner { lead: Some(icon("state-failed", 15., FAILED).into_any_element()), text: text.into(), buttons, close: Some(close) };
        Some(banner.view(self.home_width() < STACKED).bg(FAILED_BG))
    }

    /// The bot's harness has accounts on its computer, but none signed in.
    fn signed_out_banner(&self, bot: &BotInfo, cx: &mut Context<Self>) -> Option<Div> {
        let host: crate::accounts::Host = (!bot.host.is_empty()).then(|| bot.host.clone());
        if !crate::accounts::signed_out(self.accounts.list(&host), bot.harness()) {
            return None;
        }
        let place = if bot.host.is_empty() { channel::this_machine!(lower).to_string() } else { self.host_name(&bot.host) };
        let text = format!("{} is signed out on {place}.", theme::provider_name(bot.harness()));
        let scope = if bot.host.is_empty() { crate::settings::accounts::Scope::ThisMac } else { crate::settings::accounts::Scope::Machine(bot.host.clone()) };
        let sign_in = small("bot-sign-in", Variant::Secondary, None, "Sign in").on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            this.open_settings(&crate::actions::OpenSettings, window, cx);
            this.settings.update(cx, |s, _| s.accounts_view.scope = scope.clone());
            this.show_section(crate::settings::Section::Accounts, cx);
        }));
        self.problem_banner(bot, text, vec![sign_in], cx)
    }

    fn host_banner(&self, bot: &BotInfo, cx: &mut Context<Self>) -> Option<Div> {
        let (id, writes, key) = (bot.id.clone(), &self.bot_screens.writes, super::manage::save_key(&bot.id, None, "host"));
        let retry = small("bot-host-retry", Variant::Secondary, None, "Retry");
        let retry = writes.press("", retry, cx.listener(move |this, _: &ClickEvent, _, _| _ = this.outbox.local.bot_open(&id)));
        let id = bot.id.clone();
        let here = small("bot-run-here", Variant::Secondary, None, writes.label(&key, "Run here instead", "Moving…"));
        let here = writes.press(
            &key,
            here,
            cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.manage_save(&id, None, BotPatch { host: Some(String::new()), ..Default::default() }, cx);
            }),
        );
        let said = writes.said(&key).map(|d| d.max_w(px(720.)).mx_auto().px(px(14.)).py(px(4.)));
        Some(div().child(self.problem_banner(bot, bot.host_error.clone(), vec![retry, here], cx)?).children(said))
    }

    /// The family says hello: seven mascots hop in turn over a flat fill, and the owner can make a first bot.
    pub(crate) fn bot_welcome_view(&mut self, window: &Window, cx: &mut Context<Self>) -> Div {
        use ui::{Acc, Body};
        // Where each sits in the 440×230 stage, by its centre, and how big; the main bot in the middle.
        let family = [
            (Acc::None, Body::Ink, 220., 115., 72.),
            (Acc::Monocle, Body::Ink, 145., 52., 48.),
            (Acc::Glasses, Body::Violet, 295., 52., 48.),
            (Acc::Feather, Body::Blue, 365., 118., 48.),
            (Acc::Sprout, Body::Moss, 295., 182., 48.),
            (Acc::Band, Body::Cream, 145., 182., 48.),
            (Acc::Headphones, Body::Clay, 75., 118., 48.),
        ];
        let still = cx.reduce_motion() || self.capturing;
        let count = family.len();
        let stage = div().relative().flex_none().w(px(440.)).h(px(230.)).children(family.into_iter().enumerate().map(|(i, (acc, body, x, y, size))| {
            div().absolute().left(px(x - size / 2.)).top(px(y - size / 2.)).child(ui::hopping(
                ("bot-welcome-hop", i),
                Look { acc, body },
                size,
                i,
                count,
                14.,
                still,
            ))
        }));
        let stage = div().flex_none().h(px(230.)).bg(FILL_1).overflow_hidden().flex().justify_center().child(stage);
        let later = ui::button("bot-welcome-later", Variant::Secondary, None, "Not now")
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.close_overlay(window, cx)));
        let make = ui::button("bot-welcome-make", Variant::Primary, None, "Make a bot").on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
            this.close_overlay(window, cx);
            this.open_new_bot_in(None, window, cx);
        }));
        let body = div()
            .p(px(24.))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(8.))
            .text_center()
            .child(div().text_size(px(18.)).font_weight(FontWeight::SEMIBOLD).text_color(TEXT).child("Meet the bots"))
            .child(
                div().text_size(px(13.5)).line_height(px(20.)).text_color(TEXT_2).child("Each one takes a job, works on its own, and tells you how it went."),
            )
            .child(div().mt(px(10.)).flex().gap(px(8.)).child(later).child(make));
        let body = div().id("bot-welcome-body").min_h_0().overflow_y_scroll().child(body);
        let size = window.viewport_size();
        let sheet = ui::sheet(div().w(px(440.).min(size.width - px(32.))).max_h(size.height - px(32.)).flex().flex_col());
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .child(sheet.rounded(px(R_DIALOG)).overflow_hidden().occlude().child(stage).child(body))
    }

    pub(crate) fn ask_delete_bot(&mut self, bot: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.bot_screens.menu = None;
        if self.tasks_available() {
            self.agents.work.count(&self.outbox.local, bot);
        }
        self.bot_screens.writes.forget(&delete_key(bot));
        self.open(Overlay::DeleteBot(bot.to_string()), window, cx);
        window.focus(&self.bot_screens.sheet_focus.cancel, cx);
    }

    fn delete_bot(&mut self, bot: &BotInfo, window: &mut Window, cx: &mut Context<Self>) {
        self.bot_screens.selected = Some(bot.id.clone());
        let (id, gone) = (bot.id.clone(), bot.id.clone());
        let write = Write::new(delete_key(&bot.id), format!("delete {}", bot.name), move |out| out.bot_delete(&id))
            .on(Overlay::DeleteBot(bot.id.clone()))
            .landed(move |a| a.bots.bot(&gone).is_none());
        self.write_bot(write, cx);
        window.focus(&self.bot_screens.sheet_focus.notice, cx);
    }

    pub(super) fn leave_deleted_bot(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let bots = &self.agents.bots;
        let left = self.bot_screens.selected.as_ref().is_some_and(|id| bots.bot(id).is_none());
        if matches!(&self.overlay, Some(Overlay::DeleteBot(id)) if bots.bot(id).is_none()) {
            self.close_overlay(window, cx);
        }
        if left {
            self.bot_screens.selected = None;
            self.bot_screens.home_shown = false;
            if self.bot_screens.tab == Tab::Manage {
                self.change_tab(Tab::Chat, cx);
            }
            if self.screen == Screen::Bots && self.overlay.is_none() {
                window.focus(&self.root, cx);
            }
        }
    }

    pub(crate) fn delete_bot_view(&mut self, bot: &str, window: &Window, cx: &mut Context<Self>) -> Div {
        let Some(bot) = self.agents.bots.bot(bot).cloned() else { return div() };
        let counts = if self.has_tasks(&bot) { self.agents.work.counts.get(&bot.id).cloned() } else { Some(Ok(Default::default())) };
        let body = div().text_size(px(13.)).line_height(px(19.)).text_color(theme::TEXT_BODY);
        let body = match &counts {
            None => body.child("Counting its tasks…"),
            Some(Ok(n)) => body.child(super::manage::logic::delete_text(
                &bot.name,
                (n.planned + n.working + n.needs + n.review + n.approved + n.closed) as usize,
                n.working as usize,
            )),
            Some(Err(why)) => {
                let id = bot.id.clone();
                let retry = small("bot-delete-count", Variant::Secondary, None, "Retry").on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.agents.work.count(&this.outbox.local, &id);
                    cx.notify();
                }));
                let said = div().flex_1().min_w_0().text_color(theme::FAILED_TEXT).child(format!("Couldn’t count tasks. {}", why.message));
                body.flex().items_center().gap(px(8.)).child(said).child(retry)
            }
        };
        let (sheet, writes, key) = (&self.bot_screens.sheet_focus, &self.bot_screens.writes, delete_key(&bot.id));
        let said = if writes.down() && !writes.pending(&key) { Some(self.offline_line("")) } else { writes.said(&key) };
        let body = div().track_focus(&sheet.notice).flex().flex_col().gap(px(10.)).child(body).children(said);
        let cancel = ui::button("bot-delete-cancel", Variant::Secondary, None, "Cancel")
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.close_overlay(window, cx)));
        let ready = matches!(counts, Some(Ok(_))) && !writes.down() && !writes.pending(&key);
        let delete =
            ui::button("bot-delete-go", Variant::Danger, None, writes.label(&key, if writes.failed(&key) { "Retry" } else { "Delete bot" }, "Deleting…"));
        let lead = div().flex().child(ui::mascot(Look::decode(&bot.avatar), 44., Mood::Oops));
        let title = div().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).text_color(TEXT).child(format!("Delete {}?", bot.name));
        let delete = delete.when(ready, |b| b.on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.delete_bot(&bot, window, cx))));
        let buttons = [sheet.cancel(cancel, window), sheet.confirm(delete, ready, window)];
        let top = div().p(px(20.)).flex().flex_col().gap(px(10.)).child(lead).child(title).child(body);
        let top = div().id("bot-delete-body").min_h_0().overflow_y_scroll().child(top);
        let foot = div().flex_none().px(px(16.)).py(px(12.)).flex().justify_end().gap(px(8.)).border_t(px(0.5)).border_color(SEPARATOR).children(buttons);
        let size = window.viewport_size();
        // `ui::ruled_dialog`, held inside a narrow window.
        let dialog = ui::pop(div().w(px(410.).min(size.width - px(32.))).max_h(size.height - px(32.)).flex().flex_col())
            .rounded(px(R_DIALOG))
            .occlude()
            .child(top)
            .child(foot);
        div().absolute().inset_0().child(div().id("bot-delete-sheet").size_full().flex().items_center().justify_center().child(dialog))
    }

    pub(crate) fn offline_line(&self, host: &str) -> Div {
        super::writes::offline(&self.task_machine(host))
    }
}
