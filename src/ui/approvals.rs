use crate::app::CapsaApp;
use crate::core::approvals::{Ask, WAIT};
use crate::core::now_ms;
use crate::ui::{self, Palette};
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::{
    BoxShadow, Context, Div, FontWeight, Hsla, InteractiveElement as _, IntoElement, ParentElement, SharedString, Stateful, StatefulInteractiveElement as _, Styled, div, hsla, point, px, rgb,
};

const SHOWN: usize = 3;

fn shadow() -> Vec<BoxShadow> {
    vec![BoxShadow { color: hsla(0.0, 0.0, 0.0, 0.1), offset: point(px(0.), px(4.)), blur_radius: px(28.), spread_radius: px(0.), inset: false }]
}

impl CapsaApp {
    pub(crate) fn render_approvals(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let p = Palette::of(cx.theme());
        let bars: Vec<_> = self.hub.approvals.waiting().into_iter().take(SHOWN).map(|ask| approval_bar(&ask, &p, cx)).collect();
        v_flex().px(px(14.)).gap(px(8.)).children(bars)
    }

    pub fn answer(&mut self, id: u64, allow: bool, cx: &mut Context<Self>) {
        self.hub.approvals.answer(id, allow);
        cx.notify();
    }
}

fn left(ask: &Ask) -> String {
    let wait = i64::try_from(WAIT.as_millis()).unwrap_or(0);
    let secs = ((ask.at + wait - now_ms()) / 1000).max(0);
    format!("{}:{:02}", secs / 60, secs % 60)
}

fn pill(id: SharedString, label: &'static str, bg: Hsla, fg: Hsla) -> Stateful<Div> {
    div().id(id).h(px(32.)).px(px(16.)).flex().items_center().rounded_full().bg(bg).text_color(fg).cursor_pointer().hover(|s| s.opacity(0.85)).child(label)
}

fn approval_bar(ask: &Ask, p: &Palette, cx: &mut Context<CapsaApp>) -> impl IntoElement + use<> {
    let id = ask.id;
    let (dark, light): (Hsla, Hsla) = (rgb(0x001C_1917).into(), rgb(0x00FD_FCFC).into());
    let deny = pill(SharedString::from(format!("deny-{id}")), "Deny", rgb(0x0029_2524).into(), light).on_click(cx.listener(move |app, _, _, cx| app.answer(id, false, cx)));
    let allow = pill(SharedString::from(format!("allow-{id}")), "Allow", light, dark).font_weight(FontWeight::MEDIUM).on_click(cx.listener(move |app, _, _, cx| app.answer(id, true, cx)));
    h_flex()
        .px(px(16.))
        .py(px(14.))
        .gap(px(14.))
        .items_center()
        .rounded(px(12.))
        .bg(dark)
        .text_color(light)
        .border_1()
        .border_color(p.line)
        .shadow(shadow())
        .child(ui::orb(34.))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap(px(2.))
                .child(div().font_weight(FontWeight::MEDIUM).child(format!("{} wants to use {}", ask.client, ask.key)))
                .child(ui::mono(format!("{} {} · {}", ask.method, ask.url, left(ask))).text_size(px(11.)).text_color(rgb(0x00A5_9F97)).overflow_hidden().text_ellipsis().whitespace_nowrap()),
        )
        .child(deny)
        .child(allow)
}

pub fn notice(text: String, p: &Palette, cx: &mut Context<CapsaApp>) -> impl IntoElement + use<> {
    let close = div().id("close-notice").px(px(6.)).text_color(p.faint).cursor_pointer().child("Close").on_click(cx.listener(|app, _, _, cx| {
        app.notice = None;
        cx.notify();
    }));
    h_flex()
        .absolute()
        .bottom(px(20.))
        .right(px(20.))
        .max_w(px(420.))
        .gap(px(10.))
        .items_start()
        .px(px(14.))
        .py(px(12.))
        .rounded(px(12.))
        .bg(p.ink)
        .text_color(p.inverse)
        .shadow(shadow())
        .child(div().mt(px(5.)).size(px(6.)).rounded_full().bg(ui::bad()))
        .child(div().flex_1().child(text))
        .child(close)
}
