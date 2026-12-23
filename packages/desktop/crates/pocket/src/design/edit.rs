//! What the user asks of a picked element and the edit it comes to in the document's source.

use agents::design::patch::{self, Edit, Refusal, Target};
use web::design::Pick;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    Text,
    Larger,
    Smaller,
    Color,
}

impl Action {
    pub(crate) const ALL: [(Self, &'static str); 4] = [(Self::Text, "Text"), (Self::Larger, "Larger"), (Self::Smaller, "Smaller"), (Self::Color, "Color")];

    pub(crate) fn takes_value(self) -> bool {
        matches!(self, Self::Text | Self::Color)
    }
}

/// What the page reported of a picked element, as the source is asked about it.
pub(crate) fn target(pick: &Pick) -> Target<'_> {
    Target { selector: &pick.selector, tag: &pick.tag, text: &pick.text }
}

/// The edit `action` asks of an element of `px`, with `value` what the user typed.
pub(crate) fn edit(action: Action, value: &str, px: f32) -> Result<Edit, &'static str> {
    let edit = match action {
        Action::Text if value.trim().is_empty() => return Err("Type the new text."),
        Action::Text => Edit::Text(value.trim().to_string()),
        Action::Color if value.trim().is_empty() => return Err("Type a color such as #ffcc88."),
        Action::Color => Edit::Color(value.trim().to_string()),
        Action::Larger | Action::Smaller => Edit::FontSize(patch::stepped_font(px, action == Action::Larger)),
    };
    match action {
        _ if patch::accepts(&edit) => Ok(edit),
        Action::Color => Err("That isn't a color the editor can write. Try one such as #ffcc88 or navy."),
        Action::Text => Err("That text is too long to write here."),
        Action::Larger | Action::Smaller => Err(Refusal::InvalidValue.reason()),
    }
}

pub(crate) fn kind(tag: &str) -> &'static str {
    match tag.to_ascii_lowercase().as_str() {
        "h1" => "Headline",
        "h2" | "h3" | "h4" | "h5" | "h6" => "Heading",
        "p" | "blockquote" => "Paragraph",
        "a" => "Link",
        "button" => "Button",
        "img" | "picture" | "svg" | "figure" => "Image",
        "li" => "List item",
        "nav" => "Navigation",
        "header" => "Header",
        "footer" => "Footer",
        "span" | "b" | "strong" | "i" | "em" | "small" => "Text",
        "input" | "textarea" | "select" => "Field",
        _ => "Element",
    }
}

/// What an element is now, by each action that takes a value; none where the source doesn't say.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Now {
    /// The text a text edit replaces, when there is one to replace.
    pub(crate) text: Option<String>,
    pub(crate) color: Option<String>,
}

impl Now {
    pub(crate) fn of(&self, action: Action) -> Option<&str> {
        match action {
            Action::Text => self.text.as_deref(),
            Action::Color => self.color.as_deref(),
            Action::Larger | Action::Smaller => None,
        }
    }

    /// Whether `value` is something the user wrote for `action`, taken or not.
    fn differs(&self, action: Action, value: &str) -> bool {
        let value = value.trim();
        let same = |now: &str| if action == Action::Color { now.eq_ignore_ascii_case(value) } else { now.trim() == value };
        action.takes_value() && !value.is_empty() && !self.of(action).is_some_and(same)
    }

    /// Whether applying `action` with `value` to an element of `px` would change the page.
    pub(crate) fn changes(&self, action: Action, value: &str, px: f32) -> bool {
        match action {
            Action::Larger => patch::stepped_font(px, true) > px,
            Action::Smaller => patch::stepped_font(px, false) < px,
            Action::Text | Action::Color => self.differs(action, value) && edit(action, value, px).is_ok(),
        }
    }
}

/// What the user typed into the bar and hasn't applied, each action's own.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Typed {
    text: Option<String>,
    color: Option<String>,
}

impl Typed {
    fn slot(&mut self, action: Action) -> Option<&mut Option<String>> {
        match action {
            Action::Text => Some(&mut self.text),
            Action::Color => Some(&mut self.color),
            Action::Larger | Action::Smaller => None,
        }
    }

