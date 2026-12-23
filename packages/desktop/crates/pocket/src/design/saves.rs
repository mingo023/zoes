use gpui_kit::{App, Global, Subscription};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Save {
    Saving,
    Saved(String),
    Failed(String),
}

/// What the page cards in chats offer: kept for this run only, as a summary of a chat carries no word of its saves.
#[derive(Default)]
pub(crate) struct Saves {
    offered: bool,
    by_call: HashMap<(String, String), Save>,
    /// The library's designs by id; `None` until it has been read.
    listed: Option<HashMap<String, Listed>>,
}

/// What a card says of a design in the library.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Listed {
    pub(crate) title: String,
    pub(crate) project: Option<String>,
}

/// How long after a save its design may still be missing from the library, which is read again once pocketd says it changed.
const CATCH_UP_MS: i64 = 10_000;

impl Global for Saves {}

impl Saves {
    pub(crate) fn offered(&self) -> bool {
        self.offered
    }

    pub(crate) fn offer(&mut self, offered: bool) {
        self.offered = offered;
    }

    /// Takes the library as last read, its projects named by `names`; false when the cards say the same as before.
    pub(crate) fn list(&mut self, designs: &[agents::design::Design], names: &HashMap<String, String>) -> bool {
        let project = |id: &Option<String>| id.as_ref().and_then(|id| names.get(id).cloned());
        let listed = designs.iter().map(|d| (d.id.clone(), Listed { title: d.title.clone(), project: project(&d.project_id) })).collect();
        let changed = self.listed.as_ref() != Some(&listed);
        self.listed = Some(listed);
        changed
    }

    pub(crate) fn listed(&self, design: &str) -> Option<&Listed> {
        self.listed.as_ref()?.get(design)
    }

    /// Whether the library no longer holds a design saved `age_ms` ago.
    pub(crate) fn gone(&self, design: &str, age_ms: i64) -> bool {
        age_ms > CATCH_UP_MS && self.listed.as_ref().is_some_and(|l| !l.contains_key(design))
    }

    /// What a chip of an element picked in a design says: what the element is, over its words, or the design's title when
    /// it has none, as an image. `None` for an element of any other page.
    pub(crate) fn chip(saves: Option<&Self>, e: &web::Element) -> Option<(&'static str, String)> {
        let (_, design, _) = super::chip::parse(&e.url)?;
        // The page names an element without words by its tag alone.
        let wordless = e.text.trim().is_empty() || e.text == format!("<{}>", e.name);
        let title = saves.and_then(|s| s.listed(&design)).filter(|_| wordless).map(|l| l.title.clone());
        Some((super::edit::kind(&e.name), title.unwrap_or_else(|| crate::composer::elements::title(e))))
    }

    pub(crate) fn state(&self, agent: &str, call: &str) -> Option<&Save> {
        self.by_call.get(&(agent.to_string(), call.to_string()))
    }

    /// Starts a save; false when one is under way or done, as the library holds the page already.
    pub(crate) fn begin(&mut self, agent: &str, call: &str) -> bool {
        if matches!(self.state(agent, call), Some(Save::Saving | Save::Saved(_))) {
            return false;
        }
        self.by_call.insert((agent.to_string(), call.to_string()), Save::Saving);
        true
    }

    /// The design a save under way came to, or the inner `None` if it failed; `None` until it is over.
    fn landed(&self, agent: &str, call: &str) -> Option<Option<String>> {
        match self.state(agent, call)? {
            Save::Saving => None,
            Save::Saved(design) => Some(Some(design.clone())),
            Save::Failed(_) => Some(None),
        }
    }

    /// Runs `open` with the design the page of `call` becomes, once its save lands; a failed save runs nothing.
    pub(crate) fn once_saved(agent: String, call: String, cx: &mut App, open: impl FnOnce(String, &mut App) + 'static) {
        let held: Rc<RefCell<Option<Subscription>>> = Rc::default();
        let (watch, mut open) = (held.clone(), Some(open));
        let sub = cx.observe_global::<Self>(move |cx| {
            let Some(design) = cx.global::<Self>().landed(&agent, &call) else { return };
            watch.take();
            if let Some((open, design)) = open.take().zip(design) {
                open(design, cx);
            }
        });
        held.replace(Some(sub));
    }

