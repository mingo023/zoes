//! What is said in a bot's main chat and in its threads, and how that reads as a chat.

use crate::{Permission, Question};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};

/// Who wrote a message.
#[derive(Deserialize, Default, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum From {
    User,
    /// The agent of the chat the message is in.
    #[default]
    Bot,
    /// The main chat, writing in a thread.
    Main,
    /// Another thread.
    Thread,
    Automation,
    #[serde(other)]
    Unknown,
}

#[derive(Deserialize, Default, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Says {
    #[default]
    Text,
    /// Shows the threads the bot started in one turn.
    Threads,
    /// The bot passed something on to a thread.
    Passed,
    Ask,
    /// A thread's work ended without an answer.
    Ended,
    #[serde(other)]
    Unknown,
}

/// One message of a bot's main chat or of a thread. One that comes again with the same id changed.
#[derive(Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Message {
    pub id: String,
    pub seq: i64,
    /// The thread it was said in; empty in the main chat.
    pub thread_id: String,
    /// A thread's message that the main chat shows too.
    pub main: bool,
    pub from: From,
    pub kind: Says,
    /// The automation a message is from.
    pub title: String,
    pub text: String,
    /// Unix ms.
    pub at: i64,
    /// The threads it is about.
    pub thread_ids: Vec<String>,
    /// How many tool calls came before it.
    pub steps: usize,
    /// A thread's answer that the main chat was told of.
    pub told: bool,
    /// A message of the user's the bot didn't get, for the reason in `error`.
    pub unsent: bool,
    pub error: String,
    pub ask: Option<Permission>,
    pub closed: bool,
    pub answer: Option<Answer>,
}

/// How the user answered an ask; none on a closed one is an ask that went away.
#[derive(Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Answer {
    pub decision: String,
    pub option: String,
    pub message: String,
    pub answers: HashMap<String, String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// Said to the chat's agent.
    Right,
    Left,
}

impl Message {
    /// Whether it is a thread's answer, where `main` is whether the main chat shows it.
    pub fn answers(&self, main: bool) -> bool {
        main && self.kind == Says::Text && self.from == From::Bot && !self.thread_id.is_empty()
    }

    /// Whether it passed between a thread and the main chat or another thread, not to or from the user.
    pub fn relayed(&self, main: bool) -> bool {
        self.kind == Says::Passed || matches!(self.from, From::Main | From::Thread) || self.answers(main)
    }

    /// Whether it is a line that says how something ended: a permission that was answered, or a thread's own stop.
    fn is_line(&self, main: bool) -> bool {
        let answered = self.closed && self.ask.as_ref().is_some_and(|a| a.questions().is_empty());
        (self.kind == Says::Ask && answered) || (self.kind == Says::Ended && !main)
    }

    /// `None` for a line between the bubbles.
    fn side(&self, main: bool) -> Option<Side> {
        match self.from {
            _ if self.relayed(main) || self.is_line(main) => None,
            From::Automation => None,
            From::User => Some(Side::Right),
            _ => Some(Side::Left),
        }
    }

    /// Whether the chat has a row for it: what a thread was asked is on its card in the main chat.
    fn has_row(&self, main: bool) -> bool {
        self.kind != Says::Unknown && self.from != From::Unknown && !(main && self.from == From::Main)
    }

    /// What it asks, while that waits for the user.
    pub fn open_ask(&self) -> Option<&Permission> {
        self.ask.as_ref().filter(|_| self.kind == Says::Ask && !self.closed)
    }
}

/// The messages of a main chat or a thread that this desktop holds, oldest first.
#[derive(Default, Debug)]
pub struct Chat {
    pub messages: Vec<Message>,
    /// Whether there are messages before these.
    pub older: bool,
    /// Whether its newest page has come.
    pub loaded: bool,
    /// Goes up with each change to the messages.
    pub revision: u64,
    /// Asked for since this link opened.
    pub(crate) asked: bool,
    pub(crate) asked_older: bool,
}

impl Chat {
    /// Adds `m`, or puts it in the place of the one it changed.
    pub(crate) fn put(&mut self, m: Message) {
        let seq = m.seq;
        self.revision += 1;
        // What changes is nearly always the last.
        match self.messages.iter_mut().rev().find(|x| x.id == m.id) {
            Some(x) if x.seq == seq => *x = m,
            Some(x) => {
                *x = m;
                self.messages.sort_by_key(|m| m.seq);
            }
            None => {
                let at = self.messages.partition_point(|x| x.seq <= seq);
                self.messages.insert(at, m);
            }
        }
    }

