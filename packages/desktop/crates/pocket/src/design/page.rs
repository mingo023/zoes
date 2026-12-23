use super::library::{Empty, Home, home_of_new_design, new_design_words, project_labels};
use super::{Design, DesignEvent, Saves, Start};
use crate::desktop::chrome::{self, Overlay, Screen};
use crate::desktop::{Desktop, caption};
use agents::design::{Code, Done, Pending};
use gpui_kit::component::RopeExt as _;
use gpui_kit::*;
use std::collections::HashMap;
use theme::*;

impl Render for Design {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = div().relative().flex_1().min_w_0().min_h_0().flex().flex_col();
        if let Some(state) = self.state_in_place_of_library(cx) {
            return page.child(state);
        }
        if !self.holds_anything() {
            let notice = self.notice_line(cx).map(|n| n.absolute().top(px(14.)).right(px(self.inset())));
            return page
                .children(self.stale_banner(cx))
                .child(div().relative().flex_1().min_h_0().flex().flex_col().child(self.nothing_to_show(Empty::Library, cx)).children(notice));
        }
        let body = if self.view.cards.is_empty() { self.nothing_to_show(self.view.empty, cx).into_any_element() } else { self.design_grid(cx) };
        page.children(self.stale_banner(cx))
            .children(self.filter_chips(window, cx))
            .child(self.folder_strip(window, cx))
            .child(self.results_header(cx))
            .child(body)
            .children(self.bulk_bar(window, cx))
    }
}

impl Desktop {
    /// Opens the library; `projects` scopes it to those, `None` shows every design. Coming back from the preview keeps what was open.
    pub(crate) fn open_design(&mut self, projects: Option<Vec<String>>, window: &mut Window, cx: &mut Context<Self>) {
        if !self.agents.design_offered() {
            return;
        }
        self.close_menus(cx);
        if self.overlay.is_some() {
            self.close_overlay(window, cx);
        }
        self.screen = Screen::Design;
        self.browsers.design.update(cx, |d, cx| d.scope_to(projects, window, cx));
        self.agents.design.refresh();
        self.design_pump(window, cx);
        window.focus(&self.root, cx);
        cx.notify();
    }

    /// Back to the library as it was left: its folder, filters and search kept.
    pub(crate) fn resume_design(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.agents.design_offered() {
            return;
        }
        self.close_menus(cx);
        if self.overlay.is_some() {
            self.close_overlay(window, cx);
        }
        self.screen = Screen::Design;
        self.browsers.design.update(cx, |d, _| {
            d.close_all();
            d.notices.pass();
        });
        self.agents.design.refresh();
        self.design_pump(window, cx);
        window.focus(&self.root, cx);
        cx.notify();
    }

    /// The rail's button on the page: shows every design again if it was narrowed, else goes back to the sessions.
    pub(crate) fn toggle_design(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.browsers.design.read(cx).narrowed() {
            return self.browsers.design.update(cx, |d, cx| d.scope_to(None, window, cx));
        }
        self.go_to_screen(Screen::Sessions, window, cx);
    }

    pub(crate) fn leave_unoffered_design(&mut self) {
        if self.screen == Screen::Design && !self.agents.design_offered() {
            self.screen = Screen::Sessions;
        }
    }

    /// What the library calls each project of this Mac, by the id its designs name it by.
    pub(super) fn design_names(&self) -> HashMap<String, String> {
        let here = self.store.ids.iter().filter(|(path, _)| hosts::split(path).0.is_none());
        project_labels(&here.map(|(path, id)| (path.clone(), id.clone(), self.repo_name(path))).collect::<Vec<_>>())
    }

