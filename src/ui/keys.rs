use crate::app::{CapsaApp, Selected};
use crate::core::vault::{Confirm, Key};
use crate::core::{now_ms, requests::KeyRequest};
use crate::ui::detail::{actions, header, note, page, section};
use crate::ui::{self, Palette, Tone};
use anyhow::{Result, ensure};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{AppContext as _, ClipboardItem, Context, Entity, InteractiveElement as _, IntoElement, ParentElement, SharedString, StatefulInteractiveElement as _, Styled, Window, div, px};

pub struct KeyForm {
    pub open: bool,
    pub editing: Option<String>,
    pub confirm: Confirm,
    pub error: Option<String>,
    name: Entity<InputState>,
    upstream: Entity<InputState>,
    secret: Entity<InputState>,
    header: Entity<InputState>,
    format: Entity<InputState>,
    query: Entity<InputState>,
    methods: Entity<InputState>,
    paths: Entity<InputState>,
}

fn input(window: &mut Window, cx: &mut Context<CapsaApp>, placeholder: &'static str) -> Entity<InputState> {
    cx.new(|cx| InputState::new(window, cx).placeholder(placeholder))
}

fn list(text: &str, upper: bool) -> Vec<String> {
    text.split([',', ' ', '\n']).map(str::trim).filter(|s| !s.is_empty()).map(|s| if upper { s.to_ascii_uppercase() } else { s.to_string() }).collect()
}

impl KeyForm {
    pub fn new(window: &mut Window, cx: &mut Context<CapsaApp>) -> Self {
        Self {
            open: false,
            editing: None,
            confirm: Confirm::Never,
            error: None,
            name: input(window, cx, "github"),
            upstream: input(window, cx, "https://api.github.com"),
            secret: cx.new(|cx| InputState::new(window, cx).placeholder("Paste the key").masked(true)),
            header: input(window, cx, "Authorization"),
            format: input(window, cx, "Bearer {}"),
            query: input(window, cx, "Empty: the key goes in the header"),
            methods: input(window, cx, "All methods, or e.g. GET, POST"),
            paths: input(window, cx, "All paths, or e.g. /repos/acme, /user"),
        }
    }

    pub fn fill(&mut self, key: Option<&Key>, request: Option<&KeyRequest>, window: &mut Window, cx: &mut Context<CapsaApp>) {
        let name = key.map(|k| k.name.clone()).or_else(|| request.map(|r| r.name.clone())).unwrap_or_default();
        let upstream = key.map(|k| k.upstream.clone()).or_else(|| request.map(|r| r.upstream.clone())).unwrap_or_default();
        let values = [
            (&self.name, name),
            (&self.upstream, upstream),
            (&self.secret, String::new()),
            (&self.header, key.map_or_else(|| "Authorization".to_string(), |k| k.header.clone())),
            (&self.format, key.map_or_else(|| "Bearer {}".to_string(), |k| k.format.clone())),
            (&self.query, key.and_then(|k| k.query.clone()).unwrap_or_default()),
            (&self.methods, key.map_or_default(|k| k.methods.join(", "))),
            (&self.paths, key.map_or_default(|k| k.paths.join(", "))),
        ];
        for (state, value) in values {
            state.update(cx, |s, cx| s.set_value(value, window, cx));
        }
        self.confirm = key.map_or(Confirm::Never, |k| k.confirm);
        self.editing = key.map(|k| k.name.clone());
        self.error = None;
        self.open = true;
    }

    fn read(&self, cx: &Context<CapsaApp>, old: Option<&Key>) -> Result<Key> {
        let value = |state: &Entity<InputState>| state.read(cx).value().trim().to_string();
        let typed_secret = self.secret.read(cx).value().to_string();
        let secret = if typed_secret.is_empty() { old.map_or_default(|k| k.secret.clone()) } else { typed_secret };
        ensure!(!secret.is_empty(), "paste the key itself under Secret");
        let query = value(&self.query);
        Ok(Key {
            name: value(&self.name),
            upstream: value(&self.upstream).trim_end_matches('/').to_string(),
            secret,
            header: value(&self.header),
            format: value(&self.format),
            query: (!query.is_empty()).then_some(query),
            methods: list(&value(&self.methods), true),
            paths: list(&value(&self.paths), false),
            confirm: self.confirm,
            created_at: old.map_or_else(now_ms, |k| k.created_at),
        })
    }
}

