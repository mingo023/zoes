use crate::design::Saves;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::*;
use theme::contrast::{over, ratio};
use theme::*;

/// An element picked on a page, as tall as a file card beside it: its number and what it is over what it says.
#[derive(IntoElement)]
pub(crate) struct ElementCard {
    id: ElementId,
    number: String,
    host: String,
    title: String,
    of: Option<web::Element>,
    tip: bool,
}

/// The card of a pick, headed by its page's host, or by what it is when picked in a design; `tip` is what its hover shows.
pub(crate) fn element_card(id: impl Into<ElementId>, number: &str, host: &str, title: &str, tip: Option<web::Element>) -> ElementCard {
    ElementCard { id: id.into(), number: number.into(), host: host.into(), title: title.into(), tip: tip.is_some(), of: tip }
}

impl ElementCard {
    /// The card of an element a prompt sent, read back from it as `of`.
    pub(crate) fn sent(id: impl Into<ElementId>, number: &str, host: &str, title: &str, of: Option<web::Element>) -> Self {
        Self { tip: false, ..element_card(id, number, host, title, of) }
    }
}

impl RenderOnce for ElementCard {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let chip = self.of.as_ref().and_then(|e| Saves::chip(cx.try_global::<Saves>(), e));
        let design = chip.is_some() || self.host == crate::design::chip::HOST;
        let (head, title) = chip.map_or((self.host, self.title), |(kind, title)| (kind.to_string(), title));
        card(self.id, self.number, head, title, design, self.of.filter(|_| self.tip))
    }
}

/// The number's colour: a mention's, or plain text where that would be too faint on the card.
fn number_ink(paint: impl Fn(Token) -> u32) -> Token {
    if ratio(paint(MENTION), over(paint(FILL_1), paint(SURFACE_SOLID))) >= 4.5 { MENTION } else { TEXT }
}

fn card(id: ElementId, number: String, head: String, title: String, design: bool, tip: Option<web::Element>) -> Stateful<Div> {
    let glyph = div().size(px(34.)).flex_none().flex().items_center().justify_center().rounded(px(8.)).bg(FILL_2).child(icon(
        if design { "pen-tool" } else { "globe" },
        16.,
        TEXT_2,
    ));
    let top = div()
        .flex()
        .gap(px(5.))
        .text_size(px(13.))
        .line_height(px(17.))
        .font_weight(FontWeight::MEDIUM)
        .child(div().flex_none().text_color(number_ink(Token::rgba)).child(number))
        .child(div().min_w_0().truncate().text_color(TEXT).child(head));
    let words = div()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(1.))
        .child(top)
        .child(div().truncate().text_size(px(11.5)).line_height(px(15.)).text_color(TEXT_3).child(title));
    let card = div()
        .id(id)
        .h(px(56.))
        .max_w(px(240.))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(10.))
        .pl(px(10.))
        .pr(px(14.))
        .rounded(px(10.))
        .bg(FILL_1)
        .border_1()
        .border_color(hairline(0.10))
        .child(glyph)
        .child(words);
    match tip {
        Some(e) => card.tooltip(move |window, cx| {
            let e = e.clone();
            Tooltip::element(move |_, _| preview(&e)).build(window, cx)
        }),
        None => card,
    }
}

/// A chip's hover: the element's name, selector and size over the start of its HTML, each on one line.
fn preview(e: &web::Element) -> Div {
    let html: String = e.html.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(200).collect();
    let head = div()
        .flex()
        .items_center()
        .gap(px(6.))
        .child(div().flex_none().font_weight(FontWeight::SEMIBOLD).text_color(TEXT).child(e.name.clone()))
        .child(div().flex_1().min_w_0().truncate().text_color(TEXT_3).child(e.selector.clone()))
        .child(div().flex_none().pl(px(6.)).text_color(TEXT_3).child(format!("{} × {}", e.width, e.height)));
    div()
        .w(px(360.))
        .py(px(4.))
        .flex()
        .flex_col()
        .gap(px(6.))
        .text_size(px(12.))
        .child(head)
        .child(div().truncate().font_family(MONO).text_size(px(11.5)).text_color(TEXT_2).child(html))
}

#[cfg(test)]
mod tests {
    use super::number_ink;
    use theme::{MENTION, TEXT};

    #[test]
    fn a_picks_number_is_a_mention_only_where_it_reads() {
        assert_eq!(number_ink(|t| t.resolve(true)), MENTION);
        assert_eq!(number_ink(|t| t.resolve(false)), TEXT);
    }
}
