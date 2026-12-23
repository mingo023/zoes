use crate::{Block, ToolCall, ToolKind, ToolStatus, Transcript};

/// Where a `design_save` stands: the design it came to by id once it has, or why it made none.
#[derive(Clone, Debug, PartialEq)]
pub enum DesignSave {
    Saving,
    Saved(String),
    Failed(String),
}

/// What `call` saved to Designs, if it is a `design_save`. One that failed to change a design already there is none, as
/// that design keeps its card.
pub fn design_save(call: &ToolCall) -> Option<DesignSave> {
    (design_tool(&call.name)? == "design_save").then_some(())?;
    match call.status {
        ToolStatus::Running => Some(DesignSave::Saving),
        ToolStatus::Ok => output(call, "designId").map(DesignSave::Saved),
        ToolStatus::Failed if input(call, "expectedDesignId").is_some() => None,
        ToolStatus::Failed => Some(DesignSave::Failed(call.output.clone().unwrap_or_default())),
    }
}

/// The name of a tool on designs, without the server's: Claude and Codex each put it before in their own way, and
/// transcripts from before the rename call the server `anywhere`.
pub fn design_tool(name: &str) -> Option<&str> {
    let tool = ["mcp__zoes__", "zoes.", "mcp__anywhere__", "anywhere."].iter().find_map(|server| name.strip_prefix(server))?;
    matches!(tool, "design_save" | "design_read" | "design_review").then_some(tool)
}

/// A string `call` came back with. Scanned for rather than parsed: a page read back can be cut short, and its fields come before it.
fn output(call: &ToolCall, key: &str) -> Option<String> {
    let out = call.output.as_deref()?;
    let at = out.find(&format!("\"{key}\":"))? + key.len() + 3;
    serde_json::Deserializer::from_str(&out[at..]).into_iter::<String>().next()?.ok()
}

fn input(call: &ToolCall, key: &str) -> Option<String> {
    let ToolKind::Other { input, .. } = &call.kind else { return None };
    serde_json::from_str::<serde_json::Value>(input).ok()?.get(key)?.as_str().map(str::to_string)
}

/// The design a call is about, from what it returned, else what it was asked for.
fn about(call: &ToolCall) -> Option<String> {
    output(call, "designId").or_else(|| input(call, "expectedDesignId"))
}

/// Describes a call on a design by the design's title, which a review doesn't say but an earlier call in `t` may.
pub(crate) fn titled(mut call: ToolCall, t: &Transcript) -> ToolCall {
    if design_tool(&call.name).is_none() {
        return call;
    }
    let earlier = |id: String| {
        let blocks = t.turns.iter().rev().flat_map(|turn| turn.blocks.iter().rev());
        blocks.filter_map(|b| if let Block::Tool(c) = b { Some(c) } else { None }).find_map(|c| match &c.kind {
            ToolKind::Other { description, .. } if design_tool(&c.name).is_some() && !description.is_empty() && about(c).as_ref() == Some(&id) => {
                Some(description.clone())
            }
            _ => None,
        })
    };
    let title = output(&call, "title").or_else(|| input(&call, "title")).or_else(|| about(&call).and_then(earlier));
    if let (ToolKind::Other { description, .. }, Some(title)) = (&mut call.kind, title) {
        *description = title;
    }
    call
}

/// The block among `blocks` whose card `call`, a later save of the same design, updates.
pub(crate) fn card_of(blocks: &[Block], call: &ToolCall) -> Option<usize> {
    design_save(call)?;
    let id = about(call)?;
    blocks.iter().position(|b| matches!(b, Block::Tool(c) if design_save(c).is_some() && output(c, "designId").as_ref() == Some(&id)))
}

/// Brings a design's card up to a later save of it: it waits while that runs, and keeps what it held if that fails.
pub(crate) fn update_card(card: &mut ToolCall, save: ToolCall) {
    card.status = if save.status == ToolStatus::Running { ToolStatus::Running } else { ToolStatus::Ok };
    if save.status == ToolStatus::Ok {
        (card.kind, card.output, card.duration_ms) = (save.kind, save.output, save.duration_ms);
    }
}

