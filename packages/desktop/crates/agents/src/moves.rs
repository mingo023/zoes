use serde::Deserialize;

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Held {
    pub id: String,
    pub text: String,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Move {
    pub request_id: String,
    pub agent_id: String,
    pub machine_id: String,
    pub machine_name: String,
    pub source_machine: String,
    pub source_name: String,
    pub source_path: String,
    pub provider: String,
    pub state: String,
    pub step: String,
    pub commits: usize,
    pub files: usize,
    pub bytes: i64,
    pub new_agent_id: String,
    pub new_path: String,
    pub reason: String,
    pub moved_at: i64,
    pub summary_only: bool,
    pub can_delete: bool,
    pub old_deleted: bool,
    pub needs_confirm: bool,
    pub held: Vec<Held>,
    pub asked_by: String,
    pub allowed_by: String,
}

impl Move {
    pub fn moving(&self) -> bool {
        matches!(self.state.as_str(), "packing" | "sending" | "opening")
    }
    pub fn waiting(&self) -> bool {
        self.state == "waiting"
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_daemons_saved_move_restores_the_waiting_note_and_held_messages() {
        let raw = include_str!("../../../../pocketd/internal/proto/testdata/golden/server/session_move_waiting.json");
        let frame: crate::event::Frame = serde_json::from_str(raw).unwrap();
        let event = crate::event::registry_event(&frame, raw).unwrap();
        let mut agents = crate::Agents::default();
        agents.apply(event);
        let moving = &agents.moves["move-1"];
        assert!(moving.waiting());
        assert!(!moving.moving());
        assert_eq!(moving.held[0].text, "Run the tests");
        assert!(crate::caps::CAPS.contains(&"session-move.v1"));
    }

    #[test]
    fn a_host_cannot_replace_the_coordinators_move_records() {
        let raw = include_str!("../../../../pocketd/internal/proto/testdata/golden/server/session_move_list.json");
        let frame: crate::event::Frame = serde_json::from_str(raw).unwrap();
        let event = crate::event::registry_event(&frame, raw).unwrap();
        let mut agents = crate::Agents::default();
        agents.apply_from(Some("vps"), event);
        assert!(agents.moves.is_empty());
        agents.apply(crate::event::registry_event(&frame, raw).unwrap());
        assert_eq!(agents.moves.len(), 1);
    }
}
