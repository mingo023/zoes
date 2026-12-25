//! How the markdown of a bot's message is drawn: lighter than a session's, as it sits in a bubble.

use super::links::Links;
use crate::chat::markdown::{self, Open};
use crate::explorer::mermaid::{Diagrams, Mermaid};
use gpui_kit::base::text::{CodeBlock, CodeBlockHighlighterFn, TextView, TextViewStyle};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;
use theme::*;

/// The widest a bubble of words gets, and one that holds a table, code or a diagram.
pub(super) const WORDS: f32 = 720.;
pub(super) const WIDE: f32 = 960.;
const INDENT: f32 = 19.;

/// The colours of each code block a message holds. A code block is coloured again whenever it is given another of these,
/// so it is made once per run.
pub(super) type Highlighter = Arc<CodeBlockHighlighterFn>;

/// Each fenced block in `text`, as its language and code. One in a quote is left out.
fn fences(text: &str) -> Vec<(&str, Cow<'_, str>)> {
    let mut found = Vec::new();
    let mut opened: Option<usize> = None;
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let end = at + line.len();
        match opened {
            Some(from) if markdown::closed(&text[from..end]) => {
                found.extend(markdown::fence(&text[from..end]));
                opened = None;
            }
            None if ["```", "~~~"].iter().any(|m| line.trim_start().starts_with(m)) => opened = Some(at),
            _ => {}
        }
        at = end;
    }
    found.extend(opened.and_then(|from| markdown::fence(&text[from..])));
    found
}

pub(super) fn has_code(text: &str) -> bool {
    text.contains("```") || text.contains("~~~")
}

/// Slow for long code, so it runs off the UI thread.
pub(super) fn highlighter(text: &str, dark: bool) -> Highlighter {
    let colours: HashMap<String, markdown::Styles> =
        fences(text).into_iter().map(|(lang, code)| (code.trim_end().to_string(), markdown::highlight(lang, &code, dark))).collect();
    Arc::new(move |block: &CodeBlock| colours.get(block.code().trim_end()).map(|c| c.to_vec()).unwrap_or_default())
}

/// Whether `text` holds a code block, a diagram or a table, which want more room than words.
pub(super) fn wide(text: &str) -> bool {
    let rule = |l: &str| l.contains('|') && l.contains("--") && l.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '));
    text.lines().map(str::trim).any(|l| l.starts_with("```") || l.starts_with("~~~") || rule(l))
}

/// `bubble` as wide as what it holds wants.
pub(super) fn sized(bubble: Div, text: &str) -> Div {
    if wide(text) { bubble.w_full().max_w(px(WIDE)) } else { bubble.max_w(px(WORDS)) }
}

pub(super) fn draws_diagram(text: &str) -> bool {
    text.lines().any(|l| l.trim_start().trim_start_matches(['`', '~']) == "mermaid")
}

fn style() -> TextViewStyle {
    let code = StyleRefinement::default().bg(FILL_3).border_0().rounded(px(5.)).px(px(5.)).py(px(1.)).text_size(px(12.5));
    let quote = StyleRefinement::default().border_l(px(2.5)).border_color(QUOTE_RULE).pl(px(13.)).text_color(TEXT_2);
    // The room under its last row is its scrollbar's.
    let mut table = StyleRefinement::default().text_size(px(13.)).line_height(px(19.)).pb(px(6.));
    table.overflow.x = Some(Overflow::Scroll);
    markdown::style()
        .with_foreground(TEXT.into())
        .with_link_underline(LINK_RULE.into())
        .with_list_marker(TEXT_3.into())
        .with_list_indent(px(INDENT))
        .with_list_item_gap(px(4.))
        .with_hollow_nested_dots()
        .with_task_box(MINE.into(), TEXT_4.into())
        .with_inline_code_style(code)
        .with_code_background(FILL_2.into())
        .with_code_block(StyleRefinement::default().rounded(px(10.)).border_0())
        .with_compact_code(px(12.5), px(19.))
        .with_blockquote(quote)
        .with_table(table)
        .with_table_cell(StyleRefinement::default().pl_0().pr(px(18.)).py(px(7.)))
        .with_table_head(StyleRefinement::default().text_size(px(12.)).font_weight(FontWeight::MEDIUM).text_color(TEXT_3))
        .with_full_width_tables()
        .with_even_blocks()
        // Solid: a run's see-through colour is blended over the text's own, which leaves the text's.
        .with_struck(rgba(TEXT_3.resolve(is_dark())).into())
        .with_paragraph_gap(rems(9. / 16.))
        .with_heading(|_| StyleRefinement::default().font_weight(FontWeight(650.)).mb(px(-4.)))
        .with_heading_font_size(|level, _| px([17., 15.][..].get(level as usize - 1).copied().unwrap_or(14.)))
        .with_heading_line_height(|level| px([24., 22.][..].get(level as usize - 1).copied().unwrap_or(21.)))
}

/// `view` as a bot's message: its links led by what they open, its code coloured, its diagrams drawn.
pub(super) fn look(view: TextView, links: Links, open: Open, colours: Option<Highlighter>, diagrams: Option<Entity<Diagrams>>) -> TextView {
    markdown::block(view, open)
        .style(style())
        .when_some(colours, |view, colours| view.shared_code_block_highlighter(colours))
        .plugin(links)
        .when_some(diagrams, |view, diagrams| view.plugin(Mermaid(diagrams)))
        .text_size(px(14.))
        .line_height(px(super::bubble::LINE))
        .text_color(TEXT)
}

#[cfg(test)]
mod tests {
    use super::{draws_diagram, fences, wide};

    #[test]
    fn code_a_diagram_or_a_table_gets_the_wide_bubble_and_words_do_not() {
        for text in ["```rust\na\n```", "- one\n  ~~~\n  a\n  ~~~", "| a | b |\n| --- | ---: |\n| 1 | 2 |", "a | b\n--|--\n1 | 2"] {
            assert!(wide(text), "{text}");
        }
        for text in ["Plain `code` and a | pipe", "Above\n\n---\n\nbelow", "- one\n- two"] {
            assert!(!wide(text), "{text}");
        }
    }

    #[test]
    fn every_fence_is_found_in_a_list_and_unclosed_too() {
        let text = "Run:\n\n```sh\nls\n```\n\n- then\n  ```go\n  a\n    b\n  ```\n\n~~~rust\nfn a() {";
        assert_eq!(fences(text), [("sh", "ls".into()), ("go", "a\n  b".into()), ("rust", "fn a() {".into())]);
        assert!(fences("Plain `code`").is_empty());
    }

    #[test]
    fn only_a_mermaid_fence_is_a_diagram() {
        assert!(draws_diagram("Here:\n\n```mermaid\nflowchart LR\n```"));
        assert!(!draws_diagram("I drew it with mermaid:\n\n```text\nmermaid is fun\n```"));
    }
}
