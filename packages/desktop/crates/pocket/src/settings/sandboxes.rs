//! Settings › Sandboxes: the Instabox account sandboxes are made on, the sign-ins they get, and the size of a new one.

use super::catalog::Setting;
use super::cloud::{icon_tile, tiled_row};
use super::machines::{Item, form_error, input, more, small};
use super::{SandboxAct, Section, Settings, SettingsEvent, footnote, row, segmented_control};
use crate::sandbox::{Ask, login_name, price, size_label};
use agents::sandbox::{Account, Login};
use gpui_kit::*;
use i18n::{t, tf};
use theme::*;

const SIGN_INS: &str = "Signed in to Claude Code and GitHub.";
const NO_ACCOUNT: &str = "Machines from your Instabox account. Needs an API key.";
const OLD_SERVICE: &str = "Update Zoes\u{2019}s background service to use sandboxes";

pub(super) const ROWS: &[Setting] = &[
    Setting::custom("sandbox-instabox", "Providers", "Instabox", |d, _, cx| d.instabox_row(cx)).hint(NO_ACCOUNT),
    Setting::custom("sandbox-size", "New sandboxes", "Size", |d, s, cx| d.sandbox_size_row(s, cx)).hint("How big a machine each session gets."),
];

/// Where a provider's row stands.
#[derive(Debug, PartialEq)]
enum Stage {
    Unsupported,
    Checking,
    AddKey,
    SignIns,
    Ready,
}

fn stage(offered: bool, account: Option<&Account>) -> Stage {
    match account {
        _ if !offered => Stage::Unsupported,
        None => Stage::Checking,
        Some(a) if !a.connected => Stage::AddKey,
        Some(a) if a.claude && a.github => Stage::Ready,
        Some(_) => Stage::SignIns,
    }
}

/// Only a paid account has more than one size to pick.
fn picks_size(account: Option<&Account>) -> bool {
    account.is_some_and(|a| a.connected && a.sizes.len() > 1)
}

fn ready_tag() -> Div {
    ui::tag(t("Ready")).gap(px(6.)).child(ui::dot(6., SUCCESS))
}

fn note(text: impl Into<SharedString>) -> AnyElement {
    div().text_size(px(12.)).text_color(TEXT_3).child(text.into()).into_any_element()
}

impl Settings {
    pub(super) fn sandboxes_page(&mut self, cx: &mut Context<Self>) -> Div {
        let providers = self.setting_group(Section::Sandboxes, "Providers", cx);
        let sizes = picks_size(self.side.sandbox.account.as_ref()).then(|| self.setting_group(Section::Sandboxes, "New sandboxes", cx)).flatten();
        let foot = footnote(tf(
            "Sandboxes pause after 10 idle minutes and are deleted after 12 idle hours.\nOne with work you haven\u{2019}t pushed is kept. Your sign-ins on {} aren\u{2019}t copied to them.",
            &[t(channel::this_machine!(lower))],
        ));
        div().flex().flex_col().gap(px(22.)).children(providers).children(sizes).child(foot)
    }

    fn sandbox_button(&self, id: &'static str, v: ui::Variant, label: &'static str, act: SandboxAct, cx: &mut Context<Self>) -> AnyElement {
        small(id, v, t(label)).on_click(cx.listener(move |_, _: &ClickEvent, _, cx| cx.emit(SettingsEvent::Sandbox(act.clone())))).into_any_element()
    }