    pub(crate) fn design_page(&mut self, window: &Window, cx: &mut Context<Self>) -> Div {
        self.drive_thumbs(cx);
        let names = self.design_names();
        let width = page_width(window.viewport_size().width.as_f32() - self.lead_width(cx), chrome::framed());
        let start = crate::modals::new_session::may_start(&self.agents).then(|| Start::of(self.design_homes(cx).len()));
        let design = self.browsers.design.clone();
        let (crumb, right, dialog) = design.update(cx, |d, cx| {
            d.start = start;
            d.sync(&self.agents.design, &names);
            d.width = width;
            d.now_ms = crate::util::now_ms();
            let (crumb, right) = d.bar(cx);
            (crumb, right, d.dialog_view(window, cx))
        });
        let bar = self.detail_bar(crumb, right, cx).h(px(48.)).border_color(HAIRLINE);
        let palette = (self.overlay == Some(Overlay::Palette)).then(|| {
            div()
                .absolute()
                .inset_0()
                .child(ui::scrim("design-command-scrim").on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.close_overlay(window, cx))))
                .child(self.palette_view(cx))
        });
        div()
            .relative()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .bg(CANVAS)
            .child(bar)
            .child(design)
            .children(dialog)
            .children(palette)
            .children(caption::corner())
    }

    /// This Mac's projects, in the sidebar's order.
    fn design_homes(&self, cx: &App) -> Vec<Home> {
        let here = |p: &String| hosts::split(p).0.is_none() && !self.store.is_scratch(p);
        let home = |path: String| Home { id: self.store.ids.get(&path).cloned(), project: self.aside.merges.id_of(&path).to_string(), path };
        self.projects(cx).into_iter().filter(here).map(home).collect()
    }

    fn new_design(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let homes = self.design_homes(cx);
        let home = home_of_new_design(&self.browsers.design.read(cx).filters.projects, self.project.as_deref(), &homes).map(str::to_string);
        let Some(home) = home else { return self.add_local_project(window, cx) };
        let words = new_design_words(&self.new_form.read(cx).prompt.read(cx).value());
        self.new_session(words, false, window, cx);
        // In place: a merged project may prefer a host, whose sessions can't reach this Mac's library.
        self.pick_repo_in(home, true, window, cx);
        let prompt = self.new_form.read(cx).prompt.clone();
        prompt.update(cx, |s, cx| {
            let end = s.text().offset_to_position(s.text().len());
            s.set_cursor_position(end, window, cx);
        });
    }

    pub(crate) fn escape_design(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.browsers.design.update(cx, |d, cx| d.escape(window, cx)) {
            self.go_to_screen(Screen::Sessions, window, cx);
        }
    }

    /// `/` goes to the search field, `F` opens the project filter and `N` starts a design, from anywhere on the page that isn't a text field.
    pub(crate) fn design_key(&mut self, key: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.screen != Screen::Design
            || self.overlay.is_some()
            || key.modifiers.modified()
            || !matches!(key.key.as_str(), "/" | "f" | "n")
            || !self.root.is_focused(window)
        {
            return false;
        }
        let page = self.browsers.design.read(cx);
        if page.is_modal_open() || key.key == "f" && !page.holds_anything() || key.key == "n" && page.start != Some(Start::Design) {
            return false;
        }
        match key.key.as_str() {
            "n" => self.new_design(window, cx),
            "f" => self.browsers.design.update(cx, |d, cx| d.open_filter(cx)),
            _ => self.browsers.design.update(cx, |d, cx| d.focus_search(window, cx)),
        }
        true
    }

    pub(crate) fn on_design_event(&mut self, _: &Entity<Design>, ev: &DesignEvent, window: &mut Window, cx: &mut Context<Self>) {
        let catalog = &mut self.agents.design;
        let ask = match ev {
            DesignEvent::Leave => return self.go_to_screen(Screen::Sessions, window, cx),
            DesignEvent::New => return self.new_design(window, cx),
            DesignEvent::FocusRoot => return window.focus(&self.root, cx),
            DesignEvent::Refresh => {
                self.browsers.design.update(cx, |d, _| d.notices.clear());
                return self.refresh_design(window, cx);
            }
            DesignEvent::Pictures => return self.drive_thumbs(cx),
            DesignEvent::Open(id) => {
                self.browsers.design.update(cx, |d, _| d.notices.clear());
                return self.open_design_tab(id, window, cx);
            }
            DesignEvent::CreateFolder { name, designs } => catalog.create_folder(&agents::design::new_id(), name, designs.clone()),
            DesignEvent::RenameFolder { id, name } => catalog.rename_folder(id, name),
            DesignEvent::DeleteFolder(id) => catalog.delete_folder(id),
            DesignEvent::Move { designs, folder } => catalog.move_designs(designs.clone(), folder.as_deref()),
        };
        match ask {
            Some(ask) => self.outbox.local.design(&ask),
            None => self.browsers.design.update(cx, |d, cx| {
                if let DesignEvent::Move { designs, folder } = ev {
                    d.notices.dropped(&Pending::Move { design_ids: designs.clone(), folder_id: folder.clone() });
                }
                d.said("Offline. Nothing was changed.", cx)
            }),
        }
    }

    /// The chat's page card asked to keep the page its call rendered.
    pub(crate) fn save_design_page(&mut self, agent: &str, call: &str, cx: &mut Context<Self>) {
        if !self.agents.design_offered() || !cx.default_global::<Saves>().begin(agent, call) {
            return;
        }
        match self.agents.design.import(agent, call) {
            Some(ask) => self.outbox.local.design(&ask),
            None => cx.default_global::<Saves>().finish(agent, call, Err("Zoes is offline.".to_string())),
        }
        self.chats.views.values().for_each(|v| v.update(cx, |_, cx| cx.notify()));
    }

    fn page_saved(&mut self, agent: &str, call: &str, outcome: Result<String, String>, cx: &mut Context<Self>) {
        cx.default_global::<Saves>().finish(agent, call, outcome);
        self.chats.views.values().for_each(|v| v.update(cx, |_, cx| cx.notify()));
    }

    fn refresh_design(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.agents.design.refresh();
        self.design_pump(window, cx);
    }

    /// Sends what the catalog wants sent and hands the page what came back; run after every event of this Mac's pocketd that touched it.
    pub(crate) fn design_pump(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let modal = self.browsers.design.read(cx).is_modal_open();
        let asks = self.agents.design.take_asks();
        for ask in &asks {
            self.outbox.local.design(ask);
        }
        let offered = self.agents.design_offered();
        if cx.default_global::<Saves>().offered() != offered {
            cx.default_global::<Saves>().offer(offered);
            self.chats.views.values().for_each(|v| v.update(cx, |_, cx| cx.notify()));
        }
        let online = self.agents.design.online();
        let design = self.browsers.design.clone();
        if design.read(cx).link_seen != online {
            design.update(cx, |d, _| d.link_seen = online);
            self.design_link(online, cx);
        }
        let names = self.design_names();
        let catalog = &self.agents.design;
        let unheard = design.update(cx, |d, cx| {
            d.thumbs.connection(catalog.generation());
            if d.sync(catalog, &names) {
                cx.notify();
            }
            d.take_unheard()
        });
        if unheard && cx.default_global::<Saves>().list(catalog.designs(), &names) {
            self.chats.views.values().for_each(|v| v.update(cx, |_, cx| cx.notify()));
        }
        for done in self.agents.design.take_done() {
            self.design_done(done, window, cx);
        }
        self.design_agent_pump(window, cx);
        // The feed took the dialog away, and with it whatever held the keys.
        if modal && !self.browsers.design.read(cx).is_modal_open() {
            window.focus(&self.root, cx);
        }
        cx.notify();
    }

    fn design_done(&mut self, done: Done, window: &mut Window, cx: &mut Context<Self>) {
        let design = self.browsers.design.clone();
        let have = self.agents.design.version();
        match done {
            Done::Listed => {
                design.update(cx, |d, cx| d.listed(have, cx));
                self.design_catch_up(cx)
            }
            // The page or its banner says so while it lasts.
            Done::ListFailed(_) => {}
            Done::Document { request, design: record, bytes } => self.design_document(&request, record, bytes, window, cx),
            Done::DocumentFailed { request, design_id, code, message } => {
                let why = refusal(code, &message, "open");
                let editor = design.read(cx).editor_of(&design_id).and_then(|s| design.read(cx).editors.get(&s).cloned());
                if let Some(editor) = editor {
                    editor.update(cx, |e, cx| e.read_failed(&request, why.clone(), cx));
                }
                design.update(cx, |d, cx| {
                    d.thumbs.unread(&design_id);
                    if d.opening.as_deref() == Some(design_id.as_str()) {
                        d.opening = None;
                    }
                    d.said(why, cx)
                });
            }
            Done::Acked { pending: pending @ Pending::Save { .. }, acked } => {
                self.design_saved(&pending, Ok(acked.content_rev.unwrap_or(0)), cx);
            }
            Done::Refused { pending: pending @ Pending::Save { .. }, code, message } => {
                self.design_saved(&pending, Err((code, refusal_text(code, &message))), cx);
            }
            Done::Unknown(pending @ Pending::Save { .. }) => self.design_save_lost(&pending, cx),
            Done::Acked { pending: Pending::Import { agent_id, call_id }, acked } => {
                self.page_saved(&agent_id, &call_id, acked.design_id.ok_or_else(|| "Zoes sent no design for it.".to_string()), cx)
            }
            Done::Refused { pending: Pending::Import { agent_id, call_id }, code, message } => {
                self.page_saved(&agent_id, &call_id, Err(import_refusal(code, &message)), cx)
            }
            Done::Unknown(Pending::Import { agent_id, call_id }) => self.page_saved(&agent_id, &call_id, Err("The connection dropped.".to_string()), cx),
            Done::Unknown(Pending::Bind { .. }) => {}
            Done::Acked { pending: pending @ Pending::Bind { .. }, .. } => self.design_bound(&pending, None, cx),
            Done::Refused { pending: pending @ Pending::Bind { .. }, code, message } => {
                self.design_bound(&pending, Some(refusal(code, &message, doing(&pending).0)), cx)
            }
            Done::Acked { pending, acked } => design.update(cx, |d, cx| d.done(&pending, acked.catalog_version, have, cx)),
            Done::Refused { pending, code, message } => design.update(cx, |d, cx| {
                if code == Code::Conflict {
                    d.close_all();
                }
                d.notices.dropped(&pending);
                d.said(refusal(code, &message, doing(&pending).0), cx)
            }),
            Done::Changed { design_id, content_rev } => self.design_content_changed(&design_id, content_rev, cx),
            Done::Unknown(pending) => design.update(cx, |d, cx| {
                d.notices.dropped(&pending);
                d.said(lost(&pending), cx)
            }),
        }
    }
}

