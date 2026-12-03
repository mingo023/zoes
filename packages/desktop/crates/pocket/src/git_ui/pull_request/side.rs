use super::hero::wide_button;
use super::{Branch, NoPr, PrEvent, PrSide, PrView, SLIDE, commits, flipped};
use crate::desktop::chrome::empty;
use git::github::base_branch;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::*;
use std::time::{Duration, Instant};
use theme::*;

pub(super) fn icon_button(id: impl Into<ElementId>, glyph: impl IntoElement) -> Stateful<Div> {
    div()
        .id(id)
        .size(px(28.))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded(px(8.))
        .cursor_pointer()
        .hover(|s| s.bg(FILL_2))
        .active(|s| s.bg(FILL_3))
        .child(glyph)
}

pub(super) fn view_top() -> Div {
    div().h(px(40.)).flex_none().pl(px(16.)).pr(px(8.)).flex().items_center().gap(px(2.)).text_size(px(12.5)).font_weight(FontWeight::SEMIBOLD).text_color(TEXT)
}

/// A placeholder bar of the loading skeleton.
fn bone(w: Length, h: f32) -> Div {
    div().w(w).h(px(h)).flex_none().rounded(px(6.)).bg(FILL_2)
}

/// The PR's shape while it loads: its title, byline, properties and description, breathing.
fn skeleton() -> AnyElement {
    let row = |label: f32, gap: f32, value: f32| {
        div()
            .h(px(38.))
            .flex()
            .items_center()
            .gap(px(8.))
            .child(bone(px(16.).into(), 16.).rounded(px(5.)))
            .child(bone(px(label).into(), 12.))
            .child(bone(px(value).into(), 12.).ml(px(gap)))
    };
    let tiles = div()
        .mt(px(16.))
        .flex()
        .gap(px(6.))
        .child(bone(relative(1.).into(), 104.).flex_1().rounded(px(10.)))
        .child(bone(relative(1.).into(), 104.).flex_1().rounded(px(10.)));
    div()
        .flex()
        .flex_col()
        .child(bone(relative(0.94).into(), 18.).mt(px(8.)))
        .child(bone(relative(0.58).into(), 18.).mt(px(10.)))
        .child(div().mt(px(16.)).flex().items_center().gap(px(8.)).child(bone(px(22.).into(), 22.).rounded_full()).child(bone(px(180.).into(), 12.)))
        .child(
            div()
                .mt(px(14.))
                .child(row(52., 36., 118.))
                .child(row(60., 28., 150.))
                .child(row(56., 32., 170.))
                .child(row(70., 18., 140.))
                .child(row(50., 38., 96.))
                .child(row(54., 34., 160.)),
        )
        .child(
            div()
                .mt(px(10.))
                .pt(px(18.))
                .border_t_1()
                .border_color(SEPARATOR)
                .child(bone(px(90.).into(), 14.))
                .child(bone(relative(1.).into(), 11.).mt(px(14.)))
                .child(bone(relative(0.92).into(), 11.).mt(px(9.)))
                .child(bone(relative(0.7).into(), 11.).mt(px(9.)))
                .child(tiles),
        )
        .with_animation("pr-skeleton", Animation::new(Duration::from_millis(1400)).repeat().with_easing(ease_in_out), |d, t| {
            d.opacity(1. - 0.45 * (1. - (2. * t - 1.).abs()))
        })
        .into_any_element()
}

fn empty_state(glyph: &str, title: impl Into<SharedString>) -> Div {
    div()
        .pt(px(44.))
        .pb(px(24.))
        .px(px(4.))
        .flex()
        .flex_col()
        .items_center()
        .text_center()
        .child(div().size(px(40.)).mb(px(14.)).flex().items_center().justify_center().rounded_full().bg(FILL_2).child(icon(glyph, 16., TEXT_2)))
        .child(div().text_size(px(12.5)).line_height(px(17.)).font_weight(FontWeight::SEMIBOLD).text_color(TEXT).child(title.into()))
}

