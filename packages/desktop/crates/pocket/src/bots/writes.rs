//! Changes to bots on their way to pocketd: what each button says meanwhile, and what became of the ones refused or cut
//! off with the connection.

use super::tasks::{off, small};
use crate::desktop::Desktop;
use crate::desktop::chrome::Overlay;
use agents::{Agents, Outbox};
use gpui_kit::*;
use std::cell::RefCell;
use std::rc::Rc;
use theme::*;
use ui::Variant;

pub(crate) const CUT_OFF: &str = "The connection was lost.";
pub(crate) const CHECKING: &str = "Connection lost. Checking whether the change was saved.";

type Done = Rc<dyn Fn(&mut Desktop, &mut Window, &mut Context<Desktop>)>;
type Landed = Rc<dyn Fn(&Agents) -> bool>;

/// One change: what it is of, as "wake-au1/delete", what it does in "Couldn’t {what}", and how to send it.
#[derive(Clone)]
pub(crate) struct Write {
    key: String,
    what: String,
    send: Rc<dyn Fn(&Outbox) -> String>,
    sheet: Option<Overlay>,
    stays: bool,
    done: Option<Done>,
    landed: Option<Landed>,
}

impl Write {
    pub(crate) fn new(key: impl Into<String>, what: impl Into<String>, send: impl Fn(&Outbox) -> String + 'static) -> Self {
        Self { key: key.into(), what: what.into(), send: Rc::new(send), sheet: None, stays: false, done: None, landed: None }
    }

    pub(crate) fn key(&self) -> &str {
        &self.key
    }

    /// Made on `sheet`, which shuts once pocketd took it.
    pub(crate) fn on(mut self, sheet: Overlay) -> Self {
        self.sheet = Some(sheet);
        self
    }

    /// Leaves the sheet open once pocketd took it, for `then` to shut.
    pub(crate) fn stays(mut self) -> Self {
        self.stays = true;
        self
    }

    /// Does `done` once pocketd took it.
    pub(crate) fn then(mut self, done: impl Fn(&mut Desktop, &mut Window, &mut Context<Desktop>) + 'static) -> Self {
        self.done = Some(Rc::new(done));
        self
    }

    /// Tells from what pocketd holds whether it took this, when the connection dropped before it answered.
    pub(crate) fn landed(mut self, landed: impl Fn(&Agents) -> bool + 'static) -> Self {
        self.landed = Some(Rc::new(landed));
        self
    }
}

enum State {
    Sent(String),
    /// The connection dropped before the answer.
    Unsure,
    Failed(String),
}

/// What pocketd sends whole once it is back, in no fixed order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Fresh {
    Bots,
    Automations,
}

#[derive(Default)]
struct Log {
    all: Vec<(Write, State)>,
    /// What is still to come since the connection dropped.
    owed: Vec<Fresh>,
}

