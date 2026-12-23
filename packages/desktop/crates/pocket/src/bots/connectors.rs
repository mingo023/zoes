//! A bot's connectors in Manage: the MCP servers it has, each with Remove, and a form adding an HTTP one by address and
//! token, which a connector card in its chat opens with the name the bot asked for.

use super::keys::named;
use super::manage::{line, record};
use super::tasks::small;
use super::writes::{Write, Writes};
use agents::bots::BotInfo;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::{Value, json};
use std::cell::Cell;
use std::rc::Rc;
use theme::*;
use ui::Variant;

fn add_key(bot: &str) -> String {
    format!("connector-{bot}")
}

/// What `bot.connector.set` takes for an HTTP server at `url`: a token goes in as a secret, sent as a bearer header.
pub(crate) fn http(url: &str, token: &str) -> Result<(Value, Value), &'static str> {
    let url = url.trim();
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("The address starts with https://");
    }
    let token = token.trim();
    if token.is_empty() {
        return Ok((json!({"type": "http", "url": url}), json!({})));
    }
    let bearer = if token.to_ascii_lowercase().starts_with("bearer ") { token.to_string() } else { format!("Bearer {token}") };
    Ok((json!({"type": "http", "url": url, "headers": {"Authorization": "{{secret:TOKEN}}"}}), json!({"TOKEN": bearer})))
}

pub(crate) struct ConnectorsView {
    bot: Option<BotInfo>,
    name: Entity<InputState>,
    url: Entity<InputState>,
    token: Entity<InputState>,
    error: Option<&'static str>,
    /// The form shows.
    adding: bool,
    opener: FocusHandle,
    /// How wide the rows were last laid out.
    width: Rc<Cell<f32>>,
    writes: Writes,
    _subs: Vec<Subscription>,
}

impl ConnectorsView {
    pub(crate) fn new(writes: Writes, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = |placeholder: &'static str, window: &mut Window, cx: &mut Context<Self>| cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let (name, url, token) = (field("linear", window, cx), field("https://example.com", window, cx), field("Token (optional)", window, cx));
        let subs = [&name, &url, &token]
            .map(|input| {
                cx.subscribe(input, |this, _, ev: &InputEvent, cx| {
                    if let InputEvent::Change = ev {
                        this.error = None;
                        cx.notify();
                    }
                })
            })
            .into();
        Self { bot: None, name, url, token, error: None, adding: false, opener: cx.focus_handle().tab_stop(true), width: Rc::default(), writes, _subs: subs }
    }

    pub(crate) fn set(&mut self, bot: &BotInfo, cx: &mut Context<Self>) {
        if self.bot.as_ref() != Some(bot) {
            self.adding &= self.bot.as_ref().is_none_or(|b| b.id == bot.id);
            self.bot = Some(bot.clone());
            cx.notify();
        }
    }

    /// Opens the form on connector `name`, which the bot asked for.
    pub(crate) fn ask_for(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.adding = true;
        self.name.update(cx, |s, cx| s.set_value(name.to_string(), window, cx));
        self.url.update(cx, |s, cx| s.focus(window, cx));
        cx.notify();
    }

    fn add(&mut self, cx: &mut Context<Self>) {
        let Some(bot) = self.bot.as_ref().map(|b| b.id.clone()) else { return };
        let name = self.name.read(cx).value().trim().to_string();
        if name.is_empty() {
            self.error = Some("Name the connector");
            return cx.notify();
        }
        match http(&self.url.read(cx).value(), &self.token.read(cx).value()) {
            Ok((config, secrets)) => {
                let (form, held, added) = (cx.entity(), bot.clone(), name.clone());
                let write = Write::new(add_key(&bot), format!("add {name}"), move |out| out.bot_connector_set(&bot, &name, &config, &secrets))
                    .then(move |_, window, cx| form.update(cx, |c, cx| c.shut(window, cx)))
                    .landed(move |a| a.bots.bot(&held).is_some_and(|b| b.connectors.contains(&added)));
                self.writes.send(write, cx);
            }
            Err(e) => self.error = Some(e),
        }
        cx.notify();
    }

