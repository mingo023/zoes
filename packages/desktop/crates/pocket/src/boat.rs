//! A Boat account on this Mac's pocketd: connecting it with an API key, and the cloud machines made on it, which
//! pocketd then links as hosts.

use crate::desktop::Desktop;
use crate::desktop::chrome::Overlay;
use agents::boat::{Account, Reply};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;

/// A `boat.*` verb waiting on its answer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Ask {
    Status,
    Connect,
    Disconnect,
    Create,
}

/// The account as pocketd last said, and the one verb under way; plain data, so it can be tested.
#[derive(Default, Debug, PartialEq)]
pub(crate) struct State {
    /// None until pocketd answers.
    pub account: Option<Account>,
    pub asked: Option<(String, Ask)>,
    pub error: Option<String>,
}

/// What an answer means for the fields beyond the state.
#[derive(Debug, PartialEq)]
pub(crate) enum Applied {
    Answered(Ask),
    /// A failed wake or sleep, which no form shows.
    Failed(String),
    Nothing,
}

impl State {
    pub fn ask(&mut self, request: String, ask: Ask) {
        self.asked = Some((request, ask));
        self.error = None;
    }

    pub fn busy(&self) -> Option<Ask> {
        self.asked.as_ref().map(|(_, a)| *a)
    }

    pub fn apply(&mut self, reply: Reply) -> Applied {
        let request = match &reply {
            Reply::Account { request, .. } | Reply::Done(request) | Reply::Failed { request, .. } => request.clone(),
        };
        let ask = self.asked.as_ref().filter(|(r, _)| *r == request).map(|(_, a)| *a);
        if ask.is_some() {
            self.asked = None;
        }
        match (reply, ask) {
            (Reply::Account { account, .. }, ask) => {
                self.account = Some(account);
                ask.map_or(Applied::Nothing, Applied::Answered)
            }
            (Reply::Failed { message, .. }, Some(_)) => {
                self.error = Some(message);
                Applied::Nothing
            }
            (Reply::Failed { message, .. }, None) => Applied::Failed(message),
            (Reply::Done(_), _) => Applied::Nothing,
        }
    }

    /// Takes the `host.update` that answers a create; true when it does.
    pub fn created(&mut self, request: &str) -> bool {
        let answers = self.asked.as_ref().is_some_and(|(r, a)| r == request && *a == Ask::Create);
        if answers {
            self.asked = None;
        }
        answers
    }
}

/// "plan_20 · $14.80 left", or what of it Boat said.
pub(crate) fn account_line(plan: Option<&str>, balance: Option<f64>) -> String {
    match (plan, balance) {
        (Some(plan), Some(b)) => format!("Connected \u{b7} {plan} \u{b7} ${b:.2} left"),
        (Some(plan), None) => format!("Connected \u{b7} {plan}"),
        (None, Some(b)) => format!("Connected \u{b7} ${b:.2} left"),
        (None, None) => "Connected".into(),
    }
}

/// What the size menu calls each of Boat's sizes; the bigger two need a bigger plan.
pub(crate) fn size_label(size: &str) -> &'static str {
    match size {
        "small" => "Small",
        "large" => "Large",
        "xlarge" => "X-Large",
        _ => "Standard",
    }
}

pub(crate) struct Boat {
    pub key: Entity<InputState>,
    pub name: Entity<InputState>,
    /// One of `agents::boat::SIZES`, for the next machine.
    pub size: &'static str,
    pub state: State,
}

impl Boat {
    pub fn new(window: &mut Window, cx: &mut Context<Desktop>) -> (Self, Vec<Subscription>) {
        let key = cx.new(|cx| InputState::new(window, cx).masked(true).placeholder("Boat API key"));
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("cloud-1"));
        let subs = vec![
            cx.subscribe_in(&key, window, |this, _, ev: &InputEvent, _, cx| match ev {
                InputEvent::PressEnter { .. } => this.boat_connect(cx),
                InputEvent::Change if this.fleet.boat.state.error.take().is_some() => cx.notify(),
                _ => {}
            }),
            cx.subscribe_in(&name, window, |this, _, ev: &InputEvent, _, cx| match ev {
                InputEvent::PressEnter { .. } => this.boat_create(cx),
                InputEvent::Change if this.fleet.boat.state.error.take().is_some() => cx.notify(),
                _ => {}
            }),
        ];
        (Self { key, name, size: "default", state: State::default() }, subs)
    }
}

impl Desktop {
    pub(crate) fn boat_status(&mut self) {
        if self.agents.boat_offered() {
            let request = self.outbox.local.boat_status();
            self.fleet.boat.state.ask(request, Ask::Status);
        }
    }