impl CapsaApp {
    pub(crate) fn key_detail(&mut self, key: &Key, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let p = Palette::of(cx.theme());
        let entries = self.hub.activity.recent();
        let now = now_ms();
        let last = entries.iter().find(|e| e.key == key.name).map_or_else(|| "no calls yet".to_string(), |e| format!("last call {}", ui::ago(e.at, now)));
        let today: Vec<_> = ui::today(&entries, now, self.offset).filter(|e| e.key == key.name).collect();
        let refused = today.iter().filter(|e| e.outcome != crate::core::activity::Outcome::Sent).count();
        let edit_name = key.name.clone();
        let edit = ui::button(
            "edit-key",
            "Edit",
            Tone::Plain,
            &p,
            cx.listener(move |app, _, window, cx| {
                let key = app.hub.vault().key(&edit_name).cloned();
                app.key_form.fill(key.as_ref(), None, window, cx);
                cx.notify();
            }),
        );
        let traffic = ui::panel(&p).px_4().py(px(14.)).child(
            v_flex()
                .gap(px(10.))
                .child(h_flex().justify_between().child(ui::caps("Calls, last 60 min", &p)).child(ui::caps(&format!("{} today · {refused} refused", today.len()), &p)))
                .child(ui::bars(&ui::hour_of_calls(&entries, Some(&key.name), now), 44., None, &p)),
        );
        page()
            .child(header(&key.name, format!("{} · {last}", ui::host(&key.upstream)), &p).child(edit))
            .child(traffic)
            .child(self.key_fields(key, &p, cx))
            .child(section("Used by", self.used_by(key, &p, cx), &p))
            .child(self.remove_key_button(&key.name, &p, cx))
    }