    /// Shuts the form if it is open, giving what opened it the focus.
    pub(crate) fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let open = self.adding;
        if open {
            self.shut(window, cx);
            window.focus(&self.opener, cx);
        }
        open
    }

    /// Shuts the form with nothing in it.
    fn shut(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        (self.adding, self.error) = (false, None);
        if let Some(bot) = &self.bot {
            self.writes.forget(&add_key(&bot.id));
        }
        for input in [&self.name, &self.url, &self.token] {
            input.update(cx, |s, cx| s.set_value("", window, cx));
        }
        cx.notify();
    }

    fn form(&self, bot: &str, cx: &mut Context<Self>) -> Stateful<Div> {
        let field = |id: &'static str, label: &'static str, input: &Entity<InputState>| {
            let input = ui::field_box().h(px(34.)).px(px(10.)).flex().items_center().child(Input::new(input).appearance(false).p_0().text_size(px(13.)));
            div().id(id).flex().flex_col().gap(px(6.)).child(ui::field_label(label)).child(input)
        };
        let key = add_key(bot);
        let label = if self.writes.failed(&key) { "Retry" } else { self.writes.label(&key, "Add connector", "Saving…") };
        let add = small("bot-connector-add", Variant::Primary, None, label);
        let add = self.writes.press(&key, add, cx.listener(|this, _: &ClickEvent, _, cx| this.add(cx)));
        let cancel =
            small("bot-connector-cancel", Variant::Ghost, None, "Cancel").on_click(cx.listener(|this, _: &ClickEvent, window, cx| _ = this.escape(window, cx)));
        let said = match (self.error, self.writes.said(&key)) {
            (Some(e), _) => div().text_color(FAILED_TEXT).child(e),
            (_, Some(said)) => said,
            _ => div().text_color(TEXT_2).child(format!("The token is kept as a secret on {}.", channel::this_machine!())),
        };
        let buttons = div().flex().flex_wrap().justify_end().gap(px(8.)).child(cancel).child(add);
        let foot = div().flex().flex_col().gap(px(8.)).child(said.text_size(px(12.)).line_height(px(17.))).child(buttons);
        div()
            .id("manage-Skills-new-connector")
            .mx(px(10.))
            .mt(px(4.))
            .p(px(12.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .rounded(px(10.))
            .shadow(vec![ui::ring(SEPARATOR, 1.)])
            .child(field("field-name", "Name", &self.name))
            .child(field("field-address", "Address", &self.url))
            .child(field("field-token", "Token", &self.token))
            .child(foot)
    }
}

/// Whether a connector's name, its state and its button fit on one line `room` wide, 0 before it is known.
fn on_one_line(room: f32, name: &str, window: &Window) -> bool {
    let wide = |text: &str, size: f32, weight: FontWeight| {
        let mut style = window.text_style();
        style.font_weight = weight;
        window.text_system().shape_line(text.to_string().into(), px(size), &[style.to_run(text.len())], None).width.as_f32()
    };
    let button = wide("Removing…", 13., FontWeight::MEDIUM) + 20.;
    room == 0. || 10. + 14. + 8. + wide(name, 13., FontWeight::NORMAL) + 8. + wide("Connected", 12., FontWeight::NORMAL) + 8. + button + 4. <= room
}

impl Render for ConnectorsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(bot) = self.bot.clone() else { return div() };
        let rows = bot.connectors.iter().map(|name| {
            let (id, old) = (bot.id.clone(), name.clone());
            let (gone, held, key) = (old.clone(), id.clone(), format!("connector-{}-{name}", bot.id));
            let write = Write::new(key.clone(), format!("remove {name}"), move |out| out.bot_connector_delete(&id, &old))
                .landed(move |a| a.bots.bot(&held).is_none_or(|b| !b.connectors.contains(&gone)));
            let remove = small("bot-connector-remove", Variant::Ghost, None, self.writes.label(&key, "Remove", "Removing…"));
            let remove = self.writes.press(&key, remove, cx.listener(move |this, _: &ClickEvent, _, cx| this.writes.send(write.clone(), cx)));
            let connected = div().flex_none().text_size(px(12.)).line_height(px(17.)).text_color(SUCCESS_TEXT).child("Connected");
            let name_of = div().flex_1().min_w_0().text_size(px(13.)).line_height(px(19.)).text_color(TEXT).child(name.clone());
            let head = div().flex().gap(px(8.)).child(div().h(px(19.)).flex().flex_none().items_center().child(icon("link", 14., TEXT_2))).child(name_of);
            let row = div().pl(px(10.)).pr(px(4.)).flex();
            let row = if on_one_line(self.width.get(), name, window) {
                row.min_h(px(40.)).items_center().gap(px(8.)).child(head.flex_1().min_w_0()).child(connected).child(remove)
            } else {
                let foot = div().pl(px(22.)).flex().items_center().justify_between().gap(px(8.)).child(connected).child(remove);
                row.py(px(6.)).flex_col().gap(px(4.)).child(head).child(foot)
            };
            named(record(super::manage::logic::Group::Skills, "connector-", name), row).children(self.writes.note(&key))
        });
        let rows: Vec<_> = rows.collect();
        let add = (!self.adding).then(|| {
            let add = small("bot-connector-new", Variant::Secondary, Some("plus"), "Add an MCP server").track_focus(&self.opener).on_click(cx.listener(
                |this, _: &ClickEvent, window, cx| {
                    this.adding = true;
                    this.name.update(cx, |s, cx| s.focus(window, cx));
                    cx.notify();
                },
            ));
            div().px(px(10.)).pt(px(4.)).flex().child(add)
        });
        let width = self.width.clone();
        let probe = canvas(
            move |bounds, window, _| {
                let w = bounds.size.width.as_f32();
                if width.replace(w) != w {
                    window.refresh();
                }
            },
            |_, _, _, _| {},
        );
        div()
            .relative()
            .child(probe.absolute().inset_0())
            .when(rows.is_empty(), |d| d.child(line("No connectors yet")))
            .children(rows)
            .children(add)
            .children(self.adding.then(|| self.form(&bot.id, cx)))
    }
}

#[cfg(test)]
mod tests {
    use super::http;
    use serde_json::json;

    #[test]
    fn an_http_connector_sends_its_token_as_a_secret_bearer_header_as_the_golden_does() {
        let want: serde_json::Value =
            serde_json::from_str(include_str!("../../../../../pocketd/internal/proto/testdata/golden/client/bot_connector_set.json")).unwrap();
        let (config, secrets) = http(" https://mcp.linear.app/mcp ", "lin_123").unwrap();
        assert_eq!((config, secrets), (want["config"].clone(), want["secrets"].clone()));
        assert_eq!(http("https://x.dev/mcp", "").unwrap(), (json!({"type": "http", "url": "https://x.dev/mcp"}), json!({})));
        assert!(http("mcp.linear.app", "").is_err());
    }
}
