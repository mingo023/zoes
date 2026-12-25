//! What the user wrote, as they typed it: only its addresses, `code` and `>` lines are drawn.

use super::links::lead;
use crate::chat::selectable::selectable;
use chat::rich::{Style, link_target, spans};
use chat::{Code, marks_outside_code};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::ops::Range;
use theme::*;

/// The room an address's icon is painted in.
const SLOT: &str = "\u{2003}\u{2009}";
const ICON: f32 = 13.;

/// The lines of a message that are quoted, or are not, up to where that changes.
#[derive(Debug, PartialEq)]
struct Run {
    quoted: bool,
    text: String,
}

fn runs(text: &str) -> Vec<Run> {
    let blocks: Vec<Range<usize>> = marks_outside_code(text).1.into_iter().filter(|c| matches!(c, Code::Block { .. })).map(|c| c.range()).collect();
    let mut runs: Vec<Run> = Vec::new();
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let body = line.trim_end_matches('\n');
        let quote = body.strip_prefix('>').filter(|_| !blocks.iter().any(|b| b.contains(&at)));
        at += line.len();
        let (quoted, body) = (quote.is_some(), quote.map_or(body, |q| q.strip_prefix(' ').unwrap_or(q)));
        match runs.last_mut().filter(|r| r.quoted == quoted) {
            Some(run) => run.text.extend(["\n", body]),
            None => runs.push(Run { quoted, text: body.to_string() }),
        }
    }
    // The room around a quote stands for the empty lines beside it.
    if runs.len() > 1 {
        runs.iter_mut().for_each(|r| r.text = r.text.trim_matches('\n').to_string());
        runs.retain(|r| !r.text.is_empty());
    }
    runs
}

/// A run as shown, with room for each address's icon.
#[derive(Default)]
struct Shown {
    text: String,
    /// Where each link shows, and where it goes.
    links: Vec<(Range<usize>, String)>,
    /// Where each address's icon goes, and which.
    icons: Vec<(usize, &'static str)>,
    /// Where each code span shows, its backticks included.
    code: Vec<Range<usize>>,
}

/// An address without its scheme, as its icon says it is one.
fn bare(url: &str) -> &str {
    url.split_once("://").map_or(url, |(_, rest)| rest)
}

fn shown(text: &str) -> Shown {
    let mut out = Shown::default();
    let web = |url: &str| url.starts_with("https://") || url.starts_with("http://");
    let links: Vec<(Range<usize>, &str)> =
        spans(text).into_iter().filter(|(_, s)| *s == Style::Link).map(|(r, _)| (r.clone(), link_target(text, r))).filter(|(_, url)| web(url)).collect();
    let mut copied = 0;
    for (range, url) in &links {
        out.text.push_str(&text[copied..range.start]);
        out.icons.push((out.text.len(), lead(url)));
        out.text.push_str(SLOT);
        let start = out.text.len();
        let words = &text[range.clone()];
        out.text.push_str(if words == *url { bare(url) } else { words });
        out.links.push((start..out.text.len(), url.to_string()));
        copied = range.end;
    }
    out.text.push_str(&text[copied..]);
    let dropped = |r: &Range<usize>, url: &str| if text[r.clone()] == *url { url.len() - bare(url).len() } else { 0 };
    let place = |at: usize| links.iter().filter(|(r, _)| r.start < at).fold(at, |to, (r, url)| to + SLOT.len() - dropped(r, url));
    let inline = |c| if let Code::Inline(r) = c { Some(place(r.start)..place(r.end)) } else { None };
    let apart = |c: &Code| links.iter().all(|(l, _)| c.range().end <= l.start || l.end <= c.range().start);
    out.code = marks_outside_code(text).1.into_iter().filter(apart).filter_map(inline).collect();
    out
}

fn words(id: &str, text: &str) -> Div {
    let Shown { text, links, icons, code } = shown(text);
    let line = UnderlineStyle { thickness: px(1.), color: Some(Hsla::from(ON_MINE).opacity(0.5)), wavy: false };
    let linked = links.iter().map(|(r, _)| (r.clone(), HighlightStyle { underline: Some(line), ..Default::default() }));
    let ticks = code.iter().flat_map(|r| [r.start..r.start + 1, r.end - 1..r.end]).map(|r| (r, HighlightStyle { fade_out: Some(1.), ..Default::default() }));
    let highlights: Vec<_> = combine_highlights(linked, ticks).collect();
    let text = SharedString::from(text);
    let styled = StyledText::new(text.clone()).with_highlights(highlights);
    let layout = styled.layout().clone();
    let marks = canvas(|_, _, _| (), {
        let layout = layout.clone();
        move |_, _, window, cx| {
            let line = layout.line_height();
            for r in &code {
                let (Some(start), Some(end)) = (layout.position_for_index(r.start), layout.position_for_index(r.end)) else { continue };
                if start.y == end.y {
                    let shade = Bounds::from_corners(start + point(px(0.), px(2.)), end + point(px(0.), line - px(2.)));
                    window.paint_quad(fill(shade, Hsla::from(ON_MINE).opacity(0.18)).corner_radii(px(5.)));
                }
            }
            for (at, name) in &icons {
                let Some(start) = layout.position_for_index(*at) else { continue };
                let glyph = Bounds::new(start + point(px(0.), (line - px(ICON)) / 2.), size(px(ICON), px(ICON)));
                let ink = Hsla::from(ON_MINE).opacity(0.85);
                window.paint_svg(glyph, format!("icons/{name}.svg").into(), None, TransformationMatrix::unit(), ink, cx).ok();
            }
        }
    })
    .absolute()
    .top_0()
    .left_0()
    .size_full();
    let (ranges, urls): (Vec<Range<usize>>, Vec<String>) = links.into_iter().unzip();
    let tips: Vec<(Range<usize>, String)> = ranges.iter().cloned().zip(urls.iter().cloned()).filter(|(r, url)| text[r.clone()] != **url).collect();
    let tip = move |ix: usize, window: &mut Window, cx: &mut App| {
        tips.iter().find(|(r, _)| r.contains(&ix)).map(|(_, url)| Tooltip::new(url.clone()).build(window, cx))
    };
    let pressed = InteractiveText::new(SharedString::from(format!("{id}-text")), styled).tooltip(tip).on_click(ranges, move |ix, _, cx| cx.open_url(&urls[ix]));
    let shown = selectable(SharedString::from(format!("{id}-select")), text, layout, pressed);
    div().relative().min_w_0().child(marks).child(shown)
}

/// `text` as the user's bubble holds it.
pub(super) fn typed(id: &str, text: &str) -> Div {
    let runs = runs(text).into_iter().enumerate().map(|(i, run)| {
        let words = words(&format!("{id}-{i}"), &run.text);
        words.when(run.quoted, |d| d.pl(px(13.)).text_color(Hsla::from(ON_MINE).opacity(0.82)).child(rule()))
    });
    div().min_w_0().flex().flex_col().gap(px(4.)).children(runs)
}

fn rule() -> Div {
    div().absolute().left_0().top(px(2.)).bottom(px(2.)).w(px(2.5)).rounded(px(2.)).bg(Hsla::from(ON_MINE).opacity(0.55))
}

#[cfg(test)]
mod tests {
    use super::{SLOT, runs, shown};

