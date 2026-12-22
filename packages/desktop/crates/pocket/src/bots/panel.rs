//! What a bot's worker did, for its log, and how its activity reads.

pub(crate) mod logic;
mod review;
mod worker_log;

use crate::desktop::Desktop;
use crate::desktop::chrome::Overlay;
use gpui_kit::*;
pub(crate) use review::Reviews;

impl Desktop {
    pub(crate) fn open_worker_log(&mut self, task: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.open(Overlay::WorkerLog(task.into()), window, cx)
    }
}