    /// Takes the newest page, which stands for all held up to its last message: a link that was down may have missed some.
    pub(crate) fn newest(&mut self, page: Vec<Message>, older: bool) {
        let last = page.last().map_or(0, |m| m.seq);
        // What the user wrote is held as the newest until pocketd has it.
        let after: Vec<Message> = self.messages.drain(..).filter(|m| m.seq > last && !page.iter().any(|p| p.id == m.id)).collect();
        self.messages = page;
        after.into_iter().for_each(|m| self.put(m));
        (self.older, self.loaded, self.revision) = (older, true, self.revision + 1);
    }

    pub(crate) fn before(&mut self, page: Vec<Message>, older: bool) {
        self.asked_older = false;
        (self.older, self.revision) = (older, self.revision + 1);
        let first = self.messages.first().map_or(i64::MAX, |m| m.seq);
        self.messages.splice(0..0, page.into_iter().filter(|m| m.seq < first));
    }

    /// What the bot said or was told last in its main chat, for its row in the list.
    pub fn last_said(&self) -> Option<&Message> {
        self.messages.iter().rev().find(|m| m.kind == Says::Text && m.from != From::Automation && m.thread_id.is_empty())
    }

    /// What `thread` was started with, which comes with the main chat.
    pub fn brief(&self, thread: &str) -> Option<&Message> {
        self.messages.iter().find(|m| m.from == From::Main && m.thread_id == thread)
    }

    /// When its agent was last given work, in unix ms: another thread's word to it isn't any.
    pub fn asked_at(&self) -> Option<i64> {
        self.messages.iter().rev().find(|m| matches!(m.from, From::User | From::Main)).map(|m| m.at)
    }

    /// The ask of the thread `thread`, or of the main chat for "", that waits for the user.
    pub fn asks(&self, thread: &str) -> Option<&Permission> {
        self.messages.iter().rev().filter(|m| m.thread_id == thread).find_map(Message::open_ask)
    }
}

/// One row of a chat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Row {
    /// When the messages under it were said, in unix ms.
    Time(i64),
    /// The message `ix`.
    Said { ix: usize, gap: Gap },
    /// The threads' answers among the messages `first` to `last`, as one line.
    Answers { first: usize, last: usize, gap: Gap },
}

/// How far a row is from the one above.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gap {
    Wide,
    /// Under a thread's answer, which the row goes on from.
    After,
    /// Under a bubble of the same side.
    Near,
}

/// How long a silence is before the chat says the time again.
const PAUSE: i64 = 30 * 60_000;

/// How many answers in a row become one line.
const MANY: usize = 3;

/// The rows of a main chat, for `main`, or of a thread.
pub fn rows(messages: &[Message], main: bool) -> Vec<Row> {
    let mut rows = Vec::with_capacity(messages.len() + 1);
    let mut before: Option<&Message> = None;
    // Where the answers that end `rows` start.
    let mut run = 0;
    for (ix, m) in messages.iter().enumerate().filter(|(_, m)| m.has_row(main)) {
        let paused = before.is_none_or(|b| m.at - b.at >= PAUSE);
        if paused && m.at > 0 {
            rows.push(Row::Time(m.at));
        }
        let gap = match before.filter(|_| !paused) {
            Some(b) if b.answers(main) && m.from == From::Bot => Gap::After,
            Some(b) if m.side(main).is_some() && b.side(main) == m.side(main) => Gap::Near,
            _ => Gap::Wide,
        };
        if !m.answers(main) || gap != Gap::After {
            run = rows.len();
        }
        rows.push(Row::Said { ix, gap });
        before = Some(m);
        if m.answers(main) && (rows.len() - run >= MANY || matches!(rows[run], Row::Answers { .. })) {
            let (first, gap) = match rows[run] {
                Row::Said { ix, gap } | Row::Answers { first: ix, gap, .. } => (ix, gap),
                Row::Time(_) => unreachable!("a run starts at an answer"),
            };
            rows.truncate(run);
            rows.push(Row::Answers { first, last: ix, gap });
        }
    }
    rows
}

/// A row's name, the same while the messages around it change.
pub fn row_id(messages: &[Message], row: Row) -> String {
    match row {
        Row::Time(at) => format!("at {at}"),
        Row::Said { ix, .. } => messages[ix].id.clone(),
        Row::Answers { first, last, .. } => format!("{} to {}", messages[first].id, messages[last].id),
    }
}

/// What the user picked so far in an ask's questions, by the question's place.
#[derive(Default, Clone, Debug, PartialEq)]
pub struct Picks(BTreeMap<usize, Vec<String>>);

