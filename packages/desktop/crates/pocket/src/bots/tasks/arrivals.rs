//! What came to the open task since its page last drew, so only that moves in.

use agents::bots::work::{TaskKey, WorkTask};
use std::time::{Duration, Instant};

pub(super) const STEPS: Duration = Duration::from_millis(240);

#[derive(Clone, Debug, PartialEq)]
struct Seen {
    task: TaskKey,
    asks: Vec<String>,
    handin: String,
    step: String,
    reason: String,
}

#[derive(Default)]
pub(super) struct Arrivals {
    seen: Option<Seen>,
    ask: Option<(String, Instant)>,
    handin: Option<Instant>,
    /// When the live step last changed, and how often it did.
    step: Option<Instant>,
    pub steps: usize,
    /// When a branch failure last came, and how many did before it.
    trouble: Option<Instant>,
    pub troubles: usize,
}

impl Arrivals {
    pub(super) fn look(&mut self, task: &TaskKey, page: &WorkTask, at: Instant) {
        let now = Seen {
            task: task.clone(),
            asks: page.asks.iter().map(|a| a.request_id.clone()).collect(),
            handin: page.handin.as_ref().map(|h| h.id.clone()).unwrap_or_default(),
            step: page.latest.as_ref().map(|l| l.text.clone()).unwrap_or_default(),
            reason: page.row.reason.clone(),
        };
        match self.seen.replace(now.clone()) {
            Some(was) if was.task == *task => {
                if let Some(new) = now.asks.iter().find(|a| !was.asks.contains(a)) {
                    self.ask = Some((new.clone(), at));
                }
                if now.handin != was.handin && !now.handin.is_empty() {
                    self.handin = Some(at);
                }
                // A fade still running takes the new text with it.
                if now.step != was.step && !self.step.is_some_and(|t| at.duration_since(t) < STEPS) {
                    (self.step, self.steps) = (Some(at), self.steps + 1);
                }
                if now.reason != was.reason {
                    self.trouble = now.reason.starts_with("branch_").then_some(at);
                    self.troubles += usize::from(self.trouble.is_some());
                }
            }
            _ => (self.ask, self.handin, self.step, self.trouble) = Default::default(),
        }
    }

    pub(super) fn ask(&self, request: &str, within: Duration) -> bool {
        self.ask.as_ref().is_some_and(|(r, at)| r == request && at.elapsed() < within)
    }

    pub(super) fn trouble(&self, within: Duration) -> bool {
        self.trouble.is_some_and(|at| at.elapsed() < within)
    }

    /// The page is opened anew, so nothing on it is news.
    pub(super) fn forget(&mut self) {
        self.seen = None;
    }

    pub(super) fn handin(&self, within: Duration) -> bool {
        self.handin.is_some_and(|at| at.elapsed() < within)
    }

    pub(super) fn step(&self, within: Duration) -> bool {
        self.step.is_some_and(|at| at.elapsed() < within)
    }
}

#[cfg(test)]
mod tests {
    use super::{Arrivals, Duration, Instant, STEPS, TaskKey, WorkTask};
    use agents::bots::work::{WorkAsk, WorkHandin, WorkLatest, WorkRow};

    #[test]
    fn steps_close_together_share_one_fade() {
        let page = |step: &str| WorkTask { latest: Some(WorkLatest { text: step.into(), ..Default::default() }), ..Default::default() };
        let (task, start) = (TaskKey::new("b", "1"), Instant::now());
        let mut seen = Arrivals::default();
        for (step, after) in [("Reading", Duration::ZERO), ("One", Duration::ZERO), ("Two", STEPS / 2)] {
            seen.look(&task, &page(step), start + after);
        }
        assert_eq!(seen.steps, 1);
        seen.look(&task, &page("Three"), start + STEPS * 2);
        assert_eq!(seen.steps, 2);
    }

    #[test]
    fn a_branch_that_fails_while_the_task_is_open_comes_in_once() {
        let soon = Duration::from_secs(60);
        let page = |reason: &str| WorkTask { row: WorkRow { reason: reason.into(), ..Default::default() }, ..Default::default() };
        let (task, now) = (TaskKey::new("b", "1"), Instant::now());
        let mut seen = Arrivals::default();
        seen.look(&task, &page("running"), now);
        seen.look(&task, &page("branch_gone"), now);
        seen.look(&task, &page("branch_gone"), now);
        assert_eq!((seen.trouble(soon), seen.troubles), (true, 1));
        seen.look(&task, &page("running"), now);
        assert!(!seen.trouble(soon), "a retry ends it");
        seen.look(&task, &page("branch_elsewhere"), now);
        assert_eq!((seen.trouble(soon), seen.troubles), (true, 2));
        seen.forget();
        seen.look(&task, &page("branch_elsewhere"), now);
        assert!(!seen.trouble(soon), "a page opened again is not news");
    }

    #[test]
    fn only_what_came_while_the_task_was_open_moves_in() {
        let soon = Duration::from_secs(60);
        let page = |asks: &[&str], handin: &str| WorkTask {
            asks: asks.iter().map(|a| WorkAsk { request_id: a.to_string(), ..Default::default() }).collect(),
            handin: Some(WorkHandin { id: handin.into(), ..Default::default() }),
            ..Default::default()
        };
        let (a, b) = (TaskKey::new("b", "1"), TaskKey::new("b", "2"));
        let mut seen = Arrivals::default();
        seen.look(&a, &page(&["q1"], "h1"), Instant::now());
        assert!(!seen.ask("q1", soon) && !seen.handin(soon), "the page itself comes in");
        seen.look(&a, &page(&["q1", "q2"], "h2"), Instant::now());
        assert!(!seen.ask("q1", soon) && seen.ask("q2", soon) && seen.handin(soon));
        seen.look(&b, &page(&["q3"], "h3"), Instant::now());
        assert!(!seen.ask("q2", soon) && !seen.handin(soon));
    }
}
