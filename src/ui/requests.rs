use crate::app::{CapsaApp, Page};
use crate::core::requests::KeyRequest;
use crate::ui;
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, Theme, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, div};

impl CapsaApp {
    pub(crate) fn render_requests(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let requests = self.hub.requests.list();
        let page = ui::page("Requests", "Keys that agents asked for with capsa request. Nothing here is trusted: read it, then decide.", &theme);
        if requests.is_empty() {
            return page.child(ui::empty(IconName::Inbox, "No requests", "When an agent needs an API Capsa has no key for, it asks here.", &theme));
        }
        let rows: Vec<_> = requests.iter().map(|r| self.request_row(r, &theme, cx)).collect();
        page.child(v_flex().gap_2().children(rows))
    }

    fn request_row(&self, request: &KeyRequest, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let add = request.clone();
        let name = request.name.clone();
        let exists = self.hub.vault().key(&request.name).is_some();
        ui::card(theme).px_4().py_3().child(
            h_flex()
                .gap_3()
                .items_start()
                .child(ui::icon(IconName::Inbox, 16.0, ui::warn()))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_1()
                        .child(h_flex().gap_2().items_center().child(div().font_weight(FontWeight::SEMIBOLD).child(request.name.clone())).child(ui::muted(request.upstream.clone(), theme)))
                        .when(!request.why.is_empty(), |el| el.child(div().text_sm().child(format!("\u{201c}{}\u{201d}", request.why))))
                        .child(ui::muted(ui::clock(request.at, self.offset), theme).text_xs())
                        .when(exists, |el| el.child(ui::muted("A key with this name already exists.", theme).text_xs())),
                )
                .child(Button::new(SharedString::from(format!("dismiss-{name}"))).small().ghost().label("Dismiss").on_click(cx.listener(move |app, _, _, cx| {
                    app.hub.requests.dismiss(&name);
                    cx.notify();
                })))
                .when(!exists, |el| {
                    el.child(Button::new(SharedString::from(format!("fill-{}", add.name))).small().primary().icon(IconName::Plus).label("Add key").on_click(cx.listener(move |app, _, window, cx| {
                        app.key_form.fill(None, Some(&add), window, cx);
                        app.go(Page::Keys, cx);
                    })))
                }),
        )
    }
}
