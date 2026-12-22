//! The files that go with a new task. Each is put where the chosen bot runs, and counts once that computer says it holds
//! the whole of it.

use crate::board::DraftFile;

pub(super) const MOST: usize = 20;

pub(super) struct Attached {
    /// Names the file for as long as it is in the draft; two can share a name.
    pub key: usize,
    pub file: DraftFile,
    pub state: Upload,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Upload {
    /// On its way to `bot`. `request` is what its last part is answered under; none while the file is still read here.
    Sending {
        bot: String,
        attempt: usize,
        request: Option<String>,
        id: String,
    },
    Ready {
        bot: String,
        id: String,
    },
    Failed {
        bot: String,
        why: String,
    },
    TooBig,
}

/// One file to read and put where `bot` runs.
#[derive(Clone)]
pub(super) struct Job {
    pub key: usize,
    pub attempt: usize,
    pub file: DraftFile,
}

#[derive(Default)]
pub(super) struct Uploads {
    pub files: Vec<Attached>,
    /// More were picked than a task takes.
    pub over: bool,
    keys: usize,
    attempts: usize,
}

impl Uploads {
    pub fn add(&mut self, files: impl IntoIterator<Item = DraftFile>) {
        self.over = false;
        for file in files {
            if self.files.len() == MOST {
                self.over = true;
                return;
            }
            self.keys += 1;
            self.files.push(Attached { key: self.keys, file, state: Upload::Failed { bot: String::new(), why: String::new() } });
        }
    }

    pub fn remove(&mut self, key: usize) {
        self.files.retain(|f| f.key != key);
        self.over = false;
    }

    /// The file after `key`, or the one before the last.
    pub fn beside(&self, key: usize) -> Option<usize> {
        let at = self.files.iter().position(|f| f.key == key)?;
        self.files.get(at + 1).or(at.checked_sub(1).map(|i| &self.files[i])).map(|f| f.key)
    }

    /// Starts every file that `bot`'s computer neither has nor is being sent. One it failed on waits for Retry.
    pub fn start(&mut self, bot: &str) -> Vec<Job> {
        let mut jobs = Vec::new();
        for f in &mut self.files {
            let settled = match &f.state {
                Upload::TooBig => true,
                Upload::Sending { bot: b, .. } | Upload::Ready { bot: b, .. } | Upload::Failed { bot: b, .. } => b == bot,
            };
            if !settled {
                self.attempts += 1;
                f.state = Upload::Sending { bot: bot.into(), attempt: self.attempts, request: None, id: String::new() };
                jobs.push(Job { key: f.key, attempt: self.attempts, file: f.file.clone() });
            }
        }
        jobs
    }

    /// Lets `start` take a failed file again.
    pub fn retry(&mut self, key: usize) {
        if let Some(Upload::Failed { bot, .. }) = self.files.iter_mut().find(|f| f.key == key).map(|f| &mut f.state) {
            bot.clear();
        }
    }

    /// Whether `job` is still wanted: its file is in the draft and wasn't started anew for another bot.
    pub fn wants(&self, job: &Job) -> bool {
        self.files.iter().any(|f| f.key == job.key && matches!(&f.state, Upload::Sending { attempt, .. } if *attempt == job.attempt))
    }

    /// The file was read and handed over under `request`, or couldn't be.
    pub fn handed(&mut self, job: &Job, to: &str, made: Result<(String, String), Upload>) {
        if !self.wants(job) {
            return;
        }
        let Some(f) = self.files.iter_mut().find(|f| f.key == job.key) else { return };
        f.state = match made {
            Ok((request, id)) => Upload::Sending { bot: to.into(), attempt: job.attempt, request: Some(request), id },
            Err(state) => state,
        };
    }

    /// Takes the answer to `request`; false when it is none of these files'.
    pub fn answered(&mut self, request: &str, refused: Option<&str>) -> bool {
        let sent = |f: &&mut Attached| matches!(&f.state, Upload::Sending { request: Some(r), .. } if r == request);
        let Some(f) = self.files.iter_mut().find(sent) else { return false };
        let Upload::Sending { bot, id, .. } = f.state.clone() else { return false };
        f.state = match refused {
            None => Upload::Ready { bot, id },
            Some(why) => Upload::Failed { bot, why: why.into() },
        };
        true
    }