    pub(crate) fn keep(&mut self, action: Action, value: &str, now: &Now) {
        if let Some(slot) = self.slot(action) {
            *slot = now.differs(action, value).then(|| value.to_string());
        }
    }

    /// What `action`'s field shows: what was typed there, else what the element is `now`.
    pub(crate) fn shown<'a>(&'a self, action: Action, now: &'a Now) -> &'a str {
        let typed = match action {
            Action::Text => &self.text,
            Action::Color => &self.color,
            Action::Larger | Action::Smaller => &None,
        };
        typed.as_deref().or(now.of(action)).unwrap_or_default()
    }

    pub(crate) fn any(&self) -> bool {
        self.text.is_some() || self.color.is_some()
    }

    /// The element is `now` this: what was applied is no longer waiting.
    pub(crate) fn settle(&mut self, now: &Now) {
        for action in [Action::Text, Action::Color] {
            if let Some(slot) = self.slot(action) {
                slot.take_if(|value| !now.differs(action, value));
            }
        }
    }
}

pub(crate) fn step(action: Action, px: f32) -> Option<String> {
    let larger = match action {
        Action::Larger => true,
        Action::Smaller => false,
        Action::Text | Action::Color => return None,
    };
    Some(format!("{} → {} px", px.round(), patch::stepped_font(px, larger)))
}

