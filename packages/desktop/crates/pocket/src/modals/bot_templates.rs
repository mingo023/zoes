pub(crate) mod logic;

use self::logic::{Entry, Nav, Target, entries, first_job, line, member_marks, nav, needs_setup, origin, parts, target};
use crate::desktop::Desktop;
use crate::desktop::chrome::Overlay;
use crate::util::initials;
use agents::bots::TemplateInfo;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;

const SHEET_TOP: f32 = 48.;
const WIDTH: f32 = 780.;
const LIST_W: f32 = 320.;

pub(crate) enum GalleryEvent {
    Close,
    Blank,
    Use(String),
}

pub(crate) struct TemplateGallery {
    search: Entity<InputState>,
    ix: usize,
    templates: Vec<TemplateInfo>,
    _subs: Vec<Subscription>,
}

impl EventEmitter<GalleryEvent> for TemplateGallery {}

impl TemplateGallery {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search templates"));
        let subs = vec![cx.subscribe(&search, |this, _, ev: &InputEvent, cx| {
            if let InputEvent::Change = ev {
                this.ix = 0;
            }
            cx.notify();
        })];
        Self { search, ix: 0, templates: Vec::new(), _subs: subs }
    }

    pub(crate) fn hand(&mut self, templates: Vec<TemplateInfo>) {
        self.templates = templates;
    }

    /// Opens on the first template (else "Blank bot") with an empty, focused search.
    pub(crate) fn reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ix = 1;
        self.search.update(cx, |s, cx| {
            s.set_value(String::new(), window, cx);
            s.focus(window, cx);
        });
        cx.notify();
    }

    /// Types `q` into the search, for capture states.
    pub(crate) fn query(&mut self, q: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.search.update(cx, |s, cx| s.set_value(q.to_string(), window, cx));
        self.ix = 0;
        cx.notify();
    }

    pub(crate) fn select(&mut self, ix: usize, cx: &mut Context<Self>) {
        self.ix = ix;
        cx.notify();
    }

    fn shown(&self, cx: &App) -> Vec<Entry> {
        entries(&self.templates, self.search.read(cx).value().as_ref())
    }

    fn pick(&self, entry: Entry, cx: &mut Context<Self>) {
        match entry {
            Entry::Blank => cx.emit(GalleryEvent::Blank),
            Entry::Template(i) => cx.emit(GalleryEvent::Use(self.templates[i].id.clone())),
        }
    }

    fn on_key(&mut self, ev: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let shown = self.shown(cx);
        match nav(ev.keystroke.key.as_str(), self.ix, shown.len()) {
            Some(Nav::To(ix)) => self.select(ix, cx),
            Some(Nav::Use(ix)) => self.pick(shown[ix], cx),
            Some(Nav::Close) => cx.emit(GalleryEvent::Close),
            None => return,
        }
        cx.stop_propagation();
    }

    fn row(&self, i: usize, entry: Entry, cx: &mut Context<Self>) -> Stateful<Div> {
        let selected = i == self.ix;
        let (tile, name, second) = match entry {
            Entry::Blank => (
                div().size(px(32.)).flex_none().flex().items_center().justify_center().rounded(px(9.)).bg(FILL_3).child(icon("plus", 15., TEXT_2)),
                "Blank bot".to_string(),
                "Name it and say what it does".to_string(),
            ),
            Entry::Template(t) => {
                let t = &self.templates[t];
                (ui::repo_tile(&ui::Mark::Letters(initials(&t.name)), 32., false), t.name.clone(), line(t))
            }
        };
        let use_button = crate::automations::parts::small(("bot-template-use", i), ui::Variant::Secondary, None, "Use")
            .flex_none()
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.pick(entry, cx)));
        div()
            .id(("bot-template", i))
            .h(px(54.))
            .px(px(10.))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(10.))
            .rounded(px(9.))
            .cursor_pointer()
            .when(selected, |d| d.bg(FILL_3))
            .when(!selected, |d| d.hover(|d| d.bg(FILL_2)))
            .child(tile)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().text_size(px(13.5)).font_weight(FontWeight::SEMIBOLD).child(name))
                    .child(div().truncate().text_size(px(12.)).text_color(TEXT_3).child(second)),
            )
            .child(use_button)
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.select(i, cx)))
    }

    fn detail(&self, entry: Option<Entry>, cx: &mut Context<Self>) -> Div {
        let pane = div().flex_1().min_w_0().p(px(22.)).flex().flex_col().gap(px(18.));
        match entry {
            None => pane.items_center().justify_center().child(ui::empty_hint("No templates match")),
            Some(Entry::Blank) => pane
                .child(heading(
                    div().size(px(44.)).flex().items_center().justify_center().rounded(px(12.)).bg(FILL_3).child(icon("plus", 18., TEXT_2)),
                    "Blank bot",
                    Vec::new(),
                ))
                .child(section("About", text("A bot with nothing set up yet. Name it and say what it does; it learns the rest in its first chat.")))
                .child(
                    div().mt_auto().flex().justify_end().child(
                        ui::large(ui::button("bot-template-blank", ui::Variant::Primary, None, "New bot"))
                            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(GalleryEvent::Blank))),
                    ),
                ),
            Some(Entry::Template(i)) => {
                let t = &self.templates[i];
                let mut tags = vec![ui::tag(origin(t))];
                if needs_setup(t) {
                    tags.push(ui::tag("Needs setup"));
                }
                let names: Vec<&str> = t.members.iter().map(|m| m.name.as_str()).collect();
                let members = t.members.iter().zip(member_marks(&names)).map(|(m, mark)| {
                    let lead = t.members.len() > 1 && t.lead == m.key;
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .text_size(px(13.))
                        .child(ui::repo_tile(&ui::Mark::Letters(mark), 20., false))
                        .child(m.name.clone())
                        .children(Some(m.model.clone()).filter(|model| !model.is_empty()).map(|model| div().text_color(TEXT_3).child(model)))
                        .when(lead, |d| d.child(ui::tag("Lead")))
                });
                let brings = parts(t);
                let id = t.id.clone();
                pane.child(heading(ui::repo_tile(&ui::Mark::Letters(initials(&t.name)), 44., false), &t.name, tags))
                    .children(Some(t.description.clone()).filter(|d| !d.is_empty()).map(|d| section("About", text(d))))
                    .child(section(if t.members.len() > 1 { "Bots" } else { "Bot" }, div().flex().flex_col().gap(px(7.)).children(members)))
                    .when(!brings.is_empty(), |d| d.child(section("Comes with", div().flex().flex_col().gap(px(5.)).children(brings.into_iter().map(text)))))
                    .child(section("What it does first", text(first_job(t))))
                    .child(
                        div().mt_auto().flex().justify_end().child(
                            ui::large(ui::button("bot-template-pick", ui::Variant::Primary, None, "Use template\u{2026}"))
                                .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| cx.emit(GalleryEvent::Use(id.clone())))),
                        ),
                    )
            }
        }
    }
}