/// Whether `key` is `of`, or part of it.
fn within(key: &str, of: &str) -> bool {
    key.strip_prefix(of).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

impl Log {
    fn sent(&mut self, write: Write, request: String) {
        self.forget(&write.key);
        self.all.push((write, State::Sent(request)));
    }

    /// Takes pocketd's answer to `request`, giving back the change it was for.
    fn answered(&mut self, request: &str, error: Option<String>) -> Option<Write> {
        let at = self.all.iter().position(|(_, s)| matches!(s, State::Sent(id) if id == request))?;
        let (write, _) = self.all.remove(at);
        if let Some(why) = error {
            self.all.push((write.clone(), State::Failed(why)));
        }
        Some(write)
    }

    fn down(&self) -> bool {
        !self.owed.is_empty()
    }

    fn disconnected(&mut self, owed: Vec<Fresh>) {
        self.owed = owed;
        for (_, s) in self.all.iter_mut().filter(|(_, s)| matches!(s, State::Sent(_))) {
            *s = State::Unsure;
        }
    }

    /// Whether `came` was the last thing owed.
    fn caught_up(&mut self, came: Fresh) -> bool {
        let down = self.down();
        self.owed.retain(|o| *o != came);
        down && !self.down()
    }

    /// What pocketd holds came afresh. Gives back the changes `landed` finds there; one it doesn't, or can't tell of while
    /// a form still waits on it, failed. The rest show as they are.
    fn settle(&mut self, landed: impl Fn(&Write) -> Option<bool>) -> Vec<Write> {
        let mut done = Vec::new();
        for (write, state) in std::mem::take(&mut self.all) {
            match (&state, landed(&write)) {
                (State::Unsure, Some(true)) => done.push(write),
                (State::Unsure, None) if write.sheet.is_none() && write.done.is_none() => {}
                (State::Unsure, _) => self.all.push((write, State::Failed(CUT_OFF.into()))),
                _ => self.all.push((write, state)),
            }
        }
        done
    }

    fn pending(&self, of: &str) -> bool {
        self.all.iter().any(|(w, s)| within(&w.key, of) && !matches!(s, State::Failed(_)))
    }

    fn unsure(&self, of: &str) -> bool {
        self.all.iter().any(|(w, s)| within(&w.key, of) && matches!(s, State::Unsure))
    }

    fn failure(&self, of: &str) -> Option<(&Write, String)> {
        self.all.iter().find_map(|(w, s)| match s {
            State::Failed(why) if within(&w.key, of) => Some((w, format!("Couldn’t {}. {why}", w.what))),
            _ => None,
        })
    }

    fn forget(&mut self, of: &str) {
        self.all.retain(|(w, s)| !within(&w.key, of) || !matches!(s, State::Failed(_)));
    }
}

/// The changes under way, for Desktop and the views that show them.
#[derive(Clone)]
pub(crate) struct Writes {
    log: Rc<RefCell<Log>>,
    desktop: WeakEntity<Desktop>,
}

impl Writes {
    pub(super) fn new(cx: &Context<Desktop>) -> Self {
        Self { log: Rc::default(), desktop: cx.weak_entity() }
    }

    /// Whether this computer's pocketd can't be reached: what is sent then waits and goes out later, unasked.
    pub(crate) fn down(&self) -> bool {
        self.log.borrow().down()
    }

    pub(crate) fn pending(&self, of: &str) -> bool {
        self.log.borrow().pending(of)
    }

    pub(crate) fn failed(&self, of: &str) -> bool {
        self.log.borrow().failure(of).is_some()
    }

    /// Sends `write` from a view of its own.
    pub(crate) fn send(&self, write: Write, cx: &mut App) {
        _ = self.desktop.update(cx, |d, cx| d.write_bot(write, cx));
    }

    pub(crate) fn forget(&self, of: &str) {
        self.log.borrow_mut().forget(of);
    }

    /// `button`, taking a press unless pocketd can't be reached or a change of `of` is on its way.
    pub(crate) fn press(&self, of: &str, button: Stateful<Div>, on: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Stateful<Div> {
        if self.down() || self.pending(of) { off(button) } else { button.on_click(on) }
    }

    /// What the button for `key` says: `doing` while it is on its way.
    pub(crate) fn label(&self, key: &str, rest: &'static str, doing: &'static str) -> &'static str {
        if self.pending(key) { doing } else { rest }
    }

    /// Why the last change of `of` didn't happen, or that it isn't known yet.
    pub(crate) fn said(&self, of: &str) -> Option<Div> {
        let log = self.log.borrow();
        let line = |text: String, color: Token| div().text_size(px(13.)).line_height(px(19.)).text_color(color).child(text);
        if log.unsure(of) {
            return Some(line(CHECKING.into(), TEXT_2));
        }
        log.failure(of).map(|(_, said)| line(said, FAILED_TEXT))
    }

    /// What a sheet says over its buttons: that nothing can be sent, or what became of `key`.
    pub(crate) fn sheet_note(&self, key: &str) -> Option<Div> {
        let away = self.down() && !self.pending(key);
        if away { Some(offline(channel::this_machine!())) } else { self.said(key) }
    }

    /// What `said` says, for a row that gives it its own line.
    pub(crate) fn refusal(&self, of: &str) -> Option<String> {
        let log = self.log.borrow();
        if log.unsure(of) { Some(CHECKING.into()) } else { log.failure(of).map(|(_, said)| said) }
    }

    /// The same as a line of its own, with Retry.
    pub(crate) fn note(&self, of: &str) -> Option<Div> {
        let said = self.said(of)?.flex_1().min_w_0();
        let again = self.log.borrow().failure(of).map(|(w, _)| w.clone()).map(|write| {
            let writes = self.clone();
            let retry = small(SharedString::from(format!("{of}-retry")), Variant::Secondary, None, "Retry");
            self.press(of, retry, move |_, _, cx| writes.send(write.clone(), cx))
        });
        Some(div().px(px(10.)).py(px(6.)).flex().items_center().gap(px(8.)).child(said).children(again))
    }
}

/// Why nothing that needs `machine` can be done.
pub(super) fn offline(machine: &str) -> Div {
    div().text_size(px(13.)).line_height(px(19.)).text_color(TEXT_2).child(format!("{machine} is offline. Reconnect to make changes."))
}

impl Desktop {
    /// Sends `write`, unless pocketd can't be reached or the same one is on its way.
    pub(crate) fn write_bot(&mut self, write: Write, cx: &mut Context<Self>) {
        let writes = &self.bot_screens.writes;
        if writes.down() || writes.pending(&write.key) {
            return;
        }
        let request = (write.send)(&self.outbox.local);
        writes.log.borrow_mut().sent(write, request);
        cx.notify();
    }

    /// Takes pocketd's answer to a change sent here; false when it answers something else.
    pub(super) fn write_answered(&mut self, request: &str, error: Option<String>, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let answered = self.bot_screens.writes.log.borrow_mut().answered(request, error.clone());
        let Some(write) = answered else { return false };
        match error {
            None => self.write_done(write, window, cx),
            Some(why) if write.sheet.is_some() && write.sheet != self.overlay => {
                self.bot_screens.writes.forget(&write.key);
                self.fail(format!("Couldn’t {}. {why}", write.what), cx);
            }
            Some(_) => {}
        }
        cx.notify();
        true
    }

    fn write_done(&mut self, write: Write, window: &mut Window, cx: &mut Context<Self>) {
        if !write.stays && write.sheet.is_some() && write.sheet == self.overlay {
            self.close_overlay(window, cx);
        }
        if let Some(done) = write.done {
            done(self, window, cx);
        }
    }

    /// pocketd went away, and with it the answers to what was asked.
    pub(crate) fn bots_disconnected(&mut self, cx: &mut Context<Self>) {
        let automations = self.agents.automations_offered().then_some(Fresh::Automations);
        self.bot_screens.writes.log.borrow_mut().disconnected([Fresh::Bots].into_iter().chain(automations).collect());
        self.bot_screens.new_bot.update(cx, |f, cx| f.cut_off(cx));
        cx.notify();
    }

    /// Settles what a drop left unsure once all it hangs on came afresh.
    pub(crate) fn settle_writes(&mut self, came: Fresh, window: &mut Window, cx: &mut Context<Self>) {
        if !self.bot_screens.writes.log.borrow_mut().caught_up(came) {
            return;
        }
        let agents = &self.agents;
        let landed = self.bot_screens.writes.log.borrow_mut().settle(|w| w.landed.as_ref().map(|landed| landed(agents)));
        for write in landed {
            self.write_done(write, window, cx);
        }
        self.bot_screens.soul.update(cx, |s, cx| s.reconnected(cx));
        self.settle_new_bot(window, cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::{CUT_OFF, Fresh, Log, Write};

    fn write(key: &str) -> Write {
        Write::new(key, format!("change {key}"), |_| String::new())
    }

    fn said(w: &Log, of: &str) -> Option<String> {
        w.failure(of).map(|(_, said)| said)
    }

    #[test]
    fn a_refused_change_says_why_until_it_is_sent_again() {
        let mut w = Log::default();
        w.sent(write("a"), "r1".into());
        assert!(w.pending("a") && !w.pending("b"));
        assert!(w.answered("other", None).is_none());
        assert!(w.answered("r1", Some("No space.".into())).is_some());
        assert_eq!((w.pending("a"), said(&w, "a").as_deref()), (false, Some("Couldn’t change a. No space.")));
        w.sent(write("a"), "r2".into());
        assert_eq!((w.pending("a"), said(&w, "a")), (true, None));
        assert!(w.answered("r2", None).is_some());
        assert!(!w.pending("a"));
    }

    #[test]
    fn a_change_shows_at_what_it_is_of_and_not_at_a_longer_name() {
        let mut w = Log::default();
        w.sent(write("fact-1/keep"), "r1".into());
        assert!(w.pending("fact-1") && w.pending("fact-1/keep"));
        assert!(!w.pending("fact-1/forget") && !w.pending("fact-12") && !w.pending("fact"));
    }

    #[test]
    fn a_change_cut_off_is_settled_by_what_pocketd_holds() {
        let mut w = Log::default();
        for (i, key) in ["held", "lost", "switch"].into_iter().enumerate() {
            w.sent(write(key), format!("r{i}"));
        }
        w.sent(write("form").then(|_, _, _| {}), "r3".into());
        w.disconnected(vec![Fresh::Bots, Fresh::Automations]);
        assert!(w.down() && w.pending("held") && w.unsure("lost"));
        assert!(!w.caught_up(Fresh::Automations) && w.down(), "the bots are still to come");
        assert!(w.caught_up(Fresh::Bots) && !w.caught_up(Fresh::Bots));
        let landed = w.settle(|w| match w.key.as_str() {
            "held" => Some(true),
            "lost" => Some(false),
            _ => None,
        });
        assert_eq!(landed.iter().map(|w| w.key.as_str()).collect::<Vec<_>>(), ["held"]);
        assert!(!w.down() && !w.pending("held") && !w.pending("switch"));
        assert_eq!((said(&w, "held"), said(&w, "switch")), (None, None));
        assert_eq!(said(&w, "lost"), Some(format!("Couldn’t change lost. {CUT_OFF}")));
        assert_eq!(said(&w, "form"), Some(format!("Couldn’t change form. {CUT_OFF}")));
    }
}
