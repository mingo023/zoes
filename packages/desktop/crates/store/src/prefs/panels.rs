use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A panel the right-hand card or the dock beside the chat can show.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Sessions,
    Files,
    Changes,
    PullRequest,
    Browser,
    Terminal,
}

impl Side {
    pub const ALL: [Side; 6] = [Side::Sessions, Side::Files, Side::Changes, Side::PullRequest, Side::Browser, Side::Terminal];
}

/// The panels open on the right-hand card, in their tabs' order, the one shown, the widths the user dragged each to,
/// whether the card is expanded, and the one docked beside the chat. Whether the card shows at launch is `General::panel_open`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Panels {
    #[serde(deserialize_with = "crate::lenient")]
    pub open: Vec<Side>,
    #[serde(deserialize_with = "crate::lenient")]
    pub active: Option<Side>,
    #[serde(deserialize_with = "crate::lenient")]
    pub widths: BTreeMap<Side, f32>,
    #[serde(deserialize_with = "crate::lenient")]
    pub expanded: bool,
    #[serde(deserialize_with = "crate::lenient")]
    pub docked: Option<Side>,
    /// The shell the Terminal panel shows, by worktree path, so it stays out of the worktree's tabs across launches.
    #[serde(deserialize_with = "crate::lenient")]
    pub terminals: BTreeMap<String, String>,
}

impl Default for Panels {
    fn default() -> Self {
        Self { open: vec![Side::Sessions], active: Some(Side::Sessions), widths: BTreeMap::new(), expanded: false, docked: None, terminals: BTreeMap::new() }
    }
}

#[cfg(test)]
mod tests {
    use super::{Panels, Side};

    #[test]
    fn panels_saved_by_an_older_or_newer_build_still_load() {
        let p: Panels = serde_json::from_str(r#"{"open":["files","nope"],"active":"terminal","widths":{"browser":640}}"#).unwrap();
        assert_eq!(p.open, Vec::<Side>::new());
        assert_eq!(p.active, Some(Side::Terminal));
        assert_eq!(p.widths.get(&Side::Browser), Some(&640.));
        let round: Panels = serde_json::from_str(&serde_json::to_string(&Panels::default()).unwrap()).unwrap();
        assert_eq!(round, Panels::default());
    }
}
