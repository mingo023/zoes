use super::hero::check_glyph;
use super::hero::{summary_outcome, vd};
use super::merge_bar::row_button;
use super::{Branch, Page, PrEvent, PrSide, card_busy, checks_summary, fix_action, merge_head, plural};
use crate::util::{ago, now_ms};
use git::github::{Gate, Outcome, Pr, PrState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;

/// How wide what a PR says runs before its lines get too long to read.
pub(super) const READABLE: f32 = 800.;

impl PrSide {
    pub(super) fn pr_page(&self, page: &Page, tree: &str, pr: &Pr, repo: &Branch, cx: &mut Context<Self>) -> Div {
        let body = if page.loading {
            div()
                .mt(px(16.))
                .flex()
                .items_center()
                .gap(px(8.))
                .text_size(px(12.5))
                .text_color(TEXT_3)
                .child(spinner("pr-page-loading", 14., TEXT_3))
                .child("Loading…")
        } else if page.failed {
            let retry = row_button("pr-page-retry", "Try again", FILL_2, TEXT).on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.refresh_pr(cx)));
            let said = div().text_size(px(13.)).text_color(TEXT_2).child("Couldn't read this pull request from GitHub.");
            div().mt(px(16.)).flex().flex_wrap().items_center().gap(px(12.)).text_size(px(13.)).child(said).child(retry)
        } else {
            self.description_text(pr, cx).mt(px(16.))
        };
        let props = div().mt(px(18.)).mx(px(-8.)).pt(px(8.)).border_t_1().border_color(SEPARATOR).flex().flex_col();
        div()
            .w_full()
            .max_w(px(READABLE))
            .mx_auto()
            .flex()
            .flex_col()
            .child(div().text_size(px(15.5)).line_height(px(20.)).font_weight(FontWeight::SEMIBOLD).text_color(TEXT).child(pr.title.clone()))
            .child(self.page_byline(page, pr))
            .child(self.page_summary(page, pr, cx))
            .children((self.track.checks_open && !pr.runs.is_empty()).then(|| self.checks_list(pr, cx)))
            .children(self.page_acts(page, tree, pr, cx))
            .child(body)
            .child(self.facts(props, pr, repo, cx))
    }

    fn page_byline(&self, page: &Page, pr: &Pr) -> Div {
        div()
            .mt(px(10.))
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(8.))
            .text_size(px(13.))
            .line_height(px(18.))
            .text_color(TEXT_3)
            .whitespace_nowrap()
            .child(self.face(&pr.author, 20.))
            .child(div().min_w_0().truncate().font_weight(FontWeight::MEDIUM).text_color(TEXT_BODY).child(pr.author.clone()))
            .child(vd())
            .child(div().min_w_0().truncate().child(format!("{} #{}", page.repo, pr.number)))
            .child(vd())
            .child(div().flex_none().child(ago(pr.opened as i64, now_ms())))
            .child(
                div()
                    .ml_auto()
                    .flex()
                    .flex_none()
                    .gap(px(6.))
                    .child(div().text_color(SUCCESS_TEXT).child(format!("+{}", pr.additions)))
                    .child(div().text_color(FAILED_TEXT).child(format!("−{}", pr.deletions))),
            )
    }

    fn page_summary(&self, page: &Page, pr: &Pr, cx: &mut Context<Self>) -> Div {
        let part = |id: &'static str| {
            div()
                .id(id)
                .h(px(28.))
                .mx(px(-6.))
                .px(px(6.))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(6.))
                .rounded(px(7.))
                .cursor_pointer()
                .hover(|s| s.bg(FILL_2))
                .active(|s| s.bg(FILL_3))
        };
        let status = page.standing.as_ref().map(|(text, tone)| {
            let (glyph, color) = crate::git_ui::pull_requests::glyph(pr);
            div().flex().flex_none().items_center().gap(px(6.)).text_color(*tone).child(icon(glyph, 14., color)).child(text.clone())
        });
        let checks = match summary_outcome(pr) {
            Some(outcome) => part("pr-page-checks")
                .when(outcome == Outcome::Failed, |d| d.text_color(FAILED_TEXT))
                .child(check_glyph("pr-page-checks-spin", outcome))
                .child(checks_summary(pr))
                .child(icon(if self.track.checks_open { "chevron-up" } else { "chevron-down" }, 12., TEXT_3))
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.track.toggle_checks();
                    cx.notify();
                }))
                .into_any_element(),
            None if page.loading || page.failed => div().into_any_element(),
            None => div().child("No checks").into_any_element(),
        };
        let open = pr.unresolved().count();
        let comments = (open > 0).then(|| {
            part("pr-page-comments")
                .child(icon("comment", 13., TEXT_2))
                .child(plural(open, "open comment"))
                .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(PrEvent::ShowConversation)))
        });
        div()
            .mt(px(10.))
            .min_h(px(28.))
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(px(16.))
            .gap_y(px(4.))
            .text_size(px(12.5))
            .text_color(TEXT_2)
            .children(status)
            .child(checks)
            .children(comments)
    }

    fn page_acts(&self, page: &Page, tree: &str, pr: &Pr, cx: &mut Context<Self>) -> Option<Div> {
        let bar = div().mt(px(12.)).flex().flex_wrap().items_center().gap(px(8.)).text_size(px(13.));
        if page.loading || page.failed || pr.state != PrState::Open {
            return None;
        }
        let busy = card_busy(self.busy.as_ref(), None, tree);
        if let Some(text) = busy {
            let button = row_button("pr-page-busy", text, TEXT, ON_TEXT).gap(px(7.)).opacity(0.45).cursor_default();
            return Some(bar.child(button.child(spinner("pr-page-busy-spin", 14., ON_TEXT))));
        }
        if pr.draft {
            let ready = row_button("pr-ready", "Ready for review", TEXT, ON_TEXT).on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.mark_ready(cx)));
            return page.mine.then(|| bar.child(ready));
        }
        let review = page.asked.then(|| {
            let approve = row_button("pr-approve", "Approve", TEXT, ON_TEXT).on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(PrEvent::Approve)));
            let changes = row_button("pr-request-changes", "Request changes", FILL_2, TEXT)
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.ask_changes(window, cx)));
            [approve, changes]
        });
        let action = fix_action(pr, self.track.fixing(tree, pr).as_ref(), self.frame.observe_only || !page.mine);
        let ready = pr.gate() == Gate::Ready;
        let held = (!ready).then(|| {
            let (_, title, _, why) = merge_head(pr);
            format!("{title}: {why}")
        });
        let merge = (page.mine || ready).then(|| self.split(ready, None, held, action.count() == 0 && !page.asked, cx));
        let fix = self.fix_button(action, cx);
        (review.is_some() || merge.is_some() || fix.is_some()).then(|| bar.children(review.into_iter().flatten()).children(fix).children(merge))
    }
}
