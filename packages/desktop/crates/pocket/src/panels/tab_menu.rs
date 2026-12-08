use super::frame::{AgentRow, NewTab};
use super::{Panels, PanelsEvent};
use crate::desktop::Desktop;
use agents::Summary;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;
use workspace::Place;

/// The last model seen for `provider`, as a short label.
pub fn model_hint(list: &[Summary], provider: &str) -> Option<String> {
    let latest = list.iter().filter(|a| a.provider == provider && a.model.is_some()).max_by_key(|a| a.updated_at)?;
    Some(agents::model_label(latest))
}

impl Desktop {
    pub fn model_hint(&self, provider: &str) -> Option<String> {
        model_hint(&self.agents.list, provider)
    }
}

/// Whether a menu row named `name` matches what was typed, every word of it, in any case.
fn matches(query: &str, name: &str) -> bool {
    let name = name.to_lowercase();
    query.split_whitespace().all(|w| name.contains(&w.to_lowercase()))
}

impl Panels {
    pub(super) fn tab_menu_view(&self, place: Place, rows: Option<&NewTab>, cx: &mut Context<Self>) -> Stateful<Div> {
        let (branch, agents, panels) = rows.map_or((String::new(), &[][..], &[][..]), |r| (r.branch.clone(), r.agents.as_slice(), r.panels.as_slice()));
        let query = self.search.as_ref().map(|s| s.read(cx).value().to_string()).unwrap_or_default();
        let item = |id: ElementId, lead: AnyElement, label: String, hint: Option<String>, end: Option<AnyElement>| {
            div()
                .id(id)
                .h(px(32.))
                .px(px(8.))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(9.))
                .rounded(px(6.))
                .cursor_pointer()
                .text_size(px(13.))
                .hover(|s| s.bg(FILL_2))
                .child(div().w(px(16.)).flex().flex_none().justify_center().child(lead))
                .child(div().flex_1().flex().whitespace_nowrap().child(label).children(hint.map(|h| div().ml(px(7.)).text_color(TEXT_3).child(h))))
                .children(end)
        };
        let heading = |text: &str, tail: Option<String>| {
            div()
                .pt(px(4.))
                .px(px(8.))
                .pb(px(6.))
                .flex()
                .text_size(px(11.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(TEXT_3)
                .child(text.to_string())
                .children(tail.map(|t| div().font_family(MONO).font_weight(FontWeight::MEDIUM).child(t)))
        };
        let mut sessions = Vec::new();
        if matches("New chat", &query) || query.is_empty() {
            sessions.push(
                item("tab-menu-chat".into(), icon("comment", 14., TEXT_2).into_any_element(), "New chat".into(), None, None).on_click(cx.listener(
                    move |this, _: &ClickEvent, _, cx| {
                        this.menu = None;
                        cx.emit(PanelsEvent::NewChat(place));
                    },
                )),
            );
        }
        for row in agents.iter().filter(|r| matches(&query, &format!("{} {}", r.name, r.hint.clone().unwrap_or_default()))) {
            let provider = row.provider;
            sessions.push(
                item(format!("tab-menu-{provider}").into(), provider_icon(provider, 14., TEXT).into_any_element(), row.name.clone(), row.hint.clone(), None).on_click(
                    cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.menu = None;
                        cx.emit(PanelsEvent::NewAgent(provider, place));
                    }),
                ),
            );
        }
        let panel_rows: Vec<Stateful<Div>> = panels
            .iter()
            .filter(|r| matches(&query, crate::panels::tab_face::panel_label(r.panel)))
            .map(|r| {
                let panel = r.panel;
                let end = if r.open {
                    icon("check", 13., TEXT).into_any_element()
                } else {
                    div().text_size(px(11.5)).text_color(TEXT_4).child(r.key.clone().unwrap_or_default()).into_any_element()
                };
                item(
                    format!("tab-menu-panel-{}", panel.key()).into(),
                    icon(crate::panels::tab_face::panel_icon(panel), 14., TEXT_2).into_any_element(),
                    crate::panels::tab_face::panel_label(panel).into(),
                    None,
                    Some(end),
                )
                .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| cx.emit(PanelsEvent::Panel(panel, place))))
            })
            .collect();
        let search = self.search.as_ref().map(|s| {
            div()
                .h(px(32.))
                .px(px(8.))
                .mb(px(4.))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(8.))
                .border_b(px(0.5))
                .border_color(SEPARATOR)
                .child(icon("search", 13., TEXT_3))
                .child(div().flex_1().min_w_0().child(gpui_kit::component::input::Input::new(s).appearance(false).p_0().text_size(px(13.))))
        });
        let (has_sessions, has_panels) = (!sessions.is_empty(), !panel_rows.is_empty());
        ui::pop(div().id("tab-menu"))
            .w(px(280.))
            .p(px(6.))
            .flex()
            .flex_col()
            .gap(px(1.))
            .children(search)
            .when(has_sessions, |d| d.child(heading("New session in ", Some(branch.clone()))).children(sessions))
            .when(has_sessions && has_panels, |d| d.child(div().h(px(0.5)).my(px(4.)).mx(px(6.)).bg(SEPARATOR)))
            .when(has_panels, |d| d.child(heading("Panels", None)).children(panel_rows))
            .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| {
                this.menu = None;
                cx.notify();
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::model_hint;
    use agents::Summary;

    fn agent(provider: &str, model: Option<&str>, updated_at: i64) -> Summary {
        Summary { provider: provider.into(), model: model.map(String::from), updated_at, ..Default::default() }
    }

    #[test]
    fn the_model_hint_is_the_last_model_the_provider_used() {
        let list = [agent("claude", Some("claude-opus-4-1"), 2), agent("claude", Some("claude-sonnet-4-5"), 1), agent("codex", Some("gpt-5"), 3)];
        assert_eq!(model_hint(&list, "claude").as_deref(), Some("Opus 4.1"));
    }

    #[test]
    fn agents_that_have_not_reported_a_model_give_no_hint() {
        let list = [agent("claude", Some("claude-opus-4-1"), 1), agent("claude", None, 2), agent("codex", None, 3)];
        assert_eq!(model_hint(&list, "claude").as_deref(), Some("Opus 4.1"));
        assert_eq!(model_hint(&list, "codex"), None);
    }
}

#[cfg(test)]
mod menu_tests {
    use super::matches;

    #[test]
    fn a_menu_row_matches_when_each_typed_word_is_in_its_name() {
        assert!(matches("", "Files") && matches("pull req", "Pull request") && matches("FILE", "Files"));
        assert!(!matches("pull files", "Pull request"));
    }
}
