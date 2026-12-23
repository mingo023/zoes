//! A picked design element as the composer's chip and the agent's prompt carry it: the same `web::Element`, with an
//! address that names the host, design and revision it was picked in.

use agents::design::patch::{self, Target};
use std::collections::HashMap;

const SCHEME: &str = "zoes-design://";

/// What a chip's heading calls the page: the place `web::host` reads out of the address.
pub(crate) const HOST: &str = "Design";

pub(crate) fn url(host_id: &str, design_id: &str, rev: i64) -> String {
    format!("{SCHEME}{HOST}/{}/{}@{rev}", escape(host_id), escape(design_id))
}

/// Which host, design and revision an element's address names, if it is a design's.
pub(crate) fn parse(url: &str) -> Option<(String, String, i64)> {
    let rest = url.strip_prefix(SCHEME)?.strip_prefix(HOST)?.strip_prefix('/')?;
    let (host, rest) = rest.split_once('/')?;
    let (design, rev) = rest.rsplit_once('@')?;
    Some((unescape(host), unescape(design), rev.parse().ok()?))
}

/// The element a pick comes to for the chip: its text and tag, with `context` (a bounded piece of source) as its HTML.
pub(crate) fn element(pick: &web::design::Pick, context: String) -> web::Element {
    let b = &pick.binding;
    web::Element {
        url: url(&b.host_id, &b.design_id, b.content_rev as i64),
        selector: pick.selector.clone(),
        name: pick.tag.clone(),
        text: match (pick.text.is_empty(), pick.truncated) {
            (true, _) => pick.label.clone(),
            (false, true) => format!("{}…", pick.text),
            (false, false) => pick.text.clone(),
        },
        html: context,
        width: pick.bounds.width.round() as u32,
        height: pick.bounds.height.round() as u32,
    }
}

/// How a chip's element is found in another revision: its selector and its tag.
pub(crate) type Address = (String, String);

/// What another revision says of an element it still has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Found {
    html: String,
    text: Option<String>,
}

/// Most characters of an element's text a chip carries, as the page's own picker cuts it.
const SAMPLE: usize = 40;

fn sample(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(SAMPLE) {
        Some((cut, _)) => format!("{}…", &line[..cut]),
        None => line,
    }
}

fn of(e: &web::Element, host: &str, design: &str) -> Option<i64> {
    parse(&e.url).filter(|(h, d, _)| h == host && d == design).map(|(_, _, rev)| rev)
}

/// The elements of `design`'s chips that were picked before revision `rev`.
pub(crate) fn behind(elements: &[web::Element], (host, design): (&str, &str), rev: i64) -> Vec<Address> {
    elements.iter().filter(|e| of(e, host, design).is_some_and(|r| r < rev)).map(|e| (e.selector.clone(), e.name.clone())).collect()
}

/// Which of `wanted` are still one element each in `html`.
pub(crate) fn find(html: &[u8], wanted: &[Address]) -> HashMap<Address, Found> {
    let Ok(html) = std::str::from_utf8(html) else { return HashMap::new() };
    let look = |(selector, tag): &Address| {
        // Its text may have changed: it is the same element while its selector names it.
        let target = Target { selector, tag, text: "" };
        let text = patch::inspect(html, &target).ok()?.text.ok().map(|t| sample(&t)).filter(|t| !t.is_empty());
        Some(Found { html: patch::context(html, &target, super::edit::CONTEXT_CHARS)?, text })
    };
    wanted.iter().filter_map(|a| Some((a.clone(), look(a)?))).collect()
}

/// Moves `design`'s chips to revision `rev`, whose document was asked for `wanted` and has `found`. Returns the kinds of
/// the elements it no longer has, whose chips are gone.
pub(crate) fn moved(
    elements: &mut Vec<web::Element>,
    (host, design): (&str, &str),
    rev: i64,
    wanted: &[Address],
    found: &HashMap<Address, Found>,
) -> Vec<&'static str> {
    let mut gone = Vec::new();
    elements.retain_mut(|e| {
        let address = (e.selector.clone(), e.name.clone());
        if of(e, host, design).is_none_or(|r| r >= rev) || !wanted.contains(&address) {
            return true;
        }
        let Some(now) = found.get(&address) else {
            gone.push(super::edit::kind(&e.name));
            return false;
        };
        (e.url, e.html) = (url(host, design, rev), now.html.clone());
        if let Some(text) = &now.text {
            e.text.clone_from(text);
        }
        true
    });
    gone
}

/// The user let go of `selector`'s pick: its chip goes with it, unless the prompt beside it is already being written.
pub(crate) fn let_go(elements: &mut Vec<web::Element>, prompt: &str, (host, design): (&str, &str), selector: &str) {
    if prompt.trim().is_empty() {
        elements.retain(|e| of(e, host, design).is_none() || e.selector != selector);
    }
}

/// Whether an element picked in revision `rev` can be asked about: a chip names the page the agent would read.
pub(crate) fn may_ask(rev: i64, heard: i64, conflicted: bool) -> bool {
    !conflicted && rev >= heard
}

/// Drops from `elements` the chips picked in a revision before the `latest` of their host and design: their selectors name a document that is gone.
pub(crate) fn retire(elements: &mut Vec<web::Element>, latest: impl Fn(&str, &str) -> Option<i64>) {
    elements.retain(|e| parse(&e.url).is_none_or(|(h, d, r)| latest(&h, &d).is_none_or(|rev| r >= rev)));
}

fn escape(part: &str) -> String {
    part.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') { c.to_string() } else { format!("%{:02X}", c as u32) }).collect()
}

