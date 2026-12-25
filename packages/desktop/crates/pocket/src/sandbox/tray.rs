//! What the composer's tray says of a sandbox: how its start goes, that it is paused, or that it is gone.

use super::{Act, work_line};
use agents::hosts::Link;
use agents::sandbox::{AGENT_LOGIN, Sandbox, State, Step};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use i18n::{t, tf};
use theme::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Mark {
    Spinner,
    Icon(&'static str),
    Failed,
}

/// The steps of a start by name, and the one it is at.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Steps {
    pub names: [String; 4],
    pub at: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Tray {
    pub mark: Mark,
    pub title: String,
    pub line: String,
    pub steps: Option<Steps>,
    /// The last one is the primary.
    pub buttons: Vec<(String, Act)>,
    pub dismiss: Option<Act>,
}

const STEPS: [Step; 4] = [Step::Creating, Step::SigningIn, Step::Copying, Step::Launching];

pub(crate) struct Names {
    pub project: String,
    pub agent: String,
}

fn steps(s: &Sandbox, names: &Names) -> Steps {
    let name = |step| match step {
        Step::Creating => t("Creating the machine").to_string(),
        Step::SigningIn => t("Signing in").to_string(),
        Step::Copying => tf("Copying {}", &[&names.project]),
        Step::Launching => tf("Starting {}", &[&names.agent]),
    };
    Steps { names: STEPS.map(name), at: STEPS.iter().position(|step| Some(*step) == s.step).unwrap_or(0) }
}

/// The tray over the composer of `s`'s session, or of the page that stands in for one not `listed` yet; none while the
/// sandbox just runs.
pub(crate) fn tray(s: &Sandbox, link: Option<&Link>, names: &Names, listed: bool, waits: bool, deleting: bool) -> Option<Tray> {
    let request = || s.request.clone();
    let plain = |mark, title: &str, line: String| Tray { mark, title: t(title).into(), line, steps: None, buttons: Vec::new(), dismiss: None };
    if deleting {
        return Some(plain(Mark::Spinner, "Deleting sandbox", String::new()));
    }
    let host = s.host.clone().unwrap_or_default();
    Some(match s.state {
        State::Starting => {
            let steps = steps(s, names);
            let line = format!("{} \u{b7} {}", steps.names[steps.at], tf("{} of {}", &[&(steps.at + 1).to_string(), &STEPS.len().to_string()]));
            Tray { steps: Some(steps), ..plain(Mark::Spinner, "Starting sandbox", line) }
        }
        State::Failed if waits => plain(Mark::Spinner, "Waiting for your browser…", tf("Finish signing in to {}", &[&names.agent])),
        State::Failed => {
            let go = if s.code.as_deref() == Some(AGENT_LOGIN) {
                (tf("Sign in to {}", &[&names.agent]), Act::SignIn(request()))
            } else {
                (t("Try again").into(), Act::Retry(request()))
            };
            let title = if s.code.is_some() { "Sandbox needs a sign-in" } else { "Couldn\u{2019}t start the sandbox" };
            let mark = if s.code.is_some() { Mark::Icon("info") } else { Mark::Failed };
            Tray { buttons: vec![(t("Delete").into(), Act::Delete(request())), go], ..plain(mark, title, s.reason.clone().unwrap_or_default()) }
        }
        State::Deleted => Tray {
            buttons: vec![(t("Continue in a new sandbox").into(), Act::Again(request()))],
            dismiss: Some(Act::Dismiss(request())),
            ..plain(Mark::Icon("package"), "Sandbox deleted", s.reason.clone().unwrap_or_else(|| t("Idle for 12 hours, with nothing left to push").into()))
        },
        State::Started if link == Some(&Link::Waking) => plain(Mark::Spinner, "Waking sandbox", t("Your code is as you left it").into()),
        State::Started if s.kept => {
            let work = s.work.and_then(work_line);
            let line = work.map_or_else(
                || t("Zoes couldn\u{2019}t check what isn\u{2019}t pushed after 12 hours idle").into(),
                |w| tf("{} not pushed after 12 hours idle", &[&w]),
            );
            let go = match s.agent.clone().filter(|_| listed) {
                Some(agent) => (t("Push").into(), Act::Push(agent)),
                None => (t("Wake now").into(), Act::Wake(host)),
            };
            Tray { buttons: vec![(t("Delete").into(), Act::Delete(request())), go], ..plain(Mark::Icon("moon"), "Sandbox kept", line) }
        }
        State::Started if link == Some(&Link::Asleep) => Tray {
            buttons: vec![(t("Wake now").into(), Act::Wake(host))],
            ..plain(Mark::Icon("moon"), "Sandbox paused", if listed { t("Your next message wakes it").into() } else { String::new() })
        },
        State::Started if !listed => plain(Mark::Spinner, "Opening sandbox", t("Connecting to its session").into()),
        State::Started => return None,
    })
}

fn step_row(i: usize, name: &str, at: usize) -> Div {
    let mark = match i.cmp(&at) {
        std::cmp::Ordering::Less => icon("check", 12., SUCCESS).into_any_element(),
        std::cmp::Ordering::Equal => ui::own_view("sandbox-step", || spinner("sandbox-step", 12., TEXT_2).into_any_element()).into_any_element(),
        std::cmp::Ordering::Greater => ui::dot(5., TEXT_6).into_any_element(),
    };
    div()
        .h(px(26.))
        .flex()
        .items_center()
        .gap(px(8.))
        .text_color(if i == at { TEXT } else { TEXT_3 })
        .child(div().size(px(14.)).flex().flex_none().items_center().justify_center().child(mark))
        .child(name.to_string())
}

/// `tray` drawn on the composer's top edge; `open` unfolds its steps and `fold` turns that.
pub(crate) fn view(
    tray: &Tray,
    open: bool,
    fold: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on: impl Fn(&Act, &mut Window, &mut App) + Clone + 'static,
) -> Div {
    let mark = match tray.mark {
        Mark::Spinner => ui::own_view("sandbox-tray", || spinner("sandbox-tray", 13., TEXT_2).into_any_element()).into_any_element(),
        Mark::Icon(name) => icon(name, 13., TEXT_2).into_any_element(),
        Mark::Failed => icon("circle-x", 13., FAILED).into_any_element(),
    };
    let last = tray.buttons.len().saturating_sub(1);
    let buttons = tray.buttons.iter().enumerate().map(|(i, (label, act))| {
        let (on, act) = (on.clone(), act.clone());
        ui::button(("sandbox-act", i), if i == last { ui::Variant::Secondary } else { ui::Variant::Ghost }, None, label.clone())
            .h(px(26.))
            .px(px(10.))
            .text_size(px(12.))
            .on_click(move |_, window, cx| on(&act, window, cx))
    });
    let dismiss = tray.dismiss.clone().map(|act| {
        let on = on.clone();
        ui::icon_button_sized("sandbox-dismiss", "x", 24., TEXT_3).on_click(move |_, window, cx| on(&act, window, cx))
    });
    let head = div()
        .id("sandbox-tray-head")
        .min_h(px(26.))
        .flex()
        .items_center()
        .gap(px(8.))
        .text_size(px(12.))
        .text_color(TEXT_2)
        .child(mark)
        .child(div().flex_none().font_weight(FontWeight::SEMIBOLD).text_color(TEXT).child(tray.title.clone()))
        .child(div().flex_1().min_w_0().truncate().child(tray.line.clone()))
        .children(buttons)
        .children(dismiss)
        .when(tray.steps.is_some(), |d| {
            d.mx(px(-6.)).px(px(6.)).rounded(px(7.)).cursor_pointer().hover(|s| s.bg(FILL_3)).child(ui::disclosure(open, 13., TEXT_4)).on_click(fold)
        });
    let steps = tray.steps.as_ref().filter(|_| open).map(|s| {
        let rows = s.names.iter().enumerate().map(|(i, name)| step_row(i, name, s.at));
        div().pt(px(4.)).flex().flex_col().text_size(px(12.)).children(rows)
    });
    crate::chat::composer::queue::surface().py(px(6.)).child(head).children(steps)
}

#[cfg(test)]
mod tests {
    use super::{Mark, Names, Tray, tray};
    use crate::sandbox::Act;
    use agents::hosts::Link;
    use agents::sandbox::{AGENT_LOGIN, Sandbox, State, Step, Work};

    fn names() -> Names {
        Names { project: "app".into(), agent: "Claude Code".into() }
    }

    fn started() -> Sandbox {
        Sandbox { request: "r1".into(), state: State::Started, host: Some("h".into()), agent: Some("h/a1".into()), ..Sandbox::default() }
    }

    fn shown(s: &Sandbox, link: Option<Link>) -> Option<Tray> {
        tray(s, link.as_ref(), &names(), true, false, false)
    }

    fn online() -> Link {
        Link::Online { version: "1".into(), uptime: 0 }
    }

    fn acts(t: &Tray) -> Vec<Act> {
        t.buttons.iter().map(|(_, a)| a.clone()).collect()
    }

    #[test]
    fn a_start_names_the_step_it_is_at() {
        let s = Sandbox { step: Some(Step::Copying), ..Sandbox::default() };
        let t = shown(&s, None).unwrap();
        assert_eq!((t.mark, t.line.as_str()), (Mark::Spinner, "Copying app \u{b7} 3 of 4"));
        assert_eq!(t.steps.unwrap().names[3], "Starting Claude Code");
    }

    #[test]
    fn a_failed_start_says_why_and_offers_another_try() {
        let s = Sandbox { state: State::Failed, reason: Some("Instabox has no room".into()), ..started() };
        let t = shown(&s, None).unwrap();
        assert_eq!((t.mark, t.line.as_str()), (Mark::Failed, "Instabox has no room"));
        assert_eq!(acts(&t), [Act::Delete("r1".into()), Act::Retry("r1".into())]);
    }

    #[test]
    fn a_start_that_needs_the_agents_sign_in_offers_that_until_the_browser_has_it() {
        let s = Sandbox { state: State::Failed, code: Some(AGENT_LOGIN.into()), ..started() };
        assert_eq!(acts(&shown(&s, None).unwrap()), [Act::Delete("r1".into()), Act::SignIn("r1".into())]);
        assert_eq!(tray(&s, None, &names(), false, true, false).unwrap().title, "Waiting for your browser…");
    }

    #[test]
    fn a_running_sandbox_has_no_tray_and_a_paused_one_offers_to_wake() {
        assert_eq!(shown(&started(), Some(online())), None);
        let t = shown(&started(), Some(Link::Asleep)).unwrap();
        assert_eq!((t.title.as_str(), acts(&t)), ("Sandbox paused", vec![Act::Wake("h".into())]));
        assert_eq!(shown(&started(), Some(Link::Waking)).unwrap().buttons, []);
    }

    #[test]
    fn a_kept_sandbox_counts_its_work_and_offers_to_push_it() {
        let s = Sandbox { kept: true, work: Some(Work { files: 1, commits: 2 }), ..started() };
        let t = shown(&s, Some(Link::Asleep)).unwrap();
        assert_eq!(t.line, "2 commits and 1 changed file not pushed after 12 hours idle");
        assert_eq!(acts(&t), [Act::Delete("r1".into()), Act::Push("h/a1".into())]);
        let unlisted = tray(&s, Some(&Link::Asleep), &names(), false, false, false).unwrap();
        assert_eq!(acts(&unlisted)[1], Act::Wake("h".into()), "its session can't take a message yet");
        assert!(shown(&Sandbox { work: None, ..s }, None).unwrap().line.contains("couldn\u{2019}t check"));
    }

    #[test]
    fn a_deleted_sandbox_offers_a_new_one_and_can_be_dismissed() {
        let t = shown(&Sandbox { state: State::Deleted, ..started() }, None).unwrap();
        assert_eq!((acts(&t), t.dismiss), (vec![Act::Again("r1".into())], Some(Act::Dismiss("r1".into()))));
    }

    #[test]
    fn a_sandbox_being_deleted_says_only_that() {
        assert_eq!(tray(&started(), None, &names(), true, false, true).unwrap().title, "Deleting sandbox");
    }
}
