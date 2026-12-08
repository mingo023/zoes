use super::PANEL_PANE;
use super::card::face;
use super::room::{PEEK_LIST, WIDE};
use crate::desktop::Desktop;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::time::Duration;
use store::prefs::panels::Side;
use theme::*;
use workspace::Doc;

/// How long a preview takes to slide in or out, as the design's cubic-bezier(.32, .72, 0, 1).
const SLIDE: Duration = Duration::from_millis(380);

/// A file the Files or Changes panel shows inside itself, beside or over its list.
pub(crate) struct Peek {
    pub(crate) doc: Doc,
    /// The worktree it is from; another worktree's panel shows its list.
    tree: String,
    /// Bumped each time it opens, so it slides in again.
    opens: usize,
    /// Sliding out; it goes once the slide ends.
    pub(crate) closing: bool,
}

/// Where a preview sits in a panel `width` wide: beside a 260px list from 620px, else over the list.
pub(crate) fn beside(width: f32) -> bool {
    width >= WIDE
}

/// A preview's place for each phase `t` of its slide in, from off its left edge to where it rests; reversed to slide out.
fn slid(t: f32, closing: bool) -> f32 {
    let t = ui::ease::cubic_bezier(0.32, 0.72, 0., 1.)(t);
    if closing { t } else { 1. - t }
}

impl Desktop {
    /// Opens `doc` inside the panel `side`, which asks for room for it.
    pub(crate) fn peek(&mut self, side: Side, doc: Doc, cx: &mut Context<Self>) {
        let Some(tree) = self.place(cx) else { return };
        let l = &mut self.launcher;
        let opens = match l.peeks.get(&side) {
            Some(p) if !p.closing => p.opens,
            Some(p) => p.opens + 1,
            None => l.opens + 1,
        };
        l.opens = l.opens.max(opens);
        l.peeks.insert(side, Peek { doc: doc.clone(), tree, opens, closing: false });
        self.show_doc(PANEL_PANE, doc, cx);
        self.change_panels(cx, |_, _| {});
    }

