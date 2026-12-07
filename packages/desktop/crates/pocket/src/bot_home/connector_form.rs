//! The Add connector sheet, in the Add project sheet's style: a name, Command or URL, and Environment/Headers rows,
//! each with a Secret switch. Desktop sends what it builds (`bot.connector.set`).

pub(crate) mod draft;

use crate::modals::add_project::{SHEET_TOP, group};
use crate::modals::form::footer;
use crate::modals::new_bot::scroll_area;
use draft::{ConnectorDraft, Transport, VarRow};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;
use ui::Variant;

pub(crate) enum ConnectorFormEvent {
    Close,
    Submit,
}

struct RowInputs {
    key: Entity<InputState>,
    value: Entity<InputState>,
    secret: bool,
}

pub(crate) struct ConnectorForm {
    bot: String,
    taken: Vec<String>,
    name: Entity<InputState>,
    target: Entity<InputState>,
    transport: Transport,
    /// The transport the target's placeholder was last set for; render brings it up to date, as the segmented
    /// control's callback has no window to set it with.
    hint_for: Option<Transport>,
    rows: Vec<RowInputs>,
    /// The request sent and not yet answered.
    pub(crate) sending: Option<String>,
    /// pocketd's refusal of the last send.
    pub(crate) refused: Option<String>,
    scroll: ScrollHandle,
    /// Typing in any field redraws the sheet, so its note and Submit follow what is typed.
    subs: Vec<Subscription>,
}

impl EventEmitter<ConnectorFormEvent> for ConnectorForm {}

impl ConnectorForm {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("linear"));
        let target = cx.new(|cx| InputState::new(window, cx));
        let subs = vec![Self::redraw_on_type(&name, cx), Self::redraw_on_type(&target, cx)];
        Self {
            bot: String::new(),
            taken: Vec::new(),
            name,
            target,
            transport: Transport::Command,
            hint_for: None,
            rows: Vec::new(),
            sending: None,
            refused: None,
            scroll: ScrollHandle::new(),
            subs,
        }
    }

    fn redraw_on_type(input: &Entity<InputState>, cx: &mut Context<Self>) -> Subscription {
        cx.subscribe(input, |_, _, _: &InputEvent, cx| cx.notify())
    }

    /// Empties the sheet for `bot`, whose connectors now are `taken`, with one blank row.
    pub(crate) fn reset(&mut self, bot: &str, taken: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        *self = Self::new(window, cx);
        self.bot = bot.to_string();
        self.taken = taken;
        self.set_transport(Transport::Command, cx);
        self.add_row(window, cx);
    }

    fn set_transport(&mut self, t: Transport, cx: &mut Context<Self>) {
        self.transport = t;
        cx.notify();
    }

    /// Sets the target's placeholder for the transport shown, once per change of transport.
    fn sync_hint(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.hint_for == Some(self.transport) {
            return;
        }
        self.hint_for = Some(self.transport);
        let hint = match self.transport {
            Transport::Command => "npx -y search-console-mcp",
            Transport::Url => "https://mcp.linear.app/mcp",
        };
        self.target.update(cx, |s, cx| s.set_placeholder(hint, window, cx));
    }

    fn add_row(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let key = cx.new(|cx| InputState::new(window, cx).placeholder("NAME"));
        let value = cx.new(|cx| InputState::new(window, cx).placeholder("value"));
        self.subs.push(Self::redraw_on_type(&key, cx));
        self.subs.push(Self::redraw_on_type(&value, cx));
        self.rows.push(RowInputs { key, value, secret: false });
        cx.notify();
    }

    fn set_secret(&mut self, i: usize, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(r) = self.rows.get_mut(i) {
            r.secret = on;
            r.value.update(cx, |s, cx| s.set_masked(on, window, cx));
        }
        cx.notify();
    }

    /// What the sheet holds now, as plain values.
    pub(crate) fn draft(&self, cx: &App) -> ConnectorDraft {
        let text = |i: &Entity<InputState>| i.read(cx).value().to_string();
        ConnectorDraft {
            name: text(&self.name),
            transport: self.transport,
            target: text(&self.target),
            rows: self.rows.iter().map(|r| VarRow { key: text(&r.key), value: text(&r.value), secret: r.secret }).collect(),
        }
    }

    pub(crate) fn taken(&self) -> &[String] {
        &self.taken
    }

    /// Types a name, a target (a URL starts the URL transport) and rows `(key, value, secret)`, for capture.
    pub(crate) fn fill_for_capture(&mut self, name: &str, target: &str, rows: &[(&str, &str, bool)], window: &mut Window, cx: &mut Context<Self>) {
        let t = if target.starts_with("http") { Transport::Url } else { Transport::Command };
        self.set_transport(t, cx);
        self.name.update(cx, |s, cx| s.set_value(name, window, cx));
        self.target.update(cx, |s, cx| s.set_value(target, window, cx));
        self.rows.clear();
        for (i, (k, v, secret)) in rows.iter().enumerate() {
            self.add_row(window, cx);
            self.rows[i].key.update(cx, |s, cx| s.set_value(*k, window, cx));
            self.rows[i].value.update(cx, |s, cx| s.set_value(*v, window, cx));
            self.set_secret(i, *secret, window, cx);
        }
    }

    fn row_view(&self, i: usize, r: &RowInputs, cx: &mut Context<Self>) -> AnyElement {
        let field = |input: &Entity<InputState>, w: Option<f32>| {
            let b = ui::field_box().h(px(36.)).rounded(px(9.)).font_family(MONO);
            let b = if let Some(w) = w { b.w(px(w)) } else { b.flex_1() };
            b.child(div().flex_1().child(Input::new(input).appearance(false).p_0().text_size(px(13.))))
        };
        let secret = div()
            .id(("connector-secret", i))
            .flex()
            .items_center()
            .gap(px(6.))
            .text_size(px(12.))
            .text_color(TEXT_3)
            .child(ui::toggle(("connector-secret-toggle", i), r.secret))
            .child("Secret")
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                let on = !this.rows[i].secret;
                this.set_secret(i, on, window, cx);
            }));
        div().p(px(12.)).flex().items_center().gap(px(8.)).child(field(&r.key, Some(160.))).child(field(&r.value, None)).child(secret).into_any_element()
    }
}

