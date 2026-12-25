use super::{Triage, TriageEvent};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;

const SIGN_IN: &str = "gh auth login";
const INSTALL: &str = "brew install gh && gh auth login";

impl Triage {
    pub(super) fn accounts_need_a_look(&self) -> bool {
        !self.failures.is_empty()
    }

    pub(super) fn all_accounts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.list.off.clear();
        self.narrowed(window, cx);
    }

    /// Whose pull requests the list holds, and which machines have nobody signed in.
    pub(super) fn accounts_menu(&self, cx: &mut Context<Self>) -> Div {
        let rows = self.accounts.iter().enumerate().map(|(i, account)| {
            let on = !self.list.off.contains(&account.login);
            let failed = self.failures.contains_key(&account.login);
            let note = if failed { "Couldn't read it; showing what was last read".to_string() } else { account.machines.join(", ") };
            let login = account.login.clone();
            div()
                .id(("triage-account", i))
                .min_h(px(44.))
                .px(px(10.))
                .py(px(5.))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(10.))
                .rounded(px(8.))
                .cursor_pointer()
                .hover(|s| s.bg(FILL_2))
                .child(ui::checkbox(on))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().truncate().text_size(px(13.)).line_height(px(18.)).text_color(TEXT).child(account.login.clone()))
                        .child(div().truncate().text_size(px(12.)).line_height(px(16.)).text_color(if failed { FAILED_TEXT } else { TEXT_3 }).child(note)),
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    if !this.list.off.remove(&login) {
                        this.list.off.insert(login.clone());
                    }
                    this.narrowed(window, cx);
                }))
        });
        let rows: Vec<_> = rows.collect();
        let retry = (!self.failures.is_empty()).then(|| {
            ui::menu_pick("triage-accounts-retry", icon("reload", 13., TEXT_2), "Try again", false)
                .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(TriageEvent::Reload)))
        });
        let absent = self.absent.iter().enumerate().map(|(i, a)| {
            let said = if a.installed { format!("{} isn't signed in to GitHub", a.machine) } else { format!("{} has no GitHub CLI", a.machine) };
            div().px(px(10.)).py(px(6.)).flex().flex_col().gap(px(6.)).text_size(px(12.5)).text_color(TEXT_2).child(said).child(self.command(
                ("triage-command", i),
                if a.installed { SIGN_IN } else { INSTALL },
                cx,
            ))
        });
        let absent: Vec<_> = absent.collect();
        let popup = self.popup("triage-accounts-menu", 280., cx);
        let menu = popup
            .child(ui::menu_label("GitHub accounts"))
            .children(rows)
            .children(retry)
            .when(!absent.is_empty() && !self.accounts.is_empty(), |d| d.child(ui::menu_divider()))
            .children(absent);
        ui::dropdown_right(34., ui::menu_in("triage-accounts-in", menu))
    }

    fn command(&self, id: impl Into<ElementId>, text: &'static str, cx: &mut Context<Self>) -> Stateful<Div> {
        div()
            .id(id)
            .h(px(28.))
            .px(px(9.))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded(px(7.))
            .bg(FILL_2)
            .cursor_pointer()
            .hover(|s| s.bg(FILL_3))
            .child(div().flex_1().min_w_0().truncate().font_family(MONO).text_size(px(12.)).text_color(TEXT_BODY).child(text))
            .child(icon("copy", 12., TEXT_3))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(text.into()));
                this.pr.update(cx, |p, cx| p.notify_pr("Copied the command".into(), None, cx));
            }))
    }

    /// The whole list's place, until some machine's `gh` is signed in.
    pub(super) fn signed_out(&self, cx: &mut Context<Self>) -> Div {
        let installed = self.absent.iter().any(|a| a.installed);
        let (title, command) =
            if installed { ("Sign in to GitHub to see your pull requests", SIGN_IN) } else { ("Install the GitHub CLI to see your pull requests", INSTALL) };
        div()
            .flex_1()
            .min_h_0()
            .px(px(20.))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(12.))
            .text_center()
            .text_size(px(13.))
            .text_color(TEXT_2)
            .child(title)
            .child(self.command("triage-sign-in", command, cx))
            .child(self.act("triage-signed-in", "Check again").on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(TriageEvent::Reload))))
    }
}
