//! The template gallery's plain logic: what the list shows for a search, how keys move through it, what "Use" opens and
//! what the detail pane says.

use crate::util::initials;
use agents::bots::TemplateInfo;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Entry {
    Blank,
    /// An index into the template list.
    Template(usize),
}

/// What the list shows for `query`: "Blank bot" first, then the templates that match, in pocketd's order.
pub(crate) fn entries(templates: &[TemplateInfo], query: &str) -> Vec<Entry> {
    let q = query.trim().to_lowercase();
    let hit = |s: &str| q.is_empty() || s.to_lowercase().contains(&q);
    let blank = hit("blank bot").then_some(Entry::Blank);
    let matching = templates
        .iter()
        .enumerate()
        .filter(|(_, t)| hit(&t.name) || (!q.is_empty() && hit(&t.description)) || t.members.iter().any(|m| !q.is_empty() && hit(&m.name)))
        .map(|(i, _)| Entry::Template(i));
    blank.into_iter().chain(matching).collect()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Nav {
    To(usize),
    Use(usize),
    Close,
}

pub(crate) fn nav(key: &str, ix: usize, total: usize) -> Option<Nav> {
    let last = total.saturating_sub(1);
    let ix = ix.min(last);
    match key {
        "up" if total > 0 => Some(Nav::To(if ix == 0 { last } else { ix - 1 })),
        "down" if total > 0 => Some(Nav::To(if ix >= last { 0 } else { ix + 1 })),
        "enter" if total > 0 => Some(Nav::Use(ix)),
        "escape" => Some(Nav::Close),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Target {
    NewBot,
    NewGroup,
}

/// A group needs two bots, so a one-member template makes a bot.
pub(crate) fn target(t: &TemplateInfo) -> Target {
    if t.members.len() == 1 { Target::NewBot } else { Target::NewGroup }
}

/// The row's second line: the description's first sentence, else who is in it.
pub(crate) fn line(t: &TemplateInfo) -> String {
    let d = t.description.trim();
    if !d.is_empty() {
        return match d.find(". ") {
            Some(end) => d[..=end].to_string(),
            None => d.to_string(),
        };
    }
    let names: Vec<&str> = t.members.iter().map(|m| m.name.as_str()).collect();
    match names.len() {
        0..=3 => names.join(", "),
        n => format!("{} and {} more", names[..3].join(", "), n - 3),
    }
}

pub(crate) fn origin(t: &TemplateInfo) -> &'static str {
    match t.source.as_str() {
        "user" => "Saved by you",
        _ => "Built in",
    }
}

fn plural(n: usize, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

/// What it brings: its bots (a group), skills, paused automations and the connectors it needs set up.
pub(crate) fn parts(t: &TemplateInfo) -> Vec<String> {
    let mut out = Vec::new();
    if t.members.len() > 1 {
        out.push(plural(t.members.len(), "bot"));
    }
    let skills: usize = t.members.iter().map(|m| m.skills.len()).sum();
    if skills > 0 {
        out.push(plural(skills, "skill"));
    }
    if t.automations > 0 {
        out.push(format!("{} (paused)", plural(t.automations, "automation")));
    }
    out.extend(t.connectors.iter().map(|c| format!("Needs {c}")));
    out
}

pub(crate) fn needs_setup(t: &TemplateInfo) -> bool {
    !t.connectors.is_empty()
}

/// Each member's tile letters: its initials, unless an earlier member already has them; then its first letter and the
/// next letter of its name that makes the pair unused (Designer "DE", DevOps "DV").
pub(crate) fn member_marks(names: &[&str]) -> Vec<String> {
    let mut taken: Vec<String> = Vec::new();
    for name in names {
        let base = initials(name);
        let word = name.rsplit('-').find(|w| !w.is_empty()).unwrap_or(name);
        let mut letters = word.chars().filter(|c| c.is_alphanumeric());
        let mark = match letters.next() {
            Some(first) if taken.contains(&base) => letters.map(|c| format!("{first}{c}").to_uppercase()).find(|m| !taken.contains(m)).unwrap_or(base),
            _ => base,
        };
        taken.push(mark);
    }
    taken
}

/// "What it does first": the first-run steps every bot takes, said by whoever greets.
pub(crate) fn first_job(t: &TemplateInfo) -> String {
    let lead = Some(&t.lead).filter(|k| !k.is_empty() && t.members.len() > 1).and_then(|k| t.members.iter().find(|m| &m.key == k)).map(|m| m.name.as_str());
    format!(
        "{} greets you in its Home chat, does one small real piece of work, then proposes skills, schedules (paused) and connectors for you to approve.",
        lead.unwrap_or("It")
    )
}

#[cfg(test)]
mod tests {
    use super::{Entry, Nav, Target, entries, first_job, line, member_marks, nav, origin, parts, target};
    use agents::bots::{TemplateInfo, TemplateMember};

    fn member(key: &str, name: &str, skills: usize) -> TemplateMember {
        TemplateMember { key: key.into(), name: name.into(), model: "opus".into(), skills: (0..skills).map(|i| format!("s{i}")).collect() }
    }

    fn house() -> TemplateInfo {
        TemplateInfo {
            id: "software-house".into(),
            name: "Software house".into(),
            source: "builtin".into(),
            lead: "pm".into(),
            members: vec![
                member("pm", "PM", 2),
                member("tech-lead", "Tech Lead", 1),
                member("designer", "Designer", 0),
                member("qa", "QA", 0),
                member("devops", "DevOps", 0),
            ],
            ..Default::default()
        }
    }

    fn seo() -> TemplateInfo {
        TemplateInfo {
            id: "tpl_seo".into(),
            name: "SEO watcher".into(),
            source: "user".into(),
            description: "Watches search rankings. Reports every morning.".into(),
            members: vec![member("seo", "SEO watcher", 2)],
            connectors: vec!["search-console".into()],
            automations: 1,
            ..Default::default()
        }
    }

    #[test]
    fn with_no_search_blank_bot_comes_first_then_every_template_in_order() {
        assert_eq!(entries(&[house(), seo()], ""), vec![Entry::Blank, Entry::Template(0), Entry::Template(1)]);
    }

    #[test]
    fn a_search_matches_names_descriptions_and_members_ignoring_case() {
        let all = [house(), seo()];
        assert_eq!(entries(&all, "SOFT"), vec![Entry::Template(0)]);
        assert_eq!(entries(&all, "rankings"), vec![Entry::Template(1)]);
        assert_eq!(entries(&all, "devops"), vec![Entry::Template(0)]);
        assert_eq!(entries(&all, "blank"), vec![Entry::Blank]);
        assert!(entries(&all, "zzz").is_empty());
    }

    #[test]
    fn arrows_wrap_enter_uses_and_escape_closes() {
        assert_eq!(nav("down", 2, 3), Some(Nav::To(0)));
        assert_eq!(nav("up", 0, 3), Some(Nav::To(2)));
        assert_eq!(nav("enter", 1, 3), Some(Nav::Use(1)));
        assert_eq!(nav("escape", 1, 3), Some(Nav::Close));
        assert_eq!(nav("enter", 0, 0), None);
        assert_eq!(nav("a", 0, 3), None);
    }

    #[test]
    fn a_one_member_template_makes_a_bot_and_a_bigger_one_a_group() {
        assert_eq!(target(&seo()), Target::NewBot);
        assert_eq!(target(&house()), Target::NewGroup);
    }

    #[test]
    fn a_row_says_its_description_first_sentence_else_who_is_in_it() {
        assert_eq!(line(&seo()), "Watches search rankings.");
        assert_eq!(line(&house()), "PM, Tech Lead, Designer and 2 more");
    }

    #[test]
    fn the_detail_says_where_it_comes_from_and_what_it_brings() {
        assert_eq!(origin(&house()), "Built in");
        assert_eq!(origin(&seo()), "Saved by you");
        assert_eq!(parts(&house()), vec!["5 bots", "3 skills"]);
        assert_eq!(parts(&seo()), vec!["2 skills", "1 automation (paused)", "Needs search-console"]);
    }

    #[test]
    fn members_whose_initials_collide_are_told_apart_by_the_next_letter_that_differs() {
        assert_eq!(member_marks(&["PM", "Tech Lead", "Designer", "QA", "DevOps"]), vec!["PM", "TE", "DE", "QA", "DV"]);
        assert_eq!(member_marks(&["Designer", "DevOps", "Developer"]), vec!["DE", "DV", "DL"]);
    }

    #[test]
    fn a_group_template_says_its_lead_greets_first() {
        assert!(first_job(&house()).starts_with("PM greets you in its Home chat"));
        assert!(first_job(&seo()).starts_with("It greets you in its Home chat"));
    }
}