fn text(s: impl Into<SharedString>) -> Div {
    div().text_size(px(13.)).line_height(px(19.)).text_color(TEXT_2).child(s.into())
}

fn section(title: &'static str, body: Div) -> Div {
    div().flex().flex_col().gap(px(6.)).child(ui::field_label(title)).child(body)
}

fn heading(tile: Div, name: &str, tags: Vec<Div>) -> Div {
    div().flex().items_start().gap(px(12.)).child(tile).child(
        div()
            .flex()
            .flex_col()
            .gap(px(5.))
            .child(div().text_size(px(18.)).font_weight(FontWeight::BOLD).child(name.to_string()))
            .child(div().flex().gap(px(6.)).children(tags)),
    )
}

impl Render for TemplateGallery {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = self.shown(cx);
        self.ix = self.ix.min(shown.len().saturating_sub(1));
        let close = ui::icon_button("bot-templates-close", "x").on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(GalleryEvent::Close)));
        let header = div()
            .px(px(18.))
            .flex()
            .items_center()
            .child(div().flex_1().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).text_color(TEXT_3).child("Bot templates"))
            .child(close);
        let search = ui::field_box().child(icon("search", 13., TEXT_3)).child(Input::new(&self.search).appearance(false).flex_1().p_0());
        let rows: Vec<Stateful<Div>> = shown.iter().enumerate().map(|(i, &e)| self.row(i, e, cx)).collect();
        let list = div()
            .w(px(LIST_W))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(8.))
            .px(px(12.))
            .border_r(px(0.5))
            .border_color(SEPARATOR)
            .child(search)
            .child(div().id("bot-templates-list").flex_1().min_h_0().overflow_y_scroll().flex().flex_col().gap(px(2.)).children(rows));
        let detail = self.detail(shown.get(self.ix).copied(), cx);
        let h = (window.viewport_size().height - px(2. * SHEET_TOP)).min(px(560.));
        ui::sheet(div().w(px(WIDTH)).h(h).pt(px(14.)).pb(px(16.)).flex().flex_col().gap(px(12.)))
            .id("bot-templates")
            .rounded(px(R_DIALOG))
            .occlude()
            .capture_key_down(cx.listener(Self::on_key))
            .child(header)
            .child(div().flex_1().min_h_0().flex().child(list).child(detail))
    }
}

impl Desktop {
    pub(crate) fn reset_bot_templates(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.outbox.local.template_list();
        self.bot_screens.bot_forms.templates.update(cx, |g, cx| g.reset(window, cx));
    }

    pub(crate) fn bot_templates_view(&mut self, cx: &mut Context<Self>) -> Div {
        let list = self.agents.bots.templates.clone();
        self.bot_screens.bot_forms.templates.update(cx, |g, _| g.hand(list));
        div().absolute().top(px(SHEET_TOP)).left_0().right_0().flex().justify_center().child(self.bot_screens.bot_forms.templates.clone())
    }

    pub(crate) fn on_gallery_event(&mut self, _: &Entity<TemplateGallery>, ev: &GalleryEvent, window: &mut Window, cx: &mut Context<Self>) {
        match ev {
            GalleryEvent::Close => self.close_overlay(window, cx),
            GalleryEvent::Blank => self.open(Overlay::NewBot, window, cx),
            GalleryEvent::Use(id) => {
                let Some(t) = self.agents.bots.templates.iter().find(|t| &t.id == id).cloned() else { return };
                match target(&t) {
                    Target::NewBot => {
                        self.open(Overlay::NewBot, window, cx);
                        self.reset_new_bot(Some(&t), window, cx);
                    }
                    Target::NewGroup => self.open_new_group(Some(t.id), window, cx),
                }
            }
        }
    }
}
