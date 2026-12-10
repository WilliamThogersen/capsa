use crate::app::{CapsaApp, Section, Selected};
use crate::connect::Target;
use crate::core::activity::Outcome;
use crate::ui::{self, Palette, Tone};
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{Context, FontWeight, Hsla, InteractiveElement as _, IntoElement, ParentElement, SharedString, StatefulInteractiveElement as _, Styled, div, px};

pub const SIDEBAR_W: f32 = 236.0;

impl Section {
    pub const ALL: [Section; 6] = [Section::Keys, Section::Ledger, Section::Waiting, Section::Refused, Section::Clients, Section::Requests];

    pub fn label(self) -> &'static str {
        match self {
            Section::Keys => "Keys",
            Section::Ledger => "Ledger",
            Section::Waiting => "Waiting",
            Section::Refused => "Refused",
            Section::Clients => "Clients",
            Section::Requests => "Requests",
        }
    }

    fn dot(self, p: &Palette) -> Hsla {
        match self {
            Section::Keys | Section::Ledger => p.ink,
            Section::Waiting => ui::accent(),
            Section::Refused => ui::bad(),
            Section::Clients => ui::good(),
            Section::Requests => ui::info(),
        }
    }
}

impl CapsaApp {
    pub fn count(&self, section: Section) -> usize {
        match section {
            Section::Keys => self.hub.vault().keys.len(),
            Section::Clients => self.hub.vault().clients.len(),
            Section::Ledger => self.hub.activity.recent().len(),
            Section::Refused => self.hub.activity.recent().iter().filter(|e| e.outcome != Outcome::Sent).count(),
            Section::Waiting => self.hub.approvals.waiting().len(),
            Section::Requests => self.hub.requests.list().len(),
        }
    }

    pub(crate) fn render_sidebar(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let p = Palette::of(cx.theme());
        let tiles: Vec<_> = Section::ALL.chunks(2).map(|pair| h_flex().gap(px(6.)).children(pair.iter().map(|&s| self.tile(s, &p, cx)).collect::<Vec<_>>())).collect();
        let apps: Vec<_> = Target::ALL.iter().map(|&t| self.app_row(t, &p, cx)).collect();
        v_flex()
            .w(px(SIDEBAR_W))
            .h_full()
            .flex_shrink_0()
            .px(px(12.))
            .pb(px(14.))
            .gap(px(16.))
            .child(ui::drag_region("drag-sidebar").h(px(40.)).w_full().flex_shrink_0())
            .child(wordmark(&p))
            .child(v_flex().gap(px(6.)).children(tiles))
            .child(v_flex().gap(px(2.)).child(ui::caps("Connected apps", &p).px(px(6.)).pb(px(4.))).children(apps))
            .child(div().flex_1())
            .child(self.gateway_status(&p))
    }

    fn tile(&self, section: Section, p: &Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let selected = self.section == section;
        let (bg, fg, sub) = if selected { (p.ink, p.inverse, p.faint) } else { (p.list, p.ink, p.muted) };
        let ring = p.ring;
        v_flex()
            .id(SharedString::from(format!("tile-{}", section.label())))
            .flex_1()
            .h(px(62.))
            .px(px(10.))
            .py(px(9.))
            .justify_between()
            .rounded(px(12.))
            .bg(bg)
            .text_color(fg)
            .cursor_pointer()
            .when(!selected, |el| el.border_1().border_color(ring))
            .on_click(cx.listener(move |app, _, _, cx| app.go(section, cx)))
            .child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .child(div().size(px(8.)).rounded_full().bg(if selected && section.dot(p) == p.ink { p.inverse } else { section.dot(p) }))
                    .child(div().font_family(ui::MONO).text_size(px(11.)).text_color(sub).child(self.count(section).to_string())),
            )
            .child(div().text_size(px(13.)).font_weight(FontWeight::MEDIUM).child(section.label()))
    }

    fn app_row(&self, target: Target, p: &Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let name = target.label();
        let connected = self.connected.contains(&target);
        let keys = self.hub.vault().clients.iter().find(|c| c.name == name).map(|c| c.keys.len());
        let dot = div().size(px(6.)).rounded_full().when(connected, |el| el.bg(ui::good())).when(!connected, |el| el.border_1().border_color(p.faint));
        let row = h_flex().id(SharedString::from(format!("app-{name}"))).px(px(6.)).h(px(32.)).gap(px(8.)).items_center().rounded(px(8.)).child(dot);
        if connected {
            let hover = p.list;
            let count = keys.map_or_else(|| "no client".to_string(), |n| if n == 1 { "1 key".to_string() } else { format!("{n} keys") });
            return row
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .on_click(cx.listener(move |app, _, _, cx| {
                    app.section = Section::Clients;
                    app.select(Selected::Client(name.to_string()), cx);
                }))
                .child(div().flex_1().font_weight(FontWeight::MEDIUM).child(name))
                .child(div().text_size(px(12.)).text_color(p.faint).child(count));
        }
        let connect = ui::button(SharedString::from(format!("connect-{name}")), "Connect", Tone::Plain, p, cx.listener(move |app, _, _, cx| app.connect_target(target, cx)))
            .h(px(24.))
            .px(px(10.))
            .text_size(px(12.));
        row.child(div().flex_1().text_color(p.muted).child(name)).child(connect)
    }

    fn gateway_status(&self, p: &Palette) -> impl IntoElement + use<> {
        let (color, text) = match &self.gateway_error {
            None => (ui::good(), format!("127.0.0.1:{}", self.hub.port)),
            Some(_) => (ui::bad(), "gateway stopped".to_string()),
        };
        h_flex().px(px(6.)).gap(px(8.)).items_center().child(div().size(px(6.)).rounded_full().bg(color)).child(ui::mono(text).text_size(px(11.)).text_color(p.muted))
    }
}

fn wordmark(p: &Palette) -> impl IntoElement + use<> {
    let bar = || div().w(px(4.)).h(px(16.)).rounded(px(2.)).bg(p.ink);
    h_flex().px(px(6.)).gap(px(8.)).items_center().child(h_flex().gap(px(3.)).child(bar()).child(bar())).child(div().text_size(px(18.)).child("capsa"))
}
