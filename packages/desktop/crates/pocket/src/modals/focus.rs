//! How a bot's sheet takes keys. Tab stays inside it, Return presses only the button that has the focus, and one that
//! approves or destroys opens on Cancel.

use crate::desktop::Desktop;
use crate::desktop::chrome::Overlay;
use gpui_kit::component::FocusTrapElement as _;
use gpui_kit::component::input::TextareaState;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;

/// A button Tab reaches, ringed once it is reached by key.
pub(crate) fn stop(b: Stateful<Div>) -> Stateful<Div> {
    b.tab_index(0).focus_visible(|s| s.shadow(vec![ui::ring(ACCENT_RING, 2.).inset()]))
}

/// The same for a filled button, whose ring stands off it to be seen.
pub(crate) fn filled_stop(b: Stateful<Div>) -> Stateful<Div> {
    b.tab_index(0).focus_visible(|s| s.shadow(vec![ui::ring(ACCENT_RING, 4.), ui::ring(SURFACE_SOLID, 2.)]))
}

/// Fills a field with the draft kept for it, its cursor after the last word, where writing goes on.
pub(crate) fn restore(s: &mut TextareaState, text: String, window: &mut Window, cx: &mut Context<TextareaState>) {
    let end = text.len();
    s.set_value(text, window, cx);
    s.set_selected_range(end..end, cx);
}

/// A child that names its element's state to a capture. It is no ancestor: one that came with the focus would change the
/// button's identity between press and release, and lose the click.
pub(crate) fn mark(state: impl Into<ElementId>) -> Stateful<Div> {
    div().id(state).absolute().top_0().left_0().size(px(1.))
}

/// The focus of the sheet on screen; one is open at a time.
pub(crate) struct SheetFocus {
    sheet: FocusHandle,
    pub(crate) cancel: FocusHandle,
    pub(crate) confirm: FocusHandle,
    /// What the sheet says once it can't go on.
    pub(crate) notice: FocusHandle,
    opener: Option<FocusHandle>,
}

impl SheetFocus {
    pub(crate) fn new(cx: &mut App) -> Self {
        let handle = || cx.focus_handle().tab_stop(true);
        Self { sheet: cx.focus_handle(), cancel: handle(), confirm: handle(), notice: cx.focus_handle(), opener: None }
    }

    pub(crate) fn cancel(&self, b: Stateful<Div>, window: &Window) -> Stateful<Div> {
        stop(b).track_focus(&self.cancel).when(self.cancel.is_focused(window), |b| b.child(mark("focused")))
    }

    /// One that isn't `ready` is dimmed and takes no focus and no press.
    pub(crate) fn confirm(&self, b: Stateful<Div>, ready: bool, window: &Window) -> Stateful<Div> {
        if !ready {
            return crate::bots::tasks::off(b);
        }
        filled_stop(b).track_focus(&self.confirm).when(self.confirm.is_focused(window), |b| b.child(mark("focused")))
    }

    pub(crate) fn trap(&self, sheet: impl IntoElement) -> Div {
        div().absolute().inset_0().child(div().size_full().child(sheet).focus_trap("sheet", &self.sheet))
    }
}

/// Whether `o` is a bot's sheet.
fn ruled(o: &Overlay) -> bool {
    use Overlay::*;
    matches!(o, NewBot | DeleteBot(_) | BotTask | NewThread | BotFeedback | MergeBotPr(_) | WakeEditor)
}

impl Desktop {
    /// Remembers what had the focus as `o` opens, to give it back.
    pub(super) fn note_opener(&mut self, o: &Overlay, window: &Window, cx: &App) {
        let returns = ruled(o) || matches!(o, Overlay::WorkerLog(_));
        self.bot_screens.sheet_focus.opener = if returns { window.focused(cx) } else { None };
    }

    /// Gives the focus back to what opened the sheet; false when that isn't known.
    pub(super) fn focus_opener(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let opener = self.bot_screens.sheet_focus.opener.take();
        if let Some(f) = &opener {
            window.focus(f, cx);
            cx.notify();
        }
        opener.is_some()
    }

    pub(super) fn trapped(&self, o: &Overlay, body: Div) -> Div {
        if ruled(o) { self.bot_screens.sheet_focus.trap(body) } else { body }
    }
}
