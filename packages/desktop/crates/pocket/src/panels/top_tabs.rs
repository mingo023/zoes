use super::frame::BarFrame;
use super::top_bar::Face;
use crate::desktop::Desktop;
use crate::util::tilde;
use gpui_kit::*;
use std::path::Path;
use theme::*;
use workspace::tree::Tree;
use workspace::{Doc, Tab, Workspace};

/// What a top tab says: the tab it is named after, and the tab its second line names. A workspace holding a terminal is named after the focused one, else its first, even behind another tab; without one, a focused doc leads in a split and the first other tab shown follows.
pub(crate) fn copy(t: &Tree<Tab>) -> (Option<&Tab>, Option<&Tab>) {
    let focused = t.focused().active();
    let term = |tab: &&Tab| matches!(tab, Tab::Term(_));
    if let Some(tab) = focused.filter(term).or_else(|| t.panes().into_iter().flat_map(|p| p.tabs.iter()).find(term)) {
        return (Some(tab), None);
    }
    let shown: Vec<&Tab> = t.panes().into_iter().filter_map(|p| p.active()).collect();
    if shown.len() < 2 {
        return (focused, None);
    }
    let first = |doc: bool| shown.iter().copied().find(|tab| matches!(tab, Tab::Doc(_)) == doc);
    match focused {
        Some(tab @ Tab::Doc(_)) => (Some(tab), first(false)),
        Some(tab @ Tab::Term(_)) => (Some(tab), first(true)),
        _ => (first(false).or(focused), first(true)),
    }
}

impl Desktop {
    pub(super) fn bar_frame(&self, tree: &str, pad: f32, toggle: Option<Stateful<Div>>, cx: &mut Context<Self>) -> BarFrame {
        let w = &self.workspaces.read(cx)[tree];
        let (at, closable) = (w.at, !w.others.is_empty());
        let tabs = w.tops().into_iter().enumerate().map(|(i, t)| self.top_face(w, i, t, cx)).collect();
        BarFrame { at, closable, tabs, pad, toggle, open_in: self.open_in_button(cx), pills: self.bar_pills(tree, cx) }
    }

    /// The worktree's branch and its PR, at the bar's right end.
    fn bar_pills(&self, tree: &str, cx: &App) -> Vec<AnyElement> {
        let pill = |id: &'static str| div().id(id).h(px(26.)).px(px(10.)).flex().flex_none().items_center().gap(px(6.)).rounded(px(7.)).bg(FILL_1);
        let branch = self.repo(cx).map(|r| {
            pill("bar-branch")
                .max_w(px(240.))
                .child(icon("branch", 12., TEXT_3))
                .child(div().min_w_0().truncate().text_size(px(12.)).text_color(TEXT_2).child(r.branch.clone()))
                .into_any_element()
        });
        let pr = self.prs.get(tree).map(|pr| {
            let color = self.pr_verdict(tree, pr, cx).0;
            pill("bar-pr").child(ui::dot(6., color)).child(crate::git_ui::pull_requests::chip("bar-pr-chip", pr, TEXT_2)).into_any_element()
        });
        branch.into_iter().chain(pr).collect()
    }

    fn top_face(&self, w: &Workspace, i: usize, t: &Tree<Tab>, cx: &App) -> Face {
        let ink = if i == w.at { TEXT } else { TEXT_3 };
        let (head, meta) = copy(t);
        let panes = t.panes().len();
        let agent = [head, meta].into_iter().flatten().find_map(|tab| match tab {
            Tab::Term(id) => self.summary(id),
            _ => None,
        });
        let menu = agent.filter(|a| (self.chat_shown(&a.terminal_id) && self.can_fork(a)) || self.can_hand_off()).map(|a| a.id.clone());
        let lead = match (agent, head) {
            (Some(a), _) => provider_icon(&a.provider, 14., ink).into_any_element(),
            (None, Some(Tab::Doc(Doc::Commit(_)))) => icon("diff-multiple", 14., ink).into_any_element(),
            (
                None,
                Some(Tab::Doc(Doc::File(p) | Doc::Diff(p) | Doc::CommitFile { path: p, .. } | Doc::PrFile { path: p, .. } | Doc::CompareFile { path: p, .. })),
            ) => file_icon(p, false, false, 14.).into_any_element(),
            (None, Some(Tab::Web(_))) => icon("globe", 14., TEXT_3).into_any_element(),
            _ => icon("prompt", 14., TEXT_3).into_any_element(),
        };
        let italic = matches!(head, Some(Tab::Doc(d)) if w.preview.as_ref() == Some(d));
        let meta = match (meta, head) {
            (Some(m), _) => self.tab_text(m, cx),
            (None, Some(h @ Tab::Term(_))) => match self.repo(cx) {
                Some(r) => format!("{} · {}", self.tab_kind(h, cx), r.branch),
                None => self.tab_kind(h, cx),
            },
            _ if panes > 1 => format!("{panes} panes"),
            (None, Some(h)) => self.tab_kind(h, cx),
            (None, None) => String::new(),
        };
        Face { lead, title: head.map(|h| self.tab_text(h, cx)).unwrap_or_default(), meta, italic, menu }
    }

