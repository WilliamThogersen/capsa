use crate::app::CapsaApp;
use crate::core::vault::{Confirm, Key};
use crate::core::{now_ms, requests::KeyRequest};
use crate::ui;
use anyhow::{Result, ensure};
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariant, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, Theme, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{AppContext as _, Context, Entity, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div};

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
    pub(crate) fn render_keys(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let keys = self.hub.vault().keys.clone();
        let add = Button::new("add-key").small().primary().icon(IconName::Plus).label("Add key").on_click(cx.listener(|app, _, window, cx| {
            app.key_form.fill(None, None, window, cx);
            cx.notify();
        }));
        let page = ui::page("Keys", "API keys Capsa adds on the way out. Programs only ever hold a client token.", &theme).child(h_flex().child(add));
        let page = page.when(self.key_form.open, |el| el.child(self.key_editor(cx)));
        if keys.is_empty() && !self.key_form.open {
            return page.child(ui::empty(IconName::KeyRound, "No keys yet", "Add one here, or have an agent ask for one with capsa request.", &theme));
        }
        let rows: Vec<_> = keys.iter().map(|k| self.key_row(k, &theme, cx)).collect();
        page.child(v_flex().gap_2().children(rows))
    }

    fn key_row(&self, key: &Key, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let name = key.name.clone();
        let edit_name = key.name.clone();
        let armed = self.armed.as_deref() == Some(key.name.as_str());
        let rules = rules_text(key);
        let remove = Button::new(SharedString::from(format!("remove-{name}")))
            .small()
            .with_variant(if armed { ButtonVariant::Danger } else { ButtonVariant::Ghost })
            .icon(IconName::Trash)
            .when(armed, |b| b.label("Remove for good"))
            .on_click(cx.listener(move |app, _, _, cx| app.remove_key(&name, cx)));
        let edit = Button::new(SharedString::from(format!("edit-{edit_name}"))).small().ghost().icon(IconName::Pencil).on_click(cx.listener(move |app, _, window, cx| {
            let key = app.hub.vault().key(&edit_name).cloned();
            app.key_form.fill(key.as_ref(), None, window, cx);
            cx.notify();
        }));
        ui::card(theme).px_4().py_3().child(
            h_flex()
                .gap_3()
                .items_center()
                .child(ui::icon(IconName::KeyRound, 16.0, ui::brand_from()))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_0p5()
                        .child(h_flex().gap_2().items_center().child(div().font_weight(FontWeight::SEMIBOLD).child(key.name.clone())).child(ui::muted(key.upstream.clone(), theme)))
                        .child(ui::mono(self.hub.base_url(&key.name)).text_color(theme.muted_foreground))
                        .child(div().text_xs().text_color(theme.muted_foreground).child(rules)),
                )
                .child(ui::pill(format!("Ask: {}", key.confirm.label()), if key.confirm == Confirm::Never { ui::calm() } else { ui::warn() }, theme))
                .child(edit)
                .child(remove),
        )
    }

    fn remove_key(&mut self, name: &str, cx: &mut Context<Self>) {
        if self.armed.as_deref() != Some(name) {
            self.armed = Some(name.to_string());
            cx.notify();
            return;
        }
        self.armed = None;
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
            }
            Err(e) => self.key_form.error = Some(format!("{e:#}")),
        }
        cx.notify();
    }
}

fn rules_text(key: &Key) -> String {
    let methods = if key.methods.is_empty() { "all methods".to_string() } else { key.methods.join(", ") };
    let paths = if key.paths.is_empty() { "all paths".to_string() } else { key.paths.join(", ") };
    let place = key.query.as_ref().map_or_else(|| format!("in header {}", key.header), |q| format!("in query parameter {q}"));
    format!("{methods} on {paths}, key {place}")
}

impl CapsaApp {
    fn key_editor(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let form = &self.key_form;
        let title = if form.editing.is_some() { "Edit key" } else { "New key" };
        let secret_hint = if form.editing.is_some() { "Leave empty to keep the stored key" } else { "Stored in the macOS Keychain, never shown again" };
        let confirm_buttons: Vec<_> = Confirm::ALL.iter().map(|&c| confirm_button(c, form.confirm == c, cx)).collect();
        let error = form.error.clone();
        ui::card(&theme).p_4().child(
            v_flex()
                .gap_3()
                .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
                .child(ui::labelled("Name", Input::new(&form.name).small(), &theme))
                .child(ui::labelled("Upstream", Input::new(&form.upstream).small(), &theme))
                .child(ui::labelled("Secret", v_flex().gap_1().child(Input::new(&form.secret).small()).child(ui::muted(secret_hint, &theme).text_xs()), &theme))
                .child(ui::labelled("Header", h_flex().gap_2().child(div().flex_1().child(Input::new(&form.header).small())).child(div().flex_1().child(Input::new(&form.format).small())), &theme))
                .child(ui::labelled("Query parameter", Input::new(&form.query).small(), &theme))
                .child(ui::labelled("Methods", Input::new(&form.methods).small(), &theme))
                .child(ui::labelled("Paths", Input::new(&form.paths).small(), &theme))
                .child(ui::labelled("Ask me first", h_flex().gap_1().children(confirm_buttons), &theme))
                .when_some(error, |el, e| el.child(div().text_sm().text_color(ui::ink(ui::bad(), &theme)).child(e)))
                .child(Self::key_editor_actions(cx)),
        )
    }

    fn key_editor_actions(cx: &mut Context<Self>) -> impl IntoElement + use<> {
        h_flex()
            .gap_2()
            .justify_end()
            .child(Button::new("cancel-key").small().ghost().label("Cancel").on_click(cx.listener(|app, _, _, cx| {
                app.key_form.open = false;
                cx.notify();
            })))
            .child(Button::new("save-key").small().primary().icon(IconName::Check).label("Save key").on_click(cx.listener(|app, _, _, cx| app.save_key(cx))))
    }
}

fn confirm_button(confirm: Confirm, selected: bool, cx: &mut Context<CapsaApp>) -> impl IntoElement + use<> {
    Button::new(SharedString::from(format!("confirm-{}", confirm.label())))
        .small()
        .with_variant(if selected { ButtonVariant::Primary } else { ButtonVariant::Secondary })
        .label(confirm.label())
        .tooltip(match confirm {
            Confirm::Never => "Send every allowed request without asking",
            Confirm::Writes => "Ask in Capsa before anything but GET, HEAD and OPTIONS",
            Confirm::Always => "Ask in Capsa before every request",
        })
        .on_click(cx.listener(move |app, _, _, cx| {
            app.key_form.confirm = confirm;
            cx.notify();
        }))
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
}
