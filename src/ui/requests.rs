use crate::app::{CapsaApp, Section, Selected};
use crate::core::now_ms;
use crate::core::requests::{KeyRequest, Login};
use crate::core::vault::Key;
use crate::ui::detail::{actions, header, note, page, section};
use crate::ui::{self, Palette, Tone};
use anyhow::{Result, bail, ensure};
use gpui_kit::component::input::Input;
use gpui_kit::component::{ActiveTheme as _, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{Context, Div, IntoElement, ParentElement, Styled, Window, div, px};

fn sent_as(request: &KeyRequest) -> String {
    match (request.login, &request.query) {
        (Login::ClientCredentials, _) => format!("OAuth client credentials, token from {}", request.token_url.as_deref().unwrap_or_default()),
        (Login::Key, Some(param)) => format!("query parameter {param}"),
        (Login::Key, None) => format!("{}: {}", request.header, request.format.replace("{}", "key")),
    }
}

fn list_or_all(items: &[String]) -> String {
    if items.is_empty() { "all".to_string() } else { items.join(", ") }
}

fn setup_panel(request: &KeyRequest, p: &Palette) -> Div {
    ui::panel(p)
        .child(ui::field("Upstream", ui::mono(request.upstream.clone()), p))
        .child(ui::field("Sent as", ui::mono(sent_as(request)), p))
        .child(ui::field("Methods", list_or_all(&request.methods), p))
        .child(ui::field("Paths", ui::mono(list_or_all(&request.paths)), p))
        .child(ui::field("Ask first", request.ask_first.label(), p).border_b_0())
}

fn changes_panel(request: &KeyRequest, existing: &Key, p: &Palette) -> Div {
    let changes = request.changes(existing);
    let last = changes.len().saturating_sub(1);
    let mut panel = ui::panel(p);
    if changes.is_empty() {
        return panel.child(ui::field("Setup", "the same as the current key", p).border_b_0());
    }
    for (ix, (label, old, new)) in changes.into_iter().enumerate() {
        let row = ui::field(label, ui::mono(format!("{old}  \u{2192}  {new}")), p);
        panel = panel.child(if ix == last { row.border_b_0() } else { row });
    }
    panel
}

impl CapsaApp {
    pub(crate) fn request_detail(&mut self, request: &KeyRequest, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let p = Palette::of(cx.theme());
        let existing = self.hub.vault().key(&request.name).cloned();
        let who = if request.client.is_empty() { "An agent".to_string() } else { request.client.clone() };
        let why = if request.why.is_empty() { "No reason given.".to_string() } else { format!("\u{201c}{}\u{201d}", request.why) };
        page()
            .child(header(&request.name, format!("{who} asked {}", ui::ago(request.at, now_ms())), &p))
            .child(div().text_size(px(15.)).child(why))
            .child(section("Your key", self.secret_fields(request, &p), &p))
            .child(self.request_actions(request, &p, cx))
            .child(section("Setup from the agent", setup_panel(request, &p), &p))
            .child(note("An agent wrote this setup. Check that the upstream is the API you expect before you paste a key.", &p))
            .when_some(existing, |el, existing| {
                el.child(section("Changes to the current key", changes_panel(request, &existing, &p), &p)).child(note("A key with this name exists. Saving replaces it.", &p).text_color(ui::bad()))
            })
    }

    fn secret_fields(&self, request: &KeyRequest, p: &Palette) -> impl IntoElement + use<> {
        let fields = if request.login == Login::ClientCredentials {
            ui::panel(p).child(ui::field("Client ID", Input::new(&self.request_id), p)).child(ui::field("Secret", Input::new(&self.request_secret), p).border_b_0())
        } else {
            ui::panel(p).child(ui::field("Key", Input::new(&self.request_secret), p).border_b_0())
        };
        let hint = (!request.hint.is_empty()).then(|| note(format!("Where to find it: {}", request.hint), p));
        v_flex().gap(px(8.)).child(fields).children(hint).child(note("Stored in the macOS Keychain. Neither you nor the agent sees it again.", p))
    }

    fn request_actions(&self, request: &KeyRequest, p: &Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let known_client = !request.client.is_empty() && self.hub.vault().clients.iter().any(|c| c.name == request.client);
        let label = if known_client { format!("Save and allow for {}", request.client) } else { "Save key".to_string() };
        let (save_name, edit, dismiss_name) = (request.name.clone(), request.clone(), request.name.clone());
        let save = ui::button("save-request", label, Tone::Primary, p, cx.listener(move |app, _, window, cx| app.save_request(&save_name, window, cx)));
        let edit = ui::button(
            "edit-request",
            "Edit setup",
            Tone::Plain,
            p,
            cx.listener(move |app, _, window, cx| {
                app.key_form.fill(None, Some(&edit), window, cx);
                cx.notify();
            }),
        );
        let dismiss = ui::button(
            "dismiss-request",
            "Dismiss",
            Tone::Danger,
            p,
            cx.listener(move |app, _, _, cx| {
                app.hub.requests.dismiss(&dismiss_name);
                app.selected = None;
                cx.notify();
            }),
        );
        actions().child(save).child(edit).child(dismiss)
    }

    fn save_request(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let result = self.store_request(name, cx);
        match result {
            Ok(()) => {
                for input in [&self.request_secret, &self.request_id] {
                    input.update(cx, |s, cx| s.set_value("", window, cx));
                }
                self.notice = None;
                self.section = Section::Keys;
                self.select(Selected::Key(name.to_string()), cx);
                self.test_key(name, cx);
            }
            Err(e) => self.flash(Err(e), cx),
        }
    }

    fn store_request(&mut self, name: &str, cx: &Context<Self>) -> Result<()> {
        let Some(request) = self.hub.requests.list().into_iter().find(|r| r.name == name) else { bail!("the request is gone") };
        let secret = self.request_secret.read(cx).value().trim().to_string();
        ensure!(!secret.is_empty(), "paste the key first");
        let client_id = self.request_id.read(cx).value().trim().to_string();
        ensure!(request.login != Login::ClientCredentials || !client_id.is_empty(), "paste the client ID too");
        let existing = self.hub.vault().key(name).cloned();
        request.check_destination(existing.as_ref())?;
        let key = request.to_key(&secret, &client_id, now_ms());
        let replacing = existing.map(|k| k.name);
        self.hub.change(|v| {
            v.put_key(key, replacing.as_deref())?;
            if v.clients.iter().any(|c| c.name == request.client) {
                v.set_client_key(&request.client, &request.name, true)?;
            }
            Ok(())
        })?;
        self.hub.requests.dismiss(name);
        Ok(())
    }
}
