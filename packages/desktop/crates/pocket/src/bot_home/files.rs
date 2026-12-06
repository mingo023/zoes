//! Bot Home's Files tab: the bot's soul, its memory index and its skills; a click opens one in the soul editor.

use super::BotHomeEvent;
use super::logic::FileRow;
use super::rows::{column, row, section};
use gpui_kit::*;
use theme::*;

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct FilesFrame {
    pub files: Vec<FileRow>,
}

impl EventEmitter<BotHomeEvent> for Files {}

#[derive(Default)]
pub(crate) struct Files {
    frame: FilesFrame,
}

impl Files {
    pub(crate) fn set(&mut self, frame: FilesFrame, cx: &mut Context<Self>) {
        if self.frame != frame {
            self.frame = frame;
            crate::region::notify_after_draw(cx);
        }
    }
}

impl Render for Files {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = self
            .frame
            .files
            .iter()
            .enumerate()
            .map(|(i, f)| {
                let path = f.path.clone();
                let detail = if f.path.starts_with("skills/") { f.path.as_str() } else { "" };
                row(("bot-file", i), icon("file", 14., TEXT_3).into_any_element(), &f.label, detail)
                    .cursor_pointer()
                    .children(f.waiting.then(|| ui::tag("Waiting for approval")))
                    .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| cx.emit(BotHomeEvent::OpenFile(path.clone()))))
                    .into_any_element()
            })
            .collect();
        column("bot-files").child(section("Files", self.frame.files.len(), rows, None))
    }
}
