use crate::desktop::Desktop;
use gpui_kit::*;
use theme::*;

/// Lines a folded text shows; one only a few over shows whole.
const SHOWN: usize = 10;
const SPARE: usize = 4;

/// Whether `text` is long enough to fold where a line holds about `cols` letters.
fn folds(text: &str, cols: usize) -> bool {
    text.lines().map(|l| l.chars().count().max(1).div_ceil(cols)).sum::<usize>() > SHOWN + SPARE
}

/// What a text is folded by.
pub(super) struct Fold<'a> {
    /// The text's own id, among all the bots'.
    pub(super) id: String,
    pub(super) text: &'a str,
    pub(super) cols: usize,
    pub(super) line: f32,
    pub(super) ink: Token,
}

impl Desktop {
    pub(super) fn unfolded(&self, id: &str) -> bool {
        self.bots.unfolded.contains(id)
    }

    pub(super) fn toggle_fold(&mut self, id: &str, cx: &mut Context<Self>) {
        // Else a chat at its end jumps to the end of what was just unfolded.
        self.bots.talks.values().for_each(|t| t.hold_still());
        if !self.bots.unfolded.remove(id) {
            self.bots.unfolded.insert(id.to_string());
        }
        cx.notify();
    }

    /// `body`, which shows `f.text`, cut to its first lines over "Show more" when it is long.
    pub(super) fn folded(&self, f: Fold, body: impl IntoElement, cx: &mut Context<Self>) -> Div {
        if !folds(f.text, f.cols) {
            return div().min_w_0().child(body);
        }
        let open = self.unfolded(&f.id);
        let id = f.id.clone();
        let toggle = div()
            .id(SharedString::from(format!("fold-{}", f.id)))
            .mt(px(6.))
            .text_size(px(12.5))
            .font_weight(FontWeight::MEDIUM)
            .text_color(f.ink)
            .cursor_pointer()
            .hover(|s| s.opacity(0.75))
            .child(i18n::t(if open { "Show less" } else { "Show more" }))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.toggle_fold(&id, cx)));
        let body = div().min_w_0().overflow_hidden().child(body);
        let body = if open { body } else { body.h(px(f.line * SHOWN as f32)) };
        div().min_w_0().child(body).child(div().flex().child(toggle))
    }
}

#[cfg(test)]
mod tests {
    use super::folds;

    #[test]
    fn a_text_folds_by_the_lines_it_takes_whether_they_wrap_or_break() {
        assert!(!folds(&"line\n".repeat(14), 60));
        assert!(folds(&"line\n".repeat(15), 60));
        assert!(!folds(&"é".repeat(14 * 60), 60));
        assert!(folds(&"é".repeat(14 * 60 + 1), 60));
        assert!(folds(&"\n".repeat(20), 60), "empty lines take room too");
    }
}
