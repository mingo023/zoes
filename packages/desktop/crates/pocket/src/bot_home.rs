//! Bot Home: the selected bot's Home chat in the main area and its right panel (Activity, Connectors, Files).

mod activity;
pub(crate) mod connector_form;
mod connectors;
mod files;
mod home;
pub(crate) mod logic;
mod rows;

use crate::desktop::Desktop;
use crate::desktop::chrome::{Confirm, Overlay};
use crate::modals::add_project::SHEET_TOP;
use crate::sidebar::panel::PanelBody;
use agents::bots::BotInfo;
use gpui_kit::*;
use logic::BotSide;
use std::collections::HashSet;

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
    /// Open the Add connector sheet for the bot shown.
    AddConnector,
    /// Remove the bot's connector of this name (and its secrets).
    RemoveConnector(String),
}

/// Bot Home's own state: the right panel's tab and its bodies, and which bots were asked to open their Home chat.
pub(crate) struct BotHome {
    pub(crate) side: BotSide,
    pub(crate) activity: Entity<Activity>,
    pub(crate) connectors: Entity<Connectors>,
    pub(crate) files: Entity<Files>,
    pub(crate) connector_form: Entity<connector_form::ConnectorForm>,
    /// Bots sent a `bot.open`, once each while the app runs.
    pub(crate) opened: HashSet<String>,
    /// The Home chat that last took the keys, so a bot newly shown hands them to its own chat once.
    pub(crate) focused: Option<String>,
}

impl BotHome {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Desktop>) -> (Self, Vec<Subscription>) {
        let activity = cx.new(|_| Activity::default());
        let connectors = cx.new(|_| Connectors::default());
        let files = cx.new(|_| Files::default());
        let connector_form = cx.new(|cx| connector_form::ConnectorForm::new(window, cx));
        let subs = vec![
            cx.subscribe_in(&activity, window, |this, _, ev: &BotHomeEvent, window, cx| this.on_bot_home_event(ev, window, cx)),
            cx.subscribe_in(&connectors, window, |this, _, ev: &BotHomeEvent, window, cx| this.on_bot_home_event(ev, window, cx)),
            cx.subscribe_in(&files, window, |this, _, ev: &BotHomeEvent, window, cx| this.on_bot_home_event(ev, window, cx)),
            cx.subscribe_in(&connector_form, window, |this, _, ev: &connector_form::ConnectorFormEvent, window, cx| this.on_connector_form(ev, window, cx)),
        ];
        (Self { side: BotSide::default(), activity, connectors, files, connector_form, opened: HashSet::new(), focused: None }, subs)
    }
}

impl Desktop {
    /// The bot Bot Home shows: on the Bots screen, the selected bot while pocketd still lists it.
    pub(crate) fn bot_home_bot(&self, cx: &App) -> Option<BotInfo> {
        if !self.bots_listed() {
            return None;
        }
        let id = self.bot_screens.bot_list.read(cx).selected()?.to_string();
        self.agents.bots.bot(&id).cloned()
    }

    /// Whether a chat drawn now floats its Delegated card: always on the Sessions screen; in Bot Home only while the
    /// right panel is collapsed.
    pub(crate) fn delegated_card_shows(&self, cx: &App) -> bool {
        !self.bots_listed() || logic::delegated_card_shows(self.sidebar.read(cx).panel_open())
    }

    /// How many asks wait on the owner across `bot`'s sessions.
    pub(crate) fn bot_needs(&self, bot: &BotInfo) -> usize {
        logic::needs_you(bot, &self.agents.list, &self.agents.pending).len()
    }

    /// A press on a Bot Home rail icon: show that tab, or collapse the panel when it already shows.
    pub(crate) fn pick_bot_side(&mut self, side: BotSide, cx: &mut Context<Self>) {
        // Picking a tab leaves the bot's settings (task 53, Settled).
        self.close_bot_settings(cx);
        let (side, open) = logic::pick(self.bot_screens.bot_home.side, self.sidebar.read(cx).panel_open(), side);
        self.bot_screens.bot_home.side = side;
        self.sidebar.update(cx, |s, cx| s.set_panel_open(open, cx));
        cx.notify();
    }

    /// Hands `bot`'s data to the shown tab's body, and returns that body for the panel.
    pub(crate) fn sync_bot_panel(&mut self, bot: &BotInfo, cx: &mut Context<Self>) -> PanelBody {
        // While the bot's settings or one of its files is open, it shows in place of the tab body.
        if let Some(settings) = self.bot_settings_sync(cx) {
            return PanelBody::BotSettings(settings);
        }
        match self.bot_screens.bot_home.side {
            BotSide::Activity => {
                let frame = self.activity_frame(bot);
                self.bot_screens.bot_home.activity.update(cx, |a, cx| a.set(frame, cx));
                PanelBody::BotActivity(self.bot_screens.bot_home.activity.clone())
            }
            BotSide::Connectors => {
                let frame = ConnectorsFrame { bot: bot.name.clone(), names: bot.connectors.clone() };
                self.bot_screens.bot_home.connectors.update(cx, |c, cx| c.set(frame, cx));
                PanelBody::BotConnectors(self.bot_screens.bot_home.connectors.clone())
            }
            BotSide::Files => {
                let skills = self.agents.bots.skills.get(&bot.id).map(Vec::as_slice).unwrap_or_default();
                let frame = FilesFrame { files: logic::files_of(skills) };
                self.bot_screens.bot_home.files.update(cx, |f, cx| f.set(frame, cx));
                PanelBody::BotFiles(self.bot_screens.bot_home.files.clone())
            }
        }
    }

