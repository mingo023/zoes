use super::room::opens_at;
use store::prefs::panels::{Panels, Side};

/// The panels the card holds: the saved part, and whether the launcher shows over them.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Set {
    pub(crate) saved: Panels,
    pub(crate) launcher: bool,
}

impl Set {
    /// From what `desktop.json` held, made whole: the shown panel is an open one, and a docked panel isn't also open.
    pub(crate) fn new(mut saved: Panels) -> Self {
        for side in std::mem::take(&mut saved.open) {
            if !saved.open.contains(&side) && saved.docked != Some(side) {
                saved.open.push(side);
            }
        }
        if !saved.active.is_some_and(|a| saved.open.contains(&a)) {
            saved.active = saved.open.first().copied();
        }
        saved.expanded &= !saved.open.is_empty();
        Self { saved, launcher: false }
    }

    pub(crate) fn launcher_shown(&self) -> bool {
        self.launcher || self.saved.open.is_empty()
    }

    /// The panel whose body shows: none while the launcher does.
    pub(crate) fn shown(&self) -> Option<Side> {
        self.saved.active.filter(|_| !self.launcher_shown())
    }

    /// Whether `side` is on screen, in the card with the card `card` shown, or docked beside the chat.
    pub(crate) fn visible(&self, side: Side, card: bool) -> bool {
        self.saved.docked == Some(side) || card && self.shown() == Some(side)
    }

    pub(crate) fn width(&self, side: Side) -> f32 {
        self.saved.widths.get(&side).copied().unwrap_or_else(|| opens_at(side))
    }

    /// The width the card asks for: its shown panel's, else the one it last showed.
    pub(crate) fn want(&self) -> f32 {
        self.saved.active.map_or(opens_at(Side::Sessions), |s| self.width(s))
    }

    /// A panel's shortcut or launcher row, with the card `card` shown: shuts `side` when it is the panel showing, else
    /// opens and shows it, back from the dock if it was there.
    pub(crate) fn toggle(&mut self, side: Side, card: bool) {
        if card && self.shown() == Some(side) {
            self.close(side);
        } else {
            self.reveal(side);
        }
    }

    /// Shows `side` in the card, opening it at the end when it isn't, and taking it off the dock.
    pub(crate) fn reveal(&mut self, side: Side) {
        if self.saved.docked == Some(side) {
            self.saved.docked = None;
        }
        if !self.saved.open.contains(&side) {
            self.saved.open.push(side);
        }
        self.pick(side);
    }

    pub(crate) fn pick(&mut self, side: Side) {
        self.saved.active = Some(side);
        self.launcher = false;
    }

    /// Takes `side`'s tab away; the tab before it shows next, else the one after.
    pub(crate) fn close(&mut self, side: Side) {
        let Some(i) = self.saved.open.iter().position(|s| *s == side) else { return };
        self.saved.open.remove(i);
        if self.saved.active == Some(side) {
            self.saved.active = self.saved.open.get(i.saturating_sub(1)).copied();
        }
        self.saved.expanded &= !self.saved.open.is_empty();
    }

    /// The `+`: shows the launcher, or hides it again over the panels it covers.
    pub(crate) fn plus(&mut self) {
        self.launcher = !self.launcher || self.saved.open.is_empty();
    }

    pub(crate) fn cancel(&mut self) {
        self.launcher = false;
    }

    /// Puts `side`'s tab at `at`; one it opens there, from the launcher or docked beside the chat, also shows.
    pub(crate) fn place(&mut self, side: Side, at: usize) {
        let moved = self.saved.open.contains(&side);
        self.saved.open.retain(|s| *s != side);
        self.saved.open.insert(at.min(self.saved.open.len()), side);
        if self.saved.docked == Some(side) {
            self.saved.docked = None;
        }
        if !moved {
            self.pick(side);
        }
    }

    /// Moves `side` beside the chat, out of the card; a panel docked before goes back to the card.
    pub(crate) fn dock(&mut self, side: Side) {
        if let Some(was) = self.saved.docked.take().filter(|was| *was != side) {
            self.saved.open.push(was);
        }
        self.close(side);
        self.saved.docked = Some(side);
        if self.saved.active.is_none() {
            self.saved.active = self.saved.open.first().copied();
        }
        self.launcher &= self.saved.open.is_empty();
    }