    fn key_fields(&self, key: &Key, p: &Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let base = self.hub.base_url(&key.name);
        let copy = base.clone();
        let sent_as = key.query.as_ref().map_or_else(|| format!("{}: {}", key.header, key.format.replace("{}", "key")), |q| format!("query parameter {q}"));
        let methods = if key.methods.is_empty() { "all".to_string() } else { key.methods.join(", ") };
        let paths = if key.paths.is_empty() { "all".to_string() } else { key.paths.join(", ") };
        let confirm: Vec<_> = Confirm::ALL.iter().map(|&c| Self::confirm_segment(&key.name, c, key.confirm == c, p, cx)).collect();
        let url = div().id("copy-base").cursor_pointer().on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()))).child(ui::mono(base));
        ui::panel(p)
            .child(ui::field("Key", ui::mono(mask(&key.secret)), p))
            .child(ui::field("Sent as", ui::mono(sent_as), p))
            .child(ui::field("Methods", methods, p))
            .child(ui::field("Paths", ui::mono(paths), p))
            .child(ui::field("Base URL", url, p))
            .child(ui::field("Ask first", h_flex().child(ui::segments(p).children(confirm)), p).border_b_0())
    }

    fn confirm_segment(name: &str, confirm: Confirm, selected: bool, p: &Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let name = name.to_string();
        ui::segment(
            SharedString::from(format!("ask-{}", confirm.label())),
            confirm.label(),
            selected,
            p,
            cx.listener(move |app, _, _, cx| {
                let result = app.hub.change(|v| {
                    let mut key = v.key(&name).cloned().ok_or_else(|| anyhow::anyhow!("the key is gone"))?;
                    key.confirm = confirm;
                    v.put_key(key, Some(&name))
                });
                app.flash(result, cx);
            }),
        )
    }

    fn used_by(&self, key: &Key, p: &Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let clients = self.hub.vault().clients.clone();
        if clients.is_empty() {
            return div().child(note("No clients yet. Connect an app in the sidebar, or make a client under Clients.", p));
        }
        let chips: Vec<_> = clients
            .iter()
            .map(|client| {
                let allowed = client.keys.contains(&key.name);
                let (client_name, key_name) = (client.name.clone(), key.name.clone());
                let label = if allowed { client.name.clone() } else { format!("+ {}", client.name) };
                ui::button(
                    SharedString::from(format!("use-{}", client.name)),
                    label,
                    if allowed { Tone::Primary } else { Tone::Plain },
                    p,
                    cx.listener(move |app, _, _, cx| {
                        let result = app.hub.change(|v| v.set_client_key(&client_name, &key_name, !allowed));
                        app.flash(result, cx);
                    }),
                )
                .h(px(26.))
                .px(px(12.))
                .text_size(px(12.))
                .font_weight(gpui_kit::FontWeight::NORMAL)
            })
            .collect();
        h_flex().flex_wrap().gap(px(6.)).children(chips)
    }

    fn remove_key_button(&self, name: &str, p: &Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let armed = self.armed.as_deref() == Some(name);
        let name = name.to_string();
        let label = if armed { "Click again to remove the key for good" } else { "Remove key" };
        actions().child(ui::button("remove-key", label, Tone::Danger, p, cx.listener(move |app, _, _, cx| app.remove_key(&name, cx))))
    }

    fn remove_key(&mut self, name: &str, cx: &mut Context<Self>) {
        if self.armed.as_deref() != Some(name) {
            self.armed = Some(name.to_string());
            cx.notify();
            return;
        }
        self.armed = None;
        self.selected = None;
        let result = self.hub.change(|v| {
            v.remove_key(name);
            Ok(())
        });
        self.flash(result, cx);
    }

    fn save_key(&mut self, cx: &mut Context<Self>) {
        let editing = self.key_form.editing.clone();
        let old = editing.as_deref().and_then(|n| self.hub.vault().key(n).cloned());
        let result = self.key_form.read(cx, old.as_ref()).and_then(|key| {
            let name = key.name.clone();
            self.hub.change(|v| v.put_key(key, editing.as_deref()))?;
            Ok(name)
        });
        match result {
            Ok(name) => {
                self.hub.requests.dismiss(&name);
                self.key_form.open = false;
                self.key_form.error = None;
                self.section = crate::app::Section::Keys;
                self.selected = Some(Selected::Key(name));
            }
            Err(e) => self.key_form.error = Some(format!("{e:#}")),
        }
        cx.notify();
    }

    pub(crate) fn key_editor(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let p = Palette::of(cx.theme());
        let form = &self.key_form;
        let heading = if form.editing.is_some() { "Edit key" } else { "New key" };
        let secret_hint = if form.editing.is_some() { "Leave empty to keep the stored key." } else { "Stored in the macOS Keychain. Capsa never shows it again." };
        let confirm: Vec<_> = Confirm::ALL.iter().map(|&c| form_segment(c, form.confirm == c, &p, cx)).collect();
        let fields = ui::panel(&p)
            .child(ui::field("Name", Input::new(&form.name).small(), &p))
            .child(ui::field("Upstream", Input::new(&form.upstream).small(), &p))
            .child(ui::field("Secret", v_flex().gap_1().child(Input::new(&form.secret).small()).child(note(secret_hint, &p)), &p))
            .child(ui::field("Header", h_flex().gap_2().child(div().flex_1().child(Input::new(&form.header).small())).child(div().flex_1().child(Input::new(&form.format).small())), &p))
            .child(ui::field("Query", Input::new(&form.query).small(), &p))
            .child(ui::field("Methods", Input::new(&form.methods).small(), &p))
            .child(ui::field("Paths", Input::new(&form.paths).small(), &p))
            .child(ui::field("Ask first", h_flex().child(ui::segments(&p).children(confirm)), &p).border_b_0());
        let error = form.error.clone();
        page().child(ui::title(heading, 32.)).child(fields).when_some(error, |el, e| el.child(div().text_color(ui::bad()).child(e))).child(
            actions().child(ui::button("save-key", "Save key", Tone::Primary, &p, cx.listener(|app, _, _, cx| app.save_key(cx)))).child(ui::button(
                "cancel-key",
                "Cancel",
                Tone::Plain,
                &p,
                cx.listener(|app, _, _, cx| {
                    app.key_form.open = false;
                    cx.notify();
                }),
            )),
        )
    }
}

fn form_segment(confirm: Confirm, selected: bool, p: &Palette, cx: &mut Context<CapsaApp>) -> impl IntoElement + use<> {
    ui::segment(
        SharedString::from(format!("form-ask-{}", confirm.label())),
        confirm.label(),
        selected,
        p,
        cx.listener(move |app, _, _, cx| {
            app.key_form.confirm = confirm;
            cx.notify();
        }),
    )
}

fn mask(secret: &str) -> String {
    let tail: String = secret.chars().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect();
    if secret.chars().count() <= 12 { "\u{2022}".repeat(12) } else { format!("{}{tail}", "\u{2022}".repeat(12)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_split_on_commas_spaces_and_lines() {
        assert_eq!(list("get, post\nDELETE", true), vec!["GET", "POST", "DELETE"]);
        assert_eq!(list(" /a , /b ", false), vec!["/a", "/b"]);
        assert!(list("  ", false).is_empty());
    }

    #[test]
    fn mask_shows_only_the_last_four_of_a_long_key() {
        assert_eq!(mask("ghp_0123456789abcdefa91f"), format!("{}a91f", "\u{2022}".repeat(12)));
        assert_eq!(mask("short"), "\u{2022}".repeat(12));
    }
}