    fn activity_frame(&self, bot: &BotInfo) -> ActivityFrame {
        let now = crate::util::now_ms();
        let automations = logic::automations_of(&bot.id, &self.agents.automations.items)
            .into_iter()
            .map(|a| AutoRow {
                id: a.id.clone(),
                name: a.name.clone(),
                next: crate::automations::logic::next_run_text(a, now, &chrono::Local),
                enabled: a.enabled,
            })
            .collect();
        ActivityFrame {
            bot: bot.name.clone(),
            needs: logic::needs_you(bot, &self.agents.list, &self.agents.pending),
            busy: logic::in_progress(&bot.id, &self.agents.list),
            automations,
        }
    }

    pub(crate) fn on_bot_home_event(&mut self, ev: &BotHomeEvent, window: &mut Window, cx: &mut Context<Self>) {
        match ev {
            BotHomeEvent::OpenSession { agent, terminal } => {
                let home = self.bot_home_bot(cx).map(|b| b.terminal_id);
                if home.as_deref() == Some(terminal.as_str()) {
                    self.focus_chat_or_terminal(terminal.clone(), window, cx);
                } else {
                    // A worker opens inside the Home chat that delegated it, as on the Sessions screen.
                    self.delegated_open(agent, window, cx);
                }
            }
            BotHomeEvent::OpenAutomation(id) => {
                self.open_automations(window, cx);
                self.automations.update(cx, |a, cx| a.show(Some(id.clone()), cx));
            }
            BotHomeEvent::OpenFile(path) => {
                if let Some(bot) = self.bot_home_bot(cx) {
                    self.open_bot_file(&bot.id, path, window, cx);
                }
            }
            BotHomeEvent::AddConnector => {
                if let Some(bot) = self.bot_home_bot(cx) {
                    self.bot_screens.bot_home.connector_form.update(cx, |f, cx| f.reset(&bot.name, bot.connectors.clone(), window, cx));
                    self.open(Overlay::Connector, window, cx);
                }
            }
            BotHomeEvent::RemoveConnector(name) => {
                if let Some(bot) = self.bot_home_bot(cx) {
                    self.ask(Confirm::RemoveConnector(bot.id.clone(), name.clone()), cx);
                }
            }
        }
    }

    pub(crate) fn on_connector_form(&mut self, ev: &connector_form::ConnectorFormEvent, window: &mut Window, cx: &mut Context<Self>) {
        match ev {
            connector_form::ConnectorFormEvent::Close => self.close_overlay(window, cx),
            connector_form::ConnectorFormEvent::Submit => {
                let Some(bot) = self.bot_home_bot(cx) else { return };
                let form = self.bot_screens.bot_home.connector_form.read(cx);
                let Ok(req) = form.draft(cx).request(form.taken()) else { return };
                let id = self.outbox.local.bot_connector_set(&bot.id, &req.name, &req.config, &req.secrets);
                self.bot_screens.bot_home.connector_form.update(cx, |f, cx| {
                    f.sending = Some(id);
                    f.refused = None;
                    cx.notify();
                });
            }
        }
    }

    /// The Add connector sheet, placed as the Add project sheet is.
    pub(crate) fn connector_view(&self) -> Div {
        div().absolute().top(px(SHEET_TOP)).left_0().right_0().flex().justify_center().child(self.bot_screens.bot_home.connector_form.clone())
    }

    /// pocketd answered the Add connector sheet's request: an ack shuts it, a refusal shows in its footer. False when
    /// `request` is not the sheet's.
    pub(crate) fn connector_form_reply(&mut self, request: &str, error: Option<&agents::bots::BotError>, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.bot_screens.bot_home.connector_form.read(cx).sending.as_deref() != Some(request) {
            return false;
        }
        let refused = error.map(crate::bots::reply::message);
        let done = refused.is_none();
        self.bot_screens.bot_home.connector_form.update(cx, |f, cx| {
            f.sending = None;
            f.refused = refused;
            cx.notify();
        });
        if done {
            self.close_overlay(window, cx);
        }
        true
    }

    /// The hover card's Review (U1's `ShowBotActivity`): the panel opens on the selected bot's Activity.
    pub(crate) fn show_bot_activity(&mut self, cx: &mut Context<Self>) {
        self.bot_screens.bot_home.side = BotSide::Activity;
        self.sidebar.update(cx, |s, cx| s.set_panel_open(true, cx));
        cx.notify();
    }
}