fn page_width(room: f32, framed: bool) -> f32 {
    if framed { room - 2. * (crate::desktop::chrome::INSET + 1.) } else { room }
}

/// What a refused save says on the pane, which keeps the draft.
fn refusal_text(code: Code, message: &str) -> String {
    match code {
        Code::NotFound => "This design is gone from the library.".to_string(),
        Code::NoProject => "This design's project isn't in Zoes any more, so it can't be changed.".to_string(),
        _ => message.to_string(),
    }
}

/// What a request does, as "Couldn't …" and as "while …" take it.
fn doing(pending: &Pending) -> (&'static str, &'static str) {
    match pending {
        Pending::List { .. } => ("open the library", "opening the library"),
        Pending::Get { .. } => ("open the design", "opening the design"),
        Pending::Import { .. } => ("save the page", "saving the page"),
        Pending::Save { .. } => ("save the design", "saving the design"),
        Pending::FolderCreate { .. } => ("create the folder", "creating the folder"),
        Pending::FolderRename { .. } => ("rename the folder", "renaming the folder"),
        Pending::FolderDelete { .. } => ("delete the folder", "deleting the folder"),
        Pending::Move { .. } => ("move", "moving"),
        Pending::Bind { .. } => ("use the design with the chat", "using the design with the chat"),
    }
}

