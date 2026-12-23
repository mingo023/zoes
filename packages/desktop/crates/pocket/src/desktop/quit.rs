use crate::actions::Quit;
use crate::desktop::Desktop;
use crate::desktop::chrome::Confirm;
use crate::status::Status;
use agents::design::editing::Editing;
use gpui_kit::*;
use std::sync::atomic::{AtomicBool, Ordering};

/// Set while the quit alert is up: ⌘Q still reaches the window under the sheet, and a second alert would queue behind the first.
static ALERT_UP: AtomicBool = AtomicBool::new(false);
const QUIT: usize = 0;

#[derive(Debug, PartialEq)]
enum Ask {
    DiscardEdits(usize),
    Alert,
    Nothing,
    Quit,
}

fn ask(unsaved: usize, alert_up: bool, confirm: bool) -> Ask {
    if unsaved > 0 {
        Ask::DiscardEdits(unsaved)
    } else if alert_up {
        Ask::Nothing
    } else if confirm {
        Ask::Alert
    } else {
        Ask::Quit
    }
}

/// How many edits quitting would lose: of files, and of `designs`, whose drafts are only in memory too.
fn unsaved<'a>(files: usize, designs: impl Iterator<Item = &'a Editing>) -> usize {
    files + designs.filter(|e| e.draft().is_some()).count()
}

impl Desktop {
    pub(crate) fn unsaved(&self, cx: &App) -> usize {
        let designs = self.browsers.design.read(cx).editors.values().map(|e| e.read(cx).editing());
        unsaved(self.preview.read(cx).drafts.len(), designs)
    }

    pub fn quit(&mut self, _: &Quit, window: &mut Window, cx: &mut Context<Self>) {
        let working = self.agents.list.iter().filter(|a| Status::of(a) == Some(Status::Working)).count();
        match ask(self.unsaved(cx), ALERT_UP.load(Ordering::Relaxed), self.store.general.confirm_quit.asks(working)) {
            Ask::DiscardEdits(unsaved) => {
                self.ask(Confirm::Quit(unsaved), cx);
                cx.notify();
            }
            Ask::Alert => {
                ALERT_UP.store(true, Ordering::Relaxed);
                let answer =
                    window.prompt(PromptLevel::Info, "Are you sure you want to quit?", None, &[PromptButton::ok("Quit"), PromptButton::cancel("Cancel")], cx);
                cx.spawn(async move |_, cx| {
                    let quit = answer.await == Ok(QUIT);
                    ALERT_UP.store(false, Ordering::Relaxed);
                    if quit {
                        cx.update(|cx| cx.quit());
                    }
                })
                .detach();
            }
            Ask::Nothing => {}
            Ask::Quit => cx.quit(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Ask, Editing, ask, unsaved};
    use std::sync::Arc;

    #[test]
    fn a_design_whose_edit_pocketd_has_not_taken_counts_as_unsaved_as_a_file_does() {
        let made = |then: fn(&mut Editing)| {
            let mut e = Editing::new(1, Arc::new(b"a".to_vec()));
            e.edit(Arc::new(b"b".to_vec()));
            then(&mut e);
            e
        };
        let clean = Editing::new(1, Arc::new(b"a".to_vec()));
        let saved = made(|e| e.saved(2));
        let kept: [fn(&mut Editing); 4] = [|e| e.unsent(), |e| e.conflicted(), |e| e.failed("disk full".into()), |e| _ = e.lost()];
        assert_eq!(unsaved(2, [&clean, &saved].into_iter()), 2);
        let kept = kept.map(made);
        assert_eq!(unsaved(1, kept.iter().chain([&saved])), 5);
    }

    #[test]
    fn quitting_asks_about_unsaved_edits_before_the_alert_and_never_stacks_alerts() {
        assert_eq!(ask(2, false, true), Ask::DiscardEdits(2));
        assert_eq!(ask(0, false, true), Ask::Alert);
        assert_eq!(ask(0, true, true), Ask::Nothing);
    }

    #[test]
    fn with_nothing_to_confirm_quitting_quits_unless_edits_are_unsaved() {
        assert_eq!(ask(0, false, false), Ask::Quit);
        assert_eq!(ask(1, false, false), Ask::DiscardEdits(1));
    }
}
