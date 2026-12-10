use crate::app::{CapsaApp, Selected};
use crate::ui::{self, Palette};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::{AnyElement, Context, Div, IntoElement, ParentElement, SharedString, Styled, div, px};

pub fn page() -> Div {
    v_flex().w_full().max_w(px(ui::DETAIL_MAX_W)).px(px(32.)).pt(px(18.)).pb(px(32.)).gap(px(22.))
}

pub fn header(name: &str, sub: impl Into<SharedString>, p: &Palette) -> Div {
    h_flex().gap(px(16.)).items_center().child(ui::avatar(name, 52., p)).child(v_flex().flex_1().min_w_0().gap(px(4.)).child(ui::title(name.to_string(), 32.)).child(ui::muted(sub, p)))
}

pub fn section(label: &str, body: impl IntoElement, p: &Palette) -> Div {
    v_flex().gap(px(8.)).child(ui::caps(label, p)).child(body)
}

pub fn actions() -> Div {
    h_flex().gap(px(8.)).items_center()
}

pub fn note(text: impl Into<SharedString>, p: &Palette) -> Div {
    div().text_size(px(12.)).text_color(p.muted).child(text.into())
}

impl CapsaApp {
    pub(crate) fn render_detail(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if self.key_form.open {
            return self.key_editor(cx).into_any_element();
        }
        let shown = match self.selected.clone() {
            Some(Selected::Key(name)) => {
                let key = self.hub.vault().key(&name).cloned();
                key.map(|key| self.key_detail(&key, cx).into_any_element())
            }
            Some(Selected::Call(entry)) => Some(self.call_detail(&entry, cx).into_any_element()),
            Some(Selected::Client(name)) => {
                let client = self.hub.vault().clients.iter().find(|c| c.name == name).cloned();
                client.map(|client| self.client_detail(&client, cx).into_any_element())
            }
            Some(Selected::Request(name)) => self.hub.requests.list().into_iter().find(|r| r.name == name).map(|request| self.request_detail(&request, cx).into_any_element()),
            Some(Selected::NewClient) => Some(self.new_client(cx).into_any_element()),
            None => None,
        };
        shown.unwrap_or_else(|| self.welcome(cx).into_any_element())
    }
}