/// What a request says whose answer the connection took with it.
fn lost(pending: &Pending) -> String {
    format!("The connection dropped while {}. Check the library before trying again.", doing(pending).1)
}

/// Why a chat's page didn't become a design, under a button that says it couldn't.
fn import_refusal(code: Code, message: &str) -> String {
    match code {
        Code::NotFound | Code::Invalid | Code::Other => message.to_string(),
        code => refusal(code, message, "save the page"),
    }
}

/// What a refusal says, in the user's words rather than pocketd's code.
fn refusal(code: Code, message: &str, doing: &str) -> String {
    match code {
        Code::Conflict => "The library changed while you were working. Review it and try again.".to_string(),
        Code::NotFound => format!("Couldn't {doing}: that design or folder is gone."),
        Code::TooLarge => "That page is too large to keep as a design.".to_string(),
        Code::NoProject => "That chat's project isn't in Zoes any more, so its page can't be saved.".to_string(),
        Code::NoPage => "That page can't be saved: Zoes found no page for that call.".to_string(),
        Code::Forbidden => "That design belongs to another project, so the chat can't use it.".to_string(),
        Code::Invalid | Code::Other => format!("Couldn't {doing}: {message}"),
    }
}

#[cfg(test)]
mod tests {
    use super::{doing, import_refusal, lost, page_width, refusal};
    use agents::design::{Code, Pending};

