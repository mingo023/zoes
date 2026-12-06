//! Bot Home: the selected bot's Home chat in the main area and its right panel (Activity, Connectors, Files).

pub(crate) mod logic;
mod activity;
mod connectors;
mod files;
mod rows;

pub(crate) use activity::{Activity, ActivityFrame, AutoRow};
pub(crate) use connectors::{Connectors, ConnectorsFrame};
pub(crate) use files::{Files, FilesFrame};

/// What a click in Bot Home's right panel asks Desktop to do.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum BotHomeEvent {
    /// Show the session holding a prompt or doing the work: the Home chat, or a worker inside it.
    OpenSession { agent: String, terminal: String },
    /// Show the automation on the Automations page.
    OpenAutomation(String),
    /// Open a file of the bot's folder (U4's editor).
    OpenFile(String),
}
