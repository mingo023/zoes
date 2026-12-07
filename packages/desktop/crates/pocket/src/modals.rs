pub(crate) mod add_project;
pub(crate) mod bot_templates;
pub(crate) mod clone_project;
pub(crate) mod confirm;
pub(crate) mod form;
pub(crate) mod github_identity;
pub(crate) mod host_finder;
pub(crate) mod more;
pub(crate) mod new_bot;
pub(crate) mod new_group;
pub(crate) mod new_session;
pub(crate) mod pair_phone;
pub(crate) mod save_template;

use crate::desktop::Desktop;
use crate::desktop::chrome::{Overlay, Screen};
use agents::Agents;
use gpui_kit::*;
use std::time::Duration;

pub(crate) fn may_open(o: Overlay, agents: &Agents) -> bool {
    match o {
        Overlay::PairPhone => agents.owner() && agents.pairing(),
        Overlay::NewBot | Overlay::BotTemplates | Overlay::NewGroup | Overlay::SaveTemplate | Overlay::Connector => agents.bots_v2_offered(),
        Overlay::Palette | Overlay::AddRepo | Overlay::Clone | Overlay::More | Overlay::Confirm | Overlay::Handoff => true,
    }
}

/// Whether `o` dims the window behind it. The palette and menus are passing pickers and leave it as it is.
pub(crate) fn dims(o: Overlay) -> bool {
    match o {
        Overlay::Palette | Overlay::More => false,
        Overlay::AddRepo
        | Overlay::Clone
        | Overlay::Confirm
        | Overlay::SaveTemplate
        | Overlay::NewBot
        | Overlay::BotTemplates
        | Overlay::NewGroup
        | Overlay::Connector
        | Overlay::PairPhone
        | Overlay::Handoff => true,
    }
}

/// How `o` comes in, as (ms, rise); Reduce Motion keeps the fade but not the rise.
pub(crate) fn entrance(o: Overlay, reduce_motion: bool) -> Option<(u64, f32)> {
    let (ms, rise) = match o {
        // Opened from a shortcut many times a day; motion would only slow it.
        Overlay::Palette => return None,
        Overlay::More => (150, -4.),
        Overlay::AddRepo
        | Overlay::Clone
        | Overlay::Confirm
        | Overlay::SaveTemplate
        | Overlay::NewBot
        | Overlay::BotTemplates
        | Overlay::NewGroup
        | Overlay::Connector
        | Overlay::PairPhone
        | Overlay::Handoff => (200, 8.),
    };
    Some((ms, if reduce_motion { 0. } else { rise }))
}

impl Desktop {
    pub fn open(&mut self, o: Overlay, window: &mut Window, cx: &mut Context<Self>) {
        if !may_open(o, &self.agents) {
            return;
        }
        self.close_menus(cx);
        self.overlay = Some(o);
        match o {
            Overlay::Palette => self.open_palette(window, cx),
            Overlay::AddRepo => self.reset_repo_form(None, window, cx),
            Overlay::Clone => self.reset_clone_form(window, cx),
            Overlay::PairPhone => self.begin_pairing(window, cx),
            Overlay::NewBot => self.reset_new_bot(None, window, cx),
            Overlay::BotTemplates => self.reset_bot_templates(window, cx),
            // The New group form is reset by `open_new_group` / `manage_group` before they call `open`.
            Overlay::More | Overlay::Confirm | Overlay::SaveTemplate | Overlay::Handoff | Overlay::NewGroup | Overlay::Connector => {}
        }
        cx.notify();
    }

