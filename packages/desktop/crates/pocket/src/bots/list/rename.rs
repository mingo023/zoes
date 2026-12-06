//! A bot's or a group's name, edited in its row from its menu's Rename…: Enter or leaving the field saves, Esc drops
//! it.

use super::{BotList, BotListEvent};
use crate::sidebar::rename::rename_field;
use gpui_kit::component::input::InputState;
use gpui_kit::*;

/// Whose name a rename edits.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Named {
    Bot(String),
    Group(String),
}

pub(crate) struct Renaming {
    named: Named,
    input: Entity<InputState>,
    _sub: Subscription,
}

impl BotList {
    pub(crate) fn begin_rename(&mut self, named: Named, current: String, window: &mut Window, cx: &mut Context<Self>) {
        let (input, sub) = rename_field(current, window, cx, Self::finish_rename);
        self.rename = Some(Renaming { named, input, _sub: sub });
        cx.notify();
    }

    fn finish_rename(&mut self, cx: &mut Context<Self>) {
        if let Some(r) = self.rename.take() {
            let typed = r.input.read(cx).value().to_string();
            cx.emit(BotListEvent::Renamed(r.named, typed));
        }
        cx.notify();
    }

    /// The field editing bot `id`'s name, while one is open.
    pub(super) fn renaming_bot(&self, id: &str) -> Option<&Entity<InputState>> {
        self.rename.as_ref().filter(|r| matches!(&r.named, Named::Bot(b) if b == id)).map(|r| &r.input)
    }

    /// The field editing group `id`'s name, while one is open.
    pub(super) fn renaming_group(&self, id: &str) -> Option<&Entity<InputState>> {
        self.rename.as_ref().filter(|r| matches!(&r.named, Named::Group(g) if g == id)).map(|r| &r.input)
    }

    /// Drops an open rename unsaved; true when there was one.
    pub(crate) fn cancel_rename(&mut self, cx: &mut Context<Self>) -> bool {
        let dropped = self.rename.take().is_some();
        if dropped {
            cx.notify();
        }
        dropped
    }
}
