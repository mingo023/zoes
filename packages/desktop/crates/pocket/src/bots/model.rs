use super::{Bots, Desktop};
use crate::chat::composer::{above, hand_focus};
use crate::composer::model_menu::Selection;
use crate::composer::{Composer, ComposerEvent};
use agents::bots::{Bot, Edit};
use gpui_kit::component::input::{InputState, TextareaState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use store::LaunchPick;

/// What holds the menu of a bot's models. Its prompt is never drawn.
pub(super) fn picker(window: &mut Window, cx: &mut Context<Desktop>) -> Entity<Composer> {
    let prompt = cx.new(|cx| TextareaState::new(window, cx));
    let search = cx.new(|cx| InputState::new(window, cx).placeholder(i18n::t("Search models")));
    cx.new(|_| Composer { bot: true, ..Composer::new(prompt, search) })
}

impl Bots {
    /// Gives the keys back to `input` once the menu of models, which takes them, is shut.
    fn hand_back(&self, input: FocusHandle, cx: &App) -> Option<impl IntoElement + use<>> {
        let c = self.models.read(cx);
        let slider = c.draft.slider.borrow().focus.clone();
        c.draft.menu.is_none().then(|| hand_focus(std::iter::once(c.search.focus_handle(cx)).chain(slider).collect(), input))
    }
}

impl Desktop {
    /// The model `bot` runs on, which opens the menu that picks another. The keys go back to `input` once that shuts.
    pub(super) fn bot_model_pill(&self, bot: &Bot, input: FocusHandle, cx: &mut Context<Self>) -> Div {
        let pick = LaunchPick { provider: bot.provider.clone(), model: bot.model.clone(), effort: bot.effort.clone(), ..LaunchPick::default() };
        let launch = self.launch(&self.bots.models, &pick, None, cx);
        let pill = self.bots.models.update(cx, |c, cx| c.model_pill(&launch, above, cx));
        pill.when_some(self.bots.hand_back(input, cx), |d, back| d.child(back))
    }

    pub(super) fn on_bot_models(&mut self, c: &Entity<Composer>, ev: &ComposerEvent, window: &mut Window, cx: &mut Context<Self>) {
        let ComposerEvent::Picked { entry, selection, from, .. } = ev else { return self.composer_event(c, ev, window, cx) };
        let Some(id) = self.bot_shown().map(|b| b.id.clone()) else { return };
        let pick = self.model_picked(entry, selection, from, cx);
        self.edit_bot(&id, Edit { provider: Some(pick.provider), model: Some(pick.model), effort: Some(pick.effort), ..Edit::default() }, cx);
        if matches!(selection, Selection::Row) {
            c.update(cx, |c, cx| c.shut_menu(cx));
        }
    }
}
