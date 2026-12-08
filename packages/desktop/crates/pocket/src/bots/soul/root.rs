//! The Settings panel's root page: the bot's face and name, grouped rows for what it runs on, knows, does and
//! follows, and the Pause and Delete cards. A row that opens a page asks the desktop to show it.

use super::settings::{self, ACCESSES, Change, CodeWork, EFFORTS, MODELS, OPEN_AT_ONCE, TICKET_WAKES};
use super::{Menu, SoulEvent, SoulView, small};
use crate::bots::inspector::View;
use gpui_kit::component::input::Input;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;
use ui::{Eyes, Face, FaceTone, Light, Variant};

const ROW_H: f32 = 40.;
const CARD_R: f32 = 12.;

fn row(id: impl Into<ElementId>, label: &str, trailing: impl IntoElement) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(ROW_H))
        .px(px(12.))
        .flex()
        .flex_none()
        .items_center()
        .gap(px(8.))
        .child(div().flex_1().min_w_0().truncate().text_size(px(14.)).font_weight(FontWeight::MEDIUM).text_color(TEXT).child(label.to_string()))
        .child(trailing)
}

fn value(text: impl Into<SharedString>) -> Div {
    div().min_w_0().truncate().text_size(px(13.)).text_color(TEXT_3).child(text.into())
}

/// A row that opens a page, with what that page holds on its right.
fn page_row(id: &'static str, label: &str, held: Option<String>) -> Stateful<Div> {
    let trailing = div().flex().items_center().gap(px(6.)).children(held.map(value)).child(icon("chevron-right", 14., TEXT_3));
    row(id, label, trailing).cursor_pointer().hover(|s| s.bg(FILL_1))
}

fn group(title: &'static str, rows: Vec<Stateful<Div>>) -> Div {
    let last = rows.len().saturating_sub(1);
    let rows = rows.into_iter().enumerate().map(|(i, r)| {
        r.when(i > 0, |d| d.border_t(px(0.5)).border_color(HAIRLINE)).when(i == 0, |d| d.rounded_t(px(CARD_R))).when(i == last, |d| d.rounded_b(px(CARD_R)))
    });
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(div().px(px(4.)).text_size(px(13.)).font_weight(FontWeight::MEDIUM).text_color(TEXT_2).child(title))
        .child(div().flex().flex_col().rounded(px(CARD_R)).bg(SURFACE).shadow(vec![ui::ring(HAIRLINE, 1.)]).children(rows))
}

fn note(text: impl Into<SharedString>) -> Div {
    div().px(px(4.)).text_size(px(12.)).line_height(px(17.)).text_color(TEXT_3).child(text.into())
}

fn action_card(title: &'static str, line: &'static str, button: Stateful<Div>) -> Div {
    div()
        .min_h(px(70.))
        .px(px(12.))
        .py(px(13.))
        .flex()
        .items_center()
        .gap(px(12.))
        .rounded(px(CARD_R))
        .bg(FILL_1)
        .shadow(vec![ui::ring(HAIRLINE, 1.)])
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(div().text_size(px(14.)).font_weight(FontWeight::MEDIUM).text_color(TEXT).child(title))
                .child(div().text_size(px(13.)).line_height(px(18.)).text_color(TEXT_2).child(line)),
        )
        .child(button)
}

fn choices(menu: Menu) -> Vec<(String, String)> {
    let strings = |xs: &[(&str, &str)]| xs.iter().map(|(v, l)| (v.to_string(), l.to_string())).collect::<Vec<_>>();
    match menu {
        Menu::Model => strings(&MODELS),
        Menu::Effort => EFFORTS.iter().map(|e| (e.to_string(), crate::models::effort_label(e))).collect(),
        Menu::Access => strings(&ACCESSES),
        Menu::CodeWork => CodeWork::ALL.iter().map(|(w, l)| (w.wire().to_string(), l.to_string())).collect(),
        Menu::Face => Vec::new(),
    }
}

