use super::{Triage, logic, now};
use crate::models::capitalised;
use crate::status::Status;
use crate::util::ago;
use git::triage::plain_title;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;

impl Triage {
    pub(super) fn row(&self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(item) = self.list.rows.get(ix) else { return div().into_any_element() };
        let on = self.open_url() == Some(&item.url);
        let (glyph, tone) = crate::git_ui::pull_requests::glyph(&logic::provisional(item));
        let (said, said_tone) = logic::said(item);
        // A review can be asked for on a PR whose checks fail, which is worth knowing before reading it.
        let failed = (item.asked && item.checks.failed > 0).then(|| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(3.))
                .text_color(FAILED_TEXT)
                .child(icon("circle-x", 12., FAILED_TEXT))
                .child(item.checks.failed.to_string())
        });
        let age = match self.side.sessions.get(&item.url).map(|s| s.status) {
            Some(Status::Working) => div().flex().items_center().gap(px(5.)).child(spinner(("triage-working", ix), 12., TEXT_3)).child("Working"),
            Some(Status::NeedsYou) => div().flex().items_center().gap(px(5.)).child(ui::dot(6., WAITING)).child("Needs you"),
            Some(Status::Done) => div().flex().items_center().gap(px(5.)).child(ui::dot(6., SUCCESS)).child("Answered"),
            _ => div().child(ago(item.updated as i64, now() as i64)),
        };
        let title = div()
            .flex_1()
            .min_w_0()
            .line_clamp(2)
            .text_ellipsis()
            .text_size(px(13.))
            .line_height(px(18.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(TEXT)
            .child(capitalised(plain_title(&item.title)));
        let first =
            div().flex().items_start().gap(px(10.)).child(title).child(div().flex_none().text_size(px(12.)).line_height(px(18.)).text_color(TEXT_3).child(age));
        let second = div()
            .mt(px(2.))
            .flex()
            .items_center()
            .gap(px(8.))
            .text_size(px(12.))
            .line_height(px(17.))
            .text_color(TEXT_3)
            .whitespace_nowrap()
            .child(div().flex_none().text_color(said_tone).child(said))
            .children(failed)
            .child(div().ml_auto().min_w_0().truncate().child(item.repo_name().to_string()))
            .child(div().flex_none().child(format!("#{}", item.number)));
        let row = div()
            .id(("triage-row", ix))
            .min_h(px(56.))
            .px(px(10.))
            .py(px(9.))
            .flex()
            .gap(px(9.))
            .rounded(px(9.))
            .cursor_pointer()
            .when(on, |d| d.bg(ACCENT_TINT))
            .when(!on, |d| d.hover(|s| s.bg(FILL_1)))
            .active(|s| s.bg(FILL_3))
            .child(div().h(px(18.)).flex().flex_none().items_center().child(icon(glyph, 14., tone)))
            .child(div().flex_1().min_w_0().child(first).child(second))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.reading = true;
                this.open_row(ix, window, cx);
            }));
        let last = (ix + 1 == self.list.rows.len()).then(|| {
            let more = self.list.capped().then(|| {
                div().px(px(10.)).py(px(8.)).text_size(px(12.)).text_color(TEXT_3).child("GitHub has more. Search or filter to narrow it down there.")
            });
            div().pb(px(10.)).children(more)
        });
        div().px(px(6.)).pb(px(1.)).child(row).children(last).into_any_element()
    }
}