impl Picks {
    pub fn has(&self, question: usize, label: &str) -> bool {
        self.0.get(&question).is_some_and(|p| p.iter().any(|l| l == label))
    }

    /// Picks `label`, or takes it back where several can be picked.
    pub fn pick(&mut self, questions: &[Question], question: usize, label: &str) {
        let picked = self.0.entry(question).or_default();
        let multi = questions.get(question).is_some_and(|q| q.multi_select);
        match picked.iter().position(|l| l == label) {
            Some(at) if multi => _ = picked.remove(at),
            _ if multi => picked.push(label.into()),
            _ => *picked = vec![label.into()],
        }
        if picked.is_empty() {
            self.0.remove(&question);
        }
    }

    /// Answers the first question that has none with `text`, or the last one.
    pub fn write(&mut self, questions: &[Question], text: &str) {
        let at = (0..questions.len()).find(|q| !self.0.contains_key(q)).unwrap_or(questions.len().saturating_sub(1));
        self.0.insert(at, vec![text.into()]);
    }

    /// Each answer by its question, once every question has one.
    pub fn answers(&self, questions: &[Question]) -> Option<HashMap<String, String>> {
        questions.iter().enumerate().map(|(i, q)| Some((q.question.clone(), self.0.get(&i)?.join(", ")))).collect()
    }
}

