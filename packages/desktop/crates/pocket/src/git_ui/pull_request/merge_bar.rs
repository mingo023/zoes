use super::PrSide;
use super::hero::{code_chip, menu_item};
use super::{bar_line, card_busy, flipped};
use git::github::{Gate, Method, Pr, PrState, base_branch};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;

/// `from` turned `t` of the way to `to`, through RGB so the hue doesn't sweep.
fn mix(from: Token, to: Token, t: f32) -> Rgba {
    let (a, b) = (Rgba::from(Hsla::from(from)), Rgba::from(Hsla::from(to)));
    let l = |x: f32, y: f32| x + (y - x) * t;
    Rgba { r: l(a.r, b.r), g: l(a.g, b.g), b: l(a.b, b.b), a: l(a.a, b.a) }
}

fn switch(on: bool, flips: usize) -> AnyElement {
    let track = div().relative().w(px(36.)).h(px(22.)).flex_none().rounded(px(11.));
    flipped(track, "pr-delete-after-switch", flips, 180, move |d, t| {
        let at = if on { t } else { 1. - t };
        d.bg(mix(SEPARATOR_STRONG, INDIGO, at)).child(
            div().absolute().top(px(2.)).left(px(2. + 14. * at)).size(px(18.)).rounded_full().bg(WHITE).shadow(vec![ui::shadow(rgba(0x00000047), 1., 2.)]),
        )
    })
}