    fn instabox_row(&mut self, cx: &mut Context<Self>) -> Div {
        let side = &self.side.sandbox;
        let account = side.account.as_ref();
        let name = account.filter(|a| a.connected).and_then(|a| a.name.clone());
        let connected = || name.clone().unwrap_or_else(|| t("Connected").into());
        let stage = stage(side.offered, account);
        let (line, controls): (String, Vec<AnyElement>) = match stage {
            Stage::Unsupported => (t(OLD_SERVICE).into(), vec![]),
            Stage::Checking => (t(NO_ACCOUNT).into(), vec![note(t("Checking\u{2026}"))]),
            Stage::AddKey => {
                let add = small("sandbox-add-key", ui::Variant::Secondary, t("Add API key")).on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.sandbox_key = true;
                    let key = this.side.sandbox.key.clone();
                    key.into_iter().for_each(|k| k.update(cx, |k, cx| k.focus(window, cx)));
                    cx.notify();
                }));
                (t(NO_ACCOUNT).into(), if self.sandbox_key { vec![] } else { vec![add.into_any_element()] })
            }
            Stage::SignIns => (tf("{} \u{b7} finish signing in below.", &[&connected()]), vec![self.instabox_more(cx)]),
            Stage::Ready => (t(SIGN_INS).into(), vec![ready_tag().into_any_element(), self.instabox_more(cx)]),
        };
        let head = tiled_row(icon_tile("cloud"), "Instabox", line, controls);
        let under: Vec<Div> = match stage {
            Stage::AddKey if self.sandbox_key => vec![self.key_form(cx)],
            Stage::SignIns => [Login::Claude, Login::Github].map(|l| self.login_row(l, cx)).into(),
            _ => vec![],
        };
        let side = &self.side.sandbox;
        let error =
            side.error.clone().filter(|_| stage != Stage::AddKey).map(|e| div().pl(px(54.)).pr(px(14.)).pb(px(10.)).child(form_error("sandbox-error", e)));
        div().flex().flex_col().child(head).children(under).children(error)
    }

    fn instabox_more(&self, cx: &mut Context<Self>) -> AnyElement {
        let disconnect = Item::new("Disconnect", |this, cx| {
            this.menu = None;
            this.sandbox_key = false;
            cx.emit(SettingsEvent::Sandbox(SandboxAct::Disconnect));
            cx.notify();
        })
        .danger();
        more(0, "instabox".into(), "Instabox", vec![disconnect], self, cx).into_any_element()
    }

    fn key_form(&self, cx: &mut Context<Self>) -> Div {
        let side = &self.side.sandbox;
        let Some(key) = &side.key else { return div() };
        let connect = if side.busy == Some(Ask::Connect) {
            small("sandbox-connect", ui::Variant::Primary, t("Checking\u{2026}")).opacity(0.6).cursor_default().into_any_element()
        } else {
            self.sandbox_button("sandbox-connect", ui::Variant::Primary, "Connect", SandboxAct::Connect, cx)
        };
        let cancel = small("sandbox-cancel-key", ui::Variant::Ghost, t("Cancel")).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
            this.sandbox_key = false;
            cx.emit(SettingsEvent::Sandbox(SandboxAct::ClearKey));
            cx.notify();
        }));
        let field = div().flex().items_center().gap(px(8.)).child(div().flex_1().child(input(key, true, self.has_focus(key, cx)))).child(cancel).child(connect);
        let error = side.error.clone().map(|e| form_error("sandbox-key-error", e));
        div().pl(px(54.)).pr(px(14.)).pb(px(12.)).flex().flex_col().gap(px(8.)).child(field).children(error)
    }

    /// Claude Code's or GitHub's sign-in, kept for every sandbox.
    fn login_row(&self, login: Login, cx: &mut Context<Self>) -> Div {
        let side = &self.side.sandbox;
        let signed_in = side.account.as_ref().is_some_and(|a| match login {
            Login::Claude => a.claude,
            Login::Github => a.github,
        });
        let (id, hint) = match login {
            Login::Claude => ("sandbox-claude", "So the agent can run."),
            Login::Github => ("sandbox-github", "To copy your code, push and open pull requests."),
        };
        let page = side.page.as_ref();
        let controls: Vec<AnyElement> = if signed_in {
            vec![note(t("Signed in")), icon("check", 13., SUCCESS).into_any_element()]
        } else if side.busy == Some(Ask::SignIn(login)) {
            let code = page.and_then(|p| p.code.clone()).map(|c| {
                let copied = c.clone();
                ui::tag(c)
                    .id("sandbox-code")
                    .font_family(MONO)
                    .cursor_pointer()
                    .on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(copied.clone())))
                    .into_any_element()
            });
            let again = page.map(|_| self.sandbox_button("sandbox-open-again", ui::Variant::Ghost, "Open again", SandboxAct::OpenAgain, cx));
            let waiting = code.is_none().then(|| note(t(if page.is_some() { "Waiting for your browser…" } else { "Opening browser\u{2026}" })));
            let cancel = self.sandbox_button("sandbox-cancel", ui::Variant::Ghost, "Cancel", SandboxAct::CancelSignIn, cx);
            [waiting, code, again, Some(cancel)].into_iter().flatten().collect()
        } else {
            vec![self.sandbox_button(id, ui::Variant::Secondary, "Sign in", SandboxAct::SignIn(login), cx)]
        };
        let line =
            if page.is_some_and(|p| p.code.is_some()) && side.busy == Some(Ask::SignIn(login)) { "Type this code on the page that opened." } else { hint };
        let text = div()
            .flex_1()
            .min_w_0()
            .child(div().text_size(px(13.)).line_height(px(18.)).text_color(TEXT).child(login_name(login)))
            .child(div().text_size(px(12.)).line_height(px(16.)).text_color(TEXT_3).child(t(line)));
        div()
            .ml(px(54.))
            .pr(px(14.))
            .py(px(8.))
            .flex()
            .items_center()
            .gap(px(12.))
            .border_t(px(0.5))
            .border_color(SEPARATOR)
            .child(text)
            .child(div().flex().flex_none().items_center().gap(px(8.)).children(controls))
    }

    fn sandbox_size_row(&mut self, setting: &'static Setting, cx: &mut Context<Self>) -> Div {
        let account = self.side.sandbox.account.as_ref().filter(|a| picks_size(Some(a)));
        let Some(a) = account else { return row(t(setting.label), setting.hint, div()) };
        let sizes = a.sizes.clone();
        let chosen = sizes.iter().position(|s| s.chosen).unwrap_or(0);
        let hint = a.size().map(|s| tf("{} while it runs, billed by Instabox.", &[&price(s.hourly)]));
        let labels = sizes.iter().map(|s| size_label(s.vcpus, s.mem_mib).into()).collect();
        let pick = move |_: &mut Settings, i: usize, cx: &mut Context<Settings>| {
            if let Some(s) = sizes.get(i) {
                cx.emit(SettingsEvent::Sandbox(SandboxAct::Size { vcpus: s.vcpus, mem_mib: s.mem_mib }));
            }
        };
        row(t(setting.label), hint.as_deref(), segmented_control("sandbox-size", labels, chosen, pick, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::{Stage, picks_size, stage};
    use agents::sandbox::{Account, Size};

    #[test]
    fn instabox_asks_for_a_key_then_both_sign_ins_then_is_ready() {
        assert_eq!(stage(false, None), Stage::Unsupported);
        assert_eq!(stage(true, None), Stage::Checking);
        assert_eq!(stage(true, Some(&Account::default())), Stage::AddKey);
        let half = Account { connected: true, claude: true, ..Account::default() };
        assert_eq!(stage(true, Some(&half)), Stage::SignIns);
        assert_eq!(stage(true, Some(&Account { github: true, ..half })), Stage::Ready);
    }

    #[test]
    fn a_free_account_has_no_size_to_pick() {
        let with = |n| Account { connected: true, sizes: vec![Size::default(); n], ..Account::default() };
        assert!(!picks_size(Some(&with(1))));
        assert!(picks_size(Some(&with(3))));
    }
}