    /// Slides the preview in `side` out, and gives back the room it asked for.
    pub(crate) fn close_peek(&mut self, side: Side, cx: &mut Context<Self>) {
        let Some(p) = self.launcher.peeks.get_mut(&side).filter(|p| !p.closing) else { return };
        p.closing = true;
        let opens = p.opens;
        self.change_panels(cx, |_, _| {});
        let wait = if cx.reduce_motion() { Duration::ZERO } else { SLIDE };
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            this.update(cx, |d, cx| {
                if d.launcher.peeks.get(&side).is_some_and(|p| p.closing && p.opens == opens) {
                    d.launcher.peeks.remove(&side);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// `list`, the Files or Changes panel's own body, with the file it previews beside it or over it.
    pub(crate) fn peek_body(&mut self, side: Side, list: AnyElement, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let tree = self.place(cx);
        self.launcher.peeks.retain(|_, p| Some(&p.tree) == tree.as_ref());
        let Some((opens, closing)) = self.launcher.peeks.get(&side).map(|p| (p.opens, p.closing)) else { return list };
        let wide = beside(width);
        let view = match side {
            Side::Files => self.file_view(PANEL_PANE, cx).into_any_element(),
            _ => self.diff_view(PANEL_PANE, cx),
        };
        let detail =
            div().flex().flex_col().overflow_hidden().child(self.peek_head(side, wide, cx)).child(div().flex_1().min_h_0().flex().flex_col().child(view));
        let reduce = cx.reduce_motion();
        let key = (if closing { "peek-out" } else { "peek-in" }, opens);
        let slide = |d: Div, travel: f32| -> AnyElement {
            if reduce {
                return if closing { div().into_any_element() } else { d.into_any_element() };
            }
            d.with_animation(key, Animation::new(SLIDE), move |d, t| d.left(px(-travel * slid(t, closing)))).into_any_element()
        };
        if wide {
            let well = detail.absolute().top_0().bottom(px(8.)).left(px(8.)).right(px(PEEK_LIST)).rounded(px(10.)).bg(SURFACE_SUNKEN);
            let well = slide(well, width - PEEK_LIST);
            return div()
                .relative()
                .flex_1()
                .min_h_0()
                .flex()
                .overflow_hidden()
                .child(div().flex_1())
                .child(div().w(px(PEEK_LIST)).flex_none().flex().flex_col().child(list))
                .child(well)
                .into_any_element();
        }
        let fill = self.launcher.fill;
        let over = detail.occlude().absolute().top_0().bottom_0().w(px(width)).bg(fill).shadow(vec![ui::shadow(rgba(0x00000047), 0., 32.)]);
        let under = div().relative().flex_1().min_h_0().flex().flex_col().child(list);
        let under = if reduce {
            under.when(!closing, |d| d.opacity(0.)).into_any_element()
        } else {
            under
                .with_animation((if closing { "peek-list-in" } else { "peek-list-out" }, opens), Animation::new(SLIDE), move |d, t| {
                    let shown = 1. - slid(t, closing);
                    d.opacity(1. - shown).left(px(width * 0.22 * shown))
                })
                .into_any_element()
        };
        div().relative().flex_1().min_h_0().flex().flex_col().overflow_hidden().child(under).child(slide(over, width)).into_any_element()
    }

    /// The preview's head: the file, and a way back to the list.
    fn peek_head(&self, side: Side, wide: bool, cx: &mut Context<Self>) -> Div {
        let name = self.launcher.peeks.get(&side).map(|p| doc_name(&p.doc)).unwrap_or_default();
        let back: AnyElement = if wide {
            div()
                .id("peek-close")
                .size(px(20.))
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .rounded(px(5.))
                .hover(|s| s.bg(FILL_2))
                .child(icon("x", 12., TEXT_3))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.close_peek(side, cx)))
                .into_any_element()
        } else {
            div()
                .id("peek-back")
                .h(px(28.))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(2.))
                .pl(px(8.))
                .pr(px(4.))
                .rounded(px(7.))
                .text_color(TEXT_2)
                .font_weight(FontWeight::MEDIUM)
                .hover(|s| s.bg(FILL_2).text_color(TEXT))
                .active(|s| s.bg(FILL_3))
                .child(face(side).0)
                .child(icon("chevron-right", 15., TEXT_2))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.close_peek(side, cx)))
                .into_any_element()
        };
        div()
            .h(px(38.))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.))
            .pl(px(12.))
            .pr(px(if wide { 6. } else { 4. }))
            .text_size(px(13.))
            .child(icon("file", 13., TEXT_3))
            .child(div().min_w_0().truncate().font_weight(FontWeight::MEDIUM).child(name))
            .child(div().flex_1())
            .child(back)
    }
}

fn doc_name(doc: &Doc) -> String {
    let path = match doc {
        Doc::File(p) | Doc::Diff(p) | Doc::CommitFile { path: p, .. } | Doc::PrFile { path: p, .. } | Doc::CompareFile { path: p, .. } => p.as_str(),
        Doc::Commit(sha) => sha.as_str(),
    };
    crate::util::basename(path)
}

#[cfg(test)]
mod tests {
    use super::{beside, slid};

    #[test]
    fn a_preview_sits_beside_the_list_from_620_and_over_it_below() {
        assert!(beside(620.) && beside(900.));
        assert!(!beside(619.) && !beside(340.));
    }

    #[test]
    fn a_preview_slides_in_from_off_its_edge_and_out_the_way_it_came() {
        assert_eq!([slid(0., false), slid(1., false)], [1., 0.]);
        assert_eq!([slid(0., true), slid(1., true)], [0., 1.]);
        assert!(slid(0.3, false) < 0.5, "it covers most of the way early, as the design's curve does");
    }
}