    pub fn close_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let closed = self.overlay.take();
        match closed {
            Some(Overlay::Handoff) => self.handoff_closed(cx),
            Some(Overlay::Confirm) => _ = self.confirm.update(cx, |c, _| c.clear()),
            _ => {}
        }
        self.host_finder.update(cx, |f, _| f.drop_finder());
        self.refocus(window, cx);
        if closed == Some(Overlay::Confirm) {
            self.reopen_handoff(window, cx);
        }
        self.tell_cloud_signed_out(cx);
    }

    pub(crate) fn refocus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.web_tab(self.focused_pane(cx), cx).is_some() {
            window.focus(&self.browsers.focus, cx);
        } else if !self.terminal.focus.is_focused(window) {
            window.focus(&self.root, cx);
        }
        cx.notify();
    }

    pub fn overlay_view(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let o = self.overlay?;
        if o == Overlay::Palette && self.screen == Screen::Board {
            return None;
        }
        let body = match o {
            Overlay::Palette => self.palette_view(cx),
            Overlay::AddRepo => self.repo_view(cx),
            Overlay::Clone => self.clone_view(cx),
            Overlay::More => self.more_view(cx),
            Overlay::Confirm => self.confirm_view(cx),
            Overlay::PairPhone => self.pair_view(),
            Overlay::Handoff => self.handoff_view(cx),
            Overlay::SaveTemplate => self.save_template_view(cx),
            Overlay::NewBot => self.new_bot_view(cx),
            Overlay::BotTemplates => self.bot_templates_view(cx),
            Overlay::NewGroup => self.new_group_view(cx),
            Overlay::Connector => self.connector_view(),
        };
        let entrance = entrance(o, cx.reduce_motion() || self.capturing);
        let backdrop = if dims(o) { ui::scrim("backdrop") } else { div().id("backdrop").absolute().inset_0().occlude() }
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.close_overlay(window, cx)));
        let finder = self.host_finder_view(cx);
        let layer = div().absolute().inset_0();
        let Some((ms, rise)) = entrance else {
            return Some(layer.child(backdrop).child(body).children(finder).into_any_element());
        };
        let enter = Animation::new(Duration::from_millis(ms)).with_easing(ease_out_quint());
        Some(
            layer
                .child(backdrop.with_animation("backdrop-in", enter.clone(), |d, t| d.opacity(t)))
                .child(body.with_animation("overlay-in", enter, move |d, t| d.opacity(t).mt(px(rise * (1. - t)))))
                .children(finder)
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::new_session::may_start;
    use super::{dims, entrance, may_open};
    use crate::desktop::chrome::Overlay;
    use agents::{Agents, Event};

    fn connected(scopes: &[&str], caps: &[&str]) -> Agents {
        let mut a = Agents::default();
        let strings = |v: &[&str]| v.iter().map(|s| s.to_string()).collect();
        a.apply(Event::Connected { scopes: strings(scopes), caps: strings(caps), version: String::new() });
        a
    }

    const OWNER: [&str; 5] = ["observe", "drive", "approve", "spawn", "owner"];

    #[test]
    fn an_observe_only_desktop_cannot_start_a_session() {
        assert!(!may_start(&connected(&["observe"], &["pair.v1"])));
        assert!(may_start(&connected(&OWNER, &[])));
        assert!(may_start(&Agents::default()));
    }

    #[test]
    fn only_the_owner_of_a_pocketd_that_pairs_can_pair_a_phone() {
        assert!(may_open(Overlay::PairPhone, &connected(&OWNER, &["pair.v1", "scopes.v1"])));
        assert!(!may_open(Overlay::PairPhone, &connected(&OWNER, &["scopes.v1"])));
        assert!(!may_open(Overlay::PairPhone, &connected(&["observe"], &["pair.v1"])));
        assert!(!may_open(Overlay::PairPhone, &Agents::default()));
    }

    #[test]
    fn sheets_and_alerts_dim_the_window_but_the_palette_and_menus_do_not() {
        for o in [Overlay::AddRepo, Overlay::Clone, Overlay::Confirm, Overlay::PairPhone, Overlay::Handoff] {
            assert!(dims(o));
        }
        assert!(!dims(Overlay::Palette));
        assert!(!dims(Overlay::More));
    }

    #[test]
    fn the_new_bot_dialog_opens_only_where_pocketd_offers_bots_v2() {
        let without = connected(&["owner"], &["bots.v1"]);
        let with = connected(&["owner"], &["bots.v1", "bots.v2"]);
        assert!(!may_open(Overlay::NewBot, &without));
        assert!(may_open(Overlay::NewBot, &with));
        assert!(super::dims(Overlay::NewBot));
    }

    #[test]
    fn the_template_gallery_opens_only_where_pocketd_offers_bots_v2_and_dims_the_window() {
        let without = connected(&["owner"], &["bots.v1"]);
        let with = connected(&["owner"], &["bots.v1", "bots.v2"]);
        assert!(!may_open(Overlay::BotTemplates, &without));
        assert!(may_open(Overlay::BotTemplates, &with));
        assert!(super::dims(Overlay::BotTemplates));
        assert_eq!(super::entrance(Overlay::BotTemplates, false), Some((200, 8.)));
    }

    #[test]
    fn the_new_group_dialog_opens_only_where_pocketd_offers_bots_v2() {
        let without = connected(&["owner"], &["bots.v1"]);
        let with = connected(&["owner"], &["bots.v1", "bots.v2"]);
        assert!(!may_open(Overlay::NewGroup, &without));
        assert!(may_open(Overlay::NewGroup, &with));
        assert!(dims(Overlay::NewGroup));
        assert_eq!(entrance(Overlay::NewGroup, false), Some((200, 8.)));
    }

    #[test]
    fn reduce_motion_keeps_the_fade_but_not_the_rise() {
        assert_eq!(entrance(Overlay::Confirm, false), Some((200, 8.)));
        assert_eq!(entrance(Overlay::Confirm, true), Some((200, 0.)));
        assert_eq!(entrance(Overlay::More, true), Some((150, 0.)));
        assert_eq!(entrance(Overlay::Palette, false), None);
    }
}