/// Puts back each card a later save left waiting when the turn ended without it.
pub(crate) fn settle(blocks: &mut [Block]) {
    for block in blocks {
        if let Block::Tool(c) = block
            && design_save(c) == Some(DesignSave::Saving)
            && c.output.is_some()
        {
            c.status = ToolStatus::Ok;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timeline::{Fold, fold};
    use agents::Item;
    use serde_json::{Value, json};

    fn items(list: Vec<Value>) -> Vec<Item> {
        let numbered = list.into_iter().enumerate().map(|(i, mut v)| {
            (v["seq"], v["id"]) = (json!(i + 1), json!(format!("i{i}")));
            serde_json::from_value(v).unwrap()
        });
        numbered.collect()
    }

    fn call(id: &str, tool: &str, input: Value, status: &str, output: Option<Value>) -> Value {
        let name = format!("mcp__zoes__{tool}");
        let mut v =
            json!({"kind": "tool", "call": {"toolUseId": id, "name": name, "detail": {"kind": "other", "name": name, "input": input}, "status": status}});
        if let Some(o) = output {
            v["call"]["output"] = json!(o.to_string());
        }
        v
    }

    fn first_save() -> Value {
        call("s1", "design_save", json!({"title": "Notes"}), "ok", Some(json!({"designId": "d1", "title": "Notes", "contentRev": 1, "created": true})))
    }

    fn later_save(status: &str) -> Value {
        let out = (status == "ok").then(|| json!({"designId": "d1", "title": "Release notes", "contentRev": 2, "created": false}));
        call("s2", "design_save", json!({"expectedDesignId": "d1", "expectedContentRev": 1}), status, out)
    }

    /// The calls of the last turn, folded at once and folded item by item, which must agree.
    fn calls(list: Vec<Value>) -> Vec<ToolCall> {
        let items = items(list);
        let whole = fold(&items);
        let (mut step, mut t) = (Fold::default(), Transcript::default());
        for n in 1..=items.len() {
            step.refold(&items[..n], &mut t);
        }
        assert_eq!(t, whole, "folding as it grows ends where folding at once does");
        let blocks = whole.turns.last().unwrap().blocks.iter();
        blocks.filter_map(|b| if let Block::Tool(c) = b { Some(c.clone()) } else { None }).collect()
    }

    fn description(c: &ToolCall) -> &str {
        if let ToolKind::Other { description, .. } = &c.kind { description } else { panic!("{c:?}") }
    }

    #[test]
    fn a_design_save_names_its_design_once_it_went_well_under_either_server_name() {
        let save = |name: &str, status, output: Option<&str>| {
            design_save(&ToolCall {
                id: "c".into(),
                name: name.into(),
                kind: ToolKind::Other { input: "{}".into(), description: String::new() },
                status,
                output: output.map(str::to_string),
                duration_ms: None,
                at: 0,
            })
        };
        let done = Some(r#"{"designId":"d1","title":"Notes","contentRev":1,"created":true}"#);
        for name in ["mcp__zoes__design_save", "zoes.design_save", "mcp__anywhere__design_save", "anywhere.design_save"] {
            assert_eq!(save(name, ToolStatus::Ok, done), Some(DesignSave::Saved("d1".into())), "{name}");
        }
        assert_eq!(save("mcp__zoes__design_save", ToolStatus::Running, None), Some(DesignSave::Saving));
        assert_eq!(save("mcp__zoes__design_save", ToolStatus::Failed, Some("too large")), Some(DesignSave::Failed("too large".into())));
        assert_eq!(save("mcp__zoes__design_save", ToolStatus::Ok, Some("cut")), None, "a save that names no design has no card");
        assert_eq!(save("mcp__other__design_save", ToolStatus::Ok, done), None, "only Zoes's own server keeps designs");
        assert_eq!(save("mcp__zoes__design_read", ToolStatus::Ok, done), None);
    }

    #[test]
    fn a_later_save_of_a_design_in_the_same_turn_updates_its_card() {
        let c = calls(vec![json!({"kind": "user", "text": "go"}), first_save(), later_save("running"), later_save("ok")]);
        assert_eq!(c.len(), 1);
        assert_eq!((c[0].id.as_str(), design_save(&c[0]), description(&c[0])), ("s1", Some(DesignSave::Saved("d1".into())), "Release notes"));
        let waiting = calls(vec![first_save(), later_save("running")]);
        assert_eq!((waiting.len(), design_save(&waiting[0])), (1, Some(DesignSave::Saving)));
    }

    #[test]
    fn a_later_save_that_fails_leaves_the_card_and_shows_its_own_row() {
        let c = calls(vec![first_save(), later_save("running"), later_save("error")]);
        assert_eq!(c.iter().map(|c| (c.id.as_str(), c.status)).collect::<Vec<_>>(), [("s1", ToolStatus::Ok), ("s2", ToolStatus::Failed)]);
        assert_eq!(description(&c[0]), "Notes");
    }

    #[test]
    fn a_turn_that_ends_mid_save_gives_the_card_its_design_back() {
        let c = calls(vec![first_save(), later_save("running"), json!({"kind": "result", "ok": false, "error": "stopped"})]);
        assert_eq!(design_save(&c[0]), Some(DesignSave::Saved("d1".into())));
    }

    #[test]
    fn another_design_or_another_turn_has_its_own_card() {
        let other = call("s3", "design_save", json!({"title": "Draft"}), "ok", Some(json!({"designId": "d2", "title": "Draft"})));
        assert_eq!(calls(vec![first_save(), other]).len(), 2);
        let next = calls(vec![first_save(), json!({"kind": "result", "ok": true}), json!({"kind": "user", "text": "larger"}), later_save("ok")]);
        assert_eq!(next.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["s2"]);
    }

    #[test]
    fn a_read_or_a_review_is_about_the_designs_title() {
        let mut read = call("r", "design_read", json!({}), "ok", None);
        read["call"]["output"] = json!(r#"{"designId":"d1","title":"Notes \"2\"","contentRev":1,"html":"<h1>cut sho"#);
        let review = call("v", "design_review", json!({"expectedDesignId": "d1"}), "ok", Some(json!({"status": "ok", "designId": "d1"})));
        let c = calls(vec![read, json!({"kind": "result", "ok": true}), json!({"kind": "user", "text": "look"}), review.clone()]);
        assert_eq!(description(&c[0]), "Notes \"2\"", "from the call before it, in an earlier turn too");
        assert_eq!(description(&calls(vec![review])[0]), "", "nothing said its title");
    }
}