    /// What kind of tab a lone tab is: its agent, a terminal, the folder of its file, its changes, or a page.
    fn tab_kind(&self, tab: &Tab, cx: &App) -> String {
        match tab {
            Tab::Term(id) => self.summary(id).map_or_else(
                || "Terminal".to_string(),
                |a| {
                    let name = self.agent_name(&a.provider);
                    self.handoff_tab(&a.id, &name, cx).unwrap_or(name)
                },
            ),
            Tab::Doc(Doc::File(p)) => {
                let dir = Path::new(p).parent().unwrap_or(Path::new(""));
                match self.explore_root(cx).map(|root| dir.strip_prefix(root).map(Path::to_path_buf)) {
                    Some(Ok(rel)) if rel.as_os_str().is_empty() => self.project.as_deref().map(|p| self.repo_name(p)).unwrap_or_default(),
                    Some(Ok(rel)) => rel.to_string_lossy().into_owned(),
                    _ => tilde(&dir.to_string_lossy()),
                }
            }
            Tab::Doc(_) => "Changes".to_string(),
            Tab::Web(_) => "Browser".to_string(),
            Tab::Panel(panel) => super::tab_face::panel_label(*panel).to_string(),
        }
    }

    /// Shows top tab `i`, and what its focused pane shows.
    pub(super) fn switch_top(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tree) = self.place(cx) else { return };
        let (p, a) = self.workspace(&tree, cx, |w| {
            w.switch(i);
            (w.tree.focused, w.tree.focused().active)
        });
        self.select_tab(p, a, window, cx);
        self.load_active(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::copy;
    use workspace::tree::{Edge, Tree};
    use workspace::{Doc, Tab};

    fn term(id: &str) -> Tab {
        Tab::Term(id.into())
    }

    fn file(p: &str) -> Tab {
        Tab::Doc(Doc::File(p.into()))
    }

    #[test]
    fn a_lone_pane_is_named_after_what_it_shows() {
        let t = Tree::lone(0, term("a"));
        assert_eq!(copy(&t), (Some(&term("a")), None));
    }

    #[test]
    fn a_workspace_is_named_after_its_terminal_even_when_a_file_is_focused() {
        let mut t = Tree::lone(0, term("a"));
        t.split(0, Edge::Right, file("/x.md"));
        assert_eq!(copy(&t), (Some(&term("a")), None));
    }

    #[test]
    fn a_terminal_behind_another_tab_still_names_the_workspace() {
        let mut t = Tree::lone(0, term("a"));
        t.push(0, file("/x.md"));
        assert_eq!(copy(&t), (Some(&term("a")), None));
    }

    #[test]
    fn of_several_terminals_the_focused_one_names_the_workspace() {
        let mut t = Tree::lone(0, term("a"));
        t.split(0, Edge::Right, term("b"));
        assert_eq!(copy(&t), (Some(&term("b")), None));
    }

    #[test]
    fn without_a_terminal_a_focused_file_leads_and_the_other_tab_follows() {
        let mut t = Tree::lone(0, Tab::Web(1));
        t.split(0, Edge::Right, file("/x.md"));
        assert_eq!(copy(&t), (Some(&file("/x.md")), Some(&Tab::Web(1))));
    }
}
