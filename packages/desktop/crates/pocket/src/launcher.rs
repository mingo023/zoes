mod body;
pub(crate) mod card;
mod desktop;
mod peek;
pub(crate) mod room;
pub(crate) mod set;

use crate::desktop::Desktop;
use crate::glide::{Glide, spring};
use card::Card;
use gpui_kit::*;
use room::{EdgeDrag, FIRST_RESPONSE, OPEN_RESPONSE, asks, fit};
use set::Set;
use std::collections::HashMap;
use std::time::Instant;
use store::prefs::panels::{Panels, Side};
use workspace::tree::PaneId;

/// The pane id the Terminal and Browser panels draw as; no worktree's tree hands it out.
pub(crate) const PANEL_PANE: PaneId = PaneId::MAX;

/// The right-hand card's state: its panels, whether it shows, and its width as it springs and as the edge is held.
pub(crate) struct Launcher {
    pub(crate) set: Set,
    pub(crate) shown: bool,
    width: Glide,
    settle: SpringConfig,
    edge: Option<EdgeDrag>,
    /// How many times the launcher has shown, so its rows rise in each time.
    launches: usize,
    /// The keys go to the Terminal panel's shell rather than the focused pane's.
    pub(crate) term_focus: bool,
    /// How many times a panel has docked, so each fades in.
    docks: usize,
    /// The Browser panel's page in each worktree, by path.
    pub(crate) browsers: HashMap<String, u64>,
    pub(crate) card: Entity<Card>,
    /// The panel dragged over the chat (0) or the docked panel (1), which a drop there docks.
    over: [Option<Side>; 2],
    /// How many times a drag has come over the chat, so its hint fades in each time.
    aims: usize,
    /// The file the Files or Changes panel previews inside itself.
    peeks: HashMap<Side, peek::Peek>,
    /// How many previews have opened, so each slides in.
    opens: usize,
    /// The cards' fill, under a preview that covers a narrow panel's list.
    pub(crate) fill: Hsla,
    /// How wide the docked panel was drawn last, for the layout of a preview in it.
    docked_width: f32,
}

impl Launcher {
    pub(crate) fn new(saved: Panels, shown: bool, window: &mut Window, cx: &mut Context<Desktop>) -> (Self, Vec<Subscription>) {
        let card = cx.new(Card::new);
        let subs = vec![cx.subscribe_in(&card, window, Desktop::on_card_event)];
        let launcher = Self {
            set: Set::new(saved),
            shown,
            width: Glide::from(0.),
            settle: spring(1., FIRST_RESPONSE),
            edge: None,
            launches: 0,
            term_focus: false,
            docks: 0,
            browsers: HashMap::new(),
            card,
            over: [None; 2],
            aims: 0,
            peeks: HashMap::new(),
            opens: 0,
            fill: Hsla::default(),
            docked_width: 0.,
        };
        (launcher, subs)
    }

    /// The width the card springs to with `span` px for the page and it: none when hidden or when the page has no room.
    pub(crate) fn target(&self, span: f32) -> f32 {
        if !self.shown {
            return 0.;
        }
        let previewing = self.set.shown().and_then(|side| self.peeks.get(&side)).is_some_and(|p| !p.closing);
        fit(asks(self.set.want(), previewing), self.set.saved.expanded, span).unwrap_or(0.)
    }

    /// Steps the width toward `target`, unless the edge is held; true while it still moves.
    pub(crate) fn tick(&mut self, span: f32, now: Instant, reduce_motion: bool) -> bool {
        if self.edge.is_some() {
            return false;
        }
        let to = self.target(span);
        self.width.tick_on(self.settle, to, now, reduce_motion)
    }

    /// Back to a first launch's: Sessions alone, hidden.
    pub(crate) fn reset(&mut self) {
        (self.set, self.shown, self.edge) = (Set::new(Panels::default()), false, None);
        self.peeks.clear();
        self.width.hold(0.);
    }

    pub(crate) fn at(&self) -> f32 {
        self.width.at()
    }

    /// Drops the previews and Browser pages of panels no longer open, in the card or docked.
    fn let_go_of_shut(&mut self) {
        let saved = &self.set.saved;
        let open = |side: &Side| saved.open.contains(side) || saved.docked == Some(*side);
        self.peeks.retain(|side, _| open(side));
        if !open(&Side::Browser) {
            self.browsers.clear();
        }
    }

    /// After the set or `shown` changed: the width springs on the open spring, a little slower from shut.
    fn retarget(&mut self, was_launcher: bool, was_docked: Option<Side>) {
        if self.set.saved.docked.is_some() && self.set.saved.docked != was_docked {
            self.docks += 1;
        }
        self.settle = spring(1., if self.width.at() < 1. { FIRST_RESPONSE } else { OPEN_RESPONSE });
        if self.set.launcher_shown() && !was_launcher {
            self.launches += 1;
        }
    }
}
