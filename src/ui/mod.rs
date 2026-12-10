pub mod approvals;
pub mod clients;
pub mod connect;
pub mod detail;
pub mod guide;
pub mod keys;
pub mod ledger;
pub mod list;
pub mod requests;
pub mod settings;
pub mod sidebar;

use crate::core::activity::{Entry, Outcome};
use gpui_kit::component::{Theme, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, ClickEvent, Div, ElementId, FontWeight, Hsla, InteractiveElement as _, IntoElement, MouseButton, ParentElement, SharedString, Stateful, StatefulInteractiveElement as _, Styled, Window, div,
    linear_color_stop, linear_gradient, px, rgb, rgba,
};

pub const MONO: &str = "Menlo";
pub const DETAIL_MAX_W: f32 = 600.0;
const MINUTE_MS: i64 = 60_000;

#[derive(Clone, Copy)]
pub struct Palette {
    pub canvas: Hsla,
    pub list: Hsla,
    pub detail: Hsla,
    pub line: Hsla,
    pub ring: Hsla,
    pub ink: Hsla,
    pub muted: Hsla,
    pub faint: Hsla,
    pub well: Hsla,
    pub inverse: Hsla,
}

fn hex(value: u32) -> Hsla {
    rgb(value).into()
}

impl Palette {
    pub fn of(theme: &Theme) -> Self {
        if theme.is_dark() { Self::dark() } else { Self::light() }
    }

    fn light() -> Self {
        Self {
            canvas: hex(0x00F5_F3F1),
            list: hex(0x00FF_FFFF),
            detail: hex(0x00FD_FCFC),
            line: rgba(0x0000_0013).into(),
            ring: hex(0x00D7_D2CC),
            ink: hex(0x001C_1917),
            muted: hex(0x0077_7169),
            faint: hex(0x00A5_9F97),
            well: hex(0x00EB_E8E4),
            inverse: hex(0x00FD_FCFC),
        }
    }

    fn dark() -> Self {
        Self {
            canvas: hex(0x000C_0A09),
            list: hex(0x001C_1917),
            detail: hex(0x0017_1513),
            line: rgba(0xFFFF_FF17).into(),
            ring: hex(0x0044_403B),
            ink: hex(0x00F5_F3F1),
            muted: hex(0x00A5_9F97),
            faint: hex(0x0077_7169),
            well: hex(0x0029_2524),
            inverse: hex(0x001C_1917),
        }
    }
}

pub fn accent() -> Hsla {
    hex(0x00E0_42FF)
}

pub fn good() -> Hsla {
    hex(0x005B_BA21)
}

pub fn bad() -> Hsla {
    hex(0x00EF_585A)
}

pub fn info() -> Hsla {
    hex(0x0000_B2FF)
}

pub fn orb(size: f32) -> Div {
    div().size(px(size)).flex_shrink_0().rounded_full().bg(linear_gradient(150.0, linear_color_stop(hex(0x00F3_E9FF), 0.0), linear_color_stop(accent(), 0.75)))
}

pub fn caps(text: &str, p: &Palette) -> Div {
    div().font_family(MONO).text_size(px(10.)).text_color(p.muted).child(text.to_uppercase())
}

pub fn mono(text: impl Into<SharedString>) -> Div {
    div().font_family(MONO).text_size(px(12.)).child(text.into())
}

pub fn title(text: impl Into<SharedString>, size: f32) -> Div {
    div().text_size(px(size)).line_height(px(size * 1.15)).font_weight(FontWeight::LIGHT).child(text.into())
}

pub fn muted(text: impl Into<SharedString>, p: &Palette) -> Div {
    div().text_size(px(13.)).text_color(p.muted).child(text.into())
}

pub fn avatar(name: &str, size: f32, p: &Palette) -> Div {
    let letter = name.chars().next().map_or_default(|c| c.to_uppercase().to_string());
    div().size(px(size)).flex_shrink_0().rounded(px(size * 0.28)).bg(p.well).flex().items_center().justify_center().text_size(px(size * 0.5)).font_weight(FontWeight::LIGHT).child(letter)
}

