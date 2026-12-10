use crate::app::CapsaApp;
use crate::core::now_ms;
use crate::core::vault::Client;
use crate::ui;
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariant, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, Theme, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{ClipboardItem, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, div};

impl CapsaApp {
    pub(crate) fn render_clients(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let (clients, keys) = {
            let vault = self.hub.vault();
            (vault.clients.clone(), vault.keys.iter().map(|k| k.name.clone()).collect::<Vec<_>>())
        };
        let page = ui::page("Clients", "Each program that calls through Capsa gets its own token and its own keys.", &theme).child(self.new_client(&theme, cx));
        let page = page.when_some(self.new_token.clone(), |el, (name, token)| el.child(token_card(&name, &token, &theme, cx)));
        if clients.is_empty() {
            return page.child(ui::empty(IconName::UsersRound, "No clients yet", "Make one for each agent or script, then give it the token.", &theme));
        }
        let rows: Vec<_> = clients.iter().map(|c| self.client_row(c, &keys, &theme, cx)).collect();
        page.child(v_flex().gap_2().children(rows))
    }

    fn new_client(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        ui::card(theme).p_3().child(h_flex().gap_2().items_center().child(ui::row_label("New client", theme)).child(div().flex_1().child(Input::new(&self.client_name).small())).child(
            Button::new("add-client").small().primary().icon(IconName::Plus).label("Make token").on_click(cx.listener(|app, _, window, cx| {
                let name = app.client_name.read(cx).value().trim().to_string();
                match app.hub.change(|v| v.add_client(&name, Vec::new(), now_ms())) {
                    Ok(token) => {
                        app.new_token = Some((name, token));
                        app.notice = None;
                        app.client_name.update(cx, |s, cx| s.set_value("", window, cx));
                    }
                    Err(e) => app.notice = Some(format!("{e:#}")),
                }
                cx.notify();
            })),
        ))
    }

    fn client_row(&self, client: &Client, keys: &[String], theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let switches: Vec<_> = keys.iter().map(|key| key_switch(client, key, cx)).collect();
        let name = client.name.clone();
        let renew_name = client.name.clone();
        let armed = self.armed.as_deref() == Some(client.name.as_str());
        let remove = Button::new(SharedString::from(format!("remove-client-{name}")))
            .small()
            .with_variant(if armed { ButtonVariant::Danger } else { ButtonVariant::Ghost })
            .icon(IconName::Trash)
            .when(armed, |b| b.label("Remove for good"))
            .on_click(cx.listener(move |app, _, _, cx| app.remove_client(&name, cx)));
        let renew = Button::new(SharedString::from(format!("renew-{renew_name}"))).small().ghost().icon(IconName::RefreshCw).tooltip("Make a new token; the old one stops working").on_click(
            cx.listener(move |app, _, _, cx| {
                match app.hub.change(|v| v.new_client_token(&renew_name)) {
                    Ok(token) => app.new_token = Some((renew_name.clone(), token)),
                    Err(e) => app.notice = Some(format!("{e:#}")),
                }
                cx.notify();
            }),
        );
        ui::card(theme).px_4().py_3().child(
            v_flex()
                .gap_2()
                .child(
                    h_flex()
                        .gap_3()
                        .items_center()
                        .child(ui::icon(IconName::UserRound, 16.0, ui::calm()))
                        .child(div().flex_1().font_weight(FontWeight::SEMIBOLD).child(client.name.clone()))
                        .child(ui::muted(format!("since {}", ui::clock(client.created_at, self.offset)), theme).text_xs())
                        .child(renew)
                        .child(remove),
                )
                .child(if switches.is_empty() {
                    ui::muted("Add a key first, then allow it here.", theme).into_any_element()
                } else {
                    h_flex().flex_wrap().gap_4().children(switches).into_any_element()
                }),
        )
    }

    fn remove_client(&mut self, name: &str, cx: &mut Context<Self>) {
        if self.armed.as_deref() != Some(name) {
            self.armed = Some(name.to_string());
            cx.notify();
            return;
        }
        self.armed = None;
        if self.new_token.as_ref().is_some_and(|(n, _)| n == name) {
            self.new_token = None;
        }
        let result = self.hub.change(|v| {
            v.remove_client(name);
            Ok(())
        });
        self.flash(result, cx);
    }
}

fn key_switch(client: &Client, key: &str, cx: &mut Context<CapsaApp>) -> impl IntoElement + use<> {
    let (client_name, key_name) = (client.name.clone(), key.to_string());
    Switch::new(SharedString::from(format!("allow-{}-{key}", client.name))).checked(client.keys.iter().any(|k| k == key)).label(key.to_string()).on_click(cx.listener(
        move |app, checked: &bool, _, cx| {
            let result = app.hub.change(|v| v.set_client_key(&client_name, &key_name, *checked));
            app.flash(result, cx);
        },
    ))
}

fn token_card(name: &str, token: &str, theme: &Theme, cx: &mut Context<CapsaApp>) -> impl IntoElement + use<> {
    let copy = token.to_string();
    ui::card(theme).p_4().border_color(ui::brand_from().opacity(0.6)).child(
        v_flex()
            .gap_2()
            .child(h_flex().gap_2().items_center().child(ui::icon(IconName::ShieldCheck, 16.0, ui::brand_from())).child(div().font_weight(FontWeight::SEMIBOLD).child(format!("Token for {name}"))))
            .child(ui::muted("Shown once. Give it to the program, for example as CAPSA_TOKEN in its environment. It only works on this Mac, and only for the keys you allow.", theme))
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(ui::mono(token.to_string()).flex_1().px_2().py_1().rounded_md().bg(theme.background))
                    .child(Button::new("copy-token").small().outline().icon(IconName::Copy).label("Copy").on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()))))
                    .child(Button::new("hide-token").small().ghost().icon(IconName::X).on_click(cx.listener(|app, _, _, cx| {
                        app.new_token = None;
                        cx.notify();
                    }))),
            ),
    )
}