impl Render for ConnectorForm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_hint(window, cx);
        let draft = self.draft(cx);
        let problem = draft.problem(&self.taken);
        let touched = !draft.name.trim().is_empty() || !draft.target.trim().is_empty();
        let segments = vec![
            ui::Segment { icon: Some("terminal"), value: Transport::Command, label: "Command".into(), badge: None },
            ui::Segment { icon: Some("globe"), value: Transport::Url, label: "URL".into(), badge: None },
        ];
        let switch = ui::segmented(segments, self.transport, true, false, |this: &mut Self, t, cx| this.set_transport(t, cx), cx);
        let name_row =
            div().p(px(12.)).flex().flex_col().gap(px(8.)).child(ui::field_label("Name")).child(
                ui::field_box().h(px(36.)).rounded(px(9.)).child(div().flex_1().child(Input::new(&self.name).appearance(false).p_0().text_size(px(13.)))),
            );
        let target_row = div()
            .p(px(12.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(div().flex().items_center().justify_between().child(ui::field_label("Starts with")).child(switch))
            .child(
                ui::field_box()
                    .h(px(36.))
                    .rounded(px(9.))
                    .font_family(MONO)
                    .child(div().flex_1().child(Input::new(&self.target).appearance(false).p_0().text_size(px(13.)))),
            );
        let mut rows: Vec<AnyElement> = self.rows.iter().enumerate().map(|(i, r)| self.row_view(i, r, cx)).collect();
        rows.push(
            div()
                .p(px(12.))
                .child(ui::link("connector-add-row", "Add a row").on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.add_row(window, cx))))
                .into_any_element(),
        );
        let body = vec![
            group(None, vec![name_row.into_any_element(), target_row.into_any_element()], None).into_any_element(),
            group(Some(self.transport.rows_label()), rows, Some("A Secret row stays in this computer's secret store; the bot's config holds only its name."))
                .into_any_element(),
        ];
        // A refusal shows in full above the footer, so the note keeps only what blocks Submit.
        let note = match &problem {
            Some(p) if touched && self.refused.is_none() => div().truncate().child(p.clone()),
            _ => div(),
        };
        let refused = self.refused.clone().map(|r| ui::failure(r, String::new()).mx(px(24.)));
        let ready = problem.is_none() && self.sending.is_none();
        let cancel = ui::large(ui::button("connector-cancel", Variant::Secondary, None, "Cancel"))
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(ConnectorFormEvent::Close)));
        let label = if self.sending.is_some() { "Adding…" } else { "Add connector" };
        let submit = ui::large(ui::button("connector-submit", Variant::Primary, None, label))
            .when(ready, |d| d.on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(ConnectorFormEvent::Submit))))
            .when(!ready, |d| d.opacity(0.5).cursor_default());
        let close = ui::icon_button("connector-close", "x").on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(ConnectorFormEvent::Close)));
        let title = format!("Add a connector to {}", self.bot);
        let header =
            div().flex().items_center().child(div().flex_1().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).text_color(TEXT_3).child(title)).child(close);
        let max_h = window.viewport_size().height - px(2. * SHEET_TOP);
        let scroll = div()
            .id("connector-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .px(px(24.))
            .flex()
            .flex_col()
            .gap(px(20.))
            .children(body);
        let scroll = scroll_area(scroll, &self.scroll, window);
        ui::sheet(div().w(px(600.)).max_h(max_h).pt(px(14.)).pb(px(20.)).flex().flex_col().gap(px(14.)))
            .rounded(px(R_DIALOG))
            .occlude()
            .child(header.px(px(18.)))
            .child(scroll)
            .when_some(refused, |d, r| d.child(r))
            .child(footer(note, cancel, submit).px(px(24.)))
    }
}
