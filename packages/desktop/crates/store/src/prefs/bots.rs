use agents::bots::work::WorkNote;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// The Bots sidebar as this desktop arranges it; pocketd keeps which folder each bot is in.
#[derive(Serialize, Deserialize, Default, Debug, PartialEq, Clone)]
#[serde(default)]
pub struct Bots {
    pub enabled: bool,
    /// The bot pinned on top; `None` pins the oldest.
    pub main: Option<String>,
    /// Bot ids in the order the sidebar lists them; a bot missing here follows, oldest first.
    pub order: Vec<String>,
    /// Folder ids in the order the sidebar lists them; a folder missing here follows, oldest first.
    pub folders: Vec<String>,
    /// Folders shown shut.
    pub folded: BTreeSet<String>,
    /// The bots' welcome was shown on this desktop.
    pub welcomed: bool,
    /// Bots whose tasks raise no notification on this desktop.
    pub muted: BTreeSet<String>,
    /// What the owner wrote on a task and hasn't sent, by "bot/task".
    pub drafts: BTreeMap<String, TaskDraft>,
    pub new_task: NewTaskDraft,
}

#[derive(Serialize, Deserialize, Default, Debug, PartialEq, Clone)]
#[serde(default)]
pub struct TaskDraft {
    pub comment: String,
    /// What the bot should change, sent back with `notes`.
    pub back: String,
    pub notes: Vec<DraftNote>,
    /// The task as its owner saw it when they began `back` and `notes`: its round, and pocketd's revision of it.
    pub round: u32,
    pub revision: String,
}

/// A note on a line. Its `text` is what was added; empty until then.
#[derive(Serialize, Deserialize, Default, Debug, PartialEq, Clone)]
#[serde(default)]
pub struct DraftNote {
    #[serde(flatten)]
    pub note: WorkNote,
    /// What was typed since, not added yet.
    pub typed: Option<String>,
    /// pocketd's revision of the task whose code the line was in.
    pub revision: String,
}

/// The New task sheet as it was left.
#[derive(Serialize, Deserialize, Default, Debug, PartialEq, Clone)]
#[serde(default)]
pub struct NewTaskDraft {
    pub bot: String,
    /// The project's path.
    pub project: String,
    pub text: String,
    pub criteria: String,
}

#[cfg(test)]
mod tests {
    use super::{Bots, DraftNote, TaskDraft, WorkNote};

    #[test]
    fn a_tasks_drafts_come_back_after_a_restart_and_an_older_file_still_loads() {
        let note =
            WorkNote { branch_id: "bb_1".into(), path: "src/cart.ts".into(), side: "new".into(), line: 42, head: "c41d9aa".into(), ..Default::default() };
        let mut bots = Bots { enabled: true, ..Default::default() };
        let notes = vec![DraftNote { note, typed: Some("Round it".into()), revision: "9f2c".into() }];
        let draft = TaskDraft { back: "Keep guests".into(), notes, round: 2, revision: "9f2c".into(), ..Default::default() };
        bots.drafts.insert("bot-1/bt_1".into(), draft);
        bots.new_task.text = "Fix the cart".into();
        assert_eq!(serde_json::from_slice::<Bots>(&serde_json::to_vec(&bots).unwrap()).unwrap(), bots);
        let old: Bots = serde_json::from_str(r#"{"enabled":true,"welcomed":true}"#).unwrap();
        assert_eq!((old.enabled, old.drafts.len()), (true, 0));
    }
}
