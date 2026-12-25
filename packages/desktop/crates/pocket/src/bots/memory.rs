use super::fold::Fold;
use super::logic::{Origin, origin};
use super::page::small;
use super::panel::{bare_box, boxed, group};
use crate::automations::logic::stamp;
use crate::desktop::Desktop;
use crate::util::now_ms;
use agents::bots::{Bot, MemoryLine, Verb};
use chrono::Local;
use gpui_kit::component::input::{Input, Textarea};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;

impl Desktop {
    /// Asks for what the bot on screen remembers, which pocketd reads from its files.
    pub(super) fn ask_memory(&self) {
        if let Some(bot) = self.bot_shown() {
            self.outbox.bot(&bot.id, Verb::Memory {});
        }
    }

    pub(super) fn bot_memory_page(&mut self, bot: &Bot, cx: &mut Context<Self>) -> AnyElement {
        let Some(memory) = self.bots.memory.get(&bot.id).cloned() else {
            return div().py(px(20.)).text_center().text_size(px(12.5)).text_color(TEXT_3).child(i18n::t("Reading…")).into_any_element();
        };
        let soul = self.soul_group(bot, &memory.soul, cx);
        let mut rows: Vec<AnyElement> = memory.lines.iter().enumerate().map(|(i, l)| self.memory_row(i, l, bot, cx)).collect();
        let field = Input::new(&self.bots.fields.remember).appearance(false).p_0().text_size(px(13.));
        rows.push(
            div()
                .h(px(40.))
                .px(px(12.))
                .flex()
                .items_center()
                .gap(px(10.))
                .child(icon("plus", 15., TEXT_3))
                .child(div().flex_1().child(field))
                .into_any_element(),
        );
        let hint = i18n::tf("{} adds to this as you work together.", &[&bot.name]);
        div().flex().flex_col().gap(px(16.)).child(soul).child(group("Memory", None, boxed(rows), Some(hint))).into_any_element()
    }

    fn soul_group(&self, bot: &Bot, soul: &str, cx: &mut Context<Self>) -> Div {
        let hint = i18n::tf("Who {} is and how it works. Every thread starts by reading it.", &[&bot.name]);
        if self.bots.editing_soul {
            let id = bot.id.clone();
            let cancel = small("soul-cancel", ui::Variant::Ghost, i18n::t("Cancel")).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.bots.editing_soul = false;
                cx.notify();
            }));
            let save = small("soul-save", ui::Variant::Primary, i18n::t("Save")).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                let text = this.bots.fields.soul.read(cx).value().to_string();
                if this.ask_bot(&id, Verb::Soul { text: text.clone() }, cx) {
                    this.bots.memory.entry(id.clone()).or_default().soul = text;
                    this.bots.editing_soul = false;
                    cx.notify();
                }
            }));
            let end = div().flex().gap(px(4.)).child(cancel).child(save).into_any_element();
            let field = Textarea::new(&self.bots.fields.soul).appearance(false).text_size(px(13.)).line_height(px(20.));
            let body = bare_box().border_1().border_color(ACCENT_RING).px(px(6.)).py(px(6.)).child(field);
            return group("Soul", Some(end), body, Some(hint));
        }
        let text = soul.to_string();
        let edit = small("soul-edit", ui::Variant::Ghost, i18n::t("Edit"))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.bots.fields.soul.update(cx, |s, cx| {
                    s.set_value(text.clone(), window, cx);
                    s.focus(window, cx);
                });
                this.bots.editing_soul = true;
                cx.notify();
            }))
            .into_any_element();
        let nothing = soul.trim().is_empty();
        let said = if nothing { i18n::t("Nothing yet. Say who it is and how it should work.").to_string() } else { soul.trim().to_string() };
        let fold = Fold { id: format!("soul-{}", bot.id), text: &said, cols: 48, line: 20., ink: TEXT_2 };
        let body =
            bare_box().px(px(14.)).py(px(12.)).text_size(px(13.)).line_height(px(20.)).text_color(if nothing { TEXT_3 } else { TEXT_BODY }).child(self.folded(
                fold,
                said.clone(),
                cx,
            ));
        group("Soul", Some(edit), body, Some(hint))
    }

    fn memory_row(&self, i: usize, line: &MemoryLine, bot: &Bot, cx: &mut Context<Self>) -> AnyElement {
        let thread = self.agents.bots.thread_of(&line.agent_id).and_then(|t| self.thread_now(&t.id)).map(|t| t.title());
        let who = match origin(line, thread) {
            Origin::You => i18n::t("You said this").to_string(),
            Origin::Thread(title) => i18n::tf("From “{}”", &[&title]),
            Origin::Bot => i18n::tf("{} noted this", &[&bot.name]),
            Origin::File => i18n::t("Written in its file").to_string(),
        };
        let when = stamp(line.at, now_ms(), &Local);
        let from = if when.is_empty() { who } else { format!("{who}, {when}") };
        let (id, line_id) = (bot.id.clone(), line.id.clone());
        let forget = ui::icon_button_sized(("memory-forget", i), "x", 24., TEXT_3)
            .invisible()
            .group_hover("memory-row", |s| s.visible())
            .tooltip(|window, cx| Tooltip::new(i18n::t("Forget")).build(window, cx))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                if this.ask_bot(&id, Verb::Remember { line_id: line_id.clone(), text: String::new() }, cx)
                    && let Some(memory) = this.bots.memory.get_mut(&id)
                {
                    memory.lines.retain(|l| l.id != line_id);
                    cx.notify();
                }
            }));
        div()
            .group("memory-row")
            .pl(px(12.))
            .pr(px(6.))
            .py(px(9.))
            .flex()
            .items_start()
            .gap(px(8.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(div().text_size(px(13.)).line_height(px(18.)).text_color(TEXT_BODY).child(line.text.clone()))
                    .child(div().truncate().text_size(px(11.5)).text_color(TEXT_4).child(from)),
            )
            .when(!line.id.is_empty(), |d| d.child(forget))
            .into_any_element()
    }

    pub(super) fn remember(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(bot) = self.bot_shown().map(|b| b.id.clone()) else { return };
        let text = self.bots.fields.remember.read(cx).value().trim().to_string();
        if !text.is_empty() && self.ask_bot(&bot, Verb::Remember { line_id: String::new(), text }, cx) {
            self.bots.fields.remember.update(cx, |s, cx| s.set_value("", window, cx));
            self.ask_memory();
        }
    }
}