    /// Focuses the Boat field that comes next: the key until an account is connected, then the new machine's name.
    pub(crate) fn focus_boat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let b = &self.fleet.boat;
        let field = if b.state.account.as_ref().is_some_and(|a| a.connected) { &b.name } else { &b.key };
        field.update(cx, |f, cx| f.focus(window, cx));
    }

    pub(crate) fn boat_connect(&mut self, cx: &mut Context<Self>) {
        let key = self.fleet.boat.key.read(cx).value().trim().to_string();
        if key.is_empty() || self.fleet.boat.state.busy().is_some() {
            return;
        }
        let request = self.outbox.local.boat_connect(&key);
        self.fleet.boat.state.ask(request, Ask::Connect);
        cx.notify();
    }

    pub(crate) fn boat_disconnect(&mut self, cx: &mut Context<Self>) {
        let request = self.outbox.local.boat_disconnect();
        self.fleet.boat.state.ask(request, Ask::Disconnect);
        cx.notify();
    }

    pub(crate) fn boat_create(&mut self, cx: &mut Context<Self>) {
        let name = self.fleet.boat.name.read(cx).value().trim().to_string();
        if name.is_empty() || self.fleet.boat.state.busy().is_some() {
            return;
        }
        let request = self.outbox.local.boat_create(&name, self.fleet.boat.size);
        self.fleet.boat.state.ask(request, Ask::Create);
        cx.notify();
    }

    pub(crate) fn set_boat_size(&mut self, size: &str, cx: &mut Context<Self>) {
        if let Some(size) = agents::boat::SIZES.into_iter().find(|s| *s == size) {
            self.fleet.boat.size = size;
            cx.notify();
        }
    }

    pub(crate) fn wake_host(&mut self, id: &str) {
        self.outbox.local.host_wake(id);
    }

    /// Wakes Boat machine `host` if it sleeps, as opening it or sending to it is using it.
    pub(crate) fn wake_if_asleep(&mut self, host: &str) {
        if self.fleet.hosts.links.get(host) == Some(&agents::hosts::Link::Asleep) {
            self.wake_host(host);
        }
    }

    /// Wakes the asleep Boat machine that `agent` runs on.
    pub(crate) fn wake_for(&mut self, agent: &str) {
        if let Some(host) = hosts::session::untag(agent).0 {
            self.wake_if_asleep(host);
        }
    }

    pub(crate) fn sleep_host(&mut self, id: &str) {
        self.outbox.local.host_sleep(id);
    }

    pub(crate) fn on_boat(&mut self, reply: Reply, window: &mut Window, cx: &mut Context<Self>) {
        match self.fleet.boat.state.apply(reply) {
            Applied::Answered(Ask::Connect) => {
                self.fleet.boat.key.update(cx, |s, cx| s.set_value("", window, cx));
                if self.overlay == Some(Overlay::Boat) {
                    self.focus_boat(window, cx);
                }
            }
            Applied::Failed(message) => self.fail(message, cx),
            _ => {}
        }
        cx.notify();
    }

    /// The `host.update` for request `request`, when it answers a create: the name field empties for the next one.
    pub(crate) fn boat_created(&mut self, request: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.fleet.boat.state.created(request) {
            self.fleet.boat.name.update(cx, |s, cx| s.set_value("", window, cx));
            if self.overlay == Some(Overlay::Boat) {
                self.close_overlay(window, cx);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Applied, Ask, State, account_line};
    use agents::boat::{Account, Reply};

    fn connected() -> Account {
        Account { connected: true, plan: Some("plan_20".into()), balance: Some(14.8) }
    }

    #[test]
    fn an_answer_to_the_verb_under_way_ends_it_and_shows_the_account() {
        let mut s = State::default();
        s.ask("boat-1".into(), Ask::Connect);
        assert_eq!(s.busy(), Some(Ask::Connect));
        assert_eq!(s.apply(Reply::Account { request: "boat-1".into(), account: connected() }), Applied::Answered(Ask::Connect));
        assert_eq!((s.busy(), s.account), (None, Some(connected())));
    }

    #[test]
    fn a_refused_key_shows_under_the_form_and_a_failed_wake_does_not() {
        let mut s = State::default();
        s.ask("boat-1".into(), Ask::Connect);
        let refused = Reply::Failed { request: "boat-1".into(), message: "Boat didn\u{2019}t accept that key".into() };
        assert_eq!(s.apply(refused), Applied::Nothing);
        assert_eq!((s.busy(), s.error.as_deref()), (None, Some("Boat didn\u{2019}t accept that key")));
        let wake = Reply::Failed { request: "boat-2".into(), message: "Boat is down".into() };
        assert_eq!(s.apply(wake), Applied::Failed("Boat is down".into()));
    }

    #[test]
    fn an_older_answer_leaves_the_verb_under_way() {
        let mut s = State::default();
        s.ask("boat-2".into(), Ask::Create);
        assert_eq!(s.apply(Reply::Account { request: "boat-1".into(), account: Account::default() }), Applied::Nothing);
        assert_eq!(s.busy(), Some(Ask::Create));
        assert!(!s.created("boat-1"));
        assert!(s.created("boat-2"));
        assert_eq!(s.busy(), None);
    }

    #[test]
    fn asking_again_clears_the_last_error() {
        let mut s = State { error: Some("nope".into()), ..State::default() };
        s.ask("boat-3".into(), Ask::Create);
        assert_eq!(s.error, None);
    }

    #[test]
    fn the_account_line_says_what_boat_told() {
        assert_eq!(account_line(Some("plan_20"), Some(14.8)), "Connected \u{b7} plan_20 \u{b7} $14.80 left");
        assert_eq!(account_line(Some("plan_20"), None), "Connected \u{b7} plan_20");
        assert_eq!(account_line(None, None), "Connected");
    }
}