fn change_of(menu: Menu, picked: String) -> Option<Change> {
    match menu {
        Menu::Model => Some(Change::Model(picked)),
        Menu::Effort => Some(Change::Effort(picked)),
        Menu::Access => Some(Change::Access(picked)),
        Menu::CodeWork => Some(Change::CodeWork(CodeWork::of(&picked))),
        Menu::Face => None,
    }
}

impl SoulView {
    pub(super) fn root(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let bot = self.frame.bot.clone();
        let from = (bot.id.clone(), bot.name.clone());
        if self.name_from.as_ref() != Some(&from) {
            self.name.update(cx, |s, cx| s.set_value(bot.name.clone(), window, cx));
            self.name_from = Some(from);
        }
        let go = |id: &'static str, label: &str, held: Option<String>, to: View, cx: &mut Context<Self>| {
            page_row(id, label, held).on_click(cx.listener(move |_, _: &ClickEvent, _, cx| cx.emit(SoulEvent::Go(to))))
        };
        let skills = settings::skill_rows(&bot.id, &self.frame.skills, &self.frame.drafts).len();
        let brain = group(
            "Brain",
            vec![
                self.pick_row("Model", Menu::Model, &bot.model, cx),
                self.pick_row("Effort", Menu::Effort, &bot.effort, cx),
                self.pick_row("Access", Menu::Access, &bot.access, cx),
            ],
        );
        let knows = group(
            "Knows",
            vec![
                go("settings-instructions", "Instructions", None, View::Soul, cx),
                go("settings-skills", "Skills", (skills > 0).then(|| skills.to_string()), View::Skills, cx),
                go("settings-memory", "Memory", self.frame.saved.map(|n| format!("{n} saved")), View::Memory, cx),
            ],
        );
        let does = group(
            "Does",
            vec![
                go("settings-wakes", "Wakes", (self.frame.wakes > 0).then(|| self.frame.wakes.to_string()), View::Wakes, cx),
                go("settings-activity", "Activity", None, View::Activity, cx),
            ],
        );
        let column = div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .pt(px(24.))
            .px(px(15.))
            .pb(px(28.))
            .child(self.avatar(cx))
            .child(self.name_field())
            .child(brain)
            .child(knows)
            .child(does)
            .child(self.rules(cx))
            .child(self.actions(cx));
        div().relative().size_full().child(div().id("settings-scroll").size_full().overflow_y_scroll().child(column))
    }

    fn avatar(&self, cx: &mut Context<Self>) -> Div {
        let face = self.face.unwrap_or_else(|| Face::decode(&self.frame.bot.avatar));
        let open = self.menu == Some(Menu::Face);
        let badge = div()
            .absolute()
            .right(px(-4.))
            .bottom(px(-4.))
            .size(px(24.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(SURFACE_SOLID)
            .shadow(vec![ui::ring(SEPARATOR_STRONG, 1.)])
            .child(icon("pencil", 12., TEXT_2));
        let button = ui::popover_trigger(
            div()
                .id("settings-avatar")
                .relative()
                .size(px(62.))
                .cursor_pointer()
                .child(ui::bot_face(face, 62., Light::Off, self.frame.bot.paused))
                .child(badge)
                .tooltip(|window, cx| Tooltip::new("Change eyes and tone").build(window, cx)),
            open,
            cx.listener(|this, _: &MouseDownEvent, _, cx| {
                this.menu = Some(Menu::Face);
                cx.notify();
            }),
        );
        div().relative().mt(px(8.)).flex().justify_center().child(div().relative().child(button).children(open.then(|| self.face_menu(face, cx))))
    }

    fn face_menu(&self, face: Face, cx: &mut Context<Self>) -> impl IntoElement {
        let heading = |text: &'static str| div().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(TEXT_2).child(text);
        let eyes = Eyes::ALL.into_iter().enumerate().map(|(i, e)| {
            let on = face.eyes == e;
            div()
                .id(("settings-eyes", i))
                .w(px(56.))
                .h(px(46.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(8.))
                .cursor_pointer()
                .when(on, |d| d.bg(FILL_3).shadow(vec![ui::ring(TEXT_3, 1.)]))
                .when(!on, |d| d.hover(|s| s.bg(FILL_2)))
                .child(ui::bot_face(Face { eyes: e, tone: face.tone }, 34., Light::Off, false))
                .tooltip(move |window, cx| Tooltip::new(e.label()).build(window, cx))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.pick_face(Face { eyes: e, ..face }, cx)))
        });
        let tones = FaceTone::ALL.into_iter().enumerate().map(|(i, t)| {
            div()
                .id(("settings-tone", i))
                .size(px(24.))
                .rounded_full()
                .cursor_pointer()
                .bg(rgb(t.hex()))
                .when(face.tone == t, |d| d.shadow(vec![ui::ring(SURFACE_SOLID, 2.), ui::ring(TEXT, 3.5)]))
                .tooltip(move |window, cx| Tooltip::new(t.label()).build(window, cx))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.pick_face(Face { tone: t, ..face }, cx)))
        });
        let list = ui::pop(div().occlude().w(px(284.)).p(px(12.)).rounded(px(R_POPOVER)).flex().flex_col().gap(px(10.)))
            .child(heading("Eyes"))
            .child(div().flex().flex_wrap().gap(px(4.)).children(eyes))
            .child(heading("Tone"))
            .child(div().flex().flex_wrap().gap(px(8.)).children(tones))
            .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| this.shut_menu(cx)));
        div().absolute().top(px(74.)).left(px(-111.)).child(deferred(anchored().snap_to_window_with_margin(px(8.)).child(list)).with_priority(1))
    }

    fn pick_face(&mut self, face: Face, cx: &mut Context<Self>) {
        self.face = Some(face);
        if let Some(patch) = settings::patch(&self.frame.bot, Change::Face(face)) {
            cx.emit(SoulEvent::Patch { bot: self.bot(), patch });
        }
        cx.notify();
    }

    fn name_field(&self) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(div().px(px(8.)).text_size(px(13.)).font_weight(FontWeight::MEDIUM).text_color(TEXT_2).child("Name"))
            .child(ui::field_box().child(Input::new(&self.name).appearance(false).flex_1().mx(px(-10.))))
    }

    /// Saves a name typed but not yet committed before the panel moves to another bot, whose name then fills the field
    /// before the blur that would have saved it.
    pub(super) fn commit_typed_name(&mut self, cx: &mut Context<Self>) {
        let text = self.name.read(cx).value().to_string();
        if self.name_from.as_ref().is_none_or(|(id, filled)| *id != self.frame.bot.id || *filled == text) {
            return;
        }
        if let Some(patch) = settings::patch(&self.frame.bot, Change::Name(text)) {
            cx.emit(SoulEvent::Patch { bot: self.bot(), patch });
        }
    }

    /// Saves the name on Enter or blur; an empty one goes back to the bot's own.
    pub(super) fn commit_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.name.read(cx).value().to_string();
        if let Some(patch) = settings::patch(&self.frame.bot, Change::Name(text.clone())) {
            cx.emit(SoulEvent::Patch { bot: self.bot(), patch });
        } else if text.trim() != self.frame.bot.name {
            let name = self.frame.bot.name.clone();
            self.name.update(cx, |s, cx| s.set_value(name, window, cx));
        }
    }

    fn pick_row(&self, label: &str, menu: Menu, chosen: &str, cx: &mut Context<Self>) -> Stateful<Div> {
        let chosen = if menu == Menu::CodeWork { CodeWork::of(chosen).wire() } else { chosen };
        row(SharedString::from(format!("settings-{menu:?}")), label, self.menu_button(menu, chosen, cx))
    }

    fn menu_button(&self, menu: Menu, chosen: &str, cx: &mut Context<Self>) -> Div {
        let open = self.menu == Some(menu);
        let choices = choices(menu);
        let label = choices.iter().find(|(v, _)| v == chosen).map_or(chosen.to_string(), |(_, l)| l.clone());
        let trigger = ui::popover_trigger(
            div()
                .id(SharedString::from(format!("settings-menu-{menu:?}")))
                .h(px(26.))
                .px(px(8.))
                .mr(px(-8.))
                .flex()
                .items_center()
                .gap(px(4.))
                .rounded(px(8.))
                .cursor_pointer()
                .text_size(px(13.))
                .text_color(TEXT_3)
                .hover(|s| s.bg(FILL_2).text_color(TEXT))
                .child(label)
                .child(icon("chevron-down", 11., TEXT_3)),
            open,
            cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                this.menu = Some(menu);
                cx.notify();
            }),
        );
        let wrap = div().relative().child(trigger);
        if !open {
            return wrap;
        }
        let rows = choices.into_iter().enumerate().map(|(i, (picked, label))| {
            let on = picked == chosen;
            let change = change_of(menu, picked);
            ui::menu_pick((SharedString::from(format!("settings-pick-{menu:?}")), i), div(), &label, on).on_click(cx.listener(
                move |this, _: &ClickEvent, _, cx| {
                    if let Some(change) = change.clone() {
                        this.change(change, cx);
                    }
                },
            ))
        });
        let list = ui::pop(div().occlude().w(px(200.)).p(px(4.)).rounded(px(10.)).flex().flex_col())
            .children(rows)
            .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| this.shut_menu(cx)));
        wrap.child(ui::dropdown_right(30., list))
    }

    fn rules(&self, cx: &mut Context<Self>) -> Div {
        let b = &self.frame.bot;
        let works = CodeWork::of(&b.code_work) != CodeWork::Never;
        let mut rows = vec![self.pick_row("When it needs code changed", Menu::CodeWork, &b.code_work, cx)];
        if works {
            let at_most = b.open_at_once;
            let step = |id: &'static str, name: &'static str, by: i32, enabled: bool| {
                ui::icon_button_sized(id, name, 22., if enabled { TEXT_2 } else { TEXT_4 })
                    .when(enabled, |d| d.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.change(Change::OpenAtOnce(by), cx))))
            };
            let stepper = div()
                .flex()
                .items_center()
                .gap(px(4.))
                .child(step("settings-open-less", "minus", -1, at_most > *OPEN_AT_ONCE.start()))
                .child(div().min_w(px(64.)).text_center().text_size(px(13.)).text_color(TEXT_3).child(format!("At most {at_most}")))
                .child(step("settings-open-more", "plus", 1, at_most < *OPEN_AT_ONCE.end()));
            rows.push(row("settings-open-at-once", "Open at once", stepper));
            rows.extend(TICKET_WAKES.iter().enumerate().map(|(i, (name, label))| {
                let on = settings::wakes(b, name);
                let name = name.to_string();
                let switch = ui::switch(("settings-wake", i), on)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.change(Change::Wake(name.clone(), !on), cx)));
                row(("settings-wake-row", i), &format!("Wakes when {}", label.to_lowercase()), switch)
            }));
        }
        div().flex().flex_col().gap(px(6.)).child(group("Rules", rows)).children(works.then(|| note(settings::code_work_hint(self.frame.board_limit))))
    }

    fn actions(&self, cx: &mut Context<Self>) -> Div {
        let b = &self.frame.bot;
        let paused = b.paused;
        let (title, line, label) =
            if paused { ("Resume", "Wakes run again.", "Resume") } else { ("Pause", "Wakes stop. Its tickets keep going on the Board.", "Pause") };
        let toggle = small("settings-pause", Variant::Secondary, label)
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.change(Change::Paused(!paused), cx)));
        let id = b.id.clone();
        let delete =
            small("settings-delete", Variant::Danger, "Delete").on_click(cx.listener(move |_, _: &ClickEvent, _, cx| cx.emit(SoulEvent::Delete(id.clone()))));
        div().flex().flex_col().gap(px(8.)).child(action_card(title, line, toggle)).child(action_card(
            "Delete bot",
            "Removes its soul, memory, wakes and chat from This Mac. You can't undo it.",
            delete,
        ))
    }

    pub(crate) fn capture_menu(&mut self, menu: Menu, cx: &mut Context<Self>) {
        self.menu = Some(menu);
        cx.notify();
    }
}
