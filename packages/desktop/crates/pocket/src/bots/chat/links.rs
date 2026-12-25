//! A link in a message, led by the icon of what it opens.

use crate::chat::markdown::{Open, Press, press};
use crate::chat::pr_link::PrRef;
use crate::git_ui::pull_requests::{PullRequests, glyph};
use gpui_kit::base::text::{InlineElement, InlineRenderContext, MarkdownNode, MarkdownParseContext, MarkdownPlugin, markdown_ast};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::*;
use std::sync::Arc;
use theme::*;

/// The longest text a link is drawn with its icon for. The two can't break over a line, so together they have to fit the
/// narrowest place a message is shown in; a longer one is a plain link, which can.
const LONGEST: usize = 44;

/// The icon of what `url` opens, for one no worktree knows more about.
pub(super) fn lead(url: &str) -> &'static str {
    let host = url.split_once("://").map_or(url, |(_, rest)| rest).trim_start_matches("www.");
    match PrRef::parse(url) {
        Some(_) => "pull-request",
        None if host == "github.com" || host.starts_with("github.com/") => "github-mark",
        None => "globe",
    }
}

/// An address without what every address has, its middle left out when it is long.
fn short(url: &str) -> String {
    let bare = url.split_once("://").map_or(url, |(_, rest)| rest).trim_start_matches("www.").trim_end_matches('/');
    if bare.chars().count() <= LONGEST {
        return bare.to_string();
    }
    let host = bare.split('/').next().unwrap_or(bare);
    let last = bare.rsplit('/').next().unwrap_or(bare);
    let whole = format!("{host}/…/{last}");
    match whole.chars().count() {
        n if n <= LONGEST && last != host => whole,
        _ => bare.chars().take(LONGEST - 1).chain(['…']).collect(),
    }
}

/// What a link to `url` reads as; `None` for one too long to be kept on a line.
fn label(url: &str, text: &str) -> Option<String> {
    let bare = text.is_empty() || text == url || url.strip_suffix(text).is_some_and(|scheme| scheme.ends_with("://"));
    let label = match PrRef::parse(url) {
        Some(pr) if bare => pr.label("", url),
        _ if bare => short(url),
        _ => text.to_string(),
    };
    (label.chars().count() <= LONGEST).then_some(label)
}

type Glyph = (&'static str, Token);

pub(super) struct Links {
    open: Open,
    /// The pull requests the worktrees know, each as the icon of where it stands.
    prs: Arc<[(PrRef, Glyph)]>,
}

impl Links {
    pub(super) fn new(text: &str, prs: &PullRequests, open: Open) -> Self {
        let named = |url: &str| PrRef::parse(url).filter(|_| text.contains("/pull/"));
        Self { open, prs: prs.all().filter_map(|(_, pr)| Some((named(&pr.url)?, glyph(pr)))).collect() }
    }
}

struct Link {
    url: String,
    label: SharedString,
    pr: Option<PrRef>,
}

impl MarkdownPlugin for Links {
    fn name(&self) -> &str {
        "bot-link"
    }

    fn parse(&self, node: &markdown_ast::Node, _: &MarkdownParseContext<'_>) -> Option<MarkdownNode> {
        let markdown_ast::Node::Link(link) = node else { return None };
        let web = link.url.starts_with("https://") || link.url.starts_with("http://");
        if !web || !link.children.iter().all(|c| matches!(c, markdown_ast::Node::Text(_))) {
            return None;
        }
        let text: String = link.children.iter().map(|c| c.to_string()).collect();
        let label = label(&link.url, &text)?;
        // What a copy gets: the words written, or the whole address where they were one.
        let copied = if label == text { text } else { link.url.clone() };
        Some(MarkdownNode::new("bot-link", Link { pr: PrRef::parse(&link.url), url: link.url.clone(), label: label.into() }).text(copied))
    }

    fn render_inline(&self, node: &MarkdownNode, cx: &InlineRenderContext, window: &mut Window, _: &mut App) -> Option<InlineElement> {
        let link = node.data::<Link>()?;
        let known = link.pr.as_ref().and_then(|at| self.prs.iter().find(|(pr, _)| pr.same(at)));
        let (name, ink) = known.map_or((lead(&link.url), TEXT_3), |(_, glyph)| *glyph);
        let text = window.text_system();
        let face = text.resolve_font(&cx.text_style().font());
        let (ascent, descent) = (text.ascent(face, cx.font_size()), px(f32::from(text.descent(face, cx.font_size())).abs()));
        let (open, url) = (self.open.clone(), link.url.clone());
        let (menu, menu_url) = (self.open.clone(), link.url.clone());
        let tip = SharedString::from(link.url.clone());
        let words = div()
            .underline()
            .text_decoration_1()
            .text_decoration_color(LINK_RULE)
            .group_hover("bot-link", |s| s.text_decoration_color(TEXT_2))
            .child(link.label.clone());
        let drawn = div()
            .id(SharedString::from(format!("link-{}", link.url)))
            .group("bot-link")
            .flex()
            .items_center()
            .gap(px(4.))
            .line_height(ascent + descent)
            .whitespace_nowrap()
            .cursor_pointer()
            .child(icon(name, 13., ink))
            .child(words)
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .on_click(move |_, window, cx| open(&url, Press::Follow, window, cx))
            .on_aux_click(move |event, window, cx| {
                cx.stop_propagation();
                menu(&menu_url, press(event), window, cx);
            });
        Some(InlineElement::new(drawn).with_baseline(ascent))
    }
}

#[cfg(test)]
mod tests {
    use super::{LONGEST, label, lead, short};

    #[test]
    fn a_link_is_led_by_what_it_opens() {
        assert_eq!(lead("https://github.com/o/r/pull/7"), "pull-request");
        assert_eq!(lead("https://www.github.com/o/r/issues/7"), "github-mark");
        assert_eq!(lead("https://github.community/o"), "globe");
        assert_eq!(lead("https://zoes.dev/docs"), "globe");
    }

    #[test]
    fn a_bare_address_drops_its_scheme_and_a_long_one_its_middle() {
        assert_eq!(short("https://www.zoes.dev/docs/"), "zoes.dev/docs");
        assert_eq!(short("https://github.com/o/r/blob/main/packages/pocketd/internal/bots/threads.go"), "github.com/…/threads.go");
    }

    #[test]
    fn an_address_with_no_short_end_is_cut_to_what_fits_a_line() {
        for url in [format!("https://x.dev/{}", "é".repeat(90)), format!("https://{}.dev", "a".repeat(90))] {
            let cut = short(&url);
            assert_eq!(cut.chars().count(), LONGEST);
            assert!(cut.ends_with('…'));
        }
    }

    #[test]
    fn a_link_keeps_its_own_words_and_a_bare_pull_request_is_its_number() {
        let pr = "https://github.com/o/zoes/pull/7";
        assert_eq!(label(pr, "#7").as_deref(), Some("#7"));
        assert_eq!(label(pr, pr).as_deref(), Some("zoes#7"));
        assert_eq!(label("http://zoes.dev", "zoes.dev").as_deref(), Some("zoes.dev"));
        assert_eq!(label("https://zoes.dev", &"word ".repeat(12)), None, "one that long wraps, so it is a plain link");
    }
}