fn row_button(id: &'static str, label: &'static str, bg: Token, fg: Token) -> Stateful<Div> {
    div()
        .id(id)
        .flex_1()
        .h(px(36.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(11.))
        .bg(bg)
        .text_color(fg)
        .text_size(px(14.))
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .hover(|s| s.opacity(0.88))
        .active(|s| s.opacity(0.76))
        .child(label)
}

impl PrSide {
    /// The bar pinned under the PR: merge an open PR, mark a draft ready, or decide a merged one's worktree.
    pub(crate) fn merge_bar(&self, tree: &str, pr: &Pr, cx: &mut Context<Self>) -> Option<Div> {
        let bar = div().flex_none().pt(px(12.)).px(px(16.)).pb(px(14.)).bg(CARD).border_t_1().border_color(SEPARATOR);
        let busy = card_busy(self.busy.as_ref(), self.composing.as_deref(), tree);
        match pr.state {
            PrState::Merged if self.frame.deletable && !self.track.kept(tree) => {
                let (keep, delete) = (tree.to_string(), tree.to_string());
                let text = div()
                    .mb(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .text_size(px(13.))
                    .line_height(px(20.))
                    .text_color(TEXT_2)
                    .whitespace_nowrap()
                    .child("Merged into")
                    .child(code_chip(base_branch(&pr.base).to_string()))
                    .child(". Delete its worktree?");
                let row = div()
                    .flex()
                    .gap(px(8.))
                    .child(
                        row_button("pr-delete-tree", "Delete worktree", FAILED_BG, FAILED_TEXT)
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.delete_merged(&delete, cx))),
                    )
                    .child(row_button("pr-keep", "Keep", FILL_2, TEXT).font_weight(FontWeight::MEDIUM).on_click(cx.listener(
                        move |this, _: &ClickEvent, _, cx| {
                            this.track.keep(&keep);
                            cx.notify();
                        },
                    )));
                Some(bar.child(text).child(row))
            }
            PrState::Open if pr.draft => {
                let lead = match busy {
                    Some(_) => spinner("pr-readying", 14., ON_TEXT).into_any_element(),
                    None => icon("pull-request", 16., ON_TEXT).into_any_element(),
                };
                let button = div()
                    .id("pr-ready")
                    .w_full()
                    .h(px(44.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(7.))
                    .rounded(px(12.))
                    .bg(TEXT)
                    .text_color(ON_TEXT)
                    .text_size(px(15.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(lead)
                    .child(busy.unwrap_or("Ready for review"))
                    .when(busy.is_some(), |d| d.opacity(0.45))
                    .when(busy.is_none(), |d| {
                        d.cursor_pointer()
                            .hover(|s| s.opacity(0.88))
                            .active(|s| s.opacity(0.76))
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.mark_ready(cx)))
                    });
                Some(bar.child(button))
            }
            PrState::Open => {
                let line = busy.is_none().then(|| bar_line(pr)).flatten().map(|l| {
                    let glyph = match l.glyph {
                        Some(g) => icon(g, 14., l.tone).into_any_element(),
                        None => spinner("pr-bar-spin", 12., l.tone).into_any_element(),
                    };
                    div()
                        .h(px(16.))
                        .mb(px(8.))
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_size(px(13.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(l.tone)
                        .whitespace_nowrap()
                        .child(glyph)
                        .child(l.text)
                        .children(l.code.map(code_chip))
                });
                let ready = pr.gate() == Gate::Ready && busy.is_none() && !self.frame.observe_only;
                let after = self.frame.deletable.then(|| {
                    div()
                        .id("pr-delete-after")
                        .h(px(22.))
                        .mt(px(10.))
                        .flex()
                        .items_center()
                        .justify_between()
                        .cursor_pointer()
                        .text_size(px(13.))
                        .text_color(TEXT_2)
                        .child("Delete the worktree after merging")
                        .child(switch(self.track.delete_after, self.track.flips("delete-after")))
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.track.toggle_delete_after();
                            cx.notify();
                        }))
                });
                Some(bar.children(line).child(self.split(ready, busy, cx)).children(after))
            }
            _ => None,
        }
    }

    /// Merge with the chosen method, and the methods above it.
    fn split(&self, ready: bool, busy: Option<&'static str>, cx: &mut Context<Self>) -> Div {
        let method = self.track.method;
        let tint = |a: f32| Hsla::from(ON_TEXT).opacity(a);
        let lead = match busy {
            Some(_) => spinner("pr-merging", 14., ON_TEXT).into_any_element(),
            None => icon("merge", 16., ON_TEXT).into_any_element(),
        };
        let main = div()
            .id("pr-merge")
            .flex_1()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .rounded_l(px(12.))
            .text_size(px(15.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(lead)
            .child(busy.unwrap_or(method.label()))
            .when(ready, |d| {
                d.cursor_pointer()
                    .hover(move |s| s.bg(tint(0.12)))
                    .active(move |s| s.bg(tint(0.22)))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.merge_pr(cx)))
            });
        let chevron =
            div().id("pr-merge-methods").w(px(46.)).flex().items_center().justify_center().rounded_r(px(12.)).child(icon("chevron-up", 14., ON_TEXT)).when(
                ready,
                |d| {
                    d.cursor_pointer().hover(move |s| s.bg(tint(0.12))).active(move |s| s.bg(tint(0.22))).on_click(cx.listener(
                        |this, _: &ClickEvent, _, cx| {
                            this.merge_menu = !this.merge_menu;
                            cx.notify();
                        },
                    ))
                },
            );
        let menu = (ready && self.merge_menu).then(|| {
            let rows = [Method::Merge, Method::Squash, Method::Rebase].into_iter().enumerate().map(|(i, m)| {
                menu_item(("pr-method", i))
                    .child(div().w(px(16.)).flex_none().children((m == method).then(|| icon("check", 14., TEXT))))
                    .child(m.label())
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.track.method = m;
                        this.merge_menu = false;
                        cx.notify();
                    }))
            });
            let menu = ui::pop(div().id("pr-methods"))
                .min_w(px(232.))
                .p(px(4.))
                .flex()
                .flex_col()
                .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| this.shut_menus(cx)))
                .children(rows);
            div().absolute().right_0().bottom(px(52.)).child(deferred(ui::menu_in("pr-methods-in", menu)).with_priority(1))
        });
        div()
            .relative()
            .child(
                div()
                    .h(px(44.))
                    .flex()
                    .items_stretch()
                    .rounded(px(12.))
                    .bg(TEXT)
                    .text_color(ON_TEXT)
                    .when(!ready && busy.is_none(), |d| d.opacity(0.45))
                    .child(main)
                    .child(div().w(px(1.)).my(px(11.)).bg(tint(0.26)))
                    .child(chevron),
            )
            .children(menu)
    }
}

#[cfg(test)]
mod tests {
    use super::mix;
    use theme::{FAILED, SUCCESS};

    #[test]
    fn a_mix_starts_at_one_colour_and_ends_at_the_other() {
        let (a, b) = (gpui_kit::Rgba::from(gpui_kit::Hsla::from(SUCCESS)), gpui_kit::Rgba::from(gpui_kit::Hsla::from(FAILED)));
        assert_eq!(mix(SUCCESS, FAILED, 0.), a);
        assert_eq!(mix(SUCCESS, FAILED, 1.), b);
    }
}