    /// Sends the docked panel back to the card; false when none was docked.
    pub(crate) fn undock(&mut self) -> bool {
        let Some(side) = self.saved.docked else { return false };
        self.reveal(side);
        true
    }

    /// Remembers `width` for the panel showing; the launcher has none of its own.
    pub(crate) fn resized(&mut self, width: f32) {
        if let Some(side) = self.shown() {
            self.saved.widths.insert(side, width);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Set;
    use store::prefs::panels::{Panels, Side};

    fn set(open: &[Side], active: Side) -> Set {
        Set::new(Panels { open: open.to_vec(), active: Some(active), ..Panels::default() })
    }

    #[test]
    fn a_saved_set_shows_an_open_panel_and_never_one_both_docked_and_open() {
        let s = Set::new(Panels {
            open: vec![Side::Files, Side::Files, Side::Changes],
            active: Some(Side::Terminal),
            docked: Some(Side::Changes),
            ..Panels::default()
        });
        assert_eq!((s.saved.open.as_slice(), s.saved.active), ([Side::Files].as_slice(), Some(Side::Files)));
        assert_eq!(Set::new(Panels { open: vec![], active: Some(Side::Files), ..Panels::default() }).shown(), None);
    }

    #[test]
    fn a_shortcut_opens_its_panel_and_shuts_it_once_it_shows() {
        let mut s = set(&[Side::Changes], Side::Changes);
        s.toggle(Side::Files, true);
        assert_eq!((s.saved.open.clone(), s.shown()), (vec![Side::Changes, Side::Files], Some(Side::Files)));
        s.toggle(Side::Files, true);
        assert_eq!((s.saved.open.clone(), s.shown()), (vec![Side::Changes], Some(Side::Changes)));
        s.toggle(Side::Changes, false);
        assert_eq!(s.shown(), Some(Side::Changes), "a hidden card's panel opens rather than shuts");
    }

    #[test]
    fn closing_a_tab_shows_the_one_before_it_and_the_last_leaves_the_launcher() {
        let mut s = set(&[Side::Sessions, Side::Files, Side::Changes], Side::Files);
        s.close(Side::Files);
        assert_eq!(s.shown(), Some(Side::Sessions));
        s.close(Side::Sessions);
        assert_eq!(s.shown(), Some(Side::Changes));
        s.close(Side::Changes);
        assert!(s.launcher_shown() && s.shown().is_none());
    }

    #[test]
    fn the_plus_shows_the_launcher_and_hides_it_again() {
        let mut s = set(&[Side::Files], Side::Files);
        s.plus();
        assert!(s.launcher_shown() && s.shown().is_none());
        s.plus();
        assert_eq!(s.shown(), Some(Side::Files));
    }

    #[test]
    fn a_tab_dropped_in_the_strip_lands_where_it_was_let_go() {
        let mut s = set(&[Side::Sessions, Side::Files, Side::Changes], Side::Sessions);
        s.place(Side::Changes, 0);
        assert_eq!((s.saved.open.clone(), s.shown()), (vec![Side::Changes, Side::Sessions, Side::Files], Some(Side::Sessions)));
        s.place(Side::Terminal, 9);
        assert_eq!((s.saved.open.last(), s.shown()), (Some(&Side::Terminal), Some(Side::Terminal)));
    }

    #[test]
    fn a_panel_lives_in_one_place_and_one_panel_docks_at_a_time() {
        let mut s = set(&[Side::Changes, Side::Browser], Side::Browser);
        s.dock(Side::Browser);
        assert_eq!((s.saved.open.clone(), s.saved.docked, s.shown()), (vec![Side::Changes], Some(Side::Browser), Some(Side::Changes)));
        s.dock(Side::Changes);
        assert_eq!((s.saved.open.clone(), s.saved.docked), (vec![Side::Browser], Some(Side::Changes)));
        s.toggle(Side::Changes, true);
        assert_eq!((s.saved.docked, s.shown()), (None, Some(Side::Changes)));
    }

    #[test]
    fn a_dragged_width_is_remembered_for_the_panel_showing() {
        let mut s = set(&[Side::Files], Side::Files);
        assert_eq!(s.want(), 300.);
        s.resized(410.);
        s.reveal(Side::Changes);
        assert_eq!(s.want(), 340.);
        s.pick(Side::Files);
        assert_eq!(s.want(), 410.);
    }
}