    /// The link to pocketd broke: nothing on its way will be answered.
    pub fn lost(&mut self) {
        for f in &mut self.files {
            if let Upload::Sending { bot, .. } = &f.state {
                f.state = Upload::Failed { bot: bot.clone(), why: "Connection lost.".into() };
            }
        }
    }

    /// The files' ids on `bot`'s computer; none until it holds every one.
    pub fn ready(&self, bot: &str) -> Option<Vec<String>> {
        let id = |f: &Attached| match &f.state {
            Upload::Ready { bot: b, id } if b == bot => Some(id.clone()),
            _ => None,
        };
        self.files.iter().map(id).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picked(names: &[&str]) -> Uploads {
        let mut u = Uploads::default();
        u.add(names.iter().map(|n| DraftFile::Path(n.into())));
        u
    }

    /// Hands `job` to `bot`, under a request and a file id made from its attempt.
    fn hand(u: &mut Uploads, job: &Job, bot: &str) -> String {
        let request = format!("r{}", job.attempt);
        u.handed(job, bot, Ok((request.clone(), format!("f{}", job.attempt))));
        request
    }

    #[test]
    fn a_file_counts_only_once_its_computer_has_all_of_it() {
        let mut u = picked(&["a.png"]);
        let jobs = u.start("mira");
        let request = hand(&mut u, &jobs[0], "mira");
        assert_eq!(u.ready("mira"), None);
        assert!(!u.answered("another", None) && u.answered(&request, None));
        assert_eq!(u.ready("mira"), Some(vec!["f1".into()]));
        assert!(u.start("mira").is_empty());
    }

    #[test]
    fn only_the_file_that_was_refused_goes_again() {
        let mut u = picked(&["a.png", "a.png"]);
        let requests: Vec<String> = u.start("mira").iter().map(|j| hand(&mut u, j, "mira")).collect();
        u.answered(&requests[0], None);
        u.answered(&requests[1], Some("The disk is full."));
        assert_eq!((u.ready("mira"), u.start("mira").len()), (None, 0));
        u.retry(u.files[1].key);
        let again = u.start("mira");
        assert_eq!((again.len(), again[0].key), (1, u.files[1].key));
    }

    #[test]
    fn a_late_answer_for_the_bot_before_changes_nothing() {
        let mut u = picked(&["a.png"]);
        let (first, reading) = (u.start("mira"), u.start("atlas"));
        assert!(!u.wants(&first[0]) && u.wants(&reading[0]));
        let old = hand(&mut u, &reading[0], "atlas");
        let new = u.start("mira");
        let request = hand(&mut u, &new[0], "mira");
        assert!(!u.answered(&old, None));
        assert!(u.answered(&request, None) && u.ready("mira").is_some() && u.ready("atlas").is_none());
    }

    #[test]
    fn a_removed_file_takes_its_answer_with_it() {
        let mut u = picked(&["a.png", "b.png"]);
        let jobs = u.start("mira");
        let request = hand(&mut u, &jobs[0], "mira");
        u.remove(jobs[0].key);
        assert!(!u.answered(&request, None));
        assert_eq!(u.files.iter().map(|f| f.key).collect::<Vec<_>>(), [jobs[1].key]);
    }

    #[test]
    fn a_file_past_the_twentieth_is_left_out() {
        let mut u = picked(&["a.png"; 21]);
        assert_eq!((u.files.len(), u.over), (20, true));
        assert_eq!(u.start("mira").len(), 20);
        u.remove(u.files[0].key);
        assert!(!u.over);
    }

    #[test]
    fn files_dropped_one_at_a_time_stop_at_the_twentieth_too() {
        let mut u = Uploads::default();
        for i in 1..=21 {
            u.add([DraftFile::Path(format!("{i}.png").into())]);
            assert_eq!((u.files.len(), u.over), (i.min(20), i == 21));
        }
    }

    #[test]
    fn a_lost_link_fails_what_was_on_its_way_and_keeps_what_arrived() {
        let mut u = picked(&["a.png", "b.png"]);
        let requests: Vec<String> = u.start("mira").iter().map(|j| hand(&mut u, j, "mira")).collect();
        u.answered(&requests[0], None);
        u.lost();
        assert!(matches!(&u.files[0].state, Upload::Ready { .. }));
        assert_eq!(u.files[1].state, Upload::Failed { bot: "mira".into(), why: "Connection lost.".into() });
    }
}