    #[test]
    fn a_framed_library_gives_up_18_px_and_a_bare_one_fills_the_room() {
        assert_eq!(page_width(872., true), 854.);
        assert_eq!(page_width(872., false), 872.);
    }

    #[test]
    fn a_conflict_says_the_library_moved_and_a_missing_design_names_what_was_attempted() {
        assert!(refusal(Code::Conflict, "version", "move").starts_with("The library changed"));
        assert_eq!(refusal(Code::NotFound, "", "rename the folder"), "Couldn't rename the folder: that design or folder is gone.");
    }

    #[test]
    fn a_refusal_without_a_known_code_passes_pocketds_words_on() {
        assert_eq!(refusal(Code::Other, "disk full", "save"), "Couldn't save: disk full");
    }

    #[test]
    fn every_request_reads_as_english_when_it_is_refused_and_when_the_connection_drops() {
        let id = String::new;
        let said = [
            (Pending::List { cursor: None }, "open the library", "opening the library"),
            (Pending::Get { design_id: id() }, "open the design", "opening the design"),
            (Pending::Import { agent_id: id(), call_id: id() }, "save the page", "saving the page"),
            (Pending::Save { design_id: id(), expected_rev: 1, document: Vec::new() }, "save the design", "saving the design"),
            (Pending::FolderCreate { create_id: id(), name: id(), design_ids: Vec::new() }, "create the folder", "creating the folder"),
            (Pending::FolderRename { folder_id: id(), name: id() }, "rename the folder", "renaming the folder"),
            (Pending::FolderDelete { folder_id: id() }, "delete the folder", "deleting the folder"),
            (Pending::Move { design_ids: Vec::new(), folder_id: None }, "move", "moving"),
            (Pending::Bind { design_id: id(), agent_id: id() }, "use the design with the chat", "using the design with the chat"),
        ];
        for (pending, couldnt, during) in said {
            assert_eq!(refusal(Code::Other, "disk full", doing(&pending).0), format!("Couldn't {couldnt}: disk full"));
            assert_eq!(lost(&pending), format!("The connection dropped while {during}. Check the library before trying again."));
        }
    }

    #[test]
    fn a_page_that_didnt_become_a_design_gives_the_reason_alone() {
        assert_eq!(import_refusal(Code::Other, "disk full"), "disk full");
        assert_eq!(import_refusal(Code::NotFound, "That folder doesn't exist anymore"), "That folder doesn't exist anymore");
        assert_eq!(import_refusal(Code::TooLarge, ""), "That page is too large to keep as a design.");
    }
}