fn unescape(part: &str) -> String {
    let mut out = String::new();
    let mut rest = part;
    while let Some(i) = rest.find('%') {
        out.push_str(&rest[..i]);
        let hex = rest.get(i + 1..i + 3).and_then(|h| u32::from_str_radix(h, 16).ok()).and_then(char::from_u32);
        match hex {
            Some(c) => {
                out.push(c);
                rest = &rest[i + 3..];
            }
            None => {
                out.push('%');
                rest = &rest[i + 1..];
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(design: &str, rev: i64) -> web::Element {
        web::Element { url: url("h1", design, rev), selector: "h1".into(), name: "h1".into(), text: String::new(), html: String::new(), width: 1, height: 1 }
    }

    #[test]
    fn a_chips_text_is_the_picked_sample_with_an_ellipsis_only_when_it_was_cut() {
        let bridge = web::design::Binding { host_id: "h1".into(), design_id: "d1".into(), content_rev: 1 };
        let pick = |text: &str, truncated| web::design::Pick {
            binding: bridge.clone(),
            selector: "h1".into(),
            label: "Label".into(),
            tag: "h1".into(),
            text: text.into(),
            truncated,
            font_px: 16.,
            bounds: web::design::Bounds { x: 0., y: 0., width: 1., height: 1. },
        };
        assert_eq!(element(&pick("Kyoto", false), String::new()).text, "Kyoto");
        assert_eq!(element(&pick("Kyo", true), String::new()).text, "Kyo…");
        assert_eq!(element(&pick("Wait…", false), String::new()).text, "Wait…");
        assert_eq!(element(&pick("", false), String::new()).text, "Label");
    }

    #[test]
    fn an_address_names_the_host_design_and_revision_and_reads_back_the_same() {
        let address = url("h1", "0194b3a0-0000-7000-8000-000000000001", 8);
        assert_eq!(parse(&address), Some(("h1".into(), "0194b3a0-0000-7000-8000-000000000001".into(), 8)));
        assert_eq!(web::host(&address), HOST);
    }

    #[test]
    fn ids_with_awkward_characters_survive_the_round_trip() {
        let address = url("my host/1", "a@b/c%d é", 3);
        assert_eq!(parse(&address), Some(("my host/1".into(), "a@b/c%d é".into(), 3)));
    }

    #[test]
    fn a_page_address_is_not_a_designs() {
        for other in ["https://a.dev/", "zoes-design://Other/h/d@1", "zoes-design://Design/h", "zoes-design://Design/h/d@x", ""] {
            assert_eq!(parse(other), None, "{other}");
        }
    }

    fn chip(selector: &str, tag: &str, rev: i64) -> web::Element {
        web::Element { selector: selector.into(), name: tag.into(), text: "Old".into(), html: "<old>".into(), ..at("d1", rev) }
    }

    const NEXT: &str = "<!doctype html><body><h1 id=\"t\">Kyoto by night</h1><p>One</p><p>Two</p></body>";
    const D1: (&str, &str) = ("h1", "d1");

    fn move_to(chips: &mut Vec<web::Element>, rev: i64) -> Vec<&'static str> {
        let wanted = behind(chips, D1, rev);
        moved(chips, D1, rev, &wanted, &find(NEXT.as_bytes(), &wanted))
    }

    #[test]
    fn a_chip_moves_to_the_new_revision_with_what_its_element_is_there() {
        let mut chips = vec![chip("#t", "h1", 7)];
        assert!(move_to(&mut chips, 8).is_empty());
        assert_eq!(parse(&chips[0].url).unwrap().2, 8);
        assert_eq!((chips[0].text.as_str(), chips[0].html.as_str()), ("Kyoto by night", "<h1 id=\"t\">Kyoto by night</h1>"));
    }

    #[test]
    fn a_chip_whose_element_is_gone_or_no_longer_the_only_one_leaves_and_is_named() {
        let mut chips = vec![chip("#gone", "h1", 7), chip("p", "p", 7), chip("#t", "h1", 7)];
        assert_eq!(move_to(&mut chips, 8), ["Headline", "Paragraph"]);
        assert_eq!(chips.len(), 1);
    }

    #[test]
    fn chips_of_another_design_of_this_revision_or_added_since_are_left_alone() {
        let mut chips = vec![at("d2", 1), chip("#gone", "h1", 8)];
        let before = chips.clone();
        assert!(move_to(&mut chips, 8).is_empty());
        assert_eq!(chips, before);
        let mut late = vec![chip("#late", "h1", 7)];
        assert!(moved(&mut late, D1, 8, &[], &HashMap::new()).is_empty() && late.len() == 1, "it was not looked for");
    }

    #[test]
    fn letting_go_of_a_pick_takes_its_chip_only_while_nothing_is_written() {
        let picked = || vec![chip("#t", "h1", 7), chip("p", "p", 7), at("d2", 1)];
        let mut empty = picked();
        let_go(&mut empty, " \n", D1, "#t");
        assert_eq!(empty, picked()[1..]);
        let mut writing = picked();
        let_go(&mut writing, "make it bigger", D1, "#t");
        assert_eq!(writing, picked());
    }

    #[test]
    fn a_pick_can_be_asked_about_only_in_the_newest_revision_and_out_of_a_conflict() {
        assert!(may_ask(8, 8, false));
        assert!(!may_ask(7, 8, false) && !may_ask(8, 8, true));
    }

    #[test]
    fn a_chip_of_an_older_revision_is_dropped_and_other_chips_stay() {
        let page = web::Element { url: "https://a.dev/".into(), ..at("d1", 1) };
        let mut chips = vec![at("d1", 7), at("d1", 8), at("d2", 3), page.clone()];
        retire(&mut chips, |host, design| (host == "h1" && design == "d1").then_some(8));
        assert_eq!(chips, vec![at("d1", 8), at("d2", 3), page]);
    }
}
