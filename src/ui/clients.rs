use crate::app::{CapsaApp, Selected};
use crate::connect::Target;
use crate::core::now_ms;
use crate::core::vault::Client;
use crate::ui::detail::{actions, header, note, page, section};
use crate::ui::{self, Palette, Tone};
use gpui_kit::component::input::Input;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{ClipboardItem, Context, IntoElement, ParentElement, SharedString, Styled, div, px};

impl CapsaApp {
    pub(crate) fn client_detail(&mut self, client: &Client, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let p = Palette::of(cx.theme());
        let keys: Vec<String> = self.hub.vault().keys.iter().map(|k| k.name.clone()).collect();
        let token = self.new_token.clone().filter(|(n, _)| *n == client.name).map(|(_, t)| t);
        let rows: Vec<_> = keys.iter().map(|key| key_switch(client, key, &p, cx)).collect();
        let allowed = if rows.is_empty() { div().child(note("Add a key first, then allow it here.", &p)).into_any_element() } else { ui::panel(&p).children(rows).into_any_element() };
        page()
            .child(header(&client.name, format!("since {}", ui::when(client.created_at, now_ms(), self.offset)), &p))
            .when_some(token, |el, t| el.child(token_panel(&t, &p)))
            .child(section("Keys it may use", allowed, &p))
            .child(self.client_actions(client, &p, cx))
    }

    fn client_actions(&self, client: &Client, p: &Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let renew_name = client.name.clone();
        let remove_name = client.name.clone();
        let target = Target::ALL.into_iter().find(|t| t.label() == client.name && self.connected.contains(t));
        let armed = self.armed.as_deref() == Some(client.name.as_str());
        let renew = ui::button(
            "renew-token",
            "New token",
            Tone::Plain,
            p,
            cx.listener(move |app, _, _, cx| {
                match app.hub.change(|v| v.new_client_token(&renew_name)) {
                    Ok(token) => app.new_token = Some((renew_name.clone(), token)),
                    Err(e) => app.notice = Some(format!("{e:#}")),
                }
                cx.notify();
            }),
        );
        let remove =
            ui::button("remove-client", if armed { "Click again to remove for good" } else { "Remove client" }, Tone::Danger, p, cx.listener(move |app, _, _, cx| app.remove_client(&remove_name, cx)));
        actions()
            .when_some(target, |el, t| el.child(ui::button("disconnect", format!("Disconnect {}", t.label()), Tone::Plain, p, cx.listener(move |app, _, _, cx| app.disconnect_target(t, cx)))))
            .when(target.is_none(), |el| el.child(renew))
            .child(remove)
    }

    fn remove_client(&mut self, name: &str, cx: &mut Context<Self>) {
        if self.armed.as_deref() != Some(name) {
            self.armed = Some(name.to_string());
            cx.notify();
            return;
        }
        self.armed = None;
        self.selected = None;
        if self.new_token.as_ref().is_some_and(|(n, _)| n == name) {
            self.new_token = None;
        }
        let result = self.hub.change(|v| {
            v.remove_client(name);
            Ok(())
        });
        self.flash(result, cx);
    }

    pub(crate) fn new_client(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let p = Palette::of(cx.theme());
        let make = ui::button(
            "make-token",
            "Make token",
            Tone::Primary,
            &p,
            cx.listener(|app, _, window, cx| {
                let name = app.client_name.read(cx).value().trim().to_string();
                match app.hub.change(|v| v.add_client(&name, Vec::new(), now_ms())) {
                    Ok(token) => {
                        app.new_token = Some((name.clone(), token));
                        app.notice = None;
                        app.client_name.update(cx, |s, cx| s.set_value("", window, cx));
                        app.selected = Some(Selected::Client(name));
                    }
                    Err(e) => app.notice = Some(format!("{e:#}")),
                }
                cx.notify();
            }),
        );
        page()
            .child(ui::title("New client", 32.))
            .child(ui::muted("A script or program that calls through Capsa. It gets its own token, and no keys until you allow them.", &p))
            .child(ui::panel(&p).child(ui::field("Name", Input::new(&self.client_name), &p).border_b_0()))
            .child(actions().child(make))
            .child(note("Claude Code, Claude Desktop and Cursor are easier: connect them under Settings.", &p))
    }
}

fn key_switch(client: &Client, key: &str, p: &Palette, cx: &mut Context<CapsaApp>) -> impl IntoElement + use<> {
    let (client_name, key_name) = (client.name.clone(), key.to_string());
    let switch = Switch::new(SharedString::from(format!("allow-{}-{key}", client.name))).checked(client.keys.iter().any(|k| k == key)).on_click(cx.listener(move |app, checked: &bool, _, cx| {
        let result = app.hub.change(|v| v.set_client_key(&client_name, &key_name, *checked));
        app.flash(result, cx);
    }));
    h_flex().px_4().py(px(10.)).gap_3().items_center().border_b_1().border_color(p.line).child(ui::avatar(key, 24., p)).child(div().flex_1().child(key.to_string())).child(switch)
}

fn token_panel(token: &str, p: &Palette) -> impl IntoElement + use<> {
    let copy = token.to_string();
    ui::panel(p).border_color(ui::accent().opacity(0.5)).px_4().py(px(14.)).child(
        v_flex()
            .gap(px(10.))
            .child(ui::caps("Token, shown once", p))
            .child(h_flex().gap_2().items_center().child(ui::mono(token.to_string()).flex_1().min_w_0()).child(ui::button("copy-token", "Copy", Tone::Plain, p, move |_, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()));
            })))
            .child(note("Give it to the program as CAPSA_TOKEN. It works only on this Mac, and only for the keys you allow.", p)),
    )
}