/// `0xRRGGBBAA`.
pub(crate) fn hex(value: &str) -> Option<u32> {
    let digits = value.trim().strip_prefix('#')?;
    if !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let long: String = match digits.len() {
        3 | 4 => digits.chars().flat_map(|c| [c, c]).collect(),
        6 | 8 => digits.into(),
        _ => return None,
    };
    let n = u32::from_str_radix(&long, 16).ok()?;
    Some(if long.len() == 6 { n << 8 | 0xff } else { n })
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Inspection {
    /// Whether the source has the element, and only one.
    pub(crate) here: bool,
    /// Why the source can't be patched for the element, if so.
    pub(crate) refusal: Option<Refusal>,
    pub(crate) now: Now,
    /// The size its own style sets.
    pub(crate) font_px: Option<f32>,
    /// A bounded piece of the element's source, for the agent beside the chip.
    pub(crate) context: String,
}

impl Inspection {
    fn refused(why: Refusal) -> Self {
        Self { here: false, refusal: Some(why), now: Now::default(), font_px: None, context: String::new() }
    }
}

pub(crate) fn inspect(html: &[u8], pick: &Pick) -> Inspection {
    let Ok(source) = std::str::from_utf8(html) else { return Inspection::refused(Refusal::NotFound) };
    match patch::inspect(source, &target(pick)) {
        Ok(found) => Inspection {
            here: true,
            refusal: found.text.clone().err(),
            now: Now { text: found.text.ok(), color: found.color },
            font_px: found.font_px,
            context: patch::context(source, &target(pick), CONTEXT_CHARS).unwrap_or_default(),
        },
        Err(why) => Inspection::refused(why),
    }
}

/// How much of an element's source goes to the agent with its chip.
pub(crate) const CONTEXT_CHARS: usize = 600;

/// `html` with the edit made, or why it can't be.
pub(crate) fn applied(html: &[u8], pick: &Pick, action: Action, value: &str) -> Result<Vec<u8>, String> {
    let text = std::str::from_utf8(html).map_err(|_| "The design isn't text the editor can change.".to_string())?;
    let change = edit(action, value, pick.font_px).map_err(str::to_string)?;
    match patch::apply(text, &target(pick), &change) {
        Ok(patched) => Ok(patched.into_bytes()),
        Err(why) => Err(why.reason().to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use web::design::{Binding, Bounds};

    fn pick(selector: &str, tag: &str, text: &str, px: f32) -> Pick {
        Pick {
            binding: Binding { host_id: "h1".into(), design_id: "d1".into(), content_rev: 1 },
            selector: selector.into(),
            label: text.into(),
            tag: tag.into(),
            text: text.into(),
            truncated: false,
            font_px: px,
            bounds: Bounds { x: 0., y: 0., width: 10., height: 10. },
        }
    }

    const PAGE: &str = "<!doctype html><body><h1 id=\"t\">Kyoto</h1><p style=\"margin:0\">Hello <b>x</b> world</p></body>";

    #[test]
    fn a_text_edit_changes_only_that_text() {
        let out = applied(PAGE.as_bytes(), &pick("#t", "h1", "Kyoto", 32.), Action::Text, "Osaka & more").unwrap();
        assert_eq!(String::from_utf8(out).unwrap(), PAGE.replace("Kyoto", "Osaka &amp; more"));
    }

    #[test]
    fn larger_and_smaller_step_the_size_the_page_measured_and_write_it_inline() {
        let up = applied(PAGE.as_bytes(), &pick("#t", "h1", "Kyoto", 32.), Action::Larger, "").unwrap();
        assert!(String::from_utf8(up).unwrap().contains("style=\"font-size: 36px\""));
        let down = applied(PAGE.as_bytes(), &pick("#t", "h1", "Kyoto", 32.), Action::Smaller, "").unwrap();
        assert!(String::from_utf8(down).unwrap().contains("font-size: 29px"));
    }

    #[test]
    fn a_colour_edit_keeps_the_other_declarations() {
        let out = applied(PAGE.as_bytes(), &pick("p", "p", "Hello x world", 16.), Action::Color, "#ffcc88").unwrap();
        assert!(String::from_utf8(out).unwrap().contains("style=\"margin:0; color: #ffcc88\""));
    }

    #[test]
    fn what_the_source_says_of_an_element_is_its_text_and_its_own_html_for_the_agent() {
        let found = inspect(PAGE.as_bytes(), &pick("#t", "h1", "Kyoto", 32.));
        let now = Now { text: Some("Kyoto".into()), color: None };
        assert_eq!(found, Inspection { here: true, refusal: None, now, font_px: None, context: "<h1 id=\"t\">Kyoto</h1>".into() });
        assert_eq!(inspect(&[0xff, 0xfe], &pick("#t", "h1", "", 32.)).refusal, Some(Refusal::NotFound));
    }

    #[test]
    fn mixed_text_is_refused_with_a_reason_and_the_document_is_left_alone() {
        let p = pick("p", "p", "Hello x world", 16.);
        assert_eq!(inspect(PAGE.as_bytes(), &p).refusal, Some(Refusal::Mixed));
        assert_eq!(applied(PAGE.as_bytes(), &p, Action::Text, "Hi"), Err(Refusal::Mixed.reason().to_string()));
    }

    #[test]
    fn an_empty_text_or_colour_asks_for_a_value_instead_of_editing() {
        let p = pick("#t", "h1", "Kyoto", 32.);
        assert!(applied(PAGE.as_bytes(), &p, Action::Text, "  ").is_err());
        assert!(applied(PAGE.as_bytes(), &p, Action::Color, "").is_err());
        assert!(Action::Text.takes_value() && !Action::Larger.takes_value());
    }

    fn kyoto() -> Now {
        Now { text: Some("Kyoto".into()), color: Some("navy".into()) }
    }

    #[test]
    fn apply_is_ready_only_for_a_value_that_would_change_the_page() {
        let ready = |action, value| kyoto().changes(action, value, 16.);
        assert!(!ready(Action::Text, "Kyoto ") && !ready(Action::Text, " ") && ready(Action::Text, "Osaka"));
        for color in ["", "blurple", "#ffcc8", "navy", " NAVY "] {
            assert!(!ready(Action::Color, color), "{color:?}");
        }
        assert!(ready(Action::Color, "#fc8") && Now::default().changes(Action::Color, "navy", 16.));
    }

    #[test]
    fn a_step_is_ready_until_the_size_is_at_its_bound() {
        let ready = |action, px| kyoto().changes(action, "", px);
        assert!(ready(Action::Larger, 16.) && ready(Action::Smaller, 16.));
        assert!(!ready(Action::Larger, 200.) && !ready(Action::Smaller, 8.));
        assert!(!ready(Action::Larger, 240.), "a step up would write 200 px");
    }

    #[test]
    fn a_colour_the_editor_cannot_write_is_told_from_one_not_typed_yet() {
        let says = |value| edit(Action::Color, value, 16.).unwrap_err();
        assert_eq!(says(" "), "Type a color such as #ffcc88.");
        assert_eq!(says("blurple"), "That isn't a color the editor can write. Try one such as #ffcc88 or navy.");
    }

    #[test]
    fn each_action_keeps_what_was_typed_for_it() {
        let (mut typed, now) = (Typed::default(), kyoto());
        typed.keep(Action::Text, "Osaka", &now);
        assert_eq!((typed.shown(Action::Text, &now), typed.shown(Action::Color, &now)), ("Osaka", "navy"));
        typed.keep(Action::Color, "blurp", &now);
        typed.keep(Action::Larger, "", &now);
        assert_eq!((typed.shown(Action::Text, &now), typed.shown(Action::Color, &now)), ("Osaka", "blurp"));
        assert!(typed.any(), "a colour half typed is work too");
        typed.keep(Action::Text, "Kyoto", &now);
        typed.keep(Action::Color, "", &now);
        assert!(!typed.any(), "typed back to what it is");
    }

    #[test]
    fn a_save_ends_the_wait_of_what_it_wrote_and_of_nothing_else() {
        let (mut typed, now) = (Typed::default(), kyoto());
        typed.keep(Action::Text, "Osaka ", &now);
        typed.keep(Action::Color, "red", &now);
        let saved = Now { text: Some("Osaka".into()), ..now };
        typed.settle(&saved);
        assert_eq!(typed, Typed { text: None, color: Some("red".into()) });
        assert_eq!(typed.shown(Action::Text, &saved), "Osaka");
    }

    #[test]
    fn a_step_says_the_size_it_goes_from_and_to() {
        assert_eq!(step(Action::Larger, 64.), Some("64 → 72 px".into()));
        assert_eq!(step(Action::Smaller, 64.), Some("64 → 57 px".into()));
        assert_eq!(step(Action::Color, 64.), None);
    }

    #[test]
    fn a_swatch_shows_a_whole_hex_colour_and_nothing_while_it_is_half_typed() {
        assert_eq!((hex("#fc8"), hex(" #ffcc88 "), hex("#ffcc8880")), (Some(0xffcc88ff), Some(0xffcc88ff), Some(0xffcc8880)));
        assert_eq!([hex("#ffcc8"), hex("#"), hex("navy"), hex("#ggg"), hex("")], [None; 5]);
    }

    #[test]
    fn an_element_is_named_by_what_it_is_to_a_reader() {
        assert_eq!((kind("h1"), kind("H2"), kind("a"), kind("section")), ("Headline", "Heading", "Link", "Element"));
    }

    #[test]
    fn a_text_sample_the_page_cut_is_the_start_of_the_source() {
        let p = Pick { truncated: true, ..pick("#t", "h1", "Kyo", 32.) };
        assert_eq!(target(&p).text, "Kyo");
        assert!(applied(PAGE.as_bytes(), &p, Action::Text, "Osaka").is_ok());
    }

    #[test]
    fn text_that_ends_in_an_ellipsis_is_the_texts_own_not_a_cut() {
        let page = "<h1 id=\"t\">Wait…</h1>";
        let p = pick("#t", "h1", "Wait…", 32.);
        assert_eq!(target(&p).text, "Wait…");
        assert_eq!(applied(page.as_bytes(), &p, Action::Text, "Go").unwrap(), b"<h1 id=\"t\">Go</h1>");
        let cut_mid_word = pick("#t", "h1", "Kyo…", 32.);
        assert_eq!(applied(PAGE.as_bytes(), &cut_mid_word, Action::Text, "Osaka"), Err(Refusal::Differs.reason().to_string()));
    }

    #[test]
    fn a_page_that_shows_other_text_than_the_source_is_not_edited() {
        let p = pick("#t", "h1", "Tokyo", 32.);
        assert_eq!(applied(PAGE.as_bytes(), &p, Action::Text, "Osaka"), Err(Refusal::Differs.reason().to_string()));
    }
}
