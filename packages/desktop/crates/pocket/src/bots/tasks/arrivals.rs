//! What came to the open task since its page last drew, so only that moves in.

use agents::bots::work::{TaskKey, WorkTask};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq)]
struct Seen {
    task: TaskKey,
    asks: Vec<String>,
    handin: String,
    step: String,
}

#[derive(Default)]
pub(super) struct Arrivals {
    seen: Option<Seen>,
    ask: Option<(String, Instant)>,
    handin: Option<Instant>,
    /// When the live step last changed, and how often it did.
    step: Option<Instant>,
    pub steps: usize,
}

impl Arrivals {
    pub(super) fn look(&mut self, task: &TaskKey, page: &WorkTask, at: Instant) {
        let now = Seen {
            task: task.clone(),
            asks: page.asks.iter().map(|a| a.request_id.clone()).collect(),
            handin: page.handin.as_ref().map(|h| h.id.clone()).unwrap_or_default(),
            step: page.latest.as_ref().map(|l| l.text.clone()).unwrap_or_default(),
        };
        match self.seen.replace(now.clone()) {
            Some(was) if was.task == *task => {
                if let Some(new) = now.asks.iter().find(|a| !was.asks.contains(a)) {
                    self.ask = Some((new.clone(), at));
                }
                if now.handin != was.handin && !now.handin.is_empty() {
                    self.handin = Some(at);
                }
                if now.step != was.step {
                    (self.step, self.steps) = (Some(at), self.steps + 1);
                }
            }
            _ => (self.ask, self.handin, self.step) = Default::default(),
        }
    }

    pub(super) fn ask(&self, request: &str, within: Duration) -> bool {
        self.ask.as_ref().is_some_and(|(r, at)| r == request && at.elapsed() < within)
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
    use super::{Arrivals, Duration, Instant, TaskKey, WorkTask};
    use agents::bots::work::{WorkAsk, WorkHandin};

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
