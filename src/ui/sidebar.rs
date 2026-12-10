use crate::app::{CapsaApp, Page};
use crate::ui;
use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, Theme, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement, StatefulInteractiveElement as _, Styled, div, px};

impl CapsaApp {
    pub(crate) fn render_sidebar(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let requests = self.hub.requests.list().len();
        let (keys, clients) = {
            let vault = self.hub.vault();
            (vault.keys.len(), vault.clients.len())
        };
        v_flex()
            .w(px(240.))
            .h_full()
            .flex_shrink_0()
            .border_r_1()
            .border_color(theme.border.opacity(0.6))
            .bg(theme.sidebar)
            .child(
                ui::drag_region("drag-sidebar")
                    .h(px(ui::TITLEBAR_H))
                    .pl(px(ui::TRAFFIC_LIGHTS_W + 12.))
                    .pr_3()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap_2()
                    .child(ui::logo(20.0))
                    .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child("Capsa")),
            )
            .child(
                v_flex()
                    .px_2()
                    .gap_0p5()
                    .child(self.nav_item("nav-activity", IconName::Activity, "Activity", Page::Activity, None, &theme, cx))
                    .child(self.nav_item("nav-keys", IconName::KeyRound, "Keys", Page::Keys, Some(keys), &theme, cx))
                    .child(self.nav_item("nav-clients", IconName::UsersRound, "Clients", Page::Clients, Some(clients), &theme, cx))
                    .child(self.nav_item("nav-requests", IconName::Inbox, "Requests", Page::Requests, (requests > 0).then_some(requests), &theme, cx)),
            )
            .child(div().flex_1())
            .child(v_flex().px_2().py_2().gap_1().border_t_1().border_color(theme.border.opacity(0.6)).child(self.gateway_status(&theme)).child(self.nav_item(
                "nav-connect",
                IconName::Plug,
                "Connect",
                Page::Connect,
                None,
                &theme,
                cx,
            )))
    }

    fn gateway_status(&self, theme: &Theme) -> impl IntoElement + use<> {
        let (color, text) = match &self.gateway_error {
            None => (ui::good(), format!("Gateway on 127.0.0.1:{}", self.hub.port)),
            Some(_) => (ui::bad(), "Gateway is not running".to_string()),
        };
        h_flex().px_2().py_1().gap_2().items_center().text_xs().text_color(theme.muted_foreground).child(div().size(px(7.)).rounded_full().bg(color)).child(text)
    }

    #[expect(clippy::too_many_arguments, reason = "a nav row needs its id, icon, label, page, count, theme and context")]
    fn nav_item(&self, id: &'static str, icon: IconName, label: &'static str, page: Page, count: Option<usize>, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let active = self.page == page;
        h_flex()
            .id(id)
            .px_2()
            .py_1p5()
            .gap_2()
            .items_center()
            .rounded(px(8.))
            .cursor_pointer()
            .text_sm()
            .when(active, |el| el.bg(theme.sidebar_accent).font_weight(FontWeight::MEDIUM))
            .hover(|s| s.bg(theme.sidebar_accent))
            .on_click(cx.listener(move |app, _, _, cx| app.go(page, cx)))
            .child(ui::icon(icon, 16.0, if active { theme.foreground } else { theme.muted_foreground }))
            .child(div().flex_1().child(label))
            .when_some(count, |el, n| el.child(div().text_xs().text_color(theme.muted_foreground).child(n.to_string())))
    }
}