pub fn panel(p: &Palette) -> Div {
    div().w_full().rounded(px(12.)).border_1().border_color(p.line).bg(p.list).overflow_hidden()
}

pub fn field(label: &str, value: impl IntoElement, p: &Palette) -> Div {
    h_flex()
        .px_4()
        .py(px(11.))
        .gap_3()
        .items_center()
        .border_b_1()
        .border_color(p.line)
        .child(caps(label, p).w(px(110.)).flex_shrink_0())
        .child(div().flex_1().min_w_0().text_size(px(13.)).child(value))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Primary,
    Plain,
    Danger,
}

pub fn button(id: impl Into<ElementId>, label: impl Into<SharedString>, tone: Tone, p: &Palette, on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Stateful<Div> {
    let base = div().id(id).h(px(30.)).px(px(14.)).flex().flex_shrink_0().items_center().justify_center().rounded_full().text_size(px(13.)).cursor_pointer().on_click(on_click).child(label.into());
    let (canvas, ring) = (p.canvas, p.ring);
    match tone {
        Tone::Primary => base.bg(p.ink).text_color(p.inverse).font_weight(FontWeight::MEDIUM).hover(|s| s.opacity(0.85)),
        Tone::Plain => base.bg(p.list).text_color(p.ink).border_1().border_color(ring).hover(move |s| s.bg(canvas)),
        Tone::Danger => base.text_color(bad()).hover(move |s| s.bg(canvas)),
    }
}

pub fn segment(id: impl Into<ElementId>, label: impl Into<SharedString>, selected: bool, p: &Palette, on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(24.))
        .px(px(12.))
        .flex()
        .items_center()
        .rounded_full()
        .text_size(px(12.))
        .cursor_pointer()
        .on_click(on_click)
        .when(selected, |el| el.bg(p.ink).text_color(p.inverse))
        .when(!selected, |el| el.text_color(p.muted))
        .child(label.into())
}