/// Whether a pick answers `questions` at once, with nothing more to say.
pub fn answers_at_once(questions: &[Question]) -> bool {
    matches!(questions, [q] if !q.multi_select)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Choice;

    fn says(id: &str, seq: i64, from: From, at_min: i64) -> Message {
        Message { id: id.into(), seq, from, at: at_min * 60_000 + 1, ..Default::default() }
    }

    fn ids(c: &Chat) -> Vec<&str> {
        c.messages.iter().map(|m| m.id.as_str()).collect()
    }

    #[test]
    fn a_message_that_comes_again_takes_its_own_place() {
        let mut c = Chat::default();
        c.put(says("sent", i64::MAX, From::User, 0));
        c.put(says("a", 2, From::Bot, 0));
        c.put(Message { text: "more".into(), ..says("a", 2, From::Bot, 0) });
        c.put(says("sent", 1, From::User, 0));
        assert_eq!((ids(&c), c.messages[1].text.as_str()), (vec!["sent", "a"], "more"));
    }

    #[test]
    fn a_page_replaces_what_is_held_but_what_was_said_after_it() {
        let mut c = Chat::default();
        [says("gone", 1, From::Bot, 0), says("new", 9, From::Bot, 0), says("mine", i64::MAX, From::User, 0)].into_iter().for_each(|m| c.put(m));
        c.newest(vec![says("x", 7, From::Bot, 0), says("y", 8, From::Bot, 0)], true);
        assert_eq!((ids(&c), c.older), (vec!["x", "y", "new", "mine"], true));
        c.before(vec![says("w", 6, From::Bot, 0), says("x", 7, From::Bot, 0)], false);
        assert_eq!((ids(&c), c.older), (vec!["w", "x", "y", "new", "mine"], false));
    }

    #[test]
    fn neighbours_of_one_side_close_up_until_the_other_speaks_or_time_passes() {
        let list = [
            says("a", 1, From::User, 0),
            says("b", 2, From::Bot, 1),
            says("c", 3, From::Bot, 1),
            Message { kind: Says::Passed, ..says("d", 4, From::Bot, 1) },
            says("e", 5, From::Bot, 1),
            says("f", 6, From::Bot, 40),
        ];
        let near = |r: &Row| matches!(r, Row::Said { gap: Gap::Near, .. });
        let rows = rows(&list, true);
        assert_eq!(rows.iter().filter(|r| matches!(r, Row::Time(_))).count(), 2);
        let close: Vec<String> = rows.iter().filter(|r| near(r)).map(|r| row_id(&list, *r)).collect();
        assert_eq!(close, ["c"]);
    }

    #[test]
    fn a_line_that_says_how_something_ended_parts_the_bubbles_around_it() {
        let ask = Message { kind: Says::Ask, ask: Some(Permission::default()), ..says("b", 2, From::Bot, 0) };
        let near = |m: Message, main| {
            let list = [says("a", 1, From::Bot, 0), m, says("c", 3, From::Bot, 0)];
            rows(&list, main).iter().filter(|r| matches!(r, Row::Said { gap: Gap::Near, .. })).count()
        };
        assert_eq!(near(ask.clone(), true), 2);
        assert_eq!(near(Message { closed: true, ..ask }, true), 0);
        let ended = Message { kind: Says::Ended, ..says("b", 2, From::Bot, 0) };
        assert_eq!((near(ended.clone(), true), near(ended, false)), (2, 0));
    }

    fn of(thread: &str, m: Message) -> Message {
        Message { thread_id: thread.into(), main: true, ..m }
    }

    #[test]
    fn three_answers_in_a_row_become_one_line_and_two_stay_apart() {
        let answer = |id: &str, seq| of(id, says(id, seq, From::Bot, 0));
        let mut list = vec![says("u", 1, From::User, 0), answer("a", 2), answer("b", 3)];
        let said = |ix, gap| Row::Said { ix, gap };
        assert_eq!(rows(&list, true)[2..], [said(1, Gap::Wide), said(2, Gap::After)]);
        list.extend([of("x", says("brief", 4, From::Main, 0)), answer("c", 5), answer("d", 6), says("e", 7, From::Bot, 0), answer("f", 8)]);
        let got = rows(&list, true);
        assert_eq!(got[2..], [Row::Answers { first: 1, last: 5, gap: Gap::Wide }, said(6, Gap::After), said(7, Gap::Wide)]);
        list.push(Message { at: 40 * 60_000, ..answer("g", 9) });
        assert_eq!(rows(&list, true).last(), Some(&said(8, Gap::Wide)), "a pause parts them");
    }

    #[test]
    fn a_brief_is_a_line_in_its_thread_and_on_the_card_in_the_main_chat() {
        let brief = of("t", says("brief", 2, From::Main, 0));
        let list = [says("u", 1, From::User, 0), brief.clone(), of("t", says("a", 3, From::Bot, 0))];
        assert_eq!((rows(&list, true).len(), rows(&list, false).len()), (3, 4));
        assert!(brief.relayed(false) && list[2].relayed(true) && !list[2].relayed(false));
        let mut c = Chat::default();
        list.into_iter().for_each(|m| c.put(m));
        assert_eq!((c.brief("t"), c.brief("other")), (Some(&brief), None));
        assert_eq!(c.last_said().map(|m| m.id.as_str()), Some("u"), "a thread's words aren't the main chat's");
    }

    #[test]
    fn an_agent_works_since_the_user_or_the_main_chat_last_wrote() {
        let mut c = Chat::default();
        [says("a", 1, From::Main, 1), says("b", 2, From::User, 5), says("c", 3, From::Bot, 9), says("d", 4, From::Thread, 9)]
            .into_iter()
            .for_each(|m| c.put(m));
        assert_eq!(c.asked_at(), Some(5 * 60_000 + 1));
    }

    #[test]
    fn a_message_of_a_kind_made_later_is_left_out() {
        let later: Message = serde_json::from_str(r#"{"id":"m","from":"bot","kind":"poll"}"#).unwrap();
        assert_eq!((later.kind, rows(&[later], true).len()), (Says::Unknown, 0));
    }

    #[test]
    fn one_question_is_answered_by_a_pick_and_several_once_each_has_an_answer() {
        let q = |question: &str, multi_select| Question {
            question: question.into(),
            multi_select,
            options: ["A", "B"].map(|l| Choice { label: l.into(), ..Default::default() }).into(),
            ..Default::default()
        };
        assert!(answers_at_once(&[q("One?", false)]) && !answers_at_once(&[q("One?", true)]));
        let list = [q("One?", false), q("Two?", true)];
        let mut p = Picks::default();
        p.pick(&list, 1, "A");
        p.pick(&list, 1, "B");
        assert_eq!(p.answers(&list), None);
        p.write(&list, "neither");
        assert_eq!(p.answers(&list), Some([("One?".into(), "neither".into()), ("Two?".into(), "A, B".into())].into()));
        p.pick(&list, 0, "B");
        p.pick(&list, 1, "A");
        assert_eq!(p.answers(&list), Some([("One?".into(), "B".into()), ("Two?".into(), "B".into())].into()));
        p.pick(&list, 1, "B");
        assert_eq!(p.answers(&list), None);
    }

    #[test]
    fn an_ask_waits_in_its_own_chat_until_it_is_closed() {
        let ask = |id: &str, thread: &str, closed| Message {
            kind: Says::Ask,
            thread_id: thread.into(),
            closed,
            ask: Some(Permission { request_id: id.into(), ..Default::default() }),
            ..says(id, 1, From::Bot, 0)
        };
        let mut c = Chat::default();
        [ask("r1", "t1", true), ask("r2", "t1", false), ask("r3", "", true)].into_iter().for_each(|m| c.put(m));
        assert_eq!(c.asks("t1").map(|p| p.request_id.as_str()), Some("r2"));
        assert!(c.asks("").is_none());
    }
}
