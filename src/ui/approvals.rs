use crate::app::CapsaApp;
use crate::core::approvals::Ask;
use crate::ui;
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, Theme, h_flex, v_flex};
use gpui_kit::{BoxShadow, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, hsla, point, px};

fn shadow() -> Vec<BoxShadow> {
    vec![BoxShadow { color: hsla(0.0, 0.0, 0.0, 0.22), offset: point(px(0.), px(6.)), blur_radius: px(24.), spread_radius: px(0.), inset: false }]
}

impl CapsaApp {
    pub(crate) fn render_approvals(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let cards: Vec<_> = self.hub.approvals.waiting().into_iter().map(|ask| approval_card(ask, &theme, cx)).collect();
        v_flex().absolute().bottom_4().right_4().w(px(380.)).gap_2().children(cards)
    }
}

fn approval_card(ask: Ask, theme: &Theme, cx: &mut Context<CapsaApp>) -> impl IntoElement + use<> {
    let id = ask.id;
    v_flex()
        .p_4()
        .gap_2()
        .rounded(px(12.))
        .border_1()
        .border_color(ui::warn().opacity(0.6))
        .bg(theme.background)
        .shadow(shadow())
        .child(
            h_flex()
                .gap_2()
                .items_center()
                .child(ui::icon(IconName::ShieldAlert, 16.0, ui::warn()))
                .child(div().font_weight(FontWeight::SEMIBOLD).child(format!("{} wants to use {}", ask.client, ask.key))),
        )
        .child(h_flex().gap_2().items_center().child(ui::pill(ask.method.clone(), ui::method_color(&ask.method), theme)).child(ui::mono(ask.url).flex_1().min_w_0().overflow_hidden().text_ellipsis()))
        .child(ui::muted("Nothing is sent until you answer. No answer in 2 minutes is a no.", theme).text_xs())
        .child(
            h_flex()
                .gap_2()
                .justify_end()
                .child(Button::new(SharedString::from(format!("deny-{id}"))).small().outline().label("Deny").on_click(cx.listener(move |app, _, _, cx| {
                    app.hub.approvals.answer(id, false);
                    cx.notify();
                })))
                .child(Button::new(SharedString::from(format!("allow-{id}"))).small().primary().icon(IconName::Check).label("Allow once").on_click(cx.listener(move |app, _, _, cx| {
                    app.hub.approvals.answer(id, true);
                    cx.notify();
                }))),
        )
}

pub fn notice(text: String, theme: &Theme, cx: &mut Context<CapsaApp>) -> impl IntoElement + use<> {
    h_flex()
        .absolute()
        .top(px(ui::TITLEBAR_H))
        .right_4()
        .max_w(px(420.))
        .gap_2()
        .items_start()
        .p_3()
        .rounded(px(10.))
        .border_1()
        .border_color(ui::bad().opacity(0.5))
        .bg(theme.background)
        .shadow(shadow())
        .child(ui::icon(IconName::CircleAlert, 16.0, ui::bad()))
        .child(div().flex_1().text_sm().child(text))
        .child(Button::new("close-notice").xsmall().ghost().icon(IconName::X).on_click(cx.listener(|app, _, _, cx| {
            app.notice = None;
            cx.notify();
        })))
}