    pub(crate) fn finish(&mut self, agent: &str, call: &str, outcome: Result<String, String>) {
        let save = match outcome {
            Ok(design) => Save::Saved(design),
            Err(why) => Save::Failed(why),
        };
        self.by_call.insert((agent.to_string(), call.to_string()), save);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_is_saved_once_until_it_fails() {
        let mut saves = Saves::default();
        assert!(saves.begin("a1", "html_1"));
        assert!(!saves.begin("a1", "html_1"));
        saves.finish("a1", "html_1", Err("offline".into()));
        assert!(saves.begin("a1", "html_1"));
        saves.finish("a1", "html_1", Ok("d1".into()));
        assert_eq!(saves.state("a1", "html_1"), Some(&Save::Saved("d1".into())));
        assert!(!saves.begin("a1", "html_1"));
    }

    #[test]
    fn a_press_opens_only_the_design_its_save_came_to() {
        let mut saves = Saves::default();
        assert_eq!(saves.landed("a1", "html_1"), None);
        saves.begin("a1", "html_1");
        assert_eq!(saves.landed("a1", "html_1"), None);
        saves.finish("a1", "html_1", Err("offline".into()));
        assert_eq!(saves.landed("a1", "html_1"), Some(None));
        saves.finish("a1", "html_1", Ok("d1".into()));
        assert_eq!(saves.landed("a1", "html_1"), Some(Some("d1".into())));
    }

    #[test]
    fn a_chip_says_what_was_picked_and_a_wordless_one_whose_design_it_is_in() {
        let pick = |name: &str, text: &str| web::Element {
            url: crate::design::chip::url("local", "d1", 3),
            selector: name.into(),
            name: name.into(),
            text: text.into(),
            html: String::new(),
            width: 1,
            height: 1,
        };
        let mut saves = Saves::default();
        assert_eq!(Saves::chip(Some(&saves), &pick("img", "<img>")), Some(("Image", "<img>".into())), "before the library is read");
        saves.list(&[serde_json::from_value(serde_json::json!({"id": "d1", "title": "Kyoto landing page", "contentRev": 3})).unwrap()], &HashMap::new());
        let chip = |e: &web::Element| Saves::chip(Some(&saves), e);
        assert_eq!(chip(&pick("h1", "Kyoto")), Some(("Headline", "Kyoto".into())));
        assert_eq!(chip(&pick("button", "Plan a trip")), Some(("Button", "Plan a trip".into())));
        assert_eq!(chip(&pick("img", "<img>")), Some(("Image", "Kyoto landing page".into())));
        assert_eq!(chip(&pick("img", "A temple gate")), Some(("Image", "A temple gate".into())), "its alt text is its words");
        assert_eq!(chip(&web::Element { url: "https://a.dev/".into(), ..pick("h1", "Kyoto") }), None);
    }

    #[test]
    fn a_design_is_gone_only_once_the_library_was_read_without_it() {
        let mut saves = Saves::default();
        assert!(!saves.gone("d1", 60_000), "nothing is known before the library is read");
        let design = serde_json::from_value(serde_json::json!({"id": "d1", "projectId": "p1", "title": "Notes", "contentRev": 1})).unwrap();
        let names = HashMap::from([("p1".to_string(), "zoes".to_string())]);
        assert!(saves.list(&[design], &names));
        assert_eq!(saves.listed("d1"), Some(&Listed { title: "Notes".into(), project: Some("zoes".into()) }));
        assert!(!saves.gone("d1", 60_000));
        assert!(saves.gone("d2", 60_000));
        assert!(!saves.gone("d2", 1_000), "the library may not have caught up with the save");
        assert!(saves.list(&[], &names));
        assert!(!saves.list(&[], &names));
        assert!(saves.gone("d1", 60_000));
    }

    #[test]
    fn the_same_call_in_another_chat_is_its_own_page() {
        let mut saves = Saves::default();
        saves.begin("a1", "html_1");
        saves.finish("a1", "html_1", Ok("d1".into()));
        assert!(saves.begin("a2", "html_1"));
        assert_eq!(saves.state("a1", "html_1"), Some(&Save::Saved("d1".into())));
        assert_eq!(saves.state("a2", "html_1"), Some(&Save::Saving));
    }
}