    fn split(text: &str) -> Vec<(bool, String)> {
        runs(text).into_iter().map(|r| (r.quoted, r.text)).collect()
    }

    #[test]
    fn quoted_lines_stand_apart_from_the_words_around_them() {
        assert_eq!(split("> one\n>two\nMine\n\n> three"), [(true, "one\ntwo".into()), (false, "Mine".into()), (true, "three".into())]);
        assert_eq!(split(">\nMine"), [(false, "Mine".into())]);
    }

    #[test]
    fn words_with_no_quote_keep_every_line_as_typed() {
        assert_eq!(split("one\n\n\n  - two\n"), [(false, "one\n\n\n  - two".into())]);
        assert_eq!(split("```\n> a prompt\n```"), [(false, "```\n> a prompt\n```".into())]);
    }

    #[test]
    fn an_address_gets_room_for_its_icon_and_what_follows_moves_with_it() {
        let s = shown("See https://zoes.dev/a then `code` and https://github.com/o/r");
        assert_eq!(s.text, format!("See {SLOT}zoes.dev/a then `code` and {SLOT}github.com/o/r"));
        assert_eq!(
            s.links.iter().map(|(r, url)| (&s.text[r.clone()], url.as_str())).collect::<Vec<_>>(),
            [("zoes.dev/a", "https://zoes.dev/a"), ("github.com/o/r", "https://github.com/o/r")]
        );
        assert_eq!(s.icons.iter().map(|(_, name)| *name).collect::<Vec<_>>(), ["globe", "github-mark"]);
        assert_eq!(s.code.iter().map(|r| &s.text[r.clone()]).collect::<Vec<_>>(), ["`code`"]);
    }

    #[test]
    fn a_backtick_in_an_address_is_part_of_it() {
        let s = shown("https://zoes.dev/`é`/b and `c`");
        assert!(s.links.iter().all(|(r, _)| s.text.is_char_boundary(r.start) && s.text.is_char_boundary(r.end)));
        assert_eq!(s.code.iter().map(|r| &s.text[r.clone()]).next_back(), Some("`c`"));
    }

    #[test]
    fn code_right_after_an_address_does_not_start_before_it() {
        let s = shown("`a` https://zoes.dev `b`");
        assert_eq!(s.code.iter().map(|r| &s.text[r.clone()]).collect::<Vec<_>>(), ["`a`", "`b`"]);
    }
}
