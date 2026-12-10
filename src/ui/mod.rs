pub mod activity;
pub mod approvals;
pub mod clients;
pub mod connect;
pub mod keys;
pub mod requests;
pub mod sidebar;

use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, Theme, h_flex, v_flex};
use gpui_kit::{Div, FontWeight, Hsla, InteractiveElement as _, IntoElement, MouseButton, ParentElement, SharedString, Stateful, Styled, div, hsla, linear_color_stop, linear_gradient, px};

pub const TITLEBAR_H: f32 = 52.0;
pub const TRAFFIC_LIGHTS_W: f32 = 78.0;
pub const PAGE_MAX_W: f32 = 820.0;

pub fn brand_from() -> Hsla {
    hsla(0.09, 0.9, 0.58, 1.0)
}

pub fn brand_to() -> Hsla {
    hsla(0.99, 0.78, 0.6, 1.0)
}

pub fn good() -> Hsla {
    hsla(0.39, 0.62, 0.46, 1.0)
}

pub fn bad() -> Hsla {
    hsla(0.0, 0.72, 0.58, 1.0)
}

pub fn warn() -> Hsla {
    hsla(0.11, 0.85, 0.52, 1.0)
}

pub fn calm() -> Hsla {
    hsla(0.6, 0.6, 0.58, 1.0)
}

pub fn gradient(from: Hsla, to: Hsla) -> gpui_kit::Background {
    linear_gradient(135.0, linear_color_stop(from, 0.0), linear_color_stop(to, 1.0))
}

pub fn icon(name: IconName, size: f32, color: Hsla) -> Icon {
    Icon::new(name).size(px(size)).text_color(color)
}

pub fn logo(size: f32) -> Div {
    div().size(px(size)).flex_shrink_0().rounded(px(size * 0.28)).bg(gradient(brand_from(), brand_to())).flex().items_center().justify_center().child(icon(
        IconName::Package,
        size * 0.6,
        hsla(0.0, 0.0, 1.0, 0.96),
    ))
}

pub fn card(theme: &Theme) -> Div {
    div().rounded(px(12.)).border_1().border_color(theme.border.opacity(0.7)).bg(theme.secondary.opacity(0.45))
}

pub fn ink(color: Hsla, theme: &Theme) -> Hsla {
    if theme.is_dark() { color } else { hsla(color.h, (color.s + 0.1).min(1.0), (color.l - 0.2).max(0.28), color.a) }
}

pub fn pill(text: impl Into<SharedString>, color: Hsla, theme: &Theme) -> Div {
    div()
        .px_2()
        .py(px(1.))
        .flex_shrink_0()
        .rounded_full()
        .bg(color.opacity(if theme.is_dark() { 0.16 } else { 0.18 }))
        .text_color(ink(color, theme))
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .child(text.into())
}

pub fn muted(text: impl Into<SharedString>, theme: &Theme) -> Div {
    div().text_sm().text_color(theme.muted_foreground).child(text.into())
}

pub fn mono(text: impl Into<SharedString>) -> Div {
    div().font_family("Menlo").text_xs().child(text.into())
}

pub fn drag_region(id: &'static str) -> Stateful<Div> {
    div().id(id).on_mouse_down(MouseButton::Left, |event, window, _| {
        if event.click_count >= 2 {
            window.titlebar_double_click();
        } else {
            window.start_window_move();
        }
    })
}

pub fn page(title: &'static str, subtitle: &'static str, theme: &Theme) -> Div {
    v_flex().w_full().max_w(px(PAGE_MAX_W)).mx_auto().px_8().pb_8().gap_4().child(v_flex().gap_1().child(div().text_xl().font_weight(FontWeight::SEMIBOLD).child(title)).child(muted(subtitle, theme)))
}

pub fn empty(name: IconName, title: &'static str, detail: &'static str, theme: &Theme) -> impl IntoElement {
    card(theme).p_8().child(v_flex().gap_2().items_center().child(icon(name, 28.0, theme.muted_foreground)).child(div().font_weight(FontWeight::MEDIUM).child(title)).child(muted(detail, theme)))
}

pub fn row_label(label: &'static str, theme: &Theme) -> Div {
    div().w(px(120.)).flex_shrink_0().text_sm().text_color(theme.muted_foreground).child(label)
}

pub fn labelled(label: &'static str, control: impl IntoElement, theme: &Theme) -> impl IntoElement {
    h_flex().gap_3().items_center().child(row_label(label, theme)).child(div().flex_1().min_w_0().child(control))
}

pub fn clock(at_ms: i64, offset: time::UtcOffset) -> String {
    let at = time::OffsetDateTime::from_unix_timestamp_nanos(i128::from(at_ms) * 1_000_000).unwrap_or(time::OffsetDateTime::UNIX_EPOCH).to_offset(offset);
    format!("{:02}/{:02} {:02}:{:02}:{:02}", at.day(), u8::from(at.month()), at.hour(), at.minute(), at.second())
}

pub fn method_color(method: &str) -> Hsla {
    if crate::core::vault::is_read(method) { calm() } else { warn() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_shows_local_day_and_time() {
        let offset = time::UtcOffset::from_hms(2, 0, 0).unwrap();
        assert_eq!(clock(0, offset), "01/01 02:00:00");
    }
}