pub fn segments(p: &Palette) -> Div {
    h_flex().p(px(2.)).gap(px(2.)).rounded_full().bg(p.canvas)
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

pub fn empty(heading: &'static str, detail: &'static str, p: &Palette) -> Div {
    v_flex().flex_1().items_center().justify_center().gap_1().p_8().child(div().text_size(px(13.)).font_weight(FontWeight::MEDIUM).child(heading)).child(muted(detail, p).text_center())
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Bucket {
    pub calls: u16,
    pub refused: u16,
}

pub fn buckets(entries: &[Entry], key: Option<&str>, now: i64, span_ms: i64, count: usize) -> Vec<Bucket> {
    let mut out = vec![Bucket::default(); count];
    let start = now - span_ms * i64::try_from(count).unwrap_or(0);
    for entry in entries.iter().filter(|e| key.is_none_or(|k| e.key == k) && e.at >= start && e.at <= now) {
        let slot = usize::try_from((entry.at - start) / span_ms.max(1)).ok().map(|i| i.min(count.saturating_sub(1)));
        if let Some(bucket) = slot.and_then(|i| out.get_mut(i)) {
            bucket.calls = bucket.calls.saturating_add(1);
            if entry.outcome != Outcome::Sent {
                bucket.refused = bucket.refused.saturating_add(1);
            }
        }
    }
    out
}

pub fn bars(values: &[Bucket], height: f32, width: Option<f32>, p: &Palette) -> Div {
    let max = values.iter().map(|b| b.calls).max().unwrap_or(0).max(1);
    let count = values.len();
    let shown = values.iter().enumerate().map(|(ix, b)| {
        let edge = f32::from(u16::try_from(ix.min(count - ix - 1).min(4)).unwrap_or(4)) / 4.0;
        let h = if b.calls == 0 { 2.0 } else { (f32::from(b.calls) / f32::from(max) * height).max(3.0) };
        let color = if b.refused > 0 {
            bad()
        } else if b.calls == 0 {
            p.ring
        } else {
            p.ink.opacity(0.3 + 0.7 * edge)
        };
        let bar = div().h(px(h)).rounded(px(1.5)).bg(color);
        match width {
            Some(w) => bar.w(px(w)),
            None => bar.flex_1(),
        }
    });
    h_flex().items_end().gap(px(1.)).h(px(height)).flex_shrink_0().children(shown.collect::<Vec<_>>())
}

pub fn hour_of_calls(entries: &[Entry], key: Option<&str>, now: i64) -> Vec<Bucket> {
    buckets(entries, key, now, MINUTE_MS, 60)
}

pub fn hour_in_twelfths(entries: &[Entry], key: Option<&str>, now: i64) -> Vec<Bucket> {
    buckets(entries, key, now, 5 * MINUTE_MS, 12)
}

fn local(at_ms: i64, offset: time::UtcOffset) -> time::OffsetDateTime {
    time::OffsetDateTime::from_unix_timestamp_nanos(i128::from(at_ms) * 1_000_000).unwrap_or(time::OffsetDateTime::UNIX_EPOCH).to_offset(offset)
}

pub fn when(at_ms: i64, now_ms: i64, offset: time::UtcOffset) -> String {
    let (at, now) = (local(at_ms, offset), local(now_ms, offset));
    if at.date() == now.date() { format!("{:02}:{:02}", at.hour(), at.minute()) } else { format!("{:02}/{:02} {:02}:{:02}", at.day(), u8::from(at.month()), at.hour(), at.minute()) }
}

pub fn ago(at_ms: i64, now_ms: i64) -> String {
    let minutes = (now_ms - at_ms).max(0) / MINUTE_MS;
    match minutes {
        0 => "just now".to_string(),
        1 => "a minute ago".to_string(),
        2..60 => format!("{minutes} minutes ago"),
        60..120 => "an hour ago".to_string(),
        120..2880 => format!("{} hours ago", minutes / 60),
        _ => format!("{} days ago", minutes / 1440),
    }
}

pub fn today(entries: &[Entry], now_ms: i64, offset: time::UtcOffset) -> impl Iterator<Item = &Entry> {
    let day = local(now_ms, offset).date();
    entries.iter().filter(move |e| local(e.at, offset).date() == day)
}

pub fn host(upstream: &str) -> &str {
    upstream.split_once("://").map_or(upstream, |(_, rest)| rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(at: i64, key: &str, outcome: Outcome) -> Entry {
        Entry {
            at,
            client: "c".into(),
            key: key.into(),
            method: "GET".into(),
            path: "/".into(),
            status: Some(200),
            outcome,
            ms: 1,
            note: String::new(),
            query: String::new(),
            request: String::new(),
            response: String::new(),
        }
    }

    #[test]
    fn buckets_count_calls_and_refusals_per_slot() {
        let now = 10 * MINUTE_MS;
        let entries = [entry(now - 30_000, "a", Outcome::Sent), entry(now - 40_000, "a", Outcome::Denied), entry(now - 5 * MINUTE_MS, "a", Outcome::Sent), entry(now - 1000, "b", Outcome::Sent)];
        let got = buckets(&entries, Some("a"), now, MINUTE_MS, 10);
        assert_eq!(got.last(), Some(&Bucket { calls: 2, refused: 1 }));
        assert_eq!(got.get(5), Some(&Bucket { calls: 1, refused: 0 }));
        assert_eq!(got.iter().map(|b| b.calls).sum::<u16>(), 3);
    }

    #[test]
    fn when_shows_time_today_and_date_before() {
        let offset = time::UtcOffset::from_hms(2, 0, 0).unwrap();
        let day = 86_400_000;
        assert_eq!(when(day + 60_000, day + 120_000, offset), "02:01");
        assert_eq!(when(60_000, 3 * day, offset), "01/01 02:01");
    }

    #[test]
    fn ago_reads_like_speech() {
        assert_eq!(ago(0, 30_000), "just now");
        assert_eq!(ago(0, 5 * MINUTE_MS), "5 minutes ago");
        assert_eq!(ago(0, 3 * 60 * MINUTE_MS), "3 hours ago");
    }

    #[test]
    fn host_drops_the_scheme() {
        assert_eq!(host("https://api.github.com"), "api.github.com");
        assert_eq!(host("api.x"), "api.x");
    }
}