impl PrSide {
    /// The worktree's pull request: the composer while one is written, else the PR with its Conversation beside it, else how to open one.
    fn pr_side(&self, cx: &mut Context<Self>) -> Div {
        let panel = div().flex_1().min_h_0().flex().flex_col();
        let Some(repo) = self.frame.branch.clone() else {
            return panel.child(empty("Not a git repository."));
        };
        if let Some(composer) = self.pr_composer(&repo, cx) {
            return panel.child(self.pr_head(cx)).child(div().id("pr-side").flex_1().min_h_0().overflow_y_scroll().child(composer));
        }
        let Some((tree, pr)) = self.shown_pr() else {
            return panel.child(self.pr_head(cx)).child(div().id("pr-side").flex_1().min_h_0().overflow_y_scroll().px(px(16.)).child(self.no_pr(&repo, cx)));
        };
        let (view, flips) = (self.track.view, self.track.flips("view"));
        let sliding = self.track.sliding(Instant::now());
        let to_conversation = view == PrView::Conversation;
        // How far toward the Conversation the views have slid, as `t` runs from the last view to this one.
        let toward_conversation = move |t: f32| if to_conversation { t } else { 1. - t };
        let pane = || div().absolute().top_0().bottom_0().w_full().flex().flex_col();
        let main = (!to_conversation || sliding).then(|| {
            let content = pane()
                .child(self.pr_head(cx))
                .child(
                    div()
                        .id("pr-main")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .track_scroll(&self.main_scroll)
                        .px(px(16.))
                        .pt(px(2.))
                        .pb(px(24.))
                        .child(self.pr_main(tree, pr, &repo, cx)),
                )
                .children(self.merge_bar(tree, pr, cx));
            flipped(content, "pr-slide-main", flips, SLIDE.as_millis() as u64, move |d, t| d.left(relative(-toward_conversation(t))))
        });
        let conversation = (to_conversation || sliding).then(|| {
            flipped(pane().child(self.pr_conversation(tree, pr, cx)), "pr-slide-conversation", flips, SLIDE.as_millis() as u64, move |d, t| {
                d.left(relative(1. - toward_conversation(t)))
            })
        });
        panel.child(div().relative().flex_1().min_h_0().overflow_hidden().children(main).children(conversation))
    }

    fn pr_head(&self, cx: &mut Context<Self>) -> Div {
        let glyph = icon("reload", 14., TEXT_2);
        let glyph = if self.frame.asking {
            glyph
                .with_animation("pr-refreshing", Animation::new(Duration::from_millis(800)).repeat(), |i, t| {
                    i.with_transformation(Transformation::rotate(radians(std::f32::consts::TAU * t)))
                })
                .into_any_element()
        } else {
            glyph.into_any_element()
        };
        let refresh = icon_button("pr-refresh", glyph)
            .tooltip(|window, cx| Tooltip::new("Refresh").build(window, cx))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.refresh_pr(cx)));
        let open = self.shown_pr().map(|(_, pr)| {
            let url = pr.url.clone();
            icon_button("pr-open", icon("external", 14., TEXT_2))
                .tooltip(|window, cx| Tooltip::new("Open on GitHub").build(window, cx))
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.open_pr(url.clone(), window, cx)))
        });
        view_top().child(div().flex_1().child("Pull request")).child(refresh).children(open)
    }

    /// Why the worktree has no PR to show, with Create pull request when it can have one.
    fn no_pr(&self, repo: &Branch, cx: &mut Context<Self>) -> AnyElement {
        match self.frame.offer {
            Some(NoPr::Create) => {
                let base = repo.base.as_deref().map(base_branch).unwrap_or_default();
                let create = wide_button("pr-side-create", "Create pull request")
                    .flex_1()
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.open_pr_composer(window, cx)));
                let changes = wide_button("pr-side-changes", "Go to Changes")
                    .flex_1()
                    .bg(FILL_2)
                    .text_color(TEXT)
                    .font_weight(FontWeight::MEDIUM)
                    .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(PrEvent::ShowChanges)));
                empty_state("pull-request", "No pull request yet")
                    .child(
                        div()
                            .mt(px(8.))
                            .max_w_full()
                            .truncate()
                            .font_family(MONO)
                            .text_size(px(12.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(TEXT)
                            .child(format!("{} → {base}", repo.name)),
                    )
                    .child(div().mt(px(4.)).text_size(px(12.5)).line_height(px(17.)).text_color(TEXT_2).child(format!("{} ahead", commits(repo.ahead))))
                    .child(div().w_full().mt(px(14.)).flex().gap(px(8.)).child(create).child(changes))
                    .into_any_element()
            }
            Some(NoPr::Hint(hint)) => empty_state("terminal", hint).into_any_element(),
            None if self.frame.asking => skeleton(),
            None => empty_state("pull-request", "No pull request").into_any_element(),
        }
    }
}

impl Render for PrSide {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let side = self.pr_side(cx);
        side.children(self.lightbox_view(window, cx))
    }
}
